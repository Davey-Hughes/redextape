//! A composable builder for `Machine`s. `Builder` hands out fresh `StateId`s and appends rules via
//! `RuleSpec`, which defaults every untouched tape to (wildcard read, unchanged write, `Stay`) — so a
//! gadget names only the tapes it touches and stays agnostic to the fixed tape count. `encoding`
//! (gadgets) and `lower_tm` (control flow) build every `Machine` through this.

pub use crate::tm::machine::BLANK;
use crate::tm::machine::{Machine, Move, Rule, State, StateId, Symbol};

/// Fixed multi-tape layout (arity shared by every gadget so they compose).
pub const TAPES: usize = 5;

/// The most tapes a PARSED machine may declare.
///
/// A TOTALITY guard on untrusted input, not a language limit. `tapes N` from a `.tm` file drives
/// `TmHeader::init`'s allocation directly, and a rule-less accept state means the rule-arity check
/// never constrains it — so without this, `tapes 10_000_000_000` parses clean and the documented next
/// step allocates that many `Vec`s. `sim.rs` guards the same scenario one call later, by name.
///
/// This compiler emits `TAPES` (5). 64 leaves an order of magnitude for hand-written machines while
/// bounding the allocation to something a test can survive.
pub const MAX_TAPES: usize = 64;
pub const REG: usize = 0;
pub const WORK: usize = 1;
pub const STACK: usize = 2;
pub const HEAP: usize = 3;
pub const BOX: usize = 4;

/// The lowering's tape layout as display names, indexed by the five constants above.
///
/// A RENDERER NEEDS THIS AND `TmProgram` DOES NOT CARRY IT. `TmProgram` reports `tapes: usize` and no
/// names, so a five-row tape view either labels its rows from here or hardcodes five strings in
/// whatever language it is written in — which is the drift `encodings()` was exported to prevent, one
/// language further out.
///
/// IT DESCRIBES MACHINES THIS COMPILER PRODUCED, AND NOTHING ELSE. `Machine::tapes` is a runtime field
/// and `parse_tm_full` accepts a hand-written machine declaring up to `MAX_TAPES` (64), so a consumer must
/// label tape `i` positionally when `i >= TAPE_NAMES.len()` rather than assume every machine has five.
pub const TAPE_NAMES: [&str; TAPES] = ["REG", "WORK", "STACK", "HEAP", "BOX"];

/// Tape data symbols. `BLANK` (`_`) comes from `machine`. `MARK` (`1`) is the unary mark, one per unit
/// of a value's count. `SEP` (`#`) delimits register fields.
pub const MARK: Symbol = '1';
pub const SEP: Symbol = '#';
/// The HEAP cons-cell delimiter (`@`): each cell is `@ <head word> # <tail word>`, where a WORD is
/// written in the encoding's own representation — a variable-length mark run under `Unary`, exactly
/// `width` digits under `Binary` (which is what makes a binary cell fixed-size and seekable by counting).
pub const AT: Symbol = '@';

/// The binary zero digit (`0`). `MARK` (`'1'`) doubles as the one digit, so base 2 costs exactly one
/// new symbol. The TM text form needs no change: `syntax::parse_sym` accepts any single char.
pub const ZERO: Symbol = '0';

/// The narrowest field width `run_tm_fitted`'s auto-fit search starts at.
pub const MIN_FIELD_WIDTH: usize = 4;

/// The widest field width: the ceiling of `run_tm_fitted`'s auto-fit search, and the default width of BOTH
/// encodings (`Unary::default()`, `Binary::default()`).
///
/// A register field is `width` CELLS. What a field of that many cells can HOLD is the encoding's own
/// business and differs sharply between the two: `Unary` stores `v` as `v` marks left-justified with
/// blank padding, so `v < width`; `Binary` stores exactly `width` LSB-first digits with no padding, so
/// `v < 2^width` and a 64-cell field is a full `u64`. Fixed width is what both share, and it is why a
/// write mutates the field IN PLACE and never has to shift the rest of the tape.
///
/// **The strict `v < width` bound is UNARY's, not this constant's** — see `encoding::unary`, which owns
/// the argument for why the padding blank is load-bearing there (`rewind_home` stops on the first `#`,
/// so a field written exactly full desynchronizes its delimiter-counting walk). `encoding::binary` has
/// no analogous requirement: both digits are content and every field is the same length.
///
/// A value that fits at no width up to this ceiling is reported as `TmRun::Overflow` by the shared
/// overflow guard (see `Builder::overflow`), for either encoding.
pub const MAX_FIELD_WIDTH: usize = 64;

/// The widths a caller may pin a run to, and the widths a `.tm` header may name, so the file a pinned
/// run prints reads back. They reach below `MIN_FIELD_WIDTH`, where the search never goes: a machine
/// still lays out there, and a number that does not fit its field sends the run to the overflow guard
/// as at any width, so a narrow pin overflows rather than computing a wrong value. The floor is one
/// cell because a field of none holds no unary value at all and is the empty `##` the decoders treat
/// as degenerate.
pub const PINNED_FIELD_WIDTHS: std::ops::RangeInclusive<usize> = 1..=MAX_FIELD_WIDTH;

/// The name of the state the overflow guard halts in. A parsed `.tm` file has state names but no state
/// ids from a lowering, so `value_of_run` knows a lowered machine's overflow halt by this name on a
/// non-accept state, which is what `Builder::state` always allocates.
pub const OVERFLOW_STATE: &str = "overflow";

/// What can reach the overflow guard, as a message about an overflow names it: every number a lowered machine
/// keeps in a fixed-width field. One phrase for every such message, because "a value" alone is false when a
/// list's address or a call's return tag outgrew the field and every value fits.
pub const OVERFLOWING_NUMBER: &str = "a number the machine stores (a value, an address or a call's return tag)";

/// The most states any one `Machine` may contain. Reaching it makes `Builder` stop allocating and
/// raise `overflowed`; `lower_tm_all` then refuses the program rather than laying out the rest. The three
/// machine-model reductions enforce the same ceiling through `reduction.rs`'s `StateTable`, and refuse
/// with `too-many-states`.
///
/// At about 727 bytes per state (`docs/superpowers/specs/2026-08-11-count-bounds-design.md` §3.1)
/// this ceiling is about 727 MB. Three facts fix it:
///
///   * The largest entry of `corpus.rs`'s `FIRST_ORDER_DEMOS` (the `map` + `ap2` demo) is 20x under the ceiling
///     in `Binary` states; spec §3.4 gives its per-token cost and the gap to `MAX_TOKENS` (100,000). Every example
///     the site ships is under it by at least the margin `tests/guard_counterexamples.rs` holds.
///   * Under `Binary`, the ceiling admits the largest balanced arithmetic tree measured to work and
///     refuses the first measured not to (spec §3.2).
///   * `StateId` is a `u32`, so the `states.len() as StateId` casts below sit a factor of **4,295**
///     under `StateId::MAX`. That is what makes them provable rather than argued.
///
/// **Why a state count and not a `Program::code.len()` cap.** Cost per instruction is not a
/// constant: 1 state for `Halt`/`Jmp`, and for `Call` it scales with the local bank (spec §4.1 has
/// the figures, up to one `Call` at the largest `n_loc` that `MAX_FRAME_LOC` permits). A length that
/// bounds the allocation is single digits; a length that admits real programs bounds nothing.
/// `lower_tm_all`'s four guards bound the MULTIPLIERS (`MAX_SLOTS` the register footprint,
/// `MAX_FRAME_LOC` the frame bank, `MAX_MUL_INSTRS` the `Mul` count, `MAX_DIV_INSTRS` the `Div` and
/// `Mod` count) and nothing bounds the base, so their product would be unbounded. This bounds the product directly.
///
/// **And why counting rather than predicting.** A `state_count_unrepresentable(prog, sm, enc)` that
/// estimated the cost up front would be symmetric with those four and would refuse before
/// allocating anything. It would also duplicate per-gadget cost knowledge in a second place, which
/// goes stale silently the first time a gadget changes. `Builder::state`/`accept` is the single choke
/// point every state LOWERING builds goes through, so a ceiling here is exact and cannot drift from
/// what the gadgets actually build. The reductions count at their own choke point, `StateTable::id`,
/// for the same reason.
///
/// Full measurement tables: `docs/superpowers/specs/2026-08-11-count-bounds-design.md` §3. The
/// ceiling is enforced in `state`/`accept` below, the choke point `lower_tm`, `lower_tm_guarded` and
/// `lower_tm_mapped` all share.
pub const MAX_MACHINE_STATES: usize = 1_000_000;

/// The state-0 sentinel `state`/`accept` return past the ceiling is only addressable because a
/// state 0 EXISTS by then, which needs the ceiling to be positive. Checked at COMPILE time rather
/// than in a test: a test asserting a property of a literal constant proves nothing a reader cannot
/// see, where this makes a future edit to zero fail the build.
const _: () = assert!(MAX_MACHINE_STATES > 0, "a zero ceiling would put the state-0 sentinel out of range");

/// A register-bank field index.
pub type Slot = u32;

/// A partial transition rule under construction: name only the tapes you touch; the rest default to
/// (wildcard read, unchanged write, `Stay`).
pub struct RuleSpec {
    read: [Option<Symbol>; TAPES],
    write: [Option<Symbol>; TAPES],
    moves: [Move; TAPES],
}

impl Default for RuleSpec {
    fn default() -> Self {
        RuleSpec { read: [None; TAPES], write: [None; TAPES], moves: [Move::S; TAPES] }
    }
}

impl RuleSpec {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// On tape `t`: require reading `r` (`None` = any), write `w` (`None` = unchanged), move `m`.
    #[must_use]
    pub fn on(mut self, t: usize, r: Option<Symbol>, w: Option<Symbol>, m: Move) -> Self {
        self.read[t] = r;
        self.write[t] = w;
        self.moves[t] = m;
        self
    }

    /// Finalize into a `Rule` targeting `next`.
    #[must_use]
    pub fn into_rule(self, next: StateId) -> Rule {
        Rule { read: self.read.to_vec(), write: self.write.to_vec(), moves: self.moves.to_vec(), next }
    }
}

/// Incrementally builds a `Machine`'s states.
#[derive(Default)]
pub struct Builder {
    states: Vec<State>,
    overflow: Option<StateId>,
    overflowed: bool,
}

impl Builder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The ONE shared overflow-guard state, allocated on first request. Rule-less and non-accept, so
    /// reaching it halts the machine immediately and `simulate_final` can name it as the reason.
    ///
    /// Every gadget that writes a number into a fixed-width field (a value into the REG bank or the BOX
    /// tape, a call site's return tag onto binary's STACK) routes its "this does not fit" case here, rather
    /// than allocating a fault state of its own as the nil/dangling DEREF faults do. Those spin to a cap on purpose
    /// (matching λ's Ω and the reference's `Runtime`). An overflow may be the tape's fault and not the program's, as
    /// `TmRun::Overflow` says, and the caller retries at a wider one, so it must be told apart from divergence.
    ///
    /// Callable past `MAX_MACHINE_STATES` (the encoding gadgets call it lazily, not just eagerly like
    /// `lower_tm_all` does), so it must not cache a refused allocation — see the comment inline below.
    pub fn overflow(&mut self) -> StateId {
        if let Some(s) = self.overflow {
            return s;
        }
        let s = self.state(OVERFLOW_STATE);
        // DO NOT CACHE A REFUSED ALLOCATION. Past `MAX_MACHINE_STATES`, `state` returns the state-0
        // sentinel without allocating, so caching here would pin `overflow` to whatever state 0
        // happens to be — `halt`, under `lower_tm_all` — and every later `overflow()`/`overflow_state()`
        // would hand back a wrong-but-plausible id rather than an overflow guard. The machine is
        // discarded in that case anyway; the point is that the wrongness cannot outlive the trip and
        // reach a caller that only checks the test-only `overflow_state()`.
        if !self.overflowed {
            self.overflow = Some(s);
        }
        s
    }

    /// The overflow state if one has been allocated, without allocating one.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn overflow_state(&self) -> Option<StateId> {
        self.overflow
    }

    /// Allocate a fresh non-accept state; returns its id. Names should be identifiers (no reserved
    /// text-form chars) so the produced machine stays round-trippable.
    ///
    /// **BOUNDED BY `MAX_MACHINE_STATES`, CHECKED ONE LINE BELOW** — which is what makes the cast
    /// provable rather than argued. `states.len()` cannot exceed the ceiling, and the ceiling is
    /// 4,295x under `StateId::MAX`, so the `as StateId` narrowing cannot truncate. The `#[allow]`
    /// stays only because clippy cannot see the guard above it.
    ///
    /// **PAST THE CEILING THIS RETURNS STATE 0 WITHOUT PUSHING**, and sets `overflowed`. State 0 is
    /// necessarily in range by then — a million states exist before the ceiling can trip — so a
    /// caller that goes on to `add_rule` against the returned id indexes a live state instead of
    /// panicking. It builds nonsense, which is exactly why `overflowed()` must be checked before the
    /// machine is used; being total here and refusing at the caller is the same shape of answer
    /// `lower_tm_all`'s four guards give.
    ///
    /// See `MAX_MACHINE_STATES` and `docs/superpowers/specs/2026-08-11-count-bounds-design.md` §3.
    #[allow(clippy::cast_possible_truncation)]
    pub fn state(&mut self, name: impl Into<String>) -> StateId {
        if self.states.len() >= MAX_MACHINE_STATES {
            self.overflowed = true;
            return 0;
        }
        let id = self.states.len() as StateId;
        self.states.push(State { name: name.into(), accept: false, rules: Vec::new() });
        id
    }

    /// Allocate a fresh accept (halt) state.
    ///
    /// Bounded and total the same way `state` is, and sharing the same counter — see that method's
    /// doc. Sharing matters: a ceiling on one door only would let a machine smuggle unbounded states
    /// in through the other.
    #[allow(clippy::cast_possible_truncation)]
    pub fn accept(&mut self, name: impl Into<String>) -> StateId {
        if self.states.len() >= MAX_MACHINE_STATES {
            self.overflowed = true;
            return 0;
        }
        let id = self.states.len() as StateId;
        self.states.push(State { name: name.into(), accept: true, rules: Vec::new() });
        id
    }

    /// Number of states allocated so far. States are only ever appended (`state`/`accept` both push),
    /// never inserted or reordered, so a snapshot of this before and after a span of building exactly
    /// brackets the states that span created — the range `before..after` names them precisely.
    #[must_use]
    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    /// Whether allocation has hit `MAX_MACHINE_STATES`.
    ///
    /// Once true, every `state`/`accept` call has returned the state-0 sentinel without pushing, so
    /// the part-built machine is nonsense — rules have been attached to a state that means nothing —
    /// and it must be DISCARDED rather than finished. Any caller that keeps building after this turns
    /// true — `lower_tm_all` builds one state per instruction, so it can — MUST check it and refuse
    /// the program rather than call `finish` and hand out the nonsense machine.
    ///
    /// NOT THE SAME THING AS `overflow_state()` (test-only), despite the names sitting next to each other.
    /// That one is the machine's own runtime overflow guard — a value too wide for its field, a
    /// property of the program being run. This one is a build-time refusal: the machine was too big
    /// to lay out and no machine exists.
    #[must_use]
    pub fn overflowed(&self) -> bool {
        self.overflowed
    }

    /// Append a rule (built via `RuleSpec`) to state `s`, targeting `next`.
    pub fn add_rule(&mut self, s: StateId, spec: RuleSpec, next: StateId) {
        self.states[s as usize].rules.push(spec.into_rule(next));
    }

    /// Finalize into a `TAPES`-tape `Machine` starting at `start`.
    #[must_use]
    pub fn finish(self, start: StateId) -> Machine {
        Machine { states: self.states, start, tapes: TAPES }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::sim::{DEFAULT_CAPS as TM_DEFAULT_CAPS, Status, simulate_final};

    /// The overflow state is ONE shared, rule-less, non-accept state: repeated requests return the same
    /// id, and reaching it halts the machine (no rule matches, and it is not an accept state).
    #[test]
    fn overflow_state_is_shared_ruleless_and_non_accept() {
        let mut b = Builder::new();
        assert_eq!(b.overflow_state(), None, "not allocated until asked for");
        let first = b.overflow();
        let second = b.overflow();
        assert_eq!(first, second, "every gadget must share the one overflow state");
        assert_eq!(b.overflow_state(), Some(first));

        let start = b.state("start");
        b.add_rule(start, RuleSpec::new(), first);
        let m = b.finish(start);
        assert!(!m.states[first as usize].accept, "overflow must NOT be an accept state");
        assert!(m.states[first as usize].rules.is_empty(), "overflow must be rule-less so it halts");
    }

    /// `TAPE_NAMES` is the display authority and the five constants are the code authority; nothing
    /// but this test stops them drifting apart. Indexing by the constant rather than by a literal is
    /// the whole point — a reordered array fails here rather than mislabelling a tape in the UI.
    #[test]
    fn tape_names_match_their_indices() {
        assert_eq!(TAPE_NAMES.len(), TAPES);
        assert_eq!(TAPE_NAMES[REG], "REG");
        assert_eq!(TAPE_NAMES[WORK], "WORK");
        assert_eq!(TAPE_NAMES[STACK], "STACK");
        assert_eq!(TAPE_NAMES[HEAP], "HEAP");
        assert_eq!(TAPE_NAMES[BOX], "BOX");
    }

    #[test]
    fn rulespec_defaults_untouched_tapes() {
        // Touch only WORK: write a mark, move R. REG/STACK/HEAP/BOX default to wildcard/unchanged/stay.
        let r = RuleSpec::new().on(WORK, None, Some(MARK), Move::R).into_rule(7);
        assert_eq!(r.next, 7);
        assert_eq!(r.read, vec![None, None, None, None, None]);
        assert_eq!(r.write, vec![None, Some(MARK), None, None, None]);
        assert_eq!(r.moves, vec![Move::S, Move::R, Move::S, Move::S, Move::S]);
    }

    #[test]
    fn builds_and_runs_a_two_state_machine() {
        // A machine that writes one MARK on WORK then halts (proves Builder + sim integrate).
        let mut b = Builder::new();
        let go = b.state("go");
        let halt = b.accept("halt");
        b.add_rule(go, RuleSpec::new().on(WORK, None, Some(MARK), Move::S), halt);
        let m = b.finish(go);
        assert!(m.validate().is_empty(), "{:?}", m.validate());
        let (tapes, _, status, _) = simulate_final(&m, &[], TM_DEFAULT_CAPS);
        assert_eq!(status, Status::Halted);
        assert_eq!(tapes[WORK].snapshot().0, vec![MARK]);
    }

    #[test]
    fn box_tape_exists_and_is_addressable() {
        // A trivial 5-tape machine that writes a MARK on the BOX tape and halts.
        let mut b = Builder::new();
        let halt = b.accept("halt");
        let s0 = b.state("s0");
        b.add_rule(s0, RuleSpec::new().on(BOX, None, Some(MARK), Move::S), halt);
        let m = b.finish(s0);
        assert_eq!(m.tapes, 5);
        assert!(m.validate().is_empty(), "{:?}", m.validate());
        let (tapes, _, status, _) =
            crate::tm::sim::simulate_final(&m, &vec![Vec::new(); TAPES], crate::tm::sim::DEFAULT_CAPS);
        assert_eq!(status, crate::tm::sim::Status::Halted);
        assert_eq!(tapes[BOX].snapshot().0.first(), Some(&MARK));
    }

    /// `Builder` stops allocating at `MAX_MACHINE_STATES` and says so, rather than growing until the
    /// allocator gives up.
    ///
    /// It allocates the full ceiling in rule-less states with a 1-char name, far cheaper per state
    /// than a state `lower_tm` builds (see `MAX_MACHINE_STATES`). This runs in the DEFAULT (fast)
    /// tier, in parallel under `cargo nextest`, alongside `overflow_does_not_cache_a_refused_allocation`
    /// below and two `vec![Instr::Halt; MAX_MACHINE_STATES + 1]` allocations elsewhere in the same tier
    /// (`tm.rs`, `tests/guard_counterexamples.rs`) — it is the fast tier's COMBINED peak that matters
    /// for a memory budget, not any one of these tests alone.
    #[test]
    fn the_builder_stops_at_the_state_ceiling_and_reports_it() {
        let mut b = Builder::new();
        for _ in 0..MAX_MACHINE_STATES {
            b.state("s");
        }
        assert!(!b.overflowed(), "exactly the ceiling is allowed, not one less");
        assert_eq!(b.state_count(), MAX_MACHINE_STATES);

        let past = b.state("one too many");
        assert!(b.overflowed(), "one past the ceiling must raise the flag");
        assert_eq!(past, 0, "a refused allocation returns state 0, which is always in range by then");
        assert_eq!(b.state_count(), MAX_MACHINE_STATES, "and must not have pushed");

        // `accept` shares the ceiling: a machine cannot smuggle extra states in through the other door.
        assert_eq!(b.accept("also refused"), 0);
        assert_eq!(b.state_count(), MAX_MACHINE_STATES);
    }

    /// `overflow()` must not cache a refused allocation. Past the ceiling, `state(..)` returns the
    /// state-0 sentinel WITHOUT pushing; if `overflow()` cached that return unconditionally, the
    /// FIRST call made once the ceiling has tripped would permanently pin `self.overflow` to
    /// `Some(0)` — the id of whatever real state occupies index 0 — and every later
    /// `overflow()`/`overflow_state()` would hand back that wrong-but-plausible id as if it were a
    /// real overflow guard.
    ///
    /// This drives the builder to EXACTLY the ceiling with rule-less `state("s")` calls, then makes
    /// `overflow()` itself the call that trips it — the one case an unconditional cache gets wrong.
    /// If the `if !self.overflowed` guard in `overflow()` is removed, `overflow_state()` below
    /// reports `Some(0)` instead of `None` and this test fails.
    ///
    /// Allocates the full ceiling in rule-less states, same as
    /// `the_builder_stops_at_the_state_ceiling_and_reports_it` above — see that test's doc for why the
    /// fast tier's COMBINED peak is what a memory budget has to clear.
    #[test]
    fn overflow_does_not_cache_a_refused_allocation() {
        let mut b = Builder::new();
        for _ in 0..MAX_MACHINE_STATES {
            b.state("s");
        }
        assert!(!b.overflowed(), "exactly the ceiling is allowed, not one less");
        assert_eq!(b.overflow_state(), None, "not allocated until asked for");

        // `overflow`'s own allocation is the one that trips the ceiling: this is the "first call
        // after the trip" scenario an unconditional cache gets wrong.
        let s = b.overflow();
        assert!(b.overflowed(), "overflow's own allocation must trip the ceiling");
        assert_eq!(s, 0, "past the ceiling, overflow returns the state-0 sentinel, same as state/accept");
        assert_eq!(
            b.overflow_state(),
            None,
            "a refused allocation must NOT be cached — overflow_state() must not report Some(0) as \
             though state 0 were a real overflow guard"
        );

        // A later, genuinely-answerable question about the same builder must not see a poisoned
        // cache either: still refused, still uncached, every time.
        assert_eq!(b.overflow(), 0);
        assert_eq!(b.overflow_state(), None);
    }
}
