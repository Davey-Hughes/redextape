//! The string methods `split`, `starts_with` and `trim_ascii`, and `join` and `sort` on a `List<String>`: what
//! each demo prints, that they answer as Rust's own do, which programs are refused, and how they walk a long
//! string. `three_way_oracle.rs`'s `STRING_METHOD_DEMOS` and the lists after it run the same programs on every
//! leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{Binary, TM_DEFAULT_CAPS, TmRun, decode_tape_reason, lower_program, run_tm_fitted};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, Value, format_value_capped};
use redextape_core::{RunError, Severity, analyze, run};

/// `src`'s value as the reference prints it, or its first error's message.
fn printed(src: &str) -> Result<String, String> {
    let value = match run(src) {
        Ok(value) => value,
        Err(RunError::Static(ds)) => return Err(ds[0].message.clone()),
        Err(RunError::Runtime(e)) => return Err(e.message),
    };
    let ty = result_type(&parse(src).0.unwrap()).unwrap();
    Ok(format_value_capped(&value, &ty, MAX_PRINT_NODES).expect("prints"))
}

/// Panics unless `src` prints `want`.
fn prints(src: &str, want: &str) {
    assert_eq!(printed(src).as_deref(), Ok(want), "{src}");
}

/// Panics unless `src` is refused with one error, `want`.
fn refused(src: &str, want: &str) {
    let errors = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error);
    assert_eq!(errors.map(|d| d.message).collect::<Vec<_>>(), [want], "{src}");
}

/// Panics unless the binary Turing machine runs `src` to the reference's value.
fn machine_runs(src: &str) {
    let core = desugar(&parse(src).0.unwrap());
    assert!(lower_program(&core).is_ok(), "{:?}", lower_program(&core).err());
    let (ran, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = ran else { panic!("{src}: {ran:?}") };
    let want = run(src).unwrap();
    assert_eq!(decode_tape_reason(&tapes, &want, &Binary::at(width.unwrap())).ok(), Some(want), "{src}");
}

/// Each list of `three_way_oracle.rs` the string methods run in, its programs in the same order, each with what
/// the reference prints for it.
const VALUES: &[(&str, &[(&str, &str)])] = &[
    (
        "STRING_METHOD_DEMOS",
        &[
            ("\"1,,2,\".split(',')", "[\"1\", \"\", \"2\", \"\"]"),
            ("\"\".split(',')", "[\"\"]"),
            ("\",\".split(',')", "[\"\", \"\"]"),
            (
                "(\"123\".starts_with(\"12\"), \"12\".starts_with(\"123\"), \"12\".starts_with(\"\"), \"12\".starts_with(\"2\"))",
                "(true, false, true, false)",
            ),
            ("\"  1 2 \".trim_ascii()", "\"1 2\""),
            ("\" 1\\t2 \".trim_ascii()", "\"1\\t2\""),
            ("(\"\\t\\n\".trim_ascii(), \"\".trim_ascii(), \"12\".trim_ascii())", "(\"\", \"\", \"12\")"),
            ("\"\\u{b}1\\u{b}\".trim_ascii()", "\"\\u{b}1\\u{b}\""),
            ("[\"1\", \"\", \"23\"].join(\", \")", "\"1, , 23\""),
            ("([].join(\",\"), [\"1\"].join(\",\"))", "(\"\", \"1\")"),
            ("\"1,2,3\".split(',').join(\"-\")", "\"1-2-3\""),
            ("[\"3\", \"12\", \"1\", \"\", \"2\"].sort()", "[\"\", \"1\", \"12\", \"2\", \"3\"]"),
            ("\"1,2\".split(',').map(|piece| [\"2\"].any(|w| w == piece))", "[false, true]"),
            ("fn f(xs) { (xs.contains(\"2\"), xs.sort()) } f(\"2,1\".split(','))", "(true, [\"1\", \"2\"])"),
            (
                "type Parts = List<String>; fn second(s: String) -> Option<String> { let parts: Parts = s.split(','); Option::Some(parts.get(1)?) } (second(\"1,2\"), second(\"1\"))",
                "(Some(\"2\"), None)",
            ),
            (
                "let mut n = 0; 'parts: for p in \"1,,2\".split(',') { for c in chars(p) { if c == '2' { break 'parts; } n += 1; } if p.starts_with(\"1\") { continue 'parts; } n += 5; } n",
                "6",
            ),
        ],
    ),
    (
        "STRING_METHOD_LETTER_DEMOS",
        &[
            ("\"a,,b,\".split(',')", "[\"a\", \"\", \"b\", \"\"]"),
            ("\"one two three\".split(' ')", "[\"one\", \"two\", \"three\"]"),
            ("(\"redextape\".starts_with(\"red\"), \"redextape\".starts_with(\"tape\"))", "(true, false)"),
            ("\"  hello, world  \".trim_ascii()", "\"hello, world\""),
            ("[\"one\", \"two\", \"three\"].join(\", \")", "\"one, two, three\""),
            ("[\"one\", \"two\", \"three\", \"four\", \"five\"].join(\", \")", "\"one, two, three, four, five\""),
            ("[\"pear\", \"fig\", \"apple\", \"figs\"].sort()", "[\"apple\", \"fig\", \"figs\", \"pear\"]"),
            ("([\"zz\", \"z\", \"a\", \"Z\"].sort(), \"Z\" < \"a\")", "([\"Z\", \"a\", \"z\", \"zz\"], true)"),
        ],
    ),
    (
        "STRING_METHOD_LAMBDA_CAPPED_DEMOS",
        &[(
            "[\"7\", \"6\", \"5\", \"4\", \"3\", \"2\", \"1\", \"0\"].sort()",
            "[\"0\", \"1\", \"2\", \"3\", \"4\", \"5\", \"6\", \"7\"]",
        )],
    ),
    ("STRING_METHOD_UNARY_CAPPED_DEMOS", &[("\"1,20,3\".split(',').map(|p| p.parse_nat()).sum()", "24")]),
];

#[test]
fn each_string_method_demo_prints_its_value() {
    for (src, want) in VALUES.iter().flat_map(|(_, rows)| *rows) {
        prints(src, want);
    }
}

/// `VALUES` holds `three_way_oracle.rs`'s lists, in order.
#[test]
fn the_values_are_the_oracles_demos() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let oracle = std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).unwrap();
    for (list, rows) in VALUES {
        let (_, rest) = oracle.split_once(&format!("const {list}: &[&str] =")).expect("the list");
        let (text, _) = rest.split_once("];").expect("its end");
        let mut left = text;
        for (src, _) in *rows {
            let (_, after) =
                left.split_once(&format!("{src:?}")).unwrap_or_else(|| panic!("{list}: {src} is not next"));
            left = after;
        }
        // A program is a literal, and each has two quotes of its own beside the escaped ones inside it.
        let quotes = text.replace("\\\"", "").matches('"').count();
        assert_eq!(quotes, 2 * rows.len(), "{list} holds another program");
    }
}

// --- What each method gives ---

#[test]
fn split_keeps_empty_pieces() {
    prints("\"1,,2,\".split(',')", "[\"1\", \"\", \"2\", \"\"]");
}

#[test]
fn starts_with_asks_for_the_whole_prefix() {
    prints(
        "(\"123\".starts_with(\"12\"), \"12\".starts_with(\"123\"), \"12\".starts_with(\"\"), \"12\".starts_with(\"2\"))",
        "(true, false, true, false)",
    );
}

#[test]
fn trim_ascii_cuts_both_ends_only() {
    prints("\"  1 2 \".trim_ascii()", "\"1 2\"");
}

#[test]
fn trim_ascii_cuts_tabs_and_line_breaks() {
    prints("(\"\\t\\n\".trim_ascii(), \"\\u{c}\\r1\\n\\t\".trim_ascii())", "(\"\", \"1\")");
}

#[test]
fn trim_ascii_leaves_a_vertical_tab() {
    prints("\"\\u{b}1\\u{b}\".trim_ascii()", "\"\\u{b}1\\u{b}\"");
}

#[test]
fn join_puts_the_separator_between_parts_only() {
    prints("[\"1\", \"\", \"23\"].join(\", \")", "\"1, , 23\"");
}

#[test]
fn a_shorter_string_sorts_first() {
    prints("[\"figs\", \"fig\"].sort()", "[\"fig\", \"figs\"]");
    prints("[\"fig\", \"figs\"].sort()", "[\"fig\", \"figs\"]");
}

#[test]
fn split_then_join_is_the_string() {
    let src = "[\"\", \",\", \"1\", \"1,,2,\", \",1\"].map(|s| s.split(',').join(string([','])) == s)";
    prints(src, "[true, true, true, true, true]");
}

// --- Rust's own answers ---

/// Every string of up to `len` characters of `alphabet`, shortest first.
fn strings(alphabet: &[char], len: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut last = all.clone();
    for _ in 0..len {
        last = last.iter().flat_map(|s| alphabet.iter().map(move |c| format!("{s}{c}"))).collect();
        all.extend(last.iter().cloned());
    }
    all
}

/// `s` as a redextape literal. Escaping every character keeps Rust's and redextape's escapes apart.
fn literal(s: &str) -> String {
    let body: String = s.chars().map(|c| format!("\\u{{{:x}}}", u32::from(c))).collect();
    format!("\"{body}\"")
}

/// `items` as a redextape list literal of strings.
fn list<S: AsRef<str>>(items: &[S]) -> String {
    format!("[{}]", items.iter().map(|s| literal(s.as_ref())).collect::<Vec<_>>().join(", "))
}

/// Panics unless `src` and the literal `want` run to the same value.
fn same_value(src: &str, want: &str) {
    let want = run(want).unwrap_or_else(|e| panic!("{want}: {e:?}"));
    assert_eq!(run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")), want, "{src}");
}

#[test]
fn split_answers_as_rusts_does() {
    for s in strings(&[',', 'a', 'é'], 4) {
        same_value(&format!("{}.split(',')", literal(&s)), &list(&s.split(',').collect::<Vec<_>>()));
    }
}

#[test]
fn starts_with_answers_as_rusts_does() {
    let all = strings(&['a', 'b'], 3);
    for s in &all {
        let want: Vec<String> = all.iter().map(|t| s.starts_with(t.as_str()).to_string()).collect();
        same_value(
            &format!("{}.map(|t| {}.starts_with(t))", list(&all), literal(s)),
            &format!("[{}]", want.join(", ")),
        );
    }
}

/// Every code below 128, and white space `trim` would take past it, alone at each end of a letter.
#[test]
fn trim_ascii_cuts_the_characters_rusts_does() {
    for c in (0..128).chain([0x85, 0xa0, 0x2003, 0x3000]).filter_map(char::from_u32) {
        let s = format!("{c}x{c}");
        same_value(&format!("{}.trim_ascii()", literal(&s)), &literal(s.trim_ascii()));
    }
}

#[test]
fn trim_ascii_answers_as_rusts_does() {
    for s in strings(&[' ', '\n', 'a'], 4) {
        same_value(&format!("{}.trim_ascii()", literal(&s)), &literal(s.trim_ascii()));
    }
}

#[test]
fn join_answers_as_rusts_does() {
    let parts = strings(&['a', 'b'], 1);
    for sep in ["", ",", ", "] {
        for x in &parts {
            for y in &parts {
                for z in &parts {
                    let list_of = [x.as_str(), y, z];
                    same_value(&format!("{}.join({})", list(&list_of), literal(sep)), &literal(&list_of.join(sep)));
                }
            }
        }
    }
}

/// A string of characters that UTF-8 orders as code points do, and one past the surrogates.
#[test]
fn sort_answers_as_rusts_does() {
    let mut all = strings(&['a', 'Z', 'é', '\u{ffff}', '\u{10000}'], 2);
    all.reverse();
    let src = format!("{}.sort()", list(&all));
    all.sort();
    same_value(&src, &list(&all));
}

// --- Which method a call reaches ---

const UNKNOWN_SORT: &str = "fn f(xs) { xs.sort() } f([\"b\", \"a\"])";

#[test]
fn sort_on_an_unknown_list_is_the_numbers() {
    refused(UNKNOWN_SORT, "type mismatch: expected `Int`, found `String`");
}

#[test]
fn an_annotation_reaches_the_sort_of_strings() {
    prints(&UNKNOWN_SORT.replace("xs)", "xs: List<String>)"), "[\"a\", \"b\"]");
}

#[test]
fn an_open_sort_stays_numeric() {
    prints("fn f(xs) { xs.sort().first().unwrap_or(0).to_string() } f([1])", "\"1\"");
}

#[test]
fn a_programs_own_function_wins() {
    prints("fn split(s, c) { 7 } \"1,2\".split(',')", "7");
    prints("fn starts_with(s, t) { 7 } \"1\".starts_with(\"1\")", "7");
    prints("fn trim_ascii(s) { 7 } \" 1\".trim_ascii()", "7");
    prints("fn join(xs, s) { 7 } [\"1\"].join(\",\")", "7");
    prints("fn sort(xs) { 7 } [\"1\"].sort()", "7");
}

/// A program's functions spelled like the ones nested in the library's do not reach them, on a machine as on the
/// reference. The closure is what sends the program through `defunc`, which goes by name.
#[test]
fn a_programs_own_helpers_stay_apart() {
    let src = "fn cut(x) { 1 } fn push(x, y) { 2 } fn after(x, y) { 3 } fn insert(x, y) { 4 } \
               ([\" 1 \"].map(|w| w.trim_ascii()), [\"2\", \"1\"].sort().join(\",\"), cut(0), push(0, 0), after(0, 0), insert(0, 0))";
    prints(src, "([\"1\"], \"1,2\", 1, 2, 3, 4)");
    machine_runs(src);
}

#[test]
fn split_takes_a_character() {
    refused("\"a, b\".split(\", \")", "type mismatch: expected `Char`, found `String`");
}

#[test]
fn join_takes_strings() {
    refused("[1, 2].join(\",\")", "type mismatch: expected `String`, found `{integer}`");
}

#[test]
fn sort_refuses_bools() {
    refused("[true].sort()", "no method `sort` on `List<Bool>`");
}

#[test]
fn there_is_no_trim() {
    refused("\" a \".trim()", "unbound variable `trim`");
}

// --- The machines, and long strings ---

/// `defunc` keeps a captured variable apart from a boxed `let mut` by name alone, so a `let mut piece` in `split`
/// would leave this program no machine.
#[test]
fn a_closure_may_capture_piece_beside_split() {
    let src = "\"1,2\".split(',').map(|piece| [\"2\"].any(|w| w == piece))";
    prints(src, "[false, true]");
    machine_runs(src);
}

/// `s`, 2,000 `1`s: a call for each character would pass the reference's depth guard.
const LONG: &str =
    "let mut cs = nil; let mut i = 0; while i < 2000 { cs = cons('1', cs); i += 1; } let s = string(cs); ";

/// Panics unless `method`, a `String` on `LONG`'s `s`, starts with a `1`. A walk to the string's end, or an `==`
/// on it, would reach the guard itself.
fn walks(method: &str) {
    let src = format!("{LONG}chars({method}).first()");
    prints(&src, "Some('1')");
}

#[test]
fn the_string_methods_walk_long_strings() {
    walks("s.split(',').first().unwrap_or(\"\")");
    walks("(string([' ']) + s).trim_ascii()");
    walks("[s, s].join(\",\")");
    prints(&format!("{LONG}s.starts_with(s)"), "true");
}

#[test]
fn split_and_join_walk_many_pieces() {
    prints(&format!("{LONG}(s.split('1').first(), chars(s.split('1').join(\",\")).last())"), "(Some(\"\"), Some(','))");
}

/// An empty list and an empty string of the type each method takes.
#[test]
fn the_methods_take_empty_strings() {
    assert_eq!(run("\"\".trim_ascii()").unwrap(), Value::Nil);
    prints("([\"\"].join(\",\"), [\"\", \"\"].join(\",\"), \"\".starts_with(\"\"))", "(\"\", \",\", true)");
}
