//! Runs in headless Chrome via `wasm-bindgen-test`, NOT under `cargo test`. What it proves that the
//! native tests cannot: that the crate links as wasm at all, and that `serde-wasm-bindgen` marshals
//! these types across the boundary rather than merely compiling.
//!
//! EVERY CALL GOES THROUGH `Reflect`, NOT THROUGH RUST. Holding a `Session` as a Rust value and
//! calling its inherent methods would prove nothing this file is here for — it would re-run the native
//! tests in a browser and never touch the generated glue. Reading `session` back out of the object
//! `compile` returns, looking each method up on its prototype, and calling it with `JsValue`
//! arguments is the path a renderer actually takes, so it is the path under test.
//!
//! **WITH ONE EXCEPTION, AND IT IS NOT AN OVERSIGHT: THE FREE EXPORTS.** `the_free_exports_need_no
//! _session` calls `analyze`/`captureClasses` as plain Rust, because there is nothing to look them up
//! ON — they are module-level functions rather than methods on a returned object, and
//! `wasm-bindgen-test` hands a test no handle on the generated module's own export table. What those
//! calls still prove is the half that is reachable from here: that the functions link and run under
//! wasm, and that `to_value` marshals their results. That their JS NAMES exist and are camelCase is
//! closed from the other side instead: `wasm-pack build` emits `pkg/redextape_wasm.d.ts` — the file a
//! renderer actually imports — and it declares every export this crate has, `analyze` and
//! `captureClasses` among them, as module-level functions under exactly those camelCase names. A
//! missing or misspelled `js_name` cannot survive that; it simply is not something a test in this file
//! can see.
//!
//! THE EXPECTED VALUES ARE PINNED IN `session.rs`'s NATIVE TESTS TOO, deliberately: "the values that
//! come back are the ones a native run produces" is only a claim if both sides name the same numbers.
//! `let x = 40; x + 2` reduces in 7 β-steps to Church 42, runs 2,870 δ-steps on a 5-tape machine of
//! 123 states fitted to width 64, and runs 5 rxm instructions.

// Test target: `wasm_bindgen_test` functions are not `#[test]` functions, so `clippy.toml`'s
// `allow-expect-in-tests` does not reach them, and neither it nor `allow-panic-in-tests` reaches the
// free helpers below. Stated per target, the same way `viewmodel_contract.rs` does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use js_sys::{Array, Function, JSON, Object, Reflect, Uint8Array};
use redextape_core::tm::EncodingKind;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

fn get(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or_else(|_| panic!("no property {key}"))
}

/// Writes `msg` to the browser's console via `console.log`, so a measurement this file makes can be
/// read back out of a headless run rather than only asserted on -- `wasm-pack test --headless` forwards
/// the page's console to this process's own output.
fn console_log(msg: &str) {
    let console = get(&JsValue::from(js_sys::global()), "console");
    call(&console, "log", &[JsValue::from_str(msg)]);
}

fn num(obj: &JsValue, key: &str) -> f64 {
    get(obj, key).as_f64().unwrap_or_else(|| panic!("{key} is not a number"))
}

/// Look `method` up on `obj`'s prototype chain and call it with `args`. The lookup is the point: a
/// method missing from the generated glue fails here rather than silently doing nothing.
fn call(obj: &JsValue, method: &str, args: &[JsValue]) -> JsValue {
    let f: Function = get(obj, method).unchecked_into();
    let arr = Array::new();
    for a in args {
        arr.push(a);
    }
    Reflect::apply(&f, obj, &arr).unwrap_or_else(|e| panic!("{method} threw: {e:?}"))
}

/// `compile(src, "unary")` at auto width, unwrapped into `(diagnostics, session)`.
fn compile(src: &str) -> (Array, JsValue) {
    let out = redextape_wasm::compile(src, "unary", None).expect("compile must not throw");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    (diagnostics, get(&out, "session"))
}

/// The height of a `lambdaTree` result, in edges from the root, in ONE FORWARD PASS over its columns.
///
/// Pre-order puts every child after its parent, so a node's depth is known before its children are
/// reached: no stack, no recursion — the walk a renderer does to lay a term out, which is the property
/// the flat arena exists to give a JavaScript consumer.
fn depth(tree: &JsValue) -> u32 {
    let kind = get(tree, "kind").unchecked_into::<js_sys::Uint8Array>().to_vec();
    let left = get(tree, "left").unchecked_into::<js_sys::Uint32Array>().to_vec();
    let right = get(tree, "right").unchecked_into::<js_sys::Uint32Array>().to_vec();
    let mut depths = vec![0u32; kind.len()];
    let mut height = 0;
    for i in 0..kind.len() {
        let d = depths[i];
        height = height.max(d);
        if kind[i] != 0 {
            depths[left[i] as usize] = d + 1;
        }
        if kind[i] == 2 {
            depths[right[i] as usize] = d + 1;
        }
    }
    height
}

#[wasm_bindgen_test]
fn compile_step_and_read_both_legs() {
    let (diagnostics, session) = compile("let x = 40; x + 2");
    assert_eq!(diagnostics.length(), 0, "a clean program has no diagnostics");
    assert!(!session.is_null(), "a clean program has a session");

    // --- the λ leg: 7 β-steps to Church 42, the same figure `session.rs` pins natively.
    let status = call(&session, "lambdaStatus", &[]);
    assert_eq!(get(&status, "available"), JsValue::TRUE, "the λ backend accepts this program");
    // `RunStatus` is a fieldless enum: serde makes it the variant NAME, which is what a renderer
    // switches on to decide whether "continue" is even an honest offer.
    assert_eq!(get(&status, "run").as_string().as_deref(), Some("Running"), "a fresh cursor has not ended");

    let mut steps = 0;
    while call(&session, "stepLambda", &[]) == JsValue::TRUE {
        steps += 1;
        assert!(steps <= 100, "this program normalizes in 7 steps; something is not terminating");
    }
    assert_eq!(steps, 7, "λ step count must cross the boundary intact");

    // `stepLambda` answered false, which alone cannot say WHY. This is the distinction that makes
    // `raiseLambdaCap` decidable, so it has to survive the crossing.
    let ended = call(&session, "lambdaStatus", &[]);
    assert_eq!(get(&ended, "run").as_string().as_deref(), Some("Ended"), "normalized, not capped");

    let state = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    assert_eq!(num(&state, "step"), 7.0);
    assert_eq!(get(&state, "cut"), JsValue::NULL, "a small program's print completes without truncation");
    let text = get(&state, "text").as_string().expect("text marshals as a string");
    assert!(text.starts_with("λf. λx. f "), "the normal form is Church 42, got {text:?}");
    assert_eq!(text.matches("f (").count() + 1, 42, "Church 42 applies `f` 42 times, got {text:?}");

    // `spans` CROSSES AS ONE BYTE STRING, three little-endian `u32`s a span (`LambdaState.spans`'s doc in
    // `redextape-core`): a `Uint8Array`, a whole number of spans, and its first span read back in bounds of the text
    // with a class index `token_class_names` has.
    let spans: Uint8Array = get(&state, "spans").dyn_into().expect("spans cross as a Uint8Array");
    let bytes = spans.to_vec();
    assert!(!bytes.is_empty(), "a rendered term has token spans");
    assert_eq!(bytes.len() % 12, 0, "a whole number of twelve-byte spans");
    let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
    assert!(word(0) < word(4) && word(4) <= text.len(), "the first span lies inside the text's bytes");
    assert!(word(8) < redextape_core::analysis::token_class_names().len(), "the first span's class is a class");

    // `owner` AT A NON-ZERO STEP, DELIBERATELY: at step 0 a `None`-shaped bug and a correct answer
    // are indistinguishable (both are the literal `"None"`), which is why
    // `lambda_state_owner_takes_every_shape_across_a_real_reduction` below exercises `Exact`/`Within` at
    // steps 1-3 instead. What THIS assertion is for is different: it is the one place in this file that
    // reaches the NORMAL FORM (step 7, after all 7 β-steps), where `owner` is genuinely `Owner::None`
    // again — most of Church 42 is arithmetic machinery no source construct owns. The risk this guards is
    // `Owner::None` (a fieldless enum VARIANT) crossing as, or being mistaken in TypeScript for, JS
    // `null` — a confusion worth guarding against explicitly. It must be the STRING `"None"`, not `null`.
    let owner = get(&state, "owner");
    assert_ne!(owner, JsValue::NULL, "Owner::None is a variant name, not Option::None -- it must not be null");
    assert_eq!(owner.as_string().as_deref(), Some("None"), "a fieldless enum variant crosses as its bare name");

    // `redex_span` at the normal form: `Some(span)`, because SOME step produced this frame and this
    // program's print does not truncate (`cut` is null, asserted above). It crosses as a `Span` object,
    // not as the `Path` behind it — see the next assertion.
    let redex_span = get(&state, "redex_span");
    assert_ne!(redex_span, JsValue::NULL, "the step that produced the normal form has a locatable contractum");
    assert!(num(&redex_span, "end") > num(&redex_span, "start"), "a recorded span is non-empty, got {redex_span:?}");

    // AND THE PATH ITSELF IS ABSENT, WHICH IS A DECISION AND NOT AN OVERSIGHT. `LambdaState.redex` is
    // `serde(skip)`ped (see its own doc): the span above is resolved Rust-side by the walk that already
    // prints `text`, and no JS reader needs the `Vec<Dir>` behind it, which would cost the history ring
    // if it crossed. UN-SKIPPING IT FOR THE TREE VIEW MUST FAIL HERE FIRST — that is the point of
    // pinning absence rather than deleting the assertion. Crossing the path would also need `types.ts`
    // and `protocol.ts` to carry it, and this is what says so.
    assert!(get(&state, "redex").is_undefined(), "the redex path is skipped on the wire; only `redex_span` crosses");

    let tree = call(&session, "lambdaTree", &[JsValue::from_f64(1_000_000.0), JsValue::from_f64(1_000_000.0)]);
    assert!(get(&tree, "refused").is_null(), "an unreachable node budget yields a tree, and `refused` is null");

    // THE WIRE SHAPE, MEASURED RATHER THAN DESIGNED: one typed array per column, marks as a number or null.
    assert!(get(&tree, "kind").is_instance_of::<js_sys::Uint8Array>(), "kind crosses as a Uint8Array");
    for column in ["left", "right", "name", "hint", "link"] {
        assert!(get(&tree, column).is_instance_of::<js_sys::Uint32Array>(), "{column} crosses as a Uint32Array");
    }
    assert!(get(&tree, "names").is_instance_of::<Array>(), "names cross as an array");
    // The term here is Church 42 — `λf. λx. f (f ... x)` — a normal form: pre-order puts its `Abs` root
    // first, and it has no next redex, which crosses as `null` rather than `undefined`.
    let kinds = get(&tree, "kind").unchecked_into::<js_sys::Uint8Array>().to_vec();
    assert_eq!(kinds.first(), Some(&1), "the root comes first, and Church 42's root is an Abs");
    assert!(get(&tree, "nextRedex").is_null(), "a normal form has no next redex");
    assert!(num(&tree, "step") > 0.0, "the step it answers is a number, clamped to the run");

    let refused = call(&session, "lambdaTree", &[JsValue::from_f64(0.0), JsValue::from_f64(1.0)]);
    assert!(num(&refused, "refused") > 1.0, "a 1-node budget refuses with the term's size");
    assert_eq!(get(&refused, "kind").unchecked_into::<js_sys::Uint8Array>().length(), 0, "and every column is empty");

    // --- the TM leg: 2,870 δ-steps on a 5-tape, 123-state machine fitted to width 64.
    let program = call(&session, "tmProgram", &[]);
    assert_eq!(num(&program, "tapes"), 5.0);
    assert_eq!(num(&program, "width"), 64.0);
    assert_eq!(num(&program, "start"), 2.0);
    let states: Array = get(&program, "states").unchecked_into();
    assert_eq!(states.length(), 123, "the whole machine crosses once, and all of it arrives");
    // Each state's instruction crosses as a number or as `null`, never `undefined`: 121 of the 123 are
    // built for one of the sample's five instructions, and the halt and overflow states for none.
    let instrs: Vec<JsValue> = states.iter().map(|s| get(&s, "instr")).collect();
    assert!(instrs.iter().all(|i| i.is_null() || i.as_f64().is_some()), "`instr` is a number or null");
    assert_eq!(instrs.iter().filter(|i| i.as_f64().is_some()).count(), 121, "every billed state carries it");
    let listing: Array = get(&program, "listing").unchecked_into();
    assert_eq!(listing.length(), 5, "one line per instruction");
    assert_eq!(listing.get(0).as_string().as_deref(), Some("li\tr0, #40"), "`print_rxm`'s text, tab and all");
    let labels: Array = get(&program, "labels").unchecked_into();
    assert_eq!(labels.length(), 0, "the sample has no label, and an empty list still crosses as an array");

    let mut delta = 0;
    while call(&session, "stepTm", &[]) == JsValue::TRUE {
        delta += 1;
        assert!(delta <= 10_000, "this machine halts in 2,870 steps");
    }
    assert_eq!(delta, 2870, "δ step count must cross the boundary intact");
    let tm_ended = call(&session, "tmStatus", &[]);
    assert_eq!(get(&tm_ended, "run").as_string().as_deref(), Some("Ended"), "halted, not capped");

    let tm_state = call(&session, "tmState", &[JsValue::from_f64(3.0)]);
    assert_eq!(num(&tm_state, "step"), 2870.0);
    let window: Array = get(&tm_state, "window").unchecked_into();
    assert_eq!(window.length(), 5, "one window per tape");
    // A TAPE'S WINDOW CROSSES AS ONE STRING, A CELL A CHARACTER (`TmState.window`'s doc in `redextape-core`).
    let tape0: Vec<char> = window.get(0).as_string().expect("a tape's window is one string").chars().collect();
    assert!(tape0.len() <= 7, "radius 3 yields at most 7 cells, got {}", tape0.len());

    // `rule` crosses as a number or null, never as a bigint, checked here because `usize` is what
    // this field uses.
    let rule = get(&tm_state, "rule");
    assert!(rule.is_null() || rule.as_f64().is_some(), "rule must be a number or null, got {rule:?}");

    // `tapeSlice` must speak the coordinates `tmState` reported, across the boundary as well as in
    // Rust — the property the whole `window_start`/`heads` coordinate space exists for.
    let starts: Array = get(&tm_state, "window_start").unchecked_into();
    let from = starts.get(0).as_f64().expect("window_start[0] is a number");
    let slice: Array = call(
        &session,
        "tapeSlice",
        &[JsValue::from_f64(0.0), JsValue::from_f64(from), JsValue::from_f64(from + tape0.len() as f64)],
    )
    .unchecked_into();
    assert_eq!(slice.length() as usize, tape0.len(), "slice and window must agree in the same space");
    for (i, cell) in (0u32..).zip(&tape0) {
        assert_eq!(slice.get(i).as_string(), Some(cell.to_string()), "cell {i} differs between slice and window");
    }

    // Both raises take a plain JS `number`, not a `bigint`. The shell narrows to `u32` and widens
    // back precisely so §5.1's `raiseLambdaCap(extra: number)` is what a caller writes — passing a
    // number to a `u64` parameter throws `TypeError: Cannot convert 1000 to a BigInt`, so this call
    // succeeding IS the assertion.
    call(&session, "raiseLambdaCap", &[JsValue::from_f64(1000.0)]);
    call(&session, "raiseTmCap", &[JsValue::from_f64(1000.0), JsValue::from_f64(1000.0)]);

    // An absent tape must arrive as a thrown error, not an abort: this is the one path where a Rust
    // `[]` would have poisoned the module instead of returning.
    let f: Function = get(&session, "tapeSlice").unchecked_into();
    let args = Array::new();
    args.push(&JsValue::from_f64(9_999.0));
    args.push(&JsValue::from_f64(0.0));
    args.push(&JsValue::from_f64(10.0));
    assert!(Reflect::apply(&f, &session, &args).is_err(), "an absent tape throws rather than aborting");
}

/// `owner` at step 7 (the previous test) proves `Owner::None` crosses intact, but that read alone never
/// exercises `Exact` or `Within` — a bug that mis-marshaled every non-`None` variant could still leave
/// step 7 looking right. This walks the first three β-steps of `let x = 40; x + 2` instead:
///
///   * step 1 owner={"Exact":4} redex=[]
///   * step 2 owner={"Within":2} redex=["AppL"]
///   * step 3 owner={"Exact":2} redex=[]
///
/// THE `redex` COLUMN IS RUST-SIDE ONLY and is shown because it is what EXPLAINS the owner column, not
/// because this test can read it: `LambdaState.redex` is `serde(skip)`ped (see its own doc), so what
/// crosses is the already-resolved `redex_span`. `crates/redextape-core/tests/lambda_provenance.rs`
/// owns the paths natively; this test owns the marshaling.
///
/// which tells the same story `lambda_provenance.rs::lowering_tags_each_core_construct_at_its_own_
/// root` proves natively: the `Let` tags its own root App, so the FIRST β-step (contracting the whole
/// term) reports `Exact` with an EMPTY path — the redex IS the term, not something inside it. The
/// SECOND step lands on Church-arithmetic machinery under the (already-substituted) `x + 2` construct
/// without being that construct's own App, so it reports `Within` one level in. The THIRD step
/// contracts the `BinOp`'s own App directly, `Exact` again — proving the wire does not freeze on the
/// first `Exact` it ever emits.
///
/// THE NODE IDS (4, 2) ARE DELIBERATELY NOT ASSERTED. `lambda_provenance.rs` already pins that the
/// `Let` and the `BinOp` each get their own id, read dynamically off the parsed `Core` rather than
/// hardcoded — asserting a literal 4 or 2 here would coincidentally re-check the parser's id
/// assignment order, which is not this test's job and would break this test for a reason that has
/// nothing to do with marshaling. What crosses the boundary and what this test owns is the SHAPE: which
/// key is present, and that its value is a number.
#[wasm_bindgen_test]
fn lambda_state_owner_takes_every_shape_across_a_real_reduction() {
    let (_, session) = compile("let x = 40; x + 2");

    let s0 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    assert_eq!(get(&s0, "owner").as_string().as_deref(), Some("None"), "no step taken yet, no owner claim");
    assert_eq!(get(&s0, "redex_span"), JsValue::NULL, "no step taken yet, nothing to locate");

    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "step 1 must succeed");
    let s1 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    let owner1 = get(&s1, "owner");
    assert_eq!(
        owner1.js_typeof().as_string().as_deref(),
        Some("object"),
        "Exact/Within cross as objects, not strings, got {owner1:?}"
    );
    let exact1 = get(&owner1, "Exact");
    assert!(exact1.as_f64().is_some(), "step 1's redex is the Let's own tagged App: Exact, got owner={owner1:?}");
    // The first redex is the whole term (an empty path, Rust-side), so its span is the whole print —
    // the case where "no redex" and "the redex is everything" could most easily be confused for each
    // other on the wire, since one crosses as `null` and the other as a span starting at 0.
    let span1 = get(&s1, "redex_span");
    assert_ne!(span1, JsValue::NULL, "a step has been taken; the contractum is locatable");
    assert_eq!(num(&span1, "start"), 0.0, "the first redex is the whole term, so its span starts at 0");

    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "step 2 must succeed");
    let s2 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    let owner2 = get(&s2, "owner");
    assert_eq!(owner2.js_typeof().as_string().as_deref(), Some("object"), "got {owner2:?}");
    let within2 = get(&owner2, "Within");
    assert!(
        within2.as_f64().is_some(),
        "step 2's redex sits under a tagged ancestor without its own tag: Within, got owner={owner2:?}"
    );

    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "step 3 must succeed");
    let s3 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    let owner3 = get(&s3, "owner");
    assert_eq!(owner3.js_typeof().as_string().as_deref(), Some("object"), "got {owner3:?}");
    let exact3 = get(&owner3, "Exact");
    assert!(
        exact3.as_f64().is_some(),
        "step 3's redex is the BinOp's own tagged App: Exact again, got owner={owner3:?}"
    );
    assert_ne!(
        exact1.as_f64(),
        exact3.as_f64(),
        "the Let and the BinOp are different source constructs with different ids"
    );
}

/// `redex_span` IS THE GATE `crates/redextape-core/tests/viewmodel_contract.rs` CANNOT COVER: the wire
/// key. The lesson in this file's module doc is that this tier does not run under `cargo test`, so a
/// broken rename here — `redexSpan` instead of the `redex_span` serde actually emits, matching
/// `total_steps`'s own precedent — would merge silently without this test.
///
/// **THE BYTE/TEXT-LENGTH CHECK IS A REAL CROSSING CHECK, NOT A RUST-SIDE ONE REPEATED.** `text` comes
/// back through `as_string()`, which reconstructs a Rust `String` from the JS (UTF-16) value —
/// `text.len()` is therefore the UTF-8 BYTE length of whatever actually crossed the boundary, and
/// comparing `redex_span`'s `end` against it exercises the same crossing `lambdaState`'s `text` and
/// `spans` fields go through, not a re-assertion of what the native tests already cover.
#[wasm_bindgen_test]
fn lambda_state_carries_the_redex_span_in_its_own_frame() {
    let (_, session) = compile("let x = 40; x + 2");

    let s0 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    assert_eq!(get(&s0, "redex_span"), JsValue::NULL, "step 0 precedes any contraction, so there is no span");

    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "step 1 must succeed");
    let s1 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    let span1 = get(&s1, "redex_span");
    assert_ne!(span1, JsValue::NULL, "a frame after a step must locate the redex it contracted");
    assert_eq!(span1.js_typeof().as_string().as_deref(), Some("object"), "a `Span` crosses as an object");
    let start1 = num(&span1, "start");
    let end1 = num(&span1, "end");
    let text1 = get(&s1, "text").as_string().expect("text marshals as a string");
    assert!(start1 <= end1, "a span must not be inverted, got {start1}..{end1}");
    assert!(
        end1 as usize <= text1.len(),
        "the span must index THIS frame's own text (byte length {}), got end={end1}",
        text1.len()
    );
    assert_eq!(start1, 0.0, "step 1's redex is the Let's own tagged App, a ROOT path: its span starts at byte 0");

    // Step 2's redex is INTERIOR (its path is `["AppL"]`, not `[]`), so its span need not start at 0 —
    // the same distinction the native `redex_span_pinpoints_a_bound_occurrence_under_a_binder` test
    // exercises, checked here for the one thing only a real crossing can break: the key survives.
    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "step 2 must succeed");
    let s2 = call(&session, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    let span2 = get(&s2, "redex_span");
    assert_ne!(span2, JsValue::NULL, "step 2 also contracted a real redex");
    let start2 = num(&span2, "start");
    let end2 = num(&span2, "end");
    let text2 = get(&s2, "text").as_string().expect("text marshals as a string");
    assert!(start2 <= end2, "a span must not be inverted, got {start2}..{end2}");
    assert!(
        end2 as usize <= text2.len(),
        "the span must index THIS frame's own text (byte length {}), got end={end2}",
        text2.len()
    );
}

#[wasm_bindgen_test]
fn a_lambda_limitation_program_reports_a_tm_only_session() {
    // From `three_way_oracle.rs`'s `LAMBDA_LIMITATION_DEMOS`: the λ backend refuses a closure over a
    // captured `let mut`, and the TM backend runs it. A declined leg crossing the boundary is the path
    // most likely to be silently lossy, and §7 says the UI must render it honestly.
    let (diagnostics, session) = compile("let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)");
    assert_eq!(diagnostics.length(), 0, "the program is well-formed; only the λ backend refuses it");
    assert!(!session.is_null(), "a TM-only session is still a session");

    let lambda = call(&session, "lambdaStatus", &[]);
    assert_eq!(get(&lambda, "available"), JsValue::FALSE);
    let reason = get(&lambda, "reason").as_string().expect("reason marshals as a string");
    assert!(!reason.is_empty(), "the reason is the payload the UI needs, and it must survive the crossing");
    // `node: Option<NodeId>` — `Some` must arrive as a number, so the source pane can highlight it.
    assert!(get(&lambda, "node").as_f64().is_some(), "the refusal names a Core node, got {:?}", get(&lambda, "node"));
    // A declined leg has no run to report on, and `None` must arrive as `null` — not `undefined`, and
    // certainly not a made-up "Ended".
    assert!(get(&lambda, "run").is_null(), "there is no λ run to have a status, got {:?}", get(&lambda, "run"));

    // Every λ method but `lambdaStatus`, asked above, throws rather than aborting the module.
    for method in [
        "stepLambda",
        "lambdaState",
        "lambdaTree",
        "raiseLambdaCap",
        "rewindLambda",
        "forgetLambdaBefore",
        "lambdaValue",
        "runLambda",
    ] {
        let f: Function = get(&session, method).unchecked_into();
        let args = Array::new();
        args.push(&JsValue::from_f64(1_000_000.0));
        args.push(&JsValue::from_f64(1_000_000.0));
        assert!(Reflect::apply(&f, &session, &args).is_err(), "{method} must throw for an absent leg");
    }

    // The TM leg is unaffected and still steps.
    let tm = call(&session, "tmStatus", &[]);
    assert_eq!(get(&tm, "available"), JsValue::TRUE, "the TM backend does not decline this program");
    assert!(num(&tm, "width") > 0.0, "an available TM leg reports the width it fitted");
    assert_eq!(call(&session, "stepTm", &[]), JsValue::TRUE, "a TM-only session still steps");
}

/// An unknown encoding name is an error, not a silent default — a tape decoded under the wrong
/// encoding is not a degraded answer, it is a different program's answer.
#[wasm_bindgen_test]
fn an_unknown_encoding_is_refused_at_the_boundary() {
    assert!(redextape_wasm::compile("1 + 2", "trinary", None).is_err());
    assert!(redextape_wasm::compile("1 + 2", "", None).is_err());
    assert!(redextape_wasm::compile("1 + 2", "unary", None).is_ok());
    assert!(redextape_wasm::compile("1 + 2", "binary", None).is_ok());
}

/// A width outside `fieldWidths()` is refused here, as an unknown encoding is. Let through, it would reach the
/// session as a TM leg declined as too large to build, which is a claim about the program, not about the request.
#[wasm_bindgen_test]
fn a_width_outside_field_widths_is_refused_at_the_boundary() {
    for w in [0, 65, u32::MAX] {
        assert!(redextape_wasm::compile("1 + 2", "binary", Some(w)).is_err(), "width {w}");
    }
    for w in [None, Some(1), Some(4), Some(64)] {
        assert!(redextape_wasm::compile("1 + 2", "binary", w).is_ok(), "width {w:?}");
    }
}

/// `fieldWidths()` lists exactly core's widths, narrowest first, and a width from it reaches the TM leg: `1 + 2`
/// fits auto's first width under binary, so a leg at 16 can only be the pin's.
#[wasm_bindgen_test]
fn field_widths_lists_every_width_compile_pins() {
    let widths: Array = redextape_wasm::field_widths().expect("marshals").unchecked_into();
    let seen: Vec<f64> = widths.iter().map(|w| w.as_f64().expect("each width marshals as a number")).collect();
    let expected: Vec<f64> = redextape_core::tm::PINNED_FIELD_WIDTHS.map(|w| w as f64).collect();
    assert_eq!(seen, expected);

    let out = redextape_wasm::compile("1 + 2", "binary", Some(16)).expect("compile must not throw");
    let tm = call(&get(&out, "session"), "tmStatus", &[]);
    assert_eq!(num(&tm, "width"), 16.0);
}

/// A program the front end rejects yields diagnostics and a null session, and the diagnostics carry
/// their span and severity across intact — the shape the editor's gutter reads.
#[wasm_bindgen_test]
fn a_malformed_program_marshals_its_diagnostics() {
    let (diagnostics, session) = compile("let x = ;");
    assert!(session.is_null(), "no session for a program that does not analyze");
    assert!(diagnostics.length() > 0, "a parse error must be reported");

    let first = diagnostics.get(0);
    assert!(get(&first, "message").as_string().is_some_and(|m| !m.is_empty()));
    let span = get(&first, "span");
    assert!(span.is_object(), "a diagnostic carries its span, got {span:?}");
    assert!(num(&span, "end") >= num(&span, "start"), "the span survives as a well-formed range");
    // `Severity` is a fieldless enum: serde makes it the variant NAME, which is what a renderer
    // switches on.
    assert_eq!(get(&first, "severity").as_string().as_deref(), Some("Error"));
}

/// The depth guards must ANSWER rather than trap, on the one target where they were never calibrated.
///
/// **THIS TEST DELIBERATELY STAYS BELOW THE CRASH.** A wasm trap poisons the module for every later
/// case in this file, so nothing here may cross the line — the crash depth itself was measured once
/// by hand and is recorded in the roadmap, not asserted here.
///
/// NESTED PARENS RATHER THAN A LONG LIST LITERAL, and the difference is which guard is on trial.
/// `MAX_PARSE_DEPTH` counts `parse_binary`/block nesting ONLY; a list literal is `Expr::List { items }`
/// — flat in the AST — so 2,000 elements still parse and typecheck with zero diagnostics. Nesting is
/// what the front end bounds: counting literal parens WRITTEN, 299 is the deepest accepted and 300 is
/// the first depth refused. (The parser's own internal depth counter is a different quantity — it
/// first exceeds `MAX_PARSE_DEPTH` = 300 while parsing the 300th paren — and should not be read as a
/// count of parens written.)
#[wasm_bindgen_test]
fn a_deep_program_is_refused_rather_than_trapping() {
    // Deeper than `MAX_PARSE_DEPTH` (300), so the front end refuses it before any backend runs.
    let (diagnostics, session) = compile(&format!("{}0{}", "(".repeat(400), ")".repeat(400)));
    assert!(diagnostics.length() > 0, "a program past the parse guard is refused, not trapped");
    assert!(session.is_null(), "no session for a program that does not analyze");
}

/// Just under the guards, the whole pipeline runs in a browser — which is what says the guards are the
/// thing stopping deep input, rather than the module dying a little further along.
#[wasm_bindgen_test]
fn a_program_just_under_the_guard_still_compiles() {
    let elems = vec!["0"; 200].join(", ");
    let (diagnostics, session) = compile(&format!("[{elems}]"));
    assert_eq!(diagnostics.length(), 0, "200 elements is within every guard");
    assert!(!session.is_null(), "and it compiles in a browser, not only natively");
}

/// THE REGRESSION TEST FOR THE LINK ARG. It exercises the deepest recursion any front-end guard admits — λ
/// lowering at depth ~600 — rather than the parser's, which `a_deep_program_is_refused_rather_than_trapping`
/// above already covers. A 600-element list desugars to a 600-deep `cons`-`Apply` spine, which
/// `MAX_LAMBDA_LOWER_DEPTH` (700) admits — and on wasm32's stock 1 MiB shadow stack that aborts the module
/// with `RuntimeError: memory access out of bounds`. It returns here only because `.cargo/config.toml`
/// links with `-zstack-size=8388608`.
///
/// **THE λ ASSERTION IS THE LOAD-BEARING ONE.** Without it this case would still pass if the lowering
/// had DECLINED — no deep recursion, nothing exercised, a green test proving nothing. Only the λ leg
/// is asserted because 600 is past `MAX_LOWER_DEPTH`/`MAX_DEFUNC_DEPTH` (580), so the TM leg declines
/// and no machine runs — which is also why this case costs milliseconds rather than the ~12 seconds a
/// 400-element list does.
///
/// STILL BELOW THE CRASH: past 580 the TM lowering refuses, so the deepest input any guard admits is a
/// 699-element list, and bisecting the STACK SIZE puts its requirement between 2 and 3 MiB of the 8 given —
/// against the LIST spine specifically. A store-passing statement spine is fatter per level than that spine
/// (`MAX_LAMBDA_LOWER_DEPTH`'s doc gives the depth it overflowed at), so the true worst-reachable-case
/// margin is roughly **2.2x–3.4x** (see the roadmap entry for the full derivation).
#[wasm_bindgen_test]
fn a_deep_but_legal_program_needs_the_raised_shadow_stack() {
    let elems = vec!["0"; 600].join(", ");
    let (diagnostics, session) = compile(&format!("[{elems}]"));
    assert_eq!(diagnostics.length(), 0, "a 600-deep cons spine is inside every front-end guard");
    assert!(!session.is_null(), "and at 8 MiB it compiles instead of trapping");
    let lambda = call(&session, "lambdaStatus", &[]);
    assert_eq!(get(&lambda, "available"), JsValue::TRUE, "the λ lowering really recursed 600 deep");
}

/// THE DEPTH-TOLERANCE CASE, and it samples a REDUCED term rather than a compiled one. It MEASURES depth
/// rather than only checking `lambdaAst` came back non-null. A non-null result is true regardless of how
/// deep the sampled term was, since the node budget below is unreachable by construction; only reading
/// the arena's actual height, via `depth` above, can tell a shallow sample from a deep one.
///
/// NOT A REGRESSION TEST: there is no crash here to pin. What this is instead is a TRIPWIRE: a future
/// change that adds per-level recursion to `lambdaTree`'s marshaling, or that lowers the shadow
/// stack, has nothing to trap on today — this case is what would first notice, by no longer being
/// able to walk a term this deep without itself recursing into a stack it does not have.
///
/// The peak depth over samples at 100-step spacing is **1803**. The freshly compiled term alone is depth
/// 607; sampling only that would pin a depth well under half of what this program actually reaches
/// mid-reduction, which is why the loop steps rather than reading once. The assertion's threshold,
/// 1,500, sits with real margin below the observed peak and well above the compile-time floor, so a pass
/// means a mid-reduction depth was genuinely observed.
///
/// A GAP HONESTLY LEFT OPEN: 100-step sampling still discretizes a continuously changing depth, so the
/// true peak between two adjacent samples could exceed any single one caught here. This test does not
/// prove 1803 is the maximum, only that a depth in that neighborhood was reached.
///
/// THE HELPER ITSELF IS THE OTHER HALF OF THE POINT: `depth` is a consumer-side walk of the arena,
/// computed with one linear pass and no recursion — the capability the flat, pre-order shape exists to
/// provide. A `Box`-shaped payload would force this exact walk to recurse in JavaScript instead.
///
/// THE BUDGET IS DELIBERATELY UNREACHABLE: `usize` is 32 bits on wasm32, so 4,000,000,000 is a node
/// budget no term can exhaust. A refusal is a non-null `refused` with no arena to walk, so it would mean
/// the BUDGET stopped the build rather than the depth being tolerated; the `refused` assertions below
/// fail the case then, rather than let it pass for the wrong reason.
#[wasm_bindgen_test]
fn the_tree_tolerates_the_deepest_term_a_reduction_reaches() {
    let elems = vec!["0"; 600].join(", ");
    let (diagnostics, session) = compile(&format!("[{elems}]"));
    assert_eq!(diagnostics.length(), 0, "a 600-deep cons spine is inside every front-end guard");
    assert!(!session.is_null(), "and it compiles at 8 MiB");

    // This program normalizes in exactly 1,200 β-steps, so a 100-step chunk gives roughly a dozen
    // samples across the run — dense enough that a sample lands in the peak's neighbourhood rather than
    // straddling it entirely (the doc's open gap still applies).
    let mut chunks = 0;
    let mut depths: Vec<u32> = Vec::new();
    loop {
        let ast =
            call(&session, "lambdaTree", &[JsValue::from_f64(4_000_000_000.0), JsValue::from_f64(4_000_000_000.0)]);
        assert!(get(&ast, "refused").is_null(), "the arena crosses at chunk {chunks}");
        depths.push(depth(&ast));
        let status = call(&session, "runLambda", &[JsValue::from_f64(100.0)]);
        chunks += 1;
        assert!(chunks < 500, "this program normalizes well inside 500 chunks");
        if status.as_string().as_deref() != Some("Running") {
            break;
        }
    }

    let ast = call(&session, "lambdaTree", &[JsValue::from_f64(4_000_000_000.0), JsValue::from_f64(4_000_000_000.0)]);
    assert!(get(&ast, "refused").is_null(), "and on the normal form too");
    depths.push(depth(&ast));
    assert!(chunks > 1, "the loop must have actually stepped — one chunk means the run never ran");

    // MEASURED IN THIS BROWSER, THIS RUN: fourteen samples (thirteen mid-reduction plus the normal
    // form), `[607, 707, 807, 907, 1007, 1107, 1207, 1307, 1407, 1507, 1607, 1707, 1803, 1803]`, peak
    // 1803. 1,500 is comfortably below that peak — a margin of roughly 300 — and comfortably above the
    // 607 the compiled-but-unreduced term alone would give, so a passing run has actually observed a
    // mid-reduction depth, not merely the term this program starts from.
    let peak = depths.iter().copied().max().unwrap_or(0);
    assert!(peak > 1_500, "peak sampled depth was {peak}, expected > 1500; samples were {depths:?}");
}

/// MEASURES V8's OWN LIMITS on a nested plain JS object, independent of any type this crate marshals.
/// The design (`docs/superpowers/specs/2026-08-07-termnode-arena-design.md` §0) claims *"a 3,000-deep
/// nested object still traps a recursive JS walk or a `JSON.stringify`"*; a claim like this is not
/// established until a program chosen to break it has actually been run, and this test runs it, checking
/// both the design's own quoted 3,000 and the smaller 1,805 this project's own reduction is
/// independently measured to reach (a native run recorded in the roadmap; this file's own sampling above
/// measured 1,803).
///
/// BUILT ITERATIVELY: `nested_object` wraps one plain object per level in a loop, never recursing to
/// construct its own input — the fixture must not import the hazard it exists to measure.
///
/// In headless Chrome (`wasm-pack test --headless --chrome`), at depth 1,805 AND at the design's own
/// quoted depth of 3,000, `JSON.stringify` succeeds and the naive recursive walk also succeeds —
/// **neither traps at either depth.** `JSON.stringify` was not observed to fail at all, up through this
/// test's own 1,000,000-depth safety cap (V8's stringifier does not appear to recurse one native
/// call-stack frame per JS nesting level, unlike the walk below). The naive recursive walk has a real,
/// reproducible boundary: it survives up to 15,000 and fails by 15,031 (`RangeError: Maximum call stack
/// size exceeded`) — 5x past 3,000, and more than 8x past the 1,805 this project's own programs
/// actually reach.
///
/// VERDICT: the design's specific numeric claim does not hold on this stack. A 3,000-deep plain object
/// traps NEITHER a naive recursive JS walk NOR `JSON.stringify` in headless Chrome — the walk's own
/// boundary is roughly 5x deeper than 3,000, and `JSON.stringify` did not break within a cap more than
/// 300x deeper. What remains true, and is worth keeping separate from the falsified number: a JS object
/// CAN be built deep enough to overflow a naive recursive walk — the boundary is real, just at ~15,000
/// rather than 3,000 — and the arena's iterative `depth` helper above is what lets a consumer avoid ever
/// reaching for that recursive walk at all. The insurance is real; it is insurance against a depth
/// roughly 5x deeper than the design claimed, and `JSON.stringify` on this stack is not shown to be a
/// hazard at any depth this project's own programs could plausibly produce.
#[wasm_bindgen_test]
fn v8_native_limits_on_a_nested_plain_js_object() {
    /// Wraps `depth` plain objects around `null`, one key `"k"` per level: `{k:{k:{k:...null}}}}`.
    /// ITERATIVE, deliberately: this fixture must not recurse to build the very input meant to measure
    /// what recursion cannot survive.
    fn nested_object(depth: u32) -> JsValue {
        let mut acc = JsValue::NULL;
        for _ in 0..depth {
            let level = Object::new();
            Reflect::set(&level, &JsValue::from_str("k"), &acc)
                .unwrap_or_else(|e| panic!("Reflect::set failed while building a nested object: {e:?}"));
            acc = level.into();
        }
        acc
    }

    /// `true` iff `JSON.stringify` completes on `v` without throwing.
    fn stringify_survives(v: &JsValue) -> bool {
        JSON::stringify(v).is_ok()
    }

    /// The one deliberately recursive function this file contains — see this test's own doc: it is
    /// the thing under measurement, and it lives in JavaScript, not Rust (the module-wide iterative
    /// rule binds Rust walks, not the JS program being measured). A named inner function DECLARATION,
    /// not the anonymous outer function `Function::new_with_args` itself returns, so it has a name to
    /// call recursively.
    fn recursive_walker() -> Function {
        Function::new_with_args(
            "o",
            "function walk(o) { \
                 if (o === null || typeof o !== 'object') return 0; \
                 return 1 + walk(o.k); \
             } \
             return walk(o);",
        )
    }

    /// `true` iff `walker(v)` completes without throwing (a `RangeError: Maximum call stack size
    /// exceeded` on a deep enough `v`).
    fn walk_survives(walker: &Function, v: &JsValue) -> bool {
        let args = Array::new();
        args.push(v);
        Reflect::apply(walker, &JsValue::UNDEFINED, &args).is_ok()
    }

    /// Coarse bisection, by design — exact-frame precision is not the point. `probe` is
    /// assumed true-then-false as `n` grows (more nesting only costs more stack, never less): doubles
    /// `hi` until `probe` fails or `cap` is hit, then narrows to within 50.
    fn find_breakpoint(cap: u32, mut probe: impl FnMut(u32) -> bool) -> (u32, u32) {
        let mut lo = 0u32;
        let mut hi = 1_000u32.min(cap);
        while probe(hi) {
            lo = hi;
            if hi >= cap {
                return (lo, hi); // never broke within the safety cap
            }
            hi = hi.saturating_mul(2).min(cap);
        }
        while hi - lo > 50 {
            let mid = lo + (hi - lo) / 2;
            if probe(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo, hi)
    }

    let walker = recursive_walker();

    // The two numbers the verdict in this test's doc turns on: the design's own quoted depth, and
    // the smaller depth this project's own reduction is independently measured to reach.
    let designs_quoted_depth = 3_000u32;
    let reachable = 1_805u32;
    let stringify_at_quoted = stringify_survives(&nested_object(designs_quoted_depth));
    let walk_at_quoted = walk_survives(&walker, &nested_object(designs_quoted_depth));
    let stringify_at_reachable = stringify_survives(&nested_object(reachable));
    let walk_at_reachable = walk_survives(&walker, &nested_object(reachable));

    // Coarse bisection to find roughly where each actually breaks, independent of the two fixed
    // depths above.
    let cap = 1_000_000u32;
    let (stringify_lo, stringify_hi) = find_breakpoint(cap, |n| stringify_survives(&nested_object(n)));
    let (walk_lo, walk_hi) = find_breakpoint(cap, |n| walk_survives(&walker, &nested_object(n)));

    console_log(&format!(
        "V8 native limits on a nested plain JS object -- at depth {designs_quoted_depth} \
         (the design's own quoted depth): \
         stringify_ok={stringify_at_quoted} walk_ok={walk_at_quoted}. At depth {reachable} (this \
         project's own reachable depth): stringify_ok={stringify_at_reachable} \
         walk_ok={walk_at_reachable}. Bisected: stringify ok up to {stringify_lo}, fails by \
         {stringify_hi} (cap {cap}); walk ok up to {walk_lo}, fails by {walk_hi} (cap {cap})."
    ));

    // THE LOAD-BEARING ASSERTIONS. First, the design's own quoted number: at depth 3,000, the claim
    // says both operations trap. Measured, neither does.
    assert!(
        stringify_at_quoted,
        "JSON.stringify trapped at depth {designs_quoted_depth}, the design's own quoted depth -- the \
         claim would be correct after all"
    );
    assert!(
        walk_at_quoted,
        "the naive recursive walk trapped at depth {designs_quoted_depth}, the design's own quoted \
         depth -- the claim would be correct after all"
    );
    // Second, the smaller depth this project's own programs are actually measured to reach -- the
    // narrower and more directly relevant question.
    assert!(stringify_at_reachable, "JSON.stringify trapped at depth {reachable}, the project's own reachable depth");
    assert!(
        walk_at_reachable,
        "the naive recursive walk trapped at depth {reachable}, the project's own reachable depth"
    );

    // The walk's own measured boundary is real and reproducible: it must be found (not just "didn't
    // break within the cap"), and it must sit comfortably above the design's own quoted depth -- which
    // is the actual insurance the arena's iterative `depth` helper buys a consumer.
    assert!(walk_hi <= cap, "the recursive walk never broke within the {cap}-depth safety cap");
    assert!(
        walk_lo > designs_quoted_depth,
        "the recursive walk's measured survival boundary ({walk_lo}) does not clear the design's own \
         quoted depth ({designs_quoted_depth}) -- the arena's iterative walk would no longer be buying \
         real headroom over the hazard as described"
    );
}

/// `analyze` and `captureClasses`, both reachable as module-level functions rather than as prototype
/// methods, because there is nothing to look either of them up on.
#[wasm_bindgen_test]
fn the_free_exports_need_no_session() {
    let clean: Array = redextape_wasm::analyze("let x = 40; x + 2").expect("marshals").unchecked_into();
    assert_eq!(clean.length(), 0, "a clean program has no diagnostics");
    let errs: Array = redextape_wasm::analyze("let x = ;").expect("marshals").unchecked_into();
    assert!(errs.length() > 0, "a parse error is reported");
    assert_eq!(get(&errs.get(0), "severity").as_string().as_deref(), Some("Error"));

    // `captureClasses()` -> `[languageId, [captureName, TokenClassName][]][]`, also reachable with no
    // session — the shape `web/src/colour.ts`'s `CaptureTable` reads.
    let tables: Array = redextape_wasm::capture_classes().expect("marshals").unchecked_into();
    assert_eq!(tables.length(), 4, "four languages share one capture-class vocabulary");
    for i in 0..tables.length() {
        let entry: Array = tables.get(i).unchecked_into();
        assert_eq!(entry.length(), 2, "each entry is a [languageId, rows] pair");
        assert!(entry.get(0).as_string().is_some(), "languageId marshals as a string");
        let rows: Array = entry.get(1).unchecked_into();
        assert!(rows.length() > 0, "language {i} has at least one capture row");
        let row: Array = rows.get(0).unchecked_into();
        assert_eq!(row.length(), 2, "each row is a [captureName, TokenClassName] pair");
        assert!(row.get(0).as_string().is_some(), "captureName marshals as a string");
        assert!(row.get(1).as_string().is_some(), "TokenClassName marshals as its variant name");
    }
}

/// All three legs, through the glue, agreeing. `Decoded` is an externally tagged enum with struct
/// variants — the shape most likely to be mangled by a serializer — so its tag and payload are both
/// read rather than only its presence.
#[wasm_bindgen_test]
fn all_three_legs_agree_across_the_boundary() {
    let (_, session) = compile("let x = 40; x + 2");

    // Before the λ run, its value is `Unfinished`: a unit variant, which serde renders as a bare
    // string rather than an object.
    let before = call(&session, "lambdaValue", &[]);
    assert_eq!(before.as_string().as_deref(), Some("Unfinished"), "got {before:?}");

    // The chunked loop: three steps at a time, exactly as a renderer drives it.
    let mut chunks = 0;
    loop {
        let st = call(&session, "runLambda", &[JsValue::from_f64(3.0)]);
        chunks += 1;
        assert!(chunks <= 100, "this program normalizes in 7 β-steps");
        match st.as_string().as_deref() {
            Some("Running") => continue,
            Some("Ended") => break,
            other => panic!("unexpected status {other:?}"),
        }
    }
    assert_eq!(chunks, 3, "7 steps at 3 per chunk ends inside the third");

    // `Value { text }` is a struct variant: serde renders it as `{ Value: { text: "42" } }`.
    //
    // Measured in this browser rather than assumed, because the renderer reads exactly this. A probe
    // run of `JSON.stringify` on `before` and on the three values below reported, verbatim:
    //
    // ```
    // before    = "Unfinished"
    // lambda    = {"Value":{"text":"42"}}
    // tm        = {"Value":{"text":"42"}}
    // reference = {"Value":{"text":"42"}}
    // ```
    //
    // So `Decoded` is externally tagged with no envelope of its own: a unit variant IS the bare
    // variant-name string, and a struct variant is a one-key object whose value is the fields. This is
    // `serde-wasm-bindgen`'s documented behaviour and not an accident of `serialize_missing_as_null` —
    // `ser.rs` renders unit variants as strings "for compatibility with serde-json" and wraps struct
    // variants in a fresh `Object` keyed by the variant name.
    let expected = |v: &JsValue| {
        let inner = get(v, "Value");
        assert!(inner.is_object(), "a decoded value is a tagged object, got {v:?}");
        get(&inner, "text").as_string()
    };
    let lambda = call(&session, "lambdaValue", &[]);
    let tm = call(&session, "tmValue", &[]);
    let reference = call(&session, "evaluate", &[]);
    assert_eq!(expected(&lambda).as_deref(), Some("42"), "λ");
    assert_eq!(expected(&tm).as_deref(), Some("42"), "TM");
    assert_eq!(expected(&reference).as_deref(), Some("42"), "reference");

    // `evaluateWithBudget` is the one export a caller reaches for when it cannot afford `evaluate`'s
    // five-million-step worst case, so BOTH of its outcomes are read here rather than only the happy
    // one — a budget that finishes must answer exactly what `evaluate` answered, and a budget that does
    // not must come back as a tagged `Fault` rather than as an abort or an empty value. Its `budget`
    // takes a plain JS `number` like the two raises: passing one to a `u64` parameter throws
    // `TypeError: Cannot convert 1000000 to a BigInt`, so this call succeeding IS that assertion.
    let generous = call(&session, "evaluateWithBudget", &[JsValue::from_f64(1_000_000.0)]);
    assert_eq!(expected(&generous).as_deref(), Some("42"), "a budget the program finishes inside");
    let starved = call(&session, "evaluateWithBudget", &[JsValue::from_f64(1.0)]);
    let fault = get(&starved, "Fault");
    assert!(fault.is_object(), "a spent budget is a tagged Fault, got {starved:?}");
    let message = get(&fault, "message").as_string().expect("a fault carries its message across");
    assert!(message.contains("budget"), "the fault must name what ran out, got {message:?}");

    // `tmValue` needed no stepping: the answer came from the run `compile` performed.
    let tm_status = call(&session, "tmStatus", &[]);
    assert_eq!(num(&tm_status, "total_steps"), 2870.0, "the whole run's length");
    assert_eq!(
        get(&tm_status, "run").as_string().as_deref(),
        Some("Running"),
        "and the cursor has not moved — total_steps is not about the cursor"
    );
}

/// The picker's list comes from the registry rather than from a hand-written TypeScript array.
///
/// THREE ASSERTIONS, NOT ONE: that the list is non-empty and names both shipped kinds, that every
/// name it advertises is one `compile` actually accepts, and that the list is exactly
/// `EncodingKind::ALL`'s names in declaration order. The second is what makes this a check on the
/// `encoding_kinds!` registry rather than on a copy of it — a row added to the macro with a broken
/// `parse` arm would pass the first and fail the second. But soundness alone is silent about a row the
/// export drops: a hand-written `vec!["unary", "binary"]` would pass both of those checks forever. The
/// third assertion is the completeness half — it fails the moment `EncodingKind::ALL` grows a kind that
/// `encodings()` does not report, which is the exact drift this export exists to prevent.
#[wasm_bindgen_test]
fn encodings_lists_every_name_compile_accepts() {
    let names: Array = redextape_wasm::encodings().expect("marshals").unchecked_into();
    assert!(names.length() >= 2, "the registry ships at least unary and binary");

    let mut seen: Vec<String> = Vec::new();
    for i in 0..names.length() {
        let name = names.get(i).as_string().expect("each encoding name marshals as a string");
        assert!(
            redextape_wasm::compile("let x = 40; x + 2", &name, None).is_ok(),
            "`compile` rejected {name:?}, which `encodings()` advertises"
        );
        seen.push(name);
    }
    assert!(seen.iter().any(|n| n == "unary"), "got {seen:?}");
    assert!(seen.iter().any(|n| n == "binary"), "got {seen:?}");

    let expected: Vec<&str> = EncodingKind::ALL.iter().map(|k| k.name()).collect();
    assert_eq!(seen, expected, "`encodings()` must list exactly `EncodingKind::ALL`, in declaration order");
}

/// `tapeNames` crosses as an array of strings, and its length is the lowering's `TAPES`.
///
/// PINNED SEPARATELY FROM `tmProgram().tapes` ON PURPOSE. They agree for a compiled machine and are
/// different facts — one is this compiler's convention, the other is the machine in hand — so a test
/// that read only one would not notice the two coming apart.
#[wasm_bindgen_test]
fn tape_names_are_five_strings_in_tape_order() {
    let names: Array = redextape_wasm::tape_names().expect("tapeNames returns Ok").unchecked_into();
    assert_eq!(names.length(), 5, "the lowering emits five tapes");
    assert_eq!(names.get(0).as_string().as_deref(), Some("REG"));
    assert_eq!(names.get(4).as_string().as_deref(), Some("BOX"));
}

/// `linkIndex(byteBudget)` must cross as one string, one nullable cut, and ELEVEN TYPED ARRAYS — never
/// as serde's arrays-of-objects. That trade is measured, not stylistic: `list60`'s index is 552 KB as objects
/// against ~220 KB as typed arrays. A plain JS `Array` would still satisfy a naive length check, which is why
/// every field below is checked with `is_instance_of` against its specific typed-array kind rather than merely
/// for a `length`.
#[wasm_bindgen_test]
fn link_index_crosses_as_typed_arrays() {
    let (diagnostics, session) = compile("let x = 40; x + 2");
    assert_eq!(diagnostics.length(), 0, "a clean program has no diagnostics");
    assert!(!session.is_null(), "a clean program has a session");

    let index = call(&session, "linkIndex", &[JsValue::from_f64(65_536.0)]);

    // A string, a nullable cut string, and eleven typed arrays. If any leg came back as a plain Array,
    // serde crept in.
    assert!(get(&index, "lambdaText").as_string().is_some_and(|s| !s.is_empty()), "lambdaText must be text");
    assert_eq!(get(&index, "lambdaCut"), JsValue::NULL, "a small program fits the byte budget whole");
    for k in [
        "lambdaSpanStart",
        "lambdaSpanEnd",
        "lambdaNodeStart",
        "lambdaNodeEnd",
        "lambdaNodeId",
        "sourceNodeStart",
        "sourceNodeEnd",
        "sourceNodeId",
    ] {
        let field = get(&index, k);
        assert!(field.is_instance_of::<js_sys::Uint32Array>(), "{k} must be a Uint32Array, got {field:?}");
    }
    assert!(
        get(&index, "lambdaSpanClass").is_instance_of::<js_sys::Uint8Array>(),
        "lambdaSpanClass must be a Uint8Array"
    );
    assert!(get(&index, "tmOwner").is_instance_of::<js_sys::Int32Array>(), "tmOwner must be an Int32Array");
    assert!(get(&index, "rxmOwner").is_instance_of::<js_sys::Int32Array>(), "rxmOwner must be an Int32Array");

    // The three legs must be internally consistent: every triad's three columns share one length, and
    // `tmOwner`'s length is checked against a count obtained INDEPENDENTLY rather than merely positive
    // -- a positivity check cannot catch an off-by-one in the `owner` loop's bound, but comparing
    // against `tmProgram().states`, a different code path over the same machine, can.
    let len = |k: &str| {
        Reflect::get(&get(&index, k), &JsValue::from_str("length")).ok().and_then(|v| v.as_f64()).unwrap_or(-1.0)
    };
    assert_eq!(len("lambdaSpanStart"), len("lambdaSpanEnd"), "lambda span start/end columns must be the same length");
    assert_eq!(
        len("lambdaSpanStart"),
        len("lambdaSpanClass"),
        "lambda span start/class columns must be the same length"
    );
    assert_eq!(len("lambdaNodeStart"), len("lambdaNodeEnd"), "lambda node start/end columns must be the same length");
    assert_eq!(len("lambdaNodeStart"), len("lambdaNodeId"), "lambda node span/id columns must be the same length");
    assert_eq!(len("sourceNodeStart"), len("sourceNodeEnd"), "source node start/end columns must be the same length");
    assert_eq!(len("sourceNodeStart"), len("sourceNodeId"), "source node span/id columns must be the same length");
    assert!(len("sourceNodeStart") > 0.0, "this fixture has source nodes to link");

    let program = call(&session, "tmProgram", &[]);
    let states: Array = get(&program, "states").unchecked_into();
    assert_eq!(
        len("tmOwner"),
        f64::from(states.length()),
        "tmOwner must have exactly one entry per state tmProgram reports, obtained independently"
    );
    let rxm_program = call(&session, "rxmProgram", &[]);
    let listing: Array = get(&rxm_program, "listing").unchecked_into();
    assert_eq!(
        len("rxmOwner"),
        f64::from(listing.length()),
        "rxmOwner must have exactly one entry per instruction rxmProgram lists, obtained independently"
    );
}

/// `Session::link_index`'s own doc calls it "total over either absence" -- a declined λ backend must
/// still cross as an empty λ leg rather than throwing, and the source/TM legs must be unaffected.
/// `LinkIndex::build` already has native coverage for this in `redextape-core`; this drives the WIRING
/// through the actual wasm export, which is where a `None`-handling mistake would bite a real caller.
///
/// THE FIXTURE IS FOUND, NOT GUESSED: the identical program `a_lambda_limitation_program_reports_a_tm_
/// only_session` above already uses, which is `session.rs`'s own `LAMBDA_DECLINES` test constant (in
/// turn copied from `three_way_oracle.rs`'s `LAMBDA_LIMITATION_DEMOS`) -- a closure over a captured `let
/// mut` is a mutable capture, which the λ backend declines with `LowerError` rather than risk a silent
/// miscompile, while the TM backend runs it.
///
/// `lambdaStatus().available` IS ASSERTED FALSE FIRST, deliberately: without it, this test would
/// silently degrade into a duplicate of `link_index_crosses_as_typed_arrays` above the moment this
/// program stopped declining, rather than failing loudly.
#[wasm_bindgen_test]
fn link_index_survives_a_declined_lambda_leg() {
    let (diagnostics, session) = compile("let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)");
    assert_eq!(diagnostics.length(), 0, "the program is well-formed; only the λ backend refuses it");
    assert!(!session.is_null(), "a TM-only session is still a session");

    let lambda = call(&session, "lambdaStatus", &[]);
    assert_eq!(get(&lambda, "available"), JsValue::FALSE, "this fixture must actually decline the λ leg");

    // `call` panics if `linkIndex` throws (see its own doc): a declined leg must return `Ok`, not
    // poison the module, which is `lib.rs`'s stated first rule.
    let index = call(&session, "linkIndex", &[JsValue::from_f64(65_536.0)]);

    assert_eq!(get(&index, "lambdaText").as_string().as_deref(), Some(""), "a declined λ leg prints no text");
    assert_eq!(get(&index, "lambdaCut"), JsValue::NULL, "nothing was printed, so nothing was cut");

    let len = |k: &str| {
        Reflect::get(&get(&index, k), &JsValue::from_str("length")).ok().and_then(|v| v.as_f64()).unwrap_or(-1.0)
    };
    for k in ["lambdaSpanStart", "lambdaSpanEnd", "lambdaSpanClass", "lambdaNodeStart", "lambdaNodeEnd", "lambdaNodeId"]
    {
        assert_eq!(len(k), 0.0, "{k} must be empty when the λ leg declined, got {}", len(k));
    }
    assert!(len("sourceNodeStart") > 0.0, "the source leg does not depend on the λ backend");
    assert!(len("tmOwner") > 0.0, "the TM leg compiled fine and owns at least one state");
    assert!(len("rxmOwner") > 0.0, "the program lowers to rxm, so its instructions have owners too");
}

/// n=2,900 because THIS test runs on the page thread, whose ceiling is term depth 2,833: at 2,900
/// the uncapped walk exhausts the page stack, so the assertion bites where the test actually runs.
/// The worker-thread cases live in `web/tests/browser/depth-cap.test.ts` — `wasm_bindgen_test` runs
/// on the page, and `run_in_dedicated_worker` would re-home every test in this file to buy two.
#[wasm_bindgen_test]
fn a_term_past_the_print_cap_is_bounded_rather_than_fatal() {
    let (_, session) = compile("let x = 2900; x + 1");
    assert!(!session.is_null(), "a large literal still compiles");

    let index = call(&session, "linkIndex", &[JsValue::from_f64(65_536.0)]);
    assert_eq!(
        get(&index, "lambdaCut").as_string().as_deref(),
        Some("Depth"),
        "a term deeper than MAX_PRINT_DEPTH must report a depth cut, not walk to its own depth"
    );

    // A call AFTER the one under test. If the first had aborted mid-flight, wasm-bindgen's
    // reentrancy borrow would still be held and this would throw "already borrowed" forever.
    let again = call(&session, "linkIndex", &[JsValue::from_f64(65_536.0)]);
    assert!(!again.is_null(), "the session survives its own bounded print");
}

/// A `LambdaScratch` crosses as a HANDLE beside plain diagnostics, and six of its methods are
/// reachable on the prototype. Same shape as `compile`, and asserted the same way — through `Reflect`,
/// because a method missing from the generated glue is exactly what this tier exists to catch and
/// holding the Rust value would prove nothing about the glue.
///
/// **THE ABSENT METHODS ARE ASSERTED TOO, AND THAT IS THE HALF THAT MATTERS.** Design decision 2 is
/// that a method needing a `ty` or a `SourceMap` DOES NOT EXIST on a scratch rather than existing and
/// declining, so `lambdaValue`, `sourceSpan` and `linkIndex` must be `undefined` on this prototype. A
/// renderer that feature-detects them is the consumer this protects: an available-and-throwing method
/// looks identical to a working one until it is called.
///
/// That runtime check is the browser half; `scratch_methods_that_must_not_exist` below is the
/// compile-time half, and it is the one the ordinary `cargo clippy --all-targets` gate enforces.
#[wasm_bindgen_test]
fn a_lambda_scratch_crosses_as_a_handle_and_steps() {
    let out = redextape_wasm::lambda_scratch("(\\x. x) (\\y. y)").expect("lambdaScratch must not throw");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert_eq!(diagnostics.length(), 0, "a well-formed term has no diagnostics");
    let scratch = get(&out, "scratch");
    assert!(!scratch.is_null(), "a well-formed term yields a scratch handle");

    let status = call(&scratch, "lambdaStatus", &[]);
    assert_eq!(get(&status, "available"), JsValue::TRUE, "a scratch that exists has its leg");
    assert_eq!(get(&status, "run").as_string().as_deref(), Some("Running"), "a fresh cursor has not ended");

    assert_eq!(call(&scratch, "stepLambda", &[]), JsValue::TRUE, "this term takes a step");
    assert_eq!(call(&scratch, "stepLambda", &[]), JsValue::FALSE, "and exactly one");
    let ended = call(&scratch, "lambdaStatus", &[]);
    assert_eq!(get(&ended, "run").as_string().as_deref(), Some("Ended"), "normalized, not capped");

    let state = call(&scratch, "lambdaState", &[JsValue::from_f64(1_000_000.0)]);
    assert_eq!(get(&state, "text").as_string().as_deref(), Some("λy. y"), "the identity applied to the identity");
    assert_eq!(num(&state, "step"), 1.0);

    let tree = call(&scratch, "lambdaTree", &[JsValue::from_f64(1_000_000.0), JsValue::from_f64(1_000_000.0)]);
    assert!(get(&tree, "refused").is_null(), "an unreachable node budget yields a tree");
    assert_eq!(depth(&tree), 1, "`λy. y` is one binder over one variable");

    // `raiseLambdaCap` returns `void` rather than a `Result` — there is no absent leg for it to throw
    // about — and `runLambda` still answers a `RunStatus` string. Both are called so the glue is
    // exercised, not merely declared.
    call(&scratch, "raiseLambdaCap", &[JsValue::from_f64(1_000.0)]);
    let run = call(&scratch, "runLambda", &[JsValue::from_f64(10.0)]);
    assert_eq!(run.as_string().as_deref(), Some("Ended"), "a normalized run stays ended");

    for absent in ["lambdaValue", "sourceSpan", "linkIndex", "tmProgram", "evaluate"] {
        assert!(
            get(&scratch, absent).is_undefined(),
            "`{absent}` must not exist on a LambdaScratch — decision 2 removes it rather than letting it decline"
        );
    }
}

/// Unparseable λ text is diagnostics beside a NULL handle, which is the shape a pane's error state
/// reads. Asserted through the boundary because `scratch: null` is assembled by hand in `lib.rs`
/// (`JsValue::NULL`, not serde's `undefined`) and nothing else checks that it arrives as `null`.
#[wasm_bindgen_test]
fn unparseable_lambda_text_crosses_as_diagnostics_and_a_null_handle() {
    let out = redextape_wasm::lambda_scratch("(\\x.").expect("lambdaScratch must not throw on bad input");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert!(diagnostics.length() > 0, "an unterminated abstraction must be reported");
    let scratch = get(&out, "scratch");
    assert_eq!(scratch, JsValue::NULL, "no term, no handle — and `null`, not `undefined`");
}

/// `lambdaScratchAt` forks a scratch from mid-history and hands back the text that built it,
/// through the boundary — the marshalling this tier exists to catch, not the reduction itself (that is
/// `session.rs`'s `lambda_scratch_at_*` unit tests).
#[wasm_bindgen_test]
fn lambda_scratch_at_returns_a_handle_and_the_text_that_built_it() {
    let out = redextape_wasm::lambda_scratch_at("(\\x. x) (\\y. y)", 1, 65_536).expect("marshals");
    let text = get(&out, "text");
    // `λ`, NOT `\`. `lambda/syntax.rs`'s binder spelling is asymmetric on purpose — the parser
    // accepts both, the printer emits only `λ` — and past step 0 `text` is a reparsed PRINT, never the
    // caller's `src`; at step 0 it is `src` as given.
    assert_eq!(text.as_string().as_deref(), Some("λy. y"));
    let scratch = get(&out, "scratch");
    assert!(!scratch.is_null(), "a term that parsed must yield a handle");
}

/// `ForkedAt`'s one fact, not two independent nullables: `scratch` and `text` are null together.
#[wasm_bindgen_test]
fn lambda_scratch_at_nulls_both_fields_when_the_text_does_not_parse() {
    let out = redextape_wasm::lambda_scratch_at("(\\x.", 0, 65_536).expect("marshals");
    for field in ["scratch", "text"] {
        assert!(get(&out, field).is_null(), "{field} must be null when no scratch was built");
    }
}

/// A headerless `.tm` file crosses as a runnable machine, and `tmStatus().header` is `false`
/// so the pane can say the configuration was invented (decision 6). Asserted through the glue because
/// `tmStatus` on this type answers a DIFFERENT wire shape from `Session::tmStatus` — no `total_steps`,
/// a `header` boolean, and `width`/`run` that are never null — and a renderer switching on the wrong
/// one would read `undefined` rather than fail.
#[wasm_bindgen_test]
fn a_headerless_tm_scratch_runs_and_says_its_configuration_was_invented() {
    let src = "tapes 1\nstart scan\n\nstate scan:\n  [1] -> write [*], move [R], goto scan\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n";
    let out = redextape_wasm::tm_scratch(src).expect("tmScratch must not throw");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert_eq!(diagnostics.length(), 0, "a missing header is not a diagnostic");
    let scratch = get(&out, "scratch");
    assert!(!scratch.is_null(), "a headerless file is still a machine");

    let status = call(&scratch, "tmStatus", &[]);
    assert_eq!(get(&status, "available"), JsValue::TRUE);
    assert_eq!(get(&status, "header"), JsValue::FALSE, "decision 6: the pane must be able to say this");
    assert_eq!(num(&status, "width"), 4.0, "MIN_FIELD_WIDTH, invented because the file named none");
    assert_eq!(get(&status, "run").as_string().as_deref(), Some("Running"));
    assert!(
        get(&status, "total_steps").is_undefined(),
        "a scratch is stepped, never described-run — there is no whole-run length for it to report"
    );

    // Blank tape, then the mark the one rule writes. A tape's window crosses as one string, a cell a character.
    let before = call(&scratch, "tmState", &[JsValue::from_f64(3.0)]);
    let tape0 = Array::from(&get(&before, "window")).get(0).as_string().expect("a tape's window is one string");
    assert_eq!(tape0.chars().next(), Some('_'), "a headerless machine starts on blank tape");
    assert_eq!(get(&before, "source_node"), JsValue::NULL, "a scratch has no lowering, so no owner");

    assert_eq!(call(&scratch, "stepTm", &[]), JsValue::TRUE, "the wildcard rule fires on the blank");
    assert_eq!(call(&scratch, "stepTm", &[]), JsValue::FALSE, "and lands in the accept state");
    let ended = call(&scratch, "tmStatus", &[]);
    assert_eq!(get(&ended, "run").as_string().as_deref(), Some("Ended"));

    let program = call(&scratch, "tmProgram", &[]);
    assert_eq!(num(&program, "width"), 4.0, "tmProgram and tmStatus must agree on the width");
    assert_eq!(num(&program, "tapes"), 1.0);

    let cells: Array =
        call(&scratch, "tapeSlice", &[JsValue::from_f64(0.0), JsValue::from_f64(0.0), JsValue::from_f64(4.0)])
            .unchecked_into();
    assert_eq!(cells.get(0).as_string().as_deref(), Some("1"), "the rule wrote its mark");

    call(&scratch, "raiseTmCap", &[JsValue::from_f64(10.0), JsValue::from_f64(10.0)]);

    for absent in ["tmValue", "sourceSpan", "linkIndex", "lambdaState", "evaluate"] {
        assert!(
            get(&scratch, absent).is_undefined(),
            "`{absent}` must not exist on a TmScratch — decision 2 removes it rather than letting it decline"
        );
    }
}

/// A headered file's `tmScratch` answer carries a value run beside the scratch, and a headerless one carries `null`
/// there: decision 2's absence at construction, which leaves `tmValue` off the scratch and pinned below. What only
/// this tier can see is the wire: every count a value run and a reduced status report crosses as a JS number, and the
/// scratch's own tape names cross per file.
#[wasm_bindgen_test]
fn a_headered_tm_scratch_carries_a_value_run_that_reports_in_numbers() {
    let headerless =
        redextape_wasm::tm_scratch("tapes 1\nstart s\n\nstate s: accept\n").expect("tmScratch must not throw");
    assert!(!get(&headerless, "scratch").is_null());
    assert!(get(&headerless, "value").is_null(), "no header, no result type, no value run");

    let stuck = "tapes 1\nstart stuck\nversion 2\nencoding unary\nwidth 4\nslots 0\nresult Nat\nreduced single-tape 5\nsteps 1\n\nstate stuck:\n";
    let out = redextape_wasm::tm_scratch(stuck).expect("tmScratch must not throw");
    let (scratch, value) = (get(&out, "scratch"), get(&out, "value"));
    assert!(!value.is_null(), "a headered file has a value run");

    let run = call(&value, "run", &[JsValue::from_f64(1_000.0)]);
    assert_eq!(get(&run, "run").as_string().as_deref(), Some("Ended"));
    assert_eq!(num(&run, "steps"), 0.0);
    assert_eq!(num(&run, "cap"), 1.0, "the header's recorded count, as a number");
    let decoded = call(&value, "value", &[]);
    let message = get(&get(&decoded, "Fault"), "message").as_string().expect("a fault message");
    assert!(message.contains("`stuck`"), "{message}");

    let reduction = get(&call(&scratch, "tmStatus", &[]), "reduction");
    assert_eq!(num(&reduction, "steps"), 1.0);
    let stages: Array = get(&reduction, "stages").unchecked_into();
    assert_eq!(stages.get(0).as_string().as_deref(), Some("single-tape"));
    let names: Array = call(&scratch, "tapeNames", &[]).unchecked_into();
    assert_eq!(names.get(0).as_string().as_deref(), Some("5 tapes, interleaved"));
}

/// TM text that does not parse to a machine crosses as diagnostics beside a NULL handle, the same
/// shape `lambdaScratch` uses. A missing header is deliberately NOT one of these cases.
#[wasm_bindgen_test]
fn untranslatable_tm_text_crosses_as_diagnostics_and_a_null_handle() {
    let out = redextape_wasm::tm_scratch("tapes 1\nstart s\nstate s:\n  [*] -> write [*], move [S], goto nowhere\n")
        .expect("tmScratch must not throw on bad input");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert!(diagnostics.length() > 0, "an unresolvable goto must be reported");
    assert_eq!(get(&out, "scratch"), JsValue::NULL, "no machine, no handle — and `null`, not `undefined`");
}

/// **THE WIRE CARRIES A STRING OR A NULL, AND THE NATIVE TIER CANNOT SEE WHICH.** `Session::tm_text`
/// (the `#[wasm_bindgen]` method, not `session::Session::tm_text`) returns `JsValue` and matches its
/// `Option<String>` explicitly rather than crossing the boundary as a bare `Option` — wasm-bindgen's
/// native ABI marshals `None` as `undefined`, not `null`, and this method does not call `to_value`, so
/// `redextape-wire`'s `to_value`'s `serialize_missing_as_null(true)` setting does not reach it. Which one arrives is a
/// property of the boundary and is asserted here — on the available leg in this case, and on a declined
/// one in `declined_tm_text_crosses_as_null_not_undefined` below — because `protocol.ts` types the field
/// `string | null`.
#[wasm_bindgen_test]
fn tm_text_crosses_as_a_string() {
    let (_, session) = compile("let x = 40; x + 2");
    let text = call(&session, "tmText", &[]);
    assert!(text.is_string() || text.is_null(), "tmText must cross as a string or null, got {text:?}");
}

/// **THE CASE THE ABOVE TEST CANNOT REACH.** `"let x = 40; x + 2"` has an available TM leg, so
/// `text.is_string() || text.is_null()` there is satisfied by the `Some` arm alone — a bare
/// `Option<String>` return would pass it too, `undefined` included, since `is_null()` is never the
/// disjunct that has to hold. `"let mut n = 1; while n > 0 { n = n + 1; } n"` declines with
/// `TmDecline::Overflow` under unary encoding (pinned by `session.rs`'s
/// `a_declined_tm_leg_reports_no_total_steps`), so it exercises the `None` arm and can tell `null` from
/// `undefined` apart. `is_null()` and not `is_string() || is_null()`: `undefined` must fail this
/// assertion, not merely be permitted to pass it.
#[wasm_bindgen_test]
fn declined_tm_text_crosses_as_null_not_undefined() {
    let (_, session) = compile("let mut n = 1; while n > 0 { n = n + 1; } n");
    // Without this guard, a regression in the fixture's decline behavior would be misdirected as
    // *"must cross as null"* when the real cause is *"the fixture stopped declining"* — similar to
    // the `owned > 0` guard in `a_headered_scratch_matches_the_session_path_except_for_the_source_node`.
    let tm_status = call(&session, "tmStatus", &[]);
    assert_eq!(get(&tm_status, "available"), JsValue::FALSE, "this fixture must decline under unary encoding");
    let text = call(&session, "tmText", &[]);
    assert!(text.is_null(), "a declined TM leg's tmText must cross as `null`, not `undefined`, got {text:?}");
}

/// **THE COMPILE-TIME HALF OF DECISION 2, AND IT IS A TEST RATHER THAN A COMMENT.** The design's §5
/// asks for a `trybuild`-style case or an assertion against the generated `.d.ts`; this is neither
/// literally, and it is stronger than both for what it costs — no new dependency, and no dependence on
/// `pkg/`, which is a gitignored build artifact that may hold whatever WASM was last built.
///
/// HOW IT WORKS: Rust resolves an INHERENT method before a trait method. `NotOnAScratch` is a blanket
/// impl over every type, so `s.lambda_value()` below binds to the trait's default body — and its
/// `Absent` return type type-checks — only while `LambdaScratch` has no inherent `lambda_value`. Add
/// one and the call resolves to it instead, its return type is not `Absent`, and this file stops
/// compiling. `cargo clippy --workspace --all-targets` compiles this target natively (this file's own
/// module doc notes the tier does not RUN under cargo — it is still type-checked), so the check is
/// enforced by the ordinary gate rather than only by a browser run.
///
/// The functions are never called. Type-checking them IS the assertion; the anonymous `const` items
/// are what keep them from being dead code.
mod scratch_methods_that_must_not_exist {
    /// What an absent method resolves to. A distinct type with no other use, so a binding to it cannot
    /// accidentally keep compiling against some real return type.
    pub struct Absent;

    /// Every method decision 2 keeps OFF the scratch types, given to every type in the crate by a
    /// blanket impl — so the only way one of these calls can stop returning `Absent` is an inherent
    /// method appearing on the receiver.
    pub trait NotOnAScratch {
        fn lambda_value(&self) -> Absent {
            Absent
        }
        fn tm_value(&self) -> Absent {
            Absent
        }
        fn source_span(&self, _node: u32) -> Absent {
            Absent
        }
        fn link_index(&self, _byte_budget: usize) -> Absent {
            Absent
        }
    }
    impl<T: ?Sized> NotOnAScratch for T {}

    fn lambda_scratch_has_none_of_them(s: &redextape_wasm::LambdaScratch) -> (Absent, Absent, Absent) {
        (s.lambda_value(), s.source_span(0), s.link_index(0))
    }
    const _: fn(&redextape_wasm::LambdaScratch) -> (Absent, Absent, Absent) = lambda_scratch_has_none_of_them;

    /// `tmValue` reads `ty` + `run_end` + `kind`, none of which a `TmScratch` has — §3.3's row for
    /// it. `sourceSpan`/`linkIndex` are off every scratch type for the same reason they are off the λ
    /// one. `tmStatus` is NOT in this list: it exists here, with a different return type
    /// (`TmScratchStatus`), which is a reshape rather than an absence — checked at run time by
    /// `a_headerless_tm_scratch_runs_and_says_its_configuration_was_invented`, which asserts
    /// `total_steps` is undefined on the value that comes back.
    fn tm_scratch_has_none_of_them(s: &redextape_wasm::TmScratch) -> (Absent, Absent, Absent) {
        (s.tm_value(), s.source_span(0), s.link_index(0))
    }
    const _: fn(&redextape_wasm::TmScratch) -> (Absent, Absent, Absent) = tm_scratch_has_none_of_them;

    /// An rxm copy has no `SourceMap`, so no `sourceSpan` or `linkIndex`; its value is `rxmValue`, the leg's
    /// own, so neither of the other legs' value methods is on it either.
    fn rxm_scratch_has_none_of_them(s: &redextape_wasm::RxmScratch) -> (Absent, Absent, Absent, Absent) {
        (s.lambda_value(), s.tm_value(), s.source_span(0), s.link_index(0))
    }
    const _: fn(&redextape_wasm::RxmScratch) -> (Absent, Absent, Absent, Absent) = rxm_scratch_has_none_of_them;
}

/// An `RxmWindow` as a renderer builds one: a plain JS object with six named counts.
fn rxm_window(locals: u32, args: u32, frames: u32, cells: u32, boxes: u32, result: u32) -> JsValue {
    let w = Object::new();
    for (k, v) in
        [("locals", locals), ("args", args), ("frames", frames), ("cells", cells), ("boxes", boxes), ("result", result)]
    {
        Reflect::set(&w, &JsValue::from_str(k), &JsValue::from_f64(f64::from(v))).unwrap();
    }
    w.into()
}

/// The rxm leg through the glue, every method a renderer calls, on the sample `session.rs` pins natively:
/// 5 instructions over a 5-line listing, ending with 42 in `rr`.
///
/// **THE WIRE SHAPES, MEASURED RATHER THAN DESIGNED**: counts cross as numbers and a missing one as `null`
/// (`cap`, `wrote`, `next` at the end); a word crosses as a STRING and its tag as the variant's name, which
/// is `RxmWord`'s whole argument; the value is `Decoded`'s tagged object; `raiseRxmCap` takes a plain
/// number, so the call succeeding is that assertion (a `u64` parameter would throw converting it to a
/// `BigInt`); and `rxmState` takes the window as a JS object, which a malformed one makes it throw.
#[wasm_bindgen_test]
fn the_rxm_leg_crosses_the_boundary() {
    let (_, session) = compile("let x = 40; x + 2");

    let status = call(&session, "rxmStatus", &[]);
    assert_eq!(get(&status, "available"), JsValue::TRUE);
    assert_eq!(get(&status, "reason").as_string().as_deref(), Some(""));
    assert_eq!(get(&status, "run").as_string().as_deref(), Some("Running"), "a fresh cursor has not ended");
    assert!(get(&status, "cap").is_null(), "no cap beside a running cursor, and `None` crosses as null");
    assert_eq!(num(&status, "total_steps"), 5.0, "the whole run's length, from compile's own run");

    let program = call(&session, "rxmProgram", &[]);
    let listing: Array = get(&program, "listing").unchecked_into();
    assert_eq!(listing.length(), 5, "one line per instruction");
    assert_eq!(listing.get(0).as_string().as_deref(), Some("li\tr0, #40"), "`print_instr`'s text, tab and all");
    assert!(get(&program, "labels").is_instance_of::<Array>(), "no labels still crosses as an array");

    let window = rxm_window(64, 16, 8, 16, 16, 64);
    let first = call(&session, "rxmState", std::slice::from_ref(&window));
    assert_eq!((num(&first, "step"), num(&first, "pc"), num(&first, "next")), (0.0, 0.0, 0.0));
    assert!(get(&first, "wrote").is_null(), "nothing written before the first step");
    assert!(get(&first, "source_node").as_f64().is_some(), "instruction 0's owner crosses as a number");
    let rr = get(&first, "rr");
    assert_eq!(get(&rr, "word").as_string().as_deref(), Some("0"), "a word is a string");
    assert_eq!(get(&rr, "tag").as_string().as_deref(), Some("Value"), "a tag is its variant's name");
    for list in ["locals", "written", "args", "frames", "cells", "boxes"] {
        assert!(get(&first, list).is_instance_of::<Array>(), "{list} crosses as an array");
    }

    let mut steps = 0;
    while call(&session, "stepRxm", &[]) == JsValue::TRUE {
        steps += 1;
        assert!(steps <= 100, "this program halts in 5 instructions");
    }
    assert_eq!(steps, 5, "the instruction count crosses the boundary intact");
    let ended = call(&session, "rxmStatus", &[]);
    assert_eq!(get(&ended, "run").as_string().as_deref(), Some("Ended"), "halted, not capped");

    let last = call(&session, "rxmState", &[window]);
    assert_eq!(num(&last, "step"), 5.0);
    assert_eq!(get(&get(&last, "rr"), "word").as_string().as_deref(), Some("42"));
    assert!(get(&last, "next").is_null(), "a halted run has nothing left to run, and says so as null");

    let value = call(&session, "rxmValue", &[]);
    assert_eq!(get(&get(&value, "Value"), "text").as_string().as_deref(), Some("42"), "got {value:?}");
    call(&session, "raiseRxmCap", &[JsValue::from_f64(1000.0)]);

    let no_boxes = rxm_window(1, 1, 1, 1, 1, 1);
    Reflect::delete_property(no_boxes.unchecked_ref::<Object>(), &JsValue::from_str("boxes")).unwrap();
    let f: Function = get(&session, "rxmState").unchecked_into();
    for bad in [JsValue::from_str("64"), no_boxes] {
        let args = Array::new();
        args.push(&bad);
        assert!(Reflect::apply(&f, &session, &args).is_err(), "rxmState must refuse {bad:?}");
    }
}

/// A filled `result` crosses as numbers. At the end of `[[1], [2, 3]]` the rxm frame's `result` names the five cells
/// the list reaches, `shown` an array of numbers and `len` a number, and the TM frame's `result` is one run of HEAP,
/// its `from` and `to` numbers: the values a native run of the program gives.
#[wasm_bindgen_test]
fn a_list_result_crosses_as_numbers() {
    let (_, session) = compile("[[1], [2, 3]]");
    while call(&session, "stepRxm", &[]) == JsValue::TRUE {}
    let result = get(&call(&session, "rxmState", &[rxm_window(64, 16, 8, 16, 16, 64)]), "result");
    let shown: Vec<f64> = get(&result, "shown")
        .unchecked_into::<Array>()
        .iter()
        .map(|n| n.as_f64().expect("a cell is a number"))
        .collect();
    assert_eq!((shown, num(&result, "len")), (vec![5.0, 4.0, 3.0, 2.0, 1.0], 5.0));

    while call(&session, "stepTm", &[]) == JsValue::TRUE {}
    let runs: Array = get(&call(&session, "tmState", &[JsValue::from_f64(3.0)]), "result").unchecked_into();
    assert_eq!(runs.length(), 1, "the five cells touch, so they are one run");
    assert_eq!((num(&runs.get(0), "from"), num(&runs.get(0), "to")), (1.0, 27.0));
}

/// `x` squared seven times: 2^128, which `mul` saturates to `u64::MAX` on its seventh square.
const SATURATES: &str = "let mut x = 2; let mut i = 0; while i < 7 { x = x * x; i = i + 1; } x";

/// A saturated register crosses whole. `x` squares itself seven times, past 2^64, where `mul` saturates at
/// `u64::MAX`; as a JS number that word would not survive `serde-wasm-bindgen`, which refuses a `u64` above
/// `Number.MAX_SAFE_INTEGER` (Plan 7 part 5 spec amendment 13), so this frame reaching JavaScript at all is half the
/// assertion and the exact twenty digits are the other half.
#[wasm_bindgen_test]
fn a_saturated_word_crosses_as_its_exact_decimal_text() {
    let (_, session) = compile(SATURATES);
    while call(&session, "stepRxm", &[]) == JsValue::TRUE {}
    let st = call(&session, "rxmState", &[rxm_window(64, 16, 8, 16, 16, 64)]);
    assert_eq!(get(&get(&st, "rr"), "word").as_string().as_deref(), Some("18446744073709551615"));
    let value = call(&session, "rxmValue", &[]);
    assert_eq!(get(&get(&value, "Value"), "text").as_string().as_deref(), Some("18446744073709551615"));
}

/// A program the rxm lowering refuses: the status says why with every other field `null`, and every rxm
/// method throws rather than aborting the module. A 2,048-element list literal nests past the lowering's
/// depth guard.
#[wasm_bindgen_test]
fn a_declined_rxm_leg_reports_why_and_its_methods_throw() {
    let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
    let (diagnostics, session) = compile(&src);
    assert_eq!(diagnostics.length(), 0, "well-formed; only the backends refuse it");
    let status = call(&session, "rxmStatus", &[]);
    assert_eq!(get(&status, "available"), JsValue::FALSE);
    assert!(get(&status, "reason").as_string().is_some_and(|r| !r.is_empty()), "the reason survives the crossing");
    for field in ["run", "cap", "total_steps"] {
        assert!(get(&status, field).is_null(), "{field} is null for an absent leg, got {:?}", get(&status, field));
    }
    for (method, arg) in [
        ("rxmProgram", None),
        ("stepRxm", None),
        ("rxmState", Some(rxm_window(64, 16, 8, 16, 16, 64))),
        ("raiseRxmCap", Some(JsValue::from_f64(1.0))),
        ("rxmValue", None),
        ("rewindRxm", None),
        ("rxmCompileCapped", None),
    ] {
        let f: Function = get(&session, method).unchecked_into();
        let args = Array::new();
        if let Some(a) = arg {
            args.push(&a);
        }
        assert!(Reflect::apply(&f, &session, &args).is_err(), "{method} must throw for an absent leg");
    }
}

/// A copy of the program's rxm through the glue: `rxmText` crosses as a string headed by the program's type,
/// `rxmScratch` builds a handle from it with no diagnostics, and every method a renderer calls answers as the
/// session's does — the same status, listing and value — but for `source_node`, `null` on every frame of a
/// copy. `raiseRxmCap` takes a plain number, as on the session.
#[wasm_bindgen_test]
fn an_rxm_copy_crosses_the_boundary() {
    let (_, session) = compile("let x = 40; x + 2");
    let text = call(&session, "rxmText", &[]).as_string().expect("rxmText crosses as a string");
    assert!(text.starts_with("result Nat\n"), "headed by the program's type: {text}");

    let out = redextape_wasm::rxm_scratch(&text).expect("rxmScratch must not throw");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert_eq!(diagnostics.length(), 0, "the program's own text has nothing to refuse");
    let copy = get(&out, "scratch");
    let json = |v: JsValue| JSON::stringify(&v).unwrap().as_string().unwrap();
    for method in ["rxmStatus", "rxmProgram", "rxmValue"] {
        assert_eq!(json(call(&copy, method, &[])), json(call(&session, method, &[])), "{method}");
    }
    let window = rxm_window(64, 16, 8, 16, 16, 64);
    let mut steps = 0;
    loop {
        let st = call(&copy, "rxmState", std::slice::from_ref(&window));
        assert!(get(&st, "source_node").is_null(), "a copy has no owners, and says so as null");
        if call(&copy, "stepRxm", &[]) != JsValue::TRUE {
            break;
        }
        steps += 1;
        assert!(steps <= 100, "this program halts in 5 instructions");
    }
    assert_eq!(steps, 5);
    call(&copy, "raiseRxmCap", &[JsValue::from_f64(1000.0)]);
    let value = call(&copy, "rxmValue", &[]);
    assert_eq!(get(&get(&value, "Value"), "text").as_string().as_deref(), Some("42"), "got {value:?}");
}

/// Refused text crosses as diagnostics beside a `null` handle, as `tmScratch`'s does: here a jump to a label
/// nothing defines, which parses and which `rxm_label_diagnostics` refuses.
#[wasm_bindgen_test]
fn a_refused_rxm_copy_crosses_as_diagnostics_and_a_null_handle() {
    let out = redextape_wasm::rxm_scratch("\tjmp\tnowhere\n").expect("rxmScratch must not throw on bad input");
    let diagnostics: Array = get(&out, "diagnostics").unchecked_into();
    assert_eq!(diagnostics.length(), 1);
    assert_eq!(get(&diagnostics.get(0), "message").as_string().as_deref(), Some("undefined label `nowhere`"));
    assert_eq!(get(&out, "scratch"), JsValue::NULL, "no program, no handle — and `null`, not `undefined`");
}

/// A declined rxm leg's `rxmText` crosses as `null`, not `undefined` — `declined_tm_text_crosses_as_null_not
/// _undefined`'s point, on the program `a_declined_rxm_leg_reports_why_and_its_methods_throw` declines.
#[wasm_bindgen_test]
fn declined_rxm_text_crosses_as_null_not_undefined() {
    let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
    let (_, session) = compile(&src);
    assert_eq!(get(&call(&session, "rxmStatus", &[]), "available"), JsValue::FALSE, "the premise");
    let text = call(&session, "rxmText", &[]);
    assert!(text.is_null(), "a declined rxm leg's rxmText must cross as `null`, got {text:?}");
}

/// The rewinds through the glue, on a session and on each copy: each leg steps once, rewinds, and reads `step` 0
/// again. A rewind returns nothing on either, and on the session it throws only for an absent leg: a declined TM
/// leg's here, and λ's and rxm's in the loops of `a_lambda_limitation_program_reports_a_tm_only_session` and
/// `a_declined_rxm_leg_reports_why_and_its_methods_throw`. The declined TM leg's `tmCompileCapped` throws too, as
/// `rxmCompileCapped` does in the second of those loops.
#[wasm_bindgen_test]
fn the_rewind_bindings_cross_on_a_session_and_on_each_copy() {
    let (_, session) = compile("let x = 40; x + 2");
    let lambda = get(&redextape_wasm::lambda_scratch("(\\x. x) (\\y. y)").expect("lambdaScratch"), "scratch");
    let blank_to_mark = "tapes 1\nstart go\n\nstate go:\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n";
    let tm = get(&redextape_wasm::tm_scratch(blank_to_mark).expect("tmScratch"), "scratch");
    let text = call(&session, "rxmText", &[]).as_string().expect("rxmText crosses as a string");
    let rxm = get(&redextape_wasm::rxm_scratch(&text).expect("rxmScratch"), "scratch");
    let legs = [
        (lambda, "stepLambda", "rewindLambda", "lambdaState", JsValue::from_f64(1_000_000.0)),
        (tm, "stepTm", "rewindTm", "tmState", JsValue::from_f64(3.0)),
        (rxm, "stepRxm", "rewindRxm", "rxmState", rxm_window(64, 16, 8, 16, 16, 64)),
    ];
    let step_of = |on: &JsValue, state: &str, arg: &JsValue| num(&call(on, state, std::slice::from_ref(arg)), "step");
    for (copy, step, rewind, state, arg) in &legs {
        for (on, what) in [(&session, "session"), (copy, "copy")] {
            assert_eq!(call(on, step, &[]), JsValue::TRUE, "the {what} takes a step: {step}");
            assert_eq!(step_of(on, state, arg), 1.0, "{what} {state}");
            assert!(call(on, rewind, &[]).is_undefined(), "{what} {rewind} returns nothing");
            assert_eq!(step_of(on, state, arg), 0.0, "{what} {state} after {rewind}");
        }
    }
    let (_, declined) = compile("let mut n = 1; while n > 0 { n = n + 1; } n");
    assert_eq!(get(&call(&declined, "tmStatus", &[]), "available"), JsValue::FALSE, "the TM leg must decline");
    for method in ["rewindTm", "tmCompileCapped"] {
        let f: Function = get(&declined, method).unchecked_into();
        assert!(Reflect::apply(&f, &declined, &Array::new()).is_err(), "{method} must throw for an absent leg");
    }
}

/// Compile's capped runs through the glue: a small program halts on both legs, so each method answers a bare
/// `false`. The lookup in `call` is what proves the two methods are in the glue; the throw loops above cannot
/// tell a missing method from one that throws.
#[wasm_bindgen_test]
fn a_halting_program_crosses_neither_leg_as_capped() {
    let (_, session) = compile("let x = 40; x + 2");
    for method in ["tmCompileCapped", "rxmCompileCapped"] {
        assert_eq!(call(&session, method, &[]), JsValue::FALSE, "{method}");
    }
}

/// `forgetLambdaBefore` through the glue returns nothing on a session's λ leg. The lookup in `call` is what proves
/// it is in the glue; the throw on a declined leg is in `a_lambda_limitation_program_reports_a_tm_only_session`'s loop.
#[wasm_bindgen_test]
fn forget_lambda_before_crosses_on_a_session() {
    let (_, session) = compile("let x = 40; x + 2");
    assert_eq!(call(&session, "stepLambda", &[]), JsValue::TRUE, "the λ leg takes a step");
    assert!(call(&session, "forgetLambdaBefore", &[JsValue::from_f64(1.0)]).is_undefined());
}

/// `compileWithCaps` through the glue: `a_halting_program_crosses_neither_leg_as_capped`'s program, which halts on both
/// legs under the default caps, stops at a step cap of three on each.
#[wasm_bindgen_test]
fn compile_with_caps_stops_both_legs_at_its_step_cap() {
    let out = redextape_wasm::compile_with_caps("let x = 40; x + 2", "unary", None, 3).expect("compile must not throw");
    let session = get(&out, "session");
    for method in ["tmCompileCapped", "rxmCompileCapped"] {
        assert_eq!(call(&session, method, &[]), JsValue::TRUE, "{method}");
    }
}
