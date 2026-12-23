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

fn print_with(m: &Machine, result: &Ty, comments: &[AnchoredComment<TmAnchor>]) -> (String, Classified) {
    let mut p = Printer {
        machine: m,
        names: m.tapes.iter().map(TapeRole::name).collect(),
        comments: CommentWriter::new(comments),
        out: String::new(),
        spans: Vec::new(),
    };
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
    /// Each tape's name, by index.
    names: Vec<String>,
    comments: CommentWriter<'a, TmAnchor>,
    out: String,
    spans: Classified,
}

impl Printer<'_> {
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
        let mut joint = "if";
        for &(t, pat) in &rule.tests {
            self.word(joint, C::Keyword);
            joint = "and";
            self.tape(t);
            self.out.push(' ');
            match pat {
                Pat::Blank => {
                    self.word("==", C::Operator);
                    self.word("_", C::TapeSymbol);
                }
                Pat::Mark => {
                    self.word("==", C::Operator);
                    self.word("#", C::TapeSymbol);
                }
                Pat::Number => {
                    self.word("is", C::Keyword);
                    self.word("number", C::Keyword);
                }
            }
        }
        if let Some(guard) = &rule.guard {
            self.word(joint, C::Keyword);
            self.expr(guard);
            self.out.push(' ');
        }
        self.word("->", C::Punct);
        for (t, write) in &rule.writes {
            self.tape(*t);
            self.out.push(' ');
            self.word(":=", C::Operator);
            match write {
                Write::Blank => self.put("_", C::TapeSymbol),
                Write::Value(e) => self.expr(e),
            }
            self.word(",", C::Punct);
        }
        for &(t, m) in &rule.moves {
            self.word("move", C::Keyword);
            self.tape(t);
            self.out.push(' ');
            let way = match m {
                Move::L => "L",
                Move::R => "R",
                Move::S => "S",
            };
            self.put(way, C::Move);
            self.word(",", C::Punct);
        }
        self.word("goto", C::Keyword);
        self.state_name(rule.next);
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
        match self.names.get(t) {
            Some(name) => push_span(&mut self.out, &mut self.spans, name, C::Register),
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
