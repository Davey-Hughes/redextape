//! Ahead-of-time object emission: compile a first-order rxm `Program` to a host `.o`,
//! reusing the exact same `Module`-generic codegen the JIT drives (`codegen`), plus an emitted C
//! `main` entry and a CONFIG data blob.
//!
//! The object is *incomplete on its own*: its subroutines call the `rt_*` runtime helpers, which are
//! left as undefined imports to be resolved at link time against `libredextape_native_rt.a`.
//! `main` is a tiny shim that does nothing but `return rt_run(&$main, &CONFIG, CONFIG_LEN)` — the
//! runtime's `rt_run` sets up a `Runtime`, calls `$main`, and prints the decoded result using the `Ty`,
//! `Language` and `Caps`/`depth_cap` recorded in the CONFIG blob. Splitting the driver logic into
//! `rt_run` (rather than emitting it as Cranelift IR here) keeps this emitter small and shares one
//! run/decode path with the rest of the runtime. The object imports `rt_run` as
//! `redextape_native_rt::ENTRY_SYMBOL`, which ends in a hash of the runtime's source, so that it links
//! only with the runtime it was emitted for.
//!
//! # Debuggability
//! Subroutines are declared `Linkage::Local` (module-private) but their *names* (`$main`, each `fn`)
//! are retained in the object's symbol table — we do not strip — so a debugger/`nm` shows meaningful
//! frames. The smoke test asserts a `$main`-containing symbol survives. A subroutine whose label the
//! object needs for itself (`rt_tick`, `main`; see `codegen::declare_subroutines`) has the name Cranelift
//! gives a function without one, `.LfnN`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use cranelift_codegen::ir::{AbiParam, InstBuilder, Signature, UserFuncName, types};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_module::{DataDescription, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

use redextape_core::language::Language;
use redextape_core::tm::{Caps, Program};
use redextape_core::ty::{Ty, TyDefKind};
use redextape_native_rt::language_tag;

use crate::codegen::{self, DefineError};
use crate::shared::{native_depth_cap, reg_over_cap};
use crate::{AotError, OptLevel};

/// Write the whole type so `redextape_native_rt::config::deserialize` recovers it independently of
/// what the printer displays. Refuse type variables outside declarations before building an object.
/// See `docs/architecture.md#aot-result-types` for the encoding.
fn serialize_ty(ty: &Ty, out: &mut Vec<u8>) -> Result<(), AotError> {
    if matches!(ty, Ty::WithDefs(..)) && !redextape_core::ty::is_decodable_ground(ty) {
        return Err(AotError::Unsupported(
            "result type or declaration cannot round-trip through a compiled header".into(),
        ));
    }
    serialize_at(ty, Place::Root, out)
}

/// Where a type being written stands, which decides what may appear in it.
#[derive(Clone, Copy)]
enum Place {
    /// The whole result: the one place a declaration table may stand.
    Root,
    /// Inside the result, outside every declaration: no parameter.
    Plain,
    /// In a field of a declaration with this many parameters.
    Def(usize),
}

/// Append `s` as its byte count, a `u64` LE, and its UTF-8.
fn serialize_str(s: &str, out: &mut Vec<u8>) {
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// `serialize_ty`, for a type standing at `place`.
fn serialize_at(ty: &Ty, place: Place, out: &mut Vec<u8>) -> Result<(), AotError> {
    let inner = match place {
        Place::Root => Place::Plain,
        other => other,
    };
    match ty {
        Ty::Nat => out.push(0),
        Ty::Bool => out.push(1),
        Ty::Unit => out.push(2),
        Ty::List(elem) => {
            out.push(3);
            serialize_at(elem, inner, out)?;
        }
        Ty::Fun(params, result) => {
            out.push(4);
            // No target's `usize` is wider than 64 bits, so the count always fits and there is no failure to word.
            out.extend_from_slice(&(params.len() as u64).to_le_bytes());
            for param in params {
                serialize_at(param, inner, out)?;
            }
            serialize_at(result, inner, out)?;
        }
        Ty::Tuple(parts) => {
            out.push(7);
            out.extend_from_slice(&(parts.len() as u64).to_le_bytes());
            for part in parts {
                serialize_at(part, inner, out)?;
            }
        }
        Ty::Named(name, args) => {
            out.push(8);
            serialize_str(name, out);
            out.extend_from_slice(&(args.len() as u64).to_le_bytes());
            for arg in args {
                serialize_at(arg, inner, out)?;
            }
        }
        Ty::Var(i) if matches!(place, Place::Def(n) if usize::try_from(*i).is_ok_and(|i| i < n)) => {
            out.push(9);
            out.extend_from_slice(&u64::from(*i).to_le_bytes());
        }
        Ty::Var(_) => {
            return Err(AotError::Unsupported(format!(
                "cannot emit a result type with a type variable in it, `{}`",
                redextape_core::ty::show(ty)
            )));
        }
        Ty::WithDefs(defs, root) if matches!(place, Place::Root) => {
            out.push(10);
            out.extend_from_slice(&(defs.len() as u64).to_le_bytes());
            for (name, def) in defs.iter() {
                serialize_str(name, out);
                let here = Place::Def(def.params.len());
                match &def.kind {
                    TyDefKind::Sum(variants) => {
                        out.push(0);
                        serialize_params(&def.params, out);
                        out.extend_from_slice(&(variants.len() as u64).to_le_bytes());
                        for (variant, fields) in variants {
                            serialize_str(variant, out);
                            out.extend_from_slice(&(fields.len() as u64).to_le_bytes());
                            for field in fields {
                                serialize_at(field, here, out)?;
                            }
                        }
                    }
                    TyDefKind::Record(fields) => {
                        out.push(1);
                        serialize_params(&def.params, out);
                        out.extend_from_slice(&(fields.len() as u64).to_le_bytes());
                        for (field, fty) in fields {
                            serialize_str(field, out);
                            serialize_at(fty, here, out)?;
                        }
                    }
                }
            }
            serialize_at(root, Place::Plain, out)?;
        }
        Ty::WithDefs(..) => {
            return Err(AotError::Unsupported("a declaration table stands inside a result type".into()));
        }
        Ty::Char => out.push(5),
        Ty::String => out.push(6),
        Ty::Int => out.push(11),
    }
    Ok(())
}

/// Append a declaration's parameter count and each parameter's name.
fn serialize_params(params: &[String], out: &mut Vec<u8>) {
    out.extend_from_slice(&(params.len() as u64).to_le_bytes());
    for p in params {
        serialize_str(p, out);
    }
}

/// Serialize the run configuration into the fixed little-endian layout the runtime reads back:
///
/// ```text
/// [0..8)   caps.steps  u64 LE
/// [8..16)  caps.stack  u64 LE
/// [16..24) caps.heap   u64 LE
/// [24..32) depth_cap   u64 LE
/// [32]     the program's language, one byte (see `redextape_native_rt::language_tag`)
/// [33..)   Ty, tag-encoded (see `serialize_ty`)
/// then     message count u64 LE, then per message its byte length u64 LE and its UTF-8
/// ```
///
/// The messages are the program's `fail` texts in pc order (`Program::fail_messages`), which the runtime
/// holds so the ordinal compiled code passes `rt_fail` names its text.
///
/// `caps.mem` is intentionally omitted: it bounds the reference interpreter's cloned-`Vec<RxmFrame>`
/// words and has no native analog (native recursion is bounded by `depth_cap` instead — see
/// `shared::native_depth_cap`).
fn serialize_config(
    caps: Caps,
    depth_cap: u64,
    language: Language,
    ty: &Ty,
    messages: &[String],
) -> Result<Vec<u8>, AotError> {
    let mut b = Vec::new();
    for w in [caps.steps, caps.stack, caps.heap, depth_cap] {
        b.extend_from_slice(&w.to_le_bytes());
    }
    b.push(language_tag(language));
    serialize_ty(ty, &mut b)?;
    b.extend_from_slice(&(messages.len() as u64).to_le_bytes());
    for m in messages {
        b.extend_from_slice(&(m.len() as u64).to_le_bytes());
        b.extend_from_slice(m.as_bytes());
    }
    Ok(b)
}

/// Compile `prog` to a host object file (`.o`) for `caps` at optimization level `opt`, recording
/// `ty` and `language` in the CONFIG blob so the standalone binary can print its result as the program's
/// language writes it. Returns the object bytes; never panics.
///
/// The object exports `main` (a shim calling `rt_run`), keeps each subroutine's label as its symbol (for
/// debuggability) unless it needs that name for itself, defines a local `redextape_config` data object,
/// and imports `rt_run` plus the `rt_*` runtime helpers — all resolved at link time. A `ty` with a type
/// variable, an over-cap register index, or a partition failure is returned as the corresponding
/// `AotError`, not a panic.
///
/// # Errors
/// - `AotError::Unsupported` — `ty` cannot be written as a runtime result type, or `prog` has a
///   register index at or past `MAX_REGISTERS`. Caller: reject the program before emission;
///   this is a property of `prog`/`ty`, not a transient failure.
/// - `AotError::Lower` — `analysis::partition` could not partition `prog` into disjoint
///   subroutines (see its own `# Errors`). Caller: `prog` is malformed; there is nothing to retry.
/// - `AotError::Codegen` — the shared Cranelift codegen (`codegen::translate_subroutine`) failed
///   translating a subroutine. Caller: treat as a compiler bug in `prog`'s lowering, not a
///   recoverable condition.
/// - `AotError::Object` — ISA setup or Cranelift `Module`/`ObjectBuilder` construction, symbol
///   declaration, or final `emit()` failed. Caller: usually an environment problem (unsupported
///   host ISA); retrying with the same inputs will not help.
pub fn emit_object(
    prog: &Program,
    caps: Caps,
    ty: &Ty,
    language: Language,
    opt: OptLevel,
) -> Result<Vec<u8>, AotError> {
    emit_object_calling(codegen::AOT_RT_RUN, prog, caps, ty, language, opt)
}

/// `emit_object` with `main` calling the runtime entry whose symbol is `entry`.
fn emit_object_calling(
    entry: &str,
    prog: &Program,
    caps: Caps,
    ty: &Ty,
    language: Language,
    opt: OptLevel,
) -> Result<Vec<u8>, AotError> {
    // Check the result type before building IR that could not be used.
    serialize_ty(ty, &mut Vec::new())?;

    // Reject an absurd register index BEFORE building any function (a billion-slot `Variable` bank
    // would attempt a multi-GB allocation whose failure aborts the process). `run_rxm`/the JIT guard
    // the same way; here it becomes `Unsupported` (a "not a value" outcome, out of oracle scope).
    if reg_over_cap(prog) {
        return Err(AotError::Unsupported("register index exceeds MAX_REGISTERS".into()));
    }
    let subs = crate::analysis::partition(prog).map_err(AotError::Lower)?;

    // Host ISA. `is_pic` (position-independent) is friendliest to the system linker across macOS and
    // Linux; the JIT sets it the other way (`false`, the value `JITModule` accepts on every host; see
    // `codegen::jit_flags`), so each driver states its own. `opt_level` goes through the SAME mapping
    // the JIT uses (`codegen::cranelift_opt_level`), so an object and a JIT run at the same `OptLevel`
    // share both the codegen (`codegen::define_all`, the loop the JIT runs) and the optimization
    // settings; only `is_pic` differs, so the emitted code is equivalent but not byte-for-byte
    // identical (PIC changes how globals and calls are addressed).
    let mut flags = settings::builder();
    flags.set("is_pic", "true").map_err(|e| AotError::Object(e.to_string()))?;
    flags.set("opt_level", codegen::cranelift_opt_level(opt)).map_err(|e| AotError::Object(e.to_string()))?;
    let isa_builder = cranelift_native::builder().map_err(|e| AotError::Object(e.to_string()))?;
    let isa = isa_builder.finish(settings::Flags::new(flags)).map_err(|e| AotError::Object(e.to_string()))?;
    let builder = ObjectBuilder::new(isa, "redextape_aot", cranelift_module::default_libcall_names())
        .map_err(|e| AotError::Object(e.to_string()))?;
    let mut module = ObjectModule::new(builder);

    let mut fbctx = cranelift_frontend::FunctionBuilderContext::new();
    let decls = codegen::define_all(&mut module, prog, &subs, &mut fbctx, |_, _, _| {}).map_err(|e| match e {
        DefineError::Codegen(m) => AotError::Codegen(m),
        DefineError::Module(e) => AotError::Object(e.to_string()),
    })?;

    // CONFIG data object: `caps` + the frame-size-aware `depth_cap` + `language` + the result `ty`.
    let depth_cap = native_depth_cap(prog, &subs, caps);
    let config = serialize_config(caps, depth_cap, language, ty, &prog.fail_messages())?;
    // `config` is `serialize_config`'s own output: 32 bytes of `Caps`/`depth_cap`, the language's tag,
    // the result type's tags (`serialize_ty`) and the program's `fail` texts, each a string literal in
    // its source with eight bytes of length — nowhere near `i64::MAX`. This is the compile-time
    // immediate `rt_run`'s ABI reads back as `config_len: u64` (ambient widening on the read side, not
    // a Rust-side check on this one).
    #[allow(clippy::cast_possible_wrap)]
    let config_len = config.len() as i64;
    let config_id = module
        .declare_data(codegen::AOT_CONFIG, Linkage::Local, false, false)
        .map_err(|e| AotError::Object(e.to_string()))?;
    let mut dd = DataDescription::new();
    dd.define(config.into_boxed_slice());
    module.define_data(config_id, &dd).map_err(|e| AotError::Object(e.to_string()))?;

    // `main` entry: `int main(int argc, char** argv) { return rt_run(&$main, &CONFIG, CONFIG_LEN); }`.
    let ptr = codegen::pointer_type(&module);
    let mut main_sig = Signature::new(module.isa().default_call_conv());
    main_sig.params.push(AbiParam::new(types::I32)); // argc (ignored)
    main_sig.params.push(AbiParam::new(ptr)); // argv (ignored)
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function(codegen::AOT_MAIN, Linkage::Export, &main_sig)
        .map_err(|e| AotError::Object(e.to_string()))?;

    // `rt_run(main_fn_ptr, config_ptr, config_len) -> i32`, an undefined import
    // (resolved by `link_executable`).
    let mut run_sig = Signature::new(module.isa().default_call_conv());
    run_sig.params.push(AbiParam::new(ptr)); // $main fn address
    run_sig.params.push(AbiParam::new(ptr)); // config address
    run_sig.params.push(AbiParam::new(types::I64)); // config length
    run_sig.returns.push(AbiParam::new(types::I32));
    let rt_run_id =
        module.declare_function(entry, Linkage::Import, &run_sig).map_err(|e| AotError::Object(e.to_string()))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    ctx.func.name = UserFuncName::user(0, main_id.as_u32());
    {
        let mut b = cranelift_frontend::FunctionBuilder::new(&mut ctx.func, &mut fbctx);
        let blk = b.create_block();
        b.append_block_params_for_function_params(blk);
        b.switch_to_block(blk);
        b.seal_block(blk);
        // The entry subroutine is always `entry == 0` ($main); take its address for `rt_run`.
        let inner_main = module.declare_func_in_func(decls.func_ids[&0], b.func);
        let main_addr = b.ins().func_addr(ptr, inner_main);
        let config_gv = module.declare_data_in_func(config_id, b.func);
        // `declare_data_in_func` yields a `Symbol`-kind global value; `symbol_value` materialises its
        // address (`InstBuilder` has no `global_value` instruction).
        let config_addr = b.ins().symbol_value(ptr, config_gv);
        let len_val = b.ins().iconst(types::I64, config_len);
        let run_ref = module.declare_func_in_func(rt_run_id, b.func);
        let call = b.ins().call(run_ref, &[main_addr, config_addr, len_val]);
        let code = b.inst_results(call)[0];
        b.ins().return_(&[code]);
        b.finalize(module.target_config());
    }
    module.define_function(main_id, &mut ctx).map_err(|e| AotError::Object(e.to_string()))?;
    module.clear_context(&mut ctx);

    let product = module.finish();
    product.emit().map_err(|e| AotError::Object(e.to_string()))
}

// --- Linking: the runtime's build, `cc` driver, platform-aware linker selection, strip ---
//
// `emit_object` above produces an *incomplete* object -- its `rt_*` calls are undefined imports.
// `link_executable` resolves them against `libredextape_native_rt.a` via the system `cc` driver,
// producing a runnable executable. Emitting an object needs nothing but this crate; linking needs a C
// compiler, `cargo` and the checkout, and says which is missing. See
// `docs/architecture.md#linking-an-executable`.

/// The program `name` names, as an absolute path: the file itself if `name` has a directory part, else the first
/// executable file of that name in `path`, a `PATH`'s value. A relative path is one from the caller's directory,
/// so it is made absolute here, before a program is run in another.
fn find_program(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let found = if crate::has_directory(name) {
        Some(PathBuf::from(name)).filter(|file| file.is_file())
    } else {
        std::env::split_paths(path?).map(|dir| dir.join(name)).find(|file| is_executable(file))
    }?;
    Some(std::path::absolute(&found).unwrap_or(found))
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(file: &Path) -> bool {
    file.is_file()
}

/// `find_program` on this process's `PATH`.
fn on_path(name: &str) -> Option<PathBuf> {
    find_program(name, std::env::var_os("PATH").as_deref())
}

/// The C compiler `cc` names, `CC`'s value, and the arguments after its name, as in `ccache gcc`. A value that names a
/// program whole is that program, so its path may have a space in it.
fn compiler(cc: &str) -> Result<(PathBuf, Vec<&str>), AotError> {
    if let Some(program) = on_path(cc) {
        return Ok((program, Vec::new()));
    }
    let mut words = cc.split_whitespace();
    let name = words.next().unwrap_or(cc);
    let program = on_path(name).ok_or_else(|| AotError::NoLinker(name.to_string()))?;
    Ok((program, words.collect()))
}

/// The program an environment variable names, whose value is `set`, or `default` if it is unset or empty.
/// A name that is not UTF-8 is looked for as it would be printed, and so reported as missing.
fn named_or(set: Option<OsString>, default: &str) -> String {
    set.filter(|name| !name.is_empty()).map_or_else(|| default.to_string(), |name| name.to_string_lossy().into_owned())
}

/// Which system linker to request via `cc`.
///
/// `REDEXTAPE_LINKER` overrides all three (see `selected_linker`). `Auto` is platform-aware; `Default` adds no
/// `-fuse-ld`, even where a faster linker than the compiler's own is present; `Named` pins an exact `-fuse-ld` value.
#[derive(Clone, Debug)]
pub enum LinkerChoice {
    Auto,
    Default,
    Named(String),
}

/// Options for `link_executable`.
#[derive(Clone, Debug)]
pub struct LinkOptions {
    pub linker: LinkerChoice,
    pub strip: bool,
}

impl Default for LinkOptions {
    fn default() -> Self {
        LinkOptions { linker: LinkerChoice::Auto, strip: false }
    }
}

/// Which linker to request via `-fuse-ld`, or `None` to add no `-fuse-ld` to what `CC` says.
///
/// Env `REDEXTAPE_LINKER` overrides `LinkOptions.linker` unconditionally (including over an explicit
/// `Named` choice) on any platform; `"default"`/empty means "no `-fuse-ld` override". Absent the env
/// override, `Auto` is platform-aware: on macOS the default `ld` (ld-prime) is fastest and the other
/// fast linkers (mold/wild) don't target Mach-O, so `Auto` is `None`; on Linux/ELF it prefers
/// mold > wild > lld, probing `$PATH` for whichever is present, and is `None` if none are.
/// It leaves a linker chosen in `cc_args`, the arguments of `CC`, alone.
fn selected_linker(opts: &LinkOptions, cc_args: &[&str]) -> Option<String> {
    if let Ok(v) = std::env::var("REDEXTAPE_LINKER") {
        return match v.as_str() {
            "default" | "" => None,
            other => Some(other.to_string()),
        };
    }
    match &opts.linker {
        LinkerChoice::Default => None,
        LinkerChoice::Named(n) => Some(n.clone()),
        LinkerChoice::Auto => {
            // A compiler takes the last `-fuse-ld` it is given, so one added here would silently replace the user's.
            let chosen_in_cc = cc_args.iter().any(|a| a.starts_with("-fuse-ld") || a.starts_with("--ld-path"));
            if chosen_in_cc || cfg!(target_os = "macos") {
                None // the user's choice, or ld-prime, which is fastest; don't override
            } else {
                ["mold", "wild", "lld"].into_iter().find(|n| on_path(n).is_some()).map(str::to_string)
            }
        }
    }
}

/// The staticlib built by `redextape-native-rt` that resolves `emit_object`'s `rt_*` imports.
const RT_STATICLIB: &str = "libredextape_native_rt.a";

/// The checkout this crate was compiled from: the workspace its manifest is in.
fn checkout() -> &'static Path {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    package.ancestors().nth(2).unwrap_or(package)
}

/// Build `redextape-native-rt` with its `link-names` feature in `checkout`, with the `cargo` that `CARGO` names
/// or the one on the `PATH`, and return where its staticlib is.
fn runtime_staticlib(checkout: &Path) -> Result<PathBuf, AotError> {
    build_runtime(&named_or(std::env::var_os("CARGO"), "cargo"), checkout)
}

/// `runtime_staticlib` with the `cargo` named. It runs every time, and a build that fails is an error whatever an
/// earlier one left on disk: a staticlib already there may be of other source or lack the `rt_*` names, and cargo
/// leaves a fresh one as it is.
fn build_runtime(cargo: &str, checkout: &Path) -> Result<PathBuf, AotError> {
    if !checkout.is_dir() {
        return Err(AotError::NoCheckout(checkout.to_path_buf()));
    }
    let program = on_path(cargo).ok_or_else(|| AotError::NoCargo(cargo.to_string()))?;
    let failed = |output: String| AotError::RuntimeBuild { checkout: checkout.to_path_buf(), output };
    let build = std::process::Command::new(&program)
        // A program calls the runtime in its innermost loops, so a dev build of it would make an executable slower
        // than a run under the JIT.
        .args(["build", "--release", "-p", "redextape-native-rt", "--features", "link-names"])
        // Named, so that a build target set in the environment or a cargo config cannot make the staticlib for
        // another platform than the object's.
        .args(["--target", env!("TARGET_TRIPLE")])
        .arg("--message-format=json-render-diagnostics")
        .current_dir(checkout)
        .output()
        .map_err(|e| failed(format!("`{}`: {e}", program.display())))?;
    if !build.status.success() {
        return Err(failed(failure_text(&program, &build)));
    }
    staticlib_named_in(&String::from_utf8_lossy(&build.stdout))
        .ok_or_else(|| failed(format!("`{}` did not say where `{RT_STATICLIB}` is", program.display())))
}

/// What a failed run of `program` said on stderr. Its status is added if it said nothing there or a signal ended
/// it, since its own words cannot tell of either, and what it wrote to stdout if stderr is blank.
fn failure_text(program: &Path, run: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&run.stderr).trim_end().to_string();
    let blank = stderr.trim().is_empty();
    if !blank && run.status.code().is_some() {
        return stderr;
    }
    let status = format!("`{}`: {}", program.display(), run.status);
    if !blank {
        return format!("{stderr}\n{status}");
    }
    format!("{status}\n{}", String::from_utf8_lossy(&run.stdout)).trim_end().to_string()
}

/// The staticlib's path in `messages`, cargo's JSON, one message to a line. Cargo names it whether this build made
/// it or found it fresh, and wherever the target directory is.
fn staticlib_named_in(messages: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .flat_map(|message| message["filenames"].as_array().cloned().unwrap_or_default())
        .filter_map(|name| name.as_str().map(PathBuf::from))
        .find(|path| path.file_name().is_some_and(|name| name == RT_STATICLIB))
}

/// Link an emitted object (`emit_object`'s output) into a runnable executable at `out`.
///
/// Builds the runtime staticlib in the checkout this crate was compiled from (`runtime_staticlib`),
/// writes `obj` next to `out`, under its whole name and `.o`, then invokes `cc` with the selected linker
/// (`selected_linker`); a `strip: true` option adds `-Wl,-s`. If a link with that
/// linker fails, it is tried once more without the `-fuse-ld` added here before giving up. Never panics:
/// each thing the link needs and does not have is an `AotError` of its own, checked in the order below once `out`
/// is known to name a file.
///
/// # Errors
/// - `AotError::NoLinker` — `$CC`, or `cc` if it is unset or empty, was not found. Caller: install a C toolchain,
///   or point `$CC` at one; there is nothing this function can fall back to.
/// - `AotError::NoCheckout` — the checkout is gone. Caller: compile this crate from one that stays.
/// - `AotError::NoCargo` — `$CARGO`, or `cargo` if it is unset or empty, was not found. Caller: install it.
/// - `AotError::RuntimeBuild` — cargo ran and the runtime did not build. Caller: the message carries
///   cargo's own stderr, or its status if it said nothing. A staticlib from an earlier build is never used in its place.
/// - `AotError::RuntimeChanged` — the link failed and the staticlib does not hold the entry this build
///   of `emit_object` calls: the runtime's source has changed since this crate was compiled. Caller:
///   compile this crate again.
/// - `AotError::Link` — `out` names no file, as `..` does not, writing `obj` next to it failed (disk/permissions), or
///   the link failed (and, if a `-fuse-ld` was added here, the retry without it failed too). Caller: the
///   message names `out`, or carries the underlying `io::Error` or `cc`'s own stderr, or its status if it
///   said nothing, whichever applies.
pub fn link_executable(obj: &[u8], out: &Path, opts: &LinkOptions) -> Result<(), AotError> {
    link_calling(codegen::AOT_RT_RUN, obj, out, opts)
}

/// `link_executable` for an object whose `main` calls the runtime entry whose symbol is `entry`.
fn link_calling(entry: &str, obj: &[u8], out: &Path, opts: &LinkOptions) -> Result<(), AotError> {
    let Some(name) = out.file_name() else {
        return Err(AotError::Link(format!("`{}` does not name a file", out.display())));
    };
    let cc = named_or(std::env::var_os("CC"), "cc");
    let (cc, cc_args) = compiler(&cc)?;
    let checkout = checkout();
    let staticlib = runtime_staticlib(checkout)?;

    // Write the object next to the output. `.o` goes after the whole name, extension and all: `demo.x` and
    // `demo.y` are two objects, and an output named `demo.o` is not its own.
    let mut obj_name = name.to_os_string();
    obj_name.push(".o");
    let obj_path = out.with_file_name(obj_name);
    std::fs::write(&obj_path, obj).map_err(|e| AotError::Link(e.to_string()))?;

    // Try the selected linker, then on failure what the compiler uses without it.
    let sel = selected_linker(opts, &cc_args);
    let sel_is_override = sel.is_some();
    let mut attempts: Vec<Option<String>> = vec![sel];
    if sel_is_override {
        attempts.push(None);
    }

    let mut last_err = String::new();
    for linker in attempts {
        let mut cmd = std::process::Command::new(&cc);
        cmd.args(&cc_args).arg(&obj_path).arg(&staticlib);
        if let Some(name) = &linker {
            cmd.arg(format!("-fuse-ld={name}"));
        }
        if opts.strip {
            cmd.arg("-Wl,-s");
        }
        if cfg!(target_os = "linux") {
            // Rust staticlibs need the C runtime deps; harmless where already implied.
            cmd.args(["-lpthread", "-ldl", "-lm"]);
            // GNU ld and lld keep the parts of the staticlib that nothing calls unless they are told not to.
            cmd.arg("-Wl,--gc-sections");
        }
        cmd.arg("-o").arg(out);
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => last_err = failure_text(&cc, &o),
            Err(e) => last_err = format!("`{}`: {e}", cc.display()),
        }
    }
    // Asked of the staticlib and not of the linker's words, which can name an entry in a failure of any kind: in a
    // path, or as the function another missing symbol is used in.
    if std::fs::read(&staticlib).is_ok_and(|archive| !holds(&archive, entry.as_bytes())) {
        return Err(AotError::RuntimeChanged(checkout.to_path_buf()));
    }
    Err(AotError::Link(last_err))
}

fn holds(archive: &[u8], name: &[u8]) -> bool {
    archive.windows(name.len()).any(|bytes| bytes == name)
}

#[cfg(all(test, feature = "cranelift"))]
mod tests {
    // Clippy's `allow-*-in-tests` keys (see `clippy.toml`) recognize a BARE `#[cfg(test)]` only, not
    // the feature-gated form this module needs, so the test exemption is restated here.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use cranelift_object::object::{Object, ObjectSymbol};
    use redextape_core::tm::{DEFAULT_CAPS, lower_rxm};
    use redextape_core::ty::Ty;
    use redextape_core::{desugar::desugar, parser::parse};

    /// Where the type starts in a CONFIG blob.
    const TYPE_AT: usize = 33;

    fn prog(src: &str) -> redextape_core::tm::Program {
        lower_rxm(&desugar(&parse(src).0.unwrap())).unwrap()
    }

    #[test]
    fn emits_a_valid_object_with_main_and_rt_run() {
        let bytes =
            emit_object(&prog("2 + 3"), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default()).unwrap();
        let obj = cranelift_object::object::File::parse(&*bytes).expect("valid object");
        let syms: Vec<String> = obj.symbols().filter_map(|s| s.name().ok().map(str::to_string)).collect();
        // `main` is defined/exported; the subroutine names are present (for debuggability); rt_run
        // is an undefined import to be linked later.
        assert!(syms.iter().any(|n| n == "main" || n == "_main"), "main symbol present: {syms:?}");
        assert!(syms.iter().any(|n| n.contains("$main")), "subroutine symbols kept: {syms:?}");
        let entry = redextape_native_rt::ENTRY_SYMBOL;
        assert!(syms.iter().any(|n| n.trim_start_matches('_') == entry), "{entry} import present: {syms:?}");
    }

    /// An object that calls another entry than the runtime in this checkout defines stands for one an older build
    /// of this crate emitted: it does not link, and the error says the checkout changed.
    #[test]
    fn an_object_from_before_the_runtime_changed_does_not_link() {
        if on_path("cc").is_none() {
            eprintln!("SKIP an_object_from_before_the_runtime_changed_does_not_link: no `cc` on PATH");
            return;
        }
        let stale = "rt_run_0000000000000000";
        let obj = emit_object_calling(stale, &prog("2 + 3"), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::O0)
            .unwrap();
        let dir = redextape_test_support::ScratchDir::new("aot-stale-runtime").unwrap();
        let out = dir.join("stale");
        match link_calling(stale, &obj, &out, &LinkOptions::default()) {
            Err(AotError::RuntimeChanged(d)) => assert_eq!(d, checkout()),
            other => panic!("expected RuntimeChanged, got {other:?}"),
        }
        assert!(!out.exists(), "a failed link leaves no executable");
    }

    /// A failure of any other kind keeps the linker's words, here with a path in them that reads like an entry's name.
    #[test]
    fn a_link_that_fails_for_another_reason_is_not_a_changed_runtime() {
        if on_path("cc").is_none() {
            eprintln!("SKIP a_link_that_fails_for_another_reason_is_not_a_changed_runtime: no `cc` on PATH");
            return;
        }
        let dir = redextape_test_support::ScratchDir::new("aot-out-is-a-directory").unwrap();
        let out = dir.join("rt_run_x");
        std::fs::create_dir(&out).unwrap();
        let obj =
            emit_object(&prog("2 + 3"), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default()).unwrap();
        match link_executable(&obj, &out, &LinkOptions::default()) {
            Err(AotError::Link(said)) => assert!(said.contains("rt_run_x"), "the linker's own words: {said}"),
            other => panic!("expected Link, got {other:?}"),
        }
    }

    /// Outputs that differ only in extension do not share an object file, and one named `*.o` is not its own.
    #[test]
    fn each_output_has_an_object_file_of_its_own() {
        if on_path("cc").is_none() {
            eprintln!("SKIP each_output_has_an_object_file_of_its_own: no `cc` on PATH");
            return;
        }
        let dir = redextape_test_support::ScratchDir::new("aot-object-names").unwrap();
        for (name, src) in [("demo.x", "1 + 1"), ("demo.y", "2 + 2"), ("demo.o", "3 + 3")] {
            let obj =
                emit_object(&prog(src), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default()).unwrap();
            link_executable(&obj, &dir.join(name), &LinkOptions::default()).unwrap();
            assert_eq!(std::fs::read(dir.join(format!("{name}.o"))).unwrap(), obj, "{name}");
        }
    }

    /// Refused before a compiler or a runtime is looked for, so no object is left in the directory above.
    #[test]
    fn an_output_that_names_no_file_is_refused() {
        let dir = redextape_test_support::ScratchDir::new("aot-no-file-name").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        match link_executable(&[], &dir.join("sub/.."), &LinkOptions::default()) {
            Err(AotError::Link(said)) => assert!(said.ends_with("sub/..` does not name a file"), "{said}"),
            other => panic!("expected Link, got {other:?}"),
        }
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["sub"]);
    }

    /// The staticlib holds all of core, and a program calls none of its parser. Not every linker leaves out what nothing
    /// calls unless it is asked to, and the compiler's own is one that may not.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_executable_holds_no_code_that_nothing_calls() {
        if on_path("cc").is_none() {
            eprintln!("SKIP an_executable_holds_no_code_that_nothing_calls: no `cc` on PATH");
            return;
        }
        let parser = "redextape_core6parser";
        let staticlib = std::fs::read(runtime_staticlib(checkout()).unwrap()).unwrap();
        assert!(holds(&staticlib, parser.as_bytes()), "the runtime has the parser to leave out");
        let dir = redextape_test_support::ScratchDir::new("aot-unused-code").unwrap();
        let out = dir.join("demo");
        let obj =
            emit_object(&prog("2 + 3"), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default()).unwrap();
        link_executable(&obj, &out, &LinkOptions { linker: LinkerChoice::Default, strip: false }).unwrap();
        let linked = std::fs::read(&out).unwrap();
        let linked = cranelift_object::object::File::parse(&*linked).unwrap();
        let names: Vec<&str> = linked.symbols().filter_map(|s| s.name().ok()).collect();
        assert!(names.contains(&redextape_native_rt::ENTRY_SYMBOL), "the names are there to read");
        let unused: Vec<_> = names.iter().filter(|name| name.contains(parser)).collect();
        assert!(unused.is_empty(), "{} names of the parser, such as {}", unused.len(), unused[0]);
    }

    /// A build that fails without a word still says how it ended.
    #[test]
    fn a_silent_failed_build_gives_its_status() {
        match build_runtime("false", checkout()) {
            Err(AotError::RuntimeBuild { output, .. }) => assert!(output.contains("exit status: 1"), "{output:?}"),
            other => panic!("expected RuntimeBuild, got {other:?}"),
        }
    }

    /// A build a signal ended says so after what it had printed, and one with a blank stderr gives its stdout.
    #[cfg(unix)]
    #[test]
    fn a_failed_build_says_what_its_own_words_leave_out() {
        use std::os::unix::process::ExitStatusExt;
        let text = |raw, stdout: &str, stderr: &str| {
            let status = std::process::ExitStatus::from_raw(raw);
            failure_text(
                Path::new("/bin/cargo"),
                &std::process::Output { status, stdout: stdout.into(), stderr: stderr.into() },
            )
        };
        let exit_1 = 1 << 8;
        assert_eq!(text(exit_1, "{}\n", "error: no\n"), "error: no");
        assert_eq!(text(exit_1, "", "\n"), "`/bin/cargo`: exit status: 1");
        assert_eq!(text(exit_1, "why\n", ""), "`/bin/cargo`: exit status: 1\nwhy");
        assert_eq!(text(9, "{}\n", "Compiling\n"), "Compiling\n`/bin/cargo`: signal: 9 (SIGKILL)");
    }

    /// A bare name is an executable on the `PATH` and not any file there, and what is found is absolute, since cargo
    /// runs in another directory than the one a relative entry is read from.
    #[test]
    fn a_program_is_found_as_an_absolute_path() {
        let scripts = Some(OsStr::new("no-such-directory:../../scripts"));
        let found = find_program("check-all.sh", scripts).unwrap();
        assert!(found.is_absolute() && found.ends_with("scripts/check-all.sh"), "{found:?}");
        assert_eq!(find_program("comment-budget.json", scripts), None, "not executable");
        assert_eq!(find_program("check-all.sh", None), None, "no `PATH`");
        let by_path = find_program("./build.rs", None).unwrap();
        assert!(by_path.is_absolute() && by_path.ends_with("build.rs"), "{by_path:?}");
        assert_eq!(find_program("./no-such-program", scripts), None);
    }

    /// Cargo puts a release build for a named target in `release` in a directory of the target's name, wherever the
    /// target directory is.
    #[test]
    fn the_runtime_is_a_release_build_for_the_target_this_crate_was() {
        let staticlib = runtime_staticlib(checkout()).unwrap();
        let place = Path::new(env!("TARGET_TRIPLE")).join("release").join(RT_STATICLIB);
        assert!(staticlib.ends_with(place), "{staticlib:?}");
        assert!(staticlib.is_file(), "{staticlib:?}");
    }

    #[test]
    fn an_empty_variable_names_no_program() {
        assert_eq!(named_or(None, "cc"), "cc");
        assert_eq!(named_or(Some(OsString::new()), "cc"), "cc");
        assert_eq!(named_or(Some("clang".into()), "cc"), "clang");
    }

    #[test]
    fn a_missing_checkout_is_named() {
        let dir = redextape_test_support::ScratchDir::new("aot-no-checkout").unwrap();
        let gone = dir.join("gone");
        // The checkout is checked before `cargo` is, so a machine with neither hears of the checkout.
        for built in [runtime_staticlib(&gone), build_runtime("no-such-cargo", &gone)] {
            assert!(matches!(&built, Err(AotError::NoCheckout(d)) if *d == gone), "{built:?}");
        }
    }

    /// A `cargo` that is not there is told apart from one that ran and failed, whose output is kept.
    #[test]
    fn a_missing_cargo_is_not_a_failed_build() {
        for cargo in ["no-such-cargo", "/no/such/cargo"] {
            let built = build_runtime(cargo, checkout());
            assert!(matches!(&built, Err(AotError::NoCargo(name)) if name == cargo), "{cargo}: {built:?}");
        }
        let dir = redextape_test_support::ScratchDir::new("aot-broken-checkout").unwrap();
        std::fs::write(dir.join("Cargo.toml"), "not a manifest").unwrap();
        match runtime_staticlib(dir.path()) {
            Err(AotError::RuntimeBuild { checkout, output }) => {
                assert_eq!(checkout, dir.path());
                assert!(output.contains("not a manifest"), "cargo's own words: {output}");
            }
            other => panic!("expected RuntimeBuild, got {other:?}"),
        }
    }

    /// `./build.rs` is a file here, in this crate's directory, and not in the checkout the build runs in, so it
    /// is found, and refused for being no program, only if a relative path is read from here.
    #[test]
    fn a_relative_cargo_is_read_from_the_callers_directory() {
        match build_runtime("./build.rs", checkout()) {
            Err(AotError::RuntimeBuild { output, .. }) => {
                let program = std::env::current_dir().unwrap().join("build.rs");
                assert!(output.contains(program.to_str().unwrap()), "names the program: {output}");
                assert!(output.contains("ermission denied"), "{output}");
            }
            other => panic!("expected RuntimeBuild, got {other:?}"),
        }
    }

    #[test]
    fn the_staticlib_is_the_one_cargo_names() {
        let messages = r#"{"reason":"compiler-artifact","target":{"name":"redextape_core"},"filenames":["/t/release/libredextape_core.rlib"]}
{"reason":"build-script-executed","out_dir":"/t/release/build/libredextape_native_rt.a"}
not json
{"reason":"compiler-artifact","target":{"name":"redextape_native_rt"},"filenames":["/t/release/libredextape_native_rt.rlib","/t/release/libredextape_native_rt.a"]}
{"reason":"build-finished","success":true}"#;
        assert_eq!(staticlib_named_in(messages), Some("/t/release/libredextape_native_rt.a".into()));
        assert_eq!(staticlib_named_in(r#"{"reason":"build-finished","success":true}"#), None);
    }

    /// The CLI prints each after `error: `, so a second line is indented to read as part of it.
    #[test]
    fn a_link_that_cannot_be_tried_says_what_is_missing() {
        let d = || PathBuf::from("/src/redextape");
        let texts = [
            (
                AotError::NoLinker("cc".into()),
                "no C compiler: `cc` is not on the `PATH`\n  \
                 linking an executable needs one; install it, or name another with `CC`",
            ),
            (
                AotError::NoLinker("/no/such/cc".into()),
                "no C compiler: `/no/such/cc` is not a file\n  \
                 linking an executable needs one; install it, or name another with `CC`",
            ),
            (
                AotError::NoCargo("cargo".into()),
                "`cargo` is not on the `PATH`\n  it builds the runtime an executable is linked with",
            ),
            (
                AotError::NoCargo("./cargo".into()),
                "`./cargo` is not a file\n  it builds the runtime an executable is linked with",
            ),
            (
                AotError::NoCheckout(d()),
                "the checkout this `redextape` was built from is gone: `/src/redextape`\n  \
                 the runtime an executable is linked with is built there",
            ),
            (
                AotError::RuntimeBuild { checkout: d(), output: "error: no such package".into() },
                "the runtime an executable is linked with did not build in `/src/redextape`:\nerror: no such package",
            ),
            (
                AotError::RuntimeChanged(d()),
                "the checkout `/src/redextape` has changed since this `redextape` was built, so its runtime no \
                 longer matches\n  build `redextape` again",
            ),
        ];
        for (error, text) in texts {
            assert_eq!(error.to_string(), text);
        }
    }

    #[test]
    fn rejects_a_result_type_with_a_type_variable() {
        // A type variable names no shape for the runtime to decode by: `Unsupported`, not a panic, at the top of
        // the type and inside a function's.
        for ty in [Ty::Var(0), Ty::Fun(vec![Ty::Var(0)], Box::new(Ty::Nat))] {
            let Err(AotError::Unsupported(why)) =
                emit_object(&prog("1 + 1"), DEFAULT_CAPS, &ty, Language::Redextape, OptLevel::default())
            else {
                panic!("{ty:?} emitted");
            };
            assert_eq!(why, "cannot emit a result type with a type variable in it, `t0`");
        }
    }

    /// The bytes `redextape-native-rt`'s `config_reads_a_function_type_back_whole` reads back.
    #[test]
    fn a_function_type_is_written_whole() {
        let ty = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat, Ty::Bool], Box::new(Ty::List(Box::new(Ty::Unit))))));
        let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &ty, &[]).unwrap();
        let mut want = vec![3u8, 4];
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[0, 1, 3, 2]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[TYPE_AT..], &want[..]);
    }

    /// A Char is tag 5 and a String tag 6, alone and inside the types around them; the bytes
    /// `redextape-native-rt`'s `config_reads_char_and_string_back` reads back.
    #[test]
    fn char_and_string_are_tags_5_and_6() {
        let ty = Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char))));
        let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &ty, &[]).unwrap();
        let mut want = vec![4u8];
        want.extend_from_slice(&1u64.to_le_bytes());
        want.extend_from_slice(&[6, 3, 5]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[TYPE_AT..], &want[..]);
    }

    /// The bytes `redextape-native-rt`'s `config_reads_a_tuple_type_back_whole` reads back: tag 7, the part
    /// count, then each part.
    #[test]
    fn a_tuple_type_is_written_whole() {
        let ty = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Tuple(vec![Ty::Bool, Ty::Unit])))]);
        let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &ty, &[]).unwrap();
        let mut want = vec![7u8];
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[0, 3, 7]);
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[1, 2]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[TYPE_AT..], &want[..]);
    }

    /// `Option<Nat>` with its declaration: tag 10, the table, then the root, tag 8. A field's parameter is tag 9 and its
    /// index. The bytes `redextape-native-rt`'s `config_reads_a_declared_type_back_whole` reads back.
    #[test]
    fn a_declared_type_is_written_with_its_table() {
        use redextape_core::ty::{TyDef, TyDefs};
        let s = |t: &str, out: &mut Vec<u8>| {
            out.extend_from_slice(&(t.len() as u64).to_le_bytes());
            out.extend_from_slice(t.as_bytes());
        };
        let def = TyDef {
            params: vec!["T".into()],
            kind: TyDefKind::Sum(vec![("None".into(), vec![]), ("Some".into(), vec![Ty::Var(0)])]),
        };
        let defs: TyDefs = [("Option".to_string(), def)].into_iter().collect();
        let root = Ty::Named("Option".into(), vec![Ty::Nat]);
        let ty = Ty::WithDefs(Box::new(defs.clone()), Box::new(root.clone()));
        let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &ty, &[]).unwrap();
        let mut want = vec![10u8];
        want.extend_from_slice(&1u64.to_le_bytes());
        s("Option", &mut want);
        want.push(0);
        want.extend_from_slice(&1u64.to_le_bytes());
        s("T", &mut want);
        want.extend_from_slice(&2u64.to_le_bytes());
        s("None", &mut want);
        want.extend_from_slice(&0u64.to_le_bytes());
        s("Some", &mut want);
        want.extend_from_slice(&1u64.to_le_bytes());
        want.push(9);
        want.extend_from_slice(&0u64.to_le_bytes());
        want.push(8);
        s("Option", &mut want);
        want.extend_from_slice(&1u64.to_le_bytes());
        want.push(0);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[TYPE_AT..], &want[..]);
        // A table stands only at the root, and a parameter only in a declaration's field.
        let nested = Ty::List(Box::new(ty));
        assert!(matches!(
            serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &nested, &[]),
            Err(AotError::Unsupported(_))
        ));
        let loose = Ty::WithDefs(Box::new(defs), Box::new(Ty::Named("Option".into(), vec![Ty::Var(0)])));
        assert!(matches!(
            serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &loose, &[]),
            Err(AotError::Unsupported(_))
        ));
    }

    #[test]
    fn a_record_declaration_writes_its_kind_and_named_fields() {
        use redextape_core::ty::TyDef;
        let def = TyDef { params: vec![], kind: TyDefKind::Record(vec![("x".into(), Ty::Bool)]) };
        let defs = Box::new([("P".into(), def)].into_iter().collect());
        let ty = Ty::WithDefs(defs, Box::new(Ty::Named("P".into(), vec![])));
        let config = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &ty, &[]).unwrap();
        let mut want = vec![10];
        want.extend(1u64.to_le_bytes()); // One declaration.
        want.extend(1u64.to_le_bytes());
        want.extend([b'P', 1]); // Declaration name and kind.
        want.extend(0u64.to_le_bytes()); // No type parameters.
        want.extend(1u64.to_le_bytes()); // One field.
        want.extend(1u64.to_le_bytes());
        want.extend([b'x', 1, 8]); // Field name, Bool, Named root.
        want.extend(1u64.to_le_bytes());
        want.push(b'P');
        want.extend(0u64.to_le_bytes()); // No type arguments.
        want.extend(0u64.to_le_bytes()); // No messages.
        assert_eq!(&config[TYPE_AT..], want);
    }

    #[test]
    fn aot_applies_the_declaration_field_depth_limit_before_emitting() {
        use redextape_core::ty::{TyDef, TyDefs};
        let with_field_at = |depth| {
            let field = (0..depth).fold(Ty::Nat, |t, _| Ty::List(Box::new(t)));
            let def =
                TyDef { params: vec![], kind: TyDefKind::Sum(vec![("Z".into(), vec![]), ("S".into(), vec![field])]) };
            let defs: TyDefs = [("N".into(), def)].into_iter().collect();
            Ty::WithDefs(Box::new(defs), Box::new(Ty::Named("N".into(), vec![])))
        };
        let program = prog("enum N { Z } N::Z");
        let emit = |depth| {
            emit_object(&program, DEFAULT_CAPS, &with_field_at(depth), Language::Redextape, OptLevel::default())
        };
        assert!(emit(64).is_ok());
        assert!(matches!(emit(65), Err(AotError::Unsupported(_))));
    }

    /// The object's half of the JIT's test of the same name. Beside a subroutine labelled `rt_cons` that
    /// takes `rt_cons`'s two words, the symbol `rt_cons` is still undefined, the link's to resolve; and
    /// a subroutine labelled as one of the object's own symbols emits.
    #[test]
    fn an_import_keeps_its_bare_name_when_a_subroutine_collides() {
        use redextape_core::core::BinOp;
        use redextape_core::tm::{Instr, Program, Reg};
        let labelled = |name: &str| Program {
            code: vec![
                Instr::Call(name.to_string()),
                Instr::Halt,
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                Instr::Ret,
            ],
            labels: vec![(name.to_string(), 2)],
        };
        let bytes = emit_object(&labelled("rt_cons"), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default())
            .unwrap();
        let obj = cranelift_object::object::File::parse(&*bytes).expect("valid object");
        let cons: Vec<bool> = obj
            .symbols()
            .filter(|s| matches!(s.name(), Ok("rt_cons" | "_rt_cons")))
            .map(|s| s.is_undefined())
            .collect();
        assert_eq!(cons, [true], "one `rt_cons`, and it is the import");
        for name in [codegen::AOT_MAIN, codegen::AOT_RT_RUN, codegen::AOT_CONFIG] {
            let emitted =
                emit_object(&labelled(name), DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::default());
            assert!(emitted.is_ok(), "a subroutine labelled `{name}`: {:?}", emitted.err());
        }
    }

    #[test]
    fn the_opt_level_reaches_the_cranelift_isa() {
        // `none` and `speed` must not produce byte-identical objects for a program with obvious
        // optimization headroom. If they do, the flag never reached the ISA builder, so without
        // this test the wiring could silently regress.
        let p = prog("fn twice(x){ x + x } twice(21)");
        let o0 = emit_object(&p, DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::O0).expect("O0 object");
        let o3 = emit_object(&p, DEFAULT_CAPS, &Ty::Nat, Language::Redextape, OptLevel::O3).expect("O3 object");
        assert_ne!(o0, o3, "opt_level did not reach the Cranelift ISA (O0 and O3 emitted identical objects)");
    }

    #[test]
    fn config_layout_is_fixed_little_endian() {
        // The blob the runtime reads back: caps.steps/stack/heap, depth_cap, the language's tag, the Ty
        // tag(s), then the message count.
        let caps = Caps { steps: 7, stack: 9, heap: 11, mem: 0 };
        let b = serialize_config(caps, 13, Language::Redextape, &Ty::List(Box::new(Ty::Nat)), &[]).unwrap();
        assert_eq!(&b[0..8], &7u64.to_le_bytes());
        assert_eq!(&b[8..16], &9u64.to_le_bytes());
        assert_eq!(&b[16..24], &11u64.to_le_bytes());
        assert_eq!(&b[24..32], &13u64.to_le_bytes());
        assert_eq!(b[32], 0); // redextape
        assert_eq!(&b[33..35], &[3u8, 0u8]); // List(Nat) = tag 3 then Nat = tag 0
        assert_eq!(&b[35..], &0u64.to_le_bytes()); // no messages
        for (language, tag) in [(Language::C, 1), (Language::Ml, 2)] {
            let other = serialize_config(caps, 13, language, &Ty::List(Box::new(Ty::Nat)), &[]).unwrap();
            assert_eq!(other[32], tag, "{language:?}");
            assert_eq!((&other[..32], &other[33..]), (&b[..32], &b[33..]), "{language:?}: only the tag differs");
        }
    }

    /// The bytes `redextape-native-rt`'s `config_reads_two_messages_back` reads back: after the type, the
    /// count, then each message's length and UTF-8, a `,`, `;`, `"` and a non-ASCII letter written as
    /// themselves. `emit_object` writes the program's own `fail` texts, in pc order.
    #[test]
    fn config_writes_the_fault_messages_after_the_type() {
        let messages = ["boom".to_string(), "a, b; \"c\" \u{e9}".to_string()];
        let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, &Ty::Nat, &messages).unwrap();
        let mut want = vec![0u8];
        want.extend_from_slice(&2u64.to_le_bytes());
        for m in &messages {
            want.extend_from_slice(&(m.len() as u64).to_le_bytes());
            want.extend_from_slice(m.as_bytes());
        }
        assert_eq!(&b[TYPE_AT..], &want[..]);
        let p = prog("fn pick(n) { if n == 0 { panic(\"zero\") } else { panic(\"one\") } } pick(1)");
        assert_eq!(p.fail_messages(), ["zero", "one"]);
    }

    #[test]
    fn int_is_tag_11_bare_and_in_compound_types() {
        use redextape_core::ty::{TyDef, TyDefs};
        let bytes_of = |ty: &Ty| {
            let b = serialize_config(DEFAULT_CAPS, 0, Language::Redextape, ty, &[]).unwrap();
            b[TYPE_AT..b.len() - 8].to_vec()
        };
        assert_eq!(bytes_of(&Ty::Int), vec![11]);
        assert_eq!(bytes_of(&Ty::List(Box::new(Ty::Int))), vec![3, 11]);
        let mut want_tuple = vec![7];
        want_tuple.extend_from_slice(&2u64.to_le_bytes());
        want_tuple.extend_from_slice(&[11, 1]);
        assert_eq!(bytes_of(&Ty::Tuple(vec![Ty::Int, Ty::Bool])), want_tuple);

        let rec = TyDef { params: vec![], kind: TyDefKind::Record(vec![("x".into(), Ty::Int)]) };
        let sum = TyDef { params: vec![], kind: TyDefKind::Sum(vec![("V".into(), vec![Ty::Int])]) };
        let defs: TyDefs = [("R".into(), rec), ("S".into(), sum)].into_iter().collect();
        let ty = Ty::WithDefs(
            Box::new(defs),
            Box::new(Ty::Tuple(vec![Ty::Named("R".into(), vec![]), Ty::Named("S".into(), vec![])])),
        );
        let mut want_with_defs = vec![10];
        want_with_defs.extend_from_slice(&2u64.to_le_bytes());
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.push(b'R');
        want_with_defs.push(1);
        want_with_defs.extend_from_slice(&0u64.to_le_bytes());
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.push(b'x');
        want_with_defs.push(11);
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.push(b'S');
        want_with_defs.push(0);
        want_with_defs.extend_from_slice(&0u64.to_le_bytes());
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.push(b'V');
        want_with_defs.extend_from_slice(&1u64.to_le_bytes());
        want_with_defs.push(11);
        want_with_defs.push(7);
        want_with_defs.extend_from_slice(&2u64.to_le_bytes());
        for name in *b"RS" {
            want_with_defs.push(8);
            want_with_defs.extend_from_slice(&1u64.to_le_bytes());
            want_with_defs.push(name);
            want_with_defs.extend_from_slice(&0u64.to_le_bytes());
        }
        assert_eq!(bytes_of(&ty), want_with_defs);
    }
}

/// Policy tests for linker selection (`selected_linker`, `LinkOptions`, `LinkerChoice`).
///
/// `REDEXTAPE_LINKER` is a process-global env var; `cargo test` runs a crate's tests in parallel
/// threads within one binary, so two tests mutating it concurrently could race and flake. Every test
/// that touches it acquires `ENV_LOCK` first via the `EnvVarGuard` RAII helper, which also removes
/// the var on drop (so it can't leak into other tests even if an assertion panics mid-test).
#[cfg(all(test, feature = "cranelift"))]
mod linker_policy_tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    // The guard is kept alive only for its `Drop` (releasing `ENV_LOCK`); its contents are never
    // read.
    struct EnvVarGuard(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
    impl EnvVarGuard {
        fn acquire() -> Self {
            // Recover from a poisoned lock (a prior guarded test panicking) rather than propagating
            // the poison -- the guarded section's own assertions are what should fail, not this.
            EnvVarGuard(ENV_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
        }
    }
    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            // SAFETY: serialized by `ENV_LOCK` (only one guard live at a time across the process).
            unsafe { std::env::remove_var("REDEXTAPE_LINKER") };
        }
    }

    #[test]
    fn linker_env_override_wins() {
        let _guard = EnvVarGuard::acquire();
        // SAFETY: serialized by `ENV_LOCK`; no other test observes `REDEXTAPE_LINKER` concurrently.
        unsafe { std::env::set_var("REDEXTAPE_LINKER", "lld") };
        assert_eq!(selected_linker(&LinkOptions::default(), &[]), Some("lld".to_string()));
        assert_eq!(selected_linker(&LinkOptions::default(), &["-fuse-ld=bfd"]), Some("lld".to_string()));
        unsafe { std::env::set_var("REDEXTAPE_LINKER", "default") };
        assert_eq!(selected_linker(&LinkOptions::default(), &[]), None); // "default" = no -fuse-ld
        unsafe { std::env::remove_var("REDEXTAPE_LINKER") };
    }

    #[test]
    fn auto_is_none_on_macos_named_is_explicit() {
        let _guard = EnvVarGuard::acquire();
        // Ensure a clean slate regardless of test order (the guard only clears on drop).
        // SAFETY: serialized by `ENV_LOCK`.
        unsafe { std::env::remove_var("REDEXTAPE_LINKER") };
        // Named always wins regardless of platform.
        let named = LinkOptions { linker: LinkerChoice::Named("mold".into()), strip: false };
        assert_eq!(selected_linker(&named, &[]), Some("mold".to_string()));
        assert_eq!(selected_linker(&named, &["-fuse-ld=bfd"]), Some("mold".to_string()));
        // `Auto` leaves a choice made in `CC` alone, wherever it stands among the arguments.
        for args in [&["-fuse-ld=bfd"][..], &["-m64", "--ld-path=/usr/bin/ld"]] {
            assert_eq!(selected_linker(&LinkOptions::default(), args), None, "{args:?}");
        }
        // `Auto` is `None` on macOS; on Linux it may probe (`PATH`-dependent, not
        // asserted here to avoid depending on the test machine's installed toolchain).
        if cfg!(target_os = "macos") {
            assert_eq!(selected_linker(&LinkOptions::default(), &[]), None);
        }
    }
}
