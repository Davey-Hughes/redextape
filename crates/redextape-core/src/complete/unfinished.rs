//! What a half-written program leaves open at the cursor, and the text that closes it.
//!
//! One pass over the tokens before the cursor keeps what still waits for its rest (`Open`): a bracket of any
//! kind, and a construct at any depth among them, as an `if` with no body yet or an rxML `let` with no `in`.
//! `endings` then closes that stack from the innermost out, a level at a time, so that the least text the
//! parser takes is found first and what stands after the cursor closes the rest.
//!
//! The pass reads words, not grammar. What it gets wrong costs an answer and never makes a wrong one: the
//! parser has the last word on every ending.

use crate::analysis::{Classified, TokenClass};
use crate::language::Language;

/// How many levels are closed one at a time, before all that is open is closed at once.
const LEVELS: usize = 8;

/// The most endings `endings` gives: none, a separator, one for each level, and everything closed.
#[cfg(test)]
const MAX_ENDINGS: usize = 2 + LEVELS + 1;

/// Something begun before the cursor that waits for its rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Paren,
    Bracket,
    /// The `{` of a block of statements.
    Block,
    /// The `{` of anything a separator divides: a struct's fields, an rxC initializer, an rxML record.
    Fields,
    /// An rxML record's `{` with nothing after it: what follows may be a label, or the record of
    /// `{ r with x = 1 }`.
    Update,
    /// The `{` of a redextape `match`'s arms.
    Arms,
    /// The arms of an rxML `match` or `function`, which nothing closes.
    Cases,
    /// A match arm before its arrow, or an rxML `fun`'s parameters.
    Arm,
    /// `match`, before its arms.
    Match,
    /// A redextape `if`, `while`, `for` or `fn`, before its block.
    Head,
    /// A redextape `for`'s pattern, before its `in`. Its `{` is the pattern's and not the loop's.
    Each,
    /// A redextape `let`'s pattern, before its `=`.
    Binding,
    /// An rxC statement, before its `;`.
    Statement,
    /// What an rxC `if`, `else`, `while`, `for`, `switch` or `do` runs, before it starts.
    Body,
    /// An rxC `do`, before its `while`.
    Do,
    /// An rxC `case` or `default`, before its `:`.
    Label,
    /// An rxC `?`, before its `:`.
    Choice,
    /// The `(` of an rxC `for`, with how many of its two `;` are written.
    For(u8),
    /// An rxML `let`, before its `in`.
    Let,
    /// An rxML `if`, before its `then`.
    If,
    /// An rxML `then`, before its `else`.
    Then,
}

impl Open {
    fn is_bracket(self) -> bool {
        matches!(self, Open::Paren | Open::Bracket | Open::Block | Open::Fields | Open::Arms | Open::For(_))
    }

    /// The text that closes it, `None` for what nothing closes. The lines after the cursor may hold the same again,
    /// and the parser recovers from that with the name kept.
    fn closer(self, language: Language) -> Option<&'static str> {
        let ml = language == Language::Ml;
        Some(match self {
            Open::Paren | Open::For(2..) => ")",
            Open::Bracket => "]",
            Open::Block | Open::Fields | Open::Arms => "}",
            Open::Update => " with x = 0",
            Open::Cases => return None,
            Open::Arm if ml => " -> 0",
            Open::Arm => " => 0",
            Open::Match if ml => " with _ -> 0",
            // The parser drops a `match` with no arm, and what it matches on with it.
            Open::Match => " { _ => 0 }",
            Open::Head | Open::Body => " {}",
            Open::Each => " in [] {}",
            Open::Binding => " = 0",
            Open::Statement => ";",
            Open::Do => " while (true);",
            Open::Label => ":",
            Open::Choice => " : 0",
            Open::For(0) => ";;)",
            Open::For(1) => ";)",
            Open::Let => " in 0",
            Open::If => " then 0 else 0",
            Open::Then => " else 0",
        })
    }
}

/// What parts an item from the next in `around`, or at the top level: the next may be on the line after the
/// cursor's. Only redextape's parser needs it to keep what follows.
fn separator(language: Language, around: Option<Open>) -> Option<&'static str> {
    if language != Language::Redextape {
        return None;
    }
    match around {
        Some(Open::Paren | Open::Bracket | Open::Fields | Open::Arms) => Some(","),
        None | Some(Open::Block) => Some(";"),
        _ => None,
    }
}

/// What to try after a name at the end of `before` until the parser keeps it, in this order: nothing, a separator
/// where one can stand, then the innermost thing open closed, then the innermost two, and so on for `LEVELS` of
/// them, and last everything. `tokens` are those of a text that starts with `before`.
pub(super) fn endings(language: Language, before: &str, tokens: &Classified) -> Vec<String> {
    let open = open_at(language, before, tokens);
    let mut out = vec![String::new()];
    out.extend(separator(language, open.last().copied()).map(str::to_string));
    let mut closed = String::new();
    let closers: Vec<&str> = open.iter().rev().filter_map(|open| open.closer(language)).collect();
    for (level, closer) in closers.iter().enumerate() {
        closed.push_str(closer);
        if level < LEVELS || level + 1 == closers.len() {
            out.push(closed.clone());
        }
    }
    out
}

/// What is open at the end of `before`, outermost first.
fn open_at(language: Language, before: &str, tokens: &Classified) -> Vec<Open> {
    let mut scan = Scan::default();
    for (span, class) in tokens.iter().filter(|(_, class)| *class != TokenClass::Comment) {
        let Some(text) = before.get(span.start..span.end) else { break };
        match language {
            Language::Redextape => scan.redextape(text),
            Language::C => scan.c(text),
            Language::Ml => scan.ml(text, before.get(..span.start).is_none_or(|b| b.is_empty() || b.ends_with('\n'))),
        }
        scan.last = (text, *class);
    }
    if language == Language::C {
        // The name at the cursor may be the first word of a statement.
        scan.start_statement();
    }
    scan.open
}

/// The pass over the tokens. Each token opens or closes a bounded number of things beside what it pops, so the
/// time is in step with the text's length.
struct Scan<'a> {
    open: Vec<Open>,
    /// How many `(`, `[` and `{` are open, so that a closer that closes nothing costs no search.
    count: [usize; 3],
    /// The token before this one.
    last: (&'a str, TokenClass),
}

impl Default for Scan<'_> {
    fn default() -> Self {
        Scan { open: Vec::new(), count: [0; 3], last: ("", TokenClass::Punct) }
    }
}

impl Scan<'_> {
    /// Which of `count`'s brackets `open` is.
    fn kind(open: Open) -> Option<usize> {
        match open {
            Open::Paren | Open::For(_) => Some(0),
            Open::Bracket => Some(1),
            Open::Block | Open::Fields | Open::Arms => Some(2),
            _ => None,
        }
    }

    fn top(&self) -> Option<Open> {
        self.open.last().copied()
    }

    fn push(&mut self, open: Open) {
        if let Some(kind) = Self::kind(open) {
            self.count[kind] += 1;
        }
        self.open.push(open);
    }

    fn pop(&mut self) -> Option<Open> {
        let open = self.open.pop()?;
        if let Some(kind) = Self::kind(open) {
            self.count[kind] -= 1;
        }
        Some(open)
    }

    /// Pop `open` if it is innermost.
    fn pop_if(&mut self, open: Open) -> bool {
        let is_top = self.top() == Some(open);
        if is_top {
            self.pop();
        }
        is_top
    }

    /// Close the innermost bracket of a kind, and what is still open inside it.
    fn close(&mut self, kind: usize) {
        if self.count[kind] > 0 {
            while self.pop().is_some_and(|open| Self::kind(open) != Some(kind)) {}
        }
    }

    /// Pop what is open inside the innermost bracket down to the nearest `wanted`, and that too if `through`.
    /// Where no `wanted` is there, the program is broken, and all of it goes. Whether there was one.
    fn end(&mut self, wanted: Open, through: bool) -> bool {
        while let Some(top) = self.top().filter(|top| !top.is_bracket()) {
            if top == wanted {
                if through {
                    self.pop();
                }
                return true;
            }
            self.pop();
        }
        false
    }

    /// Pop all that is open inside the innermost bracket.
    fn end_item(&mut self) {
        while self.top().is_some_and(|top| !top.is_bracket()) {
            self.pop();
        }
    }

    /// Whether the last redextape token leaves an expression to be written. A `>` may end a type, and a `?` ends
    /// its operand.
    fn wants_a_value(&self) -> bool {
        matches!(self.last.0, "if" | "while" | "in" | "match" | "=")
            || (self.last.1 == TokenClass::Operator && !matches!(self.last.0, ">" | "?"))
    }

    fn redextape(&mut self, text: &str) {
        match text {
            "(" => self.push(Open::Paren),
            "[" => self.push(Open::Bracket),
            // In a head, where a value is still to come, it starts that value and not the body: `if { a } == b {`.
            "{" if matches!(self.top(), Some(Open::Head | Open::Match)) && self.wants_a_value() => {
                self.push(Open::Block);
            }
            "{" => {
                if self.pop_if(Open::Match) {
                    self.push(Open::Arms);
                    self.push(Open::Arm);
                } else if !self.pop_if(Open::Head) && self.last.1 == TokenClass::Ident {
                    self.push(Open::Fields);
                } else {
                    self.push(Open::Block);
                }
            }
            ")" => self.close(0),
            "]" => self.close(1),
            "}" => {
                self.close(2);
                // An arm whose body ends in a block needs no comma.
                if self.top() == Some(Open::Arms) {
                    self.push(Open::Arm);
                }
            }
            "," if self.top() == Some(Open::Arms) => self.push(Open::Arm),
            // After a pattern it is the arm's guard, which the arrow ends.
            "if" if self.top() == Some(Open::Arm) => {}
            "if" | "while" | "fn" => self.push(Open::Head),
            "for" => self.push(Open::Each),
            "in" => {
                if self.pop_if(Open::Each) {
                    self.push(Open::Head);
                }
            }
            "match" => self.push(Open::Match),
            "let" => self.push(Open::Binding),
            "=" => {
                self.pop_if(Open::Binding);
            }
            // The `}` before an `else` ended a branch, not the arm.
            "=>" | "else" => {
                self.pop_if(Open::Arm);
            }
            ";" => self.end_item(),
            _ => {}
        }
    }

    fn c(&mut self, text: &str) {
        match text {
            "(" if self.last.0 == "for" => self.push(Open::For(0)),
            "(" => {
                if !matches!(self.last.0, "if" | "while" | "switch") {
                    self.start_statement();
                }
                self.push(Open::Paren);
            }
            "{" => {
                let runs = self.pop_if(Open::Body) || self.top() == Some(Open::Block);
                let function = self.open.is_empty() && self.last.0 == ")";
                self.push(if runs || function { Open::Block } else { Open::Fields });
            }
            ")" => self.close(0),
            "}" => self.close(2),
            "while" if self.pop_if(Open::Do) => self.push(Open::Statement),
            "if" | "while" | "for" | "switch" | "else" | "do" => {
                self.pop_if(Open::Body);
                if text == "do" {
                    self.push(Open::Do);
                }
                self.push(Open::Body);
            }
            "case" | "default" => self.push(Open::Label),
            "?" => self.push(Open::Choice),
            ":" => {
                let _ = self.pop_if(Open::Choice) || self.pop_if(Open::Label);
            }
            ";" => {
                while self.pop_if(Open::Choice) {}
                if let Some(Open::For(written)) = self.top() {
                    self.pop();
                    self.push(Open::For((written + 1).min(2)));
                } else {
                    let _ = self.pop_if(Open::Statement) || self.pop_if(Open::Body) || self.pop_if(Open::Label);
                }
            }
            _ => self.start_statement(),
        }
    }

    /// Open the statement this token starts, where one can start.
    fn start_statement(&mut self) {
        if self.pop_if(Open::Body) || self.top() == Some(Open::Block) {
            self.push(Open::Statement);
        }
    }

    /// `margin`: the token is the first of a line that is not indented, where a `let` begins an item.
    fn ml(&mut self, text: &str, margin: bool) {
        self.pop_if(Open::Update);
        match text {
            "(" => self.push(Open::Paren),
            "[" => self.push(Open::Bracket),
            "{" => {
                self.push(Open::Fields);
                self.push(Open::Update);
            }
            ")" => self.close(0),
            "]" => self.close(1),
            "}" => self.close(2),
            "let" if margin => {
                self.open.clear();
                self.count = [0; 3];
            }
            "let" => self.push(Open::Let),
            "in" => {
                self.end(Open::Let, true);
            }
            "if" => self.push(Open::If),
            "then" => {
                self.end(Open::If, true);
                self.push(Open::Then);
            }
            "else" => {
                self.end(Open::Then, true);
            }
            "match" => self.push(Open::Match),
            // Right inside a bracket, it is a record's: `{ r with x = 1 }`.
            "with" if self.top().is_some_and(Open::is_bracket) => {}
            "with" | "function" => {
                if text == "with" {
                    self.end(Open::Match, true);
                }
                self.push(Open::Cases);
                self.push(Open::Arm);
            }
            "fun" => self.push(Open::Arm),
            "->" => {
                self.pop_if(Open::Arm);
            }
            // In a pattern's parentheses, it parts two alternatives.
            "|" => {
                if self.end(Open::Cases, false) {
                    self.push(Open::Arm);
                }
            }
            "," | ";" => self.end_item(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::classify;
    use crate::span::Span;

    /// `endings` at the end of `before`, as `source` asks for them.
    fn after(language: Language, before: &str) -> Vec<String> {
        let mut tokens = classify(language, before);
        tokens.push((Span::new(before.len(), before.len() + 1), TokenClass::Ident));
        endings(language, before, &tokens)
    }

    /// All that is open at the end of `before`, closed.
    fn closed(language: Language, before: &str) -> String {
        let open = open_at(language, before, &classify(language, before));
        open.iter().rev().filter_map(|open| open.closer(language)).collect()
    }

    /// What closes each construct at the depth it stands at, innermost first, past a closer that closes nothing
    /// and brackets left open inside a pair.
    #[test]
    fn all_that_is_open_is_closed_where_it_stands() {
        let (rxt, c, ml) = (Language::Redextape, Language::C, Language::Ml);
        for (language, before, rest) in [
            (rxt, "f(a, { g([1, (2]", ")})"),
            (rxt, "f([1) } [ (", ")]"),
            (rxt, "// (\n\"[\" '{' ", ""),
            (rxt, "fn f(n: Int) -> Int { g(if n > ", " {})}"),
            (rxt, "if a { b } else if ", " {}"),
            (rxt, "while let P { x } = ", " {}"),
            (rxt, "if { a; ", "} {}"),
            (rxt, "if { a } == { ", "} {}"),
            (rxt, "fn f() -> List<Int> { ", "}"),
            (rxt, "match { ", "} { _ => 0 }"),
            (rxt, "if let P { x", "} = 0 {}"),
            (rxt, "let P { ", "} = 0"),
            (rxt, "for P { ", "} in [] {}"),
            (rxt, "for P { x } in [", "] {}"),
            (rxt, "match ", " { _ => 0 }"),
            (rxt, "match x { ", " => 0}"),
            (rxt, "match x { n if n > ", " => 0}"),
            (rxt, "match x { 1 => ", "}"),
            (rxt, "match x { 1 => 2, ", " => 0}"),
            (rxt, "match x { 1 => { 2 } ", " => 0}"),
            (rxt, "match x { 1 => if a { 2 } else { ", "}}"),
            (rxt, "P { x: xs.map(|a| { ", "})}"),
            (rxt, "if a { P { x: ", "}}"),
            (c, "int f(int n) { return g(n > 1 ? ", " : 0);}"),
            (c, "int f() { n = a ? b : ", ";}"),
            (c, "int f() { if (", ") {}}"),
            (c, "int f() { if (a) return ", ";}"),
            (c, "int f() { if (a) { b(); } else ", ";}"),
            (c, "int f() { do ", "; while (true);}"),
            (c, "int f() { do { n = ", ";} while (true);}"),
            (c, "int f() { do n = 1; while (", ");}"),
            (c, "int f() { for (", ";;) {}}"),
            (c, "int f() { for (int i = 0; ", ";) {}}"),
            (c, "int f() { for (int i = 0; i < 3; ", ") {}}"),
            (c, "int f() { switch (a) { case ", ":}}"),
            (c, "int f() { switch (a) { case 1: return ", ";}}"),
            (c, "int f() { while (a); list<int> xs = {1, ", "};}"),
            (c, "struct p { int x; }; int f() { ", ";}"),
            (c, "struct p { int x; }; struct q { ", "}"),
            (ml, "let f = (let a = ", " in 0)"),
            (ml, "let f = let rec g = 1 and h = ", " in 0"),
            (ml, "let f = let a = 1 in ", ""),
            (ml, "let f = (if ", " then 0 else 0)"),
            (ml, "let f = (if a then ", " else 0)"),
            (ml, "let f = (if a then b else ", ")"),
            (ml, "let f = (match ", " with _ -> 0)"),
            (ml, "let f = (match a with ", " -> 0)"),
            (ml, "let f = (match a with 1 -> ", ")"),
            (ml, "let f = (match a with 1 -> 2 | ", " -> 0)"),
            (ml, "let f = (function ", " -> 0)"),
            (ml, "let f = (fun a ", " -> 0)"),
            (ml, "let f = [if a then b; { r with x = if ", " then 0 else 0}]"),
            (ml, "let f = (if a\nlet g = ", ""),
        ] {
            assert_eq!(closed(language, before), rest, "{before:?}");
        }
    }

    /// The order the endings are tried in, and how many there are at any depth.
    #[test]
    fn endings_close_a_level_at_a_time() {
        let got = after(Language::Redextape, "f([if ");
        assert_eq!(got, ["", " {}", " {}]", " {}])"]);
        assert_eq!(after(Language::Redextape, "f("), ["", ",", ")"]);
        assert_eq!(after(Language::Redextape, "f({ "), ["", ";", "}", "})"]);
        let got = after(Language::Ml, "let f = [let a = (b, ");
        assert_eq!(got, ["", ")", ") in 0", ") in 0]"]);
        assert_eq!(after(Language::C, "int f() { g("), ["", ")", ");", ");}"]);
        assert_eq!(after(Language::Ml, "let f r = { "), ["", " with x = 0", " with x = 0}"]);
        for (language, before) in [
            (Language::Redextape, "f(match a { 1 => ".repeat(20)),
            (Language::Redextape, "f(if ".repeat(20)),
            (Language::C, "if (a ? ".repeat(20)),
            (Language::Ml, "(let a = [".repeat(20)),
        ] {
            let got = after(language, &before);
            assert!(got.len() <= MAX_ENDINGS, "{} after {before:?}", got.len());
            assert_eq!(got.last(), Some(&closed(language, &before)));
        }
    }

    /// A closer that closes nothing, and a word that ends no construct, search no more than they pop. If each searched
    /// all that is open, the work would grow with the square of the text.
    #[test]
    fn what_is_open_is_found_in_one_pass() {
        let many = 100_000;
        let unmatched = format!("{}{}", "{".repeat(many), ")".repeat(many));
        assert_eq!(closed(Language::Ml, &unmatched), "}".repeat(many));
        let unmatched = format!("let f = ({}{}", "if ".repeat(many), "in ".repeat(many));
        assert_eq!(closed(Language::Ml, &unmatched), ")");
    }
}
