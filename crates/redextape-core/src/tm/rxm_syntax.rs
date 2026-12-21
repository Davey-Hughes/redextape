//! The rxm text form's reader. `rxm.rs` writes this form; this module reads it back.
//!
//! **The parser dispatches on a table, and the table is checked against the printer.** `instr_parts`
//! decides how an instruction is written; `MNEMONICS` decides how one is read. They are separate
//! because they run in opposite directions — 41 mnemonics fold back into 20 `Instr` variants, since
//! `Instr::Bin` prints as one of twenty-two — and `table_agrees_with_the_printer` is what stops them
//! drifting: it derives each mnemonic's operand shape from the printer's own output and compares.
//!
//! Iterative over a flat line grammar, no recursion, never panics — the shape `parse_tm_nav` established
//! for the TM text form, and for the same reasons.

use crate::core::BinOp;
use std::collections::HashSet;

use crate::nav::{DefKind, NameIndex, Role};
use crate::tm::comments::{self, AnchoredComment, RxmAnchor};
use crate::tm::rxm::{Instr, OperandKind, Program, Reg, RxmHeader, label_name_representable};
use crate::{Diagnostic, Span};

use super::syntax::trimmed_at;

/// The positional operand kinds of one mnemonic. `RI` is `li rd, #n`; `RSi` is `ili rd, #v`; `RL` is `jz r, label`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Nullary,
    R,
    RR,
    #[allow(clippy::upper_case_acronyms)]
    RRR,
    RI,
    RSi,
    RL,
    L,
    /// `fail "text"`: one string literal.
    S,
}

impl Shape {
    /// The operand kinds this shape expects, in order. The parser reads it left to right and the
    /// differential compares it against what the printer emitted.
    fn kinds(self) -> &'static [OperandKind] {
        use OperandKind::{Imm, Label, Reg, SignedImm, Str};
        match self {
            Shape::Nullary => &[],
            Shape::R => &[Reg],
            Shape::RR => &[Reg, Reg],
            Shape::RRR => &[Reg, Reg, Reg],
            Shape::RI => &[Reg, Imm],
            Shape::RSi => &[Reg, SignedImm],
            Shape::RL => &[Reg, Label],
            Shape::L => &[Label],
            Shape::S => &[Str],
        }
    }
}

/// Every mnemonic the printer can emit, with the operand shape that follows it. 41 entries against
/// 20 `Instr` variants: the twenty-two below marked `Bin` all build `Instr::Bin` with a different `BinOp`.
const MNEMONICS: &[(&str, Shape)] = &[
    ("li", Shape::RI),
    ("ili", Shape::RSi),
    ("n2i", Shape::RR),
    ("i2n", Shape::RR),
    ("mov", Shape::RR),
    ("add", Shape::RRR),    // Bin
    ("sub", Shape::RRR),    // Bin
    ("mul", Shape::RRR),    // Bin
    ("cmpeq", Shape::RRR),  // Bin
    ("cmpne", Shape::RRR),  // Bin
    ("cmplt", Shape::RRR),  // Bin
    ("cmple", Shape::RRR),  // Bin
    ("cmpgt", Shape::RRR),  // Bin
    ("cmpge", Shape::RRR),  // Bin
    ("iadd", Shape::RRR),   // Bin
    ("isub", Shape::RRR),   // Bin
    ("imul", Shape::RRR),   // Bin
    ("idiv", Shape::RRR),   // Bin
    ("imod", Shape::RRR),   // Bin
    ("icmpeq", Shape::RRR), // Bin
    ("icmpne", Shape::RRR), // Bin
    ("icmplt", Shape::RRR), // Bin
    ("icmple", Shape::RRR), // Bin
    ("icmpgt", Shape::RRR), // Bin
    ("icmpge", Shape::RRR), // Bin
    ("jz", Shape::RL),
    ("jmp", Shape::L),
    ("call", Shape::L),
    ("ret", Shape::Nullary),
    ("halt", Shape::Nullary),
    ("nil", Shape::R),
    ("cons", Shape::RRR),
    ("head", Shape::RR),
    ("tail", Shape::RR),
    ("isempty", Shape::RR),
    ("box", Shape::RR),
    ("box_get", Shape::RR),
    ("box_set", Shape::RR),
    ("div", Shape::RRR), // Bin
    ("mod", Shape::RRR), // Bin
    ("fail", Shape::S),
];

/// The shape `mnemonic` takes, or `None` if nothing prints it.
pub(super) fn shape_of(mnemonic: &str) -> Option<Shape> {
    MNEMONICS.iter().find(|(m, _)| *m == mnemonic).map(|(_, s)| *s)
}

/// One mnemonic's hover text.
#[derive(Clone, Copy, Debug)]
pub struct MnemonicDoc {
    pub mnemonic: &'static str,
    pub summary: &'static str,
    /// One role name per operand, in order. The COUNT is checked against `Shape`; the names are
    /// this table's, because `Shape` knows kinds and not roles.
    pub operands: &'static [&'static str],
}

/// What each of the 41 spellings does.
///
/// **41 ROWS AGAINST 20 `Instr` VARIANTS, AND THE TWENTY-TWO ARE WHY THIS IS AUTHORED.** `Instr::Bin`
/// prints as one of twenty-two and carries one doc comment — `rd <- ra op rb` — for all of them, so the
/// arithmetic and comparison spellings cannot be transcribed from it. Held to `MNEMONICS` by
/// `every_mnemonic_has_a_doc_row_and_every_row_a_mnemonic`, and to `Shape` by its sibling.
pub(super) const MNEMONIC_DOCS: &[MnemonicDoc] = &[
    MnemonicDoc {
        mnemonic: "li",
        summary: "Loads an immediate into a register.",
        operands: &["destination", "immediate"],
    },
    MnemonicDoc {
        mnemonic: "ili",
        summary: "Loads a signed immediate into a register.",
        operands: &["destination", "immediate"],
    },
    MnemonicDoc {
        mnemonic: "n2i",
        summary: "Converts a Nat to an Int, faulting on overflow.",
        operands: &["destination", "source"],
    },
    MnemonicDoc {
        mnemonic: "i2n",
        summary: "Converts an Int to a Nat, faulting when negative.",
        operands: &["destination", "source"],
    },
    MnemonicDoc { mnemonic: "mov", summary: "Copies one register into another.", operands: &["destination", "source"] },
    MnemonicDoc {
        mnemonic: "add",
        summary: "Adds two registers, yielding a Nat.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "sub",
        summary: "Subtracts the right register from the left, yielding a Nat.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "mul",
        summary: "Multiplies two registers, yielding a Nat.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmpeq",
        summary: "Sets the destination to 1 when the two registers are equal, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmpne",
        summary: "Sets the destination to 1 when the two registers differ, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmplt",
        summary: "Sets the destination to 1 when the left register is less than the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmple",
        summary: "Sets the destination to 1 when the left register is at most the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmpgt",
        summary: "Sets the destination to 1 when the left register is greater than the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "cmpge",
        summary: "Sets the destination to 1 when the left register is at least the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "jz",
        summary: "Jumps to the label when the register is zero.",
        operands: &["tested register", "label"],
    },
    MnemonicDoc { mnemonic: "jmp", summary: "Jumps to the label unconditionally.", operands: &["label"] },
    MnemonicDoc {
        mnemonic: "call",
        summary: "Calls the subroutine at the label, saving the local frame; the result returns in the result register.",
        operands: &["label"],
    },
    MnemonicDoc { mnemonic: "ret", summary: "Returns to the caller, restoring its local frame.", operands: &[] },
    MnemonicDoc {
        mnemonic: "halt",
        summary: "Stops the program; the top-level result is in the result register.",
        operands: &[],
    },
    MnemonicDoc { mnemonic: "nil", summary: "Loads the null list pointer.", operands: &["destination"] },
    MnemonicDoc {
        mnemonic: "cons",
        summary: "Allocates a heap cell from a head and a tail, yielding its pointer.",
        operands: &["destination", "head", "tail"],
    },
    MnemonicDoc {
        mnemonic: "head",
        summary: "Reads a list cell's head. Faults when the list is nil.",
        operands: &["destination", "list"],
    },
    MnemonicDoc {
        mnemonic: "tail",
        summary: "Reads a list cell's tail. Faults when the list is nil.",
        operands: &["destination", "list"],
    },
    MnemonicDoc {
        mnemonic: "isempty",
        summary: "Sets the destination to 1 when the list is nil, else 0.",
        operands: &["destination", "list"],
    },
    MnemonicDoc {
        mnemonic: "box",
        summary: "Allocates a fresh mutable box holding the value, yielding its 1-based pointer.",
        operands: &["destination", "value"],
    },
    MnemonicDoc {
        mnemonic: "box_get",
        summary: "Reads a box. Faults when the pointer is null or dangling.",
        operands: &["destination", "box"],
    },
    MnemonicDoc {
        mnemonic: "box_set",
        summary: "Overwrites a box in place. Faults when the pointer is null or dangling.",
        operands: &["box", "value"],
    },
    MnemonicDoc {
        mnemonic: "div",
        summary: "Divides the left register by the right, truncating, yielding a Nat. Faults when the right is 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "mod",
        summary: "The remainder of the left register divided by the right, a Nat. Faults when the right is 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "fail",
        summary: "Stops the program with a fault that says the text.",
        operands: &["message"],
    },
    MnemonicDoc {
        mnemonic: "iadd",
        summary: "Adds two signed registers, faulting on overflow.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "isub",
        summary: "Subtracts the right signed register from the left, faulting on overflow.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "imul",
        summary: "Multiplies two signed registers, faulting on overflow.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "idiv",
        summary: "Divides the left signed register by the right, truncating toward zero; faults on zero or overflow.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "imod",
        summary: "The signed remainder of the left register divided by the right; faults on zero or overflow.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmpeq",
        summary: "Sets the destination to 1 when the two signed registers are equal, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmpne",
        summary: "Sets the destination to 1 when the two signed registers differ, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmplt",
        summary: "Sets the destination to 1 when the left signed register is less than the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmple",
        summary: "Sets the destination to 1 when the left signed register is at most the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmpgt",
        summary: "Sets the destination to 1 when the left signed register is greater than the right, else 0.",
        operands: &["destination", "left", "right"],
    },
    MnemonicDoc {
        mnemonic: "icmpge",
        summary: "Sets the destination to 1 when the left signed register is at least the right, else 0.",
        operands: &["destination", "left", "right"],
    },
];

/// The mnemonic on the line containing `offset`, with its doc row.
///
/// Line-oriented for `rule_at`'s reason: `Program` carries no spans, so there is nothing to resolve
/// a position against, and re-reading the line keeps the answer alive on a file that does not parse.
///
/// **NO `offset >= span.start` GUARD, AND THAT IS ACCEPTED, NOT AN OVERSIGHT.** A cursor sitting in
/// an instruction line's leading whitespace still answers that instruction — there is nothing else
/// on the line it could mean, and `rule_at` is generous the same way over a whole TM rule line.
#[must_use]
pub fn instr_at(src: &str, offset: usize) -> Option<(Span, &'static MnemonicDoc)> {
    let mut start = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let end = start + raw_line.len();
        if offset < end || end == src.len() {
            let content = raw_line.trim_end_matches(['\r', '\n']);
            // `split_trailing(..).0`, NOT `content_before_comment` — the latter is `.trim()`ed, so
            // feeding it to `trimmed_at` makes the pad structurally zero and reports every indented
            // mnemonic one line's worth of leading whitespace too early. `trimmed_at`'s own doc
            // warns of the same mistake at the TM `start`/`state` sites.
            let content = split_comment(content).0;
            let (trimmed, pad) = trimmed_at(content);
            // A label line is `name:` and carries no mnemonic; the label row answers it instead.
            let word = trimmed.split(|c: char| c.is_whitespace() || c == ',').next().unwrap_or("");
            let doc = MNEMONIC_DOCS.iter().find(|d| d.mnemonic == word)?;
            let span = Span { start: start + pad, end: start + pad + word.len() };
            return (offset <= span.end).then_some((span, doc));
        }
        start = end;
    }
    None
}

/// `comments::split_trailing`, but a `fail` line's `;` inside its quoted message is text.
///
/// **ONLY A `fail` LINE READS A QUOTE AS OPENING A STRING.** `.tm` shares `split_trailing`, and a `"`
/// is a legal TM symbol and state name, so the shared splitter stays as it is; in `.rxm` a label name
/// may hold a `"` too (`label_name_representable` refuses only whitespace, `:` and `,`). A line whose
/// first word is `fail` is the one place a quote means a string, and no file written before `fail`
/// existed has one, so every such file splits exactly as it did. Inside the string a backslash
/// escapes the next character, as `escape::scan` reads it; an unclosed string runs to the line's end,
/// and the reader then reports it unterminated.
fn split_comment(content: &str) -> (&str, Option<&str>) {
    if content.split_whitespace().next() != Some("fail") {
        return comments::split_trailing(content);
    }
    content
        .split_once(outside_string(';', true))
        .map_or((content, None), |(code, comment)| (code, Some(comment.trim())))
}

/// Match a separator while scanning left to right. Quote handling is off for shapes whose operand
/// may be a label: a quote in a label is its own character.
fn outside_string(separator: char, quoted: bool) -> impl FnMut(char) -> bool {
    let mut in_string = false;
    let mut escaped = false;
    move |c| {
        if !quoted {
            return c == separator;
        }
        if escaped {
            escaped = false;
        } else if in_string && c == '\\' {
            escaped = true;
        } else if c == '"' {
            in_string = !in_string;
        } else {
            return !in_string && c == separator;
        }
        false
    }
}

/// One string literal operand, read through `escape::scan`: the whole operand must be the literal.
fn parse_str(text: &str) -> Result<String, String> {
    if !text.starts_with('"') {
        return Err(format!("`{text}` is not a string literal (expected `\"text\"`)"));
    }
    let scanned = crate::escape::scan(text, 0);
    if let Some(d) = scanned.diags.first() {
        return Err(d.message.clone());
    }
    if scanned.end != text.len() {
        return Err(format!("unexpected `{}` after the string literal", &text[scanned.end..]));
    }
    Ok(scanned.chars.into_iter().map(|(c, _)| c).collect())
}

/// The inverse of `bin_mnemonic`. `None` for a mnemonic that is not one of the twenty-two.
///
/// Spelled out rather than derived: this is the one fold in the form where a wrong answer is a
/// program that runs and answers incorrectly rather than one that fails to parse, so the twenty-two
/// pairs are written where a reader can check them against `bin_mnemonic` side by side, and
/// `bin_op_for_inverts_bin_mnemonic` proves it for every variant.
pub(super) fn bin_op_for(mnemonic: &str) -> Option<BinOp> {
    Some(match mnemonic {
        "add" => BinOp::Add,
        "sub" => BinOp::Sub,
        "mul" => BinOp::Mul,
        "cmpeq" => BinOp::Eq,
        "cmpne" => BinOp::Ne,
        "cmplt" => BinOp::Lt,
        "cmple" => BinOp::Le,
        "cmpgt" => BinOp::Gt,
        "cmpge" => BinOp::Ge,
        "div" => BinOp::Div,
        "mod" => BinOp::Mod,
        "iadd" => BinOp::IAdd,
        "isub" => BinOp::ISub,
        "imul" => BinOp::IMul,
        "idiv" => BinOp::IDiv,
        "imod" => BinOp::IMod,
        "icmpeq" => BinOp::IEq,
        "icmpne" => BinOp::INe,
        "icmplt" => BinOp::ILt,
        "icmple" => BinOp::ILe,
        "icmpgt" => BinOp::IGt,
        "icmpge" => BinOp::IGe,
        _ => return None,
    })
}

/// An `.rxm` file as authored: the program it describes, its optional header, and the comments that
/// belong to neither. `TmDocument`'s shape over rxm's line grammar, for the reasons stated there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RxmDocument {
    /// `None` exactly when `diagnostics` is non-empty, matching `parse_rxm`'s tuple.
    pub program: Option<Program>,
    pub header: Option<RxmHeader>,
    /// Recovered only from lines that parsed, for the reason `TmDocument::comments` states.
    pub comments: Vec<AnchoredComment<RxmAnchor>>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parse the rxm text form.
///
/// `parse_rxm_nav`'s document half, for the reason `parse_tm_full` states.
///
/// **REFERENCES ELSEWHERE TO THIS FUNCTION DIAGNOSING OR CAPPING SOMETHING MEAN THE LOOP IN
/// `parse_rxm_nav`.** This function is one line, a call to `parse_rxm_nav`, so a reader following
/// such a pointer should continue there rather than conclude the check is unenforced.
#[must_use]
pub fn parse_rxm_full(src: &str) -> RxmDocument {
    parse_rxm_nav(src).0
}

/// Parse the rxm text form, returning the header and a navigation index too.
/// Iterative over a flat line grammar, no recursion, never panics.
///
/// A `None` program means at least one diagnostic; an empty source is an empty program and no
/// diagnostics, since a program with no instructions is well-formed and the printer emits one. A
/// `None` header means the file carried none, which is NOT an error — the header is optional (see
/// `RxmHeader`'s doc).
///
/// **This reader is deliberately more permissive than the printer is precise.** `r007` reads as
/// `Reg::Loc(7)` and would print back as `r7`, so it is not a fixed point of print-then-parse. That
/// costs nothing: the round-trip property this form guarantees is over text the PRINTER produced
/// (design §3.4, P1), and rejecting a leading zero would buy a stricter grammar no writer needs.
#[must_use]
#[allow(clippy::too_many_lines, reason = "one branch per kind of line: label, `result`, declaration, instruction")]
pub fn parse_rxm_nav(src: &str) -> (RxmDocument, NameIndex) {
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut code: Vec<Instr> = Vec::new();
    let mut labels: Vec<(String, usize)> = Vec::new();
    let mut header: Option<RxmHeader> = None;
    // Each type declaration that parsed, in the order written, with its line: checked against `result` and each
    // other once the whole header has been read, since a declaration may come before the `result` that needs it.
    let mut decls: Vec<(String, crate::ty::TyDef, Span)> = Vec::new();
    // The `result` line, where a refusal of the type it names points.
    let mut result_span = Span { start: 0, end: 0 };
    let mut comments: Vec<AnchoredComment<RxmAnchor>> = Vec::new();
    // Own-line comments seen but not yet attached: they belong to the NEXT line that parses, which
    // has not been read. Drained at each anchor and, if any survive, at end of input.
    let mut pending: Vec<String> = Vec::new();
    let mut nav = NameIndex::default();

    // Attach everything waiting to `anchor`, then the line's own trailing comment. Called only from
    // a branch that has decided the line parses — a line that errors leaves `pending` intact for the
    // next line that does, and contributes no trailing comment of its own.
    let attach = |comments: &mut Vec<AnchoredComment<RxmAnchor>>,
                  pending: &mut Vec<String>,
                  anchor: RxmAnchor,
                  comment: Option<&str>| {
        for text in pending.drain(..) {
            comments.push(AnchoredComment { text, anchor, own_line: true });
        }
        if let Some(body) = comment {
            comments.push(AnchoredComment { text: body.to_string(), anchor, own_line: false });
        }
    };

    let mut offset = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let line_start = offset;
        offset += raw_line.len();
        let content = raw_line.trim_end_matches(['\r', '\n']);
        let span = Span { start: line_start, end: line_start + content.len() };
        // How far the line's content sits from the line's own start. Every name span below is
        // measured from here; computed once because both the label branch and the instruction
        // branch need it, and two copies is one more than can be kept in agreement by reading.
        let indent = content.len() - content.trim_start().len();

        // Outside a quoted string, a `;` always starts a comment in this grammar, so no legal mnemonic or
        // label name can contain one — that is what makes splitting here safe, not any check that runs
        // later. Inside a `fail`'s quoted message a `;` is text, and `split_comment` skips the quotes. The
        // cost: a hand-written `weird;name:` reads as the label `weird`, silently, with no diagnostic.
        let (before, comment) = split_comment(content);
        let text = before.trim();
        if text.is_empty() {
            if let Some(body) = comment {
                pending.push(body.to_string());
            }
            continue;
        }

        // The label check runs first: a line ending in `:` is a label declaration full stop, so it
        // must win over the `result` directive dispatch below. Without this order, a label named
        // `result` written with a space before its colon (`result :`, legal here exactly as `foo :`
        // is) would be swallowed by the directive check instead of read as the label it is.
        if let Some(name) = text.strip_suffix(':') {
            let name = name.trim_end();
            if name.is_empty() {
                diags.push(Diagnostic::error(span, "expected a label name before `:`"));
            } else {
                labels.push((name.to_string(), code.len()));
                attach(&mut comments, &mut pending, RxmAnchor::Label(labels.len() - 1), comment);
                // `name` is already fully trimmed — `text` is `before.trim()` and this strips a
                // `:` then `trim_end`s — so this pad is structurally ZERO and `indent` carries the
                // whole offset. Called for the name rather than the pad. Spelled out because at the
                // `.tm` sites this shape is WRONG, the difference being that they add a keyword
                // length this site does not have; `trimmed_at`'s doc warns that a trimmed argument
                // makes its second return meaningless.
                let (name_text, pad) = trimmed_at(name);
                let at = line_start + indent + pad;
                nav.push_definition(name_text, Span::new(at, at + name_text.len()), DefKind::Label, None);
            }
            continue;
        }

        if let Some(rest) = text.strip_prefix("result") {
            // `result` is a directive only when a separator follows. Without this, a label named
            // `resultset` would be read as a malformed directive rather than the label it is. A line
            // ending in `:` never reaches here — the label check above already claimed it.
            if rest.starts_with(char::is_whitespace) || rest.is_empty() {
                if !code.is_empty() || !labels.is_empty() {
                    diags.push(Diagnostic::error(
                        span,
                        "`result` must precede the first instruction or label (header directives come first)",
                    ));
                } else if header.is_some() {
                    diags.push(Diagnostic::error(span, "duplicate `result` directive"));
                } else {
                    let ty_text = rest.trim();
                    if let Some(t) = crate::ty::parse_ty(ty_text) {
                        header = Some(RxmHeader { result: t });
                        result_span = span;
                        attach(&mut comments, &mut pending, RxmAnchor::Result, comment);
                    } else {
                        diags.push(Diagnostic::error(span, crate::ty::result_refusal(ty_text)));
                    }
                }
                continue;
            }
        }

        // A type declaration the `result` reaches: `enum Name<T> { ... }` or `struct Name<T> { ... }`, a header line
        // like `result` itself, so it too must come before the first instruction or label.
        if let Some((keyword, rest)) = text.split_once(char::is_whitespace)
            && matches!(keyword, "enum" | "struct")
        {
            match decl_line(keyword, rest, code.is_empty() && labels.is_empty()) {
                Ok((name, def)) => {
                    decls.push((name, def, span));
                    attach(&mut comments, &mut pending, RxmAnchor::Decl(decls.len() - 1), comment);
                }
                Err(message) => diags.push(Diagnostic::error(span, message)),
            }
            continue;
        }

        match parse_instr_at(text) {
            Ok((instr, label)) => {
                if let Some((name, rel)) = label {
                    // `text` is `before.trim()` and `before` starts where `content` does, so
                    // `text` begins exactly `indent` bytes into the line — there is no further
                    // leading pad to add. Adding the difference between the indent-stripped
                    // line and `text` would measure what was removed from the END (a trailing
                    // comment), and so push the span INTO the comment: `jmp f ; go back` would
                    // report the `k` of `back`.
                    let at = line_start + indent + rel;
                    nav.push_reference(name, Span::new(at, at + name.len()));
                }
                code.push(instr);
                attach(&mut comments, &mut pending, RxmAnchor::Instr(code.len() - 1), comment);
            }
            Err(message) => diags.push(Diagnostic::error(span, message)),
        }
    }

    for text in pending.drain(..) {
        comments.push(AnchoredComment { text, anchor: RxmAnchor::Eof, own_line: true });
    }

    // The declarations are checked against `result` and each other once the whole header is in, even when there are
    // none, since only then is a name `result` uses known to be undefined.
    let header = finish_header(header, decls, result_span, &mut comments, &mut diags);

    nav.link();

    // Unlike `pending` above — where each branch decides for itself whether to drain it — whether
    // `comments` survives at all is decided in exactly one place: this check. Any diagnostic, from
    // any line, empties it regardless of which branch produced it or how much had already been
    // attached; no branch above needs to undo its own `attach` call when a later line goes on to
    // fail. `a_file_with_an_error_recovers_no_comments` is the test for this.
    if diags.is_empty() {
        (RxmDocument { program: Some(Program { code, labels }), header, comments, diagnostics: diags }, nav)
    } else {
        (RxmDocument { program: None, header: None, comments: Vec::new(), diagnostics: diags }, nav)
    }
}

/// A declaration line's name and definition, or why it is refused: a line after the first instruction or label is,
/// whatever it says, as a `result` there is.
fn decl_line(keyword: &str, rest: &str, in_header: bool) -> Result<(String, crate::ty::TyDef), String> {
    if !in_header {
        return Err(
            "a type declaration must precede the first instruction or label (header directives come first)".into()
        );
    }
    crate::ty::parse_def(keyword, rest.trim())
}

/// A header's `result` with its declarations, each written with its line, checked as `ty::with_decls` checks them,
/// or `None` with the refusal pushed onto `diags`. The printer writes declarations in name order, so a comment on the
/// `k`th one written moves to that declaration's place in name order.
fn finish_header(
    header: Option<RxmHeader>,
    decls: Vec<(String, crate::ty::TyDef, Span)>,
    result_span: Span,
    comments: &mut [AnchoredComment<RxmAnchor>],
    diags: &mut Vec<Diagnostic>,
) -> Option<RxmHeader> {
    let Some(h) = header else {
        if let Some(&(_, _, first)) = decls.first() {
            diags.push(Diagnostic::error(first, "a type declaration needs a `result` directive"));
        }
        return None;
    };
    let order = crate::ty::decl_order(decls.iter().map(|(name, _, _)| name.as_str()));
    for c in comments.iter_mut() {
        if let RxmAnchor::Decl(k) = &mut c.anchor
            && let Some(&sorted) = order.get(*k)
        {
            *k = sorted;
        }
    }
    let spans: Vec<Span> = decls.iter().map(|(_, _, span)| *span).collect();
    let decls = decls.into_iter().map(|(name, def, _)| (name, def)).collect();
    match crate::ty::with_decls(h.result, decls) {
        Ok(result) => Some(RxmHeader { result }),
        Err((msg, at)) => {
            diags.push(Diagnostic::error(at.and_then(|i| spans.get(i).copied()).unwrap_or(result_span), msg));
            None
        }
    }
}

/// Parse the rxm text form, dropping any header.
///
/// A thin wrapper over `parse_rxm_full` rather than a second parser: it must skip directives — a file carrying one
/// would otherwise hit the unknown-mnemonic path and be rejected — and delegating removes the failure mode where two
/// parsers drift.
#[must_use]
pub fn parse_rxm(src: &str) -> (Option<Program>, Vec<Diagnostic>) {
    let d = parse_rxm_full(src);
    (d.program, d.diagnostics)
}

/// The labels a file names wrongly, as errors at the names: a jump or call to a label nothing defines, a
/// label defined again, and a label name the printer cannot write back.
///
/// **THE PARSER ACCEPTS ALL THREE AND `Program::validate` REFUSES ALL THREE: THIS IS THE SAME CHECK, WITH
/// SPANS.** `parse_rxm_nav` reads `jmp nowhere` with no diagnostic, resolves a duplicate label to its first
/// definition, and reads `jmp\ttarget:` as a label with a tab in its name — a line is read alone, and a
/// name is known wrong only once the whole file has been. `validate` refuses each as a string with no
/// position, and `redextape run` refuses the file it rejects; an editor needs the position, and the index
/// has it for every label and every label operand. So a file that parses and has nothing here is one
/// `validate` passes, but for a register at or over `MAX_REGISTERS`: it has no name to point at, and the
/// cursor faults on it at step 0. `validate`'s last check, a label past the end of the code, cannot come
/// from text. `label_diagnostics_are_validate_with_spans` holds the two to each other.
///
/// **SEPARATE FROM THE PARSE, NOT MORE OF ITS DIAGNOSTICS.** `parse_rxm_full`'s diagnostics are exactly the
/// reasons it has no program, and none of these takes the program away: `redextape fmt` still formats such
/// a file, and navigation still answers in it. The language server reports both, and `redextape run` refuses
/// a file with either.
#[must_use]
pub fn rxm_label_diagnostics(nav: &NameIndex) -> Vec<Diagnostic> {
    let mut defined: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for o in (0..).map_while(|i| nav.get(i)) {
        match o.role {
            Role::Definition { .. } => {
                if !label_name_representable(&o.name) {
                    out.push(Diagnostic::error(o.span, "a label name cannot contain whitespace, `:` or `,`"));
                }
                if !defined.insert(o.name.as_str()) {
                    out.push(Diagnostic::error(
                        o.span,
                        format!("label `{}` is already defined, and every jump to it reaches the first", o.name),
                    ));
                }
            }
            Role::Reference { def: None } => {
                out.push(Diagnostic::error(o.span, format!("undefined label `{}`", o.name)));
            }
            Role::Reference { def: Some(_) } => {}
        }
    }
    out
}

/// One instruction line, already stripped of indentation and comments.
///
/// `parse_instr_at`'s instruction half, the shape `parse_rxm` and `parse_tm_full` already use for the
/// same reason: one reader, two entry points, and no way for them to disagree.
///
/// `#[cfg(test)]`: production calls `parse_instr_at` directly (it needs the offset), so this
/// wrapper's only caller is the test suite below, which exercises the plain `Result` without
/// carrying `label_at` through every assertion.
#[cfg(test)]
fn parse_instr(text: &str) -> Result<Instr, String> {
    parse_instr_at(text).map(|(i, _)| i)
}

/// One parsed instruction, plus its label operand — the name as written and where it begins,
/// relative to the start of the instruction text — for the three mnemonics that carry one.
type InstrWithLabel<'a> = (Instr, Option<(&'a str, usize)>);

/// `parse_instr`, plus where the `Label` operand begins relative to the start of `text` — `None`
/// for the thirty-eight mnemonics that take no label.
///
/// **THE OFFSET IS RECORDED AS THE OPERANDS ARE SPLIT**, which is the discipline `print_tm_inner`
/// already states for its own spans: an offset is exact by construction and nothing re-scans the
/// text. Which operand is the label comes from `Shape::kinds()`, the one table that says so — a
/// list of label-taking mnemonics here would be a second copy of `MNEMONICS` with no gate able to
/// hold the two in agreement.
fn parse_instr_at(text: &str) -> Result<InstrWithLabel<'_>, String> {
    let (mnemonic, rest_raw) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let shape = shape_of(mnemonic).ok_or_else(|| format!("unknown mnemonic `{mnemonic}`"))?;
    let kinds = shape.kinds();

    // Where `rest` begins in `text`: past the mnemonic and its delimiter, then past the leading
    // whitespace `trim` removes. Derived from LENGTHS rather than from the delimiter's width, so a
    // multi-byte whitespace character cannot shift it.
    let rest_start = (text.len() - rest_raw.len()) + (rest_raw.len() - rest_raw.trim_start().len());
    let rest = rest_raw.trim();

    // Each operand's text AND where it begins in `text`. Bounded to `kinds.len() + 1`: one operand
    // past what any shape accepts is what lets the arity check below tell "too many" from "too few".
    let mut operands: Vec<(&str, usize)> = Vec::new();
    if !rest.is_empty() {
        let mut cursor = rest_start;
        let quoted = kinds.contains(&OperandKind::Str);
        for piece in rest.split(outside_string(',', quoted)).take(kinds.len() + 1) {
            operands.push((piece.trim(), cursor + (piece.len() - piece.trim_start().len())));
            cursor += piece.len() + 1; // `+ 1` for the comma `split` consumed
        }
    }

    if operands.len() != kinds.len() {
        return Err(format!("`{mnemonic}` takes {} operand(s), found {}", kinds.len(), operands.len()));
    }

    // Read positionally: the shape decides what each operand IS, so a label spelled like a register
    // is a label. This is the reading half of the rule `Operand`'s doc states for the printer.
    //
    // SAFETY INVARIANT (not enforced by the type system): these closures index `operands[i]`
    // directly. That is in bounds only because the arity check above guarantees
    // `operands.len() == kinds.len()`, PLUS a hand-maintained correspondence between each
    // `MNEMONICS` row's `Shape` and the indices the match arm below actually reads — nothing stops a
    // row's `Shape` from naming fewer operands than its match arm reads, and nothing stops the
    // reverse either. The guarantee that every match arm's indices stay within its row's arity is a
    // TEST RESULT, not a construction: `table_agrees_with_the_printer` pins each row's `Shape` to
    // what the printer actually emits, and `every_table_mnemonic_builds_an_instruction` calls every
    // row's match arm with exactly that many operands and asserts it does not panic. Keep both green
    // when adding or reshaping a row.
    let reg = |i: usize| -> Result<Reg, String> {
        parse_reg(operands[i].0).ok_or_else(|| format!("`{}` is not a register", operands[i].0))
    };
    let imm = |i: usize| -> Result<u64, String> {
        parse_imm(operands[i].0).ok_or_else(|| format!("`{}` is not an immediate (expected `#n`)", operands[i].0))
    };
    let signed_imm = |i: usize| -> Result<i64, String> {
        parse_signed_imm(operands[i].0)
            .ok_or_else(|| format!("`{}` is not a signed immediate (expected `#v`)", operands[i].0))
    };
    let label = |i: usize| -> Result<String, String> {
        let l = operands[i].0;
        if l.is_empty() { Err(format!("`{mnemonic}` expects a label")) } else { Ok(l.to_string()) }
    };

    // This sits AFTER the arity check, which is what makes `operands[k]` in bounds — the same
    // invariant the three closures above rely on, and the one the SAFETY INVARIANT comment above
    // them documents. **THE TEXT AND THE OFFSET COME FROM ONE LOOKUP, WHICH IS WHAT MAKES THEM
    // UNABLE TO DISAGREE.** Two lookups — `Shape::kinds()` for the offset here and a hand-written
    // match over `Instr` variants for the name at the call site — would be the second copy of
    // `MNEMONICS` this function's own doc refuses, written in variants rather than strings. Add a
    // fourth label-taking mnemonic with a new `Instr` variant and the offset would be right while
    // the name lookup returns `None`, dropping the reference with no diagnostic, no panic and no
    // compile error. `operands[k]` holds both halves on one line; taking both leaves no
    // disagreement to document.
    let label_at = kinds.iter().position(|k| matches!(k, OperandKind::Label)).map(|k| operands[k]);

    if let Some(op) = bin_op_for(mnemonic) {
        return Ok((Instr::Bin(op, reg(0)?, reg(1)?, reg(2)?), label_at));
    }

    let instr = match mnemonic {
        "li" => Ok(Instr::Li(reg(0)?, imm(1)?)),
        "ili" => Ok(Instr::LiInt(reg(0)?, signed_imm(1)?)),
        "n2i" => Ok(Instr::NatToInt(reg(0)?, reg(1)?)),
        "i2n" => Ok(Instr::IntToNat(reg(0)?, reg(1)?)),
        "mov" => Ok(Instr::Mov(reg(0)?, reg(1)?)),
        "jz" => Ok(Instr::Jz(reg(0)?, label(1)?)),
        "jmp" => Ok(Instr::Jmp(label(0)?)),
        "call" => Ok(Instr::Call(label(0)?)),
        "ret" => Ok(Instr::Ret),
        "halt" => Ok(Instr::Halt),
        "nil" => Ok(Instr::Nil(reg(0)?)),
        "cons" => Ok(Instr::Cons(reg(0)?, reg(1)?, reg(2)?)),
        "head" => Ok(Instr::Head(reg(0)?, reg(1)?)),
        "tail" => Ok(Instr::Tail(reg(0)?, reg(1)?)),
        "isempty" => Ok(Instr::IsEmpty(reg(0)?, reg(1)?)),
        "box" => Ok(Instr::Box(reg(0)?, reg(1)?)),
        "box_get" => Ok(Instr::BoxGet(reg(0)?, reg(1)?)),
        "box_set" => Ok(Instr::BoxSet(reg(0)?, reg(1)?)),
        "fail" => Ok(Instr::Fail(parse_str(operands[0].0)?)),
        // Unreachable in practice: `shape_of` succeeded above, so `mnemonic` is one of the 41 and
        // every one is handled here or by `bin_op_for`. Returning an error rather than
        // `unreachable!()` keeps the no-panic rule mechanical, and
        // `every_table_mnemonic_builds_an_instruction` is what proves the arm is dead.
        _ => Err(format!("`{mnemonic}` has a table row but no reader")),
    }?;
    Ok((instr, label_at))
}

/// `r{n}` / `a{n}` / `rr`, the three spellings `reg_str` produces.
fn parse_reg(text: &str) -> Option<Reg> {
    // `rr` first: `strip_prefix('r')` would otherwise leave `"r"`, which is not a number.
    if text == "rr" {
        return Some(Reg::Rr);
    }
    if let Some(n) = text.strip_prefix('r') {
        return n.parse().ok().map(Reg::Loc);
    }
    if let Some(n) = text.strip_prefix('a') {
        return n.parse().ok().map(Reg::Arg);
    }
    None
}

/// `#{n}`, the one spelling `operand_str` produces for an immediate.
fn parse_imm(text: &str) -> Option<u64> {
    text.strip_prefix('#')?.parse().ok()
}

/// `#{v}`, the one spelling `operand_str` produces for a signed immediate.
fn parse_signed_imm(text: &str) -> Option<i64> {
    text.strip_prefix('#')?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::rxm::{Instr, Operand, Reg, instr_parts};
    use crate::ty::Ty;

    /// One instance of all 20 `Instr` variants, with all twenty-two `BinOp`s for `Bin`. The differential
    /// below is only as complete as this list, so it is written variant by variant rather than
    /// generated.
    fn every_instr() -> Vec<Instr> {
        let ops = [
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
            BinOp::Div,
            BinOp::Mod,
            BinOp::IAdd,
            BinOp::ISub,
            BinOp::IMul,
            BinOp::IDiv,
            BinOp::IMod,
            BinOp::IEq,
            BinOp::INe,
            BinOp::ILt,
            BinOp::ILe,
            BinOp::IGt,
            BinOp::IGe,
        ];
        let mut v = vec![
            Instr::Li(Reg::Loc(0), 7),
            Instr::LiInt(Reg::Loc(0), -7),
            Instr::Mov(Reg::Loc(1), Reg::Arg(0)),
            Instr::NatToInt(Reg::Loc(1), Reg::Loc(0)),
            Instr::IntToNat(Reg::Loc(1), Reg::Loc(0)),
            Instr::Jz(Reg::Rr, "skip0".to_string()),
            Instr::Jmp("endif1".to_string()),
            Instr::Call("f.2".to_string()),
            Instr::Ret,
            Instr::Halt,
            Instr::Nil(Reg::Loc(2)),
            Instr::Cons(Reg::Loc(3), Reg::Loc(1), Reg::Loc(2)),
            Instr::Head(Reg::Loc(4), Reg::Loc(3)),
            Instr::Tail(Reg::Loc(5), Reg::Loc(3)),
            Instr::IsEmpty(Reg::Loc(6), Reg::Loc(3)),
            Instr::Box(Reg::Loc(7), Reg::Loc(0)),
            Instr::BoxGet(Reg::Loc(8), Reg::Loc(7)),
            Instr::BoxSet(Reg::Loc(7), Reg::Loc(0)),
            Instr::Fail("a, b; \"c\"".to_string()),
        ];
        v.extend(ops.into_iter().map(|op| Instr::Bin(op, Reg::Loc(9), Reg::Loc(0), Reg::Loc(1))));
        v
    }

    /// THE DIFFERENTIAL. For every variant, the shape the table claims for its mnemonic must equal
    /// the operand kinds the printer actually emits. This is what makes the table a description of
    /// the printer rather than a second opinion about it.
    #[test]
    fn table_agrees_with_the_printer() {
        for instr in every_instr() {
            let (mnemonic, operands) = instr_parts(&instr);
            let shape = shape_of(mnemonic).unwrap_or_else(|| panic!("printer emits `{mnemonic}`, table has no row"));
            let printed: Vec<OperandKind> = operands.iter().map(Operand::kind).collect();
            assert_eq!(shape.kinds(), printed.as_slice(), "shape mismatch for `{mnemonic}`");
        }
    }

    /// `print_instr` is `print_rxm_mapped`'s line for the same instruction, indentation aside, for every variant —
    /// what lets the TM view's listing stand in for the listing itself.
    #[test]
    fn print_instr_is_the_line_print_rxm_mapped_writes() {
        let prog = crate::tm::rxm::Program { code: every_instr(), labels: Vec::new() };
        let printed = crate::tm::rxm::print_rxm_mapped(&prog).0;
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(lines.len(), prog.code.len(), "one line per instruction and no label lines");
        for (instr, line) in prog.code.iter().zip(lines) {
            assert_eq!(format!("    {}", crate::tm::rxm::print_instr(instr)), line);
        }
    }

    #[test]
    fn the_table_has_one_row_per_mnemonic_and_no_duplicates() {
        let mut names: Vec<&str> = MNEMONICS.iter().map(|(m, _)| *m).collect();
        let before = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), before, "duplicate mnemonic in MNEMONICS");
        assert_eq!(before, 41, "41 mnemonics fold into 20 Instr variants");
    }

    /// The twenty-two-to-one fold, in the direction that matters: a `cmpge` read as `Gt` is a program that
    /// runs and answers wrongly rather than one that fails to parse (design §9 risk 1).
    #[test]
    fn bin_op_for_inverts_bin_mnemonic() {
        for op in [
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
            BinOp::Div,
            BinOp::Mod,
            BinOp::IAdd,
            BinOp::ISub,
            BinOp::IMul,
            BinOp::IDiv,
            BinOp::IMod,
            BinOp::IEq,
            BinOp::INe,
            BinOp::ILt,
            BinOp::ILe,
            BinOp::IGt,
            BinOp::IGe,
        ] {
            // Bind the instruction: `instr_parts` returns operands borrowed from it, so passing a
            // temporary would not outlive the call.
            let instr = Instr::Bin(op, Reg::Rr, Reg::Rr, Reg::Rr);
            let (m, _) = instr_parts(&instr);
            assert_eq!(bin_op_for(m), Some(op), "`{m}` must read back as the op that printed it");
        }
    }

    #[test]
    fn a_mnemonic_nothing_prints_has_no_row() {
        assert!(shape_of("frobnicate").is_none());
        assert!(bin_op_for("mov").is_none());
    }

    #[test]
    fn an_empty_source_is_an_empty_program() {
        let (prog, ds) = parse_rxm("");
        assert!(ds.is_empty(), "no diagnostics: {ds:?}");
        let prog = prog.expect("empty source parses");
        assert!(prog.code.is_empty());
        assert!(prog.labels.is_empty());
    }

    #[test]
    fn labels_bind_to_the_index_they_precede() {
        // No instructions yet, so every label lands at index 0 — including the two that share it.
        let (prog, ds) = parse_rxm("f:\ng:\n");
        assert!(ds.is_empty(), "no diagnostics: {ds:?}");
        let prog = prog.expect("labels parse");
        assert_eq!(prog.labels, vec![("f".to_string(), 0), ("g".to_string(), 0)]);
    }

    #[test]
    fn blank_lines_and_semicolon_comments_are_skipped() {
        let src = "; leading comment\n\nf:   ; trailing comment\n\n";
        let (prog, ds) = parse_rxm(src);
        assert!(ds.is_empty(), "no diagnostics: {ds:?}");
        assert_eq!(prog.expect("parses").labels, vec![("f".to_string(), 0)]);
    }

    /// The span must cover the offending line, not the whole file — this is the property that makes
    /// a diagnostic clickable, and it is checked by arithmetic on the source rather than by eye.
    #[test]
    fn an_unrecognized_line_is_a_spanned_error() {
        let src = "f:\nnot an instruction\n";
        let (prog, ds) = parse_rxm(src);
        assert!(prog.is_none(), "a file with an error yields no program");
        assert_eq!(ds.len(), 1, "one diagnostic: {ds:?}");
        let line_start = src.find("not").expect("fixture contains the line");
        assert_eq!(ds[0].span, Span { start: line_start, end: line_start + "not an instruction".len() });
    }

    /// `content` is built with `trim_end_matches`, so a `\r\n` source must not leave the `\r` inside
    /// the span — the same arithmetic check as `an_unrecognized_line_is_a_spanned_error`, on a CRLF
    /// fixture, pinning that the span covers the logical line and not one byte past it.
    #[test]
    fn a_crlf_line_span_excludes_the_line_terminator() {
        let src = "f:\r\nnot an instruction\r\n";
        let (prog, ds) = parse_rxm(src);
        assert!(prog.is_none(), "a file with an error yields no program");
        assert_eq!(ds.len(), 1, "one diagnostic: {ds:?}");
        let line_start = src.find("not").expect("fixture contains the line");
        assert_eq!(ds[0].span, Span { start: line_start, end: line_start + "not an instruction".len() });
    }

    #[test]
    fn a_colon_with_no_name_is_an_error() {
        let (prog, ds) = parse_rxm(":\n");
        assert!(prog.is_none());
        assert_eq!(ds.len(), 1, "one diagnostic: {ds:?}");
        assert!(ds[0].message.contains("label"), "the message names what is missing: {}", ds[0].message);
    }

    #[test]
    fn every_register_spelling_reads_back() {
        assert_eq!(parse_reg("r0"), Some(Reg::Loc(0)));
        assert_eq!(parse_reg("r42"), Some(Reg::Loc(42)));
        assert_eq!(parse_reg("a3"), Some(Reg::Arg(3)));
        assert_eq!(parse_reg("rr"), Some(Reg::Rr));
        // `rr` must be tested before the `r` prefix, or it reads as `Loc` of an unparseable "r".
        assert_eq!(parse_reg("r"), None);
        assert_eq!(parse_reg("x1"), None);
        assert_eq!(parse_reg(""), None);
    }

    #[test]
    fn an_instruction_of_every_shape_reads_back() {
        let cases = [
            ("li\tr0, #7", Instr::Li(Reg::Loc(0), 7)),
            ("ili\tr0, #-3", Instr::LiInt(Reg::Loc(0), -3)),
            ("n2i\tr1, a0", Instr::NatToInt(Reg::Loc(1), Reg::Arg(0))),
            ("i2n\tr1, a0", Instr::IntToNat(Reg::Loc(1), Reg::Arg(0))),
            ("mov\tr1, a0", Instr::Mov(Reg::Loc(1), Reg::Arg(0))),
            ("add\trr, r0, r1", Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1))),
            ("iadd\trr, r0, r1", Instr::Bin(BinOp::IAdd, Reg::Rr, Reg::Loc(0), Reg::Loc(1))),
            ("cmpge\tr2, r0, r1", Instr::Bin(BinOp::Ge, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1))),
            ("icmpge\tr2, r0, r1", Instr::Bin(BinOp::IGe, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1))),
            ("jz\tr0, skip0", Instr::Jz(Reg::Loc(0), "skip0".to_string())),
            ("jmp\tendif1", Instr::Jmp("endif1".to_string())),
            ("call\tf.2", Instr::Call("f.2".to_string())),
            ("ret", Instr::Ret),
            ("halt", Instr::Halt),
            ("nil\tr3", Instr::Nil(Reg::Loc(3))),
            ("box\tr6, r7", Instr::Box(Reg::Loc(6), Reg::Loc(7))),
            ("box_get\tr8, r9", Instr::BoxGet(Reg::Loc(8), Reg::Loc(9))),
            ("box_set\tr4, r5", Instr::BoxSet(Reg::Loc(4), Reg::Loc(5))),
        ];
        for (text, want) in cases {
            assert_eq!(parse_instr(text), Ok(want.clone()), "reading `{text}`");
        }
    }

    /// A label operand is whatever sits in a label position, so a label spelled like a register is
    /// read as a label — the property `Operand`'s own doc says the printer relies on.
    #[test]
    fn a_label_named_like_a_register_is_still_a_label() {
        assert_eq!(parse_instr("jmp\tr0"), Ok(Instr::Jmp("r0".to_string())));
        assert_eq!(parse_instr("jz\trr, rr"), Ok(Instr::Jz(Reg::Rr, "rr".to_string())));
    }

    #[test]
    fn the_wrong_operand_count_is_an_error_naming_the_mnemonic() {
        let e = parse_instr("mov\tr0").expect_err("mov takes two operands");
        assert!(e.contains("mov"), "the message names the mnemonic: {e}");
        let e = parse_instr("ret\tr0").expect_err("ret takes none");
        assert!(e.contains("ret"), "the message names the mnemonic: {e}");
    }

    /// `jz` is `Shape::RL`, arity 2. `"r0,"` splits on `,` into `["r0", ""]` — length 2, so the arity
    /// check does not trip, and the empty second operand reaches the label closure's `is_empty()` arm
    /// instead. That branch is reachable; this pins the exact error it produces.
    #[test]
    fn a_trailing_comma_with_no_label_reaches_the_empty_label_error() {
        let e = parse_instr("jz\tr0,").expect_err("the label operand is empty, not present");
        assert_eq!(e, "`jz` expects a label");
    }

    /// `.take(kinds.len() + 1)` bounds the allocation, not the diagnostic: a list with exactly one
    /// operand too many is still within the bound, so the reported count is the true one. A wildly
    /// over-long list (the pathological case the bound exists for) is still rejected as "too many",
    /// just with a capped count rather than a true one, which is the trade this bound makes.
    #[test]
    fn an_over_long_operand_list_is_bounded_and_still_reports_too_many() {
        // `ret` is `Shape::Nullary` — arity 0 — so one operand is already one too many.
        let e = parse_instr("ret\tr0").expect_err("ret takes no operands");
        assert_eq!(e, "`ret` takes 0 operand(s), found 1");

        // Far longer than any shape ever accepts: still an arity error, not an allocation proportional
        // to the input, and not a silent truncation to a shorter instruction.
        let long = format!("mov\t{}", vec!["r0"; 10_000].join(", "));
        let e = parse_instr(&long).expect_err("mov takes two operands, not ten thousand");
        assert_eq!(e, "`mov` takes 2 operand(s), found 3");

        let long = format!("fail\t\"a, b\"{}", ",".repeat(10_000));
        let e = parse_instr(&long).expect_err("only the comma inside the message is literal");
        assert_eq!(e, "`fail` takes 1 operand(s), found 2");
    }

    #[test]
    fn an_unknown_mnemonic_is_an_error_naming_it() {
        let e = parse_instr("frob\tr0").expect_err("no such mnemonic");
        assert!(e.contains("frob"), "the message names the mnemonic: {e}");
    }

    #[test]
    fn a_malformed_operand_is_an_error_naming_the_operand() {
        let e = parse_instr("li\tr0, 7").expect_err("an immediate needs its `#`");
        assert!(e.contains('7'), "the message names the operand: {e}");
        let e = parse_instr("mov\tr0, x9").expect_err("x9 is not a register");
        assert!(e.contains("x9"), "the message names the operand: {e}");
    }

    /// The printer writes `\t` before the first operand and `, ` between the rest. The reader accepts
    /// any run of whitespace, so a hand-written file need not reproduce the tab.
    #[test]
    fn spacing_around_operands_is_free() {
        let want = Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1));
        assert_eq!(parse_instr("add rr,r0,r1"), Ok(want.clone()));
        assert_eq!(parse_instr("add   rr ,  r0 , r1"), Ok(want));
    }

    #[test]
    fn instructions_and_labels_interleave_in_source_order() {
        let (prog, ds) = parse_rxm("f:\n    li\tr0, #1\ng:\n    halt\n");
        assert!(ds.is_empty(), "no diagnostics: {ds:?}");
        let prog = prog.expect("parses");
        assert_eq!(prog.code, vec![Instr::Li(Reg::Loc(0), 1), Instr::Halt]);
        assert_eq!(prog.labels, vec![("f".to_string(), 0), ("g".to_string(), 1)]);
    }

    /// Every mnemonic in the table builds an instruction, so `parse_instr`'s final arm is
    /// unreachable. Written as a test rather than an `unreachable!()` because the no-panic rule is
    /// mechanical: the arm exists, and this is what says it can never fire.
    #[test]
    fn every_table_mnemonic_builds_an_instruction() {
        for (mnemonic, shape) in MNEMONICS {
            let operands = match shape {
                Shape::Nullary => String::new(),
                Shape::R => "\tr0".to_string(),
                Shape::RR => "\tr0, r1".to_string(),
                Shape::RRR => "\tr0, r1, r2".to_string(),
                Shape::RI => "\tr0, #1".to_string(),
                Shape::RSi => "\tr0, #-1".to_string(),
                Shape::RL => "\tr0, lbl".to_string(),
                Shape::L => "\tlbl".to_string(),
                Shape::S => "\t\"boom\"".to_string(),
            };
            let line = format!("{mnemonic}{operands}");
            assert!(parse_instr(&line).is_ok(), "`{line}` must build an instruction");
        }
    }

    #[test]
    fn signed_immediate_roundtrips_extremes_and_rejects_out_of_range() {
        for (text, value) in [
            ("ili r0, #-9223372036854775808", i64::MIN),
            ("ili r0, #9223372036854775807", i64::MAX),
            ("ili r0, #-1", -1),
            ("ili r0, #0", 0),
        ] {
            let expected = Program { code: vec![Instr::LiInt(Reg::Loc(0), value)], labels: Vec::new() };
            let (parsed, ds) = parse_rxm(text);
            assert!(ds.is_empty(), "{text}: {ds:?}");
            assert_eq!(parsed.as_ref(), Some(&expected), "{text}");
            let printed = crate::tm::rxm::print_rxm_mapped(&expected).0;
            let (round_tripped, ds) = parse_rxm(&printed);
            assert!(ds.is_empty(), "{printed}: {ds:?}");
            assert_eq!(round_tripped.as_ref(), Some(&expected), "roundtrip for {value}");
        }
        for bad in ["ili r0, #9223372036854775808", "ili r0, #-9223372036854775809"] {
            let (parsed, ds) = parse_rxm(bad);
            assert!(parsed.is_none(), "`{bad}` must fail to parse");
            assert!(!ds.is_empty(), "`{bad}` must produce a diagnostic");
            assert!(parse_instr(bad).is_err(), "`{bad}` must fail parse_instr");
        }
    }

    #[test]
    fn a_headered_file_yields_both_halves() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full("result Nat\n\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(header, Some(RxmHeader { result: Ty::Nat }));
        assert_eq!(prog.expect("parses").code, vec![Instr::Halt]);
    }

    /// Optionality property: a header-less file is NOT an error, it simply has no header.
    #[test]
    fn a_header_less_file_is_not_an_error() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full("    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(header, None);
        assert_eq!(prog.expect("parses").code, vec![Instr::Halt]);
    }

    /// `parse_rxm` must read a headered file rather than choking on the directive.
    #[test]
    fn parse_rxm_drops_a_header_instead_of_rejecting_it() {
        let (prog, ds) = parse_rxm("result List<Nat>\n\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(prog.expect("parses").code, vec![Instr::Halt]);
    }

    #[test]
    fn a_result_that_names_no_type_is_rejected_where_it_is_written() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full("result Fun<>\n\n    halt\n");
        assert!(prog.is_none());
        assert_eq!(header, None);
        assert_eq!(ds.len(), 1, "{ds:?}");
        let said = &ds[0].message;
        assert!(
            said.contains("(T, ...) -> T") && said.contains("Name<T, ...>") && said.contains("64 deep"),
            "the message says what is admissible: {said}"
        );
        // A name no declaration defines reads as a type, and is refused at the `result` line once the header is in.
        let src = "result Fun\n\n    halt\n";
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full(src);
        assert!(prog.is_none());
        assert_eq!(header, None);
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].message, "unknown type `Fun` in `result`");
        assert_eq!(&src[ds[0].span.start..ds[0].span.end], "result Fun");
    }

    #[test]
    fn declarations_after_the_result_read_in_any_order_and_print_in_name_order() {
        let written = "result (Option<Tree<Nat>>, P<Bool>)\n\
enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }  ; the tree\n\
; the record\n\
struct P<T> { x: Nat, y: (T) -> Option<T> }\n\
enum Option<T> { None, Some(T) }\n\n    halt\n";
        let doc = parse_rxm_full(written);
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let want = crate::ty::declared(
            "(Option<Tree<Nat>>, P<Bool>)",
            &[
                "enum Option<T> { None, Some(T) }",
                "struct P<T> { x: Nat, y: (T) -> Option<T> }",
                "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }",
            ],
        );
        assert_eq!(doc.header, Some(RxmHeader { result: want }));
        let printed = crate::tm::print_rxm_doc(&doc).expect("prints");
        assert_eq!(
            printed,
            "result (Option<Tree<Nat>>, P<Bool>)\n\
enum Option<T> { None, Some(T) }\n\
; the record\n\
struct P<T> { x: Nat, y: (T) -> Option<T> }\n\
enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }  ; the tree\n\n    halt\n",
            "each comment stays with its declaration"
        );
        let again = parse_rxm_full(&printed);
        assert_eq!((again.header, again.diagnostics), (doc.header, vec![]));
    }

    #[test]
    fn a_declaration_a_header_cannot_carry_is_refused_on_its_line() {
        for (src, said, line) in [
            (
                "result Tree\nenum Tree { A }\nenum Tree { B }\n\n    halt\n",
                "the type `Tree` is declared twice",
                "enum Tree { B }",
            ),
            ("result Tree\nenum Tree { A(Foo) }\n\n    halt\n", "unknown type `Foo`", "enum Tree { A(Foo) }"),
            (
                "result Tree\nenum Tree<T> { A(T) }\n\n    halt\n",
                "`Tree` takes 1 type argument, found 0 in `result`",
                "result Tree",
            ),
            (
                "result Nat\nenum Foo { F }\n\n    halt\n",
                "the type `Foo` is declared but `result` does not reach it",
                "enum Foo { F }",
            ),
            (
                "result Nat\nenum List { F }\n\n    halt\n",
                "`List` is a built-in type and cannot be declared",
                "enum List { F }",
            ),
            ("enum Foo { F }\n\n    halt\n", "a type declaration needs a `result` directive", "enum Foo { F }"),
        ] {
            let doc = parse_rxm_full(src);
            assert_eq!(doc.header, None, "{src}");
            assert_eq!(doc.diagnostics.len(), 1, "{src}: {:?}", doc.diagnostics);
            assert_eq!(doc.diagnostics[0].message, said, "{src}");
            let at = doc.diagnostics[0].span;
            assert_eq!(&src[at.start..at.end], line, "{src}");
        }
        let doc = parse_rxm_full("result Nat\n    halt\nenum Foo { F }\n");
        assert!(
            doc.diagnostics.iter().any(|d| d.message.contains("must precede the first instruction")),
            "{:?}",
            doc.diagnostics
        );
    }

    #[test]
    fn a_function_result_is_a_header() {
        let doc = parse_rxm_full("result List<(Nat, Bool) -> Nat>\n\n    halt\n");
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let fun = Ty::Fun(vec![Ty::Nat, Ty::Bool], Box::new(Ty::Nat));
        assert_eq!(doc.header, Some(RxmHeader { result: Ty::List(Box::new(fun)) }));
    }

    #[test]
    fn a_duplicate_result_directive_is_an_error() {
        let ds = parse_rxm_full("result Nat\nresult Bool\n\n    halt\n").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("duplicate"), "{}", ds[0].message);
    }

    /// Mirrors `header_position` on the TM side: a directive after the body is rejected, so a file
    /// written today cannot be broken by a later, stricter reader.
    #[test]
    fn a_directive_after_the_first_instruction_is_rejected() {
        let ds = parse_rxm_full("    halt\nresult Nat\n").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("precede"), "{}", ds[0].message);
    }

    /// A label counts as body, not header — the same rule, checked on the other line kind.
    #[test]
    fn a_directive_after_the_first_label_is_rejected() {
        let ds = parse_rxm_full("f:\nresult Nat\n    halt\n").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("precede"), "{}", ds[0].message);
    }

    /// `result` is a directive only when a separator follows it — a label named `result:` or
    /// `resultset:` must still read as the label it is, not a malformed directive. This is the
    /// property the `strip_prefix("result")` + separator check in `parse_rxm_nav` exists for.
    #[test]
    fn a_label_named_result_or_resultset_is_not_read_as_a_directive() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } =
            parse_rxm_full("result:\nresultset:\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(header, None, "no directive was written, so there is no header");
        let prog = prog.expect("parses");
        assert_eq!(prog.code, vec![Instr::Halt]);
        assert_eq!(prog.labels, vec![("result".to_string(), 0), ("resultset".to_string(), 0)]);
    }

    /// A label named `result` with a space before its colon must read as the label `result`, not be
    /// swallowed by the `result` directive dispatch. Space-before-colon is legal for every other
    /// identifier (see `a_label_named_foo_with_a_space_before_the_colon_is_a_label`, the control
    /// case below) — `result :` is no different, and directive dispatch must not claim it just
    /// because the line starts with the word `result`.
    #[test]
    fn a_label_named_result_with_a_space_before_the_colon_is_a_label() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full("result :\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(header, None, "no directive was written, so there is no header");
        let prog = prog.expect("parses");
        assert_eq!(prog.code, vec![Instr::Halt]);
        assert_eq!(prog.labels, vec![("result".to_string(), 0)]);
    }

    /// The control proving the case above is specific to `result` and not just how labels work:
    /// `foo` is an ordinary identifier with no directive to compete with, and `foo :` reads as the
    /// label `foo`. If this ever stops passing, the handling of the `result` case went too far and
    /// broke label parsing generally, not just the `result` special case.
    #[test]
    fn a_label_named_foo_with_a_space_before_the_colon_is_a_label() {
        let (prog, ds) = parse_rxm("foo :\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        let prog = prog.expect("parses");
        assert_eq!(prog.code, vec![Instr::Halt]);
        assert_eq!(prog.labels, vec![("foo".to_string(), 0)]);
    }

    /// The `result :` handling must not overcorrect: `result Nat` does not end in `:`, so it is still
    /// read as a directive, not a label — the label check only claims lines that end in `:`.
    #[test]
    fn result_nat_with_no_trailing_colon_is_still_a_directive() {
        let RxmDocument { program: prog, header, diagnostics: ds, .. } = parse_rxm_full("result Nat\n\n    halt\n");
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(header, Some(RxmHeader { result: Ty::Nat }));
        let prog = prog.expect("parses");
        assert_eq!(prog.code, vec![Instr::Halt]);
        assert!(prog.labels.is_empty(), "`result Nat` is a directive, not a label: {:?}", prog.labels);
    }

    #[test]
    fn the_label_operand_offset_survives_every_spacing_the_grammar_allows() {
        // Tabs, several spaces, and no space after the comma are all legal here, and each moves
        // the operand. A fixture using only the printer's own tab layout would pass against
        // arithmetic that is wrong for every hand-written file. The expectation carries the
        // NAME as well as the offset, because the two come from one lookup and pinning only the
        // offset would leave the name unchecked.
        for (text, want) in [
            ("jmp\tf", Some(("f", 4))),
            ("jz\tr0, f", Some(("f", 7))),
            ("call\tlong_name", Some(("long_name", 5))),
            ("jmp   f", Some(("f", 6))),
            ("jz\tr0,f", Some(("f", 6))),
            ("jmp f", Some(("f", 4))),
            ("li\tr0, #1", None),
            ("ret", None),
            ("add\tr0, r1, r2", None),
        ] {
            let (_, at) = parse_instr_at(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
            assert_eq!(at, want, "{text:?}");
        }
    }

    /// Parses clean: `labels` is [("f", 0), ("g", 3)] and `code` is [Li(Loc(0), 1), Jz(Loc(0),
    /// "g"), Jmp("g"), Ret]. Note the TABs — that is what the printer emits and what the
    /// other fixtures in this file use.
    const NAV_RXM: &str = "result Nat\nf:\n\tli\tr0, #1\n\tjz\tr0, g\n\tjmp\tg\ng:\n\tret\n";

    #[test]
    fn rxm_navigation_records_labels_and_the_label_operand_of_any_instruction() {
        let (doc, nav) = parse_rxm_nav(NAV_RXM);
        assert!(doc.program.is_some(), "the fixture's premise: it parses");

        let defs: Vec<_> = nav.definitions().map(|o| (o.name.as_str(), &NAV_RXM[o.span.start..o.span.end])).collect();
        assert_eq!(defs, vec![("f", "f"), ("g", "g")]);

        // Resolve through `at` on the operand of `jz`, which is the SECOND operand — a
        // reference located by operand position 0 would find `r0` instead.
        let jz_g = NAV_RXM.find("r0, g").expect("fixture") + "r0, ".len();
        let (i, occ) = nav.at(jz_g).expect("a name at the jz operand");
        assert_eq!(&NAV_RXM[occ.span.start..occ.span.end], "g");
        let def = nav.definition_of(i).and_then(|d| nav.get(d)).expect("resolves");
        assert_eq!(&NAV_RXM[def.span.start..def.span.end], "g");
        assert_eq!(def.span.start, NAV_RXM.rfind("g:").expect("fixture"), "the LABEL, not an operand");
    }

    /// `parse_rxm_nav`'s only call to `push_definition` passes `None` for the extent, and this runs
    /// THAT call, unlike `nav.rs`'s `an_artifact_form_definition_has_no_extent`, which builds a
    /// `NameIndex` by hand and would not notice if this call site started passing `Some(..)`.
    #[test]
    fn rxm_navigation_definitions_carry_no_extent() {
        let (doc, nav) = parse_rxm_nav(NAV_RXM);
        assert!(doc.program.is_some(), "the fixture's premise: it parses");
        let defs: Vec<_> = nav.definitions().collect();
        assert_eq!(defs.len(), 2, "f and g, so this cannot pass over an empty index");
        for def in defs {
            assert_eq!(def.extent(), None, "{:?} at {:?}", def.name, def.span);
        }
    }

    #[test]
    fn a_register_operand_is_not_a_name() {
        // `jz r0, g` has a Reg then a Label. Recording both would make go-to-definition fire on
        // a register, and `Shape::kinds()` is what tells them apart — a mnemonic list could not.
        let (_, nav) = parse_rxm_nav(NAV_RXM);
        let r0 = NAV_RXM.find("r0, g").expect("fixture");
        assert_eq!(nav.at(r0), None, "r0 is a register, not a name");
    }

    #[test]
    fn a_dangling_jump_target_is_a_reference_that_resolves_to_nothing() {
        // This parses with `program: Some` and ZERO diagnostics. The parser never checks jump
        // targets, so to it this is a clean file carrying a reference to nothing — not an error.
        // `rxm_label_diagnostics` is where it becomes one.
        let src = "result Nat\nf:\n\tjmp\tnowhere\n\tret\n";
        let (doc, nav) = parse_rxm_nav(src);
        assert!(doc.program.is_some());
        assert_eq!(doc.diagnostics.len(), 0, "the premise: the parser does not check jump targets");
        let (i, _) = nav.at(src.find("nowhere").expect("fixture")).expect("still a reference");
        assert_eq!(nav.definition_of(i), None);
    }

    #[test]
    fn a_duplicate_label_is_listed_twice_and_the_first_one_is_linked() {
        // `labels` comes back [("f", 0), ("f", 0)] with ZERO diagnostics — unlike `.tm`, whose
        // parser diagnoses a duplicate state name; `rxm_label_diagnostics` marks this one. Both
        // must appear in an outline.
        let src = "result Nat\nf:\nf:\n\tjmp\tf\n\tret\n";
        let (doc, nav) = parse_rxm_nav(src);
        assert_eq!(doc.diagnostics.len(), 0, "the premise: the parser does not diagnose duplicates");
        assert_eq!(nav.definitions().count(), 2);
        let (i, _) = nav.at(src.rfind('f').expect("fixture")).expect("the jmp operand");
        assert_eq!(nav.definition_of(i), Some(0), "the FIRST `f:`");
    }

    /// Each label mistake, at the name that makes it: the text each diagnostic's span covers, and its message.
    /// Rows are one mistake each, plus a clean file and a register over the cap, which has no name to mark.
    #[test]
    fn a_label_mistake_is_marked_at_its_name() {
        let marks = |src: &str| {
            let (doc, nav) = parse_rxm_nav(src);
            assert!(doc.program.is_some(), "the premise: {src:?} parses");
            rxm_label_diagnostics(&nav)
                .into_iter()
                .map(|d| (src[d.span.start..d.span.end].to_string(), d.message))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            marks("result Nat\nf:\n\tjmp\tnowhere\n\tret\n"),
            [("nowhere".into(), "undefined label `nowhere`".into())]
        );
        assert_eq!(
            marks("f:\n\tjz\tr0, g\nf:\n\tjmp\tf\n\thalt\ng:\n\thalt\n"),
            [("f".into(), "label `f` is already defined, and every jump to it reaches the first".into())],
        );
        assert_eq!(
            marks("jmp\ttarget:\n\thalt\n"),
            [("jmp\ttarget".into(), "a label name cannot contain whitespace, `:` or `,`".into())],
        );
        assert_eq!(
            marks("x,y:\n\thalt\n"),
            [("x,y".into(), "a label name cannot contain whitespace, `:` or `,`".into())]
        );
        assert_eq!(marks(NAV_RXM), Vec::<(String, String)>::new(), "a clean file has nothing to mark");
        assert_eq!(marks("\tli\tr1000000, #0\n\thalt\n"), Vec::<(String, String)>::new(), "a register has no name");
        assert!(
            !parse_rxm_full("\tli\tr1000000, #0\n\thalt\n")
                .program
                .map(|p| p.validate())
                .unwrap_or_default()
                .is_empty()
        );
    }

    mod label_diagnostics_are_validate_with_spans {
        use proptest::prelude::*;

        use super::super::{parse_rxm_nav, rxm_label_diagnostics};

        /// Lines that each parse on their own, chosen so a file of them can make every mistake `validate` knows: a
        /// label defined twice, one that cannot be written back, a jump to nothing, and a register over the cap.
        const LINES: &[&str] = &[
            "f:",
            "g:",
            "a b:",
            "x,y:",
            "\tjmp\tf",
            "\tcall\tg",
            "\tjz\tr0, h",
            "\tjmp\tq",
            "\thalt",
            "\tret",
            "\tli\tr1, #1",
            "\tli\tr1000000, #0",
        ];

        proptest! {
            /// A parsed file has as many label diagnostics as `validate` has complaints that are not a register's:
            /// each check is one complaint per offending label or jump on both sides, so a count that differs is a
            /// mistake one side sees and the other does not.
            #[test]
            fn label_diagnostics_count_what_validate_refuses_but_a_register(picks in prop::collection::vec(0..LINES.len(), 0..24)) {
                let src: String = picks.iter().map(|&i| format!("{}\n", LINES[i])).collect();
                let (doc, nav) = parse_rxm_nav(&src);
                let program = doc.program.expect("every line parses alone, and so does any file of them");
                let refused = program.validate().into_iter().filter(|e| !e.contains("MAX_REGISTERS")).count();
                prop_assert_eq!(rxm_label_diagnostics(&nav).len(), refused, "{:?}", src);
            }
        }
    }

    #[test]
    fn a_trailing_comment_does_not_shift_any_span() {
        // **A SPAN IS MEASURED FROM THE LINE'S START AND A COMMENT IS REMOVED FROM ITS END**, so
        // any offset term derived from what comment-stripping removed pushes the span rightwards
        // — INTO the comment. `jmp f ; go back` would report the `k` of `back` as the reference
        // to `f`. A fixture without a trailing comment would pass under that defect, which is why
        // this test exists.
        //
        // The assertion is the general invariant rather than a table of offsets: every
        // occurrence's span must slice back to its own name. That catches this bug and every
        // other one of its shape, including ones no fixture here anticipates.
        // The label is INDENTED and carries a trailing comment, and all three label-taking
        // mnemonics appear — `jz` (label is the second operand), `jmp` and `call` (the first).
        let src = "result Nat ; r\n  f: ; entry\n\tjz\tr0, f ; conditional\n\tjmp\tf ; go back\n\tcall\tf ; and again\n\tret ; end\n";
        let (doc, nav) = parse_rxm_nav(src);
        assert!(doc.program.is_some(), "the fixture's premise: {:?}", doc.diagnostics);
        let mut seen = 0;
        while let Some(occ) = nav.get(seen) {
            assert_eq!(
                src.get(occ.span.start..occ.span.end),
                Some(occ.name.as_str()),
                "occurrence {seen} ({:?}) spans {}..{}, which is not its own name",
                occ.name,
                occ.span.start,
                occ.span.end
            );
            seen += 1;
        }
        assert_eq!(seen, 4, "one label and three jumps to it");
        assert_eq!(nav.references_to(0).count(), 3, "jz, jmp and call");
    }

    #[test]
    fn parse_rxm_full_is_exactly_the_documents_half_of_parse_rxm_nav() {
        // **A TAUTOLOGY TODAY, AND SAYING SO IS THE POINT.** `parse_rxm_full` is *defined* as
        // `parse_rxm_nav(src).0`, so this expands to `x == x` and no sabotage can redden it. It
        // is kept as a guard for the day someone de-delegates the wrapper into a second parser —
        // the failure `parse_rxm`'s own doc calls the reason for delegating — at which point it
        // becomes live. It is NOT evidence that the two agree; the function body is that.
        for src in [NAV_RXM, "\tli\tr0, #1\n\tret\n", "", "li\n"] {
            assert_eq!(parse_rxm_full(src), parse_rxm_nav(src).0, "disagreement on {src:?}");
        }
    }

    #[test]
    fn every_label_taking_shape_is_covered_by_the_derivation() {
        // THE POINT OF DERIVING FROM `Shape::kinds()` IS LOST IF THE TEST HARDCODES WHAT THE
        // CODE REFUSES TO. This walks the real MNEMONICS table, builds a line for every entry
        // whose shape contains a Label, and asserts each produces exactly one reference. A
        // fourth label-taking mnemonic added later is covered the day it is added.
        let mut checked = 0;
        for (mnemonic, shape) in MNEMONICS {
            let kinds = shape.kinds();
            let Some(pos) = kinds.iter().position(|k| matches!(k, OperandKind::Label)) else {
                continue;
            };
            let operands: Vec<String> = kinds
                .iter()
                .enumerate()
                .map(|(i, k)| match k {
                    OperandKind::Reg => format!("r{i}"),
                    OperandKind::Imm => "#1".to_string(),
                    OperandKind::SignedImm => "#-1".to_string(),
                    OperandKind::Label => "target".to_string(),
                    OperandKind::Str => "\"boom\"".to_string(),
                })
                .collect();
            let src = format!("target:\n\t{mnemonic}\t{}\n", operands.join(", "));
            let (doc, nav) = parse_rxm_nav(&src);
            assert!(doc.program.is_some(), "{mnemonic} line did not parse: {:?}", doc.diagnostics);
            let refs = nav.definitions().count();
            assert_eq!(refs, 1, "{mnemonic}: expected one label definition");
            let operand_at = src.rfind("target").expect("fixture");
            let (i, _) = nav.at(operand_at).unwrap_or_else(|| panic!("{mnemonic}: no name at operand {pos}"));
            assert_eq!(nav.definition_of(i), Some(0), "{mnemonic}: operand links to the label");
            checked += 1;
        }
        assert_eq!(checked, 3, "MNEMONICS has three label-taking entries: jz, jmp, call");
    }

    #[test]
    fn every_mnemonic_has_a_doc_row_and_every_row_a_mnemonic() {
        // The pattern `table_agrees_with_the_printer` established, applied to the second table.
        // `MNEMONICS` is the authority for WHICH spellings exist; this table must cover it exactly.
        for (mnemonic, _) in MNEMONICS {
            assert!(MNEMONIC_DOCS.iter().any(|d| d.mnemonic == *mnemonic), "no hover row for mnemonic `{mnemonic}`");
        }
        for doc in MNEMONIC_DOCS {
            assert!(
                MNEMONICS.iter().any(|(m, _)| *m == doc.mnemonic),
                "hover row `{}` names no mnemonic the printer emits",
                doc.mnemonic
            );
        }
        assert_eq!(MNEMONIC_DOCS.len(), MNEMONICS.len());
    }

    #[test]
    fn every_doc_rows_operand_roles_match_its_shape() {
        // The arity is DERIVED, not authored: a row that names three roles for a two-operand
        // mnemonic is a failure here rather than a wrong tooltip.
        for doc in MNEMONIC_DOCS {
            let shape = shape_of(doc.mnemonic).expect("the test above pins every row to a mnemonic");
            assert_eq!(
                doc.operands.len(),
                shape.kinds().len(),
                "`{}` names {} operand roles for a shape taking {}",
                doc.mnemonic,
                doc.operands.len(),
                shape.kinds().len()
            );
        }
    }
}
