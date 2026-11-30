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

#[cfg(feature = "probe-rxm-copy")]
mod probe;
mod session;

use redextape_core::tm::EncodingKind;
use redextape_wire::to_value;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

/// A compiled program with every leg already built. Owns the cursors; every method below reads or
/// advances them.
#[wasm_bindgen]
pub struct Session(session::Session);

/// `compile(src, encoding, width?)` -> `{ diagnostics: Diagnostic[], session: Session | null }`.
///
/// BUILT WITH `js_sys::Object` RATHER THAN SERIALIZED WHOLE, because the two halves cross the boundary
/// differently and cannot both go through serde: `diagnostics` is plain data, while `session` is an
/// exported class whose Rust value stays on this side of the wall with only a handle going over.
/// `serde_wasm_bindgen` has no way to place that handle inside a serialized object, which is what
/// `js-sys` is in the dependency table for.
///
/// An unknown `encoding` is an error rather than a silent default decoding the tape as something else, and a
/// `width` (absent or `null` fits one) outside `fieldWidths()` an error rather than a TM leg declined as too
/// large to build, which would be a claim about the program rather than about the request.
///
/// # Errors
///
/// Returns `Err` when `encoding` is not a name `EncodingKind::parse` recognizes, or `width` is not one of
/// `fieldWidths()`; the JS caller receives a thrown string naming the value it sent (`unknown encoding "..."`,
/// `width ... is not one of fieldWidths()`). A `to_value`/`Reflect::set` marshalling failure is also possible in
/// principle but not expected for the types this crate marshals; either way it crosses as a thrown JS exception.
#[wasm_bindgen]
pub fn compile(src: &str, encoding: &str, width: Option<u32>) -> Result<JsValue, JsValue> {
    compiled(encoding, width, |kind, width| session::Session::compile_at(src, kind, width))
}

/// `compileWithCaps(src, encoding, width, steps)`: `compile` with the TM run's and the rxm run's step caps at `steps`,
/// and so the clif stepper's, which takes the rxm caps. No product module calls it: tests do, to reach a cap stop in a
/// few thousand steps.
///
/// # Errors
///
/// As `compile`'s.
#[wasm_bindgen(js_name = compileWithCaps)]
pub fn compile_with_caps(src: &str, encoding: &str, width: Option<u32>, steps: u32) -> Result<JsValue, JsValue> {
    let (caps, rxm_caps) = session::Session::step_caps(u64::from(steps));
    compiled(encoding, width, |kind, width| session::Session::compile_with_caps(src, kind, width, caps, rxm_caps))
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
    let compiled = build(kind, width);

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

/// A λ term typed straight into a pane, with no program behind it. Owns its cursor.
///
/// **A THIRD TYPE AT THIS BOUNDARY RATHER THAN `Option` FIELDS ON `Session`** — the design's decision
/// 2. A method that would need a `ty` or a `SourceMap` DOES NOT EXIST here rather than existing and
/// declining, so `lambdaValue`, `sourceSpan` and `linkIndex` are absent from the generated `.d.ts` and
/// a renderer cannot reach for one. `session.rs`'s `LambdaScratch` doc carries the per-method
/// reasoning; this newtype adds only marshalling, exactly as `Session` above does.
#[wasm_bindgen]
pub struct LambdaScratch(session::LambdaScratch);

/// `lambdaScratch(src)` -> `{ diagnostics: Diagnostic[], scratch: LambdaScratch | null }`.
///
/// FREE, BESIDE `compile`, AND ASSEMBLED THE SAME WAY AND FOR THE SAME REASON: a handle and plain data
/// cross this boundary two different ways, and `serde_wasm_bindgen` has no way to place an exported
/// class's handle inside a serialized object. See `compile`'s own doc.
///
/// **`scratch: null` MEANS THE TEXT DID NOT PARSE, and `diagnostics` says where.** It is not the
/// "a backend declined" case `compile` has — a scratchpad has no backend to decline, only a parser.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the diagnostics, or if a `Reflect::set` on the
/// freshly created object fails; neither is expected for the types this crate marshals. Unparseable input is
/// NOT an error here — it arrives as diagnostics beside a null `scratch`.
#[wasm_bindgen(js_name = lambdaScratch)]
pub fn lambda_scratch(src: &str) -> Result<JsValue, JsValue> {
    let made = session::lambda_scratch(src);

    let out = js_sys::Object::new();
    let diagnostics = to_value(&made.diagnostics)?;
    js_sys::Reflect::set(&out, &JsValue::from_str("diagnostics"), &diagnostics)?;
    let handle = match made.scratch {
        Some(s) => JsValue::from(LambdaScratch(s)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("scratch"), &handle)?;
    Ok(out.into())
}

/// `lambdaScratchAt(src, step, byteBudget)` -> `{ diagnostics, scratch: LambdaScratch | null, text: string | null }`.
///
/// Design §4.1's fork. Assembled by hand for the reason `compile` and `lambdaScratch` give: a handle
/// and plain data cross two different ways.
///
/// **`scratch` AND `text` ARE NULL TOGETHER OR NEITHER.** See `session::ForkedAt` — they are one fact,
/// and `protocol.ts` types the pair as nullable for the same reason.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the diagnostics, or if a `Reflect::set` on the
/// freshly created object fails; neither is expected for the types this crate marshals. Text that does not
/// parse, and a term too large to print, are NOT errors — both arrive as diagnostics beside nulls.
#[wasm_bindgen(js_name = lambdaScratchAt)]
pub fn lambda_scratch_at(src: &str, step: u32, byte_budget: usize) -> Result<JsValue, JsValue> {
    let made = session::lambda_scratch_at(src, step, byte_budget);

    let out = js_sys::Object::new();
    let diagnostics = to_value(&made.diagnostics)?;
    js_sys::Reflect::set(&out, &JsValue::from_str("diagnostics"), &diagnostics)?;
    let handle = match made.scratch {
        Some(s) => JsValue::from(LambdaScratch(s)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("scratch"), &handle)?;
    let text = match made.text {
        Some(t) => JsValue::from_str(&t),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("text"), &text)?;
    Ok(out.into())
}

/// A Turing machine typed straight into a pane, with no program behind it. Owns the projection and
/// the cursor.
///
/// **THE THIRD TYPE, AND THE ONE WITH A DECISION IN IT.** `tmValue`, `sourceSpan` and `linkIndex` are
/// absent for decision 2's reason (no `ty`, no `SourceMap`), and `tmStatus` here answers
/// `TmScratchStatus` rather than `TmStatus` — a DIFFERENT wire shape, with no `total_steps` and with a
/// `header` boolean. A renderer must not assume the two are interchangeable; see
/// `redextape_wire::TmScratchStatus` for why they are not.
#[wasm_bindgen]
pub struct TmScratch(session::TmScratch);

/// The run that reads a headered TM scratch's value. See `session::TmValueRun` for why it is a handle of its
/// own rather than a method on `TmScratch`.
#[wasm_bindgen]
pub struct TmValueRun(session::TmValueRun);

#[wasm_bindgen]
impl TmValueRun {
    /// Advance up to `budget` steps. `u32` and widened, for the reason `Session::raiseLambdaCap` records.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the `ValueRun`; not expected for the types this crate marshals.
    #[wasm_bindgen]
    pub fn run(&mut self, budget: u32) -> Result<JsValue, JsValue> {
        to_value(&self.0.run(u64::from(budget)))
    }

    /// `Unfinished` until `run` reports an end.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the `Decoded`; not expected for the types this crate marshals.
    #[wasm_bindgen]
    pub fn value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.value())
    }
}

/// `tmScratch(src)` -> `{ diagnostics: Diagnostic[], scratch: TmScratch | null, value: TmValueRun | null }`.
///
/// **`value` IS NULL WHENEVER `scratch` IS, AND ALSO FOR A SCRATCH WHOSE TEXT HAS NO HEADER** — decision 2's
/// absence at construction rather than a method that declines. See `session::TmValueRun`.
///
/// Assembled by hand for the reason `compile` and `lambdaScratch` give: a handle and plain data cross
/// two different ways.
///
/// **A MISSING HEADER IS NOT A DIAGNOSTIC.** `parse_tm_full` does not treat one as an error, and
/// neither does this: the machine runs from blank tapes at `MIN_FIELD_WIDTH` and `tmStatus().header`
/// is `false`, which is the fact a pane must surface (design decision 6, §3.4).
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the diagnostics, or if a `Reflect::set` on the
/// freshly created object fails; neither is expected for the types this crate marshals. Text that does not
/// parse to a machine is NOT an error — it arrives as diagnostics beside a null `scratch`.
#[wasm_bindgen(js_name = tmScratch)]
pub fn tm_scratch(src: &str) -> Result<JsValue, JsValue> {
    let made = session::tm_scratch(src);

    let out = js_sys::Object::new();
    let diagnostics = to_value(&made.diagnostics)?;
    js_sys::Reflect::set(&out, &JsValue::from_str("diagnostics"), &diagnostics)?;
    let handle = match made.scratch {
        Some(s) => JsValue::from(TmScratch(s)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("scratch"), &handle)?;
    let value = match made.value {
        Some(v) => JsValue::from(TmValueRun(v)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("value"), &value)?;
    Ok(out.into())
}

/// An rxm program typed or pasted into a copy, with no program behind it. Owns the listing, the cursor and
/// the outcome of its own run.
///
/// **SEVEN OF THE RXM LEG'S METHODS, UNDER THE SESSION'S NAMES, AND NOTHING ELSE** — all but `rxmText`, since a
/// copy's text is what built it. `rxmStatus` answers the same `RxmStatus` a `Session` does — every field is true
/// of a copy (`session::RxmScratch` says why). `sourceSpan` and `linkIndex` are absent, since a copy has no
/// `SourceMap`; `tests/browser.rs` pins that at compile time.
#[wasm_bindgen]
pub struct RxmScratch(session::RxmScratch);

/// `rxmScratch(src)` -> `{ diagnostics: Diagnostic[], scratch: RxmScratch | null }`.
///
/// `scratch` is null for text over `MAX_SCRATCH_RXM_BYTES`, refused before it is parsed, for text that does not
/// parse and for text with a label mistake, and the diagnostics say which — see `session::rxm_scratch`. Assembled by
/// hand for the reason `compile` and `lambdaScratch` give: a handle and plain data cross two different ways.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the diagnostics, or if a `Reflect::set` on the freshly
/// created object fails; neither is expected for the types this crate marshals. Text that is refused is NOT an
/// error — it arrives as diagnostics beside a null `scratch`.
#[wasm_bindgen(js_name = rxmScratch)]
pub fn rxm_scratch(src: &str) -> Result<JsValue, JsValue> {
    let made = session::rxm_scratch(src);

    let out = js_sys::Object::new();
    let diagnostics = to_value(&made.diagnostics)?;
    js_sys::Reflect::set(&out, &JsValue::from_str("diagnostics"), &diagnostics)?;
    let handle = match made.scratch {
        Some(s) => JsValue::from(RxmScratch(s)),
        None => JsValue::NULL,
    };
    js_sys::Reflect::set(&out, &JsValue::from_str("scratch"), &handle)?;
    Ok(out.into())
}

/// `analyze(src)` -> `Diagnostic[]`.
///
/// THE LINT PATH, and the reason it is not `compile`: see `session::analyze`.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the diagnostics list to a JS value; not expected for
/// the types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen]
pub fn analyze(src: &str) -> Result<JsValue, JsValue> {
    to_value(&session::analyze(src))
}

/// `encodings()` -> every encoding name `compile` accepts, in `EncodingKind::ALL`'s declaration order.
///
/// EXPORTED RATHER THAN HARDCODED IN THE UI. A TypeScript array of names would be a second
/// authoritative registry, which is precisely what `encoding_kinds!` exists to prevent — and worse
/// than the Rust case it prevents, because not even the compiler is watching a list in another
/// language. Generated from the same rows as `ALL`, `name` and `parse`, so a third encoding reaches
/// the picker with no TypeScript edit.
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
/// watching. This one is worse than most, because the four tables **disagree** on three capture names
/// — `@function`, `@variable.parameter` and `@label.reference` — so a hand copy that merged them would
/// colour an rxm mnemonic as an identifier and nothing in either language would notice.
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

/// The lowering's tape names, in tape order. The TWELFTH export.
///
/// EXPORTED RATHER THAN HARDCODED, for the reason `encodings()` gives: a TypeScript array of names is
/// a second authoritative registry that not even the compiler is watching. Five unlabeled tape rows
/// are unreadable, so the UI needs names; this is where they come from.
///
/// A CONSUMER MUST NOT TREAT ITS LENGTH AS EVERY MACHINE'S TAPE COUNT. These name the tapes THIS
/// compiler emits. `tmProgram().tapes` is the count for the machine in hand, and a hand-written
/// machine may declare up to `MAX_TAPES`. Label tape `i` with `names[i]` when one exists and
/// positionally otherwise — see `TAPE_NAMES`' own doc.
///
/// # Errors
///
/// Returns `Err` only if `to_value` cannot marshal the name list to a JS value; not expected for the
/// types this crate marshals. It crosses as a thrown JS exception like any other failure at this boundary.
#[wasm_bindgen(js_name = tapeNames)]
pub fn tape_names() -> Result<JsValue, JsValue> {
    to_value(&redextape_core::tm::TAPE_NAMES)
}

/// `session.rs`'s error type as a JS `Error`-shaped value. The ONE conversion every fallible method
/// below shares, so no method invents its own wording and none of them can panic instead.
///
/// TAKES `SessionError` BY VALUE, AND NOT BECAUSE IT NEEDS TO CONSUME IT: this is used as a bare
/// function item at every one of its call sites below (`.map_err(err)`), which requires
/// `FnOnce(SessionError) -> JsValue` — a `&SessionError`-taking version does not satisfy that and
/// would force a closure (`.map_err(|e| err(&e))`) at every one. `SessionError` is a small,
/// cheap-to-copy enum (unit variants and one `{ usize, usize }`), so there is no cost this would
/// actually save; the churn at every site for a private helper is not worth it.
#[allow(clippy::needless_pass_by_value)]
fn err(e: session::SessionError) -> JsValue {
    JsValue::from_str(&e.to_string())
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

    /// `tmText()` -> `string | null`. The machine as `.tm` text, for a fork to seed a `TmScratch` from.
    ///
    /// **NOT FALLIBLE AND SO NOT `Result`.** Unlike its neighbours it marshals a plain `String`, which
    /// `JsValue::from_str` cannot fail on; a declined leg, or a result type a `.tm` header cannot name (a
    /// function-valued program), is `null`, which is a fact rather than an error.
    ///
    /// **RETURNS `JsValue`, NOT A BARE `Option<String>`.** wasm-bindgen's native ABI marshals `None` as
    /// `undefined`, never `null` — `serialize_missing_as_null(true)` is `redextape-wire`'s `to_value`'s
    /// setting, and this method does not call `to_value`. The explicit match below is what makes the
    /// doc's `string | null` claim true; collapsing it to a bare `Option<String>` return would keep
    /// this compiling while quietly turning a declined leg's `null` into `undefined`. Same idiom as
    /// `lambdaScratchAt`'s `text` field, this crate's own precedent for a plain string that can be absent.
    #[wasm_bindgen(js_name = tmText)]
    #[must_use]
    pub fn tm_text(&self) -> JsValue {
        match self.0.tm_text() {
            Some(s) => JsValue::from_str(&s),
            None => JsValue::NULL,
        }
    }

    /// `tmResultDecodable()` -> `boolean`. Whether this session's result type has a decoding a `.tm`
    /// header's `result` line can name — `false` only for a function-valued program. A plain `bool`,
    /// not `JsValue`: unlike `tmText` there is no `None` to marshal by hand.
    #[wasm_bindgen(js_name = tmResultDecodable)]
    #[must_use]
    pub fn tm_result_decodable(&self) -> bool {
        self.0.tm_result_decodable()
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
        let window: redextape_core::viewmodel::RxmWindow = serde_wasm_bindgen::from_value(window)
            .map_err(|e| JsValue::from_str(&format!("rxmState: not an RxmWindow: {e}")))?;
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

    /// `clifInput()` -> `{ program, ty, caps } | null`: the rxm program, its type and compile's rxm caps, which a
    /// CLIF session is built from; `null` when the rxm leg is absent.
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
        let Some(input) = self.0.clif_input() else { return Ok(JsValue::NULL) };
        let s = serde_wasm_bindgen::Serializer::new()
            .serialize_missing_as_null(true)
            .serialize_large_number_types_as_bigints(true);
        Ok(input.serialize(&s)?)
    }

    /// `rxmText()` -> `string | null`. The rxm program as `.rxm` text, for a copy to seed an `RxmScratch` from;
    /// `null` for a declined leg, and for text longer than `MAX_SCRATCH_RXM_BYTES`, which `rxmScratch` would
    /// refuse. `JsValue` rather than `Option<String>` for `tmText`'s reason: a bare `None` would cross as
    /// `undefined`.
    #[wasm_bindgen(js_name = rxmText)]
    #[must_use]
    pub fn rxm_text(&self) -> JsValue {
        match self.0.rxm_text() {
            Some(s) => JsValue::from_str(&s),
            None => JsValue::NULL,
        }
    }

    // --- the reference leg --------------------------------------------------------------------

    /// BLOCKS ITS CALLER FOR UP TO 5,000,000 INTERPRETER STEPS, and cannot be chunked — see
    /// `session::evaluate` for why `eval` has no resumable form. `evaluateWithBudget` is how a caller
    /// bounds that.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the decoded result; not expected for the
    /// types this crate marshals. The interpreter's own failure modes (budget exhaustion, a value too
    /// logically large to print) are not errors here — they arrive as `Decoded::Fault`/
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

    /// `linkIndex(byteBudget)` -> the columnar link index for this compile.
    ///
    /// COLUMNAR, BUILT BY HAND, NOT THROUGH SERDE. `serde_wasm_bindgen` would produce arrays of objects, and
    /// the measurement says no: `list60`'s index is 552 KB that way against ~220 KB as typed arrays. The app
    /// recompiles on every 300 ms typing pause, so this crosses often. Typed arrays are also transferable,
    /// which a structured clone of 48,332 objects is not.
    ///
    /// This is `web/src/state-table.ts`'s row-index trade — one `Int32Array` rather than an object per
    /// row — applied to every leg at once. `tmOwner` and `rxmOwner` are two columns of one kind, an
    /// owner per state and an owner per instruction, `-1` for none, and one closure builds both.
    ///
    /// # Errors
    ///
    /// `self.0.link_index` itself is infallible — see its own doc. What CAN fail here is assembling the
    /// returned object: every `js_sys::Reflect::set` call below is fallible in principle (a hostile
    /// `Proxy` trap, say), and this function propagates any of those with `?` rather than swallowing
    /// them.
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
    #[wasm_bindgen(js_name = linkIndex)]
    pub fn link_index(&self, byte_budget: usize) -> Result<JsValue, JsValue> {
        let index = self.0.link_index(byte_budget);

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

        let owners = |v: &[i32]| {
            let column = js_sys::Int32Array::new_with_length(v.len() as u32);
            for (i, o) in v.iter().enumerate() {
                column.set_index(i as u32, *o);
            }
            column
        };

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
        set("tmOwner", &owners(&index.tm_owner))?;
        set("rxmOwner", &owners(&index.rxm_owner))?;
        Ok(out.into())
    }
}

/// **SEVEN METHODS, AND THE EIGHTH'S ABSENCE IS LOAD-BEARING.** §3.3's audit puts `lambdaStatus`, `stepLambda`,
/// `lambdaState`, `lambdaTree`, `raiseLambdaCap` and `runLambda` on this type unchanged — they read nothing but the
/// cursor — and `rewindLambda` joins them, reading nothing but its checkpoints. `lambdaValue` reads `self.ty`,
/// `sourceSpan` and `linkIndex` read `self.map`, and none of the three is declared below; `tests/browser.rs` pins
/// that at compile time rather than in prose.
///
/// **THREE OF THEM DROP THE `Result` `Session`'s CARRY, AND THE JS TYPE IS UNCHANGED BY IT.**
/// `Session::stepLambda` throws `SessionError::LambdaAbsent` for a session whose λ backend declined;
/// a `LambdaScratch` holds a cursor rather than a `Result`, so that error is a state nothing here can
/// reach and declaring it would put an unreachable `# Errors` clause on the boundary. `bool` and
/// `Result<bool, JsValue>` both cross as `boolean`, and `()` and `Result<(), JsValue>` both cross as
/// `void`, so the `.d.ts` a renderer reads is the same either way. The four that keep a `Result` keep
/// it for marshalling alone.
#[wasm_bindgen]
impl LambdaScratch {
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status to a JS value; not expected for the
    /// types this crate marshals. Unlike `Session::lambdaStatus`'s neighbours there is no absent-leg case: a
    /// `LambdaScratch` exists only for text that parsed.
    #[wasm_bindgen(js_name = lambdaStatus)]
    pub fn lambda_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.lambda_status())
    }

    /// `false` once the run has ended — `lambdaStatus().run` says which of the three endings, and is
    /// the only thing that can.
    #[wasm_bindgen(js_name = stepLambda)]
    #[must_use]
    pub fn step_lambda(&mut self) -> bool {
        self.0.step_lambda()
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the frame; not expected for the types this
    /// crate marshals.
    #[wasm_bindgen(js_name = lambdaState)]
    pub fn lambda_state(&self, byte_budget: usize) -> Result<JsValue, JsValue> {
        to_value(&self.0.lambda_state(byte_budget))
    }

    /// `lambdaTree(step, nodeBudget)`, as on `Session`; a scratch's trees carry no links.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if assembling the object fails.
    #[wasm_bindgen(js_name = lambdaTree)]
    pub fn lambda_tree(&self, step: u32, node_budget: usize) -> Result<JsValue, JsValue> {
        tree_to_js(&self.0.lambda_tree(u64::from(step), node_budget))
    }

    /// `u32` and widened, for the reason `Session::raiseLambdaCap` records: wasm-bindgen maps `u64` to
    /// JS `bigint`, and the raise is additive, so a caller wanting more than 4.29e9 calls it twice.
    #[wasm_bindgen(js_name = raiseLambdaCap)]
    pub fn raise_lambda_cap(&mut self, extra: u32) {
        self.0.raise_lambda_cap(u64::from(extra));
    }

    /// Back to the first step this copy holds, under the cap it was built with.
    #[wasm_bindgen(js_name = rewindLambda)]
    pub fn rewind_lambda(&mut self) {
        self.0.rewind_lambda();
    }

    /// `u32` and widened, for the reason `raiseLambdaCap` above records.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status; not expected for the types this
    /// crate marshals. A budget that runs out mid-run is NOT an error — the returned status distinguishes
    /// `Running` from `Ended`, so the caller knows whether to call again.
    #[wasm_bindgen(js_name = runLambda)]
    pub fn run_lambda(&mut self, budget: u32) -> Result<JsValue, JsValue> {
        to_value(&self.0.run_lambda(u64::from(budget)))
    }
}

/// **FIVE METHODS FROM §3.3's AUDIT, WITH ITS ABSENCES AND ONE RESHAPE, AND `tapeNames` AND `rewindTm`.** The audit
/// puts `tmProgram`, `stepTm`, `tapeSlice` and `raiseTmCap` on this type unchanged, and `tmState` too — but only
/// because `TmState::window` takes `Option<&SourceMap>`; otherwise the method a TM pane renders from every frame could
/// not exist here at all. `tapeNames` is on this type because the fixed export's names are wrong for a file reduced to
/// one tape, and only the scratch knows its own stage list.
///
/// `tmValue` is absent (it reads `ty` + `run_end` + `kind`), and so are `sourceSpan` and
/// `linkIndex`. `tmStatus` is present with a DIFFERENT RETURN SHAPE — see `redextape_wire::TmScratchStatus`.
/// `tests/browser.rs` pins the absences at compile time.
///
/// Two of the five drop the `Result` `Session`'s carry, `stepTm` and `raiseTmCap`, and so does `rewindTm`, for the
/// reason `LambdaScratch`'s impl records: `SessionError::TmAbsent` is unreachable on a type that holds a cursor
/// rather than a `Result`. `tmProgram` and `tmState` keep one for `to_value` alone, and `tapeSlice` keeps
/// its throw because `NoSuchTape` is genuinely reachable.
#[wasm_bindgen]
impl TmScratch {
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status to a JS value; not expected for the
    /// types this crate marshals.
    #[wasm_bindgen(js_name = tmStatus)]
    pub fn tm_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_status())
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the projection; not expected for the types
    /// this crate marshals.
    #[wasm_bindgen(js_name = tmProgram)]
    pub fn tm_program(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_program())
    }

    /// `false` once the run has halted or hit a cap — `tmStatus().run` says which.
    #[wasm_bindgen(js_name = stepTm)]
    #[must_use]
    pub fn step_tm(&mut self) -> bool {
        self.0.step_tm()
    }

    /// `source_node` is ALWAYS `null` on this leg, and that is the honest answer rather than a missing
    /// one: a scratch has no lowering to have recorded an owner. §4.5 is why a pane must announce that
    /// rather than merely render nothing highlighted.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the frame; not expected for the types this
    /// crate marshals.
    #[wasm_bindgen(js_name = tmState)]
    pub fn tm_state(&self, radius: usize) -> Result<JsValue, JsValue> {
        to_value(&self.0.tm_state(radius))
    }

    /// # Errors
    ///
    /// Returns `Err` when `tape` names a tape the machine does not have — the thrown message carries
    /// both the requested index and the machine's actual tape count. Unlike `Session::tapeSlice` there
    /// is no absent-leg case: a `TmScratch` exists only for text that parsed to a machine.
    #[wasm_bindgen(js_name = tapeSlice)]
    pub fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<JsValue, JsValue> {
        let cells = self.0.tape_slice(tape, from, to).map_err(err)?;
        to_value(&cells)
    }

    /// `u32` and widened, for the reason `Session::raiseLambdaCap` records.
    #[wasm_bindgen(js_name = raiseTmCap)]
    pub fn raise_tm_cap(&mut self, extra_steps: u32, extra_cells: u32) {
        self.0.raise_tm_cap(u64::from(extra_steps), u64::from(extra_cells));
    }

    /// Back to step 0 under the caps it was built with.
    #[wasm_bindgen(js_name = rewindTm)]
    pub fn rewind_tm(&mut self) {
        self.0.rewind_tm();
    }

    /// What to label each tape — per scratch, unlike the fixed `tapeNames()` export, because a reduced file's
    /// single-tape stage changes what its one tape is.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the names; not expected for the types this crate marshals.
    #[wasm_bindgen(js_name = tapeNames)]
    pub fn tape_names(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.tape_names())
    }
}

/// The rxm leg's methods on a copy. Three of the seven drop the `Result` `Session`'s carry, `stepRxm`, `raiseRxmCap`
/// and `rewindRxm`, for the reason `TmScratch`'s impl records: `SessionError::RxmAbsent` is unreachable on a type
/// that holds a leg rather than a `Result`. `rxmStatus`, `rxmProgram` and `rxmValue` keep one for `to_value`
/// alone, and `rxmState` for `to_value` and for a `window` that is not an `RxmWindow`, as `Session`'s does.
#[wasm_bindgen]
impl RxmScratch {
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status; not expected for the types this crate marshals.
    #[wasm_bindgen(js_name = rxmStatus)]
    pub fn rxm_status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_status())
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the listing; not expected for the types this crate marshals.
    #[wasm_bindgen(js_name = rxmProgram)]
    pub fn rxm_program(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_program())
    }

    /// `false` once the run has halted, faulted or been capped — `rxmStatus().run` and `.cap` say which.
    #[wasm_bindgen(js_name = stepRxm)]
    #[must_use]
    pub fn step_rxm(&mut self) -> bool {
        self.0.step_rxm()
    }

    /// `source_node` is always `null`: a copy has no lowering to have recorded an owner. `window` is read as
    /// `Session::rxmState` reads it.
    ///
    /// # Errors
    ///
    /// Returns `Err` when `window` is not an `RxmWindow`, with the deserializer's message.
    #[wasm_bindgen(js_name = rxmState)]
    pub fn rxm_state(&self, window: JsValue) -> Result<JsValue, JsValue> {
        let window: redextape_core::viewmodel::RxmWindow = serde_wasm_bindgen::from_value(window)
            .map_err(|e| JsValue::from_str(&format!("rxmState: not an RxmWindow: {e}")))?;
        to_value(&self.0.rxm_state(window))
    }

    /// `u32` and widened, for the reason `Session::raiseLambdaCap` records.
    #[wasm_bindgen(js_name = raiseRxmCap)]
    pub fn raise_rxm_cap(&mut self, extra_steps: u32) {
        self.0.raise_rxm_cap(u64::from(extra_steps));
    }

    /// Back to step 0 under the caps it was built with.
    #[wasm_bindgen(js_name = rewindRxm)]
    pub fn rewind_rxm(&mut self) {
        self.0.rewind_rxm();
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the `Decoded`; not expected for the types this crate marshals.
    #[wasm_bindgen(js_name = rxmValue)]
    pub fn rxm_value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.rxm_value())
    }
}

#[cfg(test)]
mod tests {
    /// The boundary hands over every language and every row, and adds nothing.
    #[test]
    fn capture_classes_carries_all_four_tables_unchanged() {
        let want: Vec<(&str, usize)> =
            redextape_core::capture_map::CAPTURE_MAPS.iter().map(|m| (m.language_id, m.rows.len())).collect();
        assert_eq!(want, vec![("redextape", 11), ("redextape_lambda", 5), ("redextape_tm", 11), ("redextape_rxm", 9)]);
    }
}
