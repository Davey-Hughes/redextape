//! Ahead-of-time object emission: compile a first-order rxm `Program` to a host `.o`,
//! reusing the exact same `Module`-generic codegen the JIT drives (`codegen`), plus an emitted C
//! `main` entry and a CONFIG data blob.
//!
//! The object is *incomplete on its own*: its subroutines call the `rt_*` runtime helpers, which are
//! left as undefined imports to be resolved at link time against `libredextape_native_rt.a`.
//! `main` is a tiny shim that does nothing but `return rt_run(&$main, &CONFIG, CONFIG_LEN)` — the
//! runtime's `rt_run` sets up a `Runtime`, calls `$main`, and prints the decoded result
//! using the `Ty` and `Caps`/`depth_cap` recorded in the CONFIG blob. Splitting the driver logic into
//! `rt_run` (rather than emitting it as Cranelift IR here) keeps this emitter small and shares one
//! run/decode path with the rest of the runtime.
//!
//! # Debuggability
//! Subroutines are declared `Linkage::Local` (module-private) but their *names* (`$main`, each `fn`)
//! are retained in the object's symbol table — we do not strip — so a debugger/`nm` shows meaningful
//! frames. The smoke test asserts a `$main`-containing symbol survives. A subroutine whose label the
//! object needs for itself (`rt_tick`, `main`; see `codegen::declare_subroutines`) has the name Cranelift
//! gives a function without one, `.LfnN`.

use cranelift_codegen::ir::{AbiParam, InstBuilder, Signature, UserFuncName, types};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_module::{DataDescription, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

use redextape_core::tm::{Caps, Program};
use redextape_core::ty::{Ty, TyDefKind};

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
/// [32..)   Ty, tag-encoded (see `serialize_ty`)
/// then     message count u64 LE, then per message its byte length u64 LE and its UTF-8
/// ```
///
/// The messages are the program's `fail` texts in pc order (`Program::fail_messages`), which the runtime
/// holds so the ordinal compiled code passes `rt_fail` names its text.
///
/// `caps.mem` is intentionally omitted: it bounds the reference interpreter's cloned-`Vec<RxmFrame>`
/// words and has no native analog (native recursion is bounded by `depth_cap` instead — see
/// `shared::native_depth_cap`).
fn serialize_config(caps: Caps, depth_cap: u64, ty: &Ty, messages: &[String]) -> Result<Vec<u8>, AotError> {
    let mut b = Vec::new();
    for w in [caps.steps, caps.stack, caps.heap, depth_cap] {
        b.extend_from_slice(&w.to_le_bytes());
    }
    serialize_ty(ty, &mut b)?;
    b.extend_from_slice(&(messages.len() as u64).to_le_bytes());
    for m in messages {
        b.extend_from_slice(&(m.len() as u64).to_le_bytes());
        b.extend_from_slice(m.as_bytes());
    }
    Ok(b)
}

/// Compile `prog` to a host object file (`.o`) for `caps` at optimization level `opt`, recording
/// `ty` in the CONFIG blob so the standalone binary can print its result. Returns the object bytes;
/// never panics.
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
pub fn emit_object(prog: &Program, caps: Caps, ty: &Ty, opt: OptLevel) -> Result<Vec<u8>, AotError> {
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

    // CONFIG data object: `caps` + the frame-size-aware `depth_cap` + the result `ty`.
    let depth_cap = native_depth_cap(prog, &subs, caps);
    let config = serialize_config(caps, depth_cap, ty, &prog.fail_messages())?;
    // `config` is `serialize_config`'s own output: 32 bytes of `Caps`/`depth_cap` plus the result
    // type's tags (`serialize_ty`, one byte per node of the type and eight more per function, a type the
    // typechecker inferred from the program's source) and the program's `fail` texts, each a string
    // literal in that source with eight bytes of length — nowhere near `i64::MAX`. This is the
    // compile-time immediate `rt_run`'s ABI reads back as `config_len: u64` (ambient widening on the
    // read side, not a Rust-side check on this one).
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
    let rt_run_id = module
        .declare_function(codegen::AOT_RT_RUN, Linkage::Import, &run_sig)
        .map_err(|e| AotError::Object(e.to_string()))?;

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

// --- Linking: staticlib discovery, `cc` driver, platform-aware linker selection, strip ---
//
// `emit_object` above produces an *incomplete* object -- its `rt_*` calls are undefined imports.
// `link_executable` resolves them against `libredextape_native_rt.a` via the system `cc` driver,
// producing a runnable executable. This is best-effort: a missing `cc`, missing staticlib, or a
// failing link is a returned `AotError`, never a panic -- object emission is the always-works core,
// linking degrades gracefully on top of it.

/// True if `bin` is a regular file in some directory on `$PATH`, or (short-circuiting the `$PATH`
/// scan entirely) if `bin` is itself an absolute or relative path to a regular file. Without this,
/// an absolute/relative-path binary (e.g. `CC=/usr/bin/clang` or `REDEXTAPE_LINKER=/opt/ld/ld64`)
/// would spuriously fail the probe whenever `$PATH` is empty or scrubbed (a minimal/sandboxed
/// environment), even though the binary plainly exists at the given path.
fn on_path(bin: &str) -> bool {
    let path = std::path::Path::new(bin);
    if bin.contains(std::path::MAIN_SEPARATOR) {
        return path.is_file();
    }
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(bin).is_file()))
}

/// Which system linker to request via `cc`.
///
/// `Auto` is platform-aware (see `selected_linker`); `Default` forces the platform's default linker
/// (no `-fuse-ld`) even where a faster one is present; `Named` pins an exact `-fuse-ld` value.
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

/// Which linker to request via `-fuse-ld`, or `None` to use the platform default `cc` linker.
///
/// Env `REDEXTAPE_LINKER` overrides `LinkOptions.linker` unconditionally (including over an explicit
/// `Named` choice) on any platform; `"default"`/empty means "no `-fuse-ld` override". Absent the env
/// override, `Auto` is platform-aware: on macOS the default `ld` (ld-prime) is fastest and the other
/// fast linkers (mold/wild) don't target Mach-O, so `Auto` = default (`None`); on Linux/ELF it prefers
/// mold > wild > lld, probing `$PATH` for whichever is present, falling back to the platform default
/// if none are.
fn selected_linker(opts: &LinkOptions) -> Option<String> {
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
            if cfg!(target_os = "macos") {
                None // ld-prime is fastest; don't override
            } else {
                ["mold", "wild", "lld"].into_iter().find(|n| on_path(n)).map(str::to_string)
            }
        }
    }
}

/// The staticlib built by `redextape-native-rt` that resolves `emit_object`'s `rt_*` imports.
const RT_STATICLIB: &str = "libredextape_native_rt.a";

/// Locate `libredextape_native_rt.a` under the cargo target directory, after building
/// `redextape-native-rt` with its `link-names` feature.
///
/// The target dir is `$CARGO_TARGET_DIR` if set, else `{workspace-root}/target` where
/// workspace-root is this crate's manifest dir joined with `../..`. Prefers the `debug` profile
/// subdir over `release` (whichever exists; `debug` tried first, matching a plain `cargo build`).
/// A failed build is not an error by itself: `AotError::NoStaticlib` comes only when neither subdir
/// holds the staticlib after it. Total: every failure is a returned error, never a panic.
fn locate_staticlib() -> Result<std::path::PathBuf, AotError> {
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("target"),
        std::path::PathBuf::from,
    );

    // Built every time, not only when none is found: one already in place may lack the `rt_*` names
    // the object imports (a hand-run `--no-default-features` build leaves such a staticlib), and every
    // link against it would fail. Cargo leaves a fresh build as it is. A failure to spawn or complete
    // `cargo` leaves the search below to find what is there -- never a panic.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let _ = std::process::Command::new(cargo)
        .args(["build", "-p", "redextape-native-rt", "--features", "link-names"])
        .output();

    ["debug", "release"]
        .into_iter()
        .map(|p| target_dir.join(p).join(RT_STATICLIB))
        .find(|p| p.is_file())
        .ok_or(AotError::NoStaticlib)
}

/// Link an emitted object (`emit_object`'s output) into a runnable executable at `out`.
///
/// Writes `obj` to a temp `.o` file next to `out`, locates the runtime staticlib (building it
/// first), then invokes `cc` with the selected linker (`selected_linker`); a `strip: true` option
/// adds `-Wl,-s`. If the selected non-default linker fails, falls back to one retry with the
/// platform's default linker before giving up. Best-effort: a missing `cc`/linker/staticlib or a
/// failing link is a returned `AotError` (`NoLinker`/`NoStaticlib`/`Link`), never a panic.
///
/// # Errors
/// - `AotError::NoLinker` — no `cc` (or `$CC`) found on `$PATH`. Caller: install a C toolchain, or
///   point `$CC` at one; there is nothing this function can fall back to.
/// - `AotError::NoStaticlib` — `libredextape_native_rt.a` could not be found or built
///   (`locate_staticlib`). Caller: build `redextape-native-rt` first, or check `$CARGO_TARGET_DIR`.
/// - `AotError::Link` — writing `obj` to a temp `.o` next to `out` failed (disk/permissions), or
///   the selected linker ran and reported failure (and, if a non-default linker was selected, the
///   default-linker retry also failed too). Caller: the message carries the underlying `io::Error`
///   or `cc`'s own stderr, whichever applies.
pub fn link_executable(obj: &[u8], out: &std::path::Path, opts: &LinkOptions) -> Result<(), AotError> {
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".to_string());
    if !on_path(&cc) {
        return Err(AotError::NoLinker);
    }
    let staticlib = locate_staticlib()?;

    // Write the object next to the output.
    let obj_path = out.with_extension("o");
    std::fs::write(&obj_path, obj).map_err(|e| AotError::Link(e.to_string()))?;

    // Try the selected linker, then fall back to the default on failure.
    let sel = selected_linker(opts);
    let sel_is_override = sel.is_some();
    let mut attempts: Vec<Option<String>> = vec![sel];
    if sel_is_override {
        attempts.push(None); // fallback to default linker
    }

    let mut last_err = String::new();
    for linker in attempts {
        let mut cmd = std::process::Command::new(&cc);
        cmd.arg(&obj_path).arg(&staticlib);
        if let Some(name) = &linker {
            cmd.arg(format!("-fuse-ld={name}"));
        }
        if opts.strip {
            cmd.arg("-Wl,-s");
        }
        // Rust staticlibs need the C runtime deps; harmless where already implied.
        if cfg!(target_os = "linux") {
            cmd.args(["-lpthread", "-ldl", "-lm"]);
        }
        cmd.arg("-o").arg(out);
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => last_err = String::from_utf8_lossy(&o.stderr).into_owned(),
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(AotError::Link(last_err))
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

    fn prog(src: &str) -> redextape_core::tm::Program {
        lower_rxm(&desugar(&parse(src).0.unwrap())).unwrap()
    }

    #[test]
    fn emits_a_valid_object_with_main_and_rt_run() {
        let bytes = emit_object(&prog("2 + 3"), DEFAULT_CAPS, &Ty::Nat, OptLevel::default()).unwrap();
        let obj = cranelift_object::object::File::parse(&*bytes).expect("valid object");
        let syms: Vec<String> = obj.symbols().filter_map(|s| s.name().ok().map(str::to_string)).collect();
        // `main` is defined/exported; the subroutine names are present (for debuggability); rt_run
        // is an undefined import to be linked later.
        assert!(syms.iter().any(|n| n == "main" || n == "_main"), "main symbol present: {syms:?}");
        assert!(syms.iter().any(|n| n.contains("$main")), "subroutine symbols kept: {syms:?}");
        assert!(syms.iter().any(|n| n == "rt_run" || n == "_rt_run"), "rt_run import present: {syms:?}");
    }

    #[test]
    fn rejects_a_result_type_with_a_type_variable() {
        // A type variable names no shape for the runtime to decode by: `Unsupported`, not a panic, at the top of
        // the type and inside a function's.
        for ty in [Ty::Var(0), Ty::Fun(vec![Ty::Var(0)], Box::new(Ty::Nat))] {
            let Err(AotError::Unsupported(why)) = emit_object(&prog("1 + 1"), DEFAULT_CAPS, &ty, OptLevel::default())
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
        let b = serialize_config(DEFAULT_CAPS, 0, &ty, &[]).unwrap();
        let mut want = vec![3u8, 4];
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[0, 1, 3, 2]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[32..], &want[..]);
    }

    /// A Char is tag 5 and a String tag 6, alone and inside the types around them; the bytes
    /// `redextape-native-rt`'s `config_reads_char_and_string_back` reads back.
    #[test]
    fn char_and_string_are_tags_5_and_6() {
        let ty = Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char))));
        let b = serialize_config(DEFAULT_CAPS, 0, &ty, &[]).unwrap();
        let mut want = vec![4u8];
        want.extend_from_slice(&1u64.to_le_bytes());
        want.extend_from_slice(&[6, 3, 5]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[32..], &want[..]);
    }

    /// The bytes `redextape-native-rt`'s `config_reads_a_tuple_type_back_whole` reads back: tag 7, the part
    /// count, then each part.
    #[test]
    fn a_tuple_type_is_written_whole() {
        let ty = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Tuple(vec![Ty::Bool, Ty::Unit])))]);
        let b = serialize_config(DEFAULT_CAPS, 0, &ty, &[]).unwrap();
        let mut want = vec![7u8];
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[0, 3, 7]);
        want.extend_from_slice(&2u64.to_le_bytes());
        want.extend_from_slice(&[1, 2]);
        want.extend_from_slice(&0u64.to_le_bytes()); // no messages
        assert_eq!(&b[32..], &want[..]);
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
        let b = serialize_config(DEFAULT_CAPS, 0, &ty, &[]).unwrap();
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
        assert_eq!(&b[32..], &want[..]);
        // A table stands only at the root, and a parameter only in a declaration's field.
        let nested = Ty::List(Box::new(ty));
        assert!(matches!(serialize_config(DEFAULT_CAPS, 0, &nested, &[]), Err(AotError::Unsupported(_))));
        let loose = Ty::WithDefs(Box::new(defs), Box::new(Ty::Named("Option".into(), vec![Ty::Var(0)])));
        assert!(matches!(serialize_config(DEFAULT_CAPS, 0, &loose, &[]), Err(AotError::Unsupported(_))));
    }

    #[test]
    fn a_record_declaration_writes_its_kind_and_named_fields() {
        use redextape_core::ty::TyDef;
        let def = TyDef { params: vec![], kind: TyDefKind::Record(vec![("x".into(), Ty::Bool)]) };
        let defs = Box::new([("P".into(), def)].into_iter().collect());
        let ty = Ty::WithDefs(defs, Box::new(Ty::Named("P".into(), vec![])));
        let config = serialize_config(DEFAULT_CAPS, 0, &ty, &[]).unwrap();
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
        assert_eq!(&config[32..], want);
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
        let emit = |depth| emit_object(&program, DEFAULT_CAPS, &with_field_at(depth), OptLevel::default());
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
        let bytes = emit_object(&labelled("rt_cons"), DEFAULT_CAPS, &Ty::Nat, OptLevel::default()).unwrap();
        let obj = cranelift_object::object::File::parse(&*bytes).expect("valid object");
        let cons: Vec<bool> = obj
            .symbols()
            .filter(|s| matches!(s.name(), Ok("rt_cons" | "_rt_cons")))
            .map(|s| s.is_undefined())
            .collect();
        assert_eq!(cons, [true], "one `rt_cons`, and it is the import");
        for name in [codegen::AOT_MAIN, codegen::AOT_RT_RUN, codegen::AOT_CONFIG] {
            let emitted = emit_object(&labelled(name), DEFAULT_CAPS, &Ty::Nat, OptLevel::default());
            assert!(emitted.is_ok(), "a subroutine labelled `{name}`: {:?}", emitted.err());
        }
    }

    #[test]
    fn the_opt_level_reaches_the_cranelift_isa() {
        // `none` and `speed` must not produce byte-identical objects for a program with obvious
        // optimization headroom. If they do, the flag never reached the ISA builder, so without
        // this test the wiring could silently regress.
        let p = prog("fn twice(x){ x + x } twice(21)");
        let o0 = emit_object(&p, DEFAULT_CAPS, &Ty::Nat, OptLevel::O0).expect("O0 object");
        let o3 = emit_object(&p, DEFAULT_CAPS, &Ty::Nat, OptLevel::O3).expect("O3 object");
        assert_ne!(o0, o3, "opt_level did not reach the Cranelift ISA (O0 and O3 emitted identical objects)");
    }

    #[test]
    fn config_layout_is_fixed_little_endian() {
        // The blob the runtime reads back: caps.steps/stack/heap, depth_cap, the Ty tag(s), then the
        // message count.
        let caps = Caps { steps: 7, stack: 9, heap: 11, mem: 0 };
        let b = serialize_config(caps, 13, &Ty::List(Box::new(Ty::Nat)), &[]).unwrap();
        assert_eq!(&b[0..8], &7u64.to_le_bytes());
        assert_eq!(&b[8..16], &9u64.to_le_bytes());
        assert_eq!(&b[16..24], &11u64.to_le_bytes());
        assert_eq!(&b[24..32], &13u64.to_le_bytes());
        assert_eq!(&b[32..34], &[3u8, 0u8]); // List(Nat) = tag 3 then Nat = tag 0
        assert_eq!(&b[34..], &0u64.to_le_bytes()); // no messages
    }

    /// The bytes `redextape-native-rt`'s `config_reads_two_messages_back` reads back: after the type, the
    /// count, then each message's length and UTF-8, a `,`, `;`, `"` and a non-ASCII letter written as
    /// themselves. `emit_object` writes the program's own `fail` texts, in pc order.
    #[test]
    fn config_writes_the_fault_messages_after_the_type() {
        let messages = ["boom".to_string(), "a, b; \"c\" \u{e9}".to_string()];
        let b = serialize_config(DEFAULT_CAPS, 0, &Ty::Nat, &messages).unwrap();
        let mut want = vec![0u8];
        want.extend_from_slice(&2u64.to_le_bytes());
        for m in &messages {
            want.extend_from_slice(&(m.len() as u64).to_le_bytes());
            want.extend_from_slice(m.as_bytes());
        }
        assert_eq!(&b[32..], &want[..]);
        let p = prog("fn pick(n) { if n == 0 { panic(\"zero\") } else { panic(\"one\") } } pick(1)");
        assert_eq!(p.fail_messages(), ["zero", "one"]);
    }

    #[test]
    fn int_is_tag_11_bare_and_in_compound_types() {
        use redextape_core::ty::{TyDef, TyDefs};
        let bytes_of = |ty: &Ty| {
            let b = serialize_config(DEFAULT_CAPS, 0, ty, &[]).unwrap();
            b[32..b.len() - 8].to_vec()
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
        assert_eq!(selected_linker(&LinkOptions::default()), Some("lld".to_string()));
        unsafe { std::env::set_var("REDEXTAPE_LINKER", "default") };
        assert_eq!(selected_linker(&LinkOptions::default()), None); // "default" = no -fuse-ld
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
        assert_eq!(selected_linker(&named), Some("mold".to_string()));
        // Auto on macOS selects the default (None); on Linux it may probe (`on_path`-dependent, not
        // asserted here to avoid depending on the test machine's installed toolchain).
        if cfg!(target_os = "macos") {
            assert_eq!(selected_linker(&LinkOptions::default()), None);
        }
    }
}
