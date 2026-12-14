//! The statuses and values `redextape-wasm` answers with beyond core's types, the helpers that build them and the
//! serializer they cross by, which every serialized answer but `clifInput`'s uses (`to_value` says why), in a crate
//! of their own so that a second wasm module shares them instead of copying them.

use redextape_core::core::NodeId;
use redextape_core::trace::RxmCap;
use serde::Serialize;
use wasm_bindgen::JsValue;

/// How a leg's run ended, or that it has not ended.
///
/// **WITHOUT THIS, `raiseLambdaCap`/`raiseTmCap` ARE API NOTHING CAN CORRECTLY DECIDE TO CALL.**
/// `step_lambda`/`step_tm` answer `false` for EVERY end condition, so a renderer reading only them
/// cannot tell a finished run from one that spent its budget — and "continue" is meaningful for
/// exactly one of those. §3.3 justifies `raise_cap` existing by §6.4's "still running — hit 50k steps
/// ... continue"; this is the half of that affordance which is data rather than rendering.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RunStatus {
    /// The run may still advance.
    Running,
    /// Its natural end: the λ term is in normal form, or the machine halted.
    Ended,
    /// It spent its budget. **THE ONLY STATUS FOR WHICH "CONTINUE" IS AN HONEST OFFER.**
    Capped,
    /// λ ONLY: the term is deeper than the reducer can safely recurse over.
    ///
    /// ITS OWN STATUS RATHER THAN `Capped`, because the cursor latches `HitCap` for this too and
    /// raising the cap provably cannot help — `LambdaCursor::raise_cap` refuses to clear it. Folding
    /// the two together would put a "continue" button on the one run that cannot continue, which is
    /// the defect `raise_cap`'s own guard rules out one layer in, reintroduced at the boundary.
    DepthRefused,
}

/// A leg's answer, or why there is not one.
///
/// **FIVE STATES RATHER THAN `Option<String>`, for the reason `RunStatus` has four rather than
/// three.** `decode_lambda_ty_opaque` and `decode_tape_ty_opaque` both answer `Option<Value>`, and "the run has
/// not finished" and "it finished and the result is not a recognizable encoding" are different facts
/// about the program. A renderer that flattens them shows one blank field for two situations that
/// call for different words.
///
/// **NOT EVERY PRODUCER REACHES EVERY STATE, and the asymmetry is real rather than incidental:**
///
/// | | `Value` | `TooLargeToPrint` | `Undecodable` | `Unfinished` | `Fault` |
/// | --- | --- | --- | --- | --- | --- |
/// | `lambda_value` | ✅ | ✅ | none known | the cursor has not reached `Ended` | — |
/// | `tm_value` | ✅ | ✅ | none known | a capped compile whose cursor has not since halted | a pinned width, or a raised cap, ran it into `overflow` |
/// | `rxm_value` | ✅ | ✅ | none known | a capped compile whose cursor has not since ended | ✅ |
/// | `evaluate` | ✅ | ✅ | — | — | ✅ |
///
/// `tm_value`'s `Unfinished` is NOT λ-specific: `compile` gives both `Ran` and `HitCap` a working
/// cursor, so a capped machine is a live session with no tapes to decode. It is also not permanent —
/// a raised cap can drive that cursor to a halt, and `tm_value` decodes the configuration it stopped
/// on, or faults if that is `overflow`. No state has the TM leg report `Ended` and `Unfinished` together.
///
/// **`rxm_value` IS `tm_value`'S SHAPE WITH ITS OWN FAULT.** It answers from the run `compile` performed and
/// falls back on the cursor after a raised cap, so its `Unfinished` is the TM's; and an rxm program can
/// fault — `head([])` types, and its `head` meets `nil` — which the cursor reports with the instruction and
/// the reason. That run has ENDED (`rxm_status().run` is `Ended`), so the fault is the leg's answer,
/// "head of empty list at pc1", and not a status. Each ✅ in its row has a test of
/// its own in `redextape-wasm`'s session tests, by the program that reaches it.
///
/// **NO PROGRAM IS KNOWN TO REACH `Undecodable` ON THE λ, TM OR rxm LEG.** A function reads as `<fn>` on each.
/// What is left is a bare type variable, which no halting program has (`head([])` faults on rxm and runs to its
/// cap on λ and TM), and a TM or rxm decode past `MAX_DECODE_NODES`, which the `_opaque` decoders answer `None` for.
///
/// **`TooLargeToPrint` IS A DIFFERENT FACT THAN `Undecodable`.** `Undecodable` means the decode itself found
/// no value of a representable type. `TooLargeToPrint` means the decode SUCCEEDED — `decode_lambda_ty_opaque`/
/// `decode_tape_ty_opaque` answered `Some(v)`, or the reference interpreter answered `Ok(v)` — and only the PRINT
/// refused, because `v`'s LOGICAL size (an `Rc` DAG's printed size, not its allocation count — see
/// `redextape_core::value::MAX_PRINT_NODES`'s doc) exceeds what `format_value_capped` will walk. Collapsing
/// the two into one `Undecodable` would tell a renderer the value has no encoding when it is, in fact, a
/// real answer this tool merely cannot afford to print — the same distinction `redextape-cli`'s
/// `Outcome::ToolFailed` draws against `Outcome::ProgramFailed` for the identical hazard on the CLI's own
/// five print sites (`run.rs`). Each producer's own test in `redextape-wasm`'s session tests pins that this
/// state is reachable from a small-in-memory, logically enormous fixture, the same one `run.rs`'s tests use.
///
/// `text` IS `format_value_capped` OUTPUT, AND `Value` ITSELF CANNOT CROSS. `Value::Closure { params,
/// body: Rc<Core>, env: Env }` carries an environment and a Core subtree; it has no serde derive and
/// should not acquire one. That is a property of the type, not a convenience.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Decoded {
    Value {
        text: String,
    },
    /// Decoded to a real value, but its logical size exceeds
    /// `redextape_core::value::MAX_PRINT_NODES` — this tool's limit on the PRINT, not a fact about
    /// whether the program's answer exists. See this enum's own doc for why it is not `Undecodable`.
    TooLargeToPrint,
    Undecodable,
    Unfinished,
    Fault {
        message: String,
    },
}

/// Whether the λ leg is there, why not when it is not, and how far its run has got.
///
/// `reason` IS THE PAYLOAD, which is why every leg answers a struct rather than an `Option`. A UI that
/// only knows a leg is missing has nothing to tell the user; "the λ backend refuses a closure that
/// assigns a captured variable" is the whole point of showing the pane at all. `node` is the Core node
/// the refusal names, so the source pane can highlight it. `run` is `None` exactly when the leg is
/// absent — there is no run to report on.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LambdaStatus {
    pub available: bool,
    pub reason: String,
    pub node: Option<NodeId>,
    pub run: Option<RunStatus>,
}

/// Whether the TM leg is there, the width it fitted, and how far its run has got.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TmStatus {
    pub available: bool,
    pub reason: String,
    pub width: Option<usize>,
    /// Where the CURSOR stands.
    pub run: Option<RunStatus>,
    /// How long the WHOLE run is, in δ-steps: the run `compile` performed, or the cursor once it has gone further.
    ///
    /// **A DIFFERENT NUMBER ABOUT A DIFFERENT THING THAN `run`**, and both are needed: a renderer
    /// showing "step 40 of 2,870" reads the cursor for the first and this for the second. It does not
    /// move as the cursor advances over ground `compile`'s run covered: it is not the cursor's position.
    ///
    /// **FOR A `HitCap` RUN THIS IS THE CAP IT STOPPED AT, NOT THE LENGTH OF A COMPLETED RUN**, and a raised cap
    /// can drive the cursor PAST it, so a consumer reads `run` before taking it for a length. Past it, until a
    /// rewind, this is the cursor's count, how far the run has gone: at a halt the length beside `tm_value`'s
    /// answer, and otherwise the furthest it got, so no count names a stop the run has since gone past.
    ///
    /// **`LambdaStatus` HAS NO COUNTERPART, and the asymmetry is real.** The TM's length is known at
    /// compile time because `compile` already ran the machine; λ's is not, because `compile` builds
    /// the cursor and never reduces. There is no honest number to put there.
    ///
    /// **`ts(type = "number | null")`, NOT `ts(type = "number")`.** `ts-rs` maps `u64` to `bigint`
    /// by default, which is not what the wire carries: `serde_wasm_bindgen` puts it across as a JS number,
    /// which `all_three_legs_agree_across_the_boundary` in `crates/redextape-wasm/tests/browser.rs` measures
    /// directly against a real browser. So an override is needed. But `ts(type = ...)` substitutes the WHOLE
    /// field type, `Option` and all, so `ts(type = "number")` would generate `total_steps: number` and silently
    /// drop the `| null` that `None` puts on the wire. `LambdaState::step` and `TmState::step` take that same
    /// override correctly, because they are bare `u64` with no `Option` around them.
    ///
    /// **`no_override_misstates_a_field_s_nullability` IS THE RUST-SIDE GATE THAT SEES THE DROPPED `| null`.**
    /// `no_generated_type_carries_bigint` passes on `total_steps: number` — there is no `bigint` in it to find —
    /// and `the_gate_covers_every_exported_type` only checks which types derive `TS`, not what their fields say.
    ///
    /// **`tsc` CAN CATCH IT TOO, BUT ONLY WHILE `web/src/types.ts` TAKES `TmStatus` FROM `../bindings/`.**
    /// `tsconfig.json`'s `include` is `["src", "tests", "scripts", "vite.config.ts"]`, so `web/bindings/TmStatus.ts`
    /// enters the TypeScript program at all only through that import.
    ///
    /// **NO PRODUCTION SOURCE FILE CATCHES THIS.** `resultRows` in `web/src/results.ts` reads
    /// `total_steps` and narrows it on `!== null`, and that narrowing compiles clean against the wrong
    /// type — a `number` compared against `null` is not an error TypeScript reports here. On the TypeScript
    /// side, `web/tests/node/bindings-contract.test.ts` catches it: it assigns a literal `null` to
    /// `TmStatus['total_steps']`, so `tsc` (`pnpm run typecheck`) fails once the `| null` is gone.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}

/// Whether the rxm leg is there, why not when it is not, how far its cursor has got, which cap stopped it,
/// and how long the whole run is.
///
/// **`TmStatus`'S SHAPE, LESS `width` AND PLUS `cap`.** An rxm program has no encoding to fit, so it has no
/// width. And `RunStatus::Capped` cannot say by itself whether "continue" is an honest offer, which on the TM
/// it always is: the rxm cursor has four caps and only the step cap resumes — `RxmCursor::raise_cap` leaves a
/// run its stack, heap or saved-frame memory stopped where it is, since more steps cannot deepen a stack —
/// so a renderer that offered "continue" on `Capped` alone would offer it to three runs that cannot take it.
/// `cap` says which cap it was, and the step line names it (Plan 7 part 5 spec amendment 10).
///
/// **A FIELD, NOT MORE `RunStatus` VARIANTS.** λ's depth refusal is `RunStatus::DepthRefused` because it is
/// one fact with one sentence. Three hard caps each need a sentence of their own, and a variant apiece would
/// put three rxm-only states into the vocabulary every leg's `run` shares, for the λ and TM renderers to
/// match and never meet. The TM's `Capped` needs no cap beside it: both of its caps, steps and live cells,
/// are ones `raise_tm_cap` raises.
///
/// **A FAULT IS AN END.** `run` is `Ended` for a run that halted and for one that faulted, and `rxm_value`
/// carries the difference: the program's value, or `Decoded::Fault` naming the instruction and the reason
/// (spec §8). A fault is the program's answer — `head([])` faults in the reference interpreter too — not a
/// limit of this tool, so nothing about it invites continuing.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RxmStatus {
    pub available: bool,
    /// Why the leg is absent — which way `tm::lower_program` refused the program — or empty when it is not.
    ///
    /// **NO `node`, AS `TmStatus` HAS NONE.** The TM leg lowers through the same function, so a program the
    /// rxm lowering refuses declines the TM leg too, with the same refusal behind it, and neither status
    /// names a construct; `LambdaStatus::node` exists because the λ backend refuses things of its own.
    pub reason: String,
    /// Where the CURSOR stands: `Running`, `Ended` for a halt or a fault, or `Capped`. `None` exactly when
    /// the leg is absent. `DepthRefused` is λ's and never appears here.
    pub run: Option<RunStatus>,
    /// Which cap stopped the cursor. `Some` exactly when `run` is `Capped` — a cap beside `Running` or
    /// `Ended` would name a stop that did not happen — and only `Some(RxmCap::Steps)` names one that
    /// `raise_rxm_cap` resumes.
    pub cap: Option<RxmCap>,
    /// How long the WHOLE run is, in steps, from `compile`'s run (Plan 7 part 5 spec amendment 13) or the cursor's.
    ///
    /// **`compile` RUNS THE PROGRAM TO ITS END TO KNOW THIS, AS IT RUNS THE TM.** `run_rxm` returns no step count, so
    /// `compile` drives an `RxmCursor` to the end and keeps the count, a fault one step more, and the outcome; a view
    /// records a fresh cursor. It is a different number about a different thing than `run`, for
    /// `TmStatus::total_steps`'s reason: "instruction 23 of 55" reads the cursor for the first number and this for the
    /// second, and this does not move as the cursor does over ground `compile`'s run covered.
    ///
    /// **FOR A CAPPED RUN IT IS WHERE THE CAP FIRED, NOT THE LENGTH OF A COMPLETED RUN**: 5,000,000 under
    /// `DEFAULT_CAPS`' step cap, and the instructions completed before the refused one under a stack, heap or
    /// memory cap. A raised step cap can drive the cursor past it, and from there, until a rewind, this is the
    /// cursor's count, to a halt, a fault or a later cap — `TmStatus::total_steps`'s rule.
    ///
    /// **`Some` EXACTLY WHEN THE LEG IS AVAILABLE.** The only decline is a lowering that failed, and a program
    /// that never lowered never ran a step, so there is no count to withhold, unlike the TM's `Overflow`.
    ///
    /// `ts(type = "number | null")`, for the reason `TmStatus::total_steps`'s doc records at length: `ts-rs`
    /// maps `u64` to `bigint`, the wire carries a JS number, and `ts(type = ...)` replaces the whole field
    /// type, `Option` and all.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}

/// THE SERIALIZER EVERY SERIALIZED ANSWER BUT ONE CROSSES BY, so the boundary answers `None` the same way everywhere.
///
/// `serde_wasm_bindgen`'s default renders `Option::None` as `undefined`, and §5.1's TypeScript writes
/// every optional as `T | null` — a renderer testing `x === null` would get it wrong. Getting this
/// right only for top-level returns (`sourceSpan`) and leaving struct FIELDS on the
/// default would be worse than either choice alone: `lambdaStatus().run` would be `undefined` while
/// `sourceSpan()` is `null`, so one boundary would need two rules in the renderer. `clifInput`'s own
/// serializer keeps the rule and writes 64-bit integers as `BigInt`s, since an rxm word can be 2^53 or more.
///
/// # Errors
///
/// When `serde_wasm_bindgen` cannot represent `v`, as with a `u64` or `i64` outside JavaScript's safe-integer
/// range: this serializer writes 64-bit integers as numbers, not `BigInt`s.
// `#[inline]` so each caller's instantiation inlines into its export rather than costing a call per answer.
#[inline]
pub fn to_value<T: Serialize>(v: &T) -> Result<JsValue, JsValue> {
    let s = serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true);
    Ok(v.serialize(&s)?)
}

/// A fault as the rxm leg's value, "head of empty list at pc1" — the one wording for the two places a
/// `redextape-wasm` run can fault, `compile`'s run and the recording cursor after a raised cap.
///
/// **WHAT FAULTED, THEN WHERE, AND NO "FAULTED".** Spec §8 wrote "faulted at pc12: head of empty list", but every
/// reader of a `Decoded::Fault` already says it is one — `web/src/types.ts`'s `decodedText` prints `fault: ` before
/// the message — so the spec's words would read "fault: faulted at pc12: …". The message carries the fault and the
/// instruction, and the readout reads "fault: head of empty list at pc12".
#[must_use]
pub fn rxm_fault(pc: usize, why: &str) -> Decoded {
    Decoded::Fault { message: format!("{why} at pc{pc}") }
}

/// A `Value` already in hand — decoded or freshly evaluated — printed in `language` through the CAPPED printer.
/// **THE ONE PLACE ANY `redextape-wasm` PRODUCER TURNS A `Value` INTO EITHER `Decoded::Value` OR
/// `Decoded::TooLargeToPrint`**, directly or through `decoded_or_undecodable` or `decoded_of`.
///
/// **EVERY CALLER MUST GO THROUGH IT RATHER THAN CALL `format_value_capped` WITH A BUDGET OF ITS OWN.** Every
/// producer is `#[wasm_bindgen]`-reachable from an ordinary user-typed program, and a print at `usize::MAX` is a
/// tree walk over a `Value` whose printed size is its LOGICAL size once a decoder memoizes sharing —
/// `tm_value`'s own decode (`tm::decode_tape_ty_opaque`) does — and a `tails`-shaped program decodes in
/// ~192,000 nodes and would hand that print a walk of billions. See
/// `redextape_core::value::MAX_PRINT_NODES`'s doc and `redextape-cli/src/run.rs`'s five capped
/// print sites for the same fix on the CLI's own side of this hazard. Printed at `ty`, so a tuple prints `(a, b)`.
#[must_use]
pub fn decoded_value(
    v: &redextape_core::value::Value,
    ty: &redextape_core::ty::Ty,
    language: redextape_core::language::Language,
) -> Decoded {
    match language.value_text(v, ty, redextape_core::value::MAX_PRINT_NODES) {
        Some(text) => Decoded::Value { text },
        None => Decoded::TooLargeToPrint,
    }
}

/// A decoder's `Option<Value>` answer (`decode_lambda_ty_opaque`, `decode_tape_ty_opaque`, `decode_rxm_ty_opaque`),
/// turned into a `Decoded` — the shared "decode answered, print-or-refuse" step for the value of each `redextape-wasm`
/// leg.
/// Extracted (mirroring `redextape-cli/src/run.rs`'s `report_tm_decode`/`report_rxm_decode`) so a test can drive the
/// too-large-to-print refusal directly from a fixture `Value`, without an actual reduction or
/// simulation that could build the shared DAG itself.
#[must_use]
pub fn decoded_or_undecodable(
    v: Option<redextape_core::value::Value>,
    ty: &redextape_core::ty::Ty,
    language: redextape_core::language::Language,
) -> Decoded {
    match v {
        Some(v) => decoded_value(&v, ty, language),
        None => Decoded::Undecodable,
    }
}

/// The ONE place an interpreter run becomes a `Decoded`. `redextape-wasm`'s `evaluate` and `evaluate_with_budget`
/// differ only in the budget they pass, so they must not be able to differ in the shape they answer with.
#[must_use]
pub fn decoded_of(
    run: Result<redextape_core::value::Value, redextape_core::interp::RuntimeError>,
    ty: &redextape_core::ty::Ty,
    language: redextape_core::language::Language,
) -> Decoded {
    match run {
        Ok(v) => decoded_value(&v, ty, language),
        Err(e) => Decoded::Fault { message: e.message },
    }
}
