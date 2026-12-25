//! Final tapes -> `Value`, type-directed like the rxm/lambda decoders: the reference value supplies
//! the type witness (a bare tape is ambiguous). Nat/Bool are decoded directly from the result word;
//! Nil/Cons are decoded by parsing the HEAP tape into cons cells and following the pointer chain from
//! the result word, by calling `rxm.rs`'s `decode_word`. A function's word must point at a heap cell,
//! which is not followed, so every function decodes to the same opaque `Value::Function`. Otherwise
//! `expected` is used ONLY for its shape, so a machine that computed the wrong value decodes to a
//! different `Value` (or `None`), still failing the oracle.

use std::collections::BTreeSet;

use crate::tm::build::{AT, HEAP, REG};
use crate::tm::encoding::Encoding;
use crate::tm::machine::BLANK;
use crate::tm::rxm::{DecodeFailure, MAX_DECODE_NODES, SignedRepr, decode_word_ty};
use crate::tm::sim::Tape;
use crate::ty::{Ty, Unfolder};
use crate::value::{Functions, MAX_VALUE_DEPTH, Value, type_bounds_value_depth};

/// The half of decoding that does not depend on WHAT is being decoded: the result word out of REG
/// slot 0 (`Rr`) and the cons cells out of HEAP, both read through `enc`. The two decoders below
/// share this and differ only in what they do with the pair.
fn read_result(tapes: &[Tape], enc: &dyn Encoding) -> Option<(u64, Vec<(u64, u64)>)> {
    let reg = tapes.get(REG)?.snapshot().0;
    let heap = enc.parse_heap_cells(&tapes.get(HEAP)?.snapshot().0);
    let word = enc.decode_nat(&reg, 0)?;
    Some((word, heap))
}

/// The HEAP cells a list, string or tuple result reaches, as `from..to` runs of the HEAP tape's `Tape::snapshot`
/// indices, ascending, adjacent cells merged: the list results design lights them. `ty` says which heads
/// are lists, as for `decode_tape_ty`: a tail is followed always, a head only where its element or tuple
/// part is a list, a string or a tuple. Empty for any other result, for `nil`, and for unreadable tapes.
///
/// Cell `k` starts at the HEAP's `k`th `@`, as both encodings' `parse_heap_cells` read it, and ends at the
/// next `@` or blank.
#[must_use]
pub fn result_heap_runs(tapes: &[Tape], ty: &Ty, enc: &dyn Encoding) -> Vec<(usize, usize)> {
    let (Ty::List(_) | Ty::String | Ty::Tuple(_) | Ty::Named(..), Some((word, conses)), Some(tape)) =
        (crate::ty::peel(ty).0, read_result(tapes, enc), tapes.get(HEAP))
    else {
        return Vec::new();
    };
    let (reached, _) = reached_cells(word, ty, &conses);
    let cells = tape.snapshot().0;
    let starts: Vec<usize> = cells.iter().enumerate().filter(|&(_, &c)| c == AT).map(|(at, _)| at).collect();
    joined(reached.into_iter().filter_map(|i| starts.get(i).copied()).map(|from| {
        let to = cells[from + 1..].iter().position(|&c| c == AT || c == BLANK).map_or(cells.len(), |n| from + 1 + n);
        (from, to)
    }))
}

/// `runs`, which ascend, with each run that starts where the one before it ends merged into it.
pub(in crate::tm) fn joined(runs: impl Iterator<Item = (usize, usize)>) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (from, to) in runs {
        match out.last_mut() {
            Some(run) if run.1 == from => run.1 = to,
            _ => out.push((from, to)),
        }
    }
    out
}

/// The indices into `conses` of the cells `word` reaches at `ty`, and the count of `(cell, type, position, depth)`
/// states the walk visited, which is its cost. Visited states are kept, so a cyclic heap ends the walk, and a
/// type is named by its structure (`TyIds`), so a list held in two equal tuple parts is walked once.
///
/// A variant is walked through its instantiated field types. As in the value decoders, stop at the
/// container depth limit or at a named type whose fields nest too deep or cost too much to expand.
pub(crate) fn reached_cells(word: u64, ty: &Ty, conses: &[(u64, u64)]) -> (BTreeSet<usize>, usize) {
    let (root, defs) = crate::ty::peel(ty);
    let mut walk = CellWalk {
        conses,
        reached: BTreeSet::new(),
        seen: BTreeSet::new(),
        unfold: Unfolder::new(defs),
        track_depth: !type_bounds_value_depth(root),
    };
    walk.from(word, root, 0);
    let walked = walk.seen.len();
    (walk.reached, walked)
}

/// `reached_cells`'s state across the named values it recurses into.
struct CellWalk<'a, 'd> {
    conses: &'a [(u64, u64)],
    reached: BTreeSet<usize>,
    seen: BTreeSet<(usize, usize, usize, usize)>,
    unfold: Unfolder<'d>,
    track_depth: bool,
}

impl CellWalk<'_, '_> {
    /// The worklist keeps long spines off the stack. Only named values need a nested walk, to
    /// keep the cached field types borrowed while their cells are visited.
    fn from(&mut self, word: u64, ty: &Ty, depth: usize) {
        let mut todo = vec![(word, ty, 0usize, depth)];
        while let Some((w, ty, pos, depth)) = todo.pop() {
            if depth >= MAX_VALUE_DEPTH {
                continue;
            }
            let head_ty = match ty {
                Ty::List(elem) => elem.as_ref(),
                Ty::String => &Ty::Char,
                Ty::Tuple(parts) => match parts.get(pos) {
                    Some(part) => part,
                    None => continue,
                },
                Ty::Named(..) => {
                    self.named(w, ty, depth);
                    continue;
                }
                _ => continue,
            };
            let Some(i) = w.checked_sub(1).and_then(|i| usize::try_from(i).ok()) else { continue };
            let Some(&(head, tail)) = self.conses.get(i) else { continue };
            let key_depth = if self.track_depth { depth } else { 0 };
            if self.seen.insert((i, self.unfold.id(ty), pos, key_depth)) {
                self.reached.insert(i);
                todo.push((tail, ty, if matches!(ty, Ty::Tuple(_)) { pos + 1 } else { 0 }, depth));
                todo.push((head, head_ty, 0, depth + 1));
            }
        }
    }

    fn named(&mut self, word: u64, ty: &Ty, depth: usize) {
        let Ok(unfolded) = self.unfold.unfold(ty, || {
            let idx = usize::try_from(word.checked_sub(1)?).ok()?;
            usize::try_from(self.conses.get(idx)?.0).ok()
        }) else {
            return;
        };
        self.from(word, &unfolded.cells, depth);
    }
}

/// Decode the machine's final `tapes` to a `Value`, guided by `expected`'s SHAPE (never its contents),
/// keeping WHY a failed decode failed. The result word is REG slot 0 (`Rr`): a Nat/Bool value, or a list or
/// function pointer into the HEAP. `read_result` failing — a missing REG/HEAP tape, or a REG field this `enc`
/// cannot parse as a Nat — is `DecodeFailure::Mismatch`, exactly as in `decode_tape_ty_reason`: a claim about
/// the DATA, never about the budget, which is not allocated yet. A caller that only needs to know THAT it
/// failed takes `.ok()`.
///
/// # Errors
///
/// See `DecodeFailure`'s doc for the two causes.
pub fn decode_tape_reason(tapes: &[Tape], expected: &Value, enc: &dyn Encoding) -> Result<Value, DecodeFailure> {
    let Some((word, heap)) = read_result(tapes, enc) else { return Err(DecodeFailure::Mismatch) };
    let mut budget = MAX_DECODE_NODES;
    crate::tm::rxm::decode_word(word, &heap, expected, SignedRepr::ZigZag, &mut budget)
}

/// Decode the final `tapes` against a TYPE rather than a `Value` shape witness — what a reader holding
/// only a `.tm` file has, since a file records its `result` type but has no reference run.
///
/// A SIBLING of `decode_tape_reason`, not a replacement for it (spec D6). They share the tape read above and nothing
/// else, because they disagree on purpose on a nil result under a `Cons` witness, on `Unit`, and on a function, which
/// `decode_tape_reason` reads and this one refuses (`decode_tape_ty_opaque` reads one too). `decode_tape_reason`'s nil
/// strictness is what makes the oracle catch a machine that returned a SHORTER list, so it cannot be expressed over
/// this one — and the reverse needs a `Value -> Ty` function that is partial, since `Value::Nil` carries no element
/// type. `rxm.rs` keeps `decode_rxm_reason` and `decode_rxm_ty_reason` side by side for the same reason.
///
/// Seeds a fresh `MAX_DECODE_NODES` budget for this call, same as `decode_rxm_ty_reason` — `tapes` and `ty`
/// both come from a `.tm` FILE here, so both the heap's acyclicity (the spine loop's job) and its
/// decoded SIZE under nested types (the budget's job) are file-supplied and unchecked before this call.
///
/// `decode_tape_ty_reason`'s `.ok()` — see that function and `rxm::DecodeFailure` for why a caller might want the
/// reason a decode failed instead of just that it did, as `redextape run` does through `decode_tape_ty_file_reason`.
pub fn decode_tape_ty(tapes: &[Tape], ty: &Ty, enc: &dyn Encoding) -> Option<Value> {
    decode_tape_ty_reason(tapes, ty, enc).ok()
}

/// `decode_tape_ty`, keeping WHY a failed decode failed.
///
/// `read_result` failing — a missing REG/HEAP tape, or a REG field this `enc` cannot parse as a Nat —
/// is `DecodeFailure::Mismatch`: like every other mismatch arm in `decode_word_ty`, it is a claim
/// about the DATA disagreeing with what the file's header/encoding say to expect, never about running
/// out of decode budget (`budget` is not even allocated yet at this point).
///
/// # Errors
///
/// See `DecodeFailure`'s doc for the two causes.
pub fn decode_tape_ty_reason(tapes: &[Tape], ty: &Ty, enc: &dyn Encoding) -> Result<Value, DecodeFailure> {
    let Some((word, heap)) = read_result(tapes, enc) else { return Err(DecodeFailure::Mismatch) };
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(word, &heap, ty, Functions::Refuse, SignedRepr::ZigZag, &mut budget)
}

/// `decode_tape_ty`, reading a function, bare or inside a list, as the opaque `Value::Function` rather
/// than refusing it — the form every backend reports a function in, so a TM result can be compared
/// with the λ leg's and the reference's, and `run --backend tm` can print one. A separate entry point
/// rather than a change to `decode_tape_ty`, which keeps refusing one, as `tests/function_results.rs` pins.
/// A function word need only address a cell: the tool's own runs lay closures out right.
#[must_use]
pub fn decode_tape_ty_opaque(tapes: &[Tape], ty: &Ty, enc: &dyn Encoding) -> Option<Value> {
    let (word, heap) = read_result(tapes, enc)?;
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(word, &heap, ty, Functions::Opaque, SignedRepr::ZigZag, &mut budget).ok()
}

/// What `redextape run` decodes a `.tm` file's result with (through `decode_reduced`): a function
/// prints as `<fn>` once its cell is laid out as a compiled closure is. Only the layout is checked
/// (`rxm::decode_closure`): a tape holds bare words, with no record of which instruction made one.
/// `read_result` failing is `DecodeFailure::Mismatch`, as in `decode_tape_ty_reason`.
///
/// # Errors
///
/// See `DecodeFailure`'s doc for the two causes.
pub fn decode_tape_ty_file_reason(tapes: &[Tape], ty: &Ty, enc: &dyn Encoding) -> Result<Value, DecodeFailure> {
    let Some((word, heap)) = read_result(tapes, enc) else { return Err(DecodeFailure::Mismatch) };
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(word, &heap, ty, Functions::Closure, SignedRepr::ZigZag, &mut budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::BinOp;
    use crate::tm::build::{AT, MARK, SEP, TAPES, WORK};
    use crate::tm::encoding::Unary;
    use crate::tm::lower_tm::{SlotMap, lower_tm};
    use crate::tm::rxm::{Instr, Program, Reg};
    use crate::tm::sim::{DEFAULT_CAPS as CAPS, simulate_final};

    /// Build [1, 2] on the TM: nil; cons(2, nil)->p1; cons(1, p1)->rr.
    fn list_one_two() -> Program {
        Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)), // cons(2, nil)
                Instr::Li(Reg::Loc(3), 1),
                Instr::Cons(Reg::Rr, Reg::Loc(3), Reg::Loc(2)), // cons(1, p1) -> rr
                Instr::Halt,
            ],
            labels: vec![],
        }
    }

    fn run_to_tapes(prog: &Program) -> Vec<Tape> {
        let enc = Unary::default();
        let m = lower_tm(prog, &enc);
        let sm = SlotMap::of(prog);
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(sm.n_slots());
        simulate_final(&m, &init, CAPS).0
    }

    #[test]
    fn decodes_nat_by_expected_shape() {
        // rr = 2 + 3 = 5
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 3),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let tapes = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&tapes, &Value::Nat(0), &Unary::default()).ok(), Some(Value::Nat(5)));
    }

    #[test]
    fn decodes_bool_and_catches_a_wrong_value() {
        // rr = (2 == 2) = 1  -> Bool(true).
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Bin(BinOp::Eq, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let tapes = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&tapes, &Value::Bool(false), &Unary::default()).ok(), Some(Value::Bool(true)));
        // Same tape, a Nat witness: still decodes (to Nat(1)) — but as a DIFFERENT value, which is how
        // decode catches a machine that computed the wrong thing under a given type.
        assert_eq!(decode_tape_reason(&tapes, &Value::Nat(9), &Unary::default()).ok(), Some(Value::Nat(1)));
    }

    #[test]
    fn non_first_class_shapes_decode_to_none() {
        let prog = Program { code: vec![Instr::Halt], labels: vec![] };
        let tapes = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&tapes, &Value::Unit, &Unary::default()).ok(), None);
    }

    #[test]
    fn decodes_a_constructed_list() {
        // Decode guided by a list shape.
        let prog = list_one_two();
        let tapes = run_to_tapes(&prog);
        assert_eq!(
            decode_tape_reason(&tapes, &Value::list_of_nats(&[1, 2]), &Unary::default()).ok(),
            Some(Value::list_of_nats(&[1, 2]))
        );
    }

    #[test]
    fn decodes_nil_result() {
        let prog = Program { code: vec![Instr::Nil(Reg::Rr), Instr::Halt], labels: vec![] };
        let tapes = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&tapes, &Value::Nil, &Unary::default()).ok(), Some(Value::Nil));
        // A Cons witness over a nil result decodes to None (pointer 0 is not a cons).
        assert_eq!(decode_tape_reason(&tapes, &Value::list_of_nats(&[1]), &Unary::default()).ok(), None);
    }

    /// `parse_heap_cells` splits a single `@`-delimited cell into its `(head, tail)` mark-count pair,
    /// and parses an empty heap to no cells at all. This calls `Unary::parse_heap_cells` directly, NOT
    /// `decode_tape_reason` — for a test that goes through `decode_tape_reason`'s dispatch to the encoding, see
    /// `decode_tape_reason_reads_the_heap_through_the_encoding` below.
    #[test]
    fn parse_heap_cells_splits_head_and_tail() {
        let enc = Unary::default();
        // `@ 1 # 1 1` — one cons cell, head 1, tail 2 — as the unary encoding lays it out.
        let heap: Vec<char> = "@1#11".chars().collect();
        assert_eq!(enc.parse_heap_cells(&heap), vec![(1, 2)]);
        // The empty heap has no cells, at any width.
        assert_eq!(enc.parse_heap_cells(&[]), vec![]);
    }

    /// `decode_tape_reason` must dispatch its HEAP read through `enc.parse_heap_cells`, not a hardcoded unary
    /// parser. Unlike the test above, this one calls `decode_tape_reason` itself: a HEAP tape and a REG tape
    /// are built BY HAND (bypassing `lower_tm`/`simulate_final` entirely) and passed in with a `Value::Cons`
    /// shape witness, so the assertion only holds if `decode_tape_reason`'s Cons path actually reads the HEAP
    /// through `enc` and follows the resulting pointer.
    ///
    /// LIMIT: run against ONE encoding, this cannot distinguish "decoded via `enc.parse_heap_cells`"
    /// from "decoded via a parser that happens to match `Unary`'s layout". The genuine cross-encoding
    /// proof is `tests/three_way_oracle.rs::a_binary_tape_does_not_decode_as_unary`, which decodes a
    /// binary-produced tape with `Unary` and asserts it does NOT produce the right answer.
    ///
    /// What this test adds over `decodes_a_constructed_list` above, which also dies if `decode_tape_reason`
    /// ignores its `enc`: it hand-builds the tapes, so it isolates `decode_tape_reason` from `lower_tm` and
    /// `simulate_final` — a decode failure here cannot be a compilation bug.
    #[test]
    fn decode_tape_reason_reads_the_heap_through_the_encoding() {
        let enc = Unary::default();
        // REG: `# 1 #` -> slot 0 (Rr) = 1, a pointer to HEAP cell 1.
        let reg = Tape::new(&[SEP, MARK, SEP]);
        // HEAP: `@ 1 #` -> one cons cell at pointer 1: head 1, tail 0 (nil).
        let heap = Tape::new(&[AT, MARK, SEP]);
        let mut tapes = vec![Tape::new(&[]); TAPES];
        tapes[REG] = reg;
        tapes[HEAP] = heap;
        assert_eq!(decode_tape_reason(&tapes, &Value::list_of_nats(&[1]), &enc).ok(), Some(Value::list_of_nats(&[1])));
    }

    /// D6: the two decoders AGREE wherever both are defined…
    #[test]
    fn the_two_decoders_agree_on_nat_bool_and_a_non_empty_list() {
        use crate::ty::Ty;
        let enc = Unary::default();

        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 3),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let t = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&t, &Value::Nat(0), &enc).ok(), decode_tape_ty(&t, &Ty::Nat, &enc));
        assert_eq!(decode_tape_ty(&t, &Ty::Nat, &enc), Some(Value::Nat(5)));

        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Bin(BinOp::Eq, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let t = run_to_tapes(&prog);
        assert_eq!(decode_tape_reason(&t, &Value::Bool(false), &enc).ok(), decode_tape_ty(&t, &Ty::Bool, &enc));

        let prog = list_one_two();
        let t = run_to_tapes(&prog);
        let ty = Ty::List(Box::new(Ty::Nat));
        assert_eq!(decode_tape_reason(&t, &Value::list_of_nats(&[1, 2]), &enc).ok(), decode_tape_ty(&t, &ty, &enc));
        assert_eq!(decode_tape_ty(&t, &ty, &enc), Some(Value::list_of_nats(&[1, 2])));
    }

    /// …and DISAGREE on three cases, on purpose. Pinning the disagreements is the point: without
    /// this test, re-expressing either decoder over the other later would pass every other test in the
    /// tree while quietly loosening the oracle's list-LENGTH check.
    #[test]
    fn the_decoders_disagree_on_nil_unit_and_functions_by_design() {
        use crate::ty::Ty;
        let enc = Unary::default();
        let t = run_to_tapes(&Program { code: vec![Instr::Nil(Reg::Rr), Instr::Halt], labels: vec![] });

        // A nil result under a one-element witness is a WRONG ANSWER the Value-directed decoder must
        // reject — that rejection is how the oracle catches a machine that returned a shorter list.
        assert_eq!(decode_tape_reason(&t, &Value::list_of_nats(&[1]), &enc).ok(), None);
        // The Ty-directed decoder has no length to compare against; nil is a legitimate `List<Nat>`.
        assert_eq!(decode_tape_ty(&t, &Ty::List(Box::new(Ty::Nat)), &enc), Some(Value::Nil));

        // Unit is not a first-class tape value, so there is no `Value::Unit` witness to decode against…
        assert_eq!(decode_tape_reason(&t, &Value::Unit, &enc).ok(), None);
        // …but a FILE may legitimately declare `result Unit`, and the word is then simply ignored.
        assert_eq!(decode_tape_ty(&t, &Ty::Unit, &enc), Some(Value::Unit));

        // A function, here a closure cell `cons(tag 3, nil)`: the witness decoder reads it as the
        // opaque function, the plain type decoder refuses it, and the `_opaque` one reads it.
        let closure = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Nil(Reg::Loc(1)),
                Instr::Cons(Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let t = run_to_tapes(&closure);
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        assert_eq!(decode_tape_reason(&t, &Value::Function, &enc).ok(), Some(Value::Function));
        assert_eq!(decode_tape_ty(&t, &fun, &enc), None);
        assert_eq!(decode_tape_ty_opaque(&t, &fun, &enc), Some(Value::Function));
    }

    /// The decode `run` reads a `.tm` file's result with: a closure's word is the opaque function, while
    /// word 0 under a function type, and tapes with no result to read, are the file's `Mismatch`. The
    /// plain `_reason` decode still refuses the closure.
    #[test]
    fn the_file_decode_reads_a_closure_and_blames_the_file_for_word_zero() {
        use crate::ty::Ty;
        let enc = Unary::default();
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let closure = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Nil(Reg::Loc(1)),
                Instr::Cons(Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let t = run_to_tapes(&closure);
        assert_eq!(decode_tape_ty_file_reason(&t, &fun, &enc), Ok(Value::Function));
        assert_eq!(decode_tape_ty_reason(&t, &fun, &enc), Err(DecodeFailure::Mismatch));
        let nil = Program { code: vec![Instr::Nil(Reg::Rr), Instr::Halt], labels: vec![] };
        assert_eq!(decode_tape_ty_file_reason(&run_to_tapes(&nil), &fun, &enc), Err(DecodeFailure::Mismatch));
        assert_eq!(decode_tape_ty_file_reason(&[], &fun, &enc), Err(DecodeFailure::Mismatch));
    }

    /// A function cell's tail must be an env spine that stays in the heap and reaches nil, under either
    /// file decode: a tail of 7 in a 3-cell heap, or a cell whose tail is itself, is the file's
    /// `Mismatch`, where a one-value env passes. The rxm decode is handed the tags a compiled closure's
    /// words carry, so the layout alone decides there too.
    #[test]
    fn a_function_cells_env_must_stay_in_the_heap_and_reach_nil() {
        use crate::tm::rxm::decode_rxm_ty_file_reason;
        use crate::trace::WordTag;
        use crate::ty::Ty;
        let enc = Unary::default();
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let marks = |n: u64| std::iter::repeat_n(MARK, usize::try_from(n).unwrap());
        for (heap, want) in [
            (vec![(0, 2), (5, 0), (0, 0)], Ok(Value::Function)),
            (vec![(0, 7), (0, 0), (0, 0)], Err(DecodeFailure::Mismatch)),
            (vec![(0, 1)], Err(DecodeFailure::Mismatch)),
        ] {
            let mut tapes = vec![Tape::new(&[]); TAPES];
            tapes[REG] = Tape::new(&[SEP, MARK, SEP]); // `rr` = 1, the first cell
            let cells: Vec<_> =
                heap.iter().flat_map(|&(h, t)| [AT].into_iter().chain(marks(h)).chain([SEP]).chain(marks(t))).collect();
            tapes[HEAP] = Tape::new(&cells);
            assert_eq!(decode_tape_ty_file_reason(&tapes, &fun, &enc), want, "tape, {heap:?}");
            let made = vec![(WordTag::Value, WordTag::List); heap.len()];
            assert_eq!(decode_rxm_ty_file_reason(1, WordTag::List, &heap, &made, &fun), want, "rxm, {heap:?}");
        }
    }

    /// A `.tm` file's initial HEAP is untrusted. A cyclic one must decode to `None`, not overflow.
    #[test]
    fn decode_tape_ty_survives_a_cyclic_heap_from_a_file() {
        use crate::ty::Ty;
        let enc = Unary::default();
        // REG: `# 1 #` -> slot 0 = pointer 1.  HEAP: `@ 1 # 1` -> cell 1 = (head 1, tail 1) — self-loop.
        let mut tapes = vec![Tape::new(&[]); TAPES];
        tapes[REG] = Tape::new(&[SEP, MARK, SEP]);
        tapes[HEAP] = Tape::new(&[AT, MARK, SEP, MARK]);
        assert_eq!(decode_tape_ty(&tapes, &Ty::List(Box::new(Ty::Nat)), &enc), None);
    }

    /// `result_heap_runs` lights the cells `rr`'s list reaches and no others, heads too under a list of
    /// lists, adjacent cells as one run, in either encoding: cell 1 and cell 4 are garbage, cells 2 and 3
    /// sit side by side, and cell 5 shares cell 2 as both its head and its tail's head. A `nil` beside a cell lights
    /// none. A `String` is walked as the list it is at run time: it lights what a `List<Nat>` does, and a
    /// `List<String>` what a list of lists does.
    #[test]
    fn result_heap_runs_light_the_cells_the_result_reaches() {
        use crate::tm::encoding::Binary;
        use crate::ty::Ty;
        let (r0, r1, r2, r3, r4, r5) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Loc(3), Reg::Loc(4), Reg::Loc(5));
        let prog = Program {
            code: vec![
                Instr::Nil(r0),
                Instr::Li(r1, 9),
                Instr::Cons(r5, r1, r0), // cell 1, garbage
                Instr::Li(r1, 1),
                Instr::Cons(r2, r1, r0), // cell 2: [1]
                Instr::Cons(r3, r2, r0), // cell 3: [[1]]
                Instr::Li(r1, 7),
                Instr::Cons(r4, r1, r5),      // cell 4, garbage
                Instr::Cons(Reg::Rr, r2, r3), // cell 5: [[1], [1]]
                Instr::Halt,
            ],
            labels: vec![],
        };
        let nested = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let flat = Ty::List(Box::new(Ty::Nat));
        // `result_heap_runs` indexes a char machine's HEAP; the symbolic machine's holds two cells a pair.
        for enc in [Box::new(Unary::default()) as Box<dyn Encoding>, Box::new(Binary::default())] {
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = enc.init_reg(SlotMap::of(&prog).n_slots());
            init[WORK] = enc.init_work();
            let tapes = simulate_final(&lower_tm(&prog, &*enc), &init, CAPS).0;
            let heap = tapes[HEAP].snapshot().0;
            let cells = |runs: &[(usize, usize)]| -> Vec<Vec<(u64, u64)>> {
                runs.iter().map(|&(from, to)| enc.parse_heap_cells(&heap[from..to])).collect()
            };
            let runs = result_heap_runs(&tapes, &nested, &*enc);
            assert_eq!(cells(&runs), [vec![(1, 0), (2, 0)], vec![(2, 3)]]);
            // Under `List<Nat>` no head is a pointer, so cell 2 is reached by nothing.
            assert_eq!(cells(&result_heap_runs(&tapes, &flat, &*enc)), [vec![(2, 0)], vec![(2, 3)]]);
            assert_eq!(result_heap_runs(&tapes, &Ty::String, &*enc), result_heap_runs(&tapes, &flat, &*enc));
            assert_eq!(result_heap_runs(&tapes, &Ty::List(Box::new(Ty::String)), &*enc), runs);
            assert!(result_heap_runs(&tapes, &Ty::Nat, &*enc).is_empty());
            if enc.heap_word_len().is_none() {
                let text: Vec<String> = runs.iter().map(|&(from, to)| heap[from..to].iter().collect()).collect();
                assert_eq!(text, ["@1#@11#", "@11#111"]);
            }
        }
        let nil = run_to_tapes(&Program {
            code: vec![Instr::Nil(r0), Instr::Li(r1, 1), Instr::Cons(r2, r1, r0), Instr::Nil(Reg::Rr), Instr::Halt],
            labels: vec![],
        });
        let heap = Unary::default().parse_heap_cells(&nil[HEAP].snapshot().0);
        assert_eq!(heap, [(1, 0)], "the premise: the heap holds a cell");
        assert!(result_heap_runs(&nil, &flat, &Unary::default()).is_empty());
    }

    /// A tuple's cells light as a list's do, and its part's list too, but a part that is a `Nat` is
    /// not followed even where it looks like a pointer: `(1, [1])` with cell 1 garbage lights cells 2..4.
    #[test]
    fn result_heap_runs_find_a_tuples_cells() {
        use crate::tm::encoding::Binary;
        use crate::ty::Ty;
        let (r0, r1, r2, r3) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Loc(3));
        let prog = Program {
            code: vec![
                Instr::Nil(r0),
                Instr::Li(r1, 9),
                Instr::Cons(r3, r1, r0), // cell 1, garbage
                Instr::Li(r1, 1),
                Instr::Cons(r2, r1, r0),      // cell 2: [1]
                Instr::Cons(r3, r2, r0),      // cell 3: part 1, pointing at [1]
                Instr::Cons(Reg::Rr, r1, r3), // cell 4: part 0, the Nat 1
                Instr::Halt,
            ],
            labels: vec![],
        };
        let pair = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat))]);
        let flat = Ty::Tuple(vec![Ty::Nat, Ty::Nat]);
        // `result_heap_runs` indexes a char machine's HEAP; the symbolic machine's holds two cells a pair.
        for enc in [Box::new(Unary::default()) as Box<dyn Encoding>, Box::new(Binary::default())] {
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = enc.init_reg(SlotMap::of(&prog).n_slots());
            init[WORK] = enc.init_work();
            let tapes = simulate_final(&lower_tm(&prog, &*enc), &init, CAPS).0;
            let heap = tapes[HEAP].snapshot().0;
            let cells = |runs: &[(usize, usize)]| -> Vec<Vec<(u64, u64)>> {
                runs.iter().map(|&(from, to)| enc.parse_heap_cells(&heap[from..to])).collect()
            };
            assert_eq!(cells(&result_heap_runs(&tapes, &pair, &*enc)), [vec![(1, 0), (2, 0), (1, 3)]]);
            // Under `(Nat, Nat)` part 1's word is a Nat too, so cell 2 is reached by nothing.
            assert_eq!(cells(&result_heap_runs(&tapes, &flat, &*enc)), [vec![(2, 0), (1, 3)]]);
        }
    }

    /// A cell reached at two types is walked at each, as `reached_by_ty`'s is: both parts of
    /// `(List<Nat>, List<List<Nat>>)` are cell 2, whose head is a `Nat` to part 0 and the list `[5]` (cell 1) to
    /// part 1, so cell 1 lights although part 0 reaches cell 2 first.
    #[test]
    fn result_heap_runs_walk_a_shared_cell_at_each_type() {
        let (r0, r1, r2, r3) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Loc(3));
        let tapes = run_to_tapes(&Program {
            code: vec![
                Instr::Nil(r0),
                Instr::Li(r1, 5),
                Instr::Cons(r2, r1, r0), // cell 1: [5]
                Instr::Li(r1, 1),
                Instr::Cons(r2, r1, r0),      // cell 2: shared by both parts
                Instr::Cons(r3, r2, r0),      // cell 3: part 1
                Instr::Cons(Reg::Rr, r2, r3), // cell 4: part 0
                Instr::Halt,
            ],
            labels: vec![],
        });
        let enc = Unary::default();
        let heap = tapes[HEAP].snapshot().0;
        let ty = crate::ty::parse_ty("(List<Nat>, List<List<Nat>>)").unwrap();
        let runs: Vec<Vec<(u64, u64)>> = result_heap_runs(&tapes, &ty, &enc)
            .iter()
            .map(|&(from, to)| enc.parse_heap_cells(&heap[from..to]))
            .collect();
        assert_eq!(runs, [vec![(5, 0), (1, 0), (2, 0), (2, 3)]]);
    }

    /// A list held by two equal parts is walked once, the tuple's two cells and the list's three: the walk names
    /// `(List<Nat>, List<Nat>)`'s two part nodes as one type. Named by node, the list is walked once per part.
    #[test]
    fn result_heap_runs_walk_a_list_held_by_equal_parts_once() {
        // List [1, 2, 3]: cell 1 = (3, 0), cell 2 = (2, 1), cell 3 = (1, 2). The tuple: cell 4 = (3, 0), cell 5 = (3, 4).
        let conses = vec![(3, 0), (2, 1), (1, 2), (3, 0), (3, 4)];
        let ty = crate::ty::parse_ty("(List<Nat>, List<Nat>)").unwrap();
        let (reached, walked) = reached_cells(5, &ty, &conses);
        assert_eq!(reached, (0..5).collect());
        assert_eq!(walked, conses.len(), "one walk per cell");
    }

    /// Build a cons-list of signed literals in `Rr` via `LiInt` + `Cons`.
    fn build_int_list_prog(vs: &[i64]) -> Program {
        let r0 = Reg::Loc(0);
        let r1 = Reg::Loc(1);
        let mut code = vec![Instr::Nil(r0)];
        for (i, &v) in vs.iter().rev().enumerate() {
            let prev = if i == 0 { r0 } else { Reg::Loc((i + 1) as u32) };
            let dst = if i + 1 == vs.len() { Reg::Rr } else { Reg::Loc((i + 2) as u32) };
            code.push(Instr::LiInt(r1, v));
            code.push(Instr::Cons(dst, r1, prev));
        }
        code.push(Instr::Halt);
        Program { code, labels: vec![] }
    }

    fn run_with_enc(prog: &Program, enc: &dyn Encoding) -> Vec<Tape> {
        use crate::tm::lower_tm::lower_tm_guarded;
        use crate::tm::sim::Status;
        let (m, overflow) = lower_tm_guarded(prog, enc).expect("lowers");
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(SlotMap::of(prog).n_slots());
        init[WORK] = enc.init_work();
        let (tapes, final_state, status, _) = simulate_final(&m, &init, CAPS);
        assert_eq!(status, Status::Halted);
        assert_ne!(final_state, overflow);
        tapes
    }

    #[test]
    fn compound_list_of_ints_decodes_zigzag_under_both_encodings() {
        use crate::tm::encoding::Binary;
        use crate::ty::Ty;
        use std::rc::Rc;
        let list_of_ints = |vs: &[i64]| -> Value {
            vs.iter().rev().fold(Value::Nil, |t, &h| Value::Cons(Rc::new(Value::Int(h)), Rc::new(t)))
        };
        let ty = Ty::List(Box::new(Ty::Int));

        let small = [-1, 0, 1, -2];
        let small_prog = build_int_list_prog(&small);
        let small_want = list_of_ints(&small);
        // These decoders read a char machine's tapes; the symbolic machine's outcome goes to rxm's decoders.
        for enc in [Box::new(Unary::at(16)) as Box<dyn Encoding>, Box::new(Binary::at(8))] {
            let tapes = run_with_enc(&small_prog, &*enc);
            assert_eq!(decode_tape_reason(&tapes, &small_want, &*enc), Ok(small_want.clone()));
            assert_eq!(decode_tape_ty(&tapes, &ty, &*enc), Some(small_want.clone()));
            assert_eq!(decode_tape_ty_opaque(&tapes, &ty, &*enc), Some(small_want.clone()));
            assert_eq!(decode_tape_ty_file_reason(&tapes, &ty, &*enc), Ok(small_want.clone()));
        }

        let bounds = [i64::MIN, i64::MAX];
        let bounds_prog = build_int_list_prog(&bounds);
        let bounds_want = list_of_ints(&bounds);
        let bin64 = Binary::default();
        let tapes = run_with_enc(&bounds_prog, &bin64);
        assert_eq!(decode_tape_reason(&tapes, &bounds_want, &bin64), Ok(bounds_want.clone()));
        assert_eq!(decode_tape_ty(&tapes, &ty, &bin64), Some(bounds_want.clone()));
        assert_eq!(decode_tape_ty_opaque(&tapes, &ty, &bin64), Some(bounds_want.clone()));
        assert_eq!(decode_tape_ty_file_reason(&tapes, &ty, &bin64), Ok(bounds_want));
    }

    #[test]
    fn result_heap_runs_treats_int_list_elements_as_leaves() {
        use crate::tm::encoding::Binary;
        use crate::ty::Ty;
        let (r0, r1, r2) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2));
        // Cell 1 is garbage (`zz(-3) = 5`); cell 2 is `[2]` (`zz(2) = 4`); cell 3 is `[-1, 2]` whose
        // head word `zz(-1) = 1` numerically equals pointer 1 and must not reach the garbage cell.
        let prog = Program {
            code: vec![
                Instr::Nil(r0),
                Instr::LiInt(r1, -3),
                Instr::Cons(r2, r1, r0),
                Instr::LiInt(r1, 2),
                Instr::Cons(r2, r1, r0),
                Instr::LiInt(r1, -1),
                Instr::Cons(Reg::Rr, r1, r2),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let ty = Ty::List(Box::new(Ty::Int));
        // `result_heap_runs` indexes a char machine's HEAP; the symbolic machine's holds two cells a pair.
        for enc in [Box::new(Unary::default()) as Box<dyn Encoding>, Box::new(Binary::default())] {
            let tapes = run_with_enc(&prog, &*enc);
            let heap = tapes[HEAP].snapshot().0;
            assert_eq!(enc.parse_heap_cells(&heap), vec![(5, 0), (4, 0), (1, 2)]);
            let runs = result_heap_runs(&tapes, &ty, &*enc);
            let cells: Vec<Vec<(u64, u64)>> =
                runs.iter().map(|&(from, to)| enc.parse_heap_cells(&heap[from..to])).collect();
            assert_eq!(cells, [vec![(4, 0), (1, 2)]]);
        }
    }
}
