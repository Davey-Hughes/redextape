//! The one way in to a `.tm` file, which holds a char machine or a symbolic one.
//!
//! Each form has a parser and a printer of its own. The header's `encoding` line says which form a file has: the
//! first line that begins with that word, if no line above it defines a state. Nothing else in the file counts, so
//! no other mistake hands the file to the parser of the other form, which would refuse lines that are right.

use crate::Diagnostic;
use crate::nav::NameIndex;
use crate::tm::comments::content_before_comment;
use crate::tm::header::MachineKind;
use crate::tm::symbolic::{SymbolicDocument, parse_symbolic_nav, print_symbolic_doc};
use crate::tm::syntax::{TmDocument, parse_tm_full, parse_tm_nav, print_tm_doc, state_line};

/// A `.tm` file, as the parser of its form read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TmFile {
    /// A machine whose cells hold characters, with a header or without one.
    Char(TmDocument),
    /// A machine whose cells hold whole numbers.
    Symbolic(SymbolicDocument),
}

impl TmFile {
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            TmFile::Char(d) => &d.diagnostics,
            TmFile::Symbolic(d) => &d.diagnostics,
        }
    }

    /// Whether the file holds a machine, which it does exactly when no diagnostic is an error.
    #[must_use]
    pub fn has_machine(&self) -> bool {
        match self {
            TmFile::Char(d) => d.machine.is_some(),
            TmFile::Symbolic(d) => d.machine.is_some(),
        }
    }

    /// The file as its form's printer writes it, its comments in place, or `None` when it holds no machine.
    #[must_use]
    pub fn print(&self) -> Option<String> {
        match self {
            TmFile::Char(d) => print_tm_doc(d),
            TmFile::Symbolic(d) => print_symbolic_doc(d),
        }
    }
}

/// Reads a `.tm` file of either form.
#[must_use]
pub fn parse_tm_file(src: &str) -> TmFile {
    if is_symbolic(src) { TmFile::Symbolic(parse_symbolic_nav(src).0) } else { TmFile::Char(parse_tm_full(src)) }
}

/// `parse_tm_file`, with the index of the file's state names.
#[must_use]
pub fn parse_tm_file_nav(src: &str) -> (TmFile, NameIndex) {
    if is_symbolic(src) {
        let (document, nav) = parse_symbolic_nav(src);
        (TmFile::Symbolic(document), nav)
    } else {
        let (document, nav) = parse_tm_nav(src);
        (TmFile::Char(document), nav)
    }
}

/// Whether `src` is a symbolic machine's file, which is so only when its `encoding` line says it.
fn is_symbolic(src: &str) -> bool {
    line_forms(src) == [Form::Symbolic]
}

/// One of the two forms of a `.tm` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Char,
    Symbolic,
}

/// The forms in which to read a line of `src` by itself: the one its `encoding` line names, and a char machine's
/// without such a line. Both when the line names no encoding there is, as while its word is being typed: then only a
/// line's own shape says which form it is in.
pub(crate) fn line_forms(src: &str) -> &'static [Form] {
    let Some(name) = encoding_name(src) else { return &[Form::Char] };
    match MachineKind::parse(name) {
        Some(MachineKind::Unary | MachineKind::Binary) => &[Form::Char],
        Some(MachineKind::Symbolic) => &[Form::Symbolic],
        None => &[Form::Char, Form::Symbolic],
    }
}

/// What follows `encoding` on the first line that begins with it, if no line above that one defines a state. Neither
/// parser takes a second such line, or one among the states.
///
/// The lines above are read as a symbolic file's, because only the name `symbolic` changes which parser reads the
/// file, and that parser refuses an `encoding` line below a state of its own form. A line that defines a state in the
/// char form defines one in this form too.
fn encoding_name(src: &str) -> Option<&str> {
    let lines = src.lines().map(content_before_comment);
    let mut header = lines.take_while(|line| !matches!(state_line(line, Form::Symbolic), Some(Ok(_))));
    let line = header.find(|line| line.split_whitespace().next() == Some("encoding"))?;
    line.strip_prefix("encoding").map(str::trim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    use crate::tm::test_fixtures::{increment, symbolic_text};
    use crate::tm::{EncodingKind, RxmForm, TmHeader, print_tm_mapped, print_tm_with};
    use crate::ty::Ty;

    /// A char machine's file with a header.
    fn char_text() -> String {
        print_tm_with(&increment(), &TmHeader::new(EncodingKind::Binary, 4, 1, Ty::Nat, Vec::new()))
    }

    fn one_plus_two() -> String {
        symbolic_text("1 + 2", RxmForm::AsBuilt)
    }

    /// Only the first `encoding` line counts, and only before the states, whatever is around its two words. Each file
    /// goes whole to its form's parser, so one with nothing wrong in it holds a machine and prints.
    #[test]
    fn the_encoding_line_picks_the_form() {
        let (chars, symbolic) = (char_text(), one_plus_two());
        let headerless = print_tm_mapped(&increment()).0;
        let (line, char_line) = ("encoding symbolic", "encoding binary");
        // Each file, whether it is a symbolic machine's, and whether nothing in it is wrong.
        let cases = [
            ("a symbolic file", symbolic.clone(), true, true),
            ("a comment after it", symbolic.replace(line, "encoding symbolic ; note"), true, true),
            ("blanks around the words", symbolic.replace(line, " encoding \t symbolic\t;note"), true, true),
            ("CRLF", symbolic.replace('\n', "\r\n"), true, true),
            ("another version", symbolic.replace("version 3", "version 4"), true, false),
            ("a char encoding below it", symbolic.replace(line, &format!("{line}\n{char_line}")), true, false),
            ("a word after it", symbolic.replace(line, "encoding symbolic too"), false, false),
            ("a char file", chars.clone(), false, true),
            ("a file with no header", headerless.clone(), false, true),
            ("it is a comment", format!("; {line}\n{chars}"), false, true),
            ("it is in a comment", chars.replace(char_line, &format!("{char_line} ; {line}")), false, true),
            ("a char encoding above it", chars.replace(char_line, &format!("{char_line}\n{line}")), false, false),
            ("it is below a state", format!("{headerless}{line}\n"), false, false),
            ("a state above it", format!("state x:\n{symbolic}"), false, false),
            ("a state above it that only its own form takes", format!("state\tx:\n{symbolic}"), false, false),
            ("`state:x:` above it", format!("state:x:\n{symbolic}"), true, false),
            ("`state` above it", format!("state\n{symbolic}"), true, false),
            ("`state x` above it", format!("state x\n{symbolic}"), true, false),
            ("nothing", String::new(), false, false),
        ];
        let misread = |src: &str, is_symbolic: bool, reads: bool| {
            let want = if is_symbolic {
                let (document, nav) = parse_symbolic_nav(src);
                (TmFile::Symbolic(document), nav)
            } else {
                let (document, nav) = parse_tm_nav(src);
                (TmFile::Char(document), nav)
            };
            let file = parse_tm_file(src);
            parse_tm_file_nav(src) != want
                || file != want.0
                || (file.has_machine(), file.print().is_some(), file.diagnostics().is_empty()) != (reads, reads, reads)
        };
        let wrong: Vec<&str> = cases
            .iter()
            .filter_map(|(what, src, is_symbolic, reads)| misread(src, *is_symbolic, *reads).then_some(*what))
            .collect();
        assert_eq!(wrong, Vec::<&str>::new());
        for canonical in [&symbolic, &chars, &headerless] {
            assert_eq!(parse_tm_file(canonical).print().as_ref(), Some(canonical));
        }
        // Each of the lines that define no state is the one thing wrong with its file.
        let messages = ["state:x:", "state", "state x"].map(|above| refusals(&format!("{above}\n{symbolic}")).len());
        assert_eq!(messages, [1, 1, 1]);
    }

    /// The rest of the line at which the name that ends `reference`, a piece of `src`, is defined. The name is indexed
    /// at exactly its own place: it is resolved by its text, so a wrong place would not show in the answer.
    fn definition<'s>(src: &'s str, nav: &NameIndex, reference: &str) -> Option<&'s str> {
        let end = src.find(reference)? + reference.len();
        let (i, name) = nav.at(end)?;
        assert_eq!((&src[name.span.start..name.span.end], name.span.end), (name.name.as_str(), end), "{reference}");
        let definition = nav.get(nav.definition_of(i)?)?;
        src[definition.span.start..].lines().next()
    }

    /// What an editor shows while a file goes from one form to the other: a rule of the other form is one wrong line
    /// among right ones, an `encoding` line that is not finished is wrong itself, and the names still resolve.
    #[test]
    fn a_mixed_file_reports_the_wrong_lines() {
        let (chars, symbolic) = (char_text(), one_plus_two());
        let char_rule = "  [1] -> write [*], move [R], goto pc2";
        let symbolic_rule = "  if r0 == 0 -> goto halt";
        let cases = [
            (symbolic.replace("  -> r1 := 2, goto pc2", char_rule), vec![char_rule], "[R], goto pc2", "pc2:"),
            (
                chars.replace("state halt", &format!("{symbolic_rule}\nstate halt")),
                vec![symbolic_rule],
                symbolic_rule,
                "halt: accept",
            ),
            // The empty span at the start is the header's, which then lacks an encoding.
            (chars.replace("encoding binary", "encoding bin"), vec!["encoding bin", ""], "[R], goto scan", "scan:"),
        ];
        for (src, wrong, reference, defined) in &cases {
            let (file, nav) = parse_tm_file_nav(src);
            let got: Vec<Span> = file.diagnostics().iter().map(|d| d.span).collect();
            let want: Vec<Span> = wrong
                .iter()
                .map(|line| src.find(line).map(|at| Span::new(at, at + line.len())).expect("the file has the line"))
                .collect();
            assert_eq!(got, want, "{:?} in:\n{src}", file.diagnostics());
            assert_eq!(definition(src, &nav, reference), Some(*defined), "{reference} in:\n{src}");
        }
    }

    /// The message of each diagnostic of `src`, and the line it is on.
    fn refusals(src: &str) -> Vec<(String, &str)> {
        parse_tm_file(src).diagnostics().iter().map(|d| (d.message.clone(), &src[d.span.start..d.span.end])).collect()
    }

    const UNFINISHED: &str = "expected `state <name>:`";
    const UNNAMED: &str = "empty state name";
    const NOT_A_COLON: &str = "`state` needs a space after it, not a `:`";
    const NOT_A_TAB: &str = "`state` needs a space after it, not a tab";

    /// `state` lines that define no state in either form, and why.
    const DEFINES_NO_STATE: [(&str, &str); 21] = [
        ("state", UNFINISHED),
        ("state ", UNFINISHED),
        ("state\t", UNFINISHED),
        ("  state ; why", UNFINISHED),
        ("state go", UNFINISHED),
        ("state : accept", UNNAMED),
        ("state:", UNNAMED),
        ("  state: ; why", UNNAMED),
        ("state: accept", UNNAMED),
        ("state:accept", UNNAMED),
        ("state::", UNNAMED),
        ("state: : accept", UNNAMED),
        ("state::accept", UNNAMED),
        ("state:go", NOT_A_COLON),
        ("state:go:", NOT_A_COLON),
        ("state:go: accept", NOT_A_COLON),
        ("state: go:", NOT_A_COLON),
        ("state: go: accept", NOT_A_COLON),
        ("state::go:", NOT_A_COLON),
        ("state:accept:", NOT_A_COLON),
        ("state:acceptx", NOT_A_COLON),
    ];

    /// The same mistake in a `state` line reads alike in both forms. Only a tab after `state` does not: a symbolic
    /// file takes it for the space. A line whose first word only begins with `state` is no `state` line.
    #[test]
    fn a_state_line_that_defines_no_state_says_why() {
        let (chars, symbolic) = (char_text(), one_plus_two());
        let both = DEFINES_NO_STATE.into_iter().chain([
            ("states:", "unrecognized line"),
            ("states go: accept", "unrecognized line"),
            ("statego: accept", "unrecognized line"),
        ]);
        let both = both.flat_map(|(line, why)| [(&chars, line, why), (&symbolic, line, why)]);
        let tabs = [
            (&chars, "state\tgo: accept", NOT_A_TAB),
            (&chars, "state\tgo", NOT_A_TAB),
            (&chars, "state\t: accept", NOT_A_TAB),
            (&symbolic, "state\tgo", UNFINISHED),
            (&symbolic, "state\t: accept", UNNAMED),
        ];
        for (text, line, why) in both.chain(tabs) {
            let src = format!("{text}{line}\n");
            assert_eq!(refusals(&src), [(why.to_string(), line)], "{line:?} in:\n{src}");
        }
        assert_eq!(refusals(&format!("{symbolic}state\tgo: accept\n")), []);
    }

    /// The blanks a `state` line may hold beyond the printer's are no part of the machine.
    #[test]
    fn a_state_line_reads_with_other_blanks() {
        let line = "state halt: accept\n";
        for (text, tab) in [(char_text(), false), (one_plus_two(), true)] {
            assert_eq!(text.matches(line).count(), 1, "{text}");
            let loose = ["state halt:accept", "state  halt : accept", "\tstate \thalt\t:\taccept \t"];
            for with in loose.into_iter().chain(tab.then_some("state\thalt: accept")) {
                let src = text.replace(line, &format!("{with}\n"));
                assert_eq!(parse_tm_file(&src).print().as_ref(), Some(&text), "{with:?}");
            }
        }
    }

    /// The rules below a `state` line that defines no state belong to none. That line alone is told what is wrong with
    /// it: its rules are read for their own mistakes and for where they go, whatever state is above, if any is.
    #[test]
    fn rules_below_a_state_line_that_defines_no_state_belong_to_none() {
        let unknown = "unknown goto target `nowhere`";
        // A file, a rule for it, that rule with a mistake, what the mistake is, and that rule going nowhere.
        let forms = [
            (
                char_text(),
                "  [1] -> write [*], move [R], goto halt",
                "  [1] -> write [*], move [X], goto halt",
                "bad move (expected L/R/S)",
                "  [1] -> write [*], move [R], goto nowhere",
            ),
            (
                one_plus_two(),
                "  if r0 == 7 -> goto halt",
                "  if r9 == 7 -> goto halt",
                "unknown tape `r9`",
                "  if r0 == 7 -> goto nowhere",
            ),
        ];
        let (first, accept) = ("\n\nstate ", "state halt: accept\n");
        for (text, rule, wrong, why, astray) in &forms {
            let tab = text.starts_with("tapes").then_some(("state\tgo:", NOT_A_TAB));
            for (line, refusal) in DEFINES_NO_STATE.into_iter().chain(tab) {
                let block = format!("{line}\n{rule}\n{wrong}\n{astray}\n");
                let above_every_state = text.replacen(first, &format!("\n\n{block}state "), 1);
                let below_an_accept_state = text.replace(accept, &format!("{accept}{block}"));
                for src in [above_every_state, below_an_accept_state] {
                    let want = [(refusal, line), (*why, *wrong), (unknown, *astray)];
                    assert_eq!(refusals(&src), want.map(|(why, line)| (why.to_string(), line)), "in:\n{src}");
                    let nav = parse_tm_file_nav(&src).1;
                    assert_eq!(definition(&src, &nav, rule), Some("halt: accept"), "in:\n{src}");
                }
            }
        }
        // In a char machine's file a rule's count of symbols is checked once every line is in.
        let (text, line) = (char_text(), "  [1 1] -> write [* *], move [R R], goto halt");
        assert_eq!(
            refusals(&format!("{text}state:go:\n{line}\n")),
            [(NOT_A_COLON.to_string(), "state:go:"), ("rule arity does not match `tapes 1`".to_string(), line)]
        );
    }

    /// The next `state` line that defines a state takes the rules below it, one with a mistake of its own too.
    #[test]
    fn a_state_line_that_defines_a_state_takes_the_rules_below_it() {
        let after_accept = |name: &str| format!("rule after accept state `{name}` (accept states have no rules)");
        let wrong_tail = "expected `:` or `: accept` after the state name".to_string();
        let forms = [(char_text(), "  [1] -> write [*], move [R], goto halt"), (one_plus_two(), "  -> goto halt")];
        for (text, rule) in &forms {
            for (line, want) in [
                ("state last:", vec![]),
                ("state last: accept", vec![(after_accept("last"), *rule)]),
                ("state last: acept", vec![(wrong_tail.clone(), "state last: acept")]),
                (
                    "state halt: accept",
                    vec![
                        ("duplicate state name `halt`".to_string(), "state halt: accept"),
                        (after_accept("halt"), *rule),
                    ],
                ),
            ] {
                let below = format!("{line}\n{rule}\n");
                assert_eq!(refusals(&format!("{text}{below}")), want, "{line:?}");
                let refused = vec![(NOT_A_COLON.to_string(), "state:go:")];
                let src = format!("{text}state:go:\n{rule}\n{below}");
                assert_eq!(refusals(&src), [refused, want].concat(), "{line:?} below `state:go:`");
            }
        }
    }

    /// While the word `symbolic` is being typed the file is read as a char machine's, so its symbolic rules are wrong
    /// lines too. What says why is the message on the `encoding` line, and every name still resolves, one after a
    /// rule's `goto` too.
    #[test]
    fn a_half_typed_symbolic_encoding_is_reported_on_its_line() {
        let src = one_plus_two().replace("encoding symbolic", "encoding symb");
        let (file, nav) = parse_tm_file_nav(&src);
        let at = src.find("encoding symb").expect("the file has the line");
        let message = file.diagnostics().iter().find(|d| d.span == Span::new(at, at + 13)).map(|d| d.message.as_str());
        assert_eq!(message, Some("unknown `encoding` name `symb` (expected `unary`, `binary` or `symbolic`)"));
        assert_eq!(definition(&src, &nav, "start pc0"), Some("pc0:"));
        assert_eq!(definition(&src, &nav, "-> r0 := 1, goto pc1"), Some("pc1:"));
        assert_eq!(nav.definitions().count(), 6);
    }

    /// Without a first `encoding` line that says `symbolic`, a symbolic file is read as a char machine's, so nearly
    /// every line in it is wrong. What it says first is the line to write, and an `encoding symbolic` line below a
    /// misspelt one gets the same words.
    #[test]
    fn a_symbolic_file_read_as_a_char_machines_says_what_to_write() {
        let write = "belongs to a symbolic machine's file: write `encoding symbolic` as the file's only `encoding` \
                     line, above the states";
        let (symbolic, line) = (one_plus_two(), "encoding symbolic\n");
        let encoded = |with: &str| symbolic.replace(line, with);
        let below = encoded("").replace("state pc0:\n", "state pc0:\nencoding symbolic\n");
        let cases = [
            ("misspelt", encoded("encoding symbolc\n"), "version 3"),
            ("a capital", encoded("encoding Symbolic\n"), "version 3"),
            ("no name", encoded("encoding\n"), "version 3"),
            ("a char machine's name", encoded("encoding unary\n"), "version 3"),
            ("no line", encoded(""), "version 3"),
            ("below a state", below, "version 3"),
            ("a misspelt line above it", encoded("encoding symbolc\nencoding symbolic\n"), "encoding symbolic"),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(what, src, line)| {
                let diagnostics = parse_tm_file(src).diagnostics().to_vec();
                let on_the_line = |d: &&Diagnostic| &src[d.span.start..d.span.end] == *line;
                let first = diagnostics.iter().find(on_the_line).map(|d| d.message.clone());
                let is_first = *line != "version 3" || diagnostics.first().is_some_and(|d| on_the_line(&d));
                (!is_first || first != Some(format!("`{line}` {write}"))).then(|| format!("{what}: {diagnostics:?}"))
            })
            .collect();
        assert_eq!(wrong, Vec::<String>::new());
    }
}
