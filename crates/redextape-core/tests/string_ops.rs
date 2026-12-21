#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! Joining and ordering strings and the `String` and `Nat` conversion methods, on the reference
//! interpreter: the value each program prints at its type, the faults `parse_nat` reports, and a join
//! whose left operand is long. The other backends are held to the reference by the oracles.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

use redextape_core::parser::parse;
use redextape_core::typeck::result_type;
use redextape_core::value::{Value, format_value_capped};
use redextape_core::{RunError, run};

/// What `src` prints at its result type, or the message of the fault it stops at.
fn printed(src: &str) -> Result<String, String> {
    let ty = result_type(&parse(src).0.expect("parses")).expect("typechecks");
    match run(src) {
        Ok(value) => Ok(format_value_capped(&value, &ty, 10_000).expect("fits the budget")),
        Err(RunError::Runtime(fault)) => Err(fault.message),
        Err(RunError::Static(ds)) => panic!("{src}: {ds:?}"),
    }
}

fn prints(src: &str, want: &str) {
    assert_eq!(printed(src), Ok(want.to_string()), "{src}");
}

#[test]
fn a_join_prints_as_a_string() {
    prints("\"12\" + \"3\"", "\"123\"");
    prints("\"\" + \"\"", "\"\"");
    prints("\"hello\" + \" \" + \"world\"", "\"hello world\"");
    prints("[\"1\", \"2\", \"3\"].fold(\"\", |acc, s| acc + s)", "\"123\"");
    prints("let mut s = \"\"; for c in [\"1\", \"2\", \"3\"] { s += c; } s", "\"123\"");
    prints("struct Box { text: String } let mut b = Box { text: \"1\" }; b.text += \"2\"; b.text", "\"12\"");
}

#[test]
fn strings_order_by_their_code_points_and_a_proper_prefix_first() {
    prints(
        "(\"12\" < \"2\", \"1\" < \"12\", \"2\" <= \"2\", \"3\" > \"21\", '9' >= '0', \"21\" >= \"3\", \"ab\" < \"b\")",
        "(true, true, true, true, true, false, true)",
    );
    prints(
        "(\"\" < \"a\", \"a\" < \"\", \"\" <= \"\", \"b\" > \"ab\", \"é\" > \"z\")",
        "(true, false, true, true, true)",
    );
}

#[test]
fn a_join_and_an_ordering_run_each_operand_once_left_first() {
    prints("let mut n = 1; let b = { n = n * 2; \"1\" } > { n = n + 1; \"2\" }; if b { n } else { n + 10 }", "13");
    prints("let mut n = 1; let s = { n = n * 2; \"a\" } + { n = n + 1; \"b\" }; (s, n)", "(\"ab\", 3)");
}

/// `s += t` reads `s` after `t` runs, as a `Nat` compound assignment does.
#[test]
fn a_compound_join_reads_its_target_after_the_right_side() {
    prints("let mut s = \"a\"; s += { s = \"b\"; \"c\" }; s", "\"bc\"");
}

#[test]
fn len_counts_characters_and_picks_by_receiver() {
    prints("([1].len(), \"123\".len())", "(1, 3)");
    prints("[\"12\", \"3\"].map(|s| s.len())", "[2, 1]");
    prints("\"héllo\".len()", "5");
    prints("\"\".len()", "0");
    prints("fn len(s) { 7 } \"12\".len()", "7");
}

#[test]
fn to_string_writes_decimal_with_zero_as_zero() {
    prints("0.to_string()", "\"0\"");
    prints("7.to_string()", "\"7\"");
    prints("42.to_string()", "\"42\"");
    prints("1000.to_string()", "\"1000\"");
    prints("let big: Nat = 9 * 1000000000 * 1000000000 * 2; big.to_string()", "\"18000000000000000000\"");
}

#[test]
fn parse_nat_reads_decimal_digits() {
    prints("\"7\".parse_nat()", "7");
    prints("\"007\".parse_nat()", "7");
    prints("\"1234567890\".parse_nat()", "1234567890");
    prints("(3.to_string() + \"0\").parse_nat() + 1", "31");
}

/// Past `u64::MAX` the accumulator saturates, and every later character is still checked.
#[test]
fn parse_nat_saturates_and_still_checks_every_digit() {
    prints("\"18446744073709551615\".parse_nat()", "18446744073709551615");
    prints("\"18446744073709551616\".parse_nat()", "18446744073709551615");
    prints("\"99999999999999999999999\".parse_nat()", "18446744073709551615");
    assert_eq!(printed("\"99999999999999999999x\".parse_nat()"), Err("parse_nat: not a digit".into()));
}

#[test]
fn parse_nat_faults_name_their_cause() {
    for (src, want) in [
        ("\"4:\".parse_nat()", "parse_nat: not a digit"),
        ("\"/\".parse_nat()", "parse_nat: not a digit"),
        ("\"-1\".parse_nat()", "parse_nat: not a digit"),
        ("\"12a\".parse_nat()", "parse_nat: not a digit"),
        ("\"\".parse_nat()", "parse_nat: empty string"),
    ] {
        assert_eq!(printed(src), Err(want.to_string()), "{src}");
    }
}

/// The join copies its left operand in a loop, so a left side far longer than the interpreter's
/// recursion depth still joins.
#[test]
fn a_long_left_operand_joins() {
    let src = "let mut xs = []; for i in 0..1000 { xs = cons('1', xs); } string(xs) + \"2\"";
    let mut want = vec![u64::from('1'); 1000];
    want.push(u64::from('2'));
    assert_eq!(run(src).ok(), Some(Value::list_of_nats(&want)));
}

#[test]
fn a_long_left_operand_orders() {
    let src = "let mut xs = []; for i in 0..1000 { xs = cons('1', xs); } (string(xs) < string(cons('2', xs)), string(cons('1', xs)) > string(xs))";
    assert_eq!(printed(src), Ok("(true, true)".into()));
}
