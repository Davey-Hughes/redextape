//! Runtime values for the reference interpreter (the oracle). Lists are cons-cells so the shape
//! matches the Scott encoding the λ backend uses.

use crate::core::Core;
use crate::escape::write_code_with;
use crate::ty::{NamedLayout, Ty, UnfoldError, Unfolder};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The environment is a cons-list of `name -> mutable slot` frames; closures capture it by `Rc`.
pub type Env = Option<Rc<Frame>>;

pub struct Frame {
    pub name: String,
    pub slot: Rc<RefCell<Value>>,
    pub parent: Env,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Cons,
    Head,
    Tail,
    IsEmpty,
    Box,
    BoxGet,
    BoxSet,
    /// `chars`, `string`, `code` and `char`: each answers its argument, as the representations agree.
    Identity,
    NatToInt,
    IntToNat,
}

#[derive(Clone)]
pub enum Value {
    Nat(u64),
    Int(i64),
    Bool(bool),
    Nil,
    Cons(Rc<Value>, Rc<Value>),
    Closure {
        /// The `Core::Lambda`'s own, as `body` is: neither making a closure nor reading one out of a
        /// variable copies a name or a node.
        params: Arc<[String]>,
        body: Arc<Core>,
        env: Env,
    },
    Builtin(Builtin),
    /// A function as a backend that cannot look inside one reports it. A machine leg holds a closure as
    /// a tag and an environment, and the λ backend as a term, and neither names the source function in
    /// a form the other legs share, so every backend reports this one opaque value. The reference
    /// interpreter never builds one: `observable` turns its `Closure` or `Builtin` into this, which is
    /// what lets the oracles compare a function-typed result across backends.
    Function,
    /// Internal statement result (`while`/assignment); never surfaced to the user.
    Unit,
    /// A mutable box cell. Reuses the frame-slot type; shared by Rc so a box handle
    /// captured by a closure sees later writes. Never a decoded/final result — an intermediate only.
    Box(std::rc::Rc<std::cell::RefCell<Value>>),
}

/// How a type-directed decoder reads a position typed `Ty::Fun`. `Refuse` answers no value, as the
/// `_ty` decoders do; `Opaque` answers `Value::Function`, the one thing every backend can report of a
/// function. One switch shared by the λ and machine decoders, so the two families cannot read a
/// function differently. `Closure` is a machine decoder's `Opaque` for a FILE's result, which first
/// checks the word is laid out as a compiled closure is (`tm::rxm::decode_closure`); `run` reads no λ
/// file, so no λ decode is asked for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Functions {
    Refuse,
    Opaque,
    Closure,
}

/// ITERATIVE over the `Cons` spine, recursive only into HEADS — the same shape the `Drop` impl below
/// uses, and for the same reason: a runtime list's length is bounded only by the step budget (millions
/// of cells), so a per-cell recursive `eq` would overflow the stack a `Drop` this deep already survives.
/// A head's own nesting is the value's TYPE depth (e.g. `List<List<Nat>>` is 2), never its length, so
/// recursing into `==` on a head is bounded the same way `lambda::decode_lambda_ty`'s spine walk
/// bounds its recursion into heads.
///
/// **THIS WALKS THE VALUE'S LOGICAL SIZE, NOT ITS DISTINCT-NODE COUNT, AND THAT IS A KNOWN, UNCLOSED
/// PART OF THE SAME HAZARD CLASS `MAX_PRINT_NODES` CLOSES FOR PRINTING.** There is no `Rc::ptr_eq`
/// short-circuit here: a shared head reached through two different spine positions is re-walked in full
/// each time it is compared, so `==` on a DAG-shaped decoded value pays the same super-linear blowup
/// the uncapped walk (`format_value_capped` at `usize::MAX`) pays and a capped one refuses — cost scales with
/// the shared heads' own logical sizes, not with either value's distinct-node count. **Currently safe
/// because nothing on a production path ever compares a decoded `Value`** — neither the CLI
/// (`redextape-cli`) nor the WASM UI (`redextape-wasm`) does; every `==` on a decoded value in this
/// workspace is test or oracle code running a small, trusted program. See this crate's
/// `tests/sharing_aware_decode.rs`, whose `tails_decodes_far_past_the_unmemoized_budget` compares two
/// `m = 64,000` values with `==` — an O(m²) walk that is CPU-bound rather than memory-bound and does
/// complete. `Drop` (below) does not share this defect: its `Rc::try_unwrap`-gated worklist already refuses
/// to descend into a cell it does not uniquely own.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        let mut a = self;
        let mut b = other;
        loop {
            match (a, b) {
                (Value::Nat(x), Value::Nat(y)) => return x == y,
                (Value::Int(x), Value::Int(y)) => return x == y,
                (Value::Bool(x), Value::Bool(y)) => return x == y,
                // All nullary and trivially self-equal; if any ever gains a payload this arm stops
                // compiling rather than silently comparing it away.
                (Value::Nil, Value::Nil) | (Value::Unit, Value::Unit) | (Value::Function, Value::Function) => {
                    return true;
                }
                (Value::Cons(h1, t1), Value::Cons(h2, t2)) => {
                    if h1 != h2 {
                        return false;
                    }
                    a = t1.as_ref();
                    b = t2.as_ref();
                }
                // A closure, a builtin and a box handle have no structural equality, and an opaque
                // `Function` equals no closure: compare `observable()` forms to ask whether both are
                // functions. Any other variant mismatch.
                _ => return false,
            }
        }
    }
}

/// ITERATIVE over the `Cons` spine, recursive only into HEADS — same rationale as `PartialEq` above.
/// Formatting a head's `Debug` text may itself recurse (a nested list), but that recursion is bounded
/// by TYPE depth, not this list's length. Writes each `"Cons(h, "` prefix straight to `f` as the spine
/// is walked, then the final tail, then one `")"` per cell walked — no `String` is ever built and
/// reassigned per cell, so this stays O(n) at the "millions of cells" lengths the `Drop` impl's own doc
/// below cites (a per-cell `format!` into a growing accumulator would be O(n²): a hang at that length,
/// not a stack overflow, but no less a totality failure). Output is byte-for-byte what a naive
/// recursive `"Cons({h:?}, {t:?})"` would produce.
///
/// **SAME GAP AS `PartialEq` ABOVE, FOR THE SAME REASON: NO `Rc::ptr_eq` SHORT-CIRCUIT ON HEADS.**
/// Formatting a shared head reached from two spine positions walks it twice in full, so `Debug`-ing a
/// DAG-shaped decoded value costs its LOGICAL size, not its distinct-node count — see `PartialEq`'s own
/// doc for why that is currently safe (no production path ever `Debug`-formats a decoded value) and for
/// the one test that exercises it at scale.
impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Nat(n) => write!(f, "Nat({n})"),
            Value::Int(n) => write!(f, "Int({n})"),
            Value::Bool(b) => write!(f, "Bool({b})"),
            Value::Nil => write!(f, "Nil"),
            Value::Cons(..) => {
                let mut cur: &Value = self;
                let mut depth = 0usize;
                while let Value::Cons(h, t) = cur {
                    write!(f, "Cons({h:?}, ")?;
                    depth += 1;
                    cur = t.as_ref();
                }
                write!(f, "{cur:?}")?;
                for _ in 0..depth {
                    f.write_str(")")?;
                }
                Ok(())
            }
            Value::Closure { params, .. } => write!(f, "Closure(|{}|)", params.join(", ")),
            Value::Builtin(b) => write!(f, "Builtin({b:?})"),
            Value::Function => write!(f, "Function"),
            Value::Unit => write!(f, "Unit"),
            Value::Box(_) => write!(f, "<box>"),
        }
    }
}

/// Hand-written iterative destructor. A list built at runtime is a `Value::Cons` spine whose length
/// is bounded only by the step budget (millions of cells), so the compiler-generated recursive
/// `drop_in_place` would recurse once per cell and abort the process (SIGABRT) when that list is
/// dropped — e.g. the deep list a `run` leaves in the environment when `eval` returns. We unlink the
/// cons cells we uniquely own into an explicit worklist and drain it, using bounded stack.
impl Drop for Value {
    fn drop(&mut self) {
        let mut stack: Vec<Value> = Vec::new();
        take_owned_value_children(self, &mut stack);
        drain_values(stack);
    }
}

/// Take apart every value on `stack`, and whatever each one alone holds, without recursing.
fn drain_values(mut stack: Vec<Value>) {
    while let Some(mut v) = stack.pop() {
        take_owned_value_children(&mut v, &mut stack);
        // `v` is now a childless cell (or a leaf), so its re-entrant drop here is shallow.
    }
}

/// Move the head/tail cells of a `Cons` (or the inner value of a `Box`) that this owner UNIQUELY
/// holds into `stack`. Shared cells (`Rc` strong count > 1) stay alive via their other owners, so we
/// must not descend into them — `Rc::try_unwrap` only yields the inner `Value` when we were the last
/// owner. This is what keeps a `Box` holding a deep list from stack-overflowing on drop: the list
/// gets unlinked into the same iterative worklist a bare `Cons` spine would use. A `Closure`'s `env`
/// goes the same way, by `take_owned_frame_values`: a loop can chain closures through their
/// environments as long as it can build a list. Its `body` (`Arc<Core>`, torn down by `Core`'s own
/// iterative Drop) needs no special handling and drops normally after this returns.
fn take_owned_value_children(v: &mut Value, stack: &mut Vec<Value>) {
    match v {
        Value::Cons(h, t) => {
            for slot in [h, t] {
                let rc = std::mem::replace(slot, Rc::new(Value::Nil));
                if let Ok(inner) = Rc::try_unwrap(rc) {
                    stack.push(inner);
                }
            }
        }
        Value::Box(cell) => {
            let rc = std::mem::replace(cell, Rc::new(RefCell::new(Value::Nil)));
            if let Ok(inner) = Rc::try_unwrap(rc) {
                stack.push(inner.into_inner());
            }
        }
        Value::Closure { env, .. } => {
            if let Some(mut frame) = env.take()
                && let Some(frame) = Rc::get_mut(&mut frame)
            {
                take_owned_frame_values(frame, stack);
            }
        }
        _ => {}
    }
}

/// Iterative, as `Value`'s is: a frame's slot can hold a closure whose environment is another frame,
/// and a loop makes that chain as long as its step budget allows.
impl Drop for Frame {
    fn drop(&mut self) {
        let mut stack: Vec<Value> = Vec::new();
        take_owned_frame_values(self, &mut stack);
        drain_values(stack);
    }
}

/// Move onto `stack` the slot value of `frame`, and of each frame up its parent chain that nothing
/// else holds, unlinking those parents. A shared frame is left to its other owners, as
/// `take_owned_value_children` leaves a shared cell. What stays behind is a frame whose own drop is
/// shallow.
fn take_owned_frame_values(frame: &mut Frame, stack: &mut Vec<Value>) {
    take_slot_value(&frame.slot, stack);
    let mut next = frame.parent.take();
    while let Some(mut parent) = next {
        let Some(parent) = Rc::get_mut(&mut parent) else { break };
        take_slot_value(&parent.slot, stack);
        next = parent.parent.take();
    }
}

/// Take the value out of the slot of a frame that is going away, though the slot may have another
/// owner: a slot is read only through its one frame, and the evaluator's records of slots, which only
/// ever clear them, would otherwise keep the value until the run ends. `try_borrow_mut` because a
/// drop must not panic.
fn take_slot_value(slot: &RefCell<Value>, stack: &mut Vec<Value>) {
    if let Ok(mut value) = slot.try_borrow_mut()
        && matches!(*value, Value::Cons(..) | Value::Box(_) | Value::Closure { .. })
    {
        stack.push(std::mem::replace(&mut *value, Value::Unit));
    }
}

impl Value {
    /// Build a `Value` list from a slice of `Nat`s (a test helper).
    #[must_use]
    pub fn list_of_nats(ns: &[u64]) -> Value {
        let mut acc = Value::Nil;
        for &n in ns.iter().rev() {
            acc = Value::Cons(Rc::new(Value::Nat(n)), Rc::new(acc));
        }
        acc
    }

    /// Build a `Value` list from a slice of `Int`s (a test helper).
    #[must_use]
    pub fn list_of_ints(ns: &[i64]) -> Value {
        let mut acc = Value::Nil;
        for &n in ns.iter().rev() {
            acc = Value::Cons(Rc::new(Value::Int(n)), Rc::new(acc));
        }
        acc
    }

    /// This value as every backend can report it: a `Closure` or a `Builtin`, at the top or inside a
    /// list, becomes the opaque `Function`, and everything else is unchanged. The oracles compare a
    /// decoded result with the reference's through this, because a machine leg or a λ normal form can
    /// say that a value is a function and nothing more.
    ///
    /// ITERATIVE over the spine and recursive only into heads, for the reason `PartialEq` gives. It
    /// rebuilds every cell it walks, so a value whose heads share structure costs its LOGICAL size,
    /// the gap `PartialEq`'s doc describes; it is safe for the same reason, since only oracle and test
    /// code calls it, on small trusted programs.
    #[must_use]
    pub fn observable(&self) -> Value {
        let mut heads = Vec::new();
        let mut cur = self;
        while let Value::Cons(h, t) = cur {
            heads.push(h.observable());
            cur = t.as_ref();
        }
        let mut acc = match cur {
            Value::Closure { .. } | Value::Builtin(_) => Value::Function,
            other => other.clone(),
        };
        for h in heads.into_iter().rev() {
            acc = Value::Cons(Rc::new(h), Rc::new(acc));
        }
        acc
    }
}

/// The most LOGICAL value nodes `format_value_capped` will walk.
///
/// A totality guard on untrusted input, and it exists because the decode budget does not cover this
/// case. `MAX_DECODE_NODES` bounds how many DISTINCT nodes a decode builds; once the decoder
/// memoizes, distinct and logical diverge without limit — a 65-allocation value can have 2^64 logical
/// nodes. Printing is a tree walk, so printing pays the logical size. The decode budget does not
/// refuse such a value before the printer can see it, so this cap is the guard on the printing half.
///
/// DERIVED, not picked: a run under `tm::DEFAULT_CAPS` may build `5_000_000` heap cells. `fmt_into`
/// charges one unit to enter the outer value, one per spine step, and one per head entry (see that
/// function's doc for why the charge is split that way) — `2L + 1` for a flat `List<Nat>` of length
/// `L`, `10_000_001` at `L = 5_000_000`. This sits at `20_000_000`, just under 2x that, so no FLAT
/// output a correct program can produce is refused.
///
/// Shared output above the cap is a different story, and refusing it is the whole point, not an
/// accident of the arithmetic above: a correct, cap-respecting program using `Instr::Tail`-style
/// sharing (`tails` at `m` ~= 4,471, far under every run cap) is *supposed* to be refused here,
/// because its LOGICAL size, not its allocation count, is what this cap bounds.
///
/// `MAX_PRINT_NODES` is numerically equal to `MAX_DECODE_NODES` because the same run cap drives both
/// derivations, NOT because either is defined in terms of the other — they are independently
/// changeable and bound different quantities.
pub const MAX_PRINT_NODES: usize = 20_000_000;

/// The most containers one path from a value's root may pass through, counting the outermost: a chain of 511 `S`
/// around a `Z` is read and printed, and one of 512 is refused.
///
/// A container is a named value, a list or a tuple, and each costs one level. Walking along a spine
/// is iterative and adds no depth; descending into its elements or fields does.
pub const MAX_VALUE_DEPTH: usize = 512;

/// Whether a peeled result type proves the container depth bound without looking at the value.
/// A named value needs its declaration and tag, so that path cannot be decided by this walk.
pub(crate) fn type_bounds_value_depth(root: &Ty) -> bool {
    let mut todo = vec![(root, 0)];
    while let Some((ty, depth)) = todo.pop() {
        let children: &[Ty] = match ty {
            Ty::Named(..) => return false,
            Ty::List(elem) => std::slice::from_ref(elem.as_ref()),
            Ty::Tuple(parts) => parts,
            Ty::String => &[],
            _ => continue,
        };
        if depth >= MAX_VALUE_DEPTH {
            return false;
        }
        todo.extend(children.iter().map(|child| (child, depth + 1)));
    }
    true
}

/// Canonical text shared by all backends. `ty` distinguishes values with the same representation,
/// such as a string and a list, or a variant and the pair that stores it. A shape that does not
/// fit `ty` prints untyped. Function values are always opaque (`<fn>`).
/// Returns `None` for a value past `budget` or nested past `MAX_VALUE_DEPTH`, or one whose named types nest too deep
/// or cost too much to expand.
#[must_use]
pub fn format_value_capped(v: &Value, ty: &Ty, budget: usize) -> Option<String> {
    format_value_spelled(v, ty, budget, &Spelling::REDEXTAPE)
}

/// The parts of a value's print that differ between source languages. Tuples keep their parentheses.
pub(crate) struct Spelling {
    pub list: [char; 2],
    pub list_separator: &'static str,
    pub function: &'static str,
    /// How a record prints.
    pub record: RecordStyle,
    /// A variant's fields as ML applies a constructor, `Square 3` and `Rect (2, 5)`, in this spelling;
    /// otherwise `Square(3)`.
    pub applied: bool,
    /// NUL in a character or string: `\0`, or rxML's `\u{0}`, as it has no `\0`.
    pub nul: &'static str,
}

impl Spelling {
    pub const REDEXTAPE: Spelling = Spelling {
        list: ['[', ']'],
        list_separator: ", ",
        function: "<fn>",
        record: RecordStyle::Named,
        applied: false,
        nul: "\\0",
    };
    pub const C: Spelling = Spelling { list: ['{', '}'], record: RecordStyle::Designated, ..Self::REDEXTAPE };
}

/// How a record prints, in a source language's spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordStyle {
    /// `P { x: 3, y: 8 }`, its fields in redextape's spelling.
    Named,
    /// A record of a type without parameters as C initializes one, `{.x = 3, .y = 8}`, its fields in this
    /// spelling; any other as `Named`.
    Designated,
    /// As OCaml writes one, `{ x = 3; y = 8 }`, with no type name and its fields in this spelling.
    Brace,
}

/// `format_value_capped` with the source language's spelling.
pub(crate) fn format_value_spelled(v: &Value, ty: &Ty, budget: usize, spelling: &Spelling) -> Option<String> {
    let mut out = String::new();
    let mut left = budget;
    let (root, defs) = crate::ty::peel(ty);
    let mut unfold = Unfolder::new(defs);
    fmt_into(v, Some(root), &mut out, &mut left, &mut unfold, 0, spelling).then_some(out)
}

/// A list spine is walked iteratively to keep long spines off the stack. Charge each spine step
/// because it bypasses the entry charge: `L` steps plus `L` element entries and one outer entry.
/// Tuples and named values charge for their cells the same way, including a variant's tag.
/// `depth` counts the containers around `v`. Callers discard `out` on a budget refusal.
fn fmt_into(
    v: &Value,
    ty: Option<&Ty>,
    out: &mut String,
    budget: &mut usize,
    unfold: &mut Unfolder<'_>,
    depth: usize,
    spelling: &Spelling,
) -> bool {
    if depth >= MAX_VALUE_DEPTH
        && (matches!(v, Value::Cons(..)) || matches!(ty, Some(Ty::List(_) | Ty::String | Ty::Tuple(_) | Ty::Named(..))))
    {
        return false;
    }
    let Some(next) = budget.checked_sub(1) else { return false };
    *budget = next;
    if let Some(named @ Ty::Named(name, _)) = ty
        && let Some(fits) = fmt_named(v, named, name, out, budget, unfold, depth, spelling)
    {
        return fits;
    }
    match (v, ty) {
        (Value::Nat(n), Some(Ty::Char)) => {
            out.push('\'');
            write_code_with(out, *n, '\'', spelling.nul);
            out.push('\'');
            return true;
        }
        (Value::Nil | Value::Cons(..), Some(Ty::String)) => {
            // The entry charge is spent; the string's own walk charges what a list of its length does, so
            // `MAX_PRINT_NODES` holds for it. A head that is not a number is a shape `String` does not fit,
            // so the walk is undone and the value printed untyped, with the budget as it stood.
            let (mark, left) = (out.len(), *budget);
            if let Some(fits) = fmt_string(v, out, budget, spelling.nul) {
                return fits;
            }
            out.truncate(mark);
            *budget = left;
        }
        _ => {}
    }
    // How a cons spine prints here, and the type each head is printed at, by position. A `Ty::Tuple` of
    // `n` parts prints a list of exactly `n` cells as `(a, b)`, each part at its type; a shape the type
    // does not fit prints untyped from there down.
    let [left, right] = spelling.list;
    let (open, close, heads) = match ty {
        Some(Ty::Tuple(parts)) if spine_len(v, parts.len() + 1) == Some(parts.len()) => ('(', ')', Heads::Parts(parts)),
        Some(Ty::List(elem)) => (left, right, Heads::Each(elem)),
        _ => (left, right, Heads::Untyped),
    };
    match v {
        Value::Nat(n) => out.push_str(&n.to_string()),
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Unit => out.push_str("()"),
        Value::Nil => out.extend(spelling.list),
        Value::Cons(_, _) => {
            out.push(open);
            let mut cur: &Value = v;
            let mut i = 0;
            while let Value::Cons(h, t) = cur {
                // The spine-step charge: see this function's doc for why the entry charge above
                // does not already cover it.
                let Some(next) = budget.checked_sub(1) else { return false };
                *budget = next;
                if i > 0 {
                    out.push_str(if open == '(' { ", " } else { spelling.list_separator });
                }
                let head_ty = match heads {
                    Heads::Parts(parts) => parts.get(i),
                    Heads::Each(elem) => Some(elem),
                    Heads::Untyped => None,
                };
                if !fmt_into(h, head_ty, out, budget, unfold, depth + 1, spelling) {
                    return false;
                }
                i += 1;
                cur = t.as_ref();
            }
            out.push(close);
        }
        Value::Closure { .. } | Value::Builtin(_) | Value::Function => out.push_str(spelling.function),
        Value::Box(_) => out.push_str("<non-value>"),
    }
    true
}

/// A value of the named type `ty` as its variant or record, `Some(false)` past any limit `format_value_capped` names.
/// `None` when the value does not fit the definition (no definition, a tag with no variant, a field count
/// other than the variant's), so the caller prints it untyped, nothing written and nothing more charged.
#[expect(clippy::too_many_arguments, reason = "the walk's state, as `fmt_into` takes it")]
fn fmt_named(
    v: &Value,
    ty: &Ty,
    name: &str,
    out: &mut String,
    budget: &mut usize,
    unfold: &mut Unfolder<'_>,
    depth: usize,
    spelling: &Spelling,
) -> Option<bool> {
    let unfolded = match unfold.unfold(ty, || {
        let Value::Cons(tag, _) = v else { return None };
        let Value::Nat(tag) = tag.as_ref() else { return None };
        usize::try_from(*tag).ok()
    }) {
        Ok(layout) => layout,
        Err(UnfoldError::Mismatch) => return None,
        Err(UnfoldError::Limit) => return Some(false),
    };
    let (label, record) = match unfolded.layout {
        NamedLayout::Variant(variant) => (variant, None),
        NamedLayout::Record(fields) => (name, Some(fields)),
    };
    let Ty::Tuple(parts) = &unfolded.cells else { return None };
    if spine_len(v, parts.len() + 1) != Some(parts.len()) {
        return None;
    }
    let skip = usize::from(record.is_none()); // a sum's tag cell, charged and not printed
    // C declares records without parameters; one with them came from another language and keeps its form.
    let designated = spelling.record == RecordStyle::Designated
        && record.is_some()
        && matches!(ty, Ty::Named(_, args) if args.is_empty());
    let brace = spelling.record == RecordStyle::Brace && record.is_some();
    let applied = spelling.applied && record.is_none();
    let fields_spelling = if designated || brace || applied { spelling } else { &Spelling::REDEXTAPE };
    let single = applied && parts.len() == skip + 1;
    if !designated && !brace {
        out.push_str(label);
    }
    let mut cur = v;
    let mut i = 0;
    while let Value::Cons(h, t) = cur {
        let Some(next) = budget.checked_sub(1) else { return Some(false) };
        *budget = next;
        if i < skip {
            // The tag's entry charge, as a field's is charged by its own `fmt_into`.
            let Some(next) = budget.checked_sub(1) else { return Some(false) };
            *budget = next;
        } else {
            let field = i - skip;
            match (record, field) {
                (Some(_), 0) if designated => out.push_str("{."),
                (Some(_), _) if designated => out.push_str(", ."),
                (Some(_), 0) if brace => out.push_str("{ "),
                (Some(_), _) if brace => out.push_str("; "),
                (Some(_), 0) => out.push_str(" { "),
                (None, 0) if single => out.push(' '),
                (None, 0) if applied => out.push_str(" ("),
                (None, 0) => out.push('('),
                _ => out.push_str(", "),
            }
            if let Some(names) = record {
                out.push_str(&names[field].0);
                out.push_str(if designated || brace { " = " } else { ": " });
            }
            let start = out.len();
            if !fmt_into(h, parts.get(i), out, budget, unfold, depth + 1, fields_spelling) {
                return Some(false);
            }
            // A lone field that is an application or a negative number stays one argument only in
            // parentheses: `Some (Some 3)`, `Some (-1)`.
            let text = &out[start..];
            if single
                && (text.starts_with('-') || (text.starts_with(|c: char| c.is_ascii_uppercase()) && text.contains(' ')))
            {
                out.insert(start, '(');
                out.push(')');
            }
        }
        i += 1;
        cur = t.as_ref();
    }
    match record {
        Some(_) if designated && !parts.is_empty() => out.push('}'),
        Some(_) if designated => out.push_str("{}"),
        Some(_) if !parts.is_empty() => out.push_str(" }"),
        Some(_) => out.push_str(" {}"),
        None if parts.len() > skip && !single => out.push(')'),
        _ => {}
    }
    Some(true)
}

/// The quoted form of a `String`, a list whose every head is a code point. `Some(false)` when `budget`
/// runs out, charged as `fmt_into` charges a list: once per spine step and once per head. `None` when a
/// head is not a number (or the spine ends in something other than `Nil`), so the caller prints it
/// untyped.
fn fmt_string(v: &Value, out: &mut String, budget: &mut usize, nul: &str) -> Option<bool> {
    out.push('"');
    let mut cur = v;
    while let Value::Cons(h, t) = cur {
        let Value::Nat(code) = h.as_ref() else { return None };
        let Some(next) = budget.checked_sub(2) else { return Some(false) };
        *budget = next;
        write_code_with(out, *code, '"', nul);
        cur = t.as_ref();
    }
    if !matches!(cur, Value::Nil) {
        return None;
    }
    out.push('"');
    Some(true)
}

/// The types a spine's heads print at: a tuple's parts in order, a list's one element type, or none.
#[derive(Clone, Copy)]
enum Heads<'a> {
    Parts(&'a [Ty]),
    Each(&'a Ty),
    Untyped,
}

/// How many cells `v`'s spine has before nil, or `None` when it is not a proper list or has `limit`
/// cells or more. Stops at `limit`, so a tuple's check costs its width, never the list's length.
fn spine_len(v: &Value, limit: usize) -> Option<usize> {
    let mut cur = v;
    let mut n = 0;
    while n < limit {
        match cur {
            Value::Nil => return Some(n),
            Value::Cons(_, t) => {
                n += 1;
                cur = t.as_ref();
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_value_capped_canonical_forms() {
        assert_eq!(format_value_capped(&Value::Nat(5050), &Ty::Var(0), usize::MAX).unwrap(), "5050");
        assert_eq!(format_value_capped(&Value::Bool(true), &Ty::Var(0), usize::MAX).unwrap(), "true");
        assert_eq!(format_value_capped(&Value::Bool(false), &Ty::Var(0), usize::MAX).unwrap(), "false");
        assert_eq!(format_value_capped(&Value::Nil, &Ty::Var(0), usize::MAX).unwrap(), "[]");
        assert_eq!(
            format_value_capped(&Value::list_of_nats(&[1, 2, 3]), &Ty::Var(0), usize::MAX).unwrap(),
            "[1, 2, 3]"
        );
        assert_eq!(format_value_capped(&Value::Unit, &Ty::Var(0), usize::MAX).unwrap(), "()");
        // Nested lists: [[1], [2, 3]] — each element is itself rendered via the same recursive
        // walk, not just a flat top-level list of Nats.
        let inner1 = Value::list_of_nats(&[1]);
        let inner2 = Value::list_of_nats(&[2, 3]);
        let nested = Value::Cons(Rc::new(inner1), Rc::new(Value::Cons(Rc::new(inner2), Rc::new(Value::Nil))));
        assert_eq!(format_value_capped(&nested, &Ty::Var(0), usize::MAX).unwrap(), "[[1], [2, 3]]");
    }

    /// A cons list of `vs`.
    fn cells(vs: Vec<Value>) -> Value {
        vs.into_iter().rev().fold(Value::Nil, |t, h| Value::Cons(Rc::new(h), Rc::new(t)))
    }

    fn typed_as(v: &Value, ty: &str) -> String {
        let ty = crate::ty::parse_ty(ty).unwrap_or_else(|| panic!("{ty} parses"));
        format_value_capped(v, &ty, MAX_PRINT_NODES).expect("within budget")
    }

    #[test]
    fn a_value_typed_as_a_tuple_prints_each_part_at_its_type() {
        let pair = cells(vec![Value::Nat(1), Value::Bool(true)]);
        assert_eq!(typed_as(&pair, "(Nat, Bool)"), "(1, true)");
        assert_eq!(
            format_value_capped(&pair, &Ty::Var(0), usize::MAX).unwrap(),
            "[1, true]",
            "untyped, it is the list it is stored as"
        );
        let in_list = cells(vec![Value::list_of_nats(&[1, 2])]);
        assert_eq!(typed_as(&in_list, "List<(Nat, Nat)>"), "[(1, 2)]");
        let nested = cells(vec![Value::Nat(1), Value::list_of_nats(&[2, 3])]);
        assert_eq!(typed_as(&nested, "(Nat, (Nat, Nat))"), "(1, (2, 3))");
        assert_eq!(typed_as(&nested, "(Nat, List<Nat>)"), "(1, [2, 3])", "each part by its own type");
        let lists = cells(vec![Value::list_of_nats(&[1, 2]), cells(vec![Value::list_of_nats(&[3, 4])])]);
        assert_eq!(typed_as(&lists, "(List<Nat>, List<(Nat, Nat)>)"), "([1, 2], [(3, 4)])");
        let with_fn = cells(vec![Value::Function, Value::Nat(2)]);
        assert_eq!(typed_as(&with_fn, "((Nat) -> Nat, Nat)"), "(<fn>, 2)");
    }

    /// The type is a claim about the value: where the shape does not fit it, the value prints as what
    /// is there, untyped from that point down, rather than failing or being cut to fit.
    #[test]
    fn a_shape_a_tuple_type_does_not_fit_prints_untyped() {
        let triple = Value::list_of_nats(&[1, 2, 3]);
        assert_eq!(typed_as(&triple, "(Nat, Nat)"), "[1, 2, 3]");
        assert_eq!(typed_as(&Value::list_of_nats(&[1]), "(Nat, Nat)"), "[1]");
        assert_eq!(typed_as(&Value::Nil, "(Nat, Nat)"), "[]");
        assert_eq!(typed_as(&Value::Nat(4), "(Nat, Nat)"), "4");
        // Only the part that does not fit loses its type; the tuple around it keeps its own.
        let outer = cells(vec![triple.clone(), Value::list_of_nats(&[5, 6])]);
        assert_eq!(typed_as(&outer, "((Nat, Nat), (Nat, Nat))"), "([1, 2, 3], (5, 6))");
        // A tuple costs the budget what a list of its length costs.
        let ty = crate::ty::parse_ty("(Nat, Nat, Nat)").unwrap();
        let list_ty = crate::ty::parse_ty("List<Nat>").unwrap();
        for budget in 0..10 {
            assert_eq!(
                format_value_capped(&triple, &ty, budget).is_some(),
                format_value_capped(&triple, &list_ty, budget).is_some(),
                "budget {budget}"
            );
        }
        assert!(format_value_capped(&triple, &ty, 7).is_some() && format_value_capped(&triple, &ty, 6).is_none());
    }

    /// `PartialEq`/`Debug` depth tests, companions to the `Drop` impl's own doc comment above: "a list
    /// built at runtime is a `Value::Cons` spine whose length is bounded only by the step budget
    /// (millions of cells)". `Drop` is hand-written iteratively because of that premise, and `PartialEq`
    /// and `Debug`, which share it, walk the spine iteratively too. Same technique as `Drop`'s tests and
    /// `lambda::decode::decode_lambda_ty_is_iterative_over_the_list_spine`: an explicit small-stack
    /// thread that a recursive impl cannot survive at this length.
    #[test]
    fn equal_long_lists_compare_equal_on_a_small_stack() {
        let ns: Vec<u64> = (0..5_000).collect();
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let a = Value::list_of_nats(&ns);
                let b = Value::list_of_nats(&ns);
                assert_eq!(a, b);
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("comparing two long equal lists must not overflow its stack");
    }

    /// The one difference sits in the LAST cell, so the walk cannot short-circuit early and pass by
    /// accident — reaching a correct `false` here requires walking the full 5,000-cell spine.
    #[test]
    fn long_lists_differing_only_in_the_last_cell_compare_unequal_on_a_small_stack() {
        let mut ns: Vec<u64> = (0..5_000).collect();
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let a = Value::list_of_nats(&ns);
                *ns.last_mut().expect("non-empty") += 1;
                let b = Value::list_of_nats(&ns);
                assert_ne!(a, b);
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("comparing two long lists differing only in the last cell must not overflow its stack");
    }

    /// A prefix versus a longer list — the `Cons`-vs-`Nil` transition the catch-all arm handles, and
    /// the case that makes the cross-backend oracle catch a backend returning a SHORTER list wherever
    /// the comparison is `Value`-to-`Value`. Ordinary size: this pins the transition itself, not depth.
    #[test]
    fn lists_of_different_lengths_compare_unequal() {
        assert_ne!(Value::list_of_nats(&[1, 2]), Value::list_of_nats(&[1, 2, 3]));
    }

    /// `expected` is built by an INDEPENDENT non-recursive loop (not by calling `Debug` on a shorter
    /// list and trusting recursion), so this doesn't just re-exercise the impl under test against
    /// itself.
    #[test]
    fn debug_format_of_a_long_list_does_not_overflow_a_small_stack() {
        let ns: Vec<u64> = (0..5_000).collect();
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let v = Value::list_of_nats(&ns);
                let s = format!("{v:?}");
                let mut expected = String::from("Nil");
                for i in (0..5_000u64).rev() {
                    expected = format!("Cons(Nat({i}), {expected})");
                }
                assert_eq!(s, expected);
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("Debug-formatting a long list must not overflow its stack");
    }

    /// Pin: the exact `Debug` text of an ordinary short list, where stack depth is not in question.
    #[test]
    fn debug_format_of_a_short_list_is_exact() {
        let v = Value::list_of_nats(&[1, 2, 3]);
        assert_eq!(format!("{v:?}"), "Cons(Nat(1), Cons(Nat(2), Cons(Nat(3), Nil)))");
    }

    /// Every test above uses a flat `List<Nat>`, so the "recurses only into HEADS" claim in both
    /// impls' doc comments — that a head's own recursion is bounded by the value's TYPE depth, not its
    /// length — is never exercised. This pins it for `PartialEq` over a `List<List<Nat>>`: two
    /// independently-built nested lists compare equal, and a difference nested inside a HEAD (not the
    /// spine) is still caught. Ordinary size — this is testing correctness of the recursive path, not
    /// stack survival, so no small-stack thread.
    #[test]
    fn nested_lists_compare_by_structural_equality_of_their_heads() {
        let a = Value::Cons(
            Rc::new(Value::list_of_nats(&[1, 2])),
            Rc::new(Value::Cons(Rc::new(Value::list_of_nats(&[3])), Rc::new(Value::Nil))),
        );
        let b = Value::Cons(
            Rc::new(Value::list_of_nats(&[1, 2])),
            Rc::new(Value::Cons(Rc::new(Value::list_of_nats(&[3])), Rc::new(Value::Nil))),
        );
        assert_eq!(a, b);
        let c = Value::Cons(
            Rc::new(Value::list_of_nats(&[1, 9])),
            Rc::new(Value::Cons(Rc::new(Value::list_of_nats(&[3])), Rc::new(Value::Nil))),
        );
        assert_ne!(a, c);
    }

    /// Same claim, pinned for `Debug`: a `List<List<Nat>>` head recurses into `Debug` text (bounded by
    /// TYPE depth) while the outer spine walk stays iterative. Exact string, as the flat pin above.
    #[test]
    fn debug_format_of_a_list_of_lists_is_exact() {
        let v = Value::Cons(
            Rc::new(Value::list_of_nats(&[1, 2])),
            Rc::new(Value::Cons(Rc::new(Value::list_of_nats(&[3])), Rc::new(Value::Nil))),
        );
        assert_eq!(format!("{v:?}"), "Cons(Cons(Nat(1), Cons(Nat(2), Nil)), Cons(Cons(Nat(3), Nil), Nil))");
    }

    /// A value can be SMALL in memory and astronomically large printed, because `Value::Cons` holds
    /// `Rc`s and a decoded value is a DAG. 64 levels of self-sharing is 65 allocations and 2^64
    /// logical nodes — the shape a `.tm` file can hand the CLI, since the decoder memoizes.
    ///
    /// The uncapped walk (`budget = usize::MAX`) walks it as a tree and would not return in any useful time;
    /// `format_value_capped` must refuse. The test asserts the refusal, and never walks this value uncapped.
    #[test]
    fn a_shared_dag_is_small_in_memory_and_refused_by_the_capped_printer() {
        let mut v = Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil));
        for _ in 0..64 {
            let shared = Rc::new(v);
            v = Value::Cons(Rc::clone(&shared), Rc::new(Value::Cons(shared, Rc::new(Value::Nil))));
        }
        assert_eq!(format_value_capped(&v, &Ty::Var(0), MAX_PRINT_NODES), None);
    }

    /// The cap does not refuse anything a correct program can produce. The derivation in
    /// `MAX_PRINT_NODES`'s doc says a flat `List<Nat>` at the heap cap costs `2L + 1` logical nodes;
    /// this pins the equation at a small `L` so a constant offset cannot pass.
    #[test]
    fn the_capped_printer_agrees_with_the_uncapped_one_below_the_cap() {
        for l in [0_u64, 1, 3, 50] {
            let ns: Vec<u64> = (1..=l).collect();
            let v = Value::list_of_nats(&ns);
            let ty = Ty::List(Box::new(Ty::Nat));
            assert_eq!(format_value_capped(&v, &ty, MAX_PRINT_NODES), format_value_capped(&v, &ty, usize::MAX));
            // `2L + 1` logical nodes: L `Nat`s, L `Cons`es, one `Nil`. One unit short must refuse.
            let exact = 2 * l as usize + 1;
            assert!(format_value_capped(&v, &ty, exact).is_some(), "L={l} must fit in exactly 2L+1");
            assert_eq!(format_value_capped(&v, &ty, exact - 1), None, "L={l} must refuse at 2L");
        }
    }

    /// A closure, a builtin and the opaque `Function` all print `<fn>`, so every backend prints a
    /// function-typed result alike; a box keeps `<non-value>`, since no program's result is one.
    #[test]
    fn a_function_prints_fn_and_a_box_prints_non_value() {
        let closure = crate::run("|x| x + 1").expect("evaluates");
        assert!(matches!(closure, Value::Closure { .. }), "{closure:?}");
        let builtin = crate::run("head").expect("evaluates");
        assert!(matches!(builtin, Value::Builtin(Builtin::Head)), "{builtin:?}");
        for v in [&closure, &builtin, &Value::Function] {
            assert_eq!(format_value_capped(v, &Ty::Var(0), usize::MAX).unwrap(), "<fn>", "{v:?}");
            let ty = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
            assert_eq!(format_value_capped(v, &ty, MAX_PRINT_NODES).as_deref(), Some("<fn>"), "{v:?}");
        }
        let list = Value::Cons(Rc::new(closure), Rc::new(Value::Cons(Rc::new(Value::Function), Rc::new(Value::Nil))));
        assert_eq!(format_value_capped(&list, &Ty::Var(0), usize::MAX).unwrap(), "[<fn>, <fn>]");
        let boxed = Value::Box(Rc::new(RefCell::new(Value::Nat(1))));
        assert_eq!(format_value_capped(&boxed, &Ty::Var(0), usize::MAX).unwrap(), "<non-value>");
    }

    /// `observable` is what the oracles compare: a closure or builtin becomes `Function` at any depth
    /// of a list, which then equals another leg's `Function`, while the raw closure equals nothing.
    #[test]
    fn observable_turns_every_function_into_the_opaque_function() {
        let closure = crate::run("|x| x + 1").expect("evaluates");
        assert_ne!(closure, Value::Function, "a raw closure is not the opaque function");
        assert_eq!(closure.observable(), Value::Function);
        assert_eq!(crate::run("cons").expect("evaluates").observable(), Value::Function);
        let nested = crate::run("[[|x| x], [], [|y| y + 1, |z| z]]").expect("evaluates");
        let list =
            |items: Vec<Value>| items.into_iter().rev().fold(Value::Nil, |t, h| Value::Cons(Rc::new(h), Rc::new(t)));
        let want = list(vec![list(vec![Value::Function]), Value::Nil, list(vec![Value::Function, Value::Function])]);
        assert_eq!(nested.observable(), want);
        assert_eq!(
            format_value_capped(&nested.observable(), &Ty::Var(0), usize::MAX).unwrap(),
            "[[<fn>], [], [<fn>, <fn>]]"
        );
        for plain in ["[1, 2]", "true", "7", "[]"] {
            let v = crate::run(plain).expect("evaluates");
            assert_eq!(v.observable(), v, "{plain} holds no function and must be unchanged");
        }
    }

    /// Iterative over the spine, like `PartialEq` and `Debug`: a long list of closures must not need a
    /// stack frame per cell.
    #[test]
    fn observable_of_a_long_list_does_not_overflow_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let closure = crate::run("|x| x").expect("evaluates");
                let mut v = Value::Nil;
                for _ in 0..5_000 {
                    v = Value::Cons(Rc::new(closure.clone()), Rc::new(v));
                }
                let seen = v.observable();
                let mut cur = &seen;
                let mut n = 0;
                while let Value::Cons(h, t) = cur {
                    assert_eq!(**h, Value::Function);
                    n += 1;
                    cur = t.as_ref();
                }
                assert_eq!(n, 5_000);
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("`observable` on a long list must not overflow its stack");
    }

    /// A closure holding `inner` in its environment, under `parent`: one link of the chain a loop
    /// builds with `f = wrap(f)`.
    fn closure_over(inner: Value, parent: Env) -> Value {
        let frame = Frame { name: "g".into(), slot: Rc::new(RefCell::new(inner)), parent };
        Value::Closure {
            params: vec!["x".to_string()].into(),
            body: Arc::new(Core::Unit(0)),
            env: Some(Rc::new(frame)),
        }
    }

    /// A program can chain closures through their environments as far as it can grow a list, so the
    /// chain is dropped link by link, whether the next closure sits in the slot itself, in a list or a
    /// box there, or in a frame further up. A long chain of frames goes the same way.
    #[test]
    fn a_long_chain_of_closures_drops_on_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let (mut direct, mut listed, mut boxed) = (Value::Unit, Value::Nil, Value::Unit);
                let (mut outer, mut above) = (Value::Unit, None);
                for _ in 0..100_000 {
                    direct = closure_over(direct, None);
                    listed = closure_over(Value::Cons(Rc::new(listed), Rc::new(Value::Nil)), None);
                    boxed = closure_over(Value::Box(Rc::new(RefCell::new(boxed))), None);
                    let slot = Rc::new(RefCell::new(outer));
                    outer = closure_over(Value::Nat(1), Some(Rc::new(Frame { name: "g".into(), slot, parent: None })));
                    let slot = Rc::new(RefCell::new(Value::Nat(1)));
                    above = Some(Rc::new(Frame { name: "f".into(), slot, parent: above }));
                }
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("dropping a long chain of closures must not overflow its stack");
    }

    /// Only what a dropped closure alone holds is taken apart: an environment another closure shares
    /// keeps its values.
    #[test]
    fn dropping_a_closure_leaves_a_shared_environment_whole() {
        let outer = closure_over(Value::list_of_nats(&[1, 2]), None);
        let Value::Closure { env, .. } = &outer else { panic!("a closure") };
        let (kept, dropped) = (closure_over(Value::list_of_nats(&[3]), env.clone()), outer.clone());
        drop((outer, dropped));
        let Value::Closure { env: Some(frame), .. } = &kept else { panic!("a closure") };
        assert_eq!(*frame.slot.borrow(), Value::list_of_nats(&[3]));
        let parent = frame.parent.as_ref().expect("the shared frame");
        assert_eq!(*parent.slot.borrow(), Value::list_of_nats(&[1, 2]));
    }

    fn typed(v: &Value, ty: &Ty) -> String {
        format_value_capped(v, ty, MAX_PRINT_NODES).expect("fits the cap")
    }

    fn string_of(codes: &[u64]) -> Value {
        Value::list_of_nats(codes)
    }

    /// The type is what turns a number into a character and a list of them into a string; the value
    /// alone prints as it always did.
    #[test]
    fn a_char_and_a_string_print_as_their_literals() {
        let hi = string_of(&[104, 105]);
        assert_eq!(typed(&Value::Nat(97), &Ty::Char), "'a'");
        assert_eq!(typed(&hi, &Ty::String), "\"hi\"");
        assert_eq!(typed(&Value::Nil, &Ty::String), "\"\"");
        assert_eq!(typed(&hi, &Ty::List(Box::new(Ty::Char))), "['h', 'i']");
        let list =
            Value::Cons(Rc::new(string_of(&[97])), Rc::new(Value::Cons(Rc::new(Value::Nil), Rc::new(Value::Nil))));
        assert_eq!(typed(&list, &Ty::List(Box::new(Ty::String))), "[\"a\", \"\"]");
        assert_eq!(
            format_value_capped(&hi, &Ty::Var(0), usize::MAX).unwrap(),
            "[104, 105]",
            "untyped, a string is the list it is"
        );
        assert_eq!(typed(&Value::Nat(97), &Ty::Nat), "97");
    }

    /// Every named escape, each quote inside the other literal and its own, and the codes written as
    /// `\u{…}`: `U+007F`, characters that hide or reorder text (a bidi override, a zero-width space, a line
    /// separator), a value past `U+10FFFF` and a surrogate, which `char(n)` can build. A combining mark and a
    /// non-breaking space are written as themselves.
    #[test]
    fn each_escape_prints_as_the_lexer_reads_it() {
        let cases: &[(u64, &str, &str)] = &[
            (u64::from('\n'), r"'\n'", r#""\n""#),
            (u64::from('\t'), r"'\t'", r#""\t""#),
            (u64::from('\r'), r"'\r'", r#""\r""#),
            (0, r"'\0'", r#""\0""#),
            (u64::from('\\'), r"'\\'", r#""\\""#),
            (u64::from('\''), r"'\''", r#""'""#),
            (u64::from('"'), r#"'"'"#, r#""\"""#),
            (0x7f, r"'\u{7f}'", r#""\u{7f}""#),
            (0x9f, r"'\u{9f}'", r#""\u{9f}""#),
            (0x1b, r"'\u{1b}'", r#""\u{1b}""#),
            (0xe9, "'é'", "\"é\""),
            (0x202e, r"'\u{202e}'", r#""\u{202e}""#),
            (0x200b, r"'\u{200b}'", r#""\u{200b}""#),
            (0x2028, r"'\u{2028}'", r#""\u{2028}""#),
            (0x301, "'\u{301}'", "\"\u{301}\""),
            (0xa0, "'\u{a0}'", "\"\u{a0}\""),
            (0x11_0000, r"'\u{110000}'", r#""\u{110000}""#),
            (0xd800, r"'\u{d800}'", r#""\u{d800}""#),
        ];
        for &(code, as_char, as_string) in cases {
            assert_eq!(typed(&Value::Nat(code), &Ty::Char), as_char, "code {code:#x}");
            assert_eq!(typed(&string_of(&[code]), &Ty::String), as_string, "code {code:#x}");
        }
    }

    /// A string costs what a list of its length costs, `2L + 1`, so `MAX_PRINT_NODES`'s derivation
    /// holds for it too.
    #[test]
    fn a_string_fits_in_2l_plus_1_and_is_refused_at_2l() {
        for l in [0_u64, 1, 3, 50] {
            let v = string_of(&vec![u64::from('x'); l as usize]);
            let exact = 2 * l as usize + 1;
            let want = format!("\"{}\"", "x".repeat(l as usize));
            assert_eq!(format_value_capped(&v, &Ty::String, exact).as_deref(), Some(want.as_str()), "L={l}");
            assert_eq!(format_value_capped(&v, &Ty::String, exact - 1), None, "L={l} must refuse at 2L");
        }
    }

    /// A value the type does not fit prints untyped rather than as a wrong literal: a `String` whose
    /// heads are not numbers, a `Char` that is a list.
    #[test]
    fn a_shape_the_type_does_not_fit_prints_untyped() {
        let nested = Value::Cons(Rc::new(string_of(&[1])), Rc::new(Value::Nil));
        assert_eq!(typed(&nested, &Ty::String), "[[1]]");
        assert_eq!(typed(&string_of(&[1]), &Ty::Char), "[1]");
        assert_eq!(typed(&Value::Nat(5), &Ty::String), "5");
    }

    /// `char(55296)` builds a surrogate, which no literal can hold; the rxm machine runs it like any
    /// number, and the printer writes it as an escape rather than failing.
    #[test]
    fn a_surrogate_from_an_rxm_run_prints_as_an_escape() {
        let src = "char(55296)";
        let prog = crate::parser::parse(src).0.expect("parses");
        let ty = crate::typeck::result_type(&prog).expect("typechecks");
        assert_eq!(ty, Ty::Char);
        let program = crate::tm::lower_program(&crate::desugar::desugar(&prog)).expect("lowers");
        let crate::tm::RxmRun::Ran(outcome) = crate::tm::run_rxm(&program, crate::tm::DEFAULT_CAPS) else {
            panic!("rxm did not run {src}")
        };
        let v = crate::tm::decode_rxm_ty_opaque(&outcome, &ty).expect("decodes");
        assert_eq!(typed(&v, &ty), r"'\u{d800}'");
    }

    /// A list value of `parts`, the shape every named value is.
    fn list_of(parts: Vec<Value>) -> Value {
        parts.into_iter().rev().fold(Value::Nil, |tail, head| Value::Cons(Rc::new(head), Rc::new(tail)))
    }

    /// A sum's value: its tag, then its fields, `$cons(tag, fields)`.
    fn variant(tag: u64, fields: Vec<Value>) -> Value {
        list_of(std::iter::once(Value::Nat(tag)).chain(fields).collect())
    }

    fn print(v: &Value, ty: &Ty) -> Option<String> {
        format_value_capped(v, ty, 10_000)
    }

    #[test]
    fn a_named_value_prints_as_its_variant_or_record() {
        let tree = crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"]);
        let leaf = || variant(0, vec![]);
        let node = |l, n, r| variant(1, vec![l, Value::Nat(n), r]);
        assert_eq!(print(&leaf(), &tree).as_deref(), Some("Leaf"));
        let built = node(node(node(leaf(), 1, leaf()), 2, leaf()), 3, leaf());
        assert_eq!(print(&built, &tree).as_deref(), Some("Node(Node(Node(Leaf, 1, Leaf), 2, Leaf), 3, Leaf)"));

        let option = |arg: &str| crate::ty::declared(&format!("Option<{arg}>"), &["enum Option<T> { None, Some(T) }"]);
        assert_eq!(print(&variant(1, vec![Value::Nat(3)]), &option("Nat")).as_deref(), Some("Some(3)"));
        assert_eq!(print(&variant(1, vec![Value::Bool(true)]), &option("Bool")).as_deref(), Some("Some(true)"));
        assert_eq!(print(&variant(0, vec![]), &option("Nat")).as_deref(), Some("None"));
        let list = crate::ty::declared("List<Option<Char>>", &["enum Option<T> { None, Some(T) }"]);
        let v = list_of(vec![variant(1, vec![Value::Nat(u64::from('a'))]), variant(0, vec![])]);
        assert_eq!(print(&v, &list).as_deref(), Some("[Some('a'), None]"));

        let p = crate::ty::declared("P<Nat>", &["struct P<T> { x: Nat, y: T }"]);
        assert_eq!(print(&list_of(vec![Value::Nat(1), Value::Nat(2)]), &p).as_deref(), Some("P { x: 1, y: 2 }"));
        let f = crate::ty::declared("Op", &["enum Op { Inc((Nat) -> Nat) }"]);
        assert_eq!(print(&variant(0, vec![Value::Function]), &f).as_deref(), Some("Inc(<fn>)"));

        // Each field prints at its own type, a parameter at its argument: a String field is its quoted text, and
        // the field after it is not read at the first one's type.
        let hi = || list_of(vec![Value::Nat(u64::from('h')), Value::Nat(u64::from('i'))]);
        assert_eq!(print(&variant(1, vec![hi()]), &option("String")).as_deref(), Some("Some(\"hi\")"));
        let pair = crate::ty::declared("Pair", &["enum Pair { Pair(Nat, String) }"]);
        assert_eq!(print(&variant(0, vec![Value::Nat(1), hi()]), &pair).as_deref(), Some("Pair(1, \"hi\")"));
    }

    /// A value its type does not fit, a tag past the last variant or a field too many or too few, prints untyped,
    /// as any misfit does.
    #[test]
    fn a_named_value_its_type_does_not_fit_prints_untyped() {
        let option = crate::ty::declared("Option<Nat>", &["enum Option<T> { None, Some(T) }"]);
        assert_eq!(print(&variant(2, vec![]), &option).as_deref(), Some("[2]"));
        assert_eq!(print(&variant(1, vec![]), &option).as_deref(), Some("[1]"));
        assert_eq!(print(&variant(0, vec![Value::Nat(4)]), &option).as_deref(), Some("[0, 4]"));
        assert_eq!(print(&Value::Nat(7), &option).as_deref(), Some("7"));
    }

    /// A named value is charged as the list it is: `Some(3)` is the two-cell list `[1, 3]`, `2L + 1 = 5`.
    #[test]
    fn a_named_value_is_charged_as_its_list() {
        let option = crate::ty::declared("Option<Nat>", &["enum Option<T> { None, Some(T) }"]);
        let some = variant(1, vec![Value::Nat(3)]);
        assert_eq!(format_value_capped(&some, &option, 5).as_deref(), Some("Some(3)"));
        assert_eq!(format_value_capped(&some, &option, 4), None);
        let list = Ty::List(Box::new(Ty::Nat));
        assert_eq!(format_value_capped(&some, &list, 5).as_deref(), Some("[1, 3]"));
        assert_eq!(format_value_capped(&some, &list, 4), None);
    }

    /// `MAX_VALUE_DEPTH` named values on one path print, the outermost counted, and one more is refused, on a 2 MiB
    /// thread, so the recursion the cap bounds fits a small stack.
    #[test]
    fn named_values_print_to_max_value_depth_on_a_small_stack() {
        let worker = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let ty = crate::ty::declared("N", &["enum N { Z, S(N) }"]);
                let peano = |n: usize| (0..n).fold(variant(0, vec![]), |inner, _| variant(1, vec![inner]));
                let fits = format_value_capped(&peano(MAX_VALUE_DEPTH - 1), &ty, usize::MAX);
                let past = format_value_capped(&peano(MAX_VALUE_DEPTH), &ty, usize::MAX);
                (fits.map(|s| s.matches("S(").count()), past)
            })
            .expect("spawns");
        let (fits, past) = worker.join().expect("no stack overflow");
        assert_eq!(fits, Some(MAX_VALUE_DEPTH - 1));
        assert_eq!(past, None);
    }

    #[test]
    fn int_value_equality_and_formatting() {
        use crate::language::Language;
        assert_ne!(Value::Int(0), Value::Nat(0));
        assert_eq!(Value::Int(-42), Value::Int(-42));
        assert_eq!(format!("{:?}", Value::Int(-3)), "Int(-3)");
        for (val, want) in [(i64::MIN, "-9223372036854775808"), (0, "0"), (42, "42")] {
            let v = Value::Int(val);
            assert_eq!(format_value_capped(&v, &Ty::Int, usize::MAX).as_deref(), Some(want));
            assert_eq!(format_value_capped(&v, &Ty::Var(0), usize::MAX).as_deref(), Some(want));
            for lang in [Language::Redextape, Language::C, Language::Ml] {
                assert_eq!(lang.value_text(&v, &Ty::Int, usize::MAX).as_deref(), Some(want));
                assert_eq!(lang.value_text(&v, &Ty::Var(0), usize::MAX).as_deref(), Some(want));
            }
        }
    }
}
