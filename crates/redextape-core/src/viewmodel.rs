//! The data contract a renderer consumes (§9.1). Types plus budget-parameterized builders — and the
//! budgets are PARAMETERS, never constants in this file.
//!
//! CORE NEVER PICKS A NUMBER. A window radius and a truncation threshold are renderer policy: how much tape
//! fits on screen and how much text a pane will hold are facts about the pane, not about the machine. A
//! library that hardcodes them stops being reusable by the second consumer.
//!
//! THE MACHINE CROSSES ONCE, NOT PER STEP. §9.1 puts the machine inside `TmState`, which would re-send every
//! state on every step. `TmProgram` is built once per compile and `TmState` carries a bounded window instead —
//! the same reasoning that made `trace.rs` refuse to materialize tapes per step.
//!
//! THE RXM LEG IS SPLIT THE SAME WAY, AND ITS FRAME'S BOUNDS ARE PARAMETERS TOO. `RxmProgram` is built once
//! per compile; `RxmState` carries at most `RxmWindow`'s count of locals, arguments, call frames, cells and
//! boxes, each beside the length it was cut from. The spec's `sum(1000)` reaches 1,001 frames and its
//! `upto(200)` 200 cells (§2.5), so a frame that carried the whole machine would grow with the run; how
//! much of it a view shows is the renderer's call, made where `TM_RADIUS` is, in `web/src/protocol.ts`.

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::analysis::TokenClass;
use crate::core::NodeId;
use crate::lambda::{Cut, LambdaTerm, Owner, Path, print_lambda_linked};
use crate::sourcemap::SourceMap;
use crate::span::Span;
use crate::tm::machine::{Machine, Move, StateId, Symbol};
use crate::tm::rxm::{Program, print_instr, reg_str};
use crate::tm::symbolic::{self, Cell, SymbolicCursor, TapeRole, rule_text};
use crate::trace::{LambdaCursor, RxmCursor, RxmStatus, TmCursor, WordTag};
use crate::ty::Ty;

pub mod tree;

pub use tree::{LambdaTree, TreeAnswer};

/// **THE λ SIDE HAS NO `source_node` FIELD, AND DOES NOT LEAVE ONE `None` EITHER.** One resolved from a
/// caller-supplied redex `Path` by prefix match against `SourceMap::node_to_lambda` is right for exactly
/// the first β-event and confidently wrong for every one after: `node_to_lambda` records paths
/// root-relative into the INITIAL lowered term, while normal-order reduction contracts root redexes, so a
/// `Beta` event's redex path at step N > 1 indexes a structurally different tree — the coordinate system
/// `node_to_lambda` speaks in has stopped existing. A prefix match cannot detect this: the root is
/// recorded at the empty path, the empty path is a prefix of every path, so it always finds a match.
///
/// A structurally-`None` field at least tells a consumer "not implemented". A `source_node` that is
/// sometimes silently wrong tells a consumer nothing is wrong at all — the exact fallback
/// `sourcemap.rs`'s module doc forbids ("THE MAP SAYS NOTHING WHERE THE LOWERING SAID NOTHING"),
/// reintroduced one layer out.
///
/// `TmState.source_node` EXISTS, which is not an inconsistency: it is keyed by the current state's NAME,
/// and a name is not a coordinate into a tree that reduction rewrites underneath it. That is the whole
/// difference — a λ field would be wrong because its coordinate system goes stale after one step, and
/// a state name never does.
///
/// **THE λ SIDE HAS A `redex` FIELD INSTEAD, BY A DIFFERENT MECHANISM.** `owner` is not a coordinate
/// into a tree that reduction rewrites — it is a tag inherited by every rebuild, so it does not go stale
/// after one step the way `node_to_lambda`'s paths do. `redex` IS a path, and is honest precisely
/// because it is scoped to the frame that carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct LambdaState {
    pub text: String,
    /// The classified spans of `text`, byte offsets into it.
    ///
    /// **ON THE WIRE THEY ARE ONE BYTE STRING, THREE LITTLE-ENDIAN `u32`S A SPAN** (`span_words`): its start, its end
    /// and its class's index in `token_class_names`, which `serde-wasm-bindgen` puts on the page as a `Uint8Array`.
    #[cfg_attr(feature = "serde", serde(with = "span_words"))]
    #[cfg_attr(feature = "ts", ts(type = "Uint8Array"))]
    pub spans: Vec<(Span, TokenClass)>,
    pub cut: Option<Cut>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub step: u64,
    /// The redex contracted by the step that produced this frame; `None` at step 0.
    ///
    /// A `Path` INTO THE TERM THIS FRAME HOLDS, which is exactly `print_lambda_linked`'s contract —
    /// and exactly what `node_to_lambda` is not. The distinction matters: this path is resolved
    /// against the term it was taken from, never against a later one.
    ///
    /// **NAMED FOR THE REDEX; WHAT STANDS AT IT IS THE CONTRACTUM.** `LambdaCursor::next` records this
    /// path against the PRE-step term, where it did name the redex `App` — but `beta` then consumed
    /// that `App` and its `Abs`, so the subterm sitting at this path in THIS frame's (post-step) term
    /// is the CONTRACTUM that step produced, not the redex it consumed. Both statements are true at
    /// once and the field stays honest either way, because the path never leaves the frame it is
    /// resolved against; the consequence is only that a consumer painting it is showing WHAT THE STEP
    /// JUST PRODUCED, not what the step was about to contract.
    ///
    /// **NOT ON THE WIRE — `serde(skip)`** (spec §4.3 keeps it skipped). It has no JS consumer: the λ view's flat text
    /// paints from `redex_span`, and its tree marks the contractum through `LambdaTree.contractum`, which the core
    /// resolves from this same path (below). Shipping the path as well would put an array of `Dir` strings on every
    /// frame that nothing reads and that `lambdaFrameBytes` would charge against `HISTORY_BYTES`, evicting the ring
    /// earlier for dead weight. `reduce.rs`'s `reduce_trace` refuses to widen `Step` for exactly that reason ("a field
    /// with no reader"); the same rule applies here.
    ///
    /// **IT STAYS ON THE RUST TYPE RATHER THAN BEING DELETED**, because `redex_span` cannot replace it
    /// for a STRUCTURAL consumer: a byte span is a coordinate into `text`, and `LambdaTree` — which the tree
    /// view reads — marks the contractum by node index, resolving this path Rust-side (`viewmodel::tree`). Skipping is
    /// what makes that a wire decision that can be reversed by deleting one attribute, rather than a
    /// deletion that has to be re-derived. `Option<Path>` is `Default`, so the `Deserialize` half of the
    /// derive is well-formed even though nothing in this tree deserializes a `LambdaState`.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub redex: Option<Path>,
    /// `redex`'s byte span in `text`, ABOVE — I.E. IN THIS FRAME'S OWN TEXT. `None` when there is no
    /// redex to locate (step 0, same as `redex` itself) OR when `redex`'s subterm fell outside what
    /// `text` actually shows — cut by `byte_budget` or `depth_cap` before the walk reached it. See
    /// `print_lambda_linked`'s "A NODE PAST THE TRUNCATION CUT RECORDS NOTHING": a clamped span would
    /// claim a boundary the print never reached, which is false, so absence is the honest answer, the
    /// same rule `redex_span` inherits rather than reinvents.
    ///
    /// **RESOLVED AGAINST THE TERM THIS FRAME HOLDS — `print_lambda_linked`'s ACTUAL CONTRACT, AND
    /// PRECISELY WHAT `node_to_lambda` IS NOT.** `redex`'s own doc, immediately above, draws this
    /// line for the PATH; this field closes it for the SPAN a renderer actually needs to paint. A
    /// `node_to_lambda` span is fixed once, against the INITIAL term, and goes stale the instant
    /// reduction contracts a root redex — the exact staleness this struct's header comment describes.
    /// `redex_span` cannot go stale that way: `render` computes it FRESH every frame, by handing
    /// `redex`'s own path to the SAME walk that prints `text` for THIS frame — never a path recorded
    /// once and later resolved against a term it was not taken from.
    ///
    /// **AND SO IT COVERS THE CONTRACTUM, NOT THE REDEX** — the same distinction `redex`'s own doc
    /// draws for the PATH, cashed here as printed bytes: the text under this span is the subterm the
    /// step PRODUCED, because the redex `App` this path was recorded against no longer exists in the
    /// term being printed.
    ///
    /// **BYTES, LIKE EVERY OTHER SPAN ON THIS TYPE.** A consumer indexing into a JS string converts
    /// first — `web/src/spans.ts`'s `byteToIndex`/`byteIndexAt` — and `web/src/lambda-pane.ts`'s
    /// frame view is the one place this crosses into a DOM range.
    pub redex_span: Option<Span>,
    /// The source construct the step belonged to.
    pub owner: Owner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct StateView {
    pub name: String,
    pub accept: bool,
    pub rules: Vec<RuleView>,
    /// The line of `TmProgram.listing` whose instruction built this state — `SourceMap::tm_instr` — or
    /// `None` for machine scaffolding, and for every state of a machine projected with no map, as one read
    /// from `.tm` text is.
    pub instr: Option<usize>,
}

/// One transition, projected for a renderer, in its machine's form. No tag crosses the wire: a `SymbolicRuleView`
/// is the one with a `text`, and both have a `next`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(untagged))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum RuleView {
    Cells(CellRuleView),
    Symbolic(SymbolicRuleView),
}

/// A rule of a unary or binary machine. `read`/`write` carry one entry PER TAPE and `None` is a
/// wildcard — `RuleSpec` defaults every untouched tape to (wildcard read, unchanged write, `Stay`),
/// which is what lets a gadget name only the tapes it touches.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CellRuleView {
    pub read: Vec<Option<Symbol>>,
    pub write: Vec<Option<Symbol>>,
    /// Head moves, one per tape, as `move_text` prints them.
    ///
    /// `Vec<String>` AND GENERATED AS `Array<Move>`, WHICH IS NOT A CONTRADICTION. `TmProgram::of`
    /// stringifies through `move_text`, whose own comment records why that is an explicit match
    /// rather than `Move`'s `Debug`: the text form and this projection must not drift independently
    /// even though today they agree. Changing the field to `Vec<Move>` would be wire-identical —
    /// the variants are literally `L`, `R`, `S` — and would collapse exactly that decoupling, so the
    /// field stays stringly typed and the TypeScript is narrowed by attribute instead.
    ///
    /// THE OVERRIDE SPELLS `as`, NOT `type`, AND THE DIFFERENCE IS NOT COSMETIC. `type` substitutes
    /// rendered text and registers no dependency, so it would generate a `CellRuleView.ts` that names
    /// `Move` without importing it — a file no `tsc` run in this repository would see until
    /// `web/src/types.ts` imports it. `as` routes through `Vec<Move>`'s own `TS` impl, so the import
    /// is emitted with the name. `move_text_matches_the_text_forms_own_vocabulary` is what pins the
    /// three strings this override claims.
    #[cfg_attr(feature = "ts", ts(as = "Vec<Move>"))]
    pub moves: Vec<String>,
    pub next: StateId,
}

/// A rule of a symbolic machine, as `tm::symbolic::rule_text` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SymbolicRuleView {
    pub text: String,
    pub parts: Vec<String>,
    /// The tapes it writes, in tape order.
    pub writes: Vec<usize>,
    pub next: StateId,
}

/// The machine, projected ONCE per compile and never per step — see the module doc for why, and
/// `TmProgram::of` for what `width` is doing in the signature.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TmProgram {
    pub states: Vec<StateView>,
    /// Empty for a symbolic machine, whose cells hold numbers.
    pub alphabet: Vec<Symbol>,
    pub tapes: usize,
    /// `None` for a symbolic machine, which holds a number in one cell.
    pub width: Option<usize>,
    /// The state the machine enters at step 0, as an index into `states`.
    pub start: StateId,
    /// The rxm program this machine was lowered from, one instruction per line as `print_instr` writes
    /// it — `SourceMap::tm_listing`. Empty for a machine with no map behind it.
    pub listing: Vec<String>,
    /// That program's labels, each with the `listing` line it precedes — `SourceMap::tm_labels`.
    pub labels: Vec<(String, usize)>,
    /// What each tape of a symbolic machine holds, in tape order. `None` for a unary or binary machine.
    pub symbolic: Option<Vec<SymbolicTape>>,
}

/// One tape of a symbolic machine.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SymbolicTape {
    pub name: String,
    pub kind: SymbolicTapeKind,
    /// The registers on a `Shared` tape, a cell each in this order. Empty for every other kind.
    pub registers: Vec<String>,
}

/// What a tape of a symbolic machine holds, for a renderer choosing how to draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum SymbolicTapeKind {
    /// One register, which the tape is named after.
    Register,
    /// How many pairs or boxes there are.
    Count,
    /// Several registers.
    Shared,
    /// What a head walks along or works at: WORK, STACK, HEAP or BOX.
    Cells,
}

/// `source_node` IS THE CORE NODE THAT PRODUCED THE CURRENT STATE, resolved through the `SourceMap`
/// `window` takes. §6.2's dual-focus highlight is the consumer that decided it: it needs the Core node
/// behind the state the machine is in, and `SourceMap::tm_owner` keys on the state's printed NAME,
/// which is why a map has to reach `window` at all.
///
/// IT IS HONESTLY `None` FOR THREE KINDS OF STATE, and the map's own contract is the limit: machine
/// scaffolding with no instruction behind it, `defunc`-minted constructs, and any state THIS lowering
/// did not produce — including every state belonging to some other lowering of the same program.
/// `tm_owner` has deliberately no fallback to a nearby or similarly-spelled state, so neither does
/// this. It cannot be silently wrong about a state it does resolve: a name either was recorded by this
/// lowering or was not.
///
/// A `StateId` past the end of `states` also yields `None` rather than panicking — `window` is a
/// library path a renderer calls per step, and no index it could hold may abort the process.
///
/// `heads` AND `window_start` ARE BOTH MATERIALIZED-TAPE COORDINATES, not window-relative ones:
/// `heads[i]` is tape `i`'s head index against the tape as currently materialized
/// (`head_index` of `sim::Tape`, i.e. `left.len()`, or of `symbolic::Tape`), and `window_start[i]` is the
/// index of tape `i`'s first window cell in that same space. A marker's position inside the window is
/// therefore `heads[i] - window_start[i]`, and a scrolling call that addresses the tape directly —
/// `tapeSlice(tape, from, to)` — has these as a coordinate space to speak in, rather than only a
/// window-relative index with nothing to scroll against. See `TmState::window`'s doc for the one caveat on
/// what "materialized" bounds this coordinate to.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TmState {
    pub state: StateId,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub step: u64,
    /// Each tape's head index in materialized-tape coordinates (see the struct doc).
    pub heads: Vec<usize>,
    /// The index of each tape's first window cell, in the same materialized-tape coordinates as `heads`.
    pub window_start: Vec<usize>,
    /// Each tape's cells from `window_start[i]`, at most `radius` either side of its head. A tape's are one string,
    /// because the web app records a TM leg a frame a step.
    ///
    /// **A UNARY OR BINARY MACHINE'S CELL IS A `char`, NOT A UTF-16 UNIT**: a symbol outside the basic plane is two
    /// units of the string, so a reader takes the cells by code point. A symbolic machine's cell is `_`, `#` or a
    /// number, with one space between two cells. `TmProgram.symbolic` says which machine a frame is of.
    pub window: Vec<String>,
    pub source_node: Option<NodeId>,
    /// The index into `states[state].rules` of the rule ABOUT TO FIRE, or `None` when nothing matches.
    ///
    /// IT NAMES WHAT HAPPENS NEXT, NOT WHAT PRODUCED THIS STATE. `window` is called after a step, so
    /// the tapes it reads and the `state` beside this field are both post-step; the first rule matching
    /// those tapes is what the FOLLOWING step will take. `None` — at an accept state, at `halt`, or at a
    /// genuinely stuck configuration — is a real answer about why a run stopped, not a missing one.
    ///
    /// `Some` DOES NOT PROMISE THE CURSOR WILL STEP, and the ordering that makes this true is one
    /// module over: `TmCursor::next` reads the step and cell caps BEFORE it matches a rule
    /// (`trace.rs`), returning `HitCap` without consulting δ at all. So at a spent cap this field names
    /// a transition the very next `next()` will not take.
    ///
    /// THAT IS DELIBERATE, AND ANSWERING `None` THERE WOULD BE WORSE. A cap is raiseable —
    /// `raise_cap` exists and `[continue]` is wired to it — so a run sitting at one is PAUSED, not
    /// stuck, and the rule this field names is exactly what fires once the cap moves. Reporting `None`
    /// would make a paused run indistinguishable from a halted one, which is the conflation
    /// `RecordEnd`'s four outcomes exist to prevent one layer up (`web/src/protocol.ts`: "conflating
    /// any two of them is the trap"). Whether the cursor may step is `status()`'s question, and a
    /// consumer that needs both asks both.
    ///
    /// RESOLVED BY `sim::rule_matches`, THE CRATE'S ONLY δ-MATCHER, rather than re-derived. A consumer
    /// could compute this from `window`, `heads` and `window_start`, which the frame already carries —
    /// and that consumer would be a second copy of first-match-wins-with-wildcards in a language whose
    /// compiler cannot see this one. `usize` rather than `u32` to match `heads` and `window_start`
    /// beside it; on wasm32 they are the same width and cross as plain numbers.
    pub rule: Option<usize>,
    /// On the frame of the accept state the machine halts in, where the result is a list, the HEAP cells it reaches,
    /// as `tm::result_heap_runs` finds them, or `tm::symbolic::result_heap_runs` on a symbolic machine; the HEAP's
    /// materialized coordinates, as `heads`. The cursor's `status()` still reads `None` on that frame: it reports
    /// `Halted` from the next call, which takes no step, so no frame a recorder takes per step has the status set.
    /// `None` on every other frame, for a halt in the overflow guard, which is not an accept state, for `nil`, for a
    /// result that is not a list or that the leg does not decode and print (`ResultCells`), and from `window` and
    /// `window_symbolic`, which have no type to read the HEAP by: `Session::tm_state` sets it.
    pub result: Option<Vec<TapeRun>>,
}

/// A run of one tape's cells, `from..to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TapeRun {
    pub from: usize,
    pub to: usize,
}

/// How much of the rxm machine one `RxmState` carries: the first `locals` locals and `args` arguments, the
/// top `frames` call frames, the newest `cells` cons cells and `boxes` boxes, and a halt's newest `result`.
///
/// **SIX BOUNDS, ALL THE RENDERER'S** — the module doc's rule that core picks no number. Each one bounds a
/// list the run can grow without limit: a register bank to `MAX_REGISTERS`, the stack to `Caps::stack`
/// frames, the heap and the boxes to `Caps::heap` each. `locals` also bounds each frame's saved locals,
/// since a frame's saved bank is the caller's locals as they stood at the `call`, and a view that shows
/// five of the current frame's registers has no use for fifty of a caller's.
///
/// **`Deserialize` IS LOAD-BEARING HERE, WHERE IT IS NOT FOR ANY OTHER TYPE IN THIS FILE.** Every other type
/// derives it and nothing reads it back; this one travels the other way, as the argument JavaScript passes
/// to the rxm leg's frame request, so a renderer states its window in one object rather than six
/// positional numbers it could transpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmWindow {
    pub locals: usize,
    pub args: usize,
    pub frames: usize,
    pub cells: usize,
    pub boxes: usize,
    pub result: usize,
}

/// One machine word and the tag saying which kind of instruction made it.
///
/// **`word` IS IN DECIMAL (`u64`, OR `i64` SUCH AS `"-3"` WHEN `WordTag::Signed`), A STRING FOR EVERY WORD**
/// (Plan 7 part 5 spec §5.3, amendment 13). Saturating `mul` reaches `u64::MAX`, which a JS number cannot hold
/// exactly — 2^53 + 1 already rounds — and `serde-wasm-bindgen` 0.6.5, the serializer `redextape-wasm` puts
/// every frame through, refuses a `u64` above `Number.MAX_SAFE_INTEGER` with an error rather than rounding it,
/// so one saturated register would fail the whole frame. A number for small words and a string for large ones
/// would put a branch in every reader for a case no corpus program reaches; one form puts none. The llvm view's
/// temporaries also put an `i1`'s `true` or `false` here, and an overflow pair's `{ 120, false }`.
///
/// **THE TAG TRAVELS WITH THE WORD, NOT BESIDE THE LIST IT SITS IN**, because it is what the view reads the
/// word by: `3` (value), `"-3"` (signed), `#3` or `nil` (list), `box #3` (box handle) (spec §6.3). A
/// parallel list of tags could be windowed differently from its words; a field cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmWord {
    pub word: String,
    pub tag: WordTag,
}

/// One saved call frame: where `ret` resumes, and the first of the caller's locals as they stood at the
/// `call`, with the length of the whole saved bank.
///
/// **NO CALLEE.** The instruction before `ret_pc` is the `call` that pushed this frame, and it names the
/// label it jumped to, so a renderer holding `RxmProgram.listing` reads the callee off line `ret_pc - 1`.
/// Carrying it here would send, per frame per step, a name the listing already holds once (spec §5.3).
///
/// **NO WRITTEN BITS EITHER.** The view marks a local "left over from caller" in the CURRENT frame (§6.3); a
/// saved frame's bits come back into play only when `ret` restores them, at which point they are the
/// current frame's and `RxmState.written` carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmCallFrame {
    pub ret_pc: usize,
    /// The first `RxmWindow::locals` of the caller's saved locals.
    pub saved: Vec<RxmWord>,
    /// How many locals the frame saved, however many `saved` shows.
    pub saved_len: usize,
}

/// One cons cell, named by the list word that points at it.
///
/// **`cell` IS 1-BASED, BECAUSE THAT IS THE WORD A REGISTER HOLDS.** `cons` returns the heap's length after
/// its push, and `nil` is the list word 0, so a register reading `#3` points at the cell with `cell: 3`.
/// A 0-based index here would make every register-to-cell match an off-by-one the renderer had to know.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmCell {
    pub cell: usize,
    pub head: RxmWord,
    pub tail: RxmWord,
}

/// One box, named by the 1-based handle `box` returned for it, for `RxmCell::cell`'s reason: it is the word
/// a register holds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmBox {
    pub handle: usize,
    pub content: RxmWord,
}

/// The cons cells of a run's result, at the halt that produced it: every cell `reached` finds from its list word,
/// following a cell's head and its tail wherever that word is tagged `List` (the list results design). A heap panel
/// lights them: each cell's tail and, for a list of lists, its head. A closure is a list-tagged cons too, of its tag
/// and its environment, so from a function the walk also takes in its closure's cell, its environment's and the lists
/// it captures, none of which the opaque function value shows. A view marks only a result its leg decodes and prints,
/// so not a list too large to print, and cells for a result no view marks would sit unlit with nothing to say why. So a
/// leg carries the cells only for a result it decodes and prints, whose type holds no function (`cells_light`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ResultCells {
    /// The numbers of the result's cells the frame's `cells` holds, descending.
    pub shown: Vec<usize>,
    /// How many cells the result reaches, however many `shown` names.
    pub len: usize,
}

/// The rxm program, projected ONCE per compile and never per step, as `TmProgram` is.
///
/// **THE LISTING IS `print_instr`'S TEXT, AND SO IS `TmProgram.listing`.** Both views show the same program
/// from one printer — `SourceMap::tm_listing` is built the same way — so the rxm view's line `pc5` and the
/// TM view's instruction 5 cannot read differently (spec §5.2).
///
/// **NO OWNERS.** Each instruction's Core node reaches JavaScript in a column of its own beside the program:
/// `LinkIndex::rxm_owner`, or the same column of one flag set's leg. Every leg's owners must come from one
/// compile, as `LinkIndex`'s own doc says. `TmProgram` carries no owners for the same reason.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmProgram {
    /// One line per `Program::code` index, as `print_instr` writes it: `cmpeq\tr1, r2, r3`.
    pub listing: Vec<String>,
    /// `Program::labels`: each label with the `listing` line it precedes.
    pub labels: Vec<(String, usize)>,
}

/// One step of the rxm run, BOUNDED BY CONSTRUCTION: every list the run can grow is cut at a bound
/// `RxmWindow` supplies, and beside each cut list is the length it was cut from, so a view can say "+N
/// more" without the rest crossing (spec §5.3). `cells` and `boxes` are the one exception to "cut at the
/// bound", and they are bounded too — see their docs.
///
/// **`pc` IS WHERE THE MACHINE STANDS, `next` IS WHAT RUNS THERE, AND `source_node` IS ITS OWNER.** A frame
/// is built between two steps, after `step` of them (`RxmState::step` says what counts). While the run can
/// go on, `pc` is the instruction about to run and `next` says so; once it has ended, `pc` is the instruction
/// that halted or faulted — `RxmCursor::pc` says which two faults leave it elsewhere — and `next` is `None`.
///
/// **ALL THREE REGISTER KINDS KEEP THEIR TAGS, AND THE LOCALS KEEP THEIR WRITTEN BITS.** A local whose bit is
/// clear holds a word the current frame did not write: the caller's, which `call` leaves in place, or a `0`
/// the bank grew past (`RxmCursor::written`). The view dims it as "left over from caller" (§6.3).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RxmState {
    /// Instructions completed — `RxmCursor::steps_taken` — as `RxmState::window` reads it. The web session's rxm
    /// leg counts a fault as one step more, so the frame it reads at a fault is one past the cursor's count.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub step: u64,
    pub pc: usize,
    /// The instruction ABOUT TO RUN, `Some(pc)`, or `None` once the run has halted or faulted.
    ///
    /// IT NAMES WHAT HAPPENS NEXT, NOT WHAT PRODUCED THIS FRAME. A frame is built after a step, so the
    /// instruction at `pc` is the one the FOLLOWING step executes, and the listing marks that row "runs
    /// next" and follows it (spec §6.2). `None` after `halt` — `pc` stays on the `halt`, which has already
    /// run — and after a fault, whose instruction at `pc` did not complete and never will, is a real answer
    /// about why the run stopped, not a missing one.
    ///
    /// **NOT A SECOND COPY OF `pc`.** The two agree while the run can move and part once it has ended, which
    /// is the case a view must not mark "runs next": a halted program's last row did run, and a faulted
    /// program's last row never will.
    ///
    /// `Some` DOES NOT PROMISE THE CURSOR WILL STEP, `TmState::rule`'s caveat one leg over: at a spent cap
    /// `RxmCursor::next` refuses before it runs anything, so this names an instruction the very next
    /// `next()` will not execute.
    ///
    /// THAT IS DELIBERATE, AND ANSWERING `None` THERE WOULD BE WORSE. A step cap is raiseable, so a run
    /// sitting at one is PAUSED, not finished, and the instruction at `pc` is exactly what runs once the cap
    /// moves; `None` would make a paused run read as a halted one, the conflation `TmState::rule`'s doc
    /// refuses for the same reason. A stack, heap or memory cap cannot be raised, and it answers `Some` all
    /// the same: the instruction at `pc` is the one the cap refused, which is where the run stands. Whether
    /// the cursor may step is the status's question, and a consumer that needs both asks both.
    pub next: Option<usize>,
    pub rr: RxmWord,
    /// The first `RxmWindow::locals` locals.
    pub locals: Vec<RxmWord>,
    /// Parallel to `locals`: whether the current frame has written each one.
    pub written: Vec<bool>,
    /// How many locals the cursor holds, however many `locals` shows.
    pub locals_len: usize,
    /// The first `RxmWindow::args` argument registers.
    pub args: Vec<RxmWord>,
    pub args_len: usize,
    /// The register the step that produced this frame wrote, spelled as the listing spells registers —
    /// `r3`, `a0`, `rr` — or `None` for a step that wrote none, and before the first step.
    ///
    /// **A NAME, NOT A `Reg`**, because a register crosses as the text the view matches it by, and
    /// `tm::rxm`'s printer is the one place that text is made. `Reg` has no serde form and needs none.
    pub wrote: Option<String>,
    /// How many frames the stack holds, however many `frames` shows.
    pub depth: usize,
    /// The top `RxmWindow::frames` call frames, TOP FIRST.
    ///
    /// **TOP FIRST, SO THE WINDOW CUTS THE OLDEST.** The frame nearest the running instruction is the one
    /// its `ret` returns to, and the view reads the stack from there down (§6.4). `RxmCursor::stack` is
    /// oldest first, which in a window of 8 over `sum(1000)`'s 1,001 frames would show the program's first
    /// seven calls and nothing of where it is now.
    pub frames: Vec<RxmCallFrame>,
    /// How many cons cells the heap holds.
    pub heap_len: usize,
    /// The newest `RxmWindow::cells` cells, PLUS every cell a list-tagged word in `rr`, `locals` or `args`
    /// points at, each once, NEWEST FIRST — descending `cell`.
    ///
    /// **THE REGISTER-NAMED CELLS ARE WHAT MAKE THE VIEW'S BACK-REFERENCE WHOLE.** The heap panel writes
    /// `#57  57 → #56  ← r5`: cell 57, its head, its tail, and the list registers whose word is 57 (§6.5).
    /// A window of the newest cells alone drops a list a register built long ago and still holds — the list
    /// a loop walks, a callee's argument — so the register would read `#3` with no cell 3 to read. For a
    /// compiled program the tags are exact (`WordTag`'s doc), so every list register's cell is here and every
    /// back-reference the view draws is true.
    ///
    /// **ONLY THE REGISTERS THIS FRAME SHOWS NAME CELLS.** A list word in a local past `RxmWindow::locals`, or
    /// in a saved frame, is not on screen to be a back-reference, so it pulls in nothing, and the list stays
    /// bounded: at most `cells + locals + args + 1` entries, and a halt's `result` more. A value-tagged word
    /// pulls in nothing either, even when it equals some cell's number: the ambiguity the tags exist to resolve.
    pub cells: Vec<RxmCell>,
    /// The result's cells, at a halt whose `rr` is a list word that reaches one; `None` before the halt, for a
    /// result that is not a list, for `nil`, and from a leg that does not decode and print it (`ResultCells`).
    /// **`cells` HOLDS THE NEWEST `RxmWindow::result` OF THEM TOO**, however old, so the result a heap panel lights
    /// is whole up to that bound.
    pub result: Option<ResultCells>,
    /// How many boxes the machine holds.
    pub box_len: usize,
    /// The newest `RxmWindow::boxes` boxes, plus every box a box-tagged word in `rr`, `locals` or `args`
    /// names, each once, newest first — by `cells`' rule and for its reason.
    pub boxes: Vec<RxmBox>,
    /// The Core node whose lowering emitted instruction `pc`, through `SourceMap::rxm_owner`. `None` with no
    /// map, for an instruction `defunc` minted, and for a `pc` past the program's end, where a fetch faulted.
    ///
    /// **A MAP MUST INDEX THE PROGRAM THE CURSOR RUNS**, which `SourceMap`'s rxm half does for the program
    /// `tm::lower_program` returns — `sourcemap.rs`'s `rxm_owner_covers_the_program_lower_program_returns`
    /// holds it — so a caller steps that program, or passes no map.
    pub source_node: Option<NodeId>,
}

impl LambdaState {
    /// Render the term the cursor currently holds, bounded by `byte_budget` and `depth_cap`.
    ///
    /// **NO SECOND WALK.** `print_lambda_capped` is ALREADY `print_lambda_linked` called with an empty
    /// `want` (see that function's one-line body); the recording a non-empty `want` triggers lives at
    /// `Printer::node`, the single site every subterm passes through regardless of whether `want` has
    /// anything in it. Calling `print_lambda_linked` here directly, with `c.last_redex()` as `want`,
    /// rides the walk this call was already paying for — it does not add one. That matters because the record
    /// loop calls this once per β-step; a design that printed twice here would pay for the second print that
    /// many times over.
    ///
    /// **NO SECOND WALK IS NOT THE SAME AS FREE.** Two costs remain: the `want` map is allocated and
    /// dropped per call, and `Printer::node`'s `want.get(&self.path)` compares a `Vec<Dir>` where the
    /// empty-`want` path is a null check, so it scales with path length. The record loop's budget is
    /// bytes rather than time.
    ///
    /// **THE SENTINEL KEY IS ARBITRARY AND NEVER LEAVES THIS FUNCTION.** `print_lambda_linked` inverts
    /// `want` BY PATH (see its own doc) and hands back whichever id named the matching path; nothing
    /// downstream reads the id for anything else. `want` here never holds more than the one entry
    /// `last_redex()` supplies, so no real `NodeId` this call's caller might be tracking can collide
    /// with it — the id is discarded the moment `redex_span` is pulled back out.
    #[must_use]
    pub fn render(c: &LambdaCursor, byte_budget: usize, depth_cap: u32) -> LambdaState {
        let mut want: BTreeMap<NodeId, Path> = BTreeMap::new();
        if let Some(redex) = c.last_redex() {
            want.insert(0, redex.clone());
        }
        let (text, spans, cut, nodes) = print_lambda_linked(c.term(), byte_budget, depth_cap, &want);
        // At most one entry can ever match: `want` above never holds more than the one path, so this is
        // "the span for that path, if the walk reached it" rather than a search over several candidates.
        let redex_span = nodes.into_iter().find_map(|(span, id)| (id == 0).then_some(span));
        LambdaState {
            text,
            spans,
            cut,
            step: c.steps_taken(),
            redex: c.last_redex().cloned(),
            redex_span,
            owner: c.last_owner(),
        }
    }
}

fn move_text(m: Move) -> &'static str {
    // Mirrors `tm/syntax.rs`'s `write_moves`, the text form's own move vocabulary — kept as an
    // explicit match rather than `Move`'s `Debug` output so the two cannot drift independently even
    // though today they happen to agree.
    match m {
        Move::L => "L",
        Move::R => "R",
        Move::S => "S",
    }
}

impl TmProgram {
    /// Project `m` once (see the module doc: this is built per compile, never per step). `width` is
    /// the caller's field-width choice for the encoding that produced `m` — a fact about the encoding,
    /// not something a `Machine` carries, so it comes in as a parameter rather than a re-derivation.
    ///
    /// `map` supplies each state's instruction, the listing and the labels, and `None` leaves them empty:
    /// a machine read from `.tm` text has no program behind it. **A MAP MUST HAVE BEEN BUILT AT `width`**, since
    /// it answers by state name and names depend on the width (`SourceMap::tm_instr`).
    #[must_use]
    pub fn of(m: &Machine, width: usize, map: Option<&SourceMap>) -> TmProgram {
        let states = m
            .states
            .iter()
            .map(|s| StateView {
                name: s.name.clone(),
                accept: s.accept,
                instr: map.and_then(|m| m.tm_instr(&s.name)),
                rules: s
                    .rules
                    .iter()
                    .map(|r| {
                        RuleView::Cells(CellRuleView {
                            read: r.read.clone(),
                            write: r.write.clone(),
                            moves: r.moves.iter().map(|&mv| move_text(mv).to_string()).collect(),
                            next: r.next,
                        })
                    })
                    .collect(),
            })
            .collect();
        // `m.alphabet()`, NOT a re-derivation: `Machine::alphabet` already walks every rule's read and
        // write symbols into a sorted set, and duplicating that here is exactly the second copy this
        // codebase's conventions treat as a defect (see `sourcemap.rs`'s module doc on the same point).
        TmProgram {
            states,
            alphabet: m.alphabet(),
            tapes: m.tapes,
            width: Some(width),
            start: m.start,
            listing: map.map_or_default(|m| m.tm_listing.clone()),
            labels: map.map_or_default(|m| m.tm_labels.clone()),
            symbolic: None,
        }
    }

    /// `of` for a symbolic machine, with a map `build_symbolic_tm_map` made of the same lowering.
    #[must_use]
    pub fn of_symbolic(m: &symbolic::Machine, map: Option<&SourceMap>) -> TmProgram {
        let rule = |r: &symbolic::Rule| {
            let symbolic::RuleText { text, parts } = rule_text(m, r);
            let mut writes: Vec<usize> = r.writes.iter().map(|&(tape, _)| tape).collect();
            writes.sort_unstable();
            RuleView::Symbolic(SymbolicRuleView { text, parts, writes, next: r.next })
        };
        let states = m
            .states
            .iter()
            .map(|s| StateView {
                name: s.name.clone(),
                accept: s.accept,
                instr: map.and_then(|m| m.tm_instr(&s.name)),
                rules: s.rules.iter().map(rule).collect(),
            })
            .collect();
        TmProgram {
            states,
            alphabet: Vec::new(),
            tapes: m.tapes.len(),
            width: None,
            start: m.start,
            listing: map.map_or_default(|m| m.tm_listing.clone()),
            labels: map.map_or_default(|m| m.tm_labels.clone()),
            symbolic: Some(m.tapes.iter().map(SymbolicTape::of).collect()),
        }
    }
}

impl SymbolicTape {
    fn of(role: &TapeRole) -> SymbolicTape {
        let (kind, registers) = match role {
            TapeRole::Reg(_) => (SymbolicTapeKind::Register, Vec::new()),
            TapeRole::Pairs | TapeRole::Boxes => (SymbolicTapeKind::Count, Vec::new()),
            TapeRole::Shared(regs) => (SymbolicTapeKind::Shared, regs.iter().map(|&r| reg_str(r)).collect()),
            TapeRole::Work | TapeRole::Stack | TapeRole::Heap | TapeRole::Box => (SymbolicTapeKind::Cells, Vec::new()),
        };
        SymbolicTape { name: role.name(), kind, registers }
    }
}

impl TmState {
    /// The cursor's current state and step, plus `radius` cells of tape around each head — never the
    /// whole tape (see the module doc's `TmProgram`/`TmState` split). Built from `sim::Tape::head_index`
    /// and `sim::Tape::window`, which slice the zipper directly, rather than `sim::Tape::snapshot`,
    /// which clones the whole tape before any slice is taken: `window` is called once per tape per
    /// step by a renderer, and `sim::DEFAULT_CAPS.cells` alone permits 5,000,000 cells TOTAL ACROSS
    /// EVERY TAPE — `TmCursor::next` sums `Tape::cells()` over all of them and compares that one total
    /// against the cap, not against each tape individually — so paying `snapshot`'s O(tape) cost here
    /// is exactly what the module doc's `TmProgram`/`TmState` split exists to avoid.
    ///
    /// `map` RESOLVES `source_node` AND IS USED FOR NOTHING ELSE — one `BTreeMap` lookup on the current
    /// state's name, which allocates nothing and so does not disturb the cost above. See the struct doc
    /// for what it resolves and the three cases where it honestly answers `None`.
    ///
    /// **`Option<&SourceMap>` BECAUSE A CALLER CAN HONESTLY HAVE NO MAP AT ALL**: a machine read from `.tm`
    /// text was never lowered from a Core, so there is no lowering for `tm_owner` to have recorded anything
    /// in, and `source_node` is `None` on exactly the path where it has no meaning. `redextape-wasm`'s
    /// `TmLeg::state` always passes its leg's own map; core keeps the `Option` for such a machine,
    /// which its own tests project. See `docs/superpowers/specs/2026-08-11-plan5d-i-session-model-design.md`
    /// §3.1.
    ///
    /// **AN `Option` IS ADMISSIBLE HERE THOUGH `redextape-wasm` KEEPS ONE OUT OF ITS SESSION, FOR A
    /// REASON THAT DOES NOT TRANSFER.** There, `session.rs` records what the looser shape would cost: a
    /// fabricated, permanently uncovered user-facing status for a state no program could produce. Here
    /// the *output* field is ALREADY `Option<NodeId>` and independently reachable — a `Session` whose
    /// lowering recorded nothing gets `source_node: None` today, and the struct doc above lists three kinds
    /// of state that do — so the parameter adds no state to the type and there is no status to fabricate.
    ///
    /// **THE REJECTED ALTERNATIVE IS A SECOND `window_unmapped` CONSTRUCTOR.** It duplicates the
    /// window, heads and rule computation — the part of this function with logic in it — so a change
    /// to how a window is clamped, or to how `rule` matches, would have to land in two places or
    /// silently land in one.
    ///
    /// CLAMPED AT BOTH ENDS OF WHAT THE TAPE HAS MATERIALIZED, not merely bounded in length: a head
    /// near the start of a tape has no `radius` cells to its left, and `Tape::window`'s own
    /// `saturating_sub`/`min` are what stop the slice running off either edge rather than merely
    /// producing a short-but-wrong one.
    ///
    /// `heads[i]` AND `window_start[i]` ARE MATERIALIZED-TAPE COORDINATES (see the struct doc):
    /// `left.len()` is a well-defined index into every cell the tape has touched so far. A `Move::L`
    /// past the materialized region leaves `left` empty, so the region's own left edge (and therefore
    /// the origin `left.len()` counts from) shifts with the head rather than staying fixed at the start
    /// of the run. `heads`/`window_start` are reported against the region as materialized at the moment
    /// of this call, which is well-defined, just not a fixed absolute origin.
    pub fn window<M: Borrow<Machine>>(c: &TmCursor<M>, map: Option<&SourceMap>, radius: usize) -> TmState {
        let mut window = Vec::with_capacity(c.tapes().len());
        let mut heads = Vec::with_capacity(c.tapes().len());
        let mut window_start = Vec::with_capacity(c.tapes().len());
        for tape in c.tapes() {
            let (cells, start) = tape.window(radius);
            heads.push(tape.head_index());
            window_start.push(start);
            window.push(cells.into_iter().collect());
        }
        let state = c.state();
        // `get`, never `[]`: a `StateId` past the end must answer `None` rather than abort a renderer.
        let entry = c.machine().states.get(state as usize);
        // `entry` FIRST, `map` SECOND — both are pure `Option`s over lookups with no side effects, so the
        // nesting is free to be chosen for legibility rather than forced by evaluation order. NO FALLBACK
        // IN THE `None` ARM: an absent map answers `None` for every state, the same answer `tm_owner`
        // already gives for scaffolding, rather than an invented owner. See this function's doc.
        let source_node = entry.and_then(|s| map.and_then(|m| m.tm_owner(&s.name)));
        let rule = entry.and_then(|s| s.rules.iter().position(|r| crate::tm::sim::rule_matches(&r.read, c.tapes())));
        TmState { state, step: c.steps_taken(), heads, window_start, window, source_node, rule, result: None }
    }

    /// `window` for a symbolic machine, with a map `build_symbolic_tm_map` made of the same lowering.
    pub fn window_symbolic<M: Borrow<symbolic::Machine>>(
        c: &SymbolicCursor<M>,
        map: Option<&SourceMap>,
        radius: usize,
    ) -> TmState {
        let mut window = Vec::with_capacity(c.tapes().len());
        let mut window_start = Vec::with_capacity(c.tapes().len());
        for tape in c.tapes() {
            let (cells, start) = tape.window(radius);
            window_start.push(start);
            window.push(spaced(&cells));
        }
        let state = c.state();
        let entry = c.machine().states.get(state as usize);
        TmState {
            state,
            step: c.steps_taken(),
            heads: c.tapes().iter().map(symbolic::Tape::head_index).collect(),
            window_start,
            window,
            source_node: entry.and_then(|s| map.and_then(|m| m.tm_owner(&s.name))),
            rule: c.rule(),
            result: None,
        }
    }
}

/// `cells` with one space between two, which no cell's text holds.
fn spaced(cells: &[Cell]) -> String {
    let mut out = String::new();
    for (i, cell) in cells.iter().enumerate() {
        let gap = if i == 0 { "" } else { " " };
        let _ = write!(out, "{gap}{cell}");
    }
    out
}

/// `LambdaState::spans` on the wire: one byte string, three little-endian `u32`s a span (start, end, class index), and
/// back.
///
/// **A SPAN PAST `u32::MAX` IS AN ERROR, NOT A WRAP.** A frame's text is bounded by the byte budget its renderer
/// passes, so no frame the app builds comes near; a caller rendering with `usize::MAX` on a text of 4 GiB gets an error
/// from the serializer rather than offsets that point somewhere else. On the way back, a length that is not a whole
/// number of spans, a class index `TokenClass::from_index` has no class for, and a start past its end are errors too.
#[cfg(feature = "serde")]
mod span_words {
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserializer, Serializer};

    use crate::analysis::TokenClass;
    use crate::span::Span;

    pub(super) fn serialize<S: Serializer>(spans: &[(Span, TokenClass)], s: S) -> Result<S::Ok, S::Error> {
        let mut out = Vec::with_capacity(spans.len() * 12);
        for (span, class) in spans {
            for word in [span.start, span.end, *class as usize] {
                let word = u32::try_from(word).map_err(|_| S::Error::custom("a span offset past u32::MAX"))?;
                out.extend_from_slice(&word.to_le_bytes());
            }
        }
        s.serialize_bytes(&out)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(Span, TokenClass)>, D::Error> {
        let bytes = serde_bytes_or_seq(d)?;
        if bytes.len() % 12 != 0 {
            return Err(D::Error::custom("span bytes are not a whole number of spans"));
        }
        let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        (0..bytes.len())
            .step_by(12)
            .map(|i| {
                let class =
                    TokenClass::from_index(word(i + 8)).ok_or_else(|| D::Error::custom("no such token class"))?;
                let (start, end) = (word(i), word(i + 4));
                if start > end {
                    return Err(D::Error::custom("a span whose start is past its end"));
                }
                Ok((Span::new(start, end), class))
            })
            .collect()
    }

    /// The bytes, whichever way the format wrote them: `serde_json` as an array of numbers, a binary format as bytes.
    fn serde_bytes_or_seq<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        struct Bytes;
        impl<'de> serde::de::Visitor<'de> for Bytes {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("span bytes")
            }
            fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
                Ok(v.to_vec())
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(b) = seq.next_element::<u8>()? {
                    out.push(b);
                }
                Ok(out)
            }
        }
        d.deserialize_bytes(Bytes)
    }
}

impl RxmProgram {
    /// Project `p` once — see the module doc; this is built per compile, never per step.
    #[must_use]
    pub fn of(p: &Program) -> RxmProgram {
        RxmProgram { listing: p.code.iter().map(print_instr).collect(), labels: p.labels.clone() }
    }
}

impl RxmWord {
    /// `word` as the views write a word, in decimal, read by `tag`.
    #[must_use]
    pub fn of(word: u64, tag: WordTag) -> RxmWord {
        let word = match tag {
            WordTag::Signed => word.cast_signed().to_string(),
            WordTag::Value | WordTag::List | WordTag::Box => word.to_string(),
        };
        RxmWord { word, tag }
    }
}

/// The first `n` of `words`, each with the tag at its index. `get`, never `[]`: the cursor keeps the two
/// parallel, and a tag it did not have reads as `WordTag`'s default, as the cursor's own reads do.
fn tagged(words: &[u64], tags: &[WordTag], n: usize) -> Vec<(u64, WordTag)> {
    words.iter().take(n).enumerate().map(|(i, w)| (*w, tags.get(i).copied().unwrap_or_default())).collect()
}

/// The 0-based slot a 1-based list word or box handle names among `len`, or `None` for the null word 0 and
/// for a word past the end.
///
/// **UNREACHABLE PAST THE END FROM A REAL RUN, AND REFUSED RATHER THAN INDEXED ANYWAY.** A list-tagged word
/// comes from `cons`, which returns the heap's new length, from `nil`, or from an instruction that copies
/// one; the heap never shrinks; so every list word names a cell that exists, and boxes likewise. The check
/// stays because `window` is a library path a renderer calls per step, and `TmState::window`'s rule holds
/// here: no word it could be handed may abort the process. `usize::try_from` routes a word a 32-bit target
/// cannot index to the same `None`, as `RxmCursor`'s own cell lookup does.
fn slot(word: u64, len: usize) -> Option<usize> {
    let i = usize::try_from(word.checked_sub(1)?).ok()?;
    (i < len).then_some(i)
}

/// The slots a heap or box window shows, ascending: the newest `newest` of `len`, plus the slot each of
/// `named` points at. A set, so a cell both new and named appears once.
fn shown(len: usize, newest: usize, named: impl IntoIterator<Item = u64>) -> BTreeSet<usize> {
    let mut out: BTreeSet<usize> = (len.saturating_sub(newest)..len).collect();
    out.extend(named.into_iter().filter_map(|w| slot(w, len)));
    out
}

/// The slots of the cells the list word `root` reaches through `cells`: its own, then each list-tagged head
/// and tail's, each once. Empty for `nil` and for a word naming no cell. An explicit stack, since a list
/// can be as long as the heap cap.
#[must_use]
pub fn reached(root: u64, cells: &[(u64, u64)], tags: &[(WordTag, WordTag)]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut todo = vec![root];
    while let Some(word) = todo.pop() {
        let Some(i) = slot(word, cells.len()) else { continue };
        if !out.insert(i) {
            continue;
        }
        let (head, tail) = cells[i];
        let (head_tag, tail_tag) = tags.get(i).copied().unwrap_or_default();
        todo.extend(
            [(head, head_tag), (tail, tail_tag)].into_iter().filter(|(_, t)| *t == WordTag::List).map(|(w, _)| w),
        );
    }
    out
}

/// The slots of the cells `root` reaches in `cells` when typed by `ty`: same traversal as [`reached`],
/// using the static `Ty` spine instead of per-word tags so untagged machine words work. An explicit
/// worklist, since a list can be as long as the heap cap.
///
/// A tuple's cell `k` holds part `k`, and a named value's cells hold the chosen variant's fields.
/// Each cell is visited once per structural type, position and depth, so sharing at the same
/// depth avoids rewalking a spine without letting a deeper path bypass its limit.
#[must_use]
pub fn reached_by_ty(root: u64, ty: &Ty, cells: &[(u64, u64)]) -> BTreeSet<usize> {
    walk_by_ty(root, ty, cells).0
}

/// `reached_by_ty`'s walk and its count of `(cell, type, position, depth)` states.
///
/// The TM's `tm::decode::result_heap_runs` and `tm::symbolic::result_heap_runs` share this walk and its depth and
/// type budgets.
fn walk_by_ty(root: u64, ty: &Ty, cells: &[(u64, u64)]) -> (BTreeSet<usize>, usize) {
    crate::tm::decode::reached_cells(root, ty, cells)
}

/// Whether a result of type `ty` may light the heap cells it reaches: a type that holds a function nowhere, bare or as
/// a list's element or a tuple's part at any depth. A function reads as one opaque value, which names no cell, while
/// the walk from it reaches its closure's cell, its environment's and every list the environment holds (`ResultCells`):
/// lit, they would point at what the readout does not show. So such a result's word is marked and no cell of it lit, a
/// list of functions' spine included. Every leg but λ's asks it before it carries a result's cells.
#[must_use]
///
/// A named type's definitions are read from `ty`'s own `WithDefs`, each once, as `ty::holds_function` says.
pub fn cells_light(ty: &Ty) -> bool {
    !crate::ty::holds_function(ty)
}

/// The cells a heap panel shows: the newest `newest` of `cells`, plus each cell a list word in `named`
/// points at, plus the newest `carry` of `result`'s slots, each once, newest first, each word with its tag
/// in `tags`. `RxmState::cells` says why the named cells are added, `RxmState::result` why the result's are.
/// A tag `tags` lacks reads as `WordTag`'s default, as the cursor's own reads do.
#[must_use]
pub fn heap_cells(
    cells: &[(u64, u64)],
    tags: &[(WordTag, WordTag)],
    newest: usize,
    named: impl IntoIterator<Item = u64>,
    (result, carry): (&BTreeSet<usize>, usize),
) -> Vec<RxmCell> {
    let mut slots = shown(cells.len(), newest, named);
    slots.extend(result.iter().rev().take(carry));
    // Descending, so newest first; `get` again, so a slot `shown` picked cannot index past the end.
    slots
        .into_iter()
        .rev()
        .filter_map(|i| {
            let (head, tail) = *cells.get(i)?;
            let (head_tag, tail_tag) = tags.get(i).copied().unwrap_or_default();
            Some(RxmCell { cell: i + 1, head: RxmWord::of(head, head_tag), tail: RxmWord::of(tail, tail_tag) })
        })
        .collect()
}

/// `result`'s slots as the frame names them, among the `cells` it carries, or `None` when the result reaches
/// no cell.
#[must_use]
pub fn result_cells(cells: &[RxmCell], result: &BTreeSet<usize>) -> Option<ResultCells> {
    let shown = cells.iter().map(|c| c.cell).filter(|cell| result.contains(&(cell - 1))).collect();
    (!result.is_empty()).then_some(ResultCells { shown, len: result.len() })
}

/// The boxes a heap panel shows: the newest `newest` of `boxes`, plus each box a box handle in `named`
/// names, each once, newest first, by `heap_cells`' rule.
#[must_use]
pub fn heap_boxes(boxes: &[u64], tags: &[WordTag], newest: usize, named: impl IntoIterator<Item = u64>) -> Vec<RxmBox> {
    shown(boxes.len(), newest, named)
        .into_iter()
        .rev()
        .filter_map(|i| {
            let content = *boxes.get(i)?;
            let tag = tags.get(i).copied().unwrap_or_default();
            Some(RxmBox { handle: i + 1, content: RxmWord::of(content, tag) })
        })
        .collect()
}

impl RxmState {
    /// The cursor's machine between two steps, cut to `window` — never the whole machine (see the struct
    /// doc for what each field carries and why each list is cut where it is).
    ///
    /// `map` RESOLVES `source_node` AND IS USED FOR NOTHING ELSE, as in `TmState::window`, and `Option` for
    /// that function's reason: a program no lowering produced — one written or edited by hand — has no map,
    /// and `source_node` becomes `None` on exactly the path where it has no meaning.
    ///
    /// **THE COST IS THE WINDOW'S, NOT THE MACHINE'S.** Each register list, each frame and each saved bank is
    /// read through `take`, and the heap and boxes are indexed only at the slots `shown` picks, so a frame of
    /// `sum(1000)` at its deepest reads eight of its 1,001 saved banks. A halt alone walks the result's cells.
    pub fn window<P: Borrow<Program>>(c: &RxmCursor<P>, map: Option<&SourceMap>, window: RxmWindow) -> RxmState {
        let locals = tagged(c.locals(), c.local_tags(), window.locals);
        let args = tagged(c.args(), c.arg_tags(), window.args);
        let rr = (c.rr(), c.rr_tag());
        // The registers this frame shows, which are the only ones whose words pull a cell or a box into
        // it — see `cells`' doc.
        let shown_regs = || locals.iter().chain(&args).chain([&rr]).copied();
        let named = |tag: WordTag| shown_regs().filter(move |(_, t)| *t == tag).map(|(w, _)| w);

        let frames = c
            .stack()
            .iter()
            .rev()
            .take(window.frames)
            .map(|f| RxmCallFrame {
                ret_pc: f.ret_pc,
                saved: words(&tagged(&f.saved_locals, &f.saved_tags, window.locals)),
                saved_len: f.saved_locals.len(),
            })
            .collect();

        let conses = c.heap();
        // The result's cells, at a halt only: before it `rr` holds whatever was last written there.
        let result = match (c.status(), rr) {
            (Some(RxmStatus::Halted), (root, WordTag::List)) => reached(root, conses, c.heap_tags()),
            _ => BTreeSet::new(),
        };
        let cells = heap_cells(conses, c.heap_tags(), window.cells, named(WordTag::List), (&result, window.result));
        let held = c.boxes();
        let boxes = heap_boxes(held, c.box_tags(), window.boxes, named(WordTag::Box));

        RxmState {
            step: c.steps_taken(),
            pc: c.pc(),
            next: match c.status() {
                None | Some(RxmStatus::Capped(_)) => Some(c.pc()),
                Some(RxmStatus::Halted | RxmStatus::Faulted(_)) => None,
            },
            rr: RxmWord::of(rr.0, rr.1),
            written: c.written().iter().take(window.locals).copied().collect(),
            locals: words(&locals),
            locals_len: c.locals().len(),
            args: words(&args),
            args_len: c.args().len(),
            wrote: c.wrote().map(reg_str),
            depth: c.stack().len(),
            frames,
            heap_len: conses.len(),
            result: result_cells(&cells, &result),
            cells,
            box_len: held.len(),
            boxes,
            source_node: map.and_then(|m| m.rxm_owner(c.pc())),
        }
    }
}

/// `tagged`'s pairs as the words a frame carries.
fn words(pairs: &[(u64, WordTag)]) -> Vec<RxmWord> {
    pairs.iter().map(|(w, t)| RxmWord::of(*w, *t)).collect()
}

/// The step-0 half of linking one construct across the panes, built ONCE PER COMPILE.
///
/// **THE λ VIEW DOES NOT LINK THROUGH THIS.** It links through the tree it draws, `LambdaTree`'s per-node
/// `link`, at whatever step it shows. `lambda_spans` and `lambda_nodes` cross the wasm boundary but have
/// no reader in the web app; what it reads here is the source spans, the TM owners and `lambda_text`, the
/// initial term.
///
/// NOT A FRAME, AND THE DIFFERENCE IS THE WHOLE DESIGN. `LambdaState` is recorded per step at
/// `FRAME_BYTES`; this is built once, at the readout's budget, for the INITIAL term only. That is what
/// makes it affordable: this costs one extra print per compile over a walk that was already happening.
///
/// **IT IS STEP-0 ONLY, AND THAT IS NOT A SHORTCUT.** `SourceMap::node_to_lambda` records paths
/// root-relative into the initial lowered term; normal-order reduction contracts root redexes, so at step
/// N > 1 a path indexes a structurally different tree. That is why `LambdaState` has no `source_node` —
/// see `LambdaState`'s doc. A consumer must not use `lambda_nodes` against any term but the one
/// `lambda_text` holds.
///
/// **ONE STRUCT, because every leg must come from ONE compile.** Read apart, one program's source index could
/// be held beside another program's lambda index; the `NodeId`s would resolve, most of them to the wrong
/// construct, and nothing would notice. That is the failure `SourceMap` is shaped to remove by offering no
/// `with_source` setter, applied at the boundary instead of inside the map. The owner columns of a flag set's
/// leg are read apart, off the session that built this, which holds one compile.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LinkIndex {
    /// The INITIAL term, printed at the caller's budget.
    pub lambda_text: String,
    pub lambda_spans: Vec<(Span, TokenClass)>,
    /// Which limit cut `lambda_text`, or `None`.
    pub lambda_cut: Option<Cut>,
    /// A node's span in `lambda_text`. ABSENT for a node whose subterm fell past the cut, never a
    /// span clamped to it — see `print_lambda_linked`.
    pub lambda_nodes: Vec<(Span, NodeId)>,
    /// A node's span in the SOURCE text. Empty unless the map was built by `build_prepared`.
    pub source_nodes: Vec<(Span, NodeId)>,
    /// `tm_owner[state_id]` is the Core node that produced that state, or `-1`.
    ///
    /// **BUILT BY NAME, NOT BY FLATTENING `node_to_tm`.** `node_to_tm`'s `StateId`s index the machine the
    /// map itself lowered, and nothing checks that it is the machine `TmProgram.states` projects; a
    /// state's printed name is the association the map recorded where both were in hand. This is the
    /// same resolution `TmState::window` performs per step, hoisted to once per compile. **NAMES AGREE AT
    /// ONE WIDTH ONLY** — a wider machine has states no narrower one names — so a session builds its map
    /// at the width its run fitted (`SourceMap::tm_instr`'s doc).
    ///
    /// `-1` RATHER THAN `Option<NodeId>` because this crosses to JavaScript as an `Int32Array`, and a
    /// dense typed array is far cheaper than objects.
    ///
    /// **A `NodeId` THAT WOULD NOT FIT `i32` DECLINES THE WHOLE LEG, THE SAME WAY A `None` PROGRAM
    /// DOES — IT DOES NOT BECOME `-1`.** `NodeId` is a `u32`, and a value at or past `2^31` goes
    /// negative under `as i32` — landing on `-1` for the one id that turns it exactly, or some other
    /// negative value otherwise, and either way becoming indistinguishable from (or worse, a wrong
    /// index next to) a state that genuinely has no owner. `build` refuses that cast with
    /// `i32::try_from` and empties the whole vec on failure — the same "no lie, just nothing" refusal
    /// `LambdaTree::build` makes when its arena index would not fit `u32`.
    ///
    /// **THAT REFUSAL IS PROVABLY UNREACHABLE, AND IS KEPT ANYWAY.** `core::MAX_NODE_ID` bounds
    /// `core::NodeGen::fresh` and sits under `i32::MAX` precisely so this cast cannot fail. The check
    /// stays because it costs one comparison and because the alternative is a cast whose soundness lives
    /// in another module's constant — if that ceiling is ever raised past `2^31`, this refuses instead of
    /// silently emitting a wrong owner.
    ///
    /// THE NARROWER ALTERNATIVE IS REJECTED, and stated so it is not re-proposed blind:
    /// map only the failing entries to some *other* negative value (`i32::MIN`) and keep every
    /// representable owner, trading total refusal for one missing link. It buys availability and
    /// costs honesty, and honesty is what this refusal is for — `web/src/link.ts`'s `nodeForState`
    /// collapses ANY negative to `null`, so at the consumer `i32::MIN` renders exactly as `-1` does:
    /// "this state has no owner." The state has one. A distinct sentinel is only distinguishable
    /// Rust-side, and nothing Rust-side reads this field. Declining the leg is the only option that
    /// does not tell the UI something false about a state it can click.
    pub tm_owner: Vec<i32>,
    /// `rxm_owner[i]` is the Core node whose lowering emitted instruction `i`, or `-1` — `SourceMap`'s
    /// `rxm_owner` in the form `tm_owner` crosses to JavaScript in, and refused whole by the same rule when
    /// an id would not fit `i32`. It needs no `TmProgram`: the rxm half is built apart from the machine.
    pub rxm_owner: Vec<i32>,
}

/// Encodes each state's owning Core node as `i32` (`-1` for no owner), returning an empty vec if any
/// owner id overflows `i32` rather than wrapping onto the `-1` sentinel.
//
// `collect::<Option<Vec<i32>>>()` short-circuits to `None` the instant one owner overflows `i32`,
// discarding earlier entries — never a vec with some real owners and one lie. That `None` becomes the empty vec a
// declined program gets: no owner info, not wrong owner info. See `LinkIndex::tm_owner`'s doc for why `-1` must not
// be the fallback on overflow.
#[must_use]
pub fn encode_tm_owners(program: &TmProgram, tm_name_to_node: &BTreeMap<String, NodeId>) -> Vec<i32> {
    program
        .states
        .iter()
        .map(|s| match tm_name_to_node.get(&s.name).copied() {
            None => Some(-1),
            Some(n) => i32::try_from(n).ok(),
        })
        .collect::<Option<Vec<i32>>>()
        .unwrap_or_default()
}

/// Encodes each instruction's owning Core node as `i32` (`-1` for no owner), returning an empty vec if
/// any owner id overflows `i32`, by the same all-or-nothing rule as `encode_tm_owners`.
#[must_use]
pub fn encode_rxm_owners(owners: &[Option<NodeId>]) -> Vec<i32> {
    owners
        .iter()
        .map(|owner| match owner {
            None => Some(-1),
            Some(n) => i32::try_from(*n).ok(),
        })
        .collect::<Option<Vec<i32>>>()
        .unwrap_or_default()
}

impl LinkIndex {
    /// Build every leg from one compile.
    ///
    /// TOTAL OVER BOTH ABSENCES. A `None` term (the lambda backend declined this program) gives empty
    /// lambda legs rather than failing, and a `None` program (the TM backend declined) gives an empty
    /// `tm_owner`. `SourceMap::build` is already total over exactly these refusals, and the index must
    /// not be the layer that stops being. NARROWER REFUSALS join those two here, one per owner column: a
    /// `Some` program whose owner ids cannot all fit `i32` empties `tm_owner` rather than emitting a
    /// value that would misidentify a state's owner — see the field's own doc — and an instruction owner
    /// that cannot fit `i32` empties `rxm_owner` by the same rule, with or without a program, since the
    /// rxm column needs none.
    ///
    /// `byte_budget` AND `depth_cap` ARE PARAMETERS because this file picks no numbers — see the
    /// module header. The web app passes `LAMBDA_BYTE_BUDGET`; the wasm boundary passes
    /// `MAX_PRINT_DEPTH`, which is a fact about an engine call stack rather than renderer policy.
    #[must_use]
    pub fn build(
        term: Option<&LambdaTerm>,
        program: Option<&TmProgram>,
        map: &SourceMap,
        byte_budget: usize,
        depth_cap: u32,
    ) -> LinkIndex {
        let (lambda_text, lambda_spans, lambda_cut, lambda_nodes) = match term {
            None => (String::new(), Vec::new(), None, Vec::new()),
            Some(t) => print_lambda_linked(t, byte_budget, depth_cap, &map.node_to_lambda),
        };
        let source_nodes = map.node_to_source.iter().map(|(id, span)| (*span, *id)).collect();
        let tm_owner = program.map_or_default(|p| encode_tm_owners(p, &map.tm_name_to_node));
        let rxm_owner = encode_rxm_owners(&map.rxm_owner);
        LinkIndex { lambda_text, lambda_spans, lambda_cut, lambda_nodes, source_nodes, tm_owner, rxm_owner }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_text_matches_the_text_forms_own_vocabulary() {
        assert_eq!(move_text(Move::L), "L");
        assert_eq!(move_text(Move::R), "R");
        assert_eq!(move_text(Move::S), "S");
    }

    /// THE DEFECT THIS PINS: a `tm_owner` that casts a `NodeId` to `i32` with `as` wraps silently rather
    /// than refusing. `u32::MAX` is the sharpest fixture for it — `u32::MAX as i32` is exactly `-1`, the
    /// same sentinel `tm_owner`'s doc reserves for "this state has no owner at all" — so that cast builds
    /// `s0` (which DOES have an owner, `u32::MAX`) byte-for-byte identical to `s1` (which genuinely has
    /// none). A consumer reading `tm_owner` could not tell a real, huge owner id from no owner; that is
    /// the silent wrong answer, not a crash.
    ///
    /// No parse can mint a `NodeId` this large: `core::NodeGen::fresh` saturates at `core::MAX_NODE_ID`,
    /// which sits under `i32::MAX` so that this cast cannot fail — see both docs. That is exactly why this
    /// test builds the `SourceMap` fixture by hand instead of parsing a program: the refusal it pins is the
    /// defence in depth `tm_owner`'s doc keeps for a ceiling raised past `2^31`, and only a hand-built map
    /// reaches it.
    #[test]
    fn tm_owner_declines_the_whole_leg_rather_than_wrap_an_id_into_the_no_owner_sentinel() {
        let program = TmProgram {
            states: vec![
                // `s0`'s "owner" is `NodeId::MAX` (`u32::MAX`) — unrepresentable in `i32`, and the one
                // value whose wraparound lands exactly on the `-1` sentinel.
                StateView { name: "s0".to_string(), accept: false, rules: Vec::new(), instr: None },
                // `s1` has a real absence: no entry in `tm_name_to_node` at all.
                StateView { name: "s1".to_string(), accept: true, rules: Vec::new(), instr: None },
            ],
            alphabet: Vec::new(),
            tapes: 1,
            width: Some(1),
            start: 0,
            listing: Vec::new(),
            labels: Vec::new(),
            symbolic: None,
        };
        let map = SourceMap {
            tm_name_to_node: [("s0".to_string(), NodeId::MAX)].into_iter().collect(),
            ..SourceMap::default()
        };

        let index = LinkIndex::build(None, Some(&program), &map, 0, 0);

        // Not `vec![-1, -1]` — that would be the `as`-cast collision, s0's real (if unrepresentable) owner
        // reading identically to s1's genuine absence. The whole leg must decline instead, exactly as it
        // already does for a `None` program (`link_index_is_total_over_a_declined_leg`, in the
        // integration suite).
        assert!(
            index.tm_owner.is_empty(),
            "an id that cannot fit i32 must empty the whole leg, not report -1 as though there were no \
             owner: got {:?}",
            index.tm_owner
        );
    }

    /// `rxm_owner` refuses an id past `i32` the way `tm_owner` does, for the reason `tm_owner`'s own test
    /// gives: `u32::MAX` would wrap onto `-1` and read as "no owner". It refuses with a program and
    /// without one, as `LinkIndex::build` says, since the rxm column needs none.
    #[test]
    fn rxm_owner_declines_the_whole_leg_rather_than_wrap_an_id_into_the_no_owner_sentinel() {
        let map = SourceMap { rxm_owner: vec![Some(NodeId::MAX), None], ..SourceMap::default() };
        let program = TmProgram {
            states: Vec::new(),
            alphabet: Vec::new(),
            tapes: 1,
            width: Some(1),
            start: 0,
            listing: Vec::new(),
            labels: Vec::new(),
            symbolic: None,
        };
        for program in [None, Some(&program)] {
            let index = LinkIndex::build(None, program, &map, 0, 0);
            assert!(index.rxm_owner.is_empty(), "with a program: {}, got {:?}", program.is_some(), index.rxm_owner);
        }
    }

    /// A list word or box handle past the end names no slot, nor does `nil`'s 0, so `RxmState::window` shows
    /// no cell for such a word rather than indexing past the heap. No real run hands `window` one — `slot`'s
    /// doc says why — so a hand-made word is the only way to reach the refusal. Of the three named words
    /// only 2 is in range, and it names slot 1 beside the newest, slot 2.
    #[test]
    fn a_word_past_the_heap_names_no_cell() {
        assert_eq!(shown(3, 1, [0, 2, 4, u64::MAX]), BTreeSet::from([1, 2]));
        assert_eq!((slot(3, 3), slot(4, 3), slot(0, 3)), (Some(2), None, None));
        assert!(shown(0, 16, [1]).is_empty(), "an empty heap shows nothing, whatever a register says");
    }

    /// `span_words` READ AS A BINARY FORMAT READS IT, through `visit_bytes`, which `serde_json` never calls; and every
    /// way a byte string can fail to be spans is an error rather than a span. A start past its end among them:
    /// `Span::new` asserts against it in a debug build, so a decoder that handed it on would panic where it should
    /// refuse.
    #[cfg(feature = "serde")]
    #[test]
    fn span_words_reads_bytes_and_refuses_what_is_not_spans() {
        use serde::de::value::{BytesDeserializer, Error};
        let words = |w: [u32; 3]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let read = |b: &[u8]| span_words::deserialize(BytesDeserializer::<Error>::new(b)).map_err(|e| e.to_string());

        assert_eq!(read(&words([0, 3, 3])), Ok(vec![(Span::new(0, 3), TokenClass::Keyword)]));
        assert_eq!(read(&[]), Ok(vec![]));
        let refused = |b: &[u8], why: &str| assert!(read(b).is_err_and(|e| e.contains(why)), "{b:?}: {:?}", read(b));
        refused(&words([0, 3, 3])[..11], "not a whole number of spans");
        // One past the last class, so a class appended to `TokenClass` moves the refusal with it.
        let past = u32::try_from(TokenClass::ALL.len()).expect("a few classes");
        refused(&words([0, 3, past]), "no such token class");
        refused(&words([5, 3, 0]), "a span whose start is past its end");
    }

    /// The other direction's one refusal: an offset that does not fit the `u32` a span is written in.
    #[cfg(all(feature = "serde", target_pointer_width = "64"))]
    #[test]
    fn span_words_refuses_an_offset_past_u32_max() {
        let past = usize::try_from(u64::from(u32::MAX) + 1).expect("a 64-bit usize");
        let wrote = span_words::serialize(&[(Span::new(0, past), TokenClass::Ident)], serde_json::value::Serializer);
        assert!(wrote.is_err_and(|e| e.to_string().contains("a span offset past u32::MAX")));
    }

    #[test]
    fn reached_by_ty_follows_nested_list_heads_and_stops_on_cycles() {
        use crate::ty::Ty;
        // Inner list [10]: cell 1 = (10, 0). Inner list [20]: cell 2 = (20, 0).
        // Outer list [[10], [20]]: cell 3 = (2, 0), cell 4 = (1, 3). Unrelated cell 5 = (99, 0).
        let cells = vec![(10, 0), (20, 0), (2, 0), (1, 3), (99, 0)];
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        assert_eq!(reached_by_ty(4, &ty, &cells), [0, 1, 2, 3].into_iter().collect());
        // Flat List<Nat> must NOT treat head=1 or head=2 as pointers.
        let flat = Ty::List(Box::new(Ty::Nat));
        assert_eq!(reached_by_ty(4, &flat, &cells), [2, 3].into_iter().collect());
        // Scalar Ty reaches nothing; cyclic tail terminates.
        assert!(reached_by_ty(4, &Ty::Nat, &cells).is_empty());
        let cycle = vec![(7, 1)];
        assert_eq!(reached_by_ty(1, &flat, &cycle), [0].into_iter().collect());
    }

    /// A String is a list of characters at run time, so its cells are walked as a `List<Char>`'s, and a
    /// `List<String>`'s heads as lists; a character is a number and points at nothing.
    #[test]
    fn reached_by_ty_walks_a_string_as_its_list_of_characters() {
        use crate::ty::Ty;
        // "a" = cell 1 = (97, 0); "" = 0; ["a", ""] = cell 3 = (0, 0), cell 4 = (1, 3).
        let cells = vec![(97, 0), (99, 0), (0, 0), (1, 3)];
        assert_eq!(reached_by_ty(1, &Ty::String, &cells), [0].into_iter().collect());
        let strings = Ty::List(Box::new(Ty::String));
        assert_eq!(reached_by_ty(4, &strings, &cells), [0, 2, 3].into_iter().collect());
        // `List<Char>` reads the 97 as a character, not a pointer, exactly as `List<Nat>` would.
        let chars = Ty::List(Box::new(Ty::Char));
        assert_eq!(reached_by_ty(4, &chars, &cells), [2, 3].into_iter().collect());
        assert!(reached_by_ty(1, &Ty::Char, &cells).is_empty());
    }

    /// A tuple's cells are its spine, and a head is followed only where its part is a list: under
    /// `(Nat, List<Nat>)`, part 0's word is not a pointer even when it looks like one.
    #[test]
    fn reached_by_ty_follows_a_tuple_part_only_where_it_is_a_list() {
        use crate::ty::Ty;
        // Garbage cell 1 = (77, 0). List [5]: cell 2 = (5, 0). The tuple (1, [5]): cell 3 = (1, 4), cell 4 = (2, 0).
        let cells = vec![(77, 0), (5, 0), (1, 4), (2, 0)];
        let pair = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat))]);
        assert_eq!(reached_by_ty(3, &pair, &cells), [1, 2, 3].into_iter().collect());
        let flat = Ty::Tuple(vec![Ty::Nat, Ty::Nat]);
        assert_eq!(reached_by_ty(3, &flat, &cells), [2, 3].into_iter().collect());
        // Past the last part nothing is followed, so a longer spine than the type stops there.
        let long = vec![(1, 2), (2, 3), (3, 0)];
        assert_eq!(reached_by_ty(1, &flat, &long), [0, 1].into_iter().collect());
    }

    /// A cell reached at two types is walked at each. Both parts of the tuple are cell 2, whose head is a `Nat` to a
    /// `List<Nat>` and the list `[5]` (cell 1) to a `List<List<Nat>>`: a walk keyed on the cell alone lets whichever
    /// reading comes first hide the other, and cell 1 goes dark in one of the two orders.
    #[test]
    fn reached_by_ty_walks_a_shared_cell_at_each_type_it_is_reached_at() {
        // List [5]: cell 1 = (5, 0). Shared cell 2 = (1, 0). The tuple: cell 3 = (2, 0), cell 4 = (2, 3).
        let cells = vec![(5, 0), (1, 0), (2, 0), (2, 3)];
        for ty in ["(List<Nat>, List<List<Nat>>)", "(List<List<Nat>>, List<Nat>)"] {
            let ty = crate::ty::parse_ty(ty).unwrap();
            assert_eq!(reached_by_ty(4, &ty, &cells), [0, 1, 2, 3].into_iter().collect(), "{ty:?}");
        }
    }

    /// A list held by two equal parts is walked once, the tuple's two cells and the list's three: the walk names
    /// `(List<Nat>, List<Nat>)`'s two part nodes as one type. Named by node, the list is walked once per part.
    #[test]
    fn reached_by_ty_walks_a_list_held_by_equal_parts_once() {
        // List [1, 2, 3]: cell 1 = (3, 0), cell 2 = (2, 1), cell 3 = (1, 2). The tuple: cell 4 = (3, 0), cell 5 = (3, 4).
        let cells = vec![(3, 0), (2, 1), (1, 2), (3, 0), (3, 4)];
        let ty = crate::ty::parse_ty("(List<Nat>, List<Nat>)").unwrap();
        let (reached, walked) = walk_by_ty(5, &ty, &cells);
        assert_eq!(reached, (0..5).collect());
        assert_eq!(walked, cells.len(), "one walk per cell");
    }

    /// `cells_light` refuses a type that holds a function anywhere: bare, a list's element or a tuple's part at any
    /// depth, or one that returns a list; every type without one lights its cells.
    #[test]
    fn cells_light_refuses_a_type_that_holds_a_function_anywhere() {
        use crate::ty::Ty;
        let list = |t| Ty::List(Box::new(t));
        let fun = || Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let pair = |a, b| Ty::Tuple(vec![a, b]);
        let holding = [
            fun(),
            list(fun()),
            list(list(fun())),
            Ty::Fun(vec![], Box::new(list(Ty::Nat))),
            pair(Ty::Nat, fun()),
            list(pair(Ty::Bool, list(fun()))),
        ];
        for ty in holding {
            assert!(!cells_light(&ty), "{ty:?}");
        }
        let lit = [Ty::Nat, Ty::Bool, Ty::Unit, Ty::Var(0), list(Ty::Nat), list(list(Ty::Bool)), list(Ty::Var(0))];
        for ty in lit.into_iter().chain([pair(Ty::Nat, list(Ty::Nat)), list(pair(Ty::Bool, Ty::Unit))]) {
            assert!(cells_light(&ty), "{ty:?}");
        }
        let op = crate::ty::declared("Op", &["enum Op { Inc((Nat) -> Nat), Stop }"]);
        assert!(!cells_light(&op), "a variant's field holds a function");
        // A function in a later variant's first field, beside a recursive field, is found too.
        let more = crate::ty::declared("F", &["enum F { Done, More((Nat) -> Nat, F) }"]);
        assert!(!cells_light(&more), "the second variant's field holds a function");
        assert!(crate::ty::holds_function(&more));
        let tree = crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"]);
        assert!(cells_light(&tree), "a recursive type that holds none");
    }

    /// `Node(Leaf, 3, Leaf)` as compiled code lays it out: `Leaf` the list `[0]` at 1, the node `[1, leaf, 3, leaf]` at
    /// 5. A named value's walk reaches its own list's cells and each field's, and a shared field once.
    #[test]
    fn reached_by_ty_lights_every_cell_of_a_named_value() {
        let tree = crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"]);
        let node = [(0, 0), (1, 0), (3, 2), (1, 3), (1, 4)];
        assert_eq!(reached_by_ty(5, &tree, &node), (0..5).collect());
        assert_eq!(reached_by_ty(1, &tree, &node), [0].into_iter().collect(), "a leaf is its one cell");
        // Read at a type it does not fit, the walk stops where the value stops reading: a tag past the variants.
        let mut bad = node;
        bad[4].0 = 7;
        assert!(!reached_by_ty(5, &tree, &bad).contains(&0), "{:?}", reached_by_ty(5, &tree, &bad));
    }

    #[test]
    fn rxm_word_formats_signed_words_as_signed_decimal() {
        assert_eq!(RxmWord::of((-3i64).cast_unsigned(), WordTag::Signed).word, "-3");
        assert_eq!(RxmWord::of(i64::MIN.cast_unsigned(), WordTag::Signed).word, "-9223372036854775808");
        assert_eq!(RxmWord::of(42, WordTag::Signed).word, "42");
        assert_eq!(RxmWord::of((-1i64).cast_unsigned(), WordTag::Value).word, "18446744073709551615");
    }
}
