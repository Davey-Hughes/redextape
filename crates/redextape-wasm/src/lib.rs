//! The `#[wasm_bindgen]` surface. Marshalling only — every decision lives in `session.rs`; see that
//! module's header for why.
//!
//! NO PANIC MAY CROSS THIS BOUNDARY. A Rust panic under wasm is an abort that poisons the module —
//! there is no unwinding to catch it — so every fallible export returns `Result<_, JsValue>`.
//! `console_error_panic_hook` is installed for legibility if one ever escapes, not as a strategy.

// Test code is exempt from `pedantic`, for the reason `clippy.toml` gives for the
// unwrap/expect/panic set: an assertion is a deliberate panic, and a probe that casts a `u64` step
// count to `f64` to print a ratio is not a defect. `cfg_attr` rather than a module-level attribute
// on each of this crate's inline `#[cfg(test)] mod tests` (in `session.rs` and in this file) —
// under `--all-targets` each lib compiles twice, and `cfg(test)` holds only in the test-harness
// pass, so production warnings still surface from the other one.
#![cfg_attr(test, allow(clippy::pedantic))]

mod session;

use redextape_core::flags::View;
use redextape_core::language::{Currying, Language, Options};
use redextape_core::tm::EncodingKind;
use redextape_core::tm::rxm::Caps;
use redextape_wire::to_value;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

/// A compiled program: its Core, its λ leg, and the rxm and TM legs ensured so far, each under its flag set's
/// key. `compile` ensures the default pair and `compileCore` none. Owns the cursors; every method below reads
/// or advances them.
#[wasm_bindgen]
pub struct Session(session::Session);

/// `compile(src, encoding, width?, language?, currying?)` -> `{ diagnostics: Diagnostic[], session: Session | null }`.
///
/// BUILT WITH `js_sys::Object` RATHER THAN SERIALIZED WHOLE, because the two halves cross the boundary
/// differently and cannot both go through serde: `diagnostics` is plain data, while `session` is an
/// exported class whose Rust value stays on this side of the wall with only a handle going over.
/// `serde_wasm_bindgen` has no way to place that handle inside a serialized object, which is what
/// `js-sys` is in the dependency table for.
///
/// An unknown `encoding`, `language` (an LSP id, absent meaning redextape) or `currying` (`curried` or `all-at-once`,
/// absent meaning curried) is an error rather than a silent default, and a `width` (absent or `null` fits one) outside `fieldWidths()` an error rather than a TM leg declined as too
/// large to build, which would be a claim about the program rather than about the request.
///
/// # Errors
///
/// Returns `Err` when `encoding`, `width`, `language` or `currying` is not one `compile` accepts; the JS caller
/// receives a thrown string naming the value it sent (`unknown encoding "..."`, `width ... is not one of
/// fieldWidths()`, `unknown language "..."`, `unknown currying "..."`). A `to_value`/`Reflect::set` marshalling failure is also possible in principle but not
/// expected for the types this crate marshals; either way it crosses as a thrown JS exception.
#[allow(clippy::needless_pass_by_value, reason = "wasm-bindgen takes no `Option<&str>`")]
#[wasm_bindgen]
pub fn compile(
    src: &str,
    encoding: &str,
    width: Option<u32>,
    language: Option<String>,
    currying: Option<String>,
) -> Result<JsValue, JsValue> {
    let language = source_language(language.as_deref())?;
    let options = source_options(currying.as_deref())?;
    compiled(encoding, width, |kind, width| session::Session::compile_at(language, options, src, kind, width))
}

/// `compileWithCaps(src, encoding, width, steps, stack?, heap?, mem?, language?, currying?)`: `compile` with the TM and rxm runs'
/// step caps at `steps`, and the rxm run's stack, heap and saved-frame memory caps at `stack`, `heap` and `mem`, each
/// at its default when absent; the clif stepper takes the rxm caps, so it stops where they say too. No product module
/// calls it: tests do, to reach a cap stop in a few thousand steps, or a full stack, heap or frames cap in a few calls
/// where the defaults take a hundred thousand frames or millions of cells.
///
/// # Errors
///
/// As `compile`'s.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, reason = "one argument per JS parameter")]
#[wasm_bindgen(js_name = compileWithCaps)]
pub fn compile_with_caps(
    src: &str,
    encoding: &str,
    width: Option<u32>,
    steps: u32,
    stack: Option<u32>,
    heap: Option<u32>,
    mem: Option<u32>,
    language: Option<String>,
    currying: Option<String>,
) -> Result<JsValue, JsValue> {
    let language = source_language(language.as_deref())?;
    let options = source_options(currying.as_deref())?;
    let (caps, stepped) = session::Session::step_caps(u64::from(steps));
    let rxm_caps = Caps {
        stack: stack.map_or(stepped.stack, u64::from),
        heap: heap.map_or(stepped.heap, u64::from),
        mem: mem.map_or(stepped.mem, u64::from),
        ..stepped
    };
    compiled(encoding, width, |kind, width| {
        session::Session::compile_with_caps(language, options, src, kind, width, caps, rxm_caps)
    })
}

/// The language an LSP id names, absent being redextape; an unknown id is an error naming it.
fn source_language(id: Option<&str>) -> Result<Language, JsValue> {
    match id {
        None => Ok(Language::Redextape),
        Some(id) => Language::from_lsp_id(id).ok_or_else(|| JsValue::from_str(&format!("unknown language {id:?}"))),
    }
}

/// The parse options a currying mode names, absent being curried; an unknown mode is an error naming it. A
/// mode changes only rxML source, so it is accepted beside any language.
fn source_options(currying: Option<&str>) -> Result<Options, JsValue> {
    match currying {
        None => Ok(Options::default()),
        Some(name) => Currying::parse(name)
            .map(|currying| Options { currying })
            .ok_or_else(|| JsValue::from_str(&format!("unknown currying {name:?}"))),
    }
}

/// `compile`'s checks of `encoding` and `width`, then what `build` compiles as the object `compile` returns.
fn compiled(
    encoding: &str,
    width: Option<u32>,
    build: impl FnOnce(EncodingKind, Option<usize>) -> session::Compiled,
) -> Result<JsValue, JsValue> {
    let kind =
        EncodingKind::parse(encoding).ok_or_else(|| JsValue::from_str(&format!("unknown encoding {encoding:?}")))?;
    let width = match width {
        None => None,
        Some(w) => Some(
            usize::try_from(w)
                .ok()
                .filter(|w| session::FIELD_WIDTHS.contains(w))
                .ok_or_else(|| JsValue::from_str(&format!("width {w} is not one of fieldWidths()")))?,
        ),
    };
    compiled_to_js(build(kind, width))
}

fn compiled_to_js(compiled: session::Compiled) -> Result<JsValue, JsValue> {
    let out = js_sys::Object::new();
    let diagnostics = to_value(&compiled.diagnostics)?;
    js_sys::Reflect::set(&out, &JsValue::from_str("diagnostics"), &diagnostics)?;
    let handle = match compiled.session {
        Some(s) => JsValue::from(Session(s)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("session"), &handle)?;
    Ok(out.into())
}

/// `analyze(src, language?, currying?)` -> `Diagnostic[]`, `language` and `currying` read as `compile` reads them.
///
/// THE LINT PATH, and the reason it is not `compile`: see `session::analyze`.
///
/// # Errors
///
/// Returns `Err` when `language` is not an LSP id or `currying` not a mode, as `compile` does, or if `to_value` cannot marshal the
/// diagnostics list to a JS value, which is not expected for the types this crate marshals.
#[allow(clippy::needless_pass_by_value, reason = "wasm-bindgen takes no `Option<&str>`")]
#[wasm_bindgen]
pub fn analyze(src: &str, language: Option<String>, currying: Option<String>) -> Result<JsValue, JsValue> {
    to_value(&session::analyze(source_language(language.as_deref())?, source_options(currying.as_deref())?, src))
}

/// `encodings()` -> every encoding name `compile` accepts, in `EncodingKind::ALL`'s declaration order.
///
/// EXPORTED RATHER THAN HARDCODED IN THE UI. A TypeScript array of names would be a second authoritative
/// registry, which is what `encoding_kinds!` exists to prevent, and one the Rust compiler could not check.
/// Generated from the same rows as `ALL`, `name` and `parse`, so a third encoding reaches a TM view's encoding
/// choices with no TypeScript edit; the examples' outcome manifest, `EXAMPLE_ENCODINGS` in `web/src/examples.ts`,
/// must be edited for it, and the browser `examples.test.ts` fails until it is.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the name list to a JS value; not expected for the
/// types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen]
pub fn encodings() -> Result<JsValue, JsValue> {
    to_value(&EncodingKind::ALL.iter().map(|k| k.name()).collect::<Vec<_>>())
}

/// `fieldWidths()` -> every width `compile` pins, narrowest first.
///
/// EXPORTED RATHER THAN HARDCODED IN THE UI, for `encodings()`'s reason: a TypeScript range would be a second copy
/// of core's width bounds that nothing checks. Read off the same `FIELD_WIDTHS` `compile` checks a width against.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the list to a JS value; not expected for the types this crate
/// marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen(js_name = fieldWidths)]
pub fn field_widths() -> Result<JsValue, JsValue> {
    to_value(&session::FIELD_WIDTHS.collect::<Vec<_>>())
}

/// `tokenClasses()` -> every `TokenClass` variant's name, in declaration order.
///
/// THE INDEX IS THE DISCRIMINANT, which is the whole reason this exists. `linkIndex` ships span
/// classes as a `Uint8Array` of discriminants rather than as 48,332 interned strings, and a
/// TypeScript array that disagreed about the order would mis-colour every span past the disagreement
/// with nothing failing. `types.ts` asserts its own `TOKEN_CLASSES` against this at startup.
///
/// Same argument as `encodings()` one layer over: a list of names in another language is a second
/// authoritative registry that not even the compiler is watching.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the name list to a JS value; not expected for the
/// types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen(js_name = tokenClasses)]
pub fn token_classes() -> Result<JsValue, JsValue> {
    to_value(&redextape_core::analysis::token_class_names())
}

/// `captureClasses()` -> `[languageId, [captureName, TokenClass][]][]`.
///
/// EXPORTED RATHER THAN MIRRORED IN TYPESCRIPT, for the reason `tokenClasses()` gives directly above:
/// a table in another language is a second authoritative registry that not even the compiler is
/// watching. This one is worse than most, because the six tables **disagree** on four capture names
/// — `@function`, `@variable.parameter`, `@label.reference` and `@type.builtin` — so a hand copy that
/// merged them would colour an rxm mnemonic as an identifier and nothing in either language would notice.
///
/// AN ARRAY OF PAIRS RATHER THAN AN OBJECT, because `serde-wasm-bindgen` marshals a Rust map to a JS
/// `Map` rather than to a plain object: a consumer that wrote `tables[languageId]` against a `Map`
/// would read `undefined` and never be told why. An array of tuples cannot be mistaken for an index,
/// so the consumer builds whichever one it wants.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the tables to a JS value; not expected for the
/// types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen(js_name = captureClasses)]
pub fn capture_classes() -> Result<JsValue, JsValue> {
    let tables: Vec<(&str, Vec<(&str, redextape_core::analysis::TokenClass)>)> =
        redextape_core::capture_map::CAPTURE_MAPS
            .iter()
            .map(|m| (m.language_id, m.rows.iter().map(|(n, c)| (*n, *c)).collect()))
            .collect();
    to_value(&tables)
}

/// The lowering's tape names, in tape order. The EIGHTH export.
///
/// EXPORTED RATHER THAN HARDCODED, for the reason `encodings()` gives: a TypeScript array of names is
/// a second authoritative registry that not even the compiler is watching. Five unlabeled tape rows
/// are unreadable, so the UI needs names; this is where they come from.
///
/// A CONSUMER MUST NOT TREAT ITS LENGTH AS EVERY MACHINE'S TAPE COUNT. These name the tapes THIS
/// compiler emits, and `tmProgram().tapes` is the count for the machine in hand. Label tape `i` with
/// `names[i]` when one exists and positionally otherwise — see `TAPE_NAMES`' own doc.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the name list to a JS value; not expected for the
/// types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen(js_name = tapeNames)]
pub fn tape_names() -> Result<JsValue, JsValue> {
    to_value(&redextape_core::tm::TAPE_NAMES)
}

/// `parseFlags(view, line)` -> `{ ok: true, key, rxm_key, opt_bits, encoding, field_width, cranelift, target }`
/// or `{ ok: false, kind, ... }` with no `bigint` fields.
///
/// Uses `serialize_maps_as_objects(true)` because `#[serde(flatten)]` and `#[serde(tag = "kind")]`
/// emit serde maps, which `to_value` would otherwise marshal as JS `Map` instances instead of plain
/// objects.
///
/// # Errors
///
/// Returns `Err` only if `serde_wasm_bindgen` fails to marshal the parsed flag result.
#[wasm_bindgen(js_name = parseFlags)]
pub fn parse_flags(view: &str, line: &str) -> Result<JsValue, JsValue> {
    let s = serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true).serialize_maps_as_objects(true);
    Ok(session::parse_view_flags(view, line).serialize(&s)?)
}

/// `compileCore(src, language?, currying?)` -> `{ diagnostics: Diagnostic[], session: Session | null }`,
/// building Core and λ once with no rxm or TM legs materialized until requested.
///
/// # Errors
///
/// Returns `Err` when `language` or `currying` is unknown, or if assembling the returned object fails.
#[allow(clippy::needless_pass_by_value, reason = "wasm-bindgen takes no `Option<&str>`")]
#[wasm_bindgen(js_name = compileCore)]
pub fn compile_core(src: &str, language: Option<String>, currying: Option<String>) -> Result<JsValue, JsValue> {
    let language = source_language(language.as_deref())?;
    let options = source_options(currying.as_deref())?;
    compiled_to_js(session::Session::compile_core_with_caps(
        language,
        options,
        src,
        redextape_core::tm::TM_DEFAULT_CAPS,
        redextape_core::tm::rxm::DEFAULT_CAPS,
    ))
}

/// `compileCoreWithCaps(src, steps, stack?, heap?, mem?, language?, currying?)`: `compileCore` with
/// explicit TM/rxm caps captured for legs ensured later.
///
/// # Errors
///
/// As `compileCore`'s.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, reason = "one argument per JS parameter")]
#[wasm_bindgen(js_name = compileCoreWithCaps)]
pub fn compile_core_with_caps(
    src: &str,
    steps: u32,
    stack: Option<u32>,
    heap: Option<u32>,
    mem: Option<u32>,
    language: Option<String>,
    currying: Option<String>,
) -> Result<JsValue, JsValue> {
    let language = source_language(language.as_deref())?;
    let options = source_options(currying.as_deref())?;
    let (caps, stepped) = session::Session::step_caps(u64::from(steps));
    let rxm_caps = Caps {
        stack: stack.map_or(stepped.stack, u64::from),
        heap: heap.map_or(stepped.heap, u64::from),
        mem: mem.map_or(stepped.mem, u64::from),
        ..stepped
    };
    compiled_to_js(session::Session::compile_core_with_caps(language, options, src, caps, rxm_caps))
}

/// Either of `session.rs`'s error types as the string its `Display` gives. The ONE conversion every fallible method
/// below shares, so no method invents its own wording and none of them can panic instead.
///
/// TAKES THE ERROR BY VALUE, AND NOT BECAUSE IT NEEDS TO CONSUME IT: this is used as a bare
/// function item at its call sites below (`.map_err(err)`), which requires
/// `FnOnce(E) -> JsValue` — a `&E`-taking version does not satisfy that and
/// would force a closure (`.map_err(|e| err(&e))`) at every one.
#[allow(clippy::needless_pass_by_value)]
fn err<E: std::fmt::Display>(e: E) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// `window` as `method`, the JS name of the export that was handed it, takes it: its error opens with that name.
fn parse_rxm_window(method: &str, window: JsValue) -> Result<redextape_core::viewmodel::RxmWindow, JsValue> {
    serde_wasm_bindgen::from_value(window).map_err(|e| JsValue::from_str(&format!("{method}: not an RxmWindow: {e}")))
}

fn clif_input_to_js(input: Option<session::ClifInputRef<'_>>) -> Result<JsValue, JsValue> {
    let Some(input) = input else { return Ok(JsValue::NULL) };
    let s = serde_wasm_bindgen::Serializer::new()
        .serialize_missing_as_null(true)
        .serialize_large_number_types_as_bigints(true);
    Ok(input.serialize(&s)?)
}

fn owners_to_js(v: &[i32]) -> js_sys::Int32Array {
    js_sys::Int32Array::from(v)
}

/// A `TreeAt` as `{ step, refused, kind, left, right, name, hint, link, names, nextRedex, contractum }`.
///
/// **TYPED ARRAYS, BUILT BY HAND, FOR `linkIndex`'s REASON** (see that method's doc): a 20,000-node tree
/// through `serde_wasm_bindgen` is 20,000 objects per column, where this is one buffer per column, and
/// buffers transfer from the worker without a copy.
///
/// `refused` is the term's node count when it exceeded the budget, and every column is then empty;
/// otherwise it is `null`. `nextRedex` and `contractum` are node indices or `null`.
// `u64 as f64` IS EXACT HERE: a step count is bounded by `MAX_REDUCTION_STEPS` (5,000,000) and a
// refusal's node count by what a budget can be compared against; both sit far below 2^53, where an
// `f64` stops representing every integer.
#[allow(clippy::cast_precision_loss)]
fn tree_to_js(at: &session::TreeAt) -> Result<JsValue, JsValue> {
    use redextape_core::viewmodel::{LambdaTree, TreeAnswer};
    let empty = LambdaTree::default();
    let (tree, refused) = match &at.answer {
        TreeAnswer::Tree(t) => (t, JsValue::NULL),
        TreeAnswer::Refused { nodes } => (&empty, JsValue::from_f64(*nodes as f64)),
    };
    let names = js_sys::Array::new();
    for n in &tree.names {
        names.push(&JsValue::from_str(n));
    }
    let index = |v: Option<u32>| v.map_or(JsValue::NULL, |n| JsValue::from_f64(f64::from(n)));
    let out = js_sys::Object::new();
    let set = |k: &str, v: &JsValue| js_sys::Reflect::set(&out, &JsValue::from_str(k), v);
    set("step", &JsValue::from_f64(at.step as f64))?;
    set("refused", &refused)?;
    set("kind", &js_sys::Uint8Array::from(&tree.kind[..]))?;
    set("left", &js_sys::Uint32Array::from(&tree.left[..]))?;
    set("right", &js_sys::Uint32Array::from(&tree.right[..]))?;
    set("name", &js_sys::Uint32Array::from(&tree.name[..]))?;
    set("hint", &js_sys::Uint32Array::from(&tree.hint[..]))?;
    set("link", &js_sys::Uint32Array::from(&tree.link[..]))?;
    set("names", &names)?;
    set("nextRedex", &index(tree.next_redex))?;
    set("contractum", &index(tree.contractum))?;
    Ok(out.into())
}

#[wasm_bindgen]
impl Session {
    /// Whether this rxML program was lowered curried and the lowering split a function of several
    /// parameters or a call of several arguments, or the program names a library function such as
    /// `List.map`, whose library is built curried: `false` all at once, and for every other language.
    #[wasm_bindgen(js_name = loweredCurried)]
    #[must_use]
    pub fn lowered_curried(&self) -> bool {
        self.0.lowered_curried
    }

    // --- the λ leg ----------------------------------------------------------------------------

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status to a JS value; not expected for the
    /// types this crate marshals.
    #[wasm_bindgen(js_name = lambdaStatus)]
    pub fn lambda_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.lambda_status())
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent — check `lambdaStatus().available` (and read
    /// `.reason`) before stepping. No `to_value` call is involved: the return type is a bare `bool`.
    #[wasm_bindgen(js_name = stepLambda)]
    pub fn step_lambda(&mut self) -> Result<bool, JsValue> {
        self.0.step_lambda().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent — check `lambdaStatus().available` first. Also
    /// propagates a `to_value` marshalling failure, structurally possible but not expected for the
    /// types this crate marshals.
    #[wasm_bindgen(js_name = lambdaState)]
    pub fn lambda_state(&self, byte_budget: usize) -> Result<JsValue, JsValue> {
        let st = self.0.lambda_state(byte_budget).map_err(err)?;
        to_value(&st)
    }

    /// `lambdaTree(step, nodeBudget)` -> the term at `step` (clamped to the run, and up to what
    /// `forgetLambdaBefore` kept) as typed arrays; see `tree_to_js` for the shape. `u32` and widened, for
    /// `raiseLambdaCap`'s reason.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent, or if assembling the object fails. A term over
    /// `nodeBudget` is NOT an error: it answers with `refused` set.
    #[wasm_bindgen(js_name = lambdaTree)]
    pub fn lambda_tree(&self, step: u32, node_budget: usize) -> Result<JsValue, JsValue> {
        tree_to_js(&self.0.lambda_tree(u64::from(step), node_budget).map_err(err)?)
    }

    /// `u32` RATHER THAN THE `u64` THE CURSOR TAKES, widened here. wasm-bindgen maps `u64` to JS
    /// `bigint`, so a `u64` parameter would make §5.1's `raiseLambdaCap(extra: number)` a `bigint` at
    /// the call site and force every caller to write `BigInt(n)`. Nothing is lost: the raise is
    /// ADDITIVE and saturating, so a caller wanting more than 4.29e9 extra steps calls it twice.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent. Raising a cap that was not hit is harmless
    /// (`raise_lambda_cap` is additive), so this only ever fires for a session with no λ leg at all.
    #[wasm_bindgen(js_name = raiseLambdaCap)]
    pub fn raise_lambda_cap(&mut self, extra: u32) -> Result<(), JsValue> {
        self.0.raise_lambda_cap(u64::from(extra)).map_err(err)
    }

    /// Back to step 0 under compile's cap.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent.
    #[wasm_bindgen(js_name = rewindLambda)]
    pub fn rewind_lambda(&mut self) -> Result<(), JsValue> {
        self.0.rewind_lambda().map_err(err)
    }

    /// Drop the λ checkpoints no tree from `step` on needs, keeping step 0's for `rewindLambda`. `u32` and
    /// widened, for `raiseLambdaCap`'s reason.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent.
    #[wasm_bindgen(js_name = forgetLambdaBefore)]
    pub fn forget_lambda_before(&mut self, step: u32) -> Result<(), JsValue> {
        self.0.forget_lambda_before(u64::from(step)).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent — check `lambdaStatus().available` first. An
    /// unfinished run is NOT an error: it decodes as `Decoded::Unfinished`, not a throw.
    #[wasm_bindgen(js_name = lambdaValue)]
    pub fn lambda_value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.lambda_value().map_err(err)?)
    }

    /// `u32` and widened, for the reason `raiseLambdaCap` above records: wasm-bindgen maps `u64` to
    /// JS `bigint`, and §5.1 writes every count as `number`. A caller wanting a chunk larger than
    /// 4.29e9 steps is asking for a freeze, not a chunk.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's λ leg is absent — check `lambdaStatus().available` first. A
    /// budget that runs out mid-run is NOT an error: the returned status distinguishes `Running` from
    /// `Ended`, so the caller knows whether to call again.
    #[wasm_bindgen(js_name = runLambda)]
    pub fn run_lambda(&mut self, budget: u32) -> Result<JsValue, JsValue> {
        let st = self.0.run_lambda(u64::from(budget)).map_err(err)?;
        to_value(&st)
    }

    // --- keyed leg lifecycle ------------------------------------------------------------------

    /// Parse `flags_line` for `view` (`"rxm"`, `"clif"`, `"llvm"`, or `"asm"`), ensure its rxm
    /// lowering and leg exist, and return the canonical `rxm_key`. A key that already has a leg keeps
    /// it, its cursor where it stands: `rewindRxmFor` puts it back at step 0.
    ///
    /// # Errors
    ///
    /// Returns `Err` for an unknown view, `"tm"`, or any flag parse error.
    #[wasm_bindgen(js_name = ensureRxmFor)]
    pub fn ensure_rxm_for(&mut self, view: &str, flags_line: &str) -> Result<String, JsValue> {
        let view = View::parse(view).ok_or_else(|| err(session::EnsureError::NotOverRxm { view: view.to_owned() }))?;
        self.0.ensure_rxm_for(view, flags_line).map_err(err)
    }

    /// Parse `flags_line` for `"tm"`, ensure its lowering and TM leg exist, and return the canonical
    /// `tm_key`. A key that already has a leg keeps it, its cursor where it stands: `rewindTmFor` puts
    /// it back at step 0.
    ///
    /// # Errors
    ///
    /// Returns `Err` on any flag parse error.
    #[wasm_bindgen(js_name = ensureTm)]
    pub fn ensure_tm(&mut self, flags_line: &str) -> Result<String, JsValue> {
        self.0.ensure_tm(flags_line).map_err(err)
    }

    /// Remove the keyed rxm leg and drop its lowering once no remaining leg uses it.
    #[wasm_bindgen(js_name = dropRxm)]
    pub fn drop_rxm(&mut self, key: &str) {
        self.0.drop_rxm(key);
    }

    /// Remove the keyed TM leg and drop its lowering once no remaining leg uses it.
    #[wasm_bindgen(js_name = dropTm)]
    pub fn drop_tm(&mut self, key: &str) {
        self.0.drop_tm(key);
    }

    /// The dense `i32` owner table for `key`'s rxm instructions (`-1` for none).
    #[wasm_bindgen(js_name = rxmOwnerFor)]
    #[must_use]
    pub fn rxm_owner_for(&self, key: &str) -> js_sys::Int32Array {
        owners_to_js(self.0.rxm_owner_for(key))
    }

    /// The dense `i32` owner table for `key`'s TM states (`-1` for none).
    #[wasm_bindgen(js_name = tmOwnerFor)]
    #[must_use]
    pub fn tm_owner_for(&self, key: &str) -> js_sys::Int32Array {
        owners_to_js(self.0.tm_owner_for(key))
    }

    // --- keyed TM leg -------------------------------------------------------------------------

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` fails to marshal the status.
    #[wasm_bindgen(js_name = tmStatusFor)]
    pub fn tm_status_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_status_for(key))
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = tmCompileCappedFor)]
    pub fn tm_compile_capped_for(&self, key: &str) -> Result<bool, JsValue> {
        self.0.tm_compile_capped_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = tmProgramFor)]
    pub fn tm_program_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_program_for(key).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = stepTmFor)]
    pub fn step_tm_for(&mut self, key: &str) -> Result<bool, JsValue> {
        self.0.step_tm_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = tmStateFor)]
    pub fn tm_state_for(&self, key: &str, radius: usize) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_state_for(key, radius).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent/declined or `tape` is out of range.
    #[wasm_bindgen(js_name = tapeSliceFor)]
    pub fn tape_slice_for(&self, key: &str, tape: usize, from: usize, to: usize) -> Result<JsValue, JsValue> {
        to_value(&self.0.tape_slice_for(key, tape, from, to).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = raiseTmCapFor)]
    pub fn raise_tm_cap_for(&mut self, key: &str, extra_steps: u32, extra_cells: u32) -> Result<(), JsValue> {
        self.0.raise_tm_cap_for(key, u64::from(extra_steps), u64::from(extra_cells)).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = rewindTmFor)]
    pub fn rewind_tm_for(&mut self, key: &str) -> Result<(), JsValue> {
        self.0.rewind_tm_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s TM leg is absent or declined.
    #[wasm_bindgen(js_name = tmValueFor)]
    pub fn tm_value_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_value_for(key).map_err(err)?)
    }

    // --- keyed rxm leg ------------------------------------------------------------------------

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` fails to marshal the status.
    #[wasm_bindgen(js_name = rxmStatusFor)]
    pub fn rxm_status_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_status_for(key))
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = rxmCompileCappedFor)]
    pub fn rxm_compile_capped_for(&self, key: &str) -> Result<bool, JsValue> {
        self.0.rxm_compile_capped_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = rxmProgramFor)]
    pub fn rxm_program_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_program_for(key).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = stepRxmFor)]
    pub fn step_rxm_for(&mut self, key: &str) -> Result<bool, JsValue> {
        self.0.step_rxm_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent/declined or `window` is malformed.
    #[wasm_bindgen(js_name = rxmStateFor)]
    pub fn rxm_state_for(&self, key: &str, window: JsValue) -> Result<JsValue, JsValue> {
        let window = parse_rxm_window("rxmStateFor", window)?;
        to_value(&self.0.rxm_state_for(key, window).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = raiseRxmCapFor)]
    pub fn raise_rxm_cap_for(&mut self, key: &str, extra_steps: u32) -> Result<(), JsValue> {
        self.0.raise_rxm_cap_for(key, u64::from(extra_steps)).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = rewindRxmFor)]
    pub fn rewind_rxm_for(&mut self, key: &str) -> Result<(), JsValue> {
        self.0.rewind_rxm_for(key).map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when `key`'s rxm leg is absent or declined.
    #[wasm_bindgen(js_name = rxmValueFor)]
    pub fn rxm_value_for(&self, key: &str) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_value_for(key).map_err(err)?)
    }

    /// # Errors
    ///
    /// Returns `Err` only if `serde_wasm_bindgen` fails to marshal the input.
    #[wasm_bindgen(js_name = clifInputFor)]
    pub fn clif_input_for(&self, key: &str) -> Result<JsValue, JsValue> {
        clif_input_to_js(self.0.clif_input_for(key))
    }

    // --- the TM leg ---------------------------------------------------------------------------

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status to a JS value; not expected for the
    /// types this crate marshals.
    #[wasm_bindgen(js_name = tmStatus)]
    pub fn tm_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_status())
    }

    /// `tmCompileCapped()` -> `boolean`. Whether compile's TM run stopped at a step or cells cap, so that the step
    /// line writes `tmStatus().total_steps`, where it stopped and not the run's length, as `of T+`.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent — check `tmStatus().available` first.
    #[wasm_bindgen(js_name = tmCompileCapped)]
    pub fn tm_compile_capped(&self) -> Result<bool, JsValue> {
        self.0.tm_compile_capped().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent — check `tmStatus().available` first.
    #[wasm_bindgen(js_name = tmProgram)]
    pub fn tm_program(&self) -> Result<JsValue, JsValue> {
        let p = self.0.tm_program().map_err(err)?;
        to_value(&p)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent — check `tmStatus().available` first. No
    /// `to_value` call is involved: the return type is a bare `bool`.
    #[wasm_bindgen(js_name = stepTm)]
    pub fn step_tm(&mut self) -> Result<bool, JsValue> {
        self.0.step_tm().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent — check `tmStatus().available` first.
    #[wasm_bindgen(js_name = tmState)]
    pub fn tm_state(&self, radius: usize) -> Result<JsValue, JsValue> {
        let st = self.0.tm_state(radius).map_err(err)?;
        to_value(&st)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent, or when `tape` names a tape the machine does
    /// not have — the thrown message carries both the requested index and the machine's actual tape
    /// count, so the caller can tell which failure it hit (and can read the count from
    /// `tmProgram().tapes` up front to avoid the second case).
    #[wasm_bindgen(js_name = tapeSlice)]
    pub fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<JsValue, JsValue> {
        let cells = self.0.tape_slice(tape, from, to).map_err(err)?;
        to_value(&cells)
    }

    /// `u32` and widened, for the reason `raiseLambdaCap` above records.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent. Raising a cap that was not hit is harmless
    /// (both caps are additive), so this only ever fires for a session with no TM leg at all.
    #[wasm_bindgen(js_name = raiseTmCap)]
    pub fn raise_tm_cap(&mut self, extra_steps: u32, extra_cells: u32) -> Result<(), JsValue> {
        self.0.raise_tm_cap(u64::from(extra_steps), u64::from(extra_cells)).map_err(err)
    }

    /// Back to step 0 under compile's caps.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent.
    #[wasm_bindgen(js_name = rewindTm)]
    pub fn rewind_tm(&mut self) -> Result<(), JsValue> {
        self.0.rewind_tm().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's TM leg is absent — check `tmStatus().available` first. A
    /// capped (not-yet-halted) machine is NOT an error: it decodes as `Decoded::Unfinished`.
    #[wasm_bindgen(js_name = tmValue)]
    pub fn tm_value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_value().map_err(err)?)
    }

    // --- the rxm leg --------------------------------------------------------------------------

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status to a JS value; not expected for the
    /// types this crate marshals.
    #[wasm_bindgen(js_name = rxmStatus)]
    pub fn rxm_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_status())
    }

    /// `rxmCompileCapped()` -> `boolean`. Whether compile's rxm run stopped at its step cap, so that the step line
    /// writes `rxmStatus().total_steps` as `of T+`; a stack, heap or memory cap is an end, and answers `false`.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent — check `rxmStatus().available` first.
    #[wasm_bindgen(js_name = rxmCompileCapped)]
    pub fn rxm_compile_capped(&self) -> Result<bool, JsValue> {
        self.0.rxm_compile_capped().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent — check `rxmStatus().available` first.
    #[wasm_bindgen(js_name = rxmProgram)]
    pub fn rxm_program(&self) -> Result<JsValue, JsValue> {
        let p = self.0.rxm_program().map_err(err)?;
        to_value(&p)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent — check `rxmStatus().available` first. No
    /// `to_value` call is involved: the return type is a bare `bool`.
    #[wasm_bindgen(js_name = stepRxm)]
    pub fn step_rxm(&mut self) -> Result<bool, JsValue> {
        self.0.step_rxm().map_err(err)
    }

    /// `rxmState(window)` -> `RxmState`, where `window` is an `RxmWindow` — `{ locals, args, frames, cells,
    /// boxes, result }`, each a count.
    ///
    /// **ONE OBJECT RATHER THAN SIX NUMBERS**, read with `serde_wasm_bindgen::from_value`: six positional
    /// counts are six chances to transpose two, and the names say which bound is which at the call site.
    /// Deserializing it is marshalling, which is why it happens here and not in `session.rs`.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent, and when `window` is not an `RxmWindow` — a
    /// missing field, or a count that is not a non-negative integer — with the deserializer's message.
    #[wasm_bindgen(js_name = rxmState)]
    pub fn rxm_state(&self, window: JsValue) -> Result<JsValue, JsValue> {
        let window = parse_rxm_window("rxmState", window)?;
        let st = self.0.rxm_state(window).map_err(err)?;
        to_value(&st)
    }

    /// `u32` and widened, for the reason `raiseLambdaCap` above records.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent. Raising the cap on a run it cannot resume is
    /// harmless, so this only ever fires for a session with no rxm leg at all.
    #[wasm_bindgen(js_name = raiseRxmCap)]
    pub fn raise_rxm_cap(&mut self, extra_steps: u32) -> Result<(), JsValue> {
        self.0.raise_rxm_cap(u64::from(extra_steps)).map_err(err)
    }

    /// Back to step 0 under compile's caps.
    ///
    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent.
    #[wasm_bindgen(js_name = rewindRxm)]
    pub fn rewind_rxm(&mut self) -> Result<(), JsValue> {
        self.0.rewind_rxm().map_err(err)
    }

    /// # Errors
    ///
    /// Returns `Err` when this session's rxm leg is absent — check `rxmStatus().available` first. A run
    /// with no end yet is NOT an error, and neither is a fault: they decode as `Decoded::Unfinished` and
    /// `Decoded::Fault`.
    #[wasm_bindgen(js_name = rxmValue)]
    pub fn rxm_value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_value().map_err(err)?)
    }

    /// `clifInput()` -> `{ program, ty, caps, language } | null`: the rxm program, its type, compile's rxm caps and
    /// the session's LSP id, which a CLIF session is built from; `null` when the rxm leg is absent.
    ///
    /// **NOT THROUGH `to_value`**, whose serializer refuses a `u64` of 2^53 or more, and an `li` can load any
    /// word. This one writes every `u64` as a `BigInt`, and every `usize` too, since serde writes a `usize` as a
    /// `u64`. It writes `None` as `null`, `to_value`'s rule, so the boundary still has one rule for `None`.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `serde_wasm_bindgen` cannot marshal the input; not expected, since a `BigInt` holds
    /// any 64-bit number.
    #[wasm_bindgen(js_name = clifInput)]
    pub fn clif_input(&self) -> Result<JsValue, JsValue> {
        clif_input_to_js(self.0.clif_input())
    }

    // --- the reference leg --------------------------------------------------------------------

    /// BLOCKS ITS CALLER FOR UP TO 5,000,000 INTERPRETER STEPS, and cannot be chunked — see
    /// `session::evaluate` for why `eval` has no resumable form. `evaluateWithBudget` is how a caller
    /// bounds that.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the decoded result; not expected for the
    /// types this crate marshals. The interpreter's own failure modes (budget exhaustion, a value past
    /// a limit on printing) are not errors here — they arrive as `Decoded::Fault`/
    /// `Decoded::TooLargeToPrint`.
    #[wasm_bindgen]
    pub fn evaluate(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.evaluate())
    }

    /// `evaluateWithBudget(budget)` -> `Decoded`, where an exhausted budget arrives as a `Fault`.
    ///
    /// `u32` and widened, for the reason `raiseLambdaCap` above records.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the decoded result; not expected for the
    /// types this crate marshals. An exhausted budget is not an error — see this function's own doc above: it
    /// arrives as a tagged `Fault`.
    #[wasm_bindgen(js_name = evaluateWithBudget)]
    pub fn evaluate_with_budget(&self, budget: u32) -> Result<JsValue, JsValue> {
        to_value(&self.0.evaluate_with_budget(u64::from(budget)))
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the result; not expected for the types this
    /// crate marshals. A node with no recorded span answers `None` (JS `null`), not a throw.
    #[wasm_bindgen(js_name = sourceSpan)]
    pub fn source_span(&self, node: u32) -> Result<JsValue, JsValue> {
        to_value(&self.0.source_span(node))
    }

    /// `baseLinkIndex(byteBudget)` -> the Core source nodes and initial λ text/spans/nodes with empty
    /// `tmOwner` and `rxmOwner`, which the app fills per leg from `tmOwnerFor` and `rxmOwnerFor`.
    ///
    /// # Errors
    ///
    /// As `linkIndex`'s.
    #[wasm_bindgen(js_name = baseLinkIndex)]
    pub fn base_link_index(&self, byte_budget: usize) -> Result<JsValue, JsValue> {
        link_index_to_js(&self.0.base_link_index(byte_budget))
    }

    /// `linkIndex(byteBudget)` -> the columnar step-0 link index for the default compile legs.
    ///
    /// COLUMNAR, BUILT BY HAND, NOT THROUGH SERDE. `serde_wasm_bindgen` would produce arrays of objects, and
    /// the measurement says no: `list60`'s index is 552 KB that way against ~220 KB as typed arrays. The app
    /// asks for `baseLinkIndex`, which crosses in the same columns, on every 300 ms typing pause, so this
    /// crosses often. Typed arrays are also transferable, which a structured clone of 48,332 objects is not.
    ///
    /// This is `web/src/state-table.ts`'s row-index trade — one `Int32Array` rather than an object per
    /// row — applied to every leg at once. `tmOwner` and `rxmOwner` are two columns of one kind, an
    /// owner per state and an owner per instruction, `-1` for none, and `owners_to_js` builds both.
    ///
    /// # Errors
    ///
    /// `self.0.link_index` itself is infallible. What CAN fail here is assembling the returned object:
    /// every `js_sys::Reflect::set` call in `link_index_to_js` is fallible in principle (a hostile `Proxy`
    /// trap, say), and that function propagates any of those with `?` rather than swallowing them.
    #[wasm_bindgen(js_name = linkIndex)]
    pub fn link_index(&self, byte_budget: usize) -> Result<JsValue, JsValue> {
        link_index_to_js(&self.0.link_index(byte_budget))
    }
}

// EVERY `usize as u32` BELOW IS THE IDENTITY, NOT A TRUNCATION, ON THE ONLY TARGET THIS FUNCTION
// EVER RUNS ON. `#[wasm_bindgen]`'s generated glue and `js_sys`'s typed-array calls execute only
// compiled to `wasm32-unknown-unknown`: `Cargo.toml`'s `[lib]` comment says `rlib` exists solely so
// `cargo test` can link `session.rs` natively, while `cdylib` — what `wasm-pack` actually builds
// and a browser runs — is wasm32-only. `usize` is 32 bits there, bit-for-bit identical to `u32`, so
// every cast in this function is a no-op on the only target it executes on. This is not merely an
// argument from target width; the crate is structured so it is also true operationally — this
// file's own header states every branch lives in `session.rs`, tested natively, BECAUSE `lib.rs`'s
// glue (this function included) cannot be exercised outside a browser.
// `crates/redextape-wasm/tests/browser.rs` says the same from the test side (its module doc: that
// tier does not run under `cargo test`), and `.forgejo/workflows/ci.yml`'s browser job says it again
// ("`#[wasm_bindgen]`'s generated glue ... only execute[s] in a browser"). The lint still fires
// because clippy also lints the `rlib` build, which targets the host's 64-bit `usize` — a target this
// function is never actually run compiled for. The lengths cast here (span and node counts, the two
// owner columns) carry no separate numeric bound of their own; the bound that matters is this one, on
// the target, not on the value.
#[allow(clippy::cast_possible_truncation)]
fn link_index_to_js(index: &redextape_core::viewmodel::LinkIndex) -> Result<JsValue, JsValue> {
    let n_spans = index.lambda_spans.len();
    let span_start = js_sys::Uint32Array::new_with_length(n_spans as u32);
    let span_end = js_sys::Uint32Array::new_with_length(n_spans as u32);
    let span_class = js_sys::Uint8Array::new_with_length(n_spans as u32);
    for (i, (span, class)) in index.lambda_spans.iter().enumerate() {
        let i = i as u32;
        span_start.set_index(i, span.start as u32);
        span_end.set_index(i, span.end as u32);
        span_class.set_index(i, *class as u8);
    }

    let pairs = |v: &[(redextape_core::span::Span, u32)]| {
        let start = js_sys::Uint32Array::new_with_length(v.len() as u32);
        let end = js_sys::Uint32Array::new_with_length(v.len() as u32);
        let id = js_sys::Uint32Array::new_with_length(v.len() as u32);
        for (i, (span, node)) in v.iter().enumerate() {
            let i = i as u32;
            start.set_index(i, span.start as u32);
            end.set_index(i, span.end as u32);
            id.set_index(i, *node);
        }
        (start, end, id)
    };
    let (lam_start, lam_end, lam_id) = pairs(&index.lambda_nodes);
    let (src_start, src_end, src_id) = pairs(&index.source_nodes);

    let out = js_sys::Object::new();
    let set = |k: &str, v: &JsValue| js_sys::Reflect::set(&out, &JsValue::from_str(k), v);
    set("lambdaText", &JsValue::from_str(&index.lambda_text))?;
    set(
        "lambdaCut",
        &match index.lambda_cut {
            None => JsValue::NULL,
            Some(redextape_core::lambda::Cut::Bytes) => JsValue::from_str("Bytes"),
            Some(redextape_core::lambda::Cut::Depth) => JsValue::from_str("Depth"),
        },
    )?;
    set("lambdaSpanStart", &span_start)?;
    set("lambdaSpanEnd", &span_end)?;
    set("lambdaSpanClass", &span_class)?;
    set("lambdaNodeStart", &lam_start)?;
    set("lambdaNodeEnd", &lam_end)?;
    set("lambdaNodeId", &lam_id)?;
    set("sourceNodeStart", &src_start)?;
    set("sourceNodeEnd", &src_end)?;
    set("sourceNodeId", &src_id)?;
    set("tmOwner", &owners_to_js(&index.tm_owner))?;
    set("rxmOwner", &owners_to_js(&index.rxm_owner))?;
    Ok(out.into())
}

#[cfg(test)]
mod tests {
    /// The boundary hands over every language and every row, and adds nothing.
    #[test]
    fn capture_classes_carries_all_six_tables_unchanged() {
        let want: Vec<(&str, usize)> =
            redextape_core::capture_map::CAPTURE_MAPS.iter().map(|m| (m.language_id, m.rows.len())).collect();
        assert_eq!(
            want,
            vec![
                ("redextape", 15),
                ("redextape_c", 15),
                ("redextape_ml", 17),
                ("redextape_lambda", 5),
                ("redextape_tm", 13),
                ("redextape_rxm", 13)
            ]
        );
    }
}
