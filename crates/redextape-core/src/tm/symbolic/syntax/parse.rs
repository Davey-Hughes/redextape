//! The parser of a symbolic machine's text, whose format is the module doc of `tm/symbolic/syntax.rs`.

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{PARSE_ERRORS, Reported};
use crate::nav::{DefKind, NameIndex};
use crate::tm::comments::{self, AnchoredComment, TmAnchor, TmDirective, attach};
use crate::tm::file::Form;
use crate::tm::header::{MachineKind, ResultLines};
use crate::tm::rxm_syntax::parse_reg;
use crate::tm::symbolic::machine::{Expr, MAX_EXPR_DEPTH, Machine, Part, Pat, Rule, State, TapeRole, Write, too_deep};
use crate::tm::symbolic::syntax::{
    ARITHMETIC, FIXED_TAPES, REQUIRED, SYMBOLIC_HEADER_VERSION, SymbolicDocument, operator,
};
use crate::tm::syntax::{StateLine, err, header_position, line_containing, state_line};
use crate::tm::{Move, Reg, StateId, reg_str};
use crate::ty::Ty;
use crate::{Diagnostic, Span};

/// Why a word that only begins with `->` is refused: a rule's `->` is a word of its own.
const ARROW_ALONE: &str = "`->` needs a space after it";

/// Whether `c` ends the word before it, as whitespace does and as `(`, `)` and `,` do, each a word by itself.
pub(in crate::tm) fn ends_word(c: char) -> bool {
    c.is_whitespace() || matches!(c, '(' | ')' | ',')
}

/// A line's words, read from the left: each run of characters other than whitespace, `(`, `)` and `,`, and each
/// of those three on its own.
#[derive(Clone, Copy)]
struct Words<'s> {
    /// The line without its comment and the blanks at its end.
    line: &'s str,
    /// How far into `line` the words read so far reach.
    at: usize,
}

impl<'s> Words<'s> {
    /// The words of `line`, which has no comment. The blanks at its end go here, once, because trimming what is
    /// left of the line would read them all again for every word.
    fn new(line: &'s str) -> Words<'s> {
        Words { line: line.trim_end(), at: 0 }
    }

    fn word(&mut self) -> Option<&'s str> {
        let (rest, at) = self.rest();
        let first = rest.chars().next()?;
        let len = if ends_word(first) { first.len_utf8() } else { rest.find(ends_word).unwrap_or(rest.len()) };
        self.at = at + len;
        Some(&rest[..len])
    }

    /// What is left of the line, trimmed, and how far into the line it begins.
    fn rest(&self) -> (&'s str, usize) {
        let left = &self.line[self.at..];
        let rest = left.trim_start();
        (rest, self.at + left.len() - rest.len())
    }

    /// The state a rule's line goes to, and how far into the line its name begins, whatever is wrong before that. A
    /// name holds no whitespace, so it is what follows a `goto` with none from there to the end of the line.
    fn target(self) -> Option<(&'s str, usize)> {
        let last_blank = self.line.rfind(char::is_whitespace);
        let mut words = Words { at: 0, ..self };
        while let Some(word) = words.word() {
            let (name, at) = words.rest();
            if word == "goto" && !name.is_empty() && last_blank.is_none_or(|blank| blank < at) {
                return Some((name, at));
            }
        }
        None
    }

    /// The next word, without stepping over it.
    fn peek(mut self) -> Option<&'s str> {
        self.word()
    }

    /// Whether the next word is `want`, which it then steps over.
    fn eat(&mut self, want: &str) -> bool {
        let found = self.peek() == Some(want);
        if found {
            self.word();
        }
        found
    }

    fn expect(&mut self, want: &str) -> Result<(), String> {
        if self.eat(want) { Ok(()) } else { Err(format!("expected `{want}`")) }
    }

    /// The text of the words between here and `end`, which has read further into the same line.
    fn until(self, end: Words<'s>) -> &'s str {
        self.line[self.at..end.at].trim_start()
    }
}

/// One part of a rule's line, as the line writes it.
enum Clause<'s> {
    /// A condition, a test or the guard.
    When(&'s str),
    Write(&'s str),
    /// The name of a tape, and the way its head goes.
    Move(&'s str, Move),
}

/// What one rule line says, in that line's own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SymbolicRuleFacts {
    /// The conditions after `if`, tests and guard alike, or none for a rule without an `if`.
    pub when: Vec<String>,
    pub writes: Vec<String>,
    /// Each tape whose head moves, by name, and the way it goes.
    pub moves: Vec<(String, Move)>,
    pub goto: String,
}

/// The rule on the line containing `offset`, read from that line alone, for the reason the char form's `rule_at`
/// gives: a file with a mistake in it holds no machine, and is the one being edited. So a tape is any name, whether or
/// not the `tapes` line lists it.
///
/// `None` for a line that is not a rule, or is one with a mistake in it.
#[must_use]
pub fn rule_at(src: &str, offset: usize) -> Option<(Span, SymbolicRuleFacts)> {
    let (span, line) = line_containing(src, offset)?;
    let mut facts = SymbolicRuleFacts::default();
    let goto = lone_rule(line, |clause| match clause {
        Clause::When(text) => facts.when.push(text.to_string()),
        Clause::Write(text) => facts.writes.push(text.to_string()),
        Clause::Move(tape, way) => facts.moves.push((tape.to_string(), way)),
    })?;
    facts.goto = goto.to_string();
    Some((span, facts))
}

/// Whether `line` is a rule, by itself.
pub(in crate::tm) fn is_rule(line: &str) -> bool {
    lone_rule(line, |_| {}).is_some()
}

/// The state that `line` goes to, and how far into the line its name begins, when the line begins as a rule does,
/// whatever is wrong after that. No line of a char machine's file begins so.
pub(in crate::tm) fn rule_target(line: &str) -> Option<(&str, usize)> {
    let words = Words::new(comments::split_trailing(line).0);
    if matches!(words.peek(), Some("if" | "->")) { words.target() } else { None }
}

/// Reads `line` as a rule with no file around it, gives `each` its parts, and returns the name after its `goto`.
/// `None` when it does not read as one. The parser here has read no `tapes` line, so it takes any name for a tape's.
fn lone_rule<'s>(line: &'s str, each: impl FnMut(Clause<'s>)) -> Option<&'s str> {
    let words = Words::new(comments::split_trailing(line).0);
    Parser::default().rule_line(words, each).ok().map(|(_, goto, _)| goto)
}

/// The id of the state at place `i`. A file with more states than there are ids would not fit in memory.
#[allow(clippy::cast_possible_truncation)]
fn state_id(i: usize) -> StateId {
    i as StateId
}

/// A rule whose `goto` is still a name, since the state it names may come later in the file.
struct RawRule<'s> {
    /// Its `next` is a placeholder until `goto` is resolved.
    rule: Rule,
    goto: &'s str,
    span: Span,
}

struct RawState<'s> {
    name: &'s str,
    accept: bool,
    rules: Vec<RawRule<'s>>,
    span: Span,
}

/// Reads a symbolic machine's file, and indexes its state names. A file with an error is indexed too: each
/// `state NAME:`, each `start NAME` and each `goto NAME` that ends a rule, whether or not the rest of its line
/// reads.
///
/// A file whose every line reads is still checked by `Machine::validate`, and what that finds is reported on the
/// line it is about, so a document never holds a machine that is not a Turing machine.
#[must_use]
pub fn parse_symbolic_nav(src: &str) -> (SymbolicDocument, NameIndex) {
    let mut parser = Parser::default();
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        parser.line(line.trim_end_matches(['\r', '\n']), offset);
        offset += line.len();
    }
    parser.finish(src)
}

/// What the lines read so far come to.
#[derive(Default)]
struct Parser<'s> {
    /// Every header key seen, whether or not its line read, so that a line with a mistake in it is not
    /// reported as missing too.
    seen: HashSet<&'s str>,
    reg_tapes: Option<(usize, Span)>,
    result: ResultLines,
    tapes: Option<(Vec<TapeRole>, Span)>,
    /// Each tape's index in `tapes`, by name.
    tape_ids: HashMap<String, usize>,
    start: Option<(&'s str, Span)>,
    states: Vec<RawState<'s>>,
    state_names: HashSet<&'s str>,
    /// Whether the last `state` line defines no state. The rules below such a line are no part of the state above it,
    /// so they go in `stray_rules`, to be checked like any others.
    state_refused: bool,
    stray_rules: Vec<RawRule<'s>>,
    comments: Vec<AnchoredComment<TmAnchor>>,
    /// The own-line comments that wait for the line below them.
    pending: Vec<String>,
    nav: NameIndex,
    diagnostics: Reported,
}

impl<'s> Parser<'s> {
    /// Reads one line, its terminator left out, which begins `at` bytes into the file.
    fn line(&mut self, content: &'s str, at: usize) {
        if let Some(body) = comments::whole_line(content.trim_start()) {
            self.pending.push(body.to_string());
            return;
        }
        let span = Span::new(at, at + content.len());
        let mut words = Words::new(comments::split_trailing(content).0);
        let Some(key) = words.word() else { return };
        let read = if let Some(line) = state_line(content, Form::Symbolic) {
            self.state(line, span).map(Some)
        } else if matches!(key, "if" | "->") {
            // A rule's first word is part of the rule, so it is read again.
            let read = self.rule(Words { at: 0, ..words }, span);
            if read.is_err() {
                self.index_target(words, span);
            }
            read
        } else {
            self.directive(key, words, span).map(Some)
        };
        match read {
            Ok(Some(anchor)) => attach(&mut self.comments, &mut self.pending, anchor, content),
            // A rule of no state is no line the printer writes, so no comment can go with it.
            Ok(None) => {}
            Err(why) => self.diagnostics.push(err(span, why)),
        }
    }

    /// The span of `name`, which begins `at` bytes into the line at `line`.
    fn name_span(line: Span, name: &str, at: usize) -> Span {
        Span::new(line.start + at, line.start + at + name.len())
    }

    /// Indexes the `goto` of a line that does not read as a rule, which an editor asks about while the line is
    /// being typed.
    fn index_target(&mut self, words: Words<'s>, span: Span) {
        if let Some((goto, at)) = words.target() {
            self.nav.push_reference(goto, Self::name_span(span, goto, at));
        }
    }

    /// Reads a header line, `words` being what follows its key.
    fn directive(&mut self, key: &'s str, words: Words<'s>, span: Span) -> Result<TmAnchor, String> {
        if matches!(key, "width" | "slots" | "tape" | "reduced" | "steps") {
            return Err(format!("`{key}` has no meaning for a symbolic machine"));
        }
        let declares = matches!(key, "enum" | "struct");
        if !declares && !REQUIRED.contains(&key) {
            // It may be a rule whose first word is wrong, or a char machine's.
            self.index_target(words, span);
            return Err(if key.starts_with("->") { ARROW_ALONE } else { "unrecognized line" }.into());
        }
        let (value, at) = words.rest();
        if key == "start" && !value.is_empty() {
            self.nav.push_reference(value, Self::name_span(span, value, at));
        }
        let again = !self.seen.insert(key);
        header_position(key, &self.states)?;
        if again && !declares {
            let what = if matches!(key, "tapes" | "start") { "line" } else { "directive" };
            return Err(format!("duplicate `{key}` {what}"));
        }
        let directive = match key {
            "version" if value == SYMBOLIC_HEADER_VERSION.to_string() => TmDirective::Version,
            "version" => {
                return Err(format!("a symbolic machine's file is `version {SYMBOLIC_HEADER_VERSION}`"));
            }
            "encoding" if value == MachineKind::Symbolic.name() => TmDirective::Encoding,
            "encoding" => {
                return Err(format!("expected `encoding {}`, found `{value}`", MachineKind::Symbolic.name()));
            }
            "reg-tapes" => {
                let count = value.bytes().all(|b| b.is_ascii_digit()).then(|| value.parse().ok()).flatten();
                let count = count.ok_or_else(|| format!("expected `reg-tapes <count>`, found `{value}`"))?;
                self.reg_tapes = Some((count, span));
                TmDirective::RegTapes
            }
            "arithmetic" if value == ARITHMETIC => TmDirective::Arithmetic,
            "arithmetic" => return Err(format!("unsupported arithmetic (this build reads `{ARITHMETIC}`)")),
            "tapes" => {
                let tapes = tape_list(words)?;
                self.tape_ids = tapes.iter().enumerate().map(|(t, role)| (role.name(), t)).collect();
                self.tapes = Some((tapes, span));
                return Ok(TmAnchor::Tapes);
            }
            "start" => {
                if value.is_empty() {
                    return Err("expected `start <name>`".into());
                }
                self.start = Some((value, span));
                return Ok(TmAnchor::Start);
            }
            "result" => {
                self.result.line(key, value, span)?;
                TmDirective::Result
            }
            _ => {
                self.result.line(key, value, span)?;
                TmDirective::Decl(self.result.decls_parsed() - 1)
            }
        };
        Ok(TmAnchor::Directive(directive))
    }

    /// Takes in a `state` line. A state whose name is taken, or that does not say `accept` right, is still kept, so
    /// that its rules and the lines that name it are read as they are.
    fn state(&mut self, line: Result<StateLine<'s>, &'static str>, span: Span) -> Result<TmAnchor, String> {
        self.state_refused = line.is_err();
        let StateLine { name, at, tail } = line?;
        self.nav.push_definition(name, Self::name_span(span, name, at), DefKind::State, None);
        let accept = tail == "accept";
        if !accept && !tail.is_empty() {
            self.diagnostics.push(err(span, "expected `:` or `: accept` after the state name"));
        }
        if !self.state_names.insert(name) {
            self.diagnostics.push(err(span, format!("duplicate state name `{name}`")));
        }
        self.states.push(RawState { name, accept, rules: Vec::new(), span });
        Ok(TmAnchor::State(state_id(self.states.len() - 1)))
    }

    /// Reads a rule into the state it belongs to. No anchor when it belongs to none.
    fn rule(&mut self, words: Words<'s>, span: Span) -> Result<Option<TmAnchor>, String> {
        let above = self.states.len().checked_sub(1);
        let owner = if self.state_refused { None } else { Some(above.ok_or("rule outside any state")?) };
        if let Some(state) = owner.map(|i| &self.states[i]).filter(|state| state.accept) {
            return Err(format!("rule after accept state `{}` (accept states have no rules)", state.name));
        }
        let (rule, goto, at) = self.rule_line(words, |_| {})?;
        self.nav.push_reference(goto, Self::name_span(span, goto, at));
        let rules = owner.map_or(&mut self.stray_rules, |i| &mut self.states[i].rules);
        rules.push(RawRule { rule, goto, span });
        let index = rules.len() - 1;
        Ok(owner.map(|i| TmAnchor::Rule { state: state_id(i), index }))
    }

    /// Reads a rule's whole line and gives `each` its parts as it goes. Returns the rule, whose `next` is a
    /// placeholder, the name after its `goto`, and how far into the line that name begins.
    fn rule_line(
        &self,
        mut words: Words<'s>,
        mut each: impl FnMut(Clause<'s>),
    ) -> Result<(Rule, &'s str, usize), String> {
        let mut rule = Rule { tests: Vec::new(), guard: None, writes: Vec::new(), moves: Vec::new(), next: 0 };
        if words.eat("if") {
            each(self.condition(&mut words, &mut rule)?);
            while words.eat("and") {
                each(self.condition(&mut words, &mut rule)?);
            }
        }
        if words.peek().is_some_and(|word| word != "->" && word.starts_with("->")) {
            return Err(ARROW_ALONE.into());
        }
        words.expect("->")?;
        while !words.eat("goto") {
            if words.rest().0.is_empty() {
                return Err("expected `goto`".into());
            }
            each(self.item(&mut words, &mut rule)?);
            if !words.rest().0.is_empty() {
                words.expect(",")?;
            }
        }
        let (goto, at) = words.rest();
        if goto.is_empty() {
            return Err("expected a goto target".into());
        }
        Ok((rule, goto, at))
    }

    /// One condition, a test or the guard, which part by their second and third words.
    fn condition(&self, words: &mut Words<'s>, rule: &mut Rule) -> Result<Clause<'s>, String> {
        let from = *words;
        let mut ahead = *words;
        ahead.word();
        let pat = if ahead.eat("is") {
            ahead.expect("number")?;
            Some(Pat::Number)
        } else if !ahead.eat("==") {
            None
        } else if ahead.eat("_") {
            Some(Pat::Blank)
        } else {
            ahead.eat("#").then_some(Pat::Mark)
        };
        if let Some(pat) = pat {
            rule.tests.push((self.tape(words)?, pat));
            *words = ahead;
        } else if rule.guard.replace(self.expr(words, 0)?).is_some() {
            return Err("a rule has at most one guard".into());
        }
        Ok(Clause::When(from.until(*words)))
    }

    /// One write or move.
    fn item(&self, words: &mut Words<'s>, rule: &mut Rule) -> Result<Clause<'s>, String> {
        if words.eat("move") {
            let from = *words;
            let tape = self.tape(words)?;
            let name = from.until(*words);
            let way = match words.word() {
                Some("L") => Move::L,
                Some("R") => Move::R,
                _ => return Err("bad move (expected L/R)".into()),
            };
            rule.moves.push((tape, way));
            return Ok(Clause::Move(name, way));
        }
        let from = *words;
        let tape = self.tape(words)?;
        words.expect(":=")?;
        let write = if words.eat("_") { Write::Blank } else { Write::Value(self.expr(words, 0)?) };
        rule.writes.push((tape, write));
        Ok(Clause::Write(from.until(*words)))
    }

    /// An expression inside `depth` pairs of parentheses.
    fn expr(&self, words: &mut Words<'s>, depth: usize) -> Result<Expr, String> {
        let a = self.operand(words, depth)?;
        let Some(op) = words.peek().and_then(operator) else { return Ok(a) };
        words.word();
        let b = self.operand(words, depth)?;
        if words.peek().and_then(operator).is_some() {
            return Err("operators have no precedence: put one of the two operations in parentheses".into());
        }
        Ok(Expr::Bin(op, Box::new(a), Box::new(b)))
    }

    fn operand(&self, words: &mut Words<'s>, depth: usize) -> Result<Expr, String> {
        let Some(word) = words.word() else { return Err("expected a tape, a number or `(`".into()) };
        match word {
            "(" => self.enclosed(words, depth),
            "n2i" => {
                words.expect("(")?;
                Ok(Expr::NatToInt(Box::new(self.enclosed(words, depth)?)))
            }
            "i2n" => {
                words.expect("(")?;
                Ok(Expr::IntToNat(Box::new(self.enclosed(words, depth)?)))
            }
            _ => match number(word) {
                Some(literal) => literal,
                None if is_name(word) => self.tape_named(word).map(Expr::At),
                None => Err(format!("expected a tape, a number or `(`, found `{word}`")),
            },
        }
    }

    /// The rest of an expression whose `(` was the last word read, up to its `)`. The limit is what keeps the
    /// recursion off the end of the stack on a line that opens parentheses without end.
    fn enclosed(&self, words: &mut Words<'s>, depth: usize) -> Result<Expr, String> {
        if depth >= MAX_EXPR_DEPTH {
            return Err(too_deep());
        }
        let e = self.expr(words, depth + 1)?;
        words.expect(")")?;
        Ok(e)
    }

    fn tape(&self, words: &mut Words<'s>) -> Result<usize, String> {
        match words.word() {
            Some(word) if is_name(word) => self.tape_named(word),
            Some(word) => Err(format!("expected a tape, found `{word}`")),
            None => Err("expected a tape".into()),
        }
    }

    /// The index of the tape `name`. Without a `tapes` line that read, every name passes: that line's own error
    /// already refuses the file, and one more for each rule under it would bury it.
    fn tape_named(&self, name: &str) -> Result<usize, String> {
        match self.tape_ids.get(name) {
            Some(&t) => Ok(t),
            None if self.tapes.is_none() => Ok(0),
            None => Err(format!("unknown tape `{name}`")),
        }
    }

    fn finish(mut self, src: &str) -> (SymbolicDocument, NameIndex) {
        self.nav.link();
        for text in self.pending.drain(..) {
            self.comments.push(AnchoredComment { text, anchor: TmAnchor::Eof, own_line: true });
        }
        self.result.place_comments(&mut self.comments);
        let (nav, comments) = (std::mem::take(&mut self.nav), std::mem::take(&mut self.comments));
        let document = match self.build(src) {
            Ok((machine, result)) => {
                SymbolicDocument { machine: Some(machine), result: Some(result), comments, diagnostics: Vec::new() }
            }
            Err(diagnostics) => SymbolicDocument { machine: None, result: None, comments: Vec::new(), diagnostics },
        };
        (document, nav)
    }

    /// The machine and type the lines of `src` come to, or what is wrong with the file.
    fn build(self, src: &str) -> Result<(Machine, Ty), Vec<Diagnostic>> {
        // Where an error about no one line goes, as in a char machine's file.
        let nowhere = Span::new(0, 0);
        let mut wrong = self.diagnostics;
        let missing: Vec<&str> = REQUIRED.into_iter().filter(|key| !self.seen.contains(key)).collect();
        if !missing.is_empty() {
            wrong.push(err(nowhere, format!("incomplete header: missing {}", missing.join(", "))));
        }

        let (tapes, tapes_at) = self.tapes.unzip();
        let mut machine = Machine { tapes: tapes.unwrap_or_default(), states: Vec::new(), start: 0 };
        if let Some(at) = tapes_at {
            let found = machine.reg_tapes();
            if let Some((count, span)) = self.reg_tapes
                && count != found
            {
                let s = if found == 1 { "" } else { "s" };
                let has = format!("which has {found} register tape{s}");
                wrong.push(err(span, format!("`reg-tapes {count}` does not match the `tapes` line, {has}")));
            }
            if machine.reg_cell(Reg::Rr).is_none() {
                wrong.push(err(at, "`rr` is on no tape"));
            }
        }
        let result = match self.result.finish() {
            Some(Err((why, at))) => {
                wrong.push(err(at.unwrap_or(nowhere), why));
                None
            }
            Some(Ok(ty)) => Some(ty),
            None => None,
        };

        let ids: HashMap<&str, StateId> = self.states.iter().map(|s| s.name).zip(0..).collect();
        let unknown = |goto: &str, span: Span| err(span, format!("unknown goto target `{goto}`"));
        // Each state's line and its rules' lines, to report what `problems` finds on.
        let mut lines: Vec<(Span, Vec<Span>)> = Vec::with_capacity(self.states.len());
        for state in self.states {
            lines.push((state.span, state.rules.iter().map(|raw| raw.span).collect()));
            let mut rules = Vec::with_capacity(state.rules.len());
            for RawRule { mut rule, goto, span } in state.rules {
                match ids.get(goto) {
                    Some(&id) => rule.next = id,
                    None => wrong.push(unknown(goto, span)),
                }
                rules.push(rule);
            }
            machine.states.push(State { name: state.name.to_string(), accept: state.accept, rules });
        }
        let astray = self.stray_rules.iter().filter(|raw| !ids.contains_key(raw.goto));
        astray.for_each(|raw| wrong.push(unknown(raw.goto, raw.span)));
        let start_at = self.start.map(|(_, span)| span);
        if let Some((name, span)) = self.start {
            match ids.get(name) {
                Some(&id) => machine.start = id,
                None => wrong.push(err(span, format!("unknown start state `{name}`"))),
            }
        }

        // A type is lacking only where its line is missing or wrong, which is in `wrong` already.
        let Some(result) = result.filter(|_| wrong.is_empty()) else { return Err(wrong.finish(src, PARSE_ERRORS)) };
        for (part, what) in machine.problems() {
            let line = match part {
                Part::Whole => None,
                Part::Start => start_at,
                Part::Tapes => tapes_at,
                Part::State(i) => lines.get(i).map(|(state, _)| *state),
                Part::Rule(i, j) => lines.get(i).and_then(|(_, rules)| rules.get(j)).copied(),
            };
            wrong.push(err(line.unwrap_or(nowhere), what));
        }
        if wrong.is_empty() { Ok((machine, result)) } else { Err(wrong.finish(src, PARSE_ERRORS)) }
    }
}

/// A word that could be a tape's name, so one that names no tape is reported as unknown rather than as out of
/// place.
fn is_name(word: &str) -> bool {
    word.starts_with(char::is_alphabetic)
}

/// `word` as a literal, or why its number does not fit; `None` when it is no number. A leading `+`, which
/// `str::parse` takes, is no part of the format.
fn number(word: &str) -> Option<Result<Expr, String>> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let literal =
        if word.starts_with('-') { word.parse().ok().map(Expr::IntLit) } else { word.parse().ok().map(Expr::Lit) };
    Some(literal.ok_or_else(|| format!("`{word}` does not fit 64 bits")))
}

/// The register `word` spells as `reg_str` would, so that `r01` is no second name for `r1`.
fn register(word: &str) -> Option<Reg> {
    parse_reg(word).filter(|&r| reg_str(r) == word)
}

/// What a `tapes` line lists after its key.
fn tape_list(mut words: Words<'_>) -> Result<Vec<TapeRole>, String> {
    let mut tapes = Vec::new();
    while let Some(word) = words.word() {
        tapes.push(if word == "shared" {
            words.expect("(")?;
            let mut regs = Vec::new();
            while !words.eat(")") {
                let Some(word) = words.word() else { return Err("expected `)`".into()) };
                regs.push(register(word).ok_or_else(|| format!("`{word}` is not a register"))?);
            }
            TapeRole::Shared(regs)
        } else {
            let role = FIXED_TAPES.into_iter().find(|role| role.name() == word);
            let role = role.or_else(|| register(word).map(TapeRole::Reg));
            role.ok_or_else(|| format!("unknown tape `{word}`"))?
        });
    }
    Ok(tapes)
}
