//! The all-at-once option: what each mode lowers functions, applications and written arrows to, what
//! each name owes, and `Program.curried`.

use crate::ast::{Expr, Program, Stmt, TypeExpr, TypeExprKind};
use crate::language::{Currying, Language, Options, ParseFor};

const ALL: Options = Options { currying: Currying::AllAtOnce };

fn program_with(currying: Currying, src: &str) -> Program {
    let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, Options { currying });
    assert_eq!(diags, Vec::new(), "{src}");
    program.expect("a whole parse")
}

fn all(src: &str) -> Program {
    program_with(Currying::AllAtOnce, src)
}

fn main_of(p: &Program) -> &Expr {
    p.block.tail.as_deref().expect("`main`")
}

/// An expression in prefix form with every parameter and argument: `(fun a b body)`, `(f a b)`.
fn shape(e: &Expr) -> String {
    let list = |es: &[Expr]| es.iter().map(shape).collect::<Vec<_>>().join(" ");
    match e {
        Expr::Nat { value, .. } => value.to_string(),
        Expr::Bool { value, .. } => value.to_string(),
        Expr::Var { name, .. } => name.clone(),
        Expr::List { items, .. } => format!("[{}]", list(items)),
        Expr::Binary { op, lhs, rhs, .. } => format!("({op:?} {} {})", shape(lhs), shape(rhs)),
        Expr::Cons { head, tail, .. } => format!("(:: {} {})", shape(head), shape(tail)),
        Expr::Neg { operand, .. } => format!("(neg {})", shape(operand)),
        Expr::Call { callee, args, .. } => format!("({} {})", shape(callee), list(args)),
        Expr::Lambda { params, body, .. } => {
            let names: Vec<_> = params.iter().map(|p| p.name.as_str()).collect();
            format!("(fun {} {})", names.join(" "), shape(body))
        }
        Expr::If { cond, then_blk, else_blk, .. } => format!(
            "(if {} {} {})",
            shape(cond),
            shape(then_blk.tail.as_deref().expect("a value")),
            shape(else_blk.as_ref().and_then(|b| b.tail.as_deref()).expect("an else")),
        ),
        Expr::Block { block, .. } => {
            let lets: Vec<_> = block.stmts.iter().map(stmt_shape).collect();
            format!("(let {} in {})", lets.join(" "), shape(block.tail.as_deref().expect("a value")))
        }
        Expr::Match { scrutinee, arms, .. } => {
            let arms: Vec<_> = arms.iter().map(|a| shape(&a.body)).collect();
            format!("(match {} {})", shape(scrutinee), arms.join(" | "))
        }
        other => panic!("no shape for {other:?}"),
    }
}

fn stmt_shape(s: &Stmt) -> String {
    match s {
        Stmt::Let { name, value, .. } => format!("{name}={}", shape(value)),
        Stmt::Fn { name, params, body, .. } => {
            let names: Vec<_> = params.iter().map(|p| p.name.as_str()).collect();
            format!("rec {name} {} = {}", names.join(" "), shape(body.tail.as_deref().expect("a body")))
        }
        other => panic!("{other:?}"),
    }
}

/// Every top-level binding, then `main`.
fn whole(p: &Program) -> String {
    let mut parts: Vec<_> = p.block.stmts.iter().map(stmt_shape).collect();
    parts.push(format!("main={}", shape(main_of(p))));
    parts.join("; ")
}

/// A written type, a function type listing every parameter: `(Nat Nat -> Nat)`.
fn type_shape(t: &TypeExpr) -> String {
    match &t.kind {
        TypeExprKind::Named { name, args, .. } if args.is_empty() => name.clone(),
        TypeExprKind::Named { name, args, .. } => format!("{name}<{}>", type_shape(&args[0])),
        TypeExprKind::Fun { params, ret } => {
            let ps: Vec<_> = params.iter().map(type_shape).collect();
            format!("({} -> {})", ps.join(" "), type_shape(ret))
        }
        TypeExprKind::Infer | TypeExprKind::Refused { .. } => "_".to_string(),
        TypeExprKind::Tuple(_) => panic!("no tuple types"),
    }
}

/// Number generated names by first appearance so the shapes still check which binding a use names.
fn normalized_names(s: &str) -> String {
    use std::fmt::Write as _;
    let mut parts = s.split("$ml$");
    let mut out = parts.next().unwrap_or_default().to_owned();
    let mut ids = std::collections::HashMap::new();
    for part in parts {
        let end = part.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(part.len());
        let next = ids.len();
        let id = ids.entry(&part[..end]).or_insert(next);
        write!(out, "${id}{}", &part[end..]).unwrap();
    }
    out
}

#[test]
fn every_parameter_lowers_into_one_function() {
    let p = all("let add a b = a + b\nlet rec f x y = f x y\nand g z = z\nlet mul = fun a b -> a * b\n\
                 let k = 7\nlet main = add 1 2");
    assert_eq!(
        whole(&p),
        "add=(fun a b (Add a b)); rec f x y = (f x y); rec g z = z; mul=(fun a b (Mul a b)); k=7; main=(add 1 2)"
    );
    let starts: Vec<_> = p
        .block
        .stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::Fn { starts_run, .. } => Some(*starts_run),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [true, false], "`and` continues the run `let rec` began");
    let curried = program_with(Currying::Curried, "let add a b = a + b\nlet main = add 1 2");
    assert_eq!(whole(&curried), "add=(fun a (fun b (Add a b))); main=((add 1) 2)");
}

#[test]
fn a_result_annotation_types_one_function_of_every_parameter() {
    let p = all("let f (a : nat) b : bool list = [b]\nlet rec g a (b : nat -> nat) : nat = b a\n\
                 let h : nat = 1\nlet main = 0");
    let Stmt::Let { ty: Some(ty), .. } = &p.block.stmts[0] else { panic!("{:?}", p.block.stmts[0]) };
    assert_eq!(type_shape(ty), "(Nat _ -> List<Bool>)", "one function type for a `let` of k parameters");
    let Stmt::Fn { ret: Some(ret), params, .. } = &p.block.stmts[1] else { panic!("{:?}", p.block.stmts[1]) };
    assert_eq!(type_shape(ret), "Nat", "the written result for a `let rec`");
    assert_eq!(
        params.iter().map(|p| p.ty.as_ref().map(type_shape)).collect::<Vec<_>>(),
        [None, Some("(Nat -> Nat)".into())]
    );
    let Stmt::Let { ty: Some(ty), value, .. } = &p.block.stmts[2] else { panic!("{:?}", p.block.stmts[2]) };
    assert_eq!((type_shape(ty).as_str(), shape(value).as_str()), ("Nat", "1"), "no parameters keeps its shape");
}

#[test]
fn a_written_arrow_chain_is_one_function_and_parentheses_group() {
    for (written, all_at_once, curried) in [
        ("nat -> nat -> nat", "(Nat Nat -> Nat)", "(Nat -> (Nat -> Nat))"),
        ("(nat -> nat) -> nat -> nat", "((Nat -> Nat) Nat -> Nat)", "((Nat -> Nat) -> (Nat -> Nat))"),
        ("nat -> (nat -> nat)", "(Nat -> (Nat -> Nat))", "(Nat -> (Nat -> Nat))"),
        ("(nat -> nat -> nat) list -> nat", "(List<(Nat Nat -> Nat)> -> Nat)", "(List<(Nat -> (Nat -> Nat))> -> Nat)"),
    ] {
        let src = format!("let f (g : {written}) = 0\nlet main = 0");
        for (currying, want) in [(Currying::AllAtOnce, all_at_once), (Currying::Curried, curried)] {
            let p = program_with(currying, &src);
            let Stmt::Let { value: Expr::Lambda { params, .. }, .. } = &p.block.stmts[0] else { panic!() };
            assert_eq!(params[0].ty.as_ref().map(type_shape).as_deref(), Some(want), "{currying:?} {written}");
        }
    }
}

#[test]
fn both_function_shapes_print_as_ml_arrows() {
    use crate::ty::Ty;
    let n = || Box::new(Ty::Nat);
    let curried = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Fun(vec![Ty::Nat], n())));
    let all_at_once = Ty::Fun(vec![Ty::Nat, Ty::Nat], n());
    assert_eq!(Language::Ml.type_text(&curried), "nat -> nat -> nat");
    assert_eq!(Language::Ml.type_text(&all_at_once), "nat -> nat -> nat");
    let higher = Ty::Fun(vec![Ty::Fun(vec![Ty::Nat, Ty::Nat], n()), Ty::Nat], n());
    assert_eq!(Language::Ml.type_text(&higher), "(nat -> nat -> nat) -> nat -> nat");
}

#[test]
fn an_application_passes_what_its_head_owes() {
    for (src, want) in [
        ("add 1 2", "(add 1 2)"),
        ("add 1", "(fun $0 (add 1 $0))"),
        ("add x", "(fun $0 (add x $0))"),
        ("add true", "(fun $0 (add true $0))"),
        ("add (1 + 1)", "(let $0=(Add 1 1) in (fun $1 (add $0 $1)))"),
        ("add3 [1] (head [])", "(let $0=[1] $1=(head []) in (fun $2 (add3 $0 $1 $2)))"),
        ("add3 1 (2 + 2)", "(let $0=(Add 2 2) in (fun $1 (add3 1 $0 $1)))"),
        ("pick false 5", "((pick false) 5)"),
        ("add3 1 2 3", "(add3 1 2 3)"),
        ("(add) 1", "(add 1)"),
        ("(add 1) 2", "((fun $0 (add 1 $0)) 2)"),
        ("(fun a b -> a) 1 2", "((fun a b a) 1 2)"),
        ("head (add 1 2 :: [])", "(head (:: (add 1 2) []))"),
    ] {
        let p =
            all(&format!("let add a b = a + b\nlet add3 a b c = a + b + c\nlet pick b = fun x -> x\nlet main = {src}"));
        assert_eq!(normalized_names(&shape(main_of(&p))), want, "{src}");
    }
}

#[test]
fn minted_names_are_distinct_and_do_not_copy_source_names() {
    let long = "parameter".repeat(4096);
    let p = all(&format!("let f {long} a1 b = b\nlet alias = f\nlet main = let g = alias (1 + 1) (2 + 2) in g 3"));
    let Expr::Block { block, .. } = main_of(&p) else { panic!() };
    let Some(Stmt::Let { value: Expr::Block { block: inner, .. }, .. }) = block.stmts.first() else { panic!() };
    let mut names: Vec<_> = inner
        .stmts
        .iter()
        .map(|s| match s {
            Stmt::Let { name, .. } => name.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    let Some(Expr::Lambda { params, .. }) = inner.tail.as_deref() else { panic!() };
    names.extend(params.iter().map(|p| p.name.clone()));
    assert_eq!(names.len(), 3);
    assert!(names.iter().all(|n| n.starts_with("$ml$") && n.len() < 16));
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
}

#[test]
fn generated_nodes_take_the_application_span() {
    let src = "let add a b = a + b\nlet main = (add) (1 + 1)";
    let p = all(src);
    let main = main_of(&p);
    assert_eq!(&src[main.span().start..main.span().end], "(add) (1 + 1)", "an application spans its parentheses");
    let src = "let add a b = a + b\nlet main = add (1 + 1)";
    let p = all(src);
    let Expr::Block { block, span } = main_of(&p) else { panic!() };
    assert_eq!(&src[span.start..span.end], "add (1 + 1)");
    let Some(Stmt::Let { value, span: let_span, .. }) = block.stmts.first() else { panic!() };
    assert_eq!((&src[value.span().start..value.span().end], *let_span), ("1 + 1", *span));
    let Some(Expr::Lambda { span: lambda, body, .. }) = block.tail.as_deref() else { panic!() };
    assert_eq!((*lambda, body.span()), (*span, *span));
}

#[test]
fn a_received_function_takes_all_its_arguments_in_one_call() {
    let p = all("let add a b = a + b let ap add x = add x let main = ap (fun y -> y * 3) 4 + add 1 2");
    assert_eq!(
        whole(&p),
        "add=(fun a b (Add a b)); ap=(fun add x (add x)); main=(Add (ap (fun y (Mul y 3)) 4) (add 1 2))"
    );
    let p = all("let ap2 (f : nat -> nat -> nat) x y = f x y let add a b = a + b let main = ap2 add 1 2");
    assert_eq!(whole(&p), "ap2=(fun f x y (f x y)); add=(fun a b (Add a b)); main=(ap2 add 1 2)");
    let p = all("let pick b = if b then (fun x -> x + 1) else (fun x -> x * 2) let main = pick false 5");
    assert_eq!(shape(main_of(&p)), "((pick false) 5)");
    let p = all("let apply1 g = g 1 let add a b = a + b let main = apply1 add 2");
    assert_eq!(shape(main_of(&p)), "((apply1 add) 2)");
}

#[test]
fn what_a_name_owes_follows_aliases_partial_applications_and_scope() {
    for (src, want) in [
        // An alias owes what its name owes, and a partial application what it left.
        ("let add a b = a + b let main = let g = add in g 1 2", "(let g=add in (g 1 2))"),
        (
            "let add3 a b c = a + b + c let main = let g = add3 1 in let h = g 2 in h 3",
            "(let g=(fun $0 $1 (add3 1 $0 $1)) h=(fun $2 (g 2 $2)) in (h 3))",
        ),
        // A pattern binding, a parameter and a let of unknown arity shadow the function.
        (
            "let add a b = a + b let main = match [add] with add :: _ -> add 1 2 | [] -> 0",
            "(match [add] (add 1 2) | 0)",
        ),
        (
            "let add a b = a + b let main = match [add] with f :: _ when f 1 2 = 3 -> add 1 | _ -> fun x -> x",
            "(match [add] (fun $0 (add 1 $0)) | (fun x x))",
        ),
        ("let add a b = a + b let main = let add = head [add] in add 1 2", "(let add=(head [add]) in (add 1 2))"),
        ("let add a b = a + b let main = (fun add -> add 1 2) add", "((fun add (add 1 2)) add)"),
        // A nonrecursive right-hand side sees the scope before it.
        ("let f a b = a + b let main = let f = f 1 in f 2", "(let f=(fun $0 (f 1 $0)) in (f 2))"),
        // A recursive group sees all of itself, a later member included.
        (
            "let main = let rec f x = g x 1 and g a b = a + b in f 2",
            "(let rec f x = (g x 1) rec g a b = (Add a b) in (f 2))",
        ),
    ] {
        assert_eq!(normalized_names(&shape(main_of(&all(src)))), want, "{src}");
    }
}

#[test]
fn a_partial_application_evaluates_what_it_does_not_copy_first() {
    let src = "let add a b = a + b let main = let _f = add (head []) in 5";
    for currying in Currying::ALL {
        let got = crate::run_with(Language::Ml, Options { currying }, src);
        assert!(matches!(got, Err(crate::RunError::Runtime(_))), "{currying:?} gave {got:?}");
    }
}

fn many_partial_applications(main: &str) -> String {
    format!("let wide {}= 0\nlet xs = [{}]\nlet after = 5\n{main}", "x ".repeat(256), "(wide 1);".repeat(512))
}

#[test]
fn partial_application_expansion_is_bounded_on_complete_input() {
    let src = many_partial_applications("let main = after");
    let (run, diagnostics) = Language::Ml.parse_with(&src, ParseFor::Run, ALL);
    assert!(run.is_none(), "the compiler must not receive an over-budget tree");
    assert_expansion_diagnostic(&src, &diagnostics);

    let (nav, diagnostics) = Language::Ml.parse_with(&src, ParseFor::Nav, ALL);
    assert_expansion_diagnostic(&src, &diagnostics);
    assert_eq!(shape(main_of(&nav.expect("navigation keeps its tree"))), "after");
}

fn assert_expansion_diagnostic(src: &str, diags: &[crate::diagnostic::Diagnostic]) {
    let limits: Vec<_> = diags.iter().filter(|d| d.message.contains("partial application expansion limit")).collect();
    assert_eq!(limits.len(), 1, "{diags:?}");
    let span = limits[0].span;
    assert_eq!(&src[span.start..span.end], "wide 1");
    assert_eq!(Some(span.start), src.match_indices("wide 1").nth(195).map(|(at, _)| at));
}

#[test]
fn discarded_run_skips_expansion_but_recovered_navigation_is_bounded() {
    let src = many_partial_applications("let main = (");
    let (run, diagnostics) = Language::Ml.parse_with(&src, ParseFor::Run, ALL);
    assert!(run.is_none());
    assert!(!diagnostics.is_empty());
    assert!(diagnostics.iter().all(|d| !d.message.contains("expansion limit")), "{diagnostics:?}");

    let (nav, diagnostics) = Language::Ml.parse_with(&src, ParseFor::Nav, ALL);
    assert_expansion_diagnostic(&src, &diagnostics);
    let nav = nav.expect("navigation keeps the declarations before the unfinished main");
    assert!(nav.block.stmts.iter().any(|s| matches!(s, Stmt::Let { name, .. } if name == "after")));
}

#[test]
fn navigation_still_lowers_partial_applications_after_recovering_a_declaration() {
    let src = "let add a b = a + b\nlet broken = )\nlet g = add 1\nlet main = g 2";
    let (nav, diagnostics) = Language::Ml.parse_with(src, ParseFor::Nav, ALL);
    assert_eq!(diagnostics.len(), 1);
    let nav = nav.expect("navigation keeps the recovered tree");
    let [_, Stmt::Error { .. }, Stmt::Let { name, value, .. }] = nav.block.stmts.as_slice() else {
        panic!("the declarations on both sides of the error survived")
    };
    assert_eq!(name, "g");
    assert_eq!(normalized_names(&shape(value)), "(fun $0 (add 1 $0))");
    assert_eq!(shape(main_of(&nav)), "(g 2)");
}

#[test]
fn a_received_function_given_more_arguments_than_it_takes_is_an_arity_error() {
    let src = "let apply1 g = g 1 let add a b = a + b let main = apply1 add 2";
    assert_eq!(crate::run_in(Language::Ml, src).unwrap(), crate::value::Value::Int(3));
    let analysis = crate::analyze_with(Language::Ml, ALL, src);
    let messages: Vec<_> = analysis.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages, ["this function takes 1 argument(s) but 2 were supplied"]);
}

#[test]
fn the_curried_flag_says_whether_lowering_split_anything_or_read_a_library_name() {
    let read = |stem: &str| {
        let path = format!("{}/../../web/src/examples/{stem}.rxml", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    for (src, curried) in [
        (read("map-fold"), true),
        (read("fact"), false),
        ("let rec f x y = x let main = 1".to_string(), true),
        ("let f x y = x let main = 1".to_string(), true),
        ("let main = (fun x y -> x) 1".to_string(), true),
        ("let main = head [1]".to_string(), false),
        ("let f (g : nat -> nat -> nat) = 1 let main = f".to_string(), false),
        ("let main = 1 + head []".to_string(), false),
        // A library name fixes the mode, so its library is the one built in it, though nothing splits.
        ("let main = List.length [1]".to_string(), true),
        ("let main = (List.rev) [1]".to_string(), true),
    ] {
        assert_eq!(program_with(Currying::Curried, &src).curried, curried, "{src}");
        assert!(!all(&src).curried, "all at once never sets it: {src}");
    }
    let (nav, _) = Language::Ml.parse("let f x y = x let main = (", ParseFor::Nav);
    assert!(nav.expect("a recovered tree").curried);
}

/// The options change only the rxML tree: the same source is refused, recovered and limited
/// alike, and C and redextape read the same tree, diagnostics and value under both.
#[test]
fn the_mode_changes_no_refusal_and_no_other_language() {
    let levels = crate::parser::MAX_PARSE_DEPTH as usize;
    let deep_type = " list".repeat(levels - 1);
    for src in [
        "let main = add 1 2 3 4".to_string(),
        "let f x = x\nlet g = (\nlet main = f 1".to_string(),
        "let f = fun -> 1 let main = 1".to_string(),
        format!("let f {}x : nat = 0\nlet main = 1", "x ".repeat(levels - 1)),
        format!("let rec f x y : nat{deep_type} = []\nlet main = 1"),
        format!("let f (g : {}nat) = 1\nlet main = 1", "nat -> ".repeat(levels)),
        format!("let main = {}1{}", "(".repeat(400), ")".repeat(400)),
        "let main = $x".to_string(),
    ] {
        let read = |currying| {
            let (tree, diags) = Language::Ml.parse_with(&src, ParseFor::Nav, Options { currying });
            (tree.is_some(), diags)
        };
        assert_eq!(read(Currying::AllAtOnce), read(Currying::Curried), "{src}");
        let run = |currying| Language::Ml.parse_with(&src, ParseFor::Run, Options { currying }).0.is_some();
        assert_eq!(run(Currying::AllAtOnce), run(Currying::Curried), "{src}");
    }
    for (language, src) in [
        (Language::C, "nat add(nat a, nat b) { return a + b; } nat main() { return add(1, 2); }"),
        (Language::Redextape, "fn add(a, b) { a + b } add(1, 2)"),
        (Language::C, "nat add(nat a) { return a; } nat main() { return add(1, 2); }"),
        (Language::Redextape, "fn add(a, b) { a + b } add(1)"),
    ] {
        let read = |currying| {
            let options = Options { currying };
            let analysis = crate::analyze_with(language, options, src);
            let value = crate::run_with(language, options, src).ok();
            (language.parse_with(src, ParseFor::Run, options), analysis.diagnostics, value)
        };
        assert_eq!(read(Currying::AllAtOnce), read(Currying::Curried), "{src}");
    }
}

#[test]
fn each_mode_has_one_name() {
    for (c, name) in [(Currying::Curried, "curried"), (Currying::AllAtOnce, "all-at-once")] {
        assert_eq!((c.name(), Currying::parse(name)), (name, Some(c)));
    }
    assert_eq!(Currying::ALL, [Currying::Curried, Currying::AllAtOnce]);
    assert_eq!(Currying::default(), Currying::Curried);
    for other in ["all_at_once", "AllAtOnce", "Curried", "sideways", ""] {
        assert_eq!(Currying::parse(other), None, "{other:?}");
    }
}

#[cfg(feature = "serde")]
#[test]
fn each_mode_serializes_by_its_name() {
    for c in Currying::ALL {
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(json, format!("\"{}\"", c.name()));
        assert_eq!(serde_json::from_str::<Currying>(&json).unwrap(), c);
    }
    assert!(serde_json::from_str::<Currying>("\"all_at_once\"").is_err());
}
