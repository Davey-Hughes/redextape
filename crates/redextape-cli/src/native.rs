//! `redextape run --backend native`: the flags that say how the native code is made, and the run.

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use redextape_core::flags::CraneliftOpt;
use redextape_core::language::{Language, Options};
use redextape_core::tm::rxm::{Caps, DEFAULT_CAPS, Program};
use redextape_core::tm::{self, decode_rxm_ty_opaque, lower_program_with};
use redextape_native::{NativeRun, OptLevel, jit};

use crate::opt::OptRequest;
use crate::run::{Outcome, analyzed, limits, print_decoded_value};

/// Which code generator turns the program into machine code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Codegen {
    /// Cranelift, which every build of this command has.
    #[default]
    Cranelift,
    /// LLVM, which this command has only when it was built with it.
    Llvm,
}

/// The native code `Backend::Native` was asked to make, as the flags were typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeRequest {
    /// `--codegen`, or `None` when it was not passed, for `Codegen::Cranelift`.
    pub codegen: Option<Codegen>,
    /// `--cranelift-opt`, or `None` when it was not passed, for the setting the `-O` level gives.
    pub cranelift_opt: Option<CraneliftOpt>,
}

/// What a build without LLVM says to `--codegen llvm`, after `error: `.
const NO_LLVM: &str = "this `redextape` was built without LLVM, which `--codegen llvm` needs\n  \
                       build it with `cargo build --release -p redextape-cli --features llvm`, \
                       or leave `--codegen` out";

/// Compiles a program and runs it in this process.
type Runner = fn(&Program, Caps, OptLevel) -> NativeRun;

/// LLVM's runner, or `None` in a build without it.
#[cfg(feature = "llvm")]
const LLVM: Option<Runner> = Some(redextape_native::llvm::compile_and_run);
#[cfg(not(feature = "llvm"))]
const LLVM: Option<Runner> = None;

/// Clap value parser for `--cranelift-opt`. The values are core's `CraneliftOpt::ALL` by core's names, which the
/// site's flags box takes too.
pub fn cranelift_opt_arg() -> impl TypedValueParser<Value = CraneliftOpt> {
    let values = CraneliftOpt::ALL.map(|opt| PossibleValue::new(opt.name()).help(cranelift_opt_help(opt)));
    PossibleValuesParser::new(values).try_map(|name| CraneliftOpt::parse(&name).ok_or("not a Cranelift setting"))
}

/// What `--help` says of each `--cranelift-opt` value.
fn cranelift_opt_help(opt: CraneliftOpt) -> &'static str {
    match opt {
        CraneliftOpt::None => "Translate the program as it is",
        CraneliftOpt::Speed => "Optimize for speed",
    }
}

/// The library's level that gives Cranelift the setting `opt`.
pub fn cranelift_level(opt: CraneliftOpt) -> OptLevel {
    match opt {
        CraneliftOpt::None => OptLevel::O0,
        CraneliftOpt::Speed => OptLevel::O2,
    }
}

/// The level that gives LLVM's own passes the setting `-O` asks for.
pub fn llvm_level(level: tm::OptLevel) -> OptLevel {
    match level {
        tm::OptLevel::O0 => OptLevel::O0,
        tm::OptLevel::O1 => OptLevel::O1,
        tm::OptLevel::O2 => OptLevel::O2,
    }
}

/// What `run` and `emit` say when there is no native code, after `error: `. The sentence does not say why,
/// since the cause may be the program, such as a builtin used as a value or code nested too deep, or not, such as a
/// thread that would not start. The text after the colon names it.
pub(crate) fn no_native_code(e: &impl std::fmt::Display) -> String {
    format!("could not make native code for this program: {e}")
}

/// The level the code generator runs at, from `--cranelift-opt` and `-O` as they were typed.
fn codegen_level(native: NativeRequest, opt: OptRequest) -> OptLevel {
    match native.codegen.unwrap_or_default() {
        Codegen::Cranelift => cranelift_level(opt.cranelift(native.cranelift_opt)),
        Codegen::Llvm => llvm_level(opt.level),
    }
}

/// The runner `native` asks for, or what to say of the flag of `native` or `opt` that this backend does not take.
fn runner(native: NativeRequest, opt: OptRequest) -> Result<Runner, String> {
    if let Some(refusal) = opt.machine_only_refusal("--backend native") {
        return Err(refusal);
    }
    match native.codegen.unwrap_or_default() {
        Codegen::Cranelift => Ok(jit::compile_and_run),
        Codegen::Llvm if native.cranelift_opt.is_some() => {
            Err("`--cranelift-opt` applies to `--codegen cranelift` only".to_owned())
        }
        Codegen::Llvm => LLVM.ok_or_else(|| NO_LLVM.to_owned()),
    }
}

/// The program lowered with the passes asked for, compiled for this machine and run in this process. A flag it does
/// not take is refused before the program is compiled.
#[allow(clippy::too_many_arguments, reason = "the program, one per thing the command line sets, and the two streams")]
pub(crate) fn run_native_backend(
    language: Language,
    options: Options,
    opt: OptRequest,
    native: NativeRequest,
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let compile_and_run = match runner(native, opt) {
        Ok(runner) => runner,
        Err(refusal) => {
            writeln!(err, "error: {refusal}")?;
            return Ok(Outcome::ToolFailed);
        }
    };
    let Some((core, ty, _)) = analyzed(language, options, src, label, err, color)? else {
        return Ok(Outcome::ProgramFailed);
    };
    let run = match lower_program_with(&core, opt.config) {
        Ok(prog) => compile_and_run(&prog, DEFAULT_CAPS, codegen_level(native, opt)),
        Err(e) => NativeRun::LowerError(e),
    };
    match run {
        // `_opaque`, so a function reads as one opaque value, as it does under `reference`.
        NativeRun::Ran(outcome) => {
            if let Some(v) = decode_rxm_ty_opaque(&outcome, &ty) {
                return print_decoded_value("native", language, &v, &ty, label, out, err);
            }
            writeln!(
                err,
                "error: `--backend native` cannot decode a result of type `{}`\n  {}",
                language.type_text(&ty),
                limits("Decoding", "program")
            )?;
            Ok(Outcome::ToolFailed)
        }
        NativeRun::Fault(message) => {
            writeln!(err, "error: {message}")?;
            Ok(Outcome::ProgramFailed)
        }
        NativeRun::HitCap => {
            writeln!(err, "error: `{label}` did not halt within the default step, stack or heap budget")?;
            Ok(Outcome::ProgramFailed)
        }
        NativeRun::LowerError(e) => {
            writeln!(err, "error: {}", no_native_code(&e))?;
            Ok(Outcome::ToolFailed)
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::cli::{Cli, Command};

    /// Whether `--codegen codegen` compiles and runs with `want`. The generators give the same answers, so no run
    /// would show one in the other's place.
    fn runs_with(codegen: Codegen, want: Runner) -> bool {
        let native = NativeRequest { codegen: Some(codegen), cranelift_opt: None };
        std::ptr::fn_addr_eq(runner(native, OptRequest::default()).unwrap(), want)
    }

    #[test]
    fn codegen_cranelift_runs_cranelift() {
        assert!(runs_with(Codegen::Cranelift, jit::compile_and_run));
    }

    #[cfg(feature = "llvm")]
    #[test]
    fn codegen_llvm_runs_llvm() {
        assert!(runs_with(Codegen::Llvm, redextape_native::llvm::compile_and_run));
        assert!(!runs_with(Codegen::Llvm, jit::compile_and_run));
    }

    #[test]
    fn each_cranelift_setting_has_its_own_level() {
        assert_eq!(cranelift_level(CraneliftOpt::None), OptLevel::O0);
        assert_eq!(cranelift_level(CraneliftOpt::Speed), OptLevel::O2);
    }

    /// The level the native code of `run p.rxt --backend native` with `flags` is made at.
    fn level(flags: &[&str]) -> OptLevel {
        let argv = [&["redextape", "run", "p.rxt", "--backend", "native"][..], flags].concat();
        let Command::Run { optimize, opt_level, pass_overrides, codegen, cranelift_opt, .. } =
            Cli::try_parse_from(argv).unwrap().command
        else {
            panic!("not run")
        };
        let opt = OptRequest::from_flags(optimize, opt_level, &pass_overrides);
        codegen_level(NativeRequest { codegen, cranelift_opt }, opt)
    }

    #[test]
    fn each_code_generator_runs_at_the_level_its_flags_ask_for() {
        for (flags, want) in [
            (&[][..], OptLevel::O0),
            (&["-O0"], OptLevel::O0),
            (&["-O1"], OptLevel::O2),
            (&["-O2"], OptLevel::O2),
            (&["-O2", "--cranelift-opt", "none"], OptLevel::O0),
            (&["-O0", "--cranelift-opt", "speed"], OptLevel::O2),
            (&["--codegen", "llvm"], OptLevel::O0),
            (&["--codegen", "llvm", "-O0"], OptLevel::O0),
            (&["--codegen", "llvm", "-O1"], OptLevel::O1),
            (&["--codegen", "llvm", "-O2"], OptLevel::O2),
        ] {
            assert_eq!(level(flags), want, "{flags:?}");
        }
    }
}
