//! The printer of a symbolic machine's text, whose format is the module doc of `tm/symbolic/syntax.rs`.

use crate::analysis::{Classified, TokenClass as C, push_span};
use crate::tm::comments::{AnchoredComment, CommentWriter, TmAnchor, TmDirective};
use crate::tm::header::{MachineKind, write_directive, write_result};
use crate::tm::symbolic::machine::{Expr, Machine, Pat, Rule, State, TapeRole, Write};
use crate::tm::symbolic::syntax::{ARITHMETIC, SYMBOLIC_HEADER_VERSION, SymbolicDocument, spelling};
use crate::tm::{Move, StateId, reg_str};
use crate::ty::Ty;

/// `m`'s text, with `result` as the type of its answer.
#[must_use]
pub fn print_symbolic(m: &Machine, result: &Ty) -> String {
    print_symbolic_mapped(m, result).0
}

/// `print_symbolic`, with a class per span of the text.
#[must_use]
pub fn print_symbolic_mapped(m: &Machine, result: &Ty) -> (String, Classified) {
    print_with(m, result, &[])
}

/// `d`'s text with its comments in place, or `None` for a document with an error, which has no machine.
#[must_use]
pub fn print_symbolic_doc(d: &SymbolicDocument) -> Option<String> {
    Some(print_with(d.machine.as_ref()?, d.result.as_ref()?, &d.comments).0)
}

/// One rule as text, for a reader that shows it apart from its machine's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleText {
    /// The rule's line in the file, without its indent.
    pub text: String,
    /// The condition if it has one, then each write, then each move. The `goto` is left out, for a reader that
    /// draws where the rule goes.
    pub parts: Vec<String>,
}

/// `rule`, one of `m`'s, as text.
#[must_use]
pub fn rule_text(m: &Machine, rule: &Rule) -> RuleText {
    let printed = |print: &dyn Fn(&mut Printer)| {
        let mut p = Printer::new(m, &[]);
        print(&mut p);
        p.out
    };
    let condition = Some(printed(&|p| p.condition(rule))).filter(|text| !text.is_empty());
    let writes = rule.writes.iter().map(|(t, write)| printed(&|p| p.write(*t, write)));
    let moves = rule.moves.iter().map(|&(t, way)| printed(&|p| p.head_move(t, way)));
    RuleText { text: printed(&|p| p.rule(rule)), parts: condition.into_iter().chain(writes).chain(moves).collect() }
}

fn print_with(m: &Machine, result: &Ty, comments: &[AnchoredComment<TmAnchor>]) -> (String, Classified) {
    let mut p = Printer::new(m, comments);
    p.header(result);
    p.out.push('\n');
    for (id, state) in (0..).zip(&m.states) {
        p.state(id, state);
    }
    p.above(TmAnchor::Eof, "");
    (p.out, p.spans)
}

struct Printer<'a> {
    machine: &'a Machine,
    comments: CommentWriter<'a, TmAnchor>,
    out: String,
    spans: Classified,
}

impl<'a> Printer<'a> {
    fn new(machine: &'a Machine, comments: &'a [AnchoredComment<TmAnchor>]) -> Self {
        Printer { machine, comments: CommentWriter::new(comments), out: String::new(), spans: Vec::new() }
    }

    fn put(&mut self, text: &str, class: C) {
        push_span(&mut self.out, &mut self.spans, text, class);
    }

    /// `text` and the space after it.
    fn word(&mut self, text: &str, class: C) {
        self.put(text, class);
        self.out.push(' ');
    }

    /// The own-line comments above `anchor`'s line.
    fn above(&mut self, anchor: TmAnchor, indent: &str) {
        self.comments.own_line(&mut self.out, &mut self.spans, anchor, indent);
    }

    /// The trailing comment of `anchor`'s line, and the line's end.
    fn end(&mut self, anchor: TmAnchor) {
        self.comments.trailing(&mut self.out, &mut self.spans, anchor);
        self.out.push('\n');
    }

    /// The header, in `REQUIRED`'s order with the declarations right after the `result` that needs them.
    fn header(&mut self, result: &Ty) {
        let version = SYMBOLIC_HEADER_VERSION.to_string();
        let reg_tapes = self.machine.reg_tapes().to_string();
        for (key, value, class, anchor) in [
            ("version", version.as_str(), C::Nat, TmDirective::Version),
            ("encoding", MachineKind::Symbolic.name(), C::Ident, TmDirective::Encoding),
            ("reg-tapes", reg_tapes.as_str(), C::Nat, TmDirective::RegTapes),
            ("arithmetic", ARITHMETIC, C::Ident, TmDirective::Arithmetic),
        ] {
            write_directive(&mut self.out, &mut self.spans, &self.comments, key, value, class, anchor);
        }
        write_result(&mut self.out, &mut self.spans, &self.comments, result);
        self.above(TmAnchor::Tapes, "");
        self.put("tapes", C::Keyword);
        for (t, role) in self.machine.tapes.iter().enumerate() {
            self.out.push(' ');
            self.tape(t);
            if let TapeRole::Shared(regs) = role {
                self.put("(", C::Punct);
                for (k, r) in regs.iter().enumerate() {
                    if k > 0 {
                        self.out.push(' ');
                    }
                    self.put(&reg_str(*r), C::Register);
                }
                self.put(")", C::Punct);
            }
        }
        self.end(TmAnchor::Tapes);
        self.above(TmAnchor::Start, "");
        self.word("start", C::Keyword);
        self.state_name(self.machine.start);
        self.end(TmAnchor::Start);
    }

    fn state(&mut self, id: StateId, state: &State) {
        self.above(TmAnchor::State(id), "");
        self.word("state", C::Keyword);
        self.put(&state.name, C::Label);
        self.put(":", C::Punct);
        if state.accept {
            self.out.push(' ');
            self.put("accept", C::Keyword);
        }
        self.end(TmAnchor::State(id));
        for (index, rule) in state.rules.iter().enumerate() {
            let anchor = TmAnchor::Rule { state: id, index };
            self.above(anchor, "  ");
            self.out.push_str("  ");
            self.rule(rule);
            self.end(anchor);
        }
    }

    fn rule(&mut self, rule: &Rule) {
        if !rule.tests.is_empty() || rule.guard.is_some() {
            self.condition(rule);
            self.out.push(' ');
        }
        self.word("->", C::Punct);
        for (t, write) in &rule.writes {
            self.write(*t, write);
            self.word(",", C::Punct);
        }
        for &(t, way) in &rule.moves {
            self.head_move(t, way);
            self.word(",", C::Punct);
        }
        self.word("goto", C::Keyword);
        self.state_name(rule.next);
    }

    /// Each test, then the guard, joined into one condition. Nothing for a rule that has neither.
    fn condition(&mut self, rule: &Rule) {
        for (i, &(t, pat)) in rule.tests.iter().enumerate() {
            self.joint(i == 0);
            self.tape(t);
            self.out.push(' ');
            match pat {
                Pat::Blank => {
                    self.word("==", C::Operator);
                    self.put("_", C::TapeSymbol);
                }
                Pat::Mark => {
                    self.word("==", C::Operator);
                    self.put("#", C::TapeSymbol);
                }
                Pat::Number => {
                    self.word("is", C::Keyword);
                    self.put("number", C::Keyword);
                }
            }
        }
        if let Some(guard) = &rule.guard {
            self.joint(rule.tests.is_empty());
            self.expr(guard);
        }
    }

    fn joint(&mut self, first: bool) {
        if first {
            self.word("if", C::Keyword);
        } else {
            self.out.push(' ');
            self.word("and", C::Keyword);
        }
    }

    fn write(&mut self, t: usize, write: &Write) {
        self.tape(t);
        self.out.push(' ');
        self.word(":=", C::Operator);
        match write {
            Write::Blank => self.put("_", C::TapeSymbol),
            Write::Value(e) => self.expr(e),
        }
    }

    fn head_move(&mut self, t: usize, way: Move) {
        self.word("move", C::Keyword);
        self.tape(t);
        self.out.push(' ');
        let way = match way {
            Move::L => "L",
            Move::R => "R",
            Move::S => "S",
        };
        self.put(way, C::Move);
    }

    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Lit(n) => self.put(&n.to_string(), C::Nat),
            Expr::IntLit(i) => self.put(&i.to_string(), C::Nat),
            Expr::At(t) => self.tape(*t),
            Expr::Bin(op, a, b) => {
                self.operand(a);
                self.out.push(' ');
                self.word(spelling(*op), C::Operator);
                self.operand(b);
            }
            Expr::NatToInt(e) => {
                self.put("n2i", C::Keyword);
                self.enclosed(e);
            }
            Expr::IntToNat(e) => {
                self.put("i2n", C::Keyword);
                self.enclosed(e);
            }
        }
    }

    /// `e` as an operand, where an operation takes parentheses because no operator has precedence.
    fn operand(&mut self, e: &Expr) {
        match e {
            Expr::Bin(..) => self.enclosed(e),
            Expr::Lit(_) | Expr::IntLit(_) | Expr::At(_) | Expr::NatToInt(_) | Expr::IntToNat(_) => self.expr(e),
        }
    }

    fn enclosed(&mut self, e: &Expr) {
        self.put("(", C::Punct);
        self.expr(e);
        self.put(")", C::Punct);
    }

    /// Tape `t`'s name, or a stand-in, so that printing is total over a machine `validate` refuses.
    fn tape(&mut self, t: usize) {
        match self.machine.tapes.get(t) {
            Some(role) => self.put(&role.name(), C::Register),
            None => self.put(&format!("<tape {t}>"), C::Register),
        }
    }

    /// The name of a state another line names, with a stand-in for the reason `tape` has one.
    fn state_name(&mut self, id: StateId) {
        match self.machine.states.get(id as usize) {
            Some(state) => self.put(&state.name, C::StateName),
            None => self.put(&format!("<state {id}>"), C::StateName),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;
    use crate::tm::RxmForm;
    use crate::tm::symbolic::every_form;
    use crate::tm::test_fixtures::symbolic_machine;

    const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");

    #[test]
    fn a_rule_alone_reads_as_its_line_in_the_file() {
        let mut checked = 0;
        for entry in std::fs::read_dir(EXAMPLES).expect(EXAMPLES) {
            let path = entry.expect("an entry").path();
            let name = path.display();
            let language = path.extension().and_then(|e| Language::from_extension(e.to_str()?));
            let language = language.unwrap_or_else(|| panic!("{name} is in no language"));
            let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (m, ty) = symbolic_machine(language, &src, RxmForm::AsBuilt);
            let file = print_symbolic(&m, &ty);
            let mut lines = file.lines().filter_map(|l| l.strip_prefix("  "));
            for rule in m.states.iter().flat_map(|s| &s.rules) {
                assert_eq!(Some(rule_text(&m, rule).text.as_str()), lines.next(), "{name}");
                checked += 1;
            }
            assert_eq!(lines.next(), None, "{name} has a line no rule gave");
        }
        assert!(checked > 0, "no example has a rule");
    }

    #[test]
    fn a_rules_parts_are_its_condition_then_what_it_does() {
        let src = std::fs::read_to_string(format!("{EXAMPLES}/sum-to.rxt")).expect("sum-to.rxt");
        let (m, _) = symbolic_machine(Language::Redextape, &src, RxmForm::AsBuilt);
        let parts = |state: &str, rule: usize| {
            let state = m.states.iter().find(|s| s.name == state).expect(state);
            rule_text(&m, &state.rules[rule]).parts
        };
        assert_eq!(parts("ret", 1), ["if stack is number", "r12 := stack", "stack := _", "move stack L"]);
        assert_eq!(parts("pc0", 0), [] as [&str; 0]);

        // Tests and a guard together are one condition.
        let m = every_form();
        let parts = rule_text(&m, &m.states[0].rules[0]).parts;
        let condition = "if stack is number and box == # and ((rr - r0) + 1) > 0";
        assert_eq!(parts, [condition, "r0 := stack", "stack := _", "move stack L", "move heap R"]);
    }
}
