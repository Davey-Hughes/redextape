//! Type-directed decode of a normal-form lambda-term back to a `Value`, guided by the expected
//! value's shape. Necessary because the encodings overlap: `church(0)` and Scott `false` are the
//! same de Bruijn term (`\.\. 0`), as are `nil` and `true` (`\.\. 1`), and `[0]` is
//! indistinguishable from `[false]`. `expected` (the reference result) says how to read `nf`.

use crate::lambda::term::{LambdaTerm, Node};
use crate::ty::{Ty, Unfolder};
use crate::value::{Functions, MAX_VALUE_DEPTH, Value};
use std::rc::Rc;

/// Decode a normal-form term to a `Value`, guided by the type/shape of `expected`. Returns the decoded
/// value (equal to `expected.observable()` iff the lambda computed the right answer, a function read as
/// the opaque `Value::Function`), or `None` if `nf` doesn't match the expected shape.
///
/// DEPTH. `decode_cons` destructures `nf` before it consults `expected`, and descends only where BOTH
/// `nf` is cons-shaped and `expected` is `Value::Cons`. So the depth is
/// `min(expected's spine length, nf's own cons nesting)` — not either one alone. It is `nf` that makes
/// that bound small: whichever producer built it capped its depth (`reduce.rs`'s `MAX_TERM_DEPTH` =
/// 3,000, `syntax.rs`'s `MAX_PARSE_DEPTH` = 256), and a Scott cell is four term nodes, so a reduced or
/// parsed normal form bottoms out around 750 frames. That is safe on a normal stack, which is why this
/// recursion is left recursive.
///
/// Do NOT restate that as "bounded by the `Value` the caller already holds, so it needs no guard": a
/// caller-held `Cons` spine is bounded only by the step budget — millions of cells — which is exactly
/// the premise that makes the `Drop`, `PartialEq` and `Debug` impls in `value.rs` all walk it iteratively. The
/// binding half of the `min` is the term, and only for terms some producer built.
///
/// `decode_lambda_ty` walks its spine ITERATIVELY, and the contrast is narrower than "it lacks a guard
/// `decode` has": both are ultimately bounded by `nf`. It drops the data-proportional axis outright,
/// which beats justifying a bound, and as a result it survives a term built DIRECTLY, past every
/// producer cap (its own spine test builds a 5,000-cell one).
pub fn decode(nf: &LambdaTerm, expected: &Value) -> Option<Value> {
    match expected {
        Value::Nat(_) => decode_church(nf).map(Value::Nat),
        Value::Int(_) => decode_signed_int(nf),
        Value::Bool(_) => decode_bool(nf).map(Value::Bool),
        Value::Nil => decode_nil(nf),
        Value::Cons(h, t) => decode_cons(nf, h, t),
        // Any of the three says "a function here", and all three read the same opaque one.
        Value::Closure { .. } | Value::Builtin(_) | Value::Function => decode_function(nf),
        // No first-class encoded value to compare against.
        Value::Unit | Value::Box(_) => None,
    }
}

/// Decode a normal form against a TYPE rather than a `Value` shape witness — what a reader holding
/// only printed λ text has, since a bare normal form is ambiguous (`church(0)` and `false` are the
/// same term) and there is no reference run to disambiguate it.
///
/// A SIBLING of `decode`, not a replacement for it. They disagree on purpose on nil under a `Cons` witness, on
/// `Unit`, and on a function, which `decode` reads and this one refuses (`decode_lambda_ty_opaque` reads one too).
/// `decode`'s nil strictness is what makes the oracle catch a backend that returned a SHORTER list, so it cannot be
/// expressed over this one — and the reverse needs a `Value -> Ty` function that is partial, since `Value::Nil`
/// carries no element type. `tm::decode` and `rxm` keep their decoders side by side too.
///
/// Unlike the TM pair there is nothing to share: both take the term directly, with no analogue of
/// `read_result`'s tape read.
#[must_use]
pub fn decode_lambda_ty(nf: &LambdaTerm, ty: &Ty) -> Option<Value> {
    decode_ty(nf, ty, Functions::Refuse)
}

/// `decode_lambda_ty`, reading a function, bare or inside a list, as the opaque `Value::Function`
/// rather than refusing it — the form every backend reports a function in, so a λ result can be
/// compared with the machine legs' and the reference's. A separate entry point rather than a change to
/// `decode_lambda_ty`, because that one's `None` is how `run --backend lambda` knows to print the term,
/// for a type that holds a function and names no declared type outside one.
#[must_use]
pub fn decode_lambda_ty_opaque(nf: &LambdaTerm, ty: &Ty) -> Option<Value> {
    decode_ty(nf, ty, Functions::Opaque)
}

/// The type-directed decode both entry points share; `fns` says whether a `Ty::Fun` reads as
/// `Value::Function` or refuses. A `WithDefs` root is peeled here, and its definitions read each named part.
fn decode_ty(nf: &LambdaTerm, ty: &Ty, fns: Functions) -> Option<Value> {
    let (root, defs) = crate::ty::peel(ty);
    decode_at(nf, root, &mut Cx { fns, unfold: Unfolder::new(defs) }, 0)
}

/// What a decode holds fixed from its root down: how a function reads, and the root's definitions.
struct Cx<'d> {
    fns: Functions,
    unfold: Unfolder<'d>,
}

/// `depth` counts the value containers around `nf`, including those between recursive named values.
fn decode_at(nf: &LambdaTerm, ty: &Ty, cx: &mut Cx<'_>, depth: usize) -> Option<Value> {
    if depth >= MAX_VALUE_DEPTH && matches!(ty, Ty::List(_) | Ty::String | Ty::Tuple(_) | Ty::Named(..)) {
        return None;
    }
    let fns = cx.fns;
    match ty {
        // A `Char` is its code point and a `String` its `List<Char>` here, as on every backend.
        Ty::Nat | Ty::Char => decode_church(nf).map(Value::Nat),
        Ty::Int => decode_signed_int(nf),
        Ty::Bool => decode_bool(nf).map(Value::Bool),
        // No encoding to read: `Unit` types statements (`while`, assignment), and a program of that
        // type has no value. Declaring it is legitimate, so the normal form is ignored, not rejected.
        Ty::Unit => Some(Value::Unit),
        Ty::List(elem) => decode_list_ty(nf, elem, cx, depth),
        Ty::String => decode_list_ty(nf, &Ty::Char, cx, depth),
        Ty::Tuple(parts) => decode_tuple_ty(nf, parts, cx, depth),
        // A sum's value is the Scott list of its tag and fields, its variant's cells read as a tuple's parts; a
        // record's the list of its fields. A tag with no variant, or a count of fields other than the variant's,
        // is no value of the type.
        Ty::Named(..) => {
            let unfolded =
                cx.unfold.unfold(ty, || usize::try_from(decode_church(scott_spine(nf)?.first()?)?).ok()).ok()?;
            let Ty::Tuple(parts) = &unfolded.cells else { return None };
            decode_tuple_ty(nf, parts, cx, depth)
        }
        Ty::Fun(..) if fns == Functions::Opaque => decode_function(nf),
        // The plain decode refuses a function for the reason `decode_lambda_ty_opaque`'s doc gives.
        // A bare type variable stays refused under `Opaque` too: it names no shape to check the term against.
        // A `WithDefs` is only ever the root, which `decode_ty` peels.
        Ty::Fun(..) | Ty::Var(_) | Ty::WithDefs(..) => None,
    }
}

/// A function as the opaque `Value::Function`. The type already says the term is one, so the one check
/// left is that it is an abstraction, which every closed normal form is: a term that is not one did not
/// come from reducing a closed program, and reading it as a function would hide that.
fn decode_function(nf: &LambdaTerm) -> Option<Value> {
    matches!(nf.node(), Node::Abs(..)).then_some(Value::Function)
}

/// Scott list under an element type: `nil = \n.\c. n`, `cons H T = \n.\c. c H T`.
///
/// Walking the spine iteratively keeps its length off the stack. Its heads descend one container
/// level each, even when the type recurs through a named field.
fn decode_list_ty(nf: &LambdaTerm, elem: &Ty, cx: &mut Cx<'_>, depth: usize) -> Option<Value> {
    let mut values = Vec::new();
    for head in scott_spine(nf)? {
        values.push(decode_at(head, elem, cx, depth + 1)?);
    }
    Some(cons_list(values))
}

/// A tuple under its parts' types: the Scott list of its parts, EXACTLY `parts.len()` cells and then
/// nil, part `i` decoded at `parts[i]`. A spine of any other length is refused, not truncated or
/// padded, since it is not a value of the type.
fn decode_tuple_ty(nf: &LambdaTerm, parts: &[Ty], cx: &mut Cx<'_>, depth: usize) -> Option<Value> {
    let heads = scott_spine(nf)?;
    if heads.len() != parts.len() {
        return None;
    }
    let mut values = Vec::with_capacity(heads.len());
    for (head, ty) in heads.into_iter().zip(parts) {
        values.push(decode_at(head, ty, cx, depth + 1)?);
    }
    Some(cons_list(values))
}

/// The head terms of a Scott list, in order, or `None` where the spine is not one. Iterative.
fn scott_spine(nf: &LambdaTerm) -> Option<Vec<&LambdaTerm>> {
    let mut heads = Vec::new();
    let mut cur = nf;
    loop {
        let Node::Abs(_, outer) = cur.node() else { return None };
        let Node::Abs(_, body) = outer.node() else { return None };
        match body.node() {
            Node::Var(1) => return Some(heads), // nil
            Node::App(ca, t_term, _) => {
                let Node::App(c, h_term, _) = ca.node() else { return None };
                if !matches!(c.node(), Node::Var(0)) {
                    return None;
                }
                heads.push(h_term);
                cur = t_term;
            }
            _ => return None,
        }
    }
}

/// `Value::Cons` cells holding `items` in order, ending in `Value::Nil`.
fn cons_list(items: Vec<Value>) -> Value {
    let mut acc = Value::Nil;
    for h in items.into_iter().rev() {
        acc = Value::Cons(Rc::new(h), Rc::new(acc));
    }
    acc
}

/// Church numeral `\f.\x. f (f … x)` -> the count of `f`-applications. `f` is index 1, `x` is 0.
fn decode_church(t: &LambdaTerm) -> Option<u64> {
    let Node::Abs(_, outer) = t.node() else { return None };
    let Node::Abs(_, body_term) = outer.node() else { return None };
    let mut body = body_term;
    let mut count = 0u64;
    loop {
        match body.node() {
            Node::Var(0) => return Some(count), // reached x
            Node::App(f, a, _) => {
                // must be `f (…)` where f is Var(1)
                if !matches!(f.node(), Node::Var(1)) {
                    return None;
                }
                count += 1;
                body = a;
            }
            _ => return None,
        }
    }
}

/// Convert a `(neg, mag)` sign-magnitude pair into `i64`, rejecting non-canonical `(true, 0)` and
/// magnitudes outside `i64` range.
fn signed_int_from_parts(neg: bool, mag: u64) -> Option<i64> {
    if !neg {
        return i64::try_from(mag).ok();
    }
    if mag == 0 {
        return None;
    }
    if mag == (1u64 << 63) {
        return Some(i64::MIN);
    }
    i64::try_from(mag).ok().map(|m| -m)
}

/// Canonical sign-magnitude `Int`: `\s. s sign mag` (`Abs(_, App(App(Var(0), sign), mag))`).
fn decode_signed_int(t: &LambdaTerm) -> Option<Value> {
    let Node::Abs(_, body) = t.node() else { return None };
    let Node::App(s_sign, mag_term, _) = body.node() else { return None };
    let Node::App(s_var, sign_term, _) = s_sign.node() else { return None };
    if !matches!(s_var.node(), Node::Var(0)) {
        return None;
    }
    let neg = decode_bool(sign_term)?;
    let mag = decode_church(mag_term)?;
    signed_int_from_parts(neg, mag).map(Value::Int)
}

/// Scott bool `\t.\f. t` (true) or `\t.\f. f` (false). `t` is index 1, `f` is index 0.
fn decode_bool(t: &LambdaTerm) -> Option<bool> {
    let Node::Abs(_, outer) = t.node() else { return None };
    let Node::Abs(_, body) = outer.node() else { return None };
    match body.node() {
        Node::Var(1) => Some(true),
        Node::Var(0) => Some(false),
        _ => None,
    }
}

/// Scott `nil = \n.\c. n` (`Abs(_, Abs(_, Var(1)))`).
fn decode_nil(t: &LambdaTerm) -> Option<Value> {
    let Node::Abs(_, outer) = t.node() else { return None };
    let Node::Abs(_, body) = outer.node() else { return None };
    match body.node() {
        Node::Var(1) => Some(Value::Nil),
        _ => None,
    }
}

/// Scott `cons = \n.\c. c H T` (`Abs(_, Abs(_, App(App(Var(0), H), T)))`). Decode `H`/`T` guided by
/// the expected head/tail values.
fn decode_cons(t: &LambdaTerm, exp_h: &Value, exp_t: &Value) -> Option<Value> {
    let Node::Abs(_, outer) = t.node() else { return None };
    let Node::Abs(_, body) = outer.node() else { return None };
    let Node::App(ca, t_term, _) = body.node() else { return None };
    // ca must be `c H`, i.e. App(Var(0), H)
    let Node::App(c, h_term, _) = ca.node() else { return None };
    if !matches!(c.node(), Node::Var(0)) {
        return None;
    }
    // H and T are closed subterms (don't reference n/c); decode them directly, guided by expected.
    let head = decode(h_term, exp_h)?;
    let tail = decode(t_term, exp_t)?;
    Some(Value::Cons(Rc::new(head), Rc::new(tail)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lambda::encode::*;
    use crate::lambda::reduce::{MAX_REDUCTION_STEPS, reduce_to_normal_form};
    use crate::lambda::term::{LambdaTerm, abs, app, var};

    fn decode_nf(t: LambdaTerm, expected: &Value) -> Option<Value> {
        let (nf, _) = reduce_to_normal_form(&t, MAX_REDUCTION_STEPS);
        decode(&nf, expected)
    }

    #[test]
    fn decodes_church_numerals() {
        assert_eq!(decode(&church(0), &Value::Nat(0)), Some(Value::Nat(0)));
        assert_eq!(decode(&church(5), &Value::Nat(5)), Some(Value::Nat(5)));
        // Uses `expected` only for its TYPE: a wrong numeral still decodes to its actual value.
        assert_eq!(decode(&church(3), &Value::Nat(5)), Some(Value::Nat(3)));
    }

    #[test]
    fn overlapping_encodings_resolve_by_expected_shape() {
        // `false` and `church(0)` are the SAME term; the expectation disambiguates.
        assert_eq!(decode(&fls(), &Value::Bool(false)), Some(Value::Bool(false)));
        assert_eq!(decode(&tru(), &Value::Bool(true)), Some(Value::Bool(true)));
        // The identical term decodes as Nat(0) under a Nat expectation and Bool(false) under Bool:
        assert_eq!(decode(&church(0), &Value::Nat(0)), Some(Value::Nat(0)));
        assert_eq!(decode(&church(0), &Value::Bool(false)), Some(Value::Bool(false)));
    }

    #[test]
    fn decodes_scott_lists() {
        assert_eq!(decode(&nil(), &Value::Nil), Some(Value::Nil));
        // cons 1 (cons 2 nil), reduced, decodes (guided by [1,2]) to the value list [1, 2].
        let list = app(app(cons(), church(1)), app(app(cons(), church(2)), nil()));
        assert_eq!(decode_nf(list, &Value::list_of_nats(&[1, 2])), Some(Value::list_of_nats(&[1, 2])));
    }

    #[test]
    fn wrong_shape_decodes_to_none() {
        // A residual function under any expectation -> None.
        // A term with only one abstraction (not two) fails the Church numeral pattern.
        assert_eq!(decode(&abs("x", var(0)), &Value::Nat(0)), None);
        // A length mismatch: term is a 2-element list, expectation is 1-element -> None.
        let two = app(app(cons(), church(1)), app(app(cons(), church(2)), nil()));
        assert_eq!(decode_nf(two, &Value::list_of_nats(&[9])), None);
        // Two binders present but the body is not a valid numeral/bool/nil/cons shape: `\x.\y. y y`.
        // Must be None under every expectation (exercises each decoder's non-conforming-body arm).
        let residual = abs("x", abs("y", app(var(0), var(0))));
        assert_eq!(decode(&residual, &Value::Nat(0)), None);
        assert_eq!(decode(&residual, &Value::Bool(true)), None);
        assert_eq!(decode(&residual, &Value::Nil), None);
        assert_eq!(
            decode(&residual, &Value::Cons(std::rc::Rc::new(Value::Nat(0)), std::rc::Rc::new(Value::Nil))),
            None
        );
    }

    use crate::ty::Ty;

    /// A1: the two decoders AGREE wherever both are defined. `decode` is Value-directed (it needs a
    /// reference run); `decode_lambda_ty` is Ty-directed (all a reader of printed text can have).
    #[test]
    fn the_two_decoders_agree_on_nat_bool_and_a_non_empty_list() {
        assert_eq!(decode(&church(5), &Value::Nat(0)), decode_lambda_ty(&church(5), &Ty::Nat));
        assert_eq!(decode_lambda_ty(&church(5), &Ty::Nat), Some(Value::Nat(5)));

        assert_eq!(decode(&tru(), &Value::Bool(false)), decode_lambda_ty(&tru(), &Ty::Bool));
        assert_eq!(decode_lambda_ty(&fls(), &Ty::Bool), Some(Value::Bool(false)));

        let list = app(app(cons(), church(1)), app(app(cons(), church(2)), nil()));
        let (nf, _) = reduce_to_normal_form(&list, MAX_REDUCTION_STEPS);
        let ty = Ty::List(Box::new(Ty::Nat));
        assert_eq!(decode(&nf, &Value::list_of_nats(&[1, 2])), decode_lambda_ty(&nf, &ty));
        assert_eq!(decode_lambda_ty(&nf, &ty), Some(Value::list_of_nats(&[1, 2])));
    }

    /// …and DISAGREE on three cases, on purpose (spec A1, mirroring `tm::decode`'s D6). Pinning the
    /// disagreements is the point: without this test, re-expressing either decoder over the other later
    /// would pass every other test in the tree while quietly loosening the oracle's list-LENGTH check.
    #[test]
    fn the_decoders_disagree_on_nil_unit_and_functions_by_design() {
        // A nil normal form under a one-element witness is a WRONG ANSWER the Value-directed decoder must
        // reject — that rejection is how the oracle catches a backend that returned a SHORTER list.
        assert_eq!(decode(&nil(), &Value::list_of_nats(&[1])), None);
        // The Ty-directed decoder has no length to compare against; nil is a legitimate `List<Nat>`.
        assert_eq!(decode_lambda_ty(&nil(), &Ty::List(Box::new(Ty::Nat))), Some(Value::Nil));

        // `Value::Unit` is an internal statement result with no encoding, so there is nothing to decode
        // against it…
        assert_eq!(decode(&church(0), &Value::Unit), None);
        // …but a caller holding `typeck::result_type`'s answer may legitimately have `Ty::Unit` (a
        // `while`-tailed program), and the normal form is then simply ignored.
        assert_eq!(decode_lambda_ty(&church(0), &Ty::Unit), Some(Value::Unit));

        // A function: the witness decoder reads it as the opaque function, the plain type decoder
        // refuses it, and the `_opaque` one reads it as the witness decoder does.
        let id = abs("x", var(0));
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        assert_eq!(decode(&id, &Value::Function), Some(Value::Function));
        assert_eq!(decode_lambda_ty(&id, &fun), None);
        assert_eq!(decode_lambda_ty_opaque(&id, &fun), Some(Value::Function));
    }

    /// The plain decode answers `None` for a function type, for the reason `decode_lambda_ty_opaque`'s doc gives,
    /// and for a type variable, which names no shape to check a term against.
    /// `decode_lambda_ty_opaque` reads the function (the test above); no decoder reads the variable.
    #[test]
    fn function_and_variable_types_decode_to_none() {
        let id = abs("x", var(0));
        assert_eq!(decode_lambda_ty(&id, &Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))), None);
        assert_eq!(decode_lambda_ty(&id, &Ty::Var(0)), None);
    }

    /// Build the NORMAL FORM of a Scott list directly, bypassing the reducer: `cons H T` normalizes to
    /// `\n.\c. c H T` with `H`/`T` unshifted, because both are closed. Direct construction is the point —
    /// `reduce_to_normal_form` refuses any term deeper than `MAX_TERM_DEPTH` (3,000) and a 5,000-cell list
    /// is ~20,000 deep, so reduction CANNOT produce this term. A `pub` decoder handed a term from anywhere
    /// else — a parser, another tool, a test — must still survive it.
    fn scott_list_nf(ns: &[u64]) -> LambdaTerm {
        let mut acc = nil();
        for &n in ns.iter().rev() {
            acc = abs("n", abs("c", app(app(var(0), church(n)), acc)));
        }
        acc
    }

    /// Flatten a decoded `List<Nat>` into a plain `Vec<u64>`, walking the spine ITERATIVELY.
    ///
    /// The test below exists to prove ONE thing: that `decode_lambda_ty`'s spine walk is iterative.
    /// Comparing two 5,000-element `Value`s with `assert_eq!` would instead route the assertion through
    /// `Value`'s own `PartialEq` (`value.rs`) — a separate walk with its own, separately-decided depth
    /// behaviour. Extracting through this loop keeps the assertion pointed at the one subject the test's
    /// name claims, independent of whatever that separate walk does.
    fn nat_list_to_vec(v: &Value) -> Option<Vec<u64>> {
        let mut out = Vec::new();
        let mut cur = v;
        loop {
            match cur {
                Value::Nil => return Some(out),
                Value::Cons(h, t) => {
                    let Value::Nat(n) = h.as_ref() else { return None };
                    out.push(*n);
                    cur = t.as_ref();
                }
                _ => return None,
            }
        }
    }

    /// A2: `decode_lambda_ty` walks the list SPINE iteratively, so its recursion depth is the TYPE's
    /// nesting (`List<List<Nat>>` is 2), never the list's length. `decode` is left recursive because its
    /// depth is bounded by `nf`'s own cons nesting, which every producer caps — see `decode`'s DEPTH
    /// block, and note that the directly-built term below deliberately steps outside those caps.
    ///
    /// Run on a deliberately small 256 KiB stack, which a spine-recursive decoder cannot survive at 5,000
    /// cells. NOTE THE FAILURE MODE: a Rust stack overflow aborts the test process, so a regression here
    /// shows up as "test binary crashed", not as a red assertion.
    ///
    /// The assertion extracts through `nat_list_to_vec` rather than comparing two `Value`s directly with
    /// `assert_eq!`: routing through an explicit local walk keeps the assertion pointed at that one
    /// subject — `decode_lambda_ty`'s own spine walk — regardless of what depth behaviour `Value`'s own
    /// `PartialEq` (`value.rs`) happens to have. Extracting to a `Vec<u64>` first keeps this test
    /// independent of that separate question, in either direction.
    ///
    /// The decode AND its assertion both run inside the thread: `Value` holds `Rc`s, so it is not
    /// `Send` — and `LambdaTerm` is `Rc`-backed, so neither is the term. `Vec<u64>` is, so `ns` is
    /// moved in and both the term and the expected list are built there.
    ///
    /// The test also builds and tears down the term inside the thread, so a failure here does not point at
    /// the decode alone. That is acceptable because `scott_list_nf` builds with an iterative loop and
    /// `LambdaTerm`'s `Drop` is iterative by contract.
    #[test]
    fn decode_lambda_ty_is_iterative_over_the_list_spine() {
        let ns: Vec<u64> = (0..5_000).map(|i| i % 10).collect();
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let term = scott_list_nf(&ns);
                let decoded = decode_lambda_ty(&term, &Ty::List(Box::new(Ty::Nat))).expect("a 5,000-cell list decodes");
                assert_eq!(nat_list_to_vec(&decoded), Some(ns));
            })
            .expect("spawn a small-stack thread")
            .join()
            .expect("the decode thread must not overflow its stack");
    }

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn church_round_trips(n in 0u64..200) {
            prop_assert_eq!(decode(&church(n), &Value::Nat(n)), Some(Value::Nat(n)));
        }

        #[test]
        fn nat_list_round_trips(ns in proptest::collection::vec(0u64..50, 0..8)) {
            // build cons(n0, cons(n1, ... nil)), reduce, decode (guided by the expected list).
            let mut term = nil();
            for &n in ns.iter().rev() {
                term = app(app(cons(), church(n)), term);
            }
            let (nf, _) = reduce_to_normal_form(&term, MAX_REDUCTION_STEPS);
            let expected = Value::list_of_nats(&ns);
            prop_assert_eq!(decode(&nf, &expected), Some(expected.clone()));
        }

        #[test]
        fn signed_int_round_trips(v in -200i64..=200) {
            let term = signed_int(v);
            prop_assert_eq!(decode(&term, &Value::Int(0)), Some(Value::Int(v)));
            prop_assert_eq!(decode_lambda_ty(&term, &Ty::Int), Some(Value::Int(v)));
        }
    }

    /// The normal form of the Scott list of `items`, built directly, as `scott_list_nf` builds one of numerals.
    fn scott_nf(items: Vec<LambdaTerm>) -> LambdaTerm {
        items.into_iter().rev().fold(nil(), |acc, h| abs("n", abs("c", app(app(var(0), h), acc))))
    }

    /// A sum's normal form: the Scott list of its tag and fields.
    fn variant_nf(tag: u64, fields: Vec<LambdaTerm>) -> LambdaTerm {
        scott_nf(std::iter::once(church(tag)).chain(fields).collect())
    }

    #[test]
    fn a_sum_decodes_by_its_tag_and_its_variant_fields() {
        let tree = crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"]);
        let node = variant_nf(1, vec![variant_nf(0, vec![]), church(3), variant_nf(0, vec![])]);
        let v = decode_lambda_ty(&node, &tree).expect("a tree");
        assert_eq!(crate::value::format_value_capped(&v, &tree, 100).as_deref(), Some("Node(Leaf, 3, Leaf)"));
        let option = crate::ty::declared("Option<Bool>", &["enum Option<T> { None, Some(T) }"]);
        let v = decode_lambda_ty(&variant_nf(1, vec![tru()]), &option).expect("an option");
        assert_eq!(crate::value::format_value_capped(&v, &option, 100).as_deref(), Some("Some(true)"));
    }

    /// A tag with no variant, or a field too many or too few, is no value of the type.
    #[test]
    fn a_bad_tag_or_field_count_decodes_to_none() {
        let tree = crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"]);
        let leaf = || variant_nf(0, vec![]);
        for bad in [
            variant_nf(2, vec![]),
            variant_nf(0, vec![church(1)]),
            variant_nf(1, vec![leaf(), church(3)]),
            variant_nf(1, vec![leaf(), church(3), leaf(), leaf()]),
            church(0),
        ] {
            assert_eq!(decode_lambda_ty(&bad, &tree), None);
        }
    }

    /// `MAX_VALUE_DEPTH` named values on one path decode, the outermost counted, and one more does not, on a 2 MiB
    /// thread.
    #[test]
    fn named_values_nest_to_max_value_depth_on_a_small_stack() {
        let worker = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let ty = crate::ty::declared("N", &["enum N { Z, S(N) }"]);
                let peano = |n: usize| (0..n).fold(variant_nf(0, vec![]), |inner, _| variant_nf(1, vec![inner]));
                let max = crate::value::MAX_VALUE_DEPTH;
                (decode_lambda_ty(&peano(max - 1), &ty).is_some(), decode_lambda_ty(&peano(max), &ty).is_some())
            })
            .expect("spawns");
        assert_eq!(worker.join().expect("no stack overflow"), (true, false));
    }

    #[test]
    fn decodes_signed_ints_and_rejects_non_canonical_negative_zero() {
        for v in [0i64, 5, -1, -42] {
            let term = signed_int(v);
            assert_eq!(decode(&term, &Value::Int(0)), Some(Value::Int(v)), "decode {v}");
            assert_eq!(decode_lambda_ty(&term, &Ty::Int), Some(Value::Int(v)), "decode_ty {v}");
        }
        let neg_zero = abs("s", app(app(var(0), tru()), church(0)));
        assert_eq!(decode(&neg_zero, &Value::Int(0)), None);
        assert_eq!(decode_lambda_ty(&neg_zero, &Ty::Int), None);

        for wrong in [church(0), tru(), abs("s", var(0))] {
            assert_eq!(decode(&wrong, &Value::Int(0)), None);
            assert_eq!(decode_lambda_ty(&wrong, &Ty::Int), None);
        }
    }

    #[test]
    fn signed_int_from_parts_handles_i64_boundaries() {
        assert_eq!(signed_int_from_parts(false, 0), Some(0));
        assert_eq!(signed_int_from_parts(true, 0), None);
        assert_eq!(signed_int_from_parts(false, i64::MAX.cast_unsigned()), Some(i64::MAX));
        assert_eq!(signed_int_from_parts(false, 1 << 63), None);
        assert_eq!(signed_int_from_parts(true, i64::MAX.cast_unsigned()), Some(-i64::MAX));
        assert_eq!(signed_int_from_parts(true, 1 << 63), Some(i64::MIN));
        assert_eq!(signed_int_from_parts(true, (1 << 63) + 1), None);
        assert_eq!(signed_int_from_parts(true, u64::MAX), None);
    }

    #[test]
    fn decodes_compound_signed_int_structures() {
        let cases = [
            (
                scott_nf(vec![signed_int(-1), signed_int(0), signed_int(2)]),
                cons_list(vec![Value::Int(-1), Value::Int(0), Value::Int(2)]),
                Ty::List(Box::new(Ty::Int)),
            ),
            (
                scott_nf(vec![signed_int(-3), tru()]),
                cons_list(vec![Value::Int(-3), Value::Bool(true)]),
                Ty::Tuple(vec![Ty::Int, Ty::Bool]),
            ),
            (
                variant_nf(1, vec![signed_int(-7)]),
                cons_list(vec![Value::Nat(1), Value::Int(-7)]),
                crate::ty::declared("Option<Int>", &["enum Option<T> { None, Some(T) }"]),
            ),
            (
                scott_nf(vec![signed_int(-5), fls()]),
                cons_list(vec![Value::Int(-5), Value::Bool(false)]),
                crate::ty::declared("Point", &["struct Point { x: Int, y: Bool }"]),
            ),
        ];
        for (term, expected, ty) in cases {
            assert_eq!(decode(&term, &expected), Some(expected.clone()));
            assert_eq!(decode_lambda_ty(&term, &ty), Some(expected.clone()));
            assert_eq!(decode_lambda_ty_opaque(&term, &ty), Some(expected));
        }
    }
}
