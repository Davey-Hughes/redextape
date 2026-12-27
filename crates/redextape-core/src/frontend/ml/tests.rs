use crate::ast::{Expr, Pattern, PatternKind, Program, Stmt, TypeExpr, TypeExprKind};
use crate::language::{Currying, Language, ParseFor};

fn program(src: &str) -> Program {
    let (program, diags) = Language::Ml.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new(), "{src}");
    program.expect("a whole parse")
}

/// The program's value, `let main = …`'s expression.
fn main_of(src: &str) -> Expr {
    *program(src).block.tail.expect("`main`")
}

/// An expression's tree in prefix form, so a test reads how it grouped.
fn shape(e: &Expr) -> String {
    match e {
        Expr::Nat { value, .. } => value.to_string(),
        Expr::Bool { value, .. } => value.to_string(),
        Expr::Var { name, .. } => name.clone(),
        Expr::List { items, .. } => format!("[{}]", items.iter().map(shape).collect::<Vec<_>>().join(" ")),
        Expr::Binary { op, lhs, rhs, .. } => format!("({op:?} {} {})", shape(lhs), shape(rhs)),
        Expr::Cons { head, tail, .. } => format!("(:: {} {})", shape(head), shape(tail)),
        Expr::Not { operand, .. } => format!("(not {})", shape(operand)),
        Expr::Neg { operand, .. } => format!("(neg {})", shape(operand)),
        Expr::Call { callee, args, .. } => {
            format!("({} {})", shape(callee), args.iter().map(shape).collect::<Vec<_>>().join(" "))
        }
        Expr::Lambda { params, body, .. } => format!("(fun {} {})", params[0].name, shape(body)),
        Expr::If { cond, then_blk, else_blk, .. } => format!(
            "(if {} {} {})",
            shape(cond),
            shape(then_blk.tail.as_deref().expect("a value")),
            shape(else_blk.as_ref().and_then(|b| b.tail.as_deref()).expect("an else")),
        ),
        Expr::Block { block, .. } => {
            let lets: Vec<_> = block
                .stmts
                .iter()
                .map(|s| match s {
                    Stmt::Let { name, value, .. } => format!("{name}={}", shape(value)),
                    Stmt::Fn { name, .. } => format!("rec {name}"),
                    other => panic!("{other:?}"),
                })
                .collect();
            format!("(let {} in {})", lets.join(" "), shape(block.tail.as_deref().expect("a value")))
        }
        Expr::Match { scrutinee, arms, .. } => format!("(match {} {})", shape(scrutinee), arms.len()),
        Expr::Tuple { items, .. } => format!("(, {})", items.iter().map(shape).collect::<Vec<_>>().join(" ")),
        Expr::Qualified { variant, .. } => variant.clone(),
        Expr::Char { value, .. } => format!("{value:?}"),
        Expr::Str { chars, .. } => format!("{:?}", chars.iter().map(|(c, _)| *c).collect::<String>()),
        other => panic!("no shape for {other:?}"),
    }
}

fn text(src: &str, span: crate::span::Span) -> &str {
    &src[span.start..span.end]
}

#[test]
fn operators_group_by_precedence_and_associativity() {
    for (src, want) in [
        ("a && not b || c", "(Or (And a (not b)) c)"),
        ("f x :: g y", "(:: (f x) (g y))"),
        ("1 + if c then 1 else 2", "(Add 1 (if c 1 2))"),
        ("1 :: 2 :: []", "(:: 1 (:: 2 []))"),
        ("f a b", "((f a) b)"),
        ("a - b - c", "(Sub (Sub a b) c)"),
        ("a + b * c", "(Add a (Mul b c))"),
        ("1 + 2 :: [] = []", "(Eq (:: (Add 1 2) []) [])"),
        ("a || b || c", "(Or a (Or b c))"),
        ("f (fun x -> x) 1", "((f (fun x x)) 1)"),
        ("let x = 1 in let y = x in y", "(let x=1 y=x in y)"),
        ("match xs with [] -> 0 | _ -> 1", "(match xs 2)"),
        ("a ^ b ^ c", "(Concat a (Concat b c))"),
        ("a = b ^ c :: d", "(Eq a (Concat b (:: c d)))"),
        ("a :: b ^ c", "(Concat (:: a b) c)"),
        ("1 + 2 ^ 3", "(Concat (Add 1 2) 3)"),
        ("a / b * c mod d", "(Mod (Mul (Div a b) c) d)"),
        ("10 - 7 mod 4", "(Sub 10 (Mod 7 4))"),
        ("a + b / c", "(Add a (Div b c))"),
        ("f a mod g b", "(Mod (f a) (g b))"),
        ("(1, f x, 'c', \"s\")", "(, 1 (f x) 'c' \"s\")"),
        ("((1, 2), 3)", "(, (, 1 2) 3)"),
    ] {
        let src = format!("let main = {src}");
        assert_eq!(shape(&main_of(&src)), want, "{src}");
    }
}

#[test]
fn a_function_binding_lowers_to_one_lambda_per_parameter() {
    let p = program("let add a b = a + b\nlet rec f x y = f x y\nand g z = z\nlet main = add 1 2");
    let [Stmt::Let { name, value, mutable: false, ty: None, .. }, f, g] = p.block.stmts.as_slice() else {
        panic!("{:?}", p.block.stmts)
    };
    assert_eq!(name, "add");
    assert_eq!(shape(value), "(fun a (fun b (Add a b)))");
    let Stmt::Fn { name, params, body, starts_run: true, .. } = f else { panic!("{f:?}") };
    assert_eq!((name.as_str(), params.len()), ("f", 1));
    assert_eq!(shape(body.tail.as_deref().expect("a body")), "(fun y ((f x) y))");
    let Stmt::Fn { name, params, starts_run: false, .. } = g else { panic!("{g:?}") };
    assert_eq!((name.as_str(), params.len()), ("g", 1), "`and` continues the run `let rec` began");
}

/// The written shape of a type, `_` for an input nothing annotated.
fn type_shape(t: &TypeExpr) -> String {
    match &t.kind {
        TypeExprKind::Named { name, args, .. } if args.is_empty() => name.clone(),
        TypeExprKind::Named { name, args, .. } => format!("{name}<{}>", type_shape(&args[0])),
        TypeExprKind::Fun { params, ret } => format!("({} -> {})", type_shape(&params[0]), type_shape(ret)),
        TypeExprKind::Infer | TypeExprKind::Refused { .. } => "_".to_string(),
        TypeExprKind::Tuple(parts) => format!("({})", parts.iter().map(type_shape).collect::<Vec<_>>().join(" * ")),
    }
}

#[test]
fn a_result_annotation_fills_the_unwritten_inputs_with_inference() {
    let p = program("let f (a : nat) b : bool list = [b]\nlet rec g a (b : nat -> nat) : nat = b a\nlet main = 0");
    let Stmt::Let { ty: Some(ty), value, .. } = &p.block.stmts[0] else { panic!("{:?}", p.block.stmts[0]) };
    assert_eq!(type_shape(ty), "(Nat -> (_ -> List<Bool>))", "k arrows for a `let` of k parameters");
    let Expr::Lambda { params, .. } = value else { panic!("{value:?}") };
    assert_eq!(params[0].ty.as_ref().map(type_shape).as_deref(), Some("Nat"));
    let Stmt::Fn { ret: Some(ret), params, .. } = &p.block.stmts[1] else { panic!("{:?}", p.block.stmts[1]) };
    assert_eq!(type_shape(ret), "((Nat -> Nat) -> Nat)", "k - 1 arrows for a `let rec` of k");
    assert_eq!(params[0].ty, None);
}

#[test]
fn a_tuple_type_binds_tighter_than_an_arrow_and_looser_than_a_suffix() {
    for (written, want) in [
        ("nat * bool", "(Nat * Bool)"),
        ("nat * bool -> nat", "((Nat * Bool) -> Nat)"),
        ("(nat * bool) list", "List<(Nat * Bool)>"),
        ("nat * bool list", "(Nat * List<Bool>)"),
        ("nat -> nat * bool", "(Nat -> (Nat * Bool))"),
        ("(nat * nat) * nat", "((Nat * Nat) * Nat)"),
        ("char * string", "(Char * String)"),
    ] {
        let src = format!("let f (x : {written}) = 0\nlet main = 0");
        let p = program(&src);
        let Stmt::Let { value: Expr::Lambda { params, .. }, .. } = &p.block.stmts[0] else { panic!("{src}") };
        assert_eq!(params[0].ty.as_ref().map(type_shape).as_deref(), Some(want), "{src}");
    }
}

/// A constructor of several fields reads `(a, b)` as its fields; one of one field reads it as a tuple.
#[test]
fn only_a_constructor_of_several_fields_reads_a_parenthesized_payload_as_its_fields() {
    let decl = "type t = P of (nat * nat) | Q of nat * nat\n";
    let p = program(&format!("{decl}let main = 0"));
    let Stmt::SumType { variants, .. } = &p.block.stmts[0] else { panic!() };
    let fields: Vec<_> = variants.iter().map(|v| v.fields.iter().map(type_shape).collect::<Vec<_>>()).collect();
    assert_eq!(fields, [vec!["(Nat * Nat)"], vec!["Nat", "Nat"]]);
    for (call, args) in [("P (1, 2)", vec!["(, 1 2)"]), ("Q (1, 2)", vec!["1", "2"]), ("P p", vec!["p"])] {
        let main = main_of(&format!("{decl}let main = {call}"));
        let Expr::Call { args: got, .. } = &main else { panic!("{call}") };
        assert_eq!(got.iter().map(shape).collect::<Vec<_>>(), args, "{call}");
    }
}

/// A quote opens a character when an escape or one character and a quote follow it; otherwise it starts
/// a type variable.
#[test]
fn a_quote_reads_as_a_character_or_a_type_variable_by_what_follows_it() {
    let src = "type ('a,'b) either = L of 'a | R of 'b\nlet main = (L 'a', '\\'', '\u{e9}', \"\\u{0}\\n\")";
    assert_eq!(shape(&main_of(src)), "(, (L 'a') '\\'' 'é' \"\\0\\n\")");
}

/// A pattern's tree: a list pattern's items, then `..rest`, `.._` or nothing.
fn pattern_shape(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wildcard => "_".to_string(),
        PatternKind::Binding(name) => name.clone(),
        PatternKind::Nat(n) => n.to_string(),
        PatternKind::Int(n) => n.to_string(),
        PatternKind::Bool(b) => b.to_string(),
        PatternKind::List { items, tail } => {
            let mut parts: Vec<_> = items.iter().map(pattern_shape).collect();
            if let Some(rest) = tail {
                parts.push(format!("..{}", rest.binding.as_ref().map_or("_", |b| b.name.as_str())));
            }
            format!("[{}]", parts.join(" "))
        }
        PatternKind::Or(alternatives) => {
            format!("({})", alternatives.iter().map(pattern_shape).collect::<Vec<_>>().join(" | "))
        }
        PatternKind::Tuple(parts) => format!("(, {})", parts.iter().map(pattern_shape).collect::<Vec<_>>().join(" ")),
        PatternKind::Char(c) => format!("{c:?}"),
        PatternKind::Str(chars) => format!("{:?}", chars.iter().map(|(c, _)| *c).collect::<String>()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cons_patterns_become_list_patterns_with_a_rest() {
    for (pattern, want) in [
        ("x :: y :: t", "[x y ..t]"),
        ("x :: _", "[x .._]"),
        ("x :: [y]", "[x y]"),
        ("x :: []", "[x]"),
        ("[x; y]", "[x y]"),
        ("(x :: t) :: r", "[[x ..t] ..r]"),
        ("0 | 1", "(0 | 1)"),
        ("true :: _ :: _", "[true _ .._]"),
        ("(x, _) :: t", "[(, x _) ..t]"),
        ("(a, (b, 'c'), \"d\")", "(, a (, b 'c') \"d\")"),
        ("(0, _) | (_, 0)", "((, 0 _) | (, _ 0))"),
    ] {
        let src = format!("let main = match e with {pattern} -> 0");
        let main = main_of(&src);
        let Expr::Match { arms, .. } = &main else { panic!("{src}") };
        assert_eq!(pattern_shape(&arms[0].pattern), want, "{src}");
    }
}

#[test]
fn each_node_keeps_the_span_of_what_it_was_written_as() {
    let src = "let rec f x y =\n  x :: y\n\nlet g a = fun b -> a\nlet main = f 1 [] (* c *)\n";
    let p = program(src);
    let Stmt::Fn { name_span, span, body, .. } = &p.block.stmts[0] else { panic!() };
    assert_eq!(text(src, *name_span), "f");
    assert_eq!(text(src, *span), "let rec f x y =\n  x :: y");
    let sugar = body.tail.as_deref().expect("a body");
    assert_eq!(text(src, sugar.span()), "y =\n  x :: y", "a sugar lambda starts at its parameter");
    let Expr::Lambda { body: cons, .. } = sugar else { panic!() };
    assert_eq!(text(src, cons.span()), "x :: y");
    let Stmt::Let { value, name_span, .. } = &p.block.stmts[1] else { panic!() };
    assert_eq!(text(src, *name_span), "g");
    let Expr::Lambda { body: written, .. } = value else { panic!() };
    assert_eq!(text(src, written.span()), "fun b -> a", "a written `fun` starts at the keyword");
    assert_eq!(text(src, p.block.tail.as_deref().expect("main").span()), "f 1 []");
    assert_eq!((p.block.span.start, p.block.span.end), (0, src.len()));
}

#[test]
fn top_level_separators_and_a_trailing_semicolon_in_a_list_are_read() {
    assert_eq!(shape(&main_of("let x = 1;;\nlet main = [x; 2;];;")), "[x 2]");
}

/// The refusal of a `.` after a number, where a float would start.
const FLOAT: &str = "unexpected `.`: floats are not supported";

/// Each refusal, with the text it is reported at.
#[test]
fn each_construct_outside_the_subset_is_refused_where_it_is_written() {
    for (src, message, at) in [
        ("let Foo = 1\nlet main = 0", "expected a name, found the constructor `Foo`", "Foo"),
        ("let x' = 1\nlet main = 0", "`x'` has a prime: names in rxML cannot contain `'`", "x'"),
        ("let main = 1 == 1", "`==` is physical equality in ML: write `=`", "=="),
        ("let main = 1 != 1", "`!=` is physical inequality in ML: write `<>`", "!="),
        ("let main = while", "`while` is not supported in rxML", "while"),
        ("(* a (* b *) let main = 0", "nested comments are not supported", "(*"),
        ("let main = 0 (* open", "this comment is never closed: add `*)`", "(*"),
        ("let x = 1", "an rxML program ends with `let main = …`, which it lacks", ""),
        ("let main = 1\nlet x = 2", "nothing may follow `let main = …`, the program's last item", "let"),
        ("let main x = x", "`main` takes no parameters or annotation: write `let main = …`", "x"),
        ("let rec main x = x", "`main` cannot be recursive: write `let main = …` last", "main"),
        ("let rec f = 1\nlet main = 0", "`let rec` binds a function: give it a parameter", "f"),
        ("let f x = x and g y = y\nlet main = 0", "`and` is supported only after `let rec`", "and"),
        (
            "let x = 1 in x\nlet main = 0",
            "a top-level `let … in` is an expression: write the program's value as `let main = …`",
            "in",
        ),
        ("let main = ()", "`()` is not supported", "()"),
        ("let main = [1, 2]", "separate list items with `;`, or write a tuple in parentheses, `[(a, b)]`", ","),
        ("let main = (f 1; 2)", "sequencing with `;` is not supported", ";"),
        ("let main = if true then 1", "an `if` needs an `else` here: without one it has no value", ""),
        ("let main = not a b", "`not` takes one argument: write `not (f x)`", "b"),
        ("let f (x : float) = x\nlet main = 0", "unbound type constructor `float`", "float"),
        ("let main = [1 : nat]", "expected `;` or `]`, found `:`", ":"),
        ("let main = 5 % 2", "unexpected `%`: write `mod` for the remainder", "%"),
        ("let main = 1.5", FLOAT, "."),
        ("let main = [1.5]", FLOAT, "."),
        ("let main = xs.0", "expected a field name after `.`, found `0`", "0"),
        ("let main = xs.Map", "expected a field name after `.`, found the constructor `Map`", "Map"),
        ("let main = List.", "expected a function name after `List.`, found the end of the file", ""),
        ("let main = List.Map", "expected a function name after `List.`, found the constructor `Map`", "Map"),
        ("let main = match x with a :: (b + 1) -> 0", "expected `)`, found `+`", "+"),
        ("main", "a top-level item is a `let` or a `type`: write the program's value as `let main = …`", "main"),
    ] {
        let (tree, diags) = Language::Ml.parse(src, ParseFor::Run);
        assert_eq!(tree, None, "{src}");
        let found = diags.iter().find(|d| d.message == message);
        let Some(d) = found else { panic!("{src}: no `{message}` in {diags:?}") };
        assert_eq!(text(src, d.span), at, "{src}");
    }
}

/// A `.` after a name or a closing bracket reads a field, binding tighter than application and `not`, and
/// one after a constructor still names a library function.
#[test]
fn a_field_read_binds_tighter_than_application() {
    for (main, expected) in [
        ("f p.x", "(f p.x)"),
        ("p.f x", "(p.f x)"),
        ("a.b.c", "a.b.c"),
        ("(g 1).x", "(g 1).x"),
        ("not p.flag", "(not p.flag)"),
        ("p.x + q.y * 2", "(Add p.x (Mul q.y 2))"),
        ("List.map f xs.items", "((List.map f) xs.items)"),
    ] {
        let src = format!("let main = {main}");
        assert_eq!(field_shape(&main_of(&src)), expected, "{src}");
    }
}

/// `shape`, with a field read written `recv.name`.
fn field_shape(e: &Expr) -> String {
    match e {
        Expr::Field { recv, name, .. } => format!("{}.{name}", field_shape(recv)),
        Expr::Call { callee, args, .. } => {
            format!("({} {})", field_shape(callee), args.iter().map(field_shape).collect::<Vec<_>>().join(" "))
        }
        Expr::Not { operand, .. } => format!("(not {})", field_shape(operand)),
        Expr::Binary { op, lhs, rhs, .. } => format!("({op:?} {} {})", field_shape(lhs), field_shape(rhs)),
        other => shape(other),
    }
}

#[test]
fn constructor_fields_must_be_grouped_even_when_the_count_is_right() {
    for call in ["Rect 2 5", "Rect (2) 5"] {
        let src = format!("type shape = Rect of nat * nat\nlet main = {call}");
        let (tree, diags) = Language::Ml.parse(&src, ParseFor::Run);
        assert!(tree.is_none(), "{src}");
        let diagnostic = &diags[0];
        assert_eq!(
            diagnostic.message,
            "the constructor `Rect` takes 2 arguments; put all fields together in parentheses, separated by commas"
        );
        assert_eq!(text(&src, diagnostic.span), call);
    }
    assert!(matches!(
        main_of("type shape = Rect of nat * nat\nlet main = Rect (2, 5)"),
        Expr::Call { ref args, .. } if args.len() == 2
    ));
}

#[test]
fn a_bare_wide_constructor_gets_brief_advice_instead_of_a_full_example() {
    let fields = ["nat"; 32].join(" * ");
    let src = format!("type wide = Wide of {fields}\nlet main = Wide");
    let (tree, diags) = Language::Ml.parse(&src, ParseFor::Run);
    assert!(tree.is_none(), "{src}");
    let [diagnostic] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!(
        diagnostic.message,
        "the constructor `Wide` takes 32 arguments; as a function, write a lambda that passes its parameters \
         together in parentheses, separated by commas"
    );
    assert_eq!(text(&src, diagnostic.span), "Wide");
}

#[test]
fn navigation_reads_on_past_a_broken_item() {
    for src in ["let x = 1 + )\nlet y = 2\nlet main = y\n", "let x = 1 + )\n  let y = 2\n  let main = y\n"] {
        assert_eq!(Language::Ml.parse(src, ParseFor::Run).0, None);
        let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
        let stmts = tree.expect("a recovered tree").block.stmts;
        assert!(matches!(stmts.as_slice(), [Stmt::Error { .. }, Stmt::Let { name, .. }] if name == "y"), "{stmts:?}");
        assert_eq!(diags.len(), 1, "{diags:?}");
    }
}

#[test]
fn forward_recovery_does_not_stop_at_an_inline_let() {
    let src = "let x = ) let y = 2\nlet main = 5";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }]), "{:?}", block.stmts);
    assert!(matches!(block.tail.as_deref(), Some(Expr::Nat { value: 5, .. })));
    let [d] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!((text(src, d.span), d.message.as_str()), (")", "expected an expression, found `)`"));
}

/// A `let` swallowed by an unfinished item can start the next declaration once the parser rewinds.
#[test]
fn navigation_goes_back_to_the_items_an_unfinished_one_swallowed() {
    for src in [
        "let x = 1 +\nlet y = 2\nlet main = y\n",
        "let x =\nlet y = 2\nlet main = y\n",
        "let x =\nlet y = 2 let main = y",
        "  let x =\n  let y = 2 let main = y",
    ] {
        let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
        let block = tree.expect("a recovered tree").block;
        assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }, Stmt::Let { name, .. }] if name == "y"), "{src}");
        assert!(matches!(block.tail.as_deref(), Some(Expr::Var { name, .. }) if name == "y"), "{src}: `main` is read");
        let [d] = diags.as_slice() else { panic!("{src}: {diags:?}") };
        assert_eq!(
            (text(src, d.span), d.message.as_str()),
            ("let", "this `let` begins the next item, so the item above it is unfinished")
        );
        assert_eq!(d.span.start, src.find("let y").unwrap(), "{src}");
    }
}

#[test]
fn navigation_recovers_aligned_indented_items() {
    let src = "  let x =\n  let y = 2\n  let main = y";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }, Stmt::Let { name, .. }] if name == "y"));
    assert!(matches!(block.tail.as_deref(), Some(Expr::Var { name, .. }) if name == "y"));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].span.start, 12);
}

#[test]
fn a_completed_local_let_keeps_the_error_in_its_body() {
    let src = "let f x =\nlet y = 1 in\nx + )\nlet main = 5";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }]), "{:?}", block.stmts);
    assert!(matches!(block.tail.as_deref(), Some(Expr::Nat { value: 5, .. })));
    let [d] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!((text(src, d.span), d.message.as_str()), (")", "expected an expression, found `)`"));
}

#[test]
fn a_more_indented_incomplete_local_let_is_not_promoted() {
    let src = "let f x =\n  let y = 1\nlet main = 5";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }]), "{:?}", block.stmts);
    assert!(matches!(block.tail.as_deref(), Some(Expr::Nat { value: 5, .. })));
    let [d] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!(d.message, "expected `in`, found `let`");
}

#[test]
fn recovery_does_not_promote_a_local_let_from_inside_parentheses() {
    let src = "  let f x = (\n  let y = 1\n  let main = 5";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.stmts.as_slice(), [Stmt::Error { .. }]), "{:?}", block.stmts);
    assert!(matches!(block.tail.as_deref(), Some(Expr::Nat { value: 5, .. })));
    let [d] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!(d.message, "expected `in`, found `let`");
}

#[test]
fn a_local_main_does_not_preempt_the_real_main_during_recovery() {
    let src = "let f x = )\nlet main = 1 in\n2\nlet main = 5";
    let (tree, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let block = tree.expect("a recovered tree").block;
    assert!(matches!(block.tail.as_deref(), Some(Expr::Nat { value: 5, .. })));
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert!(diags[1].message.contains("a top-level `let … in`"), "{diags:?}");
}

#[test]
fn parenthesized_bodies_keep_enclosing_spans_and_exact_names() {
    let src = "let rec f x = (let y = ((x)) in (y))\nlet main = f 1";
    let p = program(src);
    let Stmt::Fn { name_span, span, body, .. } = &p.block.stmts[0] else { panic!() };
    assert_eq!(text(src, *span), "let rec f x = (let y = ((x)) in (y))");
    assert_eq!(text(src, *name_span), "f");
    assert_eq!(text(src, body.span), "(let y = ((x)) in (y))");
    let Expr::Block { block, span } = body.tail.as_deref().expect("a body") else { panic!() };
    assert_eq!(text(src, *span), "let y = ((x)) in (y)");
    let Stmt::Let { name_span, span, value, .. } = &block.stmts[0] else { panic!() };
    assert_eq!(text(src, *span), "let y = ((x))");
    assert_eq!(text(src, *name_span), "y");
    assert_eq!(text(src, value.span()), "x");
    assert_eq!(text(src, block.tail.as_deref().expect("a tail").span()), "y");
}

/// A parenthesised name binds at the name, so navigation highlights it without the parentheses.
#[test]
fn a_parenthesised_binding_spans_its_name() {
    let src = "let main = match [1] with (x) :: (rest) -> rest | [] -> []";
    let main = main_of(src);
    let Expr::Match { arms, .. } = &main else { panic!() };
    let PatternKind::List { items, tail: Some(rest) } = &arms[0].pattern.kind else { panic!() };
    assert_eq!(text(src, items[0].span), "x");
    assert_eq!(text(src, rest.binding.as_ref().expect("a rest binding").span), "rest");
}

/// Each item refused as too deep leaves the depth where it found it, so the deepest nesting that
/// parses alone still parses after several refused items.
#[test]
fn a_refused_deep_item_leaves_the_depth_for_the_next() {
    let nested = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
    let parses = |src: &str| {
        let (_, diags) = Language::Ml.parse(src, ParseFor::Nav);
        !diags.iter().any(|d| d.message.contains("nested too deeply"))
    };
    let deepest = (1..).take_while(|&n| parses(&format!("let main = {}", nested(n)))).last().expect("one level parses");
    let refused = format!("let a = {}\n", nested(deepest + 1)).repeat(3);
    let (tree, diags) = Language::Ml.parse(&format!("{refused}let main = {}", nested(deepest)), ParseFor::Nav);
    assert_eq!(diags.len(), 3, "{diags:?}");
    assert!(tree.expect("a recovered tree").block.tail.is_some());
}

#[test]
fn deep_nesting_is_refused_rather_than_overflowing() {
    let deep = format!("let main = {}1{}", "(".repeat(2000), ")".repeat(2000));
    let (tree, diags) = Language::Ml.parse(&deep, ParseFor::Run);
    assert_eq!(tree, None);
    assert!(diags.iter().any(|d| d.message.contains("nested too deeply")), "{diags:?}");
}

/// Each field read is one more level of recursion in the arity pass, typeck, desugar and hover, so it
/// costs a level here too, at the field that crosses the limit, in both currying modes.
#[test]
fn a_long_field_chain_is_a_diagnostic_not_a_stack_overflow() {
    let modes = Currying::ALL.map(|currying| crate::language::Options { currying });
    let src = |n: usize| {
        let chain = format!("p{}", ".x".repeat(n));
        format!("type r = {{ x : r }}\nlet f p = [{chain}; {chain}]\nlet main = 0")
    };
    let refused = |src: &str, options| {
        let (tree, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
        let at = diags.iter().find(|d| d.message == "field chain nested too deeply").map(|d| d.span.start);
        assert!(tree.is_none() || at.is_none(), "{diags:?}");
        at
    };
    for options in modes {
        assert!(refused(&src(20_000), options).is_some(), "{options:?}");
        // Under the limit the chain parses, checks and lowers, and the level is given back once the chain
        // ends, so the first chain in the list does not count against the second.
        let deepest = (1..).take_while(|&n| refused(&src(n), options).is_none()).last().expect("one read parses");
        let limit = crate::parser::MAX_PARSE_DEPTH as usize;
        assert!((limit - 10..limit).contains(&deepest), "{deepest} reads fit");
        assert!(crate::run_with(Language::Ml, options, &src(deepest)).is_ok(), "{options:?}");
        let past = src(deepest + 1);
        let last_read = past.find("[p.").expect("the first chain") + 1 + 2 * (deepest + 1);
        assert_eq!(refused(&past, options), Some(last_read), "{options:?}");
        assert_eq!(&past[last_read..=last_read], "x");
    }
}

/// A chain is charged from its receiver's height, so chains under parentheses, `((p.x…).x…).x…`, add up
/// rather than each fitting alone: every chain of this nest fits at its own paren level, the whole is a
/// spine past twenty thousand reads, and it is refused at the second read of the chain around the
/// innermost, which fills the limit.
#[test]
fn chains_under_parentheses_count_their_receivers_height() {
    let modes = Currying::ALL.map(|currying| crate::language::Options { currying });
    let program = |body: &str| format!("type r = {{ x : r }}\nlet f p = {body}\nlet main = 0");
    let at_level = |j: usize, k: usize| program(&format!("{}p{}{}", "(".repeat(j), ".x".repeat(k), ")".repeat(j)));
    let parses = |src: &str| Language::Ml.parse_with(src, ParseFor::Run, modes[0]).1.is_empty();
    // The most reads a chain takes alone inside `j` parentheses.
    let budget = |j: usize| {
        let (mut lo, mut hi) = (0, crate::parser::MAX_PARSE_DEPTH as usize);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if parses(&at_level(j, mid)) { lo = mid } else { hi = mid - 1 }
        }
        lo
    };
    let reads: Vec<usize> = (0..).map(budget).take_while(|&b| b >= 3).map(|b| b - 1).collect();
    let n = reads.len() - 1;
    let mut body = format!("{}p{}", "(".repeat(n), ".x".repeat(reads[n]));
    for k in reads[..n].iter().rev() {
        body.push(')');
        body.push_str(&".x".repeat(*k));
    }
    assert!(reads.iter().sum::<usize>() > 20_000, "the nest is {} reads", reads.iter().sum::<usize>());
    let nest = program(&body);
    let crossing = nest.find(')').expect("a closing parenthesis") + 4;
    assert_eq!(&nest[crossing..=crossing], "x");
    for options in modes {
        let (tree, diags) = Language::Ml.parse_with(&nest, ParseFor::Run, options);
        assert!(tree.is_none(), "{options:?}");
        let at: Vec<_> =
            diags.iter().filter(|d| d.message == "field chain nested too deeply").map(|d| d.span.start).collect();
        assert_eq!(at, [crossing], "{options:?}");
        let shallow = program("((p.x.x).x.x).x");
        assert!(crate::run_with(Language::Ml, options, &shallow).is_ok(), "{options:?}");
    }
}

#[test]
fn postfix_types_count_toward_the_nesting_limit() {
    let levels = crate::parser::MAX_PARSE_DEPTH as usize;
    program(&format!("let xs : nat{} = []\nlet main = 0", " list".repeat(levels - 1)));
    let half = " list".repeat(levels / 2);
    let deep = format!("let xs : (nat{half}){half} = []\nlet main = 0");
    let (tree, diags) = Language::Ml.parse(&deep, ParseFor::Run);
    assert!(tree.is_none(), "the grouped and outer suffixes together exceed the depth limit");
    assert!(diags.iter().any(|d| d.message == "type nested too deeply"), "{diags:?}");
}

#[test]
fn synthesized_arrows_count_toward_the_nesting_limit() {
    let levels = crate::parser::MAX_PARSE_DEPTH as usize;
    let params = "x ".repeat(levels - 1);
    program(&format!("let f {params}: nat = 0\nlet main = 1"));
    let deep_type = " list".repeat(levels - 1);
    for binding in [
        format!("let f {params}x : nat = 0"),
        format!("let f x (y : nat{deep_type}) : nat = 0"),
        format!("let rec f x y : nat{deep_type} = []"),
    ] {
        let src = format!("{binding}\nlet main = 1");
        let (tree, diags) = Language::Ml.parse(&src, ParseFor::Run);
        assert!(tree.is_none(), "the annotation exceeds the depth limit after currying");
        assert!(diags.iter().any(|d| d.message == "type nested too deeply"), "{diags:?}");
    }
}

/// Each refusal tuples, strings, characters, `/`, `mod` and `function` bring, from the parser or the
/// checker, with the text it is reported at, in both currying modes.
#[test]
fn each_everyday_refusal_is_reported_where_it_is_written() {
    for (src, message, at) in [
        ("let main = match 1, 2 with _ -> 0", "a tuple is written in parentheses, `(a, b)`", ","),
        ("let a, b = (1, 2)\nlet main = a", "a tuple is written in parentheses, `(a, b)`", ","),
        ("let main = match (1, 2) with a, b -> a", "a tuple is written in parentheses, `(a, b)`", ","),
        (
            "let main = match [(1, 2)] with [a, b] -> 0 | _ -> 1",
            "separate list items with `;`, or write a tuple in parentheses, `[(a, b)]`",
            ",",
        ),
        ("let main = let ([], b) = ([1], 2) in b", "refutable pattern in `let`: `(_ :: _, _)` is not covered", "[], b"),
        ("let main = let (a, b) : nat * nat = (1, 2) in a", "a pattern cannot be annotated", ":"),
        ("let main = let (x) = 1 in x", "only a name, a tuple or a record pattern can stand here", "x"),
        ("let f 0 = 1\nlet main = f 0", "a parameter is a name, `_`, or a tuple or record pattern", "0"),
        ("let main = fun (x :: r) -> x", "a parameter is a name, `_`, or a tuple or record pattern", "x :: r"),
        ("let f (0, b) = b\nlet main = f (0, 1)", "non-exhaustive match: `(1, _)` is not covered", "(0, b)"),
        ("let main = fun () -> 1", "`()` is not supported", "()"),
        (
            "type t = Q of nat * bool\nlet main = let p = (1, true) in Q p",
            "the constructor `Q` takes 2 arguments, but is given 1",
            "Q p",
        ),
        (
            "type t = Q of nat * bool\nlet main = Q ((1, true))",
            "the constructor `Q` takes 2 arguments, but is given 1",
            "Q ((1, true))",
        ),
        (
            "type t = A of nat -> nat * bool\nlet main = 0",
            "a function field among several is written in parentheses: `(t -> u)`",
            "nat -> nat",
        ),
        ("type string = S\nlet main = 0", "`string` is a built-in type and cannot be declared", "string"),
        ("type char = S\nlet main = 0", "`char` is a built-in type and cannot be declared", "char"),
        ("let main = \"\\065\"", "`\\0` is not an escape in rxML: write `\\u{0}`", "\\0"),
        ("let main = '\\0'", "`\\0` is not an escape in rxML: write `\\u{0}`", "\\0"),
        ("let main = \"\\b\"", "unknown character escape `\\b`", "\\b"),
        ("let main = 'ab'", "a character literal holds one character; use `\"…\"` for a string", "'ab'"),
        ("let main = 1 ^ 2", "type mismatch: expected `string`, found `{integer}`", "1"),
        ("let main = \"1\" + \"2\"", "`+` adds numbers: join strings with `^`", "\"1\""),
        ("let main = (function [] -> 0) [1]", "non-exhaustive match: `_ :: _` is not covered", "function"),
        (
            "let rec len : nat list -> nat = function [] -> 0 | _ :: r -> 1 + len r\nlet main = len []",
            "`let rec` binds a function: give it a parameter",
            "len",
        ),
        ("let rec len = fun xs -> 0\nlet main = len []", "`let rec` binds a function: give it a parameter", "len"),
        ("let main = fst 1", "type mismatch: expected `'a * 'b`, found `{integer}`", "fst 1"),
    ] {
        for currying in Currying::ALL {
            let options = crate::language::Options { currying };
            let analysis = crate::analyze_with(Language::Ml, options, src);
            assert!(analysis.core.is_none(), "{src} must not compile ({currying:?})");
            let found = analysis.diagnostics.iter().find(|d| d.message == message);
            let Some(d) = found else { panic!("{src}: no `{message}` in {:?}", analysis.diagnostics) };
            assert_eq!(text(src, d.span), at, "{src} ({currying:?})");
        }
    }
}

/// `(fun a b -> a + b) "1" "2"` is refused: rxML's `+` constrains its operands to `{integer}` before
/// it is applied, where the shared rule would wait and join two strings.
#[test]
fn plus_settles_at_integer_before_its_operands_are_known() {
    for currying in Currying::ALL {
        let options = crate::language::Options { currying };
        let analysis = crate::analyze_with(Language::Ml, options, "let main = (fun a b -> a + b) \"1\" \"2\"");
        assert!(analysis.core.is_none(), "{currying:?}");
        assert!(
            analysis.diagnostics.iter().any(|d| d.message == "type mismatch: expected `{integer}`, found `string`"),
            "{:?}",
            analysis.diagnostics
        );
    }
}

#[test]
fn ml_unary_minus_ocaml_precedence_and_patterns() {
    for (src, want) in [
        ("f - 3", "(Sub f 3)"),
        ("f -3", "(Sub f 3)"),
        ("f (-3)", "(f (neg 3))"),
        ("-f x", "(neg (f x))"),
        ("-2 + 3", "(Add (neg 2) 3)"),
        ("1 + -2", "(Add 1 (neg 2))"),
        ("-1 :: xs", "(:: (neg 1) xs)"),
        ("Some (-1)", "(Some (neg 1))"),
        ("-a * b", "(Mul (neg a) b)"),
        ("a * -b", "(Mul a (neg b))"),
        ("- -3", "(neg (neg 3))"),
    ] {
        let src = format!("let main = {src}");
        assert_eq!(shape(&main_of(&src)), want, "{src}");
    }

    let matched = main_of("let main = match x with -1 -> 0 | -9223372036854775808 -> 1 | _ -> 2");
    let Expr::Match { arms, .. } = &matched else { panic!("expected Match") };
    assert_eq!(pattern_shape(&arms[0].pattern), "-1");
    assert_eq!(pattern_shape(&arms[1].pattern), i64::MIN.to_string());
    assert_eq!(pattern_shape(&arms[2].pattern), "_");

    let (bad, diags) = Language::Ml.parse("let main = match x with -9223372036854775809 -> 0 | _ -> 1", ParseFor::Run);
    assert!(bad.is_none());
    assert_eq!(diags[0].message, "integer literal `-9223372036854775809` is out of range for `int`");
    // The lexer refuses the digits themselves, so the sign adds no second error.
    let (_, diags) = Language::Ml.parse("let main = match x with -18446744073709551616 -> 0 | _ -> 1", ParseFor::Run);
    assert_eq!(diags.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["this number is too large"]);

    let p = program("let f (x : int) : int = -x\nlet main = f 1");
    let Stmt::Let { ty: Some(ret), value: Expr::Lambda { params, .. }, .. } = &p.block.stmts[0] else {
        panic!("{:?}", p.block.stmts[0]);
    };
    assert_eq!(type_shape(ret), "(Int -> Int)");
    assert_eq!(params[0].ty.as_ref().map(type_shape).as_deref(), Some("Int"));
    let field = crate::ast::Param {
        name: "x".to_string(),
        span: crate::span::Span::new(0, 1),
        ty: params[0].ty.clone(),
        pattern: None,
    };
    assert_eq!(super::display::field_text(&field, &[]), "x : int");
}

/// The lexer and the parser each keep their first hundred diagnostics and count the rest in one line
/// at the end, as the redextape and rxC parsers do.
#[test]
fn the_diagnostic_cap_bounds_the_lexers_and_the_parsers_reports() {
    let messages = |src: &str, purpose| {
        let (program, diags) = Language::Ml.parse(src, purpose);
        (program, diags.into_iter().map(|d| (d.span.start, d.message)).collect::<Vec<_>>())
    };
    let src = format!("{}let main = 1\n", "$\n".repeat(300));
    let (program, found) = messages(&src, ParseFor::Run);
    assert!(program.is_none());
    assert_eq!(found.len(), 101);
    assert_eq!(found[99], (198, "unexpected `$`: `$` cannot appear in a name".to_string()));
    assert_eq!(found[100], (src.len(), "200 further character and literal errors not reported".to_string()));

    let src = format!("{}let main = 1\n", "let \n".repeat(300));
    let (program, found) = messages(&src, ParseFor::Nav);
    assert_eq!(found.len(), 101);
    assert_eq!(found[99], (5 * 100, "expected a name, found `let`".to_string()));
    assert_eq!(found[100], (src.len(), "200 further parse errors not reported".to_string()));
    // Recovery itself does not stop at the cap: every broken item is still in the tree.
    assert_eq!(program.expect("a recovered tree").block.stmts.len(), 300);
}
