//! The two-way oracle (§10.1): for every demo program, the reference tree-walker's result equals
//! the decoded lambda normal form.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::{BinOp, Core, NodeGen, NodeId};
use redextape_core::desugar::desugar;
use redextape_core::interp;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::ty::Ty;
use redextape_core::value::Value;
use redextape_core::{RunError, run};
use std::cell::RefCell;
use std::sync::Arc;

/// Every program the reference runs to a value, the lambda backend must run to a normal form that
/// decodes (guided by that value's type) to the SAME value.
fn assert_oracle_agrees(src: &str) {
    let reference = run(src);
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
    match (reference, lambda) {
        (Ok(rv), LambdaRun::Reduced(nf)) => {
            // Decode the lambda normal form guided by the reference value's type; it must equal it.
            assert_eq!(decode(&nf, &rv), Some(rv.clone()), "reference vs lambda disagree for: {src}");
        }
        (Err(RunError::Runtime(_)), LambdaRun::HitCap) => {
            // A reference runtime fault (e.g. head(nil)) has no finite lambda normal form — acceptable.
        }
        (r, l) => panic!("oracle mismatch for {src}:\n  reference={r:?}\n  lambda={l:?}"),
    }
}

/// Compare `interp::eval` against `run_lambda` + both `decode` and `decode_lambda_ty_opaque`.
fn assert_core_oracle_agrees(label: &str, core: &Core, ty: &Ty) -> Value {
    let rv = interp::eval(core).unwrap_or_else(|e| panic!("{label}: reference failed: {e:?}"));
    let want = rv.observable();
    let lambda = run_lambda(core, MAX_REDUCTION_STEPS);
    let LambdaRun::Reduced(nf) = lambda else {
        panic!("{label}: expected LambdaRun::Reduced, got {lambda:?}");
    };
    assert_eq!(decode(&nf, &rv), Some(want.clone()), "{label}: reference vs lambda witness decode");
    assert_eq!(decode_lambda_ty_opaque(&nf, ty), Some(want), "{label}: lambda opaque type decode");
    rv
}

/// Assert fault parity between `interp::eval` (`RuntimeError`) and `run_lambda` (`HitCap`).
fn assert_core_oracle_faults(label: &str, core: &Core) {
    let reference = interp::eval(core);
    assert!(reference.is_err(), "{label}: expected reference RuntimeError, got {reference:?}");
    // Diverging fault terms never reach normal form, so a tight cap halts Ω fast.
    let lambda = run_lambda(core, 20_000);
    assert!(matches!(lambda, LambdaRun::HitCap), "{label}: expected LambdaRun::HitCap, got {lambda:?}");
}

/// Ergonomic Core builder using interior mutability for `NodeId` allocation in nested test trees.
#[derive(Default)]
struct CoreBuilder(RefCell<NodeGen>);

impl CoreBuilder {
    fn fresh(&self) -> NodeId {
        self.0.borrow_mut().fresh()
    }

    fn int(&self, v: i64) -> Core {
        Core::Int(self.fresh(), v)
    }

    fn nat(&self, v: u64) -> Core {
        Core::Nat(self.fresh(), v)
    }

    fn bin(&self, op: BinOp, a: Core, b: Core) -> Core {
        Core::BinOp(self.fresh(), op, Box::new(a), Box::new(b))
    }

    fn ap(&self, callee: &str, args: Vec<Core>) -> Core {
        Core::Apply(self.fresh(), Box::new(self.var(callee)), args)
    }

    fn var(&self, name: &str) -> Core {
        Core::Var(self.fresh(), name.into())
    }

    fn lam(&self, params: &[&str], body: Core) -> Core {
        Core::Lambda(self.fresh(), params.iter().map(|s| (*s).to_string()).collect(), Arc::new(body))
    }

    fn list_of(&self, elems: Vec<Core>) -> Core {
        let mut acc = self.var("$nil");
        for elem in elems.into_iter().rev() {
            acc = self.ap("$cons", vec![elem, acc]);
        }
        acc
    }

    /// Construct a recursive `map(xs, f)` in Core and apply it to `(list, func_name)`.
    fn map_with_builtin(&self, list: Core, func_name: &str) -> Core {
        let mapped_head =
            Core::Apply(self.fresh(), Box::new(self.var("f")), vec![self.ap("$head", vec![self.var("xs")])]);
        let mapped_tail = self.ap("map", vec![self.ap("$tail", vec![self.var("xs")]), self.var("f")]);
        let body = Core::If(
            self.fresh(),
            Box::new(self.ap("$is_empty", vec![self.var("xs")])),
            Box::new(self.var("$nil")),
            Box::new(self.ap("$cons", vec![mapped_head, mapped_tail])),
        );
        Core::LetRec {
            id: self.fresh(),
            name: "map".into(),
            value: Box::new(self.lam(&["xs", "f"], body)),
            body: Box::new(self.ap("map", vec![list, self.var(func_name)])),
        }
    }
}

#[test]
fn two_way_oracle_on_the_demo_suite() {
    let demos = [
        "1 + 2 * 3",
        "3 - 5",
        "if 2 > 1 { 10 } else { 20 }",
        "let add1 = |x| x + 1; add1(41)",
        "head(cons(7, nil))",
        "[1, 2, 3]",
        "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
        "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)",
        "\
            fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
            fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
            fn add(a, b) { a + b }\n\
            fn add1(x) { x + 1 }\n\
            fold([3, 1, 2].map(add1), 0, add)",
        "int(5)",
        "nat(int(5))",
        "int(3) == int(3)",
        "int(3) != int(4)",
        "[int(1), int(2)] == [int(1), int(2)]",
    ];
    for src in demos {
        assert_oracle_agrees(src);
    }
}

#[test]
fn two_way_oracle_on_signed_core_programs() {
    let b = CoreBuilder::default();

    // Arithmetic and truncating division/remainder across all four sign quadrants.
    for (label, op, lhs, rhs) in [
        ("-3 + 5", BinOp::IAdd, -3, 5),
        ("3 - 5", BinOp::ISub, 3, 5),
        ("-3 - -5", BinOp::ISub, -3, -5),
        ("-3 * 4", BinOp::IMul, -3, 4),
        ("-3 * -4", BinOp::IMul, -3, -4),
        ("-3 * 0", BinOp::IMul, -3, 0),
        ("-3 + 3", BinOp::IAdd, -3, 3),
        ("7 / 2", BinOp::IDiv, 7, 2),
        ("-7 / 2", BinOp::IDiv, -7, 2),
        ("7 / -2", BinOp::IDiv, 7, -2),
        ("-7 / -2", BinOp::IDiv, -7, -2),
        ("7 % 2", BinOp::IMod, 7, 2),
        ("-7 % 2", BinOp::IMod, -7, 2),
        ("7 % -2", BinOp::IMod, 7, -2),
        ("-7 % -2", BinOp::IMod, -7, -2),
        ("-1 / 2", BinOp::IDiv, -1, 2),
        ("-4 % 2", BinOp::IMod, -4, 2),
    ] {
        assert_core_oracle_agrees(label, &b.bin(op, b.int(lhs), b.int(rhs)), &Ty::Int);
    }

    // All six signed comparisons across negative, zero, and positive pairs (including unequal negatives).
    for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
        for (lhs, rhs) in
            [(-5, -2), (-3, -3), (-2, -5), (-3, 0), (-3, 2), (0, -2), (0, 0), (0, 2), (2, -3), (2, 2), (2, 5)]
        {
            assert_core_oracle_agrees(&format!("{op:?}({lhs}, {rhs})"), &b.bin(op, b.int(lhs), b.int(rhs)), &Ty::Bool);
        }
    }

    // Conversions (direct calls and first-class map with int/nat).
    for (label, core, ty) in [
        ("int(0)", b.ap("int", vec![b.nat(0)]), Ty::Int),
        ("int(6)", b.ap("$int", vec![b.nat(6)]), Ty::Int),
        ("nat(0)", b.ap("nat", vec![b.int(0)]), Ty::Nat),
        ("nat(6)", b.ap("$nat", vec![b.int(6)]), Ty::Nat),
    ] {
        assert_core_oracle_agrees(label, &core, &ty);
    }
    let map_int = b.map_with_builtin(b.list_of(vec![b.nat(0), b.nat(3)]), "int");
    assert_core_oracle_agrees("map(int)", &map_int, &Ty::List(Box::new(Ty::Int)));
    let map_nat = b.map_with_builtin(b.list_of(vec![b.int(0), b.int(4)]), "nat");
    assert_core_oracle_agrees("map(nat)", &map_nat, &Ty::List(Box::new(Ty::Nat)));

    // Compound List<Int> [-2, 0, 3].
    let list_core = b.list_of(vec![b.int(-2), b.int(0), b.int(3)]);
    assert_core_oracle_agrees("list_int", &list_core, &Ty::List(Box::new(Ty::Int)));

    // Recursive signed LetRec sum: -3 + -2 + -1 + 0 = -6.
    let cond = b.bin(BinOp::IEq, b.var("n"), b.int(0));
    let rec_step = b.bin(BinOp::IAdd, b.var("n"), b.ap("sum", vec![b.bin(BinOp::IAdd, b.var("n"), b.int(1))]));
    let sum_fn = b.lam(&["n"], Core::If(b.fresh(), Box::new(cond), Box::new(b.int(0)), Box::new(rec_step)));
    let sum_core = Core::LetRec {
        id: b.fresh(),
        name: "sum".into(),
        value: Box::new(sum_fn),
        body: Box::new(b.ap("sum", vec![b.int(-3)])),
    };
    assert_eq!(assert_core_oracle_agrees("letrec_sum", &sum_core, &Ty::Int), Value::Int(-6));

    // Store-passing let mut / while accumulating signed Int: 1 + (-2 + -1 + 0 + 1) = -1.
    let loop_cond = b.bin(BinOp::ILe, b.var("i"), b.int(1));
    let add_acc = Core::Assign(b.fresh(), "acc".into(), Box::new(b.bin(BinOp::IAdd, b.var("acc"), b.var("i"))));
    let inc_i = Core::Assign(b.fresh(), "i".into(), Box::new(b.bin(BinOp::IAdd, b.var("i"), b.int(1))));
    let loop_body = Core::Seq(
        b.fresh(),
        Box::new(add_acc),
        Box::new(Core::Seq(b.fresh(), Box::new(inc_i), Box::new(Core::Unit(b.fresh())))),
    );
    let while_node = Core::While(b.fresh(), Box::new(loop_cond), Box::new(loop_body));
    let acc_body = Core::Seq(b.fresh(), Box::new(while_node), Box::new(b.var("acc")));
    let while_core = Core::Let {
        id: b.fresh(),
        name: "i".into(),
        mutable: true,
        value: Box::new(b.int(-2)),
        body: Box::new(Core::Let {
            id: b.fresh(),
            name: "acc".into(),
            mutable: true,
            value: Box::new(b.int(1)),
            body: Box::new(acc_body),
        }),
    };
    assert_eq!(assert_core_oracle_agrees("while_acc", &while_core, &Ty::Int), Value::Int(-1));

    // Fault parity: 7 / 0, -7 % 0, nat(-1).
    for (label, core) in [
        ("7 / 0", b.bin(BinOp::IDiv, b.int(7), b.int(0))),
        ("-7 % 0", b.bin(BinOp::IMod, b.int(-7), b.int(0))),
        ("nat(-1)", b.ap("nat", vec![b.int(-1)])),
    ] {
        assert_core_oracle_faults(label, &core);
    }
}

#[test]
fn signed_int_demands_fault_when_unread() {
    use redextape_core::core::Shape;

    let b = CoreBuilder::default();
    let unread = |shape: Shape, expr: Core| Core::Let {
        id: b.fresh(),
        name: "_x".into(),
        mutable: false,
        value: Box::new(Core::Demand(b.fresh(), shape, Box::new(expr))),
        body: Box::new(b.nat(7)),
    };

    let list_int = Shape::List(Box::new(Shape::Int));
    for (label, faulting, harmless) in [
        (
            "unread idiv 1/0",
            unread(Shape::Int, b.bin(BinOp::IDiv, b.int(1), b.int(0))),
            unread(Shape::Int, b.bin(BinOp::IDiv, b.int(4), b.int(2))),
        ),
        (
            "unread int(1/0)",
            unread(Shape::Int, b.ap("$int", vec![b.bin(BinOp::Div, b.nat(1), b.nat(0))])),
            unread(Shape::Int, b.ap("$int", vec![b.bin(BinOp::Div, b.nat(4), b.nat(2))])),
        ),
        (
            "unread [Int] with faulting element",
            unread(list_int.clone(), b.list_of(vec![b.int(-1), b.bin(BinOp::IDiv, b.int(1), b.int(0))])),
            unread(list_int, b.list_of(vec![b.int(-1), b.bin(BinOp::IDiv, b.int(4), b.int(2))])),
        ),
    ] {
        assert_core_oracle_faults(label, &faulting);
        assert_eq!(assert_core_oracle_agrees(&format!("{label} (twin)"), &harmless, &Ty::Nat), Value::Nat(7));
    }

    // Surface `.rxt` desugaring emits `Core::Demand(_, Shape::Int, ...)` for unread `int(...)` bindings.
    for (fault_src, ok_src) in [
        ("let _ = int(1 / 0); 7", "let _ = int(4 / 2); 7"),
        ("let _ = [int(1), int(1 / 0)]; 7", "let _ = [int(1), int(4 / 2)]; 7"),
    ] {
        let fault_core = desugar(&parse(fault_src).0.expect("parses"));
        assert_core_oracle_faults(fault_src, &fault_core);
        let ok_core = desugar(&parse(ok_src).0.expect("parses"));
        assert_eq!(assert_core_oracle_agrees(ok_src, &ok_core, &Ty::Int), Value::Int(7));
    }
}
