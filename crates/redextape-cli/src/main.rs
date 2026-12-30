//! `redextape` — the command line front end for `redextape-core`.
//!
//! `main` does dispatch and nothing else: each command module returns an outcome, and the only job
//! here is turning that outcome into a process exit code. The three codes are 0 (success), 1 (the
//! check failed — a file would be rewritten, or a diagnostic was an error) and 2 (the work could not
//! be done at all), which is also `clap`'s own code for a bad argument list.

mod cli;
mod config;
mod emit;
mod exe;
#[cfg(test)]
mod flags_agreement;
mod fmt;
mod form;
mod input;
mod lint;
mod listing;
mod machine;
mod native;
mod opt;
mod report;
mod run;

use clap::Parser;
use input::Input;
use std::io::Write;
use std::process::ExitCode;

#[allow(clippy::too_many_lines, reason = "one arm per subcommand, each resolving its own flags against the config")]
fn main() -> ExitCode {
    let args = cli::Cli::parse();
    let color = report::should_color();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());

    // **RESOLVED ONCE, HERE, AND THE COMMAND MODULES NEVER SEE IT.** Each module takes the plain
    // values it needs, so precedence — flag > config file > built-in default — lives in exactly one
    // function and the modules' unit tests keep passing a number or a bool rather than a fixture.
    let source = if args.no_config {
        config::Source::Defaults
    } else if let Some(path) = args.config {
        config::Source::Explicit(path)
    } else {
        match std::env::current_dir() {
            Ok(from) => config::Source::Discover { from },
            // A process with no readable working directory cannot discover anything. Defaults are
            // the honest answer and are not a failure: an absent config file is the normal case.
            Err(_) => config::Source::Defaults,
        }
    };
    let cfg = match config::load(&source) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "{e}");
            return ExitCode::from(2);
        }
    };

    match args.command {
        cli::Command::Fmt { paths, check, width, form } => {
            // THE `Option` SURVIVES ON PURPOSE. `fmt` refuses an explicit `--width` on a `.tm` or
            // `.rxm` input, and collapsing the flag with the config default here would make every
            // such format fail on any machine that has a `redextape.toml`.
            let explicit_width = width;
            let width = width.unwrap_or(cfg.fmt.width);
            let inputs: Vec<Input> = paths.iter().map(|p| Input::from_arg(p)).collect();
            match fmt::run(&inputs, check, explicit_width, form, width, &mut out, &mut err, color) {
                Ok(fmt::Outcome::Clean | fmt::Outcome::Rewritten) => ExitCode::SUCCESS,
                Ok(fmt::Outcome::WouldChange) => ExitCode::from(1),
                Ok(fmt::Outcome::Failed) => ExitCode::from(2),
                Err(e) => {
                    let _ = writeln!(err, "{e}");
                    ExitCode::from(2)
                }
            }
        }
        cli::Command::Lint { paths, deny_warnings, no_deny_warnings, ml_currying } => {
            // flag > config > default, with the pair's last-one-wins already resolved by clap's
            // `overrides_with`: at most one of the two booleans is true here.
            let deny = if deny_warnings {
                true
            } else if no_deny_warnings {
                false
            } else {
                cfg.lint.deny_warnings
            };
            let inputs: Vec<Input> = paths.iter().map(|p| Input::from_arg(p)).collect();
            let Some(options) = source_options(ml_currying, &cfg, &inputs, &mut err) else { return ExitCode::from(2) };
            match lint::run(&inputs, options, &mut out, &mut err, color) {
                Ok(lint::Outcome::Clean) => ExitCode::SUCCESS,
                Ok(lint::Outcome::Warned) => {
                    if deny {
                        ExitCode::from(1)
                    } else {
                        ExitCode::SUCCESS
                    }
                }
                Ok(lint::Outcome::Errored) => ExitCode::from(1),
                Ok(lint::Outcome::Failed) => ExitCode::from(2),
                Err(e) => {
                    let _ = writeln!(err, "{e}");
                    ExitCode::from(2)
                }
            }
        }
        cli::Command::Run {
            path,
            backend,
            codegen,
            cranelift_opt,
            encoding,
            reg_tapes,
            optimize,
            opt_level,
            pass_overrides,
            ml_currying,
        } => {
            let input = Input::from_arg(&path);
            let inputs = std::slice::from_ref(&input);
            let Some(options) = source_options(ml_currying, &cfg, inputs, &mut err) else { return ExitCode::from(2) };
            let opt = opt::OptRequest::from_flags(optimize, opt_level, &pass_overrides);
            // `cfg.emit` stays out of this: `[emit]` sets defaults for `emit` alone.
            let machine = run::MachineRequest { encoding, reg_tapes };
            let native = native::NativeRequest { codegen, cranelift_opt };
            match run::run(&input, backend, opt, machine, native, options, &mut out, &mut err, color) {
                Ok(run::Outcome::Ran) => ExitCode::SUCCESS,
                Ok(run::Outcome::ProgramFailed) => ExitCode::from(1),
                Ok(run::Outcome::ToolFailed) => ExitCode::from(2),
                Err(e) => {
                    let _ = writeln!(err, "{e}");
                    ExitCode::from(2)
                }
            }
        }
        cli::Command::Emit {
            path,
            lang,
            encoding,
            field_width,
            reg_tapes,
            reduce,
            cranelift_opt,
            target,
            syntax,
            optimize,
            opt_level,
            pass_overrides,
            out: dest,
            ml_currying,
        } => {
            // The flags stay `Option` here — `run`'s guard is what reads them — and the config
            // values ride alongside as `defaults` rather than being merged in.
            let input = Input::from_arg(&path);
            let inputs = std::slice::from_ref(&input);
            let Some(source) = source_options(ml_currying, &cfg, inputs, &mut err) else { return ExitCode::from(2) };
            let opts = emit::Options {
                encoding,
                field_width,
                reg_tapes,
                reduce: reduce.as_deref(),
                cranelift_opt,
                target,
                syntax,
                opt: opt::OptRequest::from_flags(optimize, opt_level, &pass_overrides),
                defaults: emit::Defaults {
                    encoding: cfg.emit.encoding,
                    field_width: cfg.emit.field_width,
                    reg_tapes: cfg.emit.reg_tapes(),
                },
                source,
            };
            match emit::run(&input, lang, opts, dest.as_deref(), &mut out, &mut err, color) {
                Ok(emit::Outcome::Emitted) => ExitCode::SUCCESS,
                Ok(emit::Outcome::ProgramFailed) => ExitCode::from(1),
                Ok(emit::Outcome::ToolFailed) => ExitCode::from(2),
                Err(e) => {
                    let _ = writeln!(err, "{e}");
                    ExitCode::from(2)
                }
            }
        }
    }
}

/// `--ml-currying` over `ml.currying` over the curried default, or `None` after writing the refusal a
/// typed flag gets when no input is rxML: a mode that changes nothing is a mistake worth naming. The
/// config key is never refused, so a `redextape.toml` cannot break a command that works without it.
fn source_options(
    flag: Option<form::CurryingArg>,
    cfg: &config::Config,
    inputs: &[Input],
    err: &mut impl Write,
) -> Option<redextape_core::language::Options> {
    if let Some(refusal) = form::currying_off_target(flag, inputs) {
        let _ = writeln!(err, "{refusal}");
        return None;
    }
    Some(form::source_options(flag, cfg.ml.currying))
}
