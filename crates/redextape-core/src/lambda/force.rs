//! The forcers a `Core::Demand` lowers to. Normal order works out a value only as far as something reads
//! it, so a fault inside a value nothing reads never happens in the λ-calculus, though it ends the program
//! on every other leg. Pure λ cannot define `seq`, so the walk follows the value's shape, which `desugar`
//! takes from its type.
//!
//! A forcer for shape `s` is a closed term `\v.\k. …` that walks `v` to its leaves, so that every fault in
//! it happens, then hands `k` the value rebuilt from what the walk found. Handing on the rebuilt value
//! rather than `v` itself is what keeps the walk cheap: the reducer shares nothing, so `k v` would work `v`
//! out again at every read, while the rebuilt value is already a value. Each forcer passes `k` along
//! rather than copying it into two branches, so a forcer's size does not grow with the program after it.

use crate::core::Shape;
use crate::lambda::encode;
use crate::lambda::term::{LambdaTerm, abs, app, var};

/// A term with named variables, turned into de Bruijn form by `Named::build`. The forcers are easier to
/// read, and to get right, written this way.
#[derive(Clone)]
enum Named {
    Var(String),
    Abs(String, Box<Named>),
    App(Box<Named>, Box<Named>),
    /// A closed term, used as it is.
    Closed(LambdaTerm),
}

fn v(name: &str) -> Named {
    Named::Var(name.to_string())
}

fn lam(name: &str, body: Named) -> Named {
    Named::Abs(name.to_string(), Box::new(body))
}

fn ap(f: Named, a: Named) -> Named {
    Named::App(Box::new(f), Box::new(a))
}

fn ap2(f: Named, a: Named, b: Named) -> Named {
    ap(ap(f, a), b)
}

fn ap3(f: Named, a: Named, b: Named, c: Named) -> Named {
    ap(ap2(f, a, b), c)
}

fn closed(t: LambdaTerm) -> Named {
    Named::Closed(t)
}

impl Named {
    /// De Bruijn form, with `scope` the binders around it, innermost last. A name no binder holds is a
    /// mistake in this module; it builds the divergent term, which a test here would catch.
    fn build(&self, scope: &mut Vec<String>) -> LambdaTerm {
        match self {
            Named::Var(name) => match scope.iter().rposition(|n| n == name) {
                // A forcer's binders are few: its shape is at most `MAX_SHAPE_NODES` nodes.
                #[allow(clippy::cast_possible_truncation)]
                Some(at) => var((scope.len() - 1 - at) as u32),
                None => encode::diverge(),
            },
            Named::Abs(name, body) => {
                scope.push(name.clone());
                let body = body.build(scope);
                scope.pop();
                abs(name.as_str(), body)
            }
            Named::App(f, a) => {
                let f = f.build(scope);
                app(f, a.build(scope))
            }
            Named::Closed(t) => t.clone(),
        }
    }
}

/// The call-by-name `fix`, as `lower.rs` builds it.
fn fix() -> Named {
    let inner = lam("x", ap(v("f"), ap(v("x"), v("x"))));
    lam("f", ap(inner.clone(), inner))
}

/// The forcer for `shape`: a closed `\v.\k. …` that walks `v` and calls `k` with the value rebuilt.
pub(crate) fn forcer(shape: &Shape) -> LambdaTerm {
    let mut names = Names::default();
    let mut fixes = Vec::new();
    build_forcer(shape, &mut names, &mut fixes).build(&mut Vec::new())
}

/// Fresh names, so that no binder in a forcer hides another the forcer still needs.
#[derive(Default)]
struct Names(usize);

impl Names {
    fn fresh(&mut self, stem: &str) -> String {
        self.0 += 1;
        format!("{stem}{}", self.0)
    }
}

/// `fixes` holds, innermost last, the name each enclosing `Fix` binds its own forcer to, or `None` for one
/// whose body never refers back to it.
fn build_forcer(shape: &Shape, names: &mut Names, fixes: &mut Vec<Option<String>>) -> Named {
    let (val, k) = (names.fresh("v"), names.fresh("k"));
    match shape {
        // `v` is a Church numeral: `v step k zero` steps from `k` outwards, one `succ` a step, so `k`
        // receives `succⁿ zero`. Normal order has to work all of `v` out to get there.
        Shape::Nat => {
            let (c, m) = (names.fresh("c"), names.fresh("m"));
            let step = lam(&c, lam(&m, ap(v(&c), ap(closed(encode::succ()), v(&m)))));
            lam(&val, lam(&k, ap3(v(&val), step, v(&k), closed(encode::church(0)))))
        }
        // `v (\k. k true) (\k. k false) k`.
        Shape::Bool => {
            let k1 = names.fresh("k");
            let k2 = names.fresh("k");
            let yes = lam(&k1, ap(v(&k1), closed(encode::tru())));
            let no = lam(&k2, ap(v(&k2), closed(encode::fls())));
            lam(&val, lam(&k, ap3(v(&val), yes, no, v(&k))))
        }
        // `v (\s.\m. F_bool s (\s'. F_nat m (\m'. k (\sel. sel s' m'))))`: walk both the sign and
        // magnitude of the canonical `(Bool, Church Nat)` pair, so a fault in `v` itself, its sign,
        // or its magnitude (such as `int(1 / 0)`) happens even when `k` drops the result.
        Shape::Int => {
            let (s, m, s2, m2, sel) =
                (names.fresh("s"), names.fresh("m"), names.fresh("s"), names.fresh("m"), names.fresh("sel"));
            let rebuilt = lam(&sel, ap2(v(&sel), v(&s2), v(&m2)));
            let walk_m = ap2(build_forcer(&Shape::Nat, names, fixes), v(&m), lam(&m2, ap(v(&k), rebuilt)));
            let walk_s = ap2(build_forcer(&Shape::Bool, names, fixes), v(&s), lam(&s2, walk_m));
            lam(&val, lam(&k, ap(v(&val), lam(&s, lam(&m, walk_s)))))
        }
        Shape::Opaque => lam(&val, lam(&k, ap(v(&k), v(&val)))),
        // `fix (\rec.\l.\k. l (\k. k nil) (\h.\t.\k. F h (\h'. rec t (\t'. k (cons h' t')))) k)`.
        Shape::List(elem) => {
            let elem = build_forcer(elem, names, fixes);
            let rec = names.fresh("rec");
            let (kn, kc) = (names.fresh("k"), names.fresh("k"));
            let (h, t, h2, t2) = (names.fresh("h"), names.fresh("t"), names.fresh("h"), names.fresh("t"));
            let on_nil = lam(&kn, ap(v(&kn), closed(encode::nil())));
            let rebuilt = ap2(closed(encode::cons()), v(&h2), v(&t2));
            let rest = ap2(v(&rec), v(&t), lam(&t2, ap(v(&kc), rebuilt)));
            let on_cons = lam(&h, lam(&t, lam(&kc, ap2(elem, v(&h), lam(&h2, rest)))));
            let walk = lam(&rec, lam(&val, lam(&k, ap3(v(&val), on_nil, on_cons, v(&k)))));
            ap(fix(), walk)
        }
        Shape::Cells(parts) => cells(parts, &val, &k, names, fixes),
        // `v Ω (\tag.\fields. F_nat tag (\tag'. (head (tag' tail CASES)) tag' fields k))`, where the
        // `j`-th of `CASES` is `\tag.\fields.\k. F_cells fields (\f. k (cons tag f))`.
        Shape::Sum(variants) => {
            let mut cases = closed(encode::nil());
            for fields in variants.iter().rev() {
                let (tag, fs, kk, f) = (names.fresh("tag"), names.fresh("fs"), names.fresh("k"), names.fresh("f"));
                let walk = build_forcer(&Shape::Cells(fields.clone()), names, fixes);
                let rebuilt = ap2(closed(encode::cons()), v(&tag), v(&f));
                let case = lam(&tag, lam(&fs, lam(&kk, ap2(walk, v(&fs), lam(&f, ap(v(&kk), rebuilt))))));
                cases = ap2(closed(encode::cons()), case, cases);
            }
            let (tag, fields, tag2) = (names.fresh("tag"), names.fresh("fs"), names.fresh("tag"));
            let pick = ap(closed(encode::head()), ap2(v(&tag2), closed(encode::tail()), cases));
            let go = lam(&tag2, ap3(pick, v(&tag2), v(&fields), v(&k)));
            let on_cell = lam(&tag, lam(&fields, ap2(build_forcer(&Shape::Nat, names, fixes), v(&tag), go)));
            lam(&val, lam(&k, ap2(v(&val), closed(encode::diverge()), on_cell)))
        }
        // The body refers back to itself through `fix` only when it holds a `Back` to this binder.
        Shape::Fix(body) => {
            if refers_back(body, 0) {
                let me = names.fresh("self");
                fixes.push(Some(me.clone()));
                let body = build_forcer(body, names, fixes);
                fixes.pop();
                ap(fix(), lam(&me, body))
            } else {
                fixes.push(None);
                let body = build_forcer(body, names, fixes);
                fixes.pop();
                body
            }
        }
        Shape::Back(i) => {
            let at = usize::try_from(*i).ok().and_then(|i| fixes.len().checked_sub(i + 1));
            match at.and_then(|at| fixes.get(at)).cloned().flatten() {
                Some(me) => v(&me),
                // A `Back` past every `Fix` is a mistake in the shape; its value is handed on unchecked.
                None => lam(&val, lam(&k, ap(v(&k), v(&val)))),
            }
        }
    }
}

/// `\v.\k. v Ω (\x0.\r0. r0 Ω (\x1.\r1. … F0 x0 (\y0. F1 x1 (\y1. … k (cons y0 (cons y1 … nil))))))`: take the
/// parts apart along the cells, walk each in turn, and rebuild the cells. A shape of no parts is `nil`,
/// which `\v.\k. v (\k. k nil) (\h.\t.\k. k nil) k` walks to its head alone.
fn cells(parts: &[Shape], val: &str, k: &str, names: &mut Names, fixes: &mut Vec<Option<String>>) -> Named {
    if parts.is_empty() {
        let (k1, k2, h, t) = (names.fresh("k"), names.fresh("k"), names.fresh("h"), names.fresh("t"));
        let on_nil = lam(&k1, ap(v(&k1), closed(encode::nil())));
        let on_cons = lam(&h, lam(&t, lam(&k2, ap(v(&k2), closed(encode::nil())))));
        return lam(val, lam(k, ap3(v(val), on_nil, on_cons, v(k))));
    }
    let xs: Vec<String> = parts.iter().map(|_| names.fresh("x")).collect();
    let ys: Vec<String> = parts.iter().map(|_| names.fresh("y")).collect();
    let mut rebuilt = closed(encode::nil());
    for y in ys.iter().rev() {
        rebuilt = ap2(closed(encode::cons()), v(y), rebuilt);
    }
    let mut walked = ap(v(k), rebuilt);
    for ((part, x), y) in parts.iter().zip(&xs).zip(&ys).rev() {
        walked = ap2(build_forcer(part, names, fixes), v(x), lam(y, walked));
    }
    let mut taken = walked;
    let rests: Vec<String> = parts.iter().map(|_| names.fresh("r")).collect();
    for (i, x) in xs.iter().enumerate().rev() {
        let from = if i == 0 { val.to_string() } else { rests[i - 1].clone() };
        taken = ap2(v(&from), closed(encode::diverge()), lam(x, lam(&rests[i], taken)));
    }
    lam(val, lam(k, taken))
}

/// Whether `shape` holds a `Back` to the `Fix` that is `depth` binders out from it.
fn refers_back(shape: &Shape, depth: u32) -> bool {
    match shape {
        Shape::Back(i) => *i == depth,
        Shape::Nat | Shape::Int | Shape::Bool | Shape::Opaque => false,
        Shape::List(elem) => refers_back(elem, depth),
        Shape::Cells(parts) => parts.iter().any(|p| refers_back(p, depth)),
        Shape::Sum(variants) => variants.iter().flatten().any(|p| refers_back(p, depth)),
        Shape::Fix(body) => refers_back(body, depth + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lambda::reduce::{Status, reduce_to_normal_form};

    fn normal(t: &LambdaTerm) -> (LambdaTerm, Status) {
        reduce_to_normal_form(t, 100_000)
    }

    /// `forcer(shape) value (\x. x)`, reduced.
    fn forced(shape: &Shape, value: LambdaTerm) -> (LambdaTerm, Status) {
        normal(&app(app(forcer(shape), value), encode::identity()))
    }

    fn list(items: Vec<LambdaTerm>) -> LambdaTerm {
        items.into_iter().rev().fold(encode::nil(), |acc, h| app(app(encode::cons(), h), acc))
    }

    /// A sum value as `desugar` builds one: `$cons(tag, fields)`.
    fn variant(tag: u64, fields: Vec<LambdaTerm>) -> LambdaTerm {
        app(app(encode::cons(), encode::church(tag)), list(fields))
    }

    #[test]
    fn a_forcer_hands_on_the_value_it_walked() {
        let cases = [
            (Shape::Nat, encode::church(3)),
            (Shape::Int, encode::signed_int(0)),
            (Shape::Int, encode::signed_int(3)),
            (Shape::Int, encode::signed_int(-3)),
            (Shape::Bool, encode::fls()),
            (Shape::List(Box::new(Shape::Nat)), list(vec![encode::church(1), encode::church(2)])),
            (Shape::List(Box::new(Shape::Int)), list(vec![encode::signed_int(-1), encode::signed_int(2)])),
            (Shape::Cells(vec![Shape::Nat, Shape::Bool]), list(vec![encode::church(4), encode::tru()])),
            (Shape::Cells(vec![Shape::Int, Shape::Bool]), list(vec![encode::signed_int(-2), encode::fls()])),
            (Shape::Cells(vec![]), encode::nil()),
            (Shape::Sum(vec![vec![], vec![Shape::Nat]]), variant(1, vec![encode::church(5)])),
            (Shape::Sum(vec![vec![], vec![Shape::Int]]), variant(1, vec![encode::signed_int(-4)])),
            (Shape::Sum(vec![vec![], vec![Shape::Nat]]), variant(0, vec![])),
        ];
        for (shape, value) in cases {
            let (want, _) = normal(&value);
            let (got, status) = forced(&shape, value);
            assert_eq!(status, Status::Normalized, "{shape:?}");
            assert_eq!(got, want, "{shape:?}");
        }
    }

    /// `forcer(shape) value (\x. 7)`, reduced. The continuation drops what it is handed, so a fault in
    /// `value` stops it only where the walk itself reaches the fault.
    fn walked(shape: &Shape, value: LambdaTerm) -> (LambdaTerm, Status) {
        normal(&app(app(forcer(shape), value), abs("x", encode::church(7))))
    }

    /// `value(fault)` stops the walk, and `value` of a harmless part does not.
    fn assert_walks_to(shape: &Shape, harmless: LambdaTerm, value: impl Fn(LambdaTerm) -> LambdaTerm) {
        assert_eq!(walked(shape, value(harmless)), (encode::church(7), Status::Normalized), "{shape:?}");
        assert_ne!(walked(shape, value(encode::diverge())).1, Status::Normalized, "{shape:?}");
    }

    #[test]
    fn a_forcer_finds_a_fault_anywhere_in_its_value() {
        let nat = || encode::church(2);
        let nats = Shape::List(Box::new(Shape::Nat));
        let ints = Shape::List(Box::new(Shape::Int));
        assert_walks_to(&Shape::Nat, nat(), |x| app(encode::succ(), x));
        assert_walks_to(&Shape::Int, encode::signed_int(-2), |x| x);
        assert_walks_to(&Shape::Int, encode::fls(), |s| abs("sel", app(app(var(0), s), encode::church(2))));
        assert_walks_to(&Shape::Int, nat(), |m| app(encode::nat_to_int(), m));
        assert_walks_to(&Shape::Bool, encode::tru(), |x| x);
        assert_walks_to(&nats, nat(), |x| list(vec![x, encode::church(1)]));
        assert_walks_to(&nats, nat(), |x| list(vec![encode::church(1), x]));
        assert_walks_to(&nats, encode::nil(), |x| app(app(encode::cons(), encode::church(1)), x));
        assert_walks_to(&ints, nat(), |m| list(vec![encode::signed_int(-1), app(encode::nat_to_int(), m)]));
        let pair = Shape::Cells(vec![Shape::Nat, Shape::Bool]);
        assert_walks_to(&pair, nat(), |x| list(vec![x, encode::tru()]));
        assert_walks_to(&pair, encode::fls(), |x| list(vec![encode::church(4), x]));
        let int_pair = Shape::Cells(vec![Shape::Int, Shape::Bool]);
        assert_walks_to(&int_pair, nat(), |m| list(vec![app(encode::nat_to_int(), m), encode::tru()]));
        let option = Shape::Sum(vec![vec![], vec![Shape::Nat]]);
        assert_walks_to(&option, nat(), |x| variant(1, vec![x]));
        assert_walks_to(&option, variant(0, vec![]), |x| x);
        let int_option = Shape::Sum(vec![vec![], vec![Shape::Int]]);
        assert_walks_to(&int_option, encode::signed_int(-1), |x| variant(1, vec![x]));
    }

    /// `Tree = Leaf | Node(Tree, Nat, Tree)`, as `desugar` shapes it.
    #[test]
    fn a_recursive_shape_walks_every_level() {
        let tree = Shape::Fix(Box::new(Shape::Sum(vec![vec![], vec![Shape::Back(0), Shape::Nat, Shape::Back(0)]])));
        let leaf = || variant(0, vec![]);
        let node = |l: LambdaTerm, n: LambdaTerm, r: LambdaTerm| variant(1, vec![l, n, r]);
        let good = node(leaf(), encode::church(2), node(leaf(), encode::church(3), leaf()));
        let (want, _) = normal(&good);
        assert_eq!(forced(&tree, good), (want, Status::Normalized));
        assert_walks_to(&tree, encode::church(3), |x| node(leaf(), encode::church(2), node(leaf(), x, leaf())));
        assert_walks_to(&tree, leaf(), |x| {
            node(node(node(x, encode::church(1), leaf()), encode::church(2), leaf()), encode::church(3), leaf())
        });
    }

    /// `Rose = Node(Nat, List<Rose>, Pair)` with `Pair = (Nat, Option<Rose>)` a declared type of its own: a
    /// `Back` counts the types between it and the one it stands for.
    #[test]
    fn a_shape_refers_back_past_the_types_between() {
        let option = Shape::Fix(Box::new(Shape::Sum(vec![vec![], vec![Shape::Back(1)]])));
        let rose = Shape::Fix(Box::new(Shape::Cells(vec![Shape::Nat, Shape::List(Box::new(Shape::Back(0))), option])));
        let node = |n: LambdaTerm, kids: Vec<LambdaTerm>, next: LambdaTerm| list(vec![n, list(kids), next]);
        let end = |n: LambdaTerm| node(n, vec![], variant(0, vec![]));
        assert_walks_to(&rose, encode::church(1), |x| {
            node(encode::church(2), vec![end(encode::church(3)), end(x)], variant(0, vec![]))
        });
        assert_walks_to(&rose, encode::church(1), |x| node(encode::church(2), vec![], variant(1, vec![end(x)])));
    }

    /// `k` here drops what it is handed, so only the walk could reach the fault.
    #[test]
    fn an_opaque_value_is_handed_on_unwalked_even_a_fault() {
        let drop = abs("x", encode::church(7));
        let (got, status) = normal(&app(app(forcer(&Shape::Opaque), encode::diverge()), drop.clone()));
        assert_eq!((got, status), (encode::church(7), Status::Normalized));
        let (_, status) = normal(&app(app(forcer(&Shape::Nat), encode::diverge()), drop));
        assert_ne!(status, Status::Normalized, "a walked shape reaches the fault");
    }
}
