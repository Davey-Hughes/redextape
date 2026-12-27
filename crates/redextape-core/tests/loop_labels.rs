//! Labelled loops, `break 'a` and `continue 'a`, through the public entry points: what each program runs to, what
//! the parser, the exit check and the lints say about a label, and how the formatter writes one.
//! `three_way_oracle.rs` runs `LABEL_DEMOS`, the same programs, on every backend.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that shared a
//! test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::language::{Language, ParseFor};
use redextape_core::typeck::result_type;
use redextape_core::{RunError, Severity, analyze, format, run};

/// `src` run by the reference interpreter, printed as the program would write it.
fn shown(src: &str) -> String {
    let value = run(src).unwrap_or_else(|e| panic!("{src} should run: {e:?}"));
    let (prog, _) = Language::Redextape.parse(src, ParseFor::Run);
    let ty = result_type(&prog.unwrap()).unwrap();
    Language::Redextape.value_text(&value, &ty, 100).unwrap()
}

/// `marked` without its `«»`, and what each pair encloses, with where it starts.
fn marks(marked: &str) -> (String, Vec<(usize, String)>) {
    let (mut src, mut found) = (String::new(), Vec::new());
    for (i, piece) in marked.split(['«', '»']).enumerate() {
        if i % 2 == 1 {
            found.push((src.len(), piece.to_string()));
        }
        src.push_str(piece);
    }
    (src, found)
}

/// The program `marked` spells says exactly `messages`, each at `severity` and at its own mark, in order.
fn says(marked: &str, severity: Severity, messages: &[&str]) -> String {
    let (src, found) = marks(marked);
    let said: Vec<_> = analyze(&src)
        .diagnostics
        .into_iter()
        .map(|d| (d.severity, d.message, (d.span.start, src[d.span.start..d.span.end].to_string())))
        .collect();
    let want: Vec<_> = messages.iter().zip(found).map(|(m, at)| (severity, (*m).to_string(), at)).collect();
    assert_eq!(said, want, "{src}");
    src
}

/// The program is refused with one error, `message`, at the mark.
fn refused(marked: &str, message: &str) {
    let src = says(marked, Severity::Error, &[message]);
    assert!(matches!(run(&src), Err(RunError::Static(_))), "{src} must not run");
}

/// The program is accepted with exactly these warnings, each at its mark.
fn warned(marked: &str, messages: &[&str]) -> String {
    says(marked, Severity::Warning, messages)
}

const BREAK: &str =
    "let mut n = 0; 'outer: loop { let mut i = 0; while i < 5 { n += 1; if n == 7 { break 'outer; } i += 1; } } n";
const MIDDLE: &str = "let mut n = 0; for a in 0..3 { 'mid: for b in 0..3 { for c in 0..3 { n += 1; if c == 1 { break 'mid; } } \
                      n += 3; } n += 5; } n";
const GUARD_CLAUSE: &str = "fn f(c) { let mut n = 0; 'a: loop { if c { return 7; } else { while true { break 'a; } } n = 9; \
                            break; } n } (f(true), f(false))";
const VALUE_BLOCK: &str = "let mut n = 0; 'a: loop { let v = { while true { break 'a; } 2 }; n = v; break; } n";

#[test]
fn a_labelled_break_gives_its_loop_the_value() {
    for (src, want) in [
        (
            "let r = 'find: loop { for row in [[1, 2], [3, 8], [9]] { for x in row { if x > 5 { break 'find x; } } } \
             break 0; }; r",
            "8",
        ),
        (
            "fn f(x) { 'a: loop { let v = loop { if x == 0 { break 'a 4; } break x; }; break v + 10; } } (f(0), f(2))",
            "(4, 12)",
        ),
        ("let r = 'a: loop { loop { break 'a loop { break 3 } } }; r", "3"),
        // The value's type is the named loop's, not the nearest one's.
        (
            "let r = 'a: loop { let n = loop { if true { break 'a \"s\"; } break 1; }; assert(n > 0); break \"n\"; }; r",
            "\"s\"",
        ),
        // A bare one gives `Unit`, which no variable needs.
        ("'a: loop { loop { break 'a } } 5", "5"),
        // The value's own exits leave what they name, before the `break` around them does.
        ("let r = 'a: loop { loop { break (break 'a 6); } }; r", "6"),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

#[test]
fn a_labelled_continue_steps_its_loop() {
    for (src, want) in [
        ("let mut c = 0; 'next: for n in 2..12 { for d in 2..n { if n % d == 0 { continue 'next; } } c += 1; } c", "5"),
        ("let mut s = 0; 'o: for i in 1..=3 { for j in 1..=3 { if j == i { continue 'o; } s += j; } } s", "4"),
        (
            "let mut xs = [1, 2, 3, 4]; let mut s = 0; 'w: while let [h, t @ ..] = xs { xs = t; for k in 0..3 { \
             if k == h { continue 'w; } } s += h; } s",
            "7",
        ),
        // Out of a `loop` that stands as a value, with more of the outer body after it.
        (
            "let mut s = 0; 'o: for i in 0..4 { let v = loop { if i % 2 == 0 { continue 'o; } break i; }; s += v; } s",
            "4",
        ),
        // At the very end of both bodies, where a bare `continue` needs no flag.
        ("let mut n = 0; 'o: while n < 3 { n += 1; loop { continue 'o } } n", "3"),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

#[test]
fn a_labelled_exit_and_a_return_share_a_loop() {
    let src = "fn f(k) { let mut n = 0; 'a: loop { loop { n += 1; if n == k { return n; } if n == 5 { break 'a; } \
               if n % 2 == 0 { continue 'a; } } } n + 10 } (f(3), f(9))";
    assert_eq!(shown(src), "(3, 15)");
}

/// A `while`'s condition stands outside its own loop and a `while let`'s value inside, so each exit counts from there.
#[test]
fn an_exit_in_a_loops_head_names_a_loop_around_it() {
    for (src, want) in [
        ("let mut n = 0; 'a: loop { loop { while (if n == 3 { break 'a } else { n < 10 }) { n += 1; } } } n", "3"),
        (
            "let mut n = 0; 'a: loop { while let [h, t @ ..] = (if n == 2 { break 'a } else { [1] }) { n += 1; } n += 10; } n",
            "2",
        ),
        // The `while let`'s own label, which its value sees; the bare `break` there ends the same loop.
        ("let mut n = 0; 'a: while let [h, ..] = (if n == 2 { break 'a } else { [1] }) { n += h; } n", "2"),
        ("let mut n = 0; while let [h, ..] = (if n == 2 { break } else { [1] }) { n += h; } n", "2"),
        // A `for`'s list or bound stands outside its own loop, so the label is the outer loop's.
        (
            "let mut n = 0; 'a: loop { n += 1; 'a: for i in (if n == 2 { break 'a } else { [n] }) { continue 'a; } } n",
            "2",
        ),
        (
            "let mut n = 0; 'a: loop { n += 1; loop { for i in 0..(if n == 2 { break 'a } else { 1 }) { continue 'a; } } } n",
            "2",
        ),
        // The condition sets one flag and the body another, each for a loop further out.
        (
            "let mut n = 0; 'a: loop { 'b: loop { while (if n == 5 { break 'a } else { true }) { n += 1; if n == 2 { continue 'b; } \
             if n == 4 { continue 'a; } } } } n",
            "5",
        ),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

/// The loop between stops at once: nothing after the exit runs, so what would fault there does not.
#[test]
fn nothing_after_a_crossing_exit_runs() {
    let src = "fn f(xs) { 'a: loop { for i in 0..2 { break 'a; } head(xs); } 1 } f([])";
    assert_eq!(shown(src), "1");
    let src = "fn f(xs) { let mut n = 0; 'a: loop { while (if n == 0 { true } else { head(xs) == 1 }) { n += 1; break 'a; } } n } f([])";
    assert_eq!(shown(src), "1");
}

/// Each loop between the exit and the loop it names tests the exit's flag, or it would run on: the `for` over `c`
/// in the first would turn once more each time, and the `while` in the second would count to its own end.
#[test]
fn a_labelled_exit_ends_the_loops_it_crosses() {
    assert_eq!(shown(MIDDLE), "21");
    assert_eq!(shown(BREAK), "7");
}

/// A branch whose only exit crosses a loop of its own still leaves: it is no place for the rest of the body, and
/// a value holding it is lifted onto the spine.
#[test]
fn a_branch_that_leaves_an_outer_loop_skips_the_rest() {
    assert_eq!(shown(GUARD_CLAUSE), "(7, 0)");
    assert_eq!(shown(VALUE_BLOCK), "0");
}

/// `exits::breaks_loop` counts the loops between: a `break` from an inner loop ends the one it names, so what follows
/// that loop is reachable, and one for a loop further out does not end this one.
#[test]
fn a_loop_left_only_from_an_inner_loop_ends() {
    warned(BREAK, &[]);
    warned("let mut c = true; 'a: loop { while c { c = false; break 'a; } } 5", &[]);
    warned("let mut n = 0; 'a: loop { for i in 0..loop { break 'a; } { n += i; } } n", &[]);
    warned("let r = 'a: loop { loop { break (break 'a 6); } }; r", &[]);
    // The inner `loop` never falls through, so the outer body ends with it.
    let src = warned("let mut n = 0; 'a: loop { loop { break 'a; } «n = 1;» } n", &["unreachable code"]);
    assert_eq!(shown(&src), "0");
}

/// A `let … else`'s `else` block and a `?` are no loops: a label's count is of the loop bodies crossed from there.
#[test]
fn an_else_block_and_a_question_mark_add_nothing_to_a_labels_count() {
    for (src, want) in [
        (
            "let mut s = 0; 'a: for xs in [[1, 2], [3, 0, 4], [7], [5]] { for x in xs { let n @ 1..=9 = x else { continue 'a; }; s += n; if n == 7 { break 'a } } s += 10; } s",
            "23",
        ),
        (
            "let xs = [3, 4]; let mut i = 0; let mut s = 0; 'a: loop { loop { let Option::Some(x) = xs.get(i) else { break 'a; }; s += x; i += 1; } } s",
            "7",
        ),
        (
            "fn f(xs) { let mut s = 0; 'a: for x in xs { loop { s += x?; continue 'a; } } Option::Some(s) } (f([Option::Some(1), Option::Some(2)]), f([Option::Some(1), Option::None]))",
            "(Some(3), None)",
        ),
        (
            "fn f(o) { 'a: loop { if true { while true { let Option::Some(x) = o else { break 'a; }; return x; } } } 0 } (f(Option::Some(4)), f(Option::None))",
            "(4, 0)",
        ),
        ("let mut n = 0; 'a: loop { n += 1; let v = { let 1..=2 = n else { break 'a; }; 5 }; n += v; } n", "7"),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

/// `exits::breaks_loop` and `exits::has_exit` read an `else` block at the depth of its `let`.
#[test]
fn a_loop_left_only_from_an_else_block_ends() {
    let head = "let mut o = Option::Some(1);";
    // The one way out of either loop is the `else`, so the `5` runs.
    let src =
        format!("{head} 'a: loop {{ loop {{ let Option::Some(_) = o else {{ break 'a; }}; o = Option::None; }} }} 5");
    warned(&src, &[]);
    assert_eq!(shown(&src), "5");
    // The inner loop never falls through, so the outer body ends with it.
    let src = format!(
        "{head} 'a: loop {{ loop {{ let Option::Some(_) = o else {{ break 'a; }}; o = Option::None; }} «o = Option::None;» }} 5"
    );
    let src = warned(&src, &["unreachable code"]);
    assert_eq!(shown(&src), "5");
    // For its own loop, with no label.
    warned(&format!("{head} loop {{ let Option::Some(_) = o else {{ break; }}; o = Option::None; }} 5"), &[]);
}

/// A label works beside each other new form: in a `name @`'s loop, on a loop over `type`, and in an exit whose value
/// holds a `?`.
#[test]
fn labels_stand_beside_patterns_aliases_and_question_marks() {
    let src = "type Row = List<Int>; let rows: List<Row> = [[1, 2], [3]]; let mut n = 0; \
               'a: for type in rows { for x @ 0..=2 in [0] { n += x; } for y in type { if y == 2 { continue 'a; } n += y; } } n";
    let ds: Vec<_> = analyze(src).diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(ds, ["refutable pattern in `for`: `3` is not covered"]);
    let src = "type Row = List<Int>; let rows: List<Row> = [[1, 2], [3]]; let mut n = 0; \
               'a: for type @ _ in rows { for y in type { if y == 2 { continue 'a; } n += y; } } n";
    assert_eq!(shown(src), "4");
    let src = "fn f(o) { let r = 'a: loop { loop { break 'a o? + 1; } }; Option::Some(r) } (f(Option::Some(1)), f(Option::None))";
    assert_eq!(shown(src), "(Some(2), None)");
    let src = "let mut xs = [1, 2, 30, 4]; let mut s = 0; 'w: while let all @ [x @ 0..=9, r @ ..] = xs { xs = r; \
               for _ in [0] { if x == 2 { continue 'w; } s += all.len(); } } s";
    assert_eq!(shown(src), "4");
}

/// A `while`'s test reads a flag its condition sets once. `lower_exiting_while_at` puts that read there itself, so
/// `loop_at` must not add another, which would change the Core of programs with no label.
#[test]
fn a_flag_the_condition_sets_is_tested_once() {
    let src = "let mut n = 0; for i in 0..2 { while if i == 0 { continue } else { false } { } n += 1; } n";
    let core = format!("{:?}", analyze(src).core.unwrap());
    // Declared, reset and set, then read by the guards after the condition and the `while`, and by the test.
    assert_eq!(core.matches("$continue").count(), 6, "{core}");
}

#[test]
fn an_exit_that_names_no_loop_it_can_reach_is_refused_once() {
    for marked in [
        "loop { break «'b»; }",
        "break «'b»",
        "'a: loop { break; } loop { continue «'a»; }",
        // A `for`'s list stands outside its loop, and so does its label.
        "'a: for i in (if true { break «'a» } else { [1] }) { }",
        // Its value is still checked, and says nothing more.
        "loop { break «'b» 1; }",
        "loop { break «'b»; // don't\n}",
    ] {
        let name = &marks(marked).1[0].1;
        refused(marked, &format!("unknown label `{name}`"));
    }
}

#[test]
fn a_label_cannot_be_named_from_a_closure_or_fn_inside_its_loop() {
    let refusal = |exit: &str| format!("`{exit}` cannot leave a closure or `fn`");
    refused("'a: loop { let f = |x: Int| { «break 'a»; }; break; }", &refusal("break"));
    refused("'a: loop { let f = |x: Int| { «continue 'a»; }; break; }", &refusal("continue"));
    refused("'a: loop { fn g() { loop { «break 'a»; } } break; }", &refusal("break"));
    refused("'a: while (|| «break 'a»)() { }", &refusal("break"));
    // The body's own loop of the name is the nearer one.
    assert_eq!(shown("'a: loop { let f = || { 'a: loop { break 'a 3 } }; break; } 1"), "1");
}

#[test]
fn a_labelled_break_with_a_value_needs_a_loop_expression() {
    let message = "`break` with a value is only allowed in a `loop`";
    refused("'a: while true { loop { «break 'a 1»; } }", message);
    refused("'a: for i in 0..1 { loop { «break 'a i»; } }", message);
    refused("'a: while let [h, ..] = [1] { loop { «break 'a h»; } }", message);
    assert_eq!(shown("let r = 'a: loop { while true { break 'a 1; } }; r"), "1");
}

/// A bare exit in a `while`'s condition is for the loop around the `while`, so one that names the `while` is refused
/// and never taken to an outer loop of the same name.
#[test]
fn a_while_condition_cannot_name_its_own_loop() {
    let message = "an exit in a `while` condition cannot name its own loop";
    refused("let c = true; 'a: while (if c { break «'a» } else { true }) { }", message);
    refused("let c = true; 'a: while (if c { continue «'a» } else { true }) { }", message);
    refused("let c = true; 'a: loop { 'a: while (if c { break «'a» } else { true }) { } }", message);
    refused("let c = true; 'a: while loop { if c { break «'a»; } break true } { }", message);
}

#[test]
fn a_label_stands_only_before_a_loop() {
    let message = "a label names a `loop`, `while` or `for`";
    for marked in [
        "«'a»: { 1 }",
        "«'a»: 'b: loop { break 'b; }",
        "«'a»: 'b: while true { break 'b; }",
        "«'a»: let x = 1; x",
        "let mut x = 1; «'a»: x = 2; x",
        "let x = «'a»: 5; x",
        "let x = «'a»: -5; x",
        "{ «'a»: }",
        "[«'a»: ]",
        // Rust's labelled block, which ends a statement there.
        "«'a»: { 1 } 2",
        "«'a»: { break 'a; } 1",
        "{ «'a»: { 1 } 2 }",
        "«'a»: ",
    ] {
        refused(marked, message);
    }
    let (src, at) = marks("«'a»: «'b»: 1");
    let said: Vec<_> = analyze(&src).diagnostics.into_iter().map(|d| (d.span.start, d.message)).collect();
    assert_eq!(said, at.into_iter().map(|(start, _)| (start, message.to_string())).collect::<Vec<_>>());
}

/// The bracket nothing opened is an error with a label before it as without one, and only once.
#[test]
fn a_label_before_a_stray_bracket_adds_one_error() {
    for close in ["}", ")", "]"] {
        let label = "a label names a `loop`, `while` or `for`";
        says(&format!("let _x = 1; «{close}»"), Severity::Error, &["expected an expression"]);
        says(&format!("«'a»: «{close}»"), Severity::Error, &[label, "expected an expression"]);
    }
}

/// The error for a name no label can have.
fn reserved(name: &str) -> String {
    format!("`{name}` cannot be a label: use another name")
}

#[test]
fn a_keyword_or_an_underscore_cannot_be_a_label() {
    refused("«'loop»: loop { }", &reserved("'loop"));
    refused("«'_»: loop { }", &reserved("'_"));
    refused("«'in»: for i in 0..1 { }", &reserved("'in"));
    refused("«'true»: while true { }", &reserved("'true"));
    // A keyword only where a declaration starts, but one all the same.
    refused("«'type»: loop { break 'type; }", &reserved("'type"));
    // The exits that name it still find it, so the one mistake is one error.
    refused("«'loop»: loop { loop { break 'loop; } }", &reserved("'loop"));
    assert_eq!(shown("'_a: loop { break '_a 1 }"), "1");
    assert_eq!(shown("'loops: loop { break 'loops 1 }"), "1");
}

/// Its exits find the loop, so they add nothing.
#[test]
fn a_label_with_a_letter_outside_ascii_is_refused_once() {
    let message = "a label is made of ASCII letters, digits and `_`";
    for marked in [
        "«'é»: loop { break 'é; }",
        "«'aé»: loop { loop { continue 'aé; } }",
        "«'日本»: while true { break '日本; }",
        "loop { break «'é»; }",
    ] {
        refused(marked, message);
    }
    refused("«'é»: 5", "a label names a `loop`, `while` or `for`");
    refused("let c = «'é»; c", "unterminated character literal");
}

/// Rust reserves `'static`, though `static` is no keyword here. The exits that name such a loop add no error.
#[test]
fn a_static_label_is_refused_once_at_its_loop() {
    for marked in [
        "«'static»: loop { }",
        "«'static»: while true { }",
        "«'static»: while let [_] = [1] { }",
        "«'static»: for i in 0..1 { }",
        "«'static»: for i in [1] { }",
        "let r = «'static»: loop { loop { break 'static 1; } }; r",
        "«'static»: loop { while true { continue 'static; } break 'static; }",
        "«'static»: loop { let f = || { break 'static }; break; }",
        "«'static»: while (if true { break 'static } else { true }) { }",
    ] {
        refused(marked, &reserved("'static"));
    }
    assert_eq!(shown("'statics: loop { break 'statics 1 }"), "1");
    assert_eq!(shown("'_static: loop { break '_static 1 }"), "1");
}

/// With no such loop around it, an exit that names a reserved label says that, and not that the label is unknown:
/// no loop could be given it.
#[test]
fn an_exit_that_names_a_reserved_label_no_loop_has_is_refused_once() {
    for name in ["'static", "'_", "'loop"] {
        for exit in ["break «»", "continue «»", "break «» 1"] {
            for around in ["loop { EXIT; }", "'a: loop { EXIT; break 'a; }", "EXIT"] {
                let marked = around.replace("EXIT", &exit.replace("«»", &format!("«{name}»")));
                refused(&marked, &reserved(name));
            }
        }
    }
    let both = [reserved("'static"), reserved("'static")];
    says("«'static»: loop { break; } loop { break «'static»; }", Severity::Error, &[&both[0], &both[1]]);
}

#[test]
fn a_labelled_loop_after_break_needs_parentheses() {
    let message = "put a labelled `loop` after `break` in parentheses";
    refused("loop { break «'a»: loop { } }", message);
    refused("loop { break «'a»: loop { break 'a 1 } + 1; }", message);
    assert_eq!(shown("loop { break ('a: loop { break 'a 1 }) }"), "1");
    // With a label of the `break`'s own the next one can only be the value's, and `return` names no loop.
    assert_eq!(shown("'x: loop { break 'x 'a: loop { break 'a 1 } }"), "1");
    assert_eq!(shown("fn f() { return 'a: loop { break 'a 1 } } f()"), "1");
}

#[test]
fn a_continue_with_a_label_takes_no_value() {
    let message = "`continue` takes no value";
    refused("'a: loop { continue 'a «3»; }", message);
    refused("'a: loop { continue 'a «'b»; }", message);
    refused("loop { continue «'a»: loop { } }", message);
}

/// A label with no `:` where an expression or a pattern starts is a character literal missing its quote. It alone is
/// consumed, so the rest of the line is still read.
#[test]
fn a_label_where_a_value_belongs_is_an_unterminated_character() {
    let message = "unterminated character literal";
    refused("let c = «'a»; c", message);
    refused("let c = 'x'; match c { «'a» => 1, _ => 2 }", message);
    refused("let c = 'x'; match c { 'y' | «'a» => 1, _ => 2 }", message);
    refused("for «'a» in [1] { }", message);
    refused("let c = 'x'; match c { «'a»..='z' => 1, _ => 2 }", message);
    refused("let c = 'x'; match c { 'a'..=«'z» => 1, _ => 2 }", message);
    refused("let c = 'x'; match c { n @ «'a»..'z' => n, _ => c }", message);
    refused("let «'a» = 'x' else { panic(\"no\") }; 0", message);
    refused("fn f(o) { («'a»)? } 0", message);
    refused("[«'a», 'b']", message);
    refused("'a: loop { break 'a «'b»; }", message);
    refused("«'a» loop { }", message);
    let (program, _) = Language::Redextape.parse("let c = 'a; c", ParseFor::Nav);
    let block = program.unwrap().block;
    assert!(block.stmts.len() == 1 && block.tail.is_some(), "`; c` is read after the label: {block:?}");
}

/// Text in single quotes is one mistake, however its words read: each `'` on the line that no label or character
/// accounts for closes the nearest name before it.
#[test]
fn text_in_single_quotes_is_one_error() {
    let message = "a character literal holds one character; use `\"…\"` for a string";
    for marked in [
        "let s = «'hello world'»; s",
        "print(«'hi there'»)",
        "«'a.b'»",
        "«'aé'»",
        "«'été 1'»",
        "«'it is'»",
        "«'x: loop'»",
        "let s = «'x: loop { }'»; s",
        "let s = «'it is \"ok\"'»; s",
        "let s = «'a🙂'»; s",
        "'a: loop { print(«'hi there'»); break 'a; }",
        "'a: loop { let c = «'12'»; break 'a; }",
        "let s = «'hi there'»; // it's",
        "'a: loop { let s = «' x'»; break 'a; } 1",
        "'a: loop { let s = «'x '»; break 'a; } 1",
        "'a: loop { print(«' x'»); break 'a; } 1",
        "'a: loop { print( «' x y '» ); break 'a; } 1",
        "'a: loop { let s = [«' x'»]; break 'a; } 1",
        "'a: loop { let s = {«'x y'»}; break 'a; } 1",
        "'a: loop { print(«'x '»); break 'a; } 1",
        "'a: loop { let s = [«'x '»]; break 'a; } 1",
        "'a: loop { let s = {«'x '»}; break 'a; } 1",
        "'a: loop { f(«'x '», 1); break 'a; } 1",
        "«'x: while'»",
        "«'x: while it rains'»",
        "«'x: for i in xs'»",
        "loop { break «'hello world'»; }",
        "loop { if true { break «'a, b'»; } }",
        "loop { break «'x: loop'»; }",
        "'a: loop { loop { break «'hello world'»; } }",
        "f(«'see https://redextape.org'»)",
        "f(«'in a loop // or not'»)",
        "f(«'https://redextape.org'»)",
        "loop { break «'see https://redextape.org'»; }",
        "let s = «'a // b'»; 1",
        "f(«'don\\'t'»)",
        "loop { break «'don\\'t'»; }",
        "'a: loop { print(«'a b'»); break 'a; }",
    ] {
        refused(marked, message);
    }
    says("[«'x y'»,«'z w'»]", Severity::Error, &[message, message]);
    // A line with nothing wrong on it is not guessed at for the mistake on another.
    refused("'a: // the dogs' bowl\nloop {\n    break 'a «'x y'»;\n}", message);
    refused("let s = «'x y'»;\n'a: // the dogs' bowl\nloop { break 'a 1 }", message);
    // A lone carriage return ends the line for the text too.
    refused("'a: loop { f(«'one,'»);\r    break 'a;\r}", message);
    // A label after the text names its loop on the lines below.
    refused("f(«'x y'», 'a: loop {\n    break 'a 1 // the dogs' bowl\n})", message);
}

/// Whatever the text starts with, a loop's label earlier on the line is no part of it.
#[test]
fn text_in_single_quotes_after_a_label_is_one_error() {
    let message = "a character literal holds one character; use `\"…\"` for a string";
    for (text, message) in [
        ("«';x'»", message),
        ("«')x'»", message),
        ("«']x'»", message),
        ("«'}x'»", message),
        ("«',x'»", message),
        ("«' x'»", message),
        ("«''»", "empty character literal"),
    ] {
        for program in [
            "'a: loop { x + T; break 'a; } 1",
            "fn f() { 'a: loop { return T; } } 1",
            "'a: loop { match T { _ => 1 }; break 'a; } 1",
            "'a: loop { match x { _ => T }; break 'a; } 1",
            "'a: loop { c | T; break 'a; } 1",
            "'a: loop { x < T; break 'a; } 1",
            "'a: while c { x + T; } 1",
            "'a: for i in xs { x + T; continue 'a; } 1",
            "'a: while x == T { } 1",
            "'a: while c { } x + T",
            "'a: while c { } x - T",
            "'a: while c { } x * T",
            "'a: while c { } x / T",
            "'a: while c { } x % T",
            "'a: while c { } c && T",
            "'a: while c { } !T",
            "'a: while c { } if T == y { 1 } else { 2 }",
            "'a : loop { x + T; break 'a; } 1",
            "'a: for i in xs { if c { continue 'a; } x + T; } 1",
            "'a: loop {\n    break 'a T;\n} 1",
            "'a: loop { break 'a T; } 1",
            "fn f() { 'a: while c { } return T; } 1",
            "'a: loop { 'b: loop { break 'a; } x + T; } 1",
        ] {
            let marked = program.replace('T', text);
            let errors = |src: &str| analyze(src).diagnostics.iter().filter(|d| d.severity == Severity::Error).count();
            let src = marked.replace(['«', '»'], "");
            let ds = redextape_core::lexer::lex(&src).2;
            let at = marked.find('«').unwrap();
            assert_eq!(ds.len(), 1, "{src}: {ds:?}");
            assert_eq!((ds[0].message.as_str(), ds[0].span.start), (message, at), "{src}");
            let bare = src.replace("'a: ", "").replace("'a : ", "").replace("'b: ", "").replace(" 'a", "");
            assert_eq!(errors(&src), errors(&bare), "{src}");
        }
    }
}

/// Two quotes with nothing between them where a value starts are one empty character, with a label on the line or not.
#[test]
fn an_empty_character_is_one_error() {
    for marked in ["f(«''»)", "'a: loop { f(«''»); break 'a; } 1", "'a: loop { let s = «''»; break 'a; } 1"] {
        refused(marked, "empty character literal");
    }
}

/// The other quotes on a label's line are characters, strings and labels, and none of them closes it.
#[test]
fn a_label_shares_its_line_with_other_quotes() {
    for (src, want) in [
        ("'a: loop { 'b: loop { break 'a; } } 1", "1"),
        ("'a: loop { let c = ' '; if c == ';' { } break 'a c; }", "' '"),
        ("'a: loop { let c = ['\\'', '\\u{41}', ',']; break 'a c; }", "['\\'', 'A', ',']"),
        ("'a: loop { break 'a \"the dogs' bowl\"; }", "\"the dogs' bowl\""),
        ("'a: loop { break 'a 1; } // the dogs' bowl", "1"),
        ("'a: loop { break 'a match 'x' { 'a'..='z' => 1, _ => 2 } } // it's", "1"),
        ("'a: loop { break 'a (loop { break' '; }) }", "' '"),
        ("'a: loop { break 'a \"\\\" ' \"; }", "\"\\\" ' \""),
        ("'a: loop { // it's\n    break 'a 1; // don't\n}", "1"),
        ("'a: // it's\nloop {\n    break 'a 1 // don't\n}", "1"),
        ("'a: // it's\n// don't\nloop { break 'a 1 }", "1"),
        ("'a // it's\n// don't\n: loop {\n    break 'a // it's\n        1\n}", "1"),
        ("'a // it's\n:\nloop { break 'a 1 }", "1"),
        ("// Each pass may continue\n'a: loop { // it's fine\n    break 'a 1;\n}", "1"),
        ("// then break\n'a: loop {\n    break 'a 1; // don't\n}", "1"),
        ("'a: loop {\n    break // why\n        'a 1; // don't\n}", "1"),
        ("'a: // it's\r don't\nloop { break 'a 1 }", "1"),
        ("'a: loop { break 'a; } 'a: // the dogs' bowl\nloop { break 'a 1 }", "1"),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

/// What a comment says, and where a line ends, never decides whether a label is one.
#[test]
fn comments_between_tokens_change_no_token() {
    let texts = |src: &str| -> Vec<String> {
        let (tokens, _, diags) = redextape_core::lexer::lex(src);
        assert!(diags.is_empty(), "{src}: {diags:?}");
        tokens.iter().map(|t| src[t.span.start..t.span.end].to_string()).collect()
    };
    for program in [
        "'a : loop { 'b : loop { break 'a 'c' ; } }",
        "'a : while c == '\\'' { continue 'a ; }",
        "'a : for c in [ ';' , \"'\" ] { break 'a ; }",
    ] {
        let tokens: Vec<_> = program.split(' ').collect();
        let want = texts(program);
        let comments = ["it's", "then break", "the dogs' bowl", "'a", "''", "'x: loop {", "\\'"];
        for (first, second) in comments.iter().flat_map(|a| comments.iter().map(move |b| (a, b))) {
            for i in 0..tokens.len() {
                for j in i..tokens.len() {
                    let (before, rest) = tokens.split_at(i);
                    let (between, after) = rest.split_at(j - i);
                    let (before, between, after) = (before.join(" "), between.join(" "), after.join(" "));
                    let src = format!("{before} // {first}\n{between} // {second}\n{after} // it's");
                    assert_eq!(texts(&src), want, "{src}");
                }
            }
        }
    }
}

/// An apostrophe or a plural's `'` in the comment after an exit is no end of text that its label would start.
#[test]
fn a_mistyped_label_is_one_error_before_a_comment() {
    let message = "unknown label `'uoter`";
    for marked in [
        "'outer: loop {\n    break «'uoter» 1 // it's\n}",
        "'outer: loop {\n    continue «'uoter» // it's\n}",
        "'outer: loop {\n    break «'uoter»; // the dogs' bowl\n}",
        "'outer: loop {\n    if true { break «'uoter» } // the dogs' bowl\n}",
        "'outer: loop {\n    (break «'uoter») // the dogs' bowl\n}",
        "'outer: loop {\n    [break «'uoter»] // the dogs' bowl\n}",
        "'outer: loop {\n    match 1 {\n        1 => break «'uoter», // the dogs' bowl\n        _ => 1,\n    }\n}",
    ] {
        refused(marked, message);
    }
    let message = "put a labelled `loop` after `break` in parentheses";
    refused("loop {\n    break «'x»: loop { // it's\n        break 'x 1;\n    };\n}", message);
}

/// Each line is read for its quotes once, not once for each label on it.
#[test]
fn a_long_line_of_labels_lexes_in_time_with_its_length() {
    let labels = "'a ".repeat(30_000);
    let start = std::time::Instant::now();
    assert_eq!(redextape_core::lexer::lex(&labels).0.len(), 30_001);
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    for part in ["'a: loop \\'//'", "'a //'"] {
        let line = format!("{}{}", part.repeat(40_000), "\n".repeat(300_000));
        let start = std::time::Instant::now();
        assert!(!redextape_core::lexer::lex(&line).0.is_empty());
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}

/// An escaped quote closes no string, and a `"` with nothing to close it is looked for once.
#[test]
fn a_long_line_with_an_unclosed_string_lexes_in_time_with_its_length() {
    for part in ["\\\" 'a ", "\\'a"] {
        let line = format!("'a: \"{}", part.repeat(60_000));
        let start = std::time::Instant::now();
        assert!(!redextape_core::lexer::lex(&line).0.is_empty());
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}

/// `while` and `for` are statements with a label as without one, so the message is the one each keeps, at the keyword.
#[test]
fn a_labelled_while_or_for_is_no_expression() {
    let errors = |src: &str| -> Vec<(String, usize)> {
        analyze(src).diagnostics.into_iter().map(|d| (d.message, d.span.start)).collect()
    };
    for (bare, labelled) in [
        ("let x = while true { };", "let x = 'a: while true { };"),
        ("let x = for i in [1] { };", "let x = 'a: for i in [1] { };"),
        ("loop { break while true { } }", "loop { break 'a: while true { } }"),
    ] {
        let want: Vec<_> = errors(bare).into_iter().map(|(m, at)| (m, at + "'a: ".len())).collect();
        assert_eq!(want[0].0, "expected an expression", "{bare}");
        assert_eq!(errors(labelled), want, "{labelled}");
    }
}

#[test]
fn a_labelled_loop_ends_a_statement_and_is_an_expression() {
    assert_eq!(shown("let mut n = 0; 'a: loop { n += 1; break 'a } n + 1"), "2");
    assert_eq!(shown("1 + 'a: loop { break 'a 2 } * 3"), "7");
    assert_eq!(shown("match 1 { 1 => 'a: loop { break 'a 4 } _ => 0 }"), "4");
    assert_eq!(shown("let f = |x| 'a: loop { break 'a x }; f(3)"), "3");
}

#[test]
fn an_unused_label_warns_unless_it_starts_with_an_underscore() {
    let unused = "unused label: `'a`";
    warned("«'a»: loop { break; }", &[unused]);
    warned("«'a»: while true { break; }", &[unused]);
    warned("«'a»: for i in [1] { assert(i > 0); }", &[unused]);
    warned("'a: while true { break 'a; }", &[]);
    warned("'a: for i in [1] { assert(i > 0); continue 'a; }", &[]);
    warned("'_a: loop { break; }", &[]);
    // A variable of the name uses no label.
    warned("let a = 1; «'a»: loop { break; } a", &[unused]);
}

#[test]
fn a_label_that_hides_an_outer_loops_warns() {
    let (hides, unused) = ("label `'a` hides the label of an outer loop", "unused label: `'a`");
    warned("'a: loop { «'a»: loop { break 'a; } break 'a; }", &[hides]);
    // The inner loop's exit does not use the outer label.
    warned("«'a»: loop { «'a»: loop { break 'a; } break; }", &[unused, hides]);
    // Neither loop is around the other, and a closure's or `fn`'s body sees no label from around it.
    warned("'a: loop { break 'a; } 'a: loop { break 'a; }", &[]);
    let src =
        "'a: loop { let f = || { 'a: loop { break 'a; } }; f(); fn g() { 'a: loop { break 'a; } } g(); break 'a; }";
    warned(src, &[]);
}

/// `src` formats to `want`, and `want` to itself.
fn formats(src: &str, want: &str) {
    assert_eq!(format(src).unwrap(), want, "{src}");
    assert_eq!(format(want).unwrap(), want, "formatting twice");
}

#[test]
fn a_label_formats_before_its_loop_and_after_its_exit() {
    formats(
        "'a:loop{'b :while true{break 'b;}'c: for i in 0..2{continue   'c}'d:for (x,_) in [(1,2)]{break 'a x}\
         'e: while let [h,..]=[1]{break 'a h}}",
        "'a: loop {
    'b: while true {
        break 'b;
    }
    'c: for i in 0..2 {
        continue 'c
    }
    'd: for (x, _) in [(1, 2)] {
        break 'a x
    }
    'e: while let [h, ..] = [1] {
        break 'a h
    }
}
",
    );
}

/// The label a `break` is followed by is the one it leaves, so a value that starts with a label keeps parentheses the
/// tree does not record, around the loop alone.
#[test]
fn a_labelled_loop_that_starts_a_breaks_value_keeps_its_parentheses() {
    let inner = "'a: loop {\n        break 'a 1\n    }";
    let around = |value: &str| format!("loop {{\n    break {value}\n}}\n");
    for (value, want) in [
        ("('a: loop { break 'a 1 })", format!("({inner})")),
        ("('a: loop { break 'a 1 }) + 1", format!("({inner}) + 1")),
        ("('a: loop { break 'a 1 } + 1)", format!("({inner}) + 1")),
        ("('a: loop { break 'a 1 }).pow(2)", format!("({inner})\n        .pow(2)")),
        ("('a: loop { break 'a 1 })..3", format!("({inner})..3")),
        ("1 + 'a: loop { break 'a 1 }", format!("1 + {inner}")),
        ("('a: loop { break 'a 1 } + 1) * 2", format!("({inner} + 1) * 2")),
        ("loop { break 'a' }", "loop {\n        break 'a'\n    }".to_string()),
    ] {
        formats(&around(value), &around(&want));
    }
    formats("'x: loop { break 'x 'a: loop { } }", "'x: loop {\n    break 'x ('a: loop {\n    })\n}\n");
    formats("fn f() { return 'a: loop { } } f()", "fn f() {\n    return 'a: loop {\n    }\n}\nf()\n");
    formats(
        "loop { break f('a: loop { }, 1) }",
        "loop {\n    break f(\n        'a: loop {\n        },\n        1,\n    )\n}\n",
    );
}

/// A labelled loop's span starts at its label. Were it to start at the keyword, the line break after the label
/// would count towards the gap above the loop, and a blank line would appear there.
#[test]
fn a_loop_with_its_label_on_the_line_above_gains_no_blank_line() {
    formats(
        "let mut n = 0;\n'a:\nloop {\n    n += 1;\n    'b:\n    while true {\n        break 'a;\n    }\n    'c:\n    \
         for i in 0..1 {\n        continue 'c;\n    }\n    'd:\n    for i in [1] {\n        continue 'd;\n    }\n    'e:\n    while let [_] = [1] {\n        break 'e;\n    }\n}\nn",
        "let mut n = 0;\n'a: loop {\n    n += 1;\n    'b: while true {\n        break 'a;\n    }\n    'c: \
         for i in 0..1 {\n        continue 'c;\n    }\n    'd: for i in [1] {\n        continue 'd;\n    }\n    'e: while let [_] = [1] {\n        break 'e;\n    }\n};\nn\n",
    );
    // The author's own blank line stays.
    formats("1;\n\n'a:\nloop { }", "1;\n\n'a: loop {\n}\n");
}

#[test]
fn comments_around_a_label_are_kept() {
    formats(
        "// above\n'a: // after the label\nloop { // in the body\n    break // after the keyword\n    'a; // after the exit\n}\n// below\n",
        "// above\n'a: loop { // after the label\n    // in the body\n    break 'a; // after the keyword\n    \
         // after the exit\n}\n// below\n",
    );
}
