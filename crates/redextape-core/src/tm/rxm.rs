//! The rxm IR: a small register machine whose control flow becomes the Turing machine's
//! state graph, and whose data (registers, stack, heap) becomes tapes. Registers hold `u64` words;
//! because Core is typed, the compiled code statically knows whether a word is a `Nat` count, a `0`/`1`
//! `Bool`, or a heap pointer, so there are no runtime type tags.

use crate::analysis::push_span;
use crate::core::BinOp;
use crate::tm::comments::{AnchoredComment, CommentWriter, RxmAnchor};
use crate::tm::rxm_syntax::RxmDocument;
use crate::trace::{RxmCursor, RxmStatus, WordTag};
use crate::ty::{Ty, TyDefs, UnfoldError, Unfolder};
use crate::value::{Functions, MAX_VALUE_DEPTH, Value, type_bounds_value_depth};
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

/// A register operand. `Loc` registers are function-local and frame-saved across `call`; `Arg`
/// registers pass arguments (volatile); `Rr` carries the result of a `call` and the whole program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Reg {
    Loc(u32),
    Arg(u32),
    Rr,
}

/// One register-machine instruction. Labels are stored separately in `Program`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Instr {
    /// `rd <- #n`
    Li(Reg, u64),
    /// `rd <- #v` (signed 64-bit `Int` word)
    LiInt(Reg, i64),
    /// `rd <- int(rs)` (checked `Nat -> Int`)
    NatToInt(Reg, Reg),
    /// `rd <- nat(rs)` (checked `Int -> Nat`)
    IntToNat(Reg, Reg),
    /// `rd <- rs`
    Mov(Reg, Reg),
    /// `rd <- ra op rb` (unsigned arithmetic yields a `Nat`; signed arithmetic yields an `Int`;
    /// comparison yields `0`/`1`). Reuses `core::BinOp`.
    Bin(BinOp, Reg, Reg, Reg),
    /// jump to `label` if `r == 0`
    Jz(Reg, String),
    /// unconditional jump to `label`
    Jmp(String),
    /// call the subroutine at `label` (saves local frame, result returns in `Rr`)
    Call(String),
    /// return to the caller (restores the caller's local frame)
    Ret,
    /// stop the program (top-level result is in `Rr`)
    Halt,
    /// `rd <- nil` (the null list pointer)
    Nil(Reg),
    /// `rd <- cons(rh, rt)` (allocate a heap cell, return its pointer)
    Cons(Reg, Reg, Reg),
    /// `rd <- head(rl)` (fault if `rl` is nil)
    Head(Reg, Reg),
    /// `rd <- tail(rl)` (fault if `rl` is nil)
    Tail(Reg, Reg),
    /// `rd <- is_empty(rl)` (1 if nil, else 0)
    IsEmpty(Reg, Reg),
    /// `rd <- box(rv)` (allocate a fresh mutable box cell holding rv, return its 1-based pointer)
    Box(Reg, Reg),
    /// `rd <- box_get(rb)` (read the box; fault if rb is null/dangling)
    BoxGet(Reg, Reg),
    /// `box_set(rb, rv)` — overwrite the box in place (fault if rb is null/dangling)
    BoxSet(Reg, Reg),
    /// `fail "text"` — stop the program with a fault that says `text`
    Fail(String),
}

/// A whole program: a flat instruction stream plus label positions (name -> index it precedes).
/// Execution starts at index 0. Serialisable under `serde` so that a program lowered once can cross to another
/// wasm module as data, not as rxm text it would parse again.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Program {
    pub code: Vec<Instr>,
    pub labels: Vec<(String, usize)>,
}

impl Program {
    /// The `code` index a label precedes, or `None` if undefined.
    #[must_use]
    pub fn label_index(&self, name: &str) -> Option<usize> {
        self.labels.iter().find(|(n, _)| n == name).map(|(_, i)| *i)
    }

    /// For each instruction, the index its label names, as `label_index` gives it: `None` for an
    /// undefined label and for an instruction that names none. A reader of every jump takes its targets
    /// from here: `label_index` searches the labels, so asking it at each jump costs jumps times labels.
    #[must_use]
    pub fn jump_targets(&self) -> Vec<Option<usize>> {
        jump_targets(&self.code, &self.labels)
    }

    /// The text of every `fail`, in pc order. A native backend passes a `fail`'s ordinal in this list,
    /// one word, rather than its text, and its runtime holds the list to say which text was meant.
    #[must_use]
    pub fn fail_messages(&self) -> Vec<String> {
        self.code.iter().filter_map(|i| if let Instr::Fail(text) = i { Some(text.clone()) } else { None }).collect()
    }

    /// Every way a `Program` can be ill-formed, as messages. Empty means valid.
    ///
    /// **This is `run_rxm`'s lazy faults, hoisted.** An undefined target and an over-cap register
    /// already fault, but only when the instruction executes, so a typo on a branch that never fires
    /// runs clean to completion. Two further checks have no runtime counterpart at all: a duplicate
    /// name, which `label_index` resolves by silently taking the first, and a name or index the
    /// PRINTER cannot represent — a label past the end is dropped and an unrepresentable name is
    /// written unquoted, both silently.
    ///
    /// `Vec<String>` and not `Vec<Diagnostic>`: a `Program` carries no spans, and one built by
    /// `lower_rxm` has no text for a span to point into. `Machine::validate` returns strings for the
    /// same reason.
    ///
    /// `run_rxm` does not call this. The two ways to obtain a `Program` must behave identically, so
    /// this is a check callers opt into rather than a gate on execution.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let n = self.code.len();

        // A `HashSet`: `.contains` on a `Vec` is O(n) inside a loop over `self.labels`, making the
        // whole pass O(n²) while the parser that builds `self.labels` stays linear.
        // `Machine::validate` (`tm/machine.rs`) already uses a `HashSet` for its own duplicate-name
        // check; this matches that sibling rather than inventing a second way to do the same thing.
        let mut seen: HashSet<&str> = HashSet::new();
        for (name, at) in &self.labels {
            if !label_name_representable(name) {
                errs.push(format!("label name {name:?} is not representable (empty, or contains whitespace or ; : ,)"));
            }
            if !seen.insert(name.as_str()) {
                errs.push(format!("duplicate label `{name}` (a jump or call to it goes to the first)"));
            }
            // `n` itself is legal: a trailing skip target points one past the last instruction and the
            // printer emits it. Anything beyond that is dropped when printed.
            if *at > n {
                errs.push(format!("label `{name}` at index {at} is past the end (code length {n})"));
            }
        }

        for (i, instr) in self.code.iter().enumerate() {
            if instr_reg_over_cap(instr) {
                errs.push(format!("instruction {i} uses a register at or over MAX_REGISTERS ({MAX_REGISTERS})"));
            }
            let target = match instr {
                Instr::Jz(_, l) | Instr::Jmp(l) | Instr::Call(l) => Some(l),
                _ => None,
            };
            if let Some(l) = target
                && !seen.contains(l.as_str())
            {
                errs.push(format!("instruction {i} jumps to undefined label `{l}`"));
            }
        }

        errs
    }
}

/// `Program::jump_targets` over a program's parts, for a reader that holds them apart.
pub(crate) fn jump_targets(code: &[Instr], labels: &[(String, usize)]) -> Vec<Option<usize>> {
    let mut index: HashMap<&str, usize> = HashMap::with_capacity(labels.len());
    for (name, at) in labels {
        index.entry(name).or_insert(*at);
    }
    let target = |instr: &Instr| match instr {
        Instr::Jz(_, l) | Instr::Jmp(l) | Instr::Call(l) => index.get(l.as_str()).copied(),
        _ => None,
    };
    code.iter().map(target).collect()
}

/// Whether a label name survives a print-then-parse trip. The rejected set is derived from the
/// format's own separators rather than chosen: whitespace splits a mnemonic from its operands, `,`
/// splits operands, `:` ends a label line, and `;` starts a comment.
///
/// **Conservative, not precise.** Whether a name actually survives is not a property of its
/// characters alone — it depends on whether the name sits in a label DECLARATION or a jump/call
/// OPERAND, and, for whitespace, on whether it sits at an edge or in the interior. Several rejected
/// names round-trip byte-identically in one or both of those positions; the worst case is the
/// opposite failure — a name ENDING in `:` used as an operand makes the whole instruction line read
/// back as a label declaration, mnemonic included, silently and with no diagnostic.
/// Rejecting the set uniformly anyway is deliberate: `validate` checks names, not occurrences — it
/// has no way to know where a given label will be used.
pub(crate) fn label_name_representable(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c.is_whitespace() || matches!(c, ';' | ':' | ','))
}

/// A register as the listing spells it: `r3`, `a0`, `rr`.
///
/// Public because two readers outside the printer must spell a register exactly as the listing does:
/// `viewmodel::RxmState::window`, so the rxm view finds the register a step wrote by its printed name,
/// and the native LLVM backend, which names each register's stack slot so the IR views can line LLVM
/// up with rxm. A second spelling in either would agree with this one until either moved.
#[must_use]
pub fn reg_str(r: Reg) -> String {
    match r {
        Reg::Loc(n) => format!("r{n}"),
        Reg::Arg(n) => format!("a{n}"),
        Reg::Rr => "rr".to_string(),
    }
}

/// A register as a `u32` label: `rr` is 0, `aN` is `1 + 2N` and `rN` is `2 + 2N`, so the two banks
/// interleave and neither caps the other's indices. `None` when the label would pass `u32::MAX`.
///
/// Public because `redextape-native`'s `build_clif` labels each value it reads from or writes to a
/// register with that register (a Cranelift `ValueLabel` is a `u32`), and a reader names that register
/// with `label_reg` then `reg_str`, the listing's own spelling, rather than with a second naming scheme.
#[must_use]
pub fn reg_label(r: Reg) -> Option<u32> {
    match r {
        Reg::Rr => Some(0),
        Reg::Arg(n) => n.checked_mul(2)?.checked_add(1),
        Reg::Loc(n) => n.checked_mul(2)?.checked_add(2),
    }
}

/// The register `label` names under `reg_label`'s encoding, its inverse: `reg_label(label_reg(l))` is
/// `Some(l)` for every `l`, so a reader decoding a label has no failure to handle.
#[must_use]
pub fn label_reg(label: u32) -> Reg {
    match label {
        0 => Reg::Rr,
        l if l % 2 == 1 => Reg::Arg(l / 2),
        l => Reg::Loc(l / 2 - 1),
    }
}

fn bin_mnemonic(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Eq => "cmpeq",
        BinOp::Ne => "cmpne",
        BinOp::Lt => "cmplt",
        BinOp::Le => "cmple",
        BinOp::Gt => "cmpgt",
        BinOp::Ge => "cmpge",
        BinOp::Div => "div",
        BinOp::Mod => "mod",
        BinOp::IAdd => "iadd",
        BinOp::ISub => "isub",
        BinOp::IMul => "imul",
        BinOp::IDiv => "idiv",
        BinOp::IMod => "imod",
        BinOp::IEq => "icmpeq",
        BinOp::INe => "icmpne",
        BinOp::ILt => "icmplt",
        BinOp::ILe => "icmple",
        BinOp::IGt => "icmpgt",
        BinOp::IGe => "icmpge",
    }
}

/// An operand's kind with no value attached. `Operand` itself borrows, so it cannot be compared
/// across the printer/parser boundary; this can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OperandKind {
    Reg,
    Imm,
    SignedImm,
    Label,
    /// `fail`'s message: a string literal, quoted and escaped as the source language writes one.
    Str,
}

/// One operand, classified by what it IS rather than how it prints — so a label named `retry` can
/// never be mistaken for a register, which any spelling-based rule would get wrong.
pub(super) enum Operand<'a> {
    Reg(Reg),
    Imm(u64),
    SignedImm(i64),
    Label(&'a str),
    Str(&'a str),
}

impl Operand<'_> {
    fn class(&self) -> crate::analysis::TokenClass {
        use crate::analysis::TokenClass as C;
        match self {
            Operand::Reg(_) => C::Register,
            Operand::Imm(_) | Operand::SignedImm(_) => C::Nat,
            Operand::Label(_) => C::Label,
            Operand::Str(_) => C::Str,
        }
    }

    /// The operand's kind, stripped of its value — what `rxm_syntax`'s table has to agree with. This
    /// is `class` without the `TokenClass` vocabulary, which carries highlighting concerns the parser
    /// has no use for.
    #[allow(
        dead_code,
        reason = "called only by the differential test `table_agrees_with_the_printer`, which compares this \
                  against `Shape::kinds`; the parser itself reads operands positionally off the shape and \
                  never calls it"
    )]
    pub(super) fn kind(&self) -> OperandKind {
        match self {
            Operand::Reg(_) => OperandKind::Reg,
            Operand::Imm(_) => OperandKind::Imm,
            Operand::SignedImm(_) => OperandKind::SignedImm,
            Operand::Label(_) => OperandKind::Label,
            Operand::Str(_) => OperandKind::Str,
        }
    }
}

fn operand_str(o: &Operand<'_>) -> String {
    match o {
        Operand::Reg(r) => reg_str(*r),
        Operand::Imm(n) => format!("#{n}"),
        Operand::SignedImm(v) => format!("#{v}"),
        Operand::Label(l) => (*l).to_string(),
        // Written through the one literal writer, so a quote, a backslash, a `;` or a `,` in the text
        // reads back as itself: the reader steps over the quoted text whole.
        Operand::Str(t) => {
            let mut out = String::from('"');
            for c in t.chars() {
                crate::escape::write_code(&mut out, u64::from(u32::from(c)), '"');
            }
            out.push('"');
            out
        }
    }
}

/// The mnemonic and operands of one instruction. `write_instr` is the only place that joins them into
/// text, so the listing's separator and its classification cannot disagree about where an operand
/// starts.
pub(super) fn instr_parts(i: &Instr) -> (&'static str, Vec<Operand<'_>>) {
    match i {
        Instr::Li(rd, n) => ("li", vec![Operand::Reg(*rd), Operand::Imm(*n)]),
        Instr::LiInt(rd, v) => ("ili", vec![Operand::Reg(*rd), Operand::SignedImm(*v)]),
        Instr::NatToInt(rd, rs) => ("n2i", vec![Operand::Reg(*rd), Operand::Reg(*rs)]),
        Instr::IntToNat(rd, rs) => ("i2n", vec![Operand::Reg(*rd), Operand::Reg(*rs)]),
        Instr::Mov(rd, rs) => ("mov", vec![Operand::Reg(*rd), Operand::Reg(*rs)]),
        Instr::Bin(op, rd, ra, rb) => {
            (bin_mnemonic(*op), vec![Operand::Reg(*rd), Operand::Reg(*ra), Operand::Reg(*rb)])
        }
        Instr::Jz(r, l) => ("jz", vec![Operand::Reg(*r), Operand::Label(l)]),
        Instr::Jmp(l) => ("jmp", vec![Operand::Label(l)]),
        Instr::Call(l) => ("call", vec![Operand::Label(l)]),
        Instr::Ret => ("ret", Vec::new()),
        Instr::Halt => ("halt", Vec::new()),
        Instr::Nil(rd) => ("nil", vec![Operand::Reg(*rd)]),
        Instr::Cons(rd, rh, rt) => ("cons", vec![Operand::Reg(*rd), Operand::Reg(*rh), Operand::Reg(*rt)]),
        Instr::Head(rd, rl) => ("head", vec![Operand::Reg(*rd), Operand::Reg(*rl)]),
        Instr::Tail(rd, rl) => ("tail", vec![Operand::Reg(*rd), Operand::Reg(*rl)]),
        Instr::IsEmpty(rd, rl) => ("isempty", vec![Operand::Reg(*rd), Operand::Reg(*rl)]),
        Instr::Box(rd, rv) => ("box", vec![Operand::Reg(*rd), Operand::Reg(*rv)]),
        Instr::BoxGet(rd, rb) => ("box_get", vec![Operand::Reg(*rd), Operand::Reg(*rb)]),
        Instr::BoxSet(rb, rv) => ("box_set", vec![Operand::Reg(*rb), Operand::Reg(*rv)]),
        Instr::Fail(text) => ("fail", vec![Operand::Str(text)]),
    }
}

/// Render a `Program` as the readable rxm listing (labels at column 0, instructions indented), plus a class
/// per span of the produced text. Spans are pushed as each piece is written, so offsets are exact by
/// construction — nothing re-scans the output. `.0` is the listing alone.
#[must_use]
pub fn print_rxm_mapped(prog: &Program) -> (String, crate::analysis::Classified) {
    print_rxm_with_inner(prog, None, &[])
}

/// The optional self-describing block an emitted `.rxm` file may carry.
///
/// `result` names the result type, followed by the declarations it reaches, in name order when
/// written and any order when read. rxm needs no version directive because it has one encoding.
/// A listing without the header still runs; its result has no type for decoding.
/// `parse_rxm` drops the header; `parse_rxm_full` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RxmHeader {
    /// The type of the program's result value, read from `Reg::Rr`. No `Var` outside a declaration, and
    /// nothing nested past `MAX_TY_DEPTH` — `ty::parse_ty` yields nothing else, so the reader gets that
    /// restriction for free, and a writer builds one through `for_type`, which never constructs one that
    /// violates it. A result that names declared types is a `Ty::WithDefs` carrying the declarations.
    pub result: Ty,
}

impl RxmHeader {
    /// The header `.rxm` text carries for a program of type `ty`, or `None` when no header can name it.
    ///
    /// **THE ONE PLACE A WRITER BUILDS A HEADER FROM A PROGRAM'S TYPE** — `redextape emit --lang rxm` and
    /// the grammar check's headered corpus — so the file the CLI writes and the corpus the grammars are checked
    /// against cannot disagree about which programs get one.
    ///
    /// **A FREE TYPE VARIABLE IS WRITTEN AS `Nat`** (`ty::ground` says why that reads the same value), so
    /// `[]`, `[[]]` and `head([])` are headered, and a function too, `|x| x` as `(Nat) -> Nat`. **A TYPE
    /// NESTED PAST `MAX_TY_DEPTH` GETS NONE**: `parse_ty` refuses it, so `ty::is_decodable_ground` does too.
    /// `ty::is_decodable_ground` is asked of `result` — the GROUND type this header actually names, already
    /// computed on the line above — rather than `ty::is_decodable`, which would ground it a second time for
    /// nothing; the two share the one round-trip check (`ty::is_decodable_ground`'s own doc), so the header
    /// is always one its own reader accepts — a file whose reader refuses its header is worse than one with
    /// no header at all. `redextape emit --lang tm` asks `ty::is_decodable_ground` directly too, on a type it
    /// has already grounded itself, for a TM header, which is never optional the way this one is — see that
    /// function's own doc for why that leg refuses a whole file rather than omitting a line.
    #[must_use]
    pub fn for_type(ty: &Ty) -> Option<RxmHeader> {
        let result = crate::ty::ground(ty.clone());
        crate::ty::is_decodable_ground(&result).then_some(RxmHeader { result })
    }
}

/// `print_rxm_mapped`'s text, preceded by `h`'s directives and a blank line.
///
/// The listing's bytes are IDENTICAL to `print_rxm_mapped`'s: this prepends and never perturbs.
#[must_use]
pub fn print_rxm_with(prog: &Program, h: &RxmHeader) -> String {
    print_rxm_with_mapped(prog, h).0
}

/// `print_rxm_with`, plus a class per span of the produced text — the header directive included.
#[must_use]
pub fn print_rxm_with_mapped(prog: &Program, h: &RxmHeader) -> (String, crate::analysis::Classified) {
    print_rxm_with_inner(prog, Some(h), &[])
}

/// The one printer. The header's presence is the ONLY difference between `print_rxm_mapped` and
/// `print_rxm_with_mapped`, which is what keeps them from drifting. Spans are pushed as each piece is
/// appended, so an offset is exact by construction and nothing re-scans the output.
///
/// `comments` is `&[]` from `print_rxm_mapped`/`print_rxm_with_mapped`: an empty slice makes every
/// `CommentWriter` call below write nothing, so those two entry points' output holds no comment bytes
/// — by construction, not by care taken here.
fn print_rxm_with_inner(
    prog: &Program,
    header: Option<&RxmHeader>,
    comments: &[AnchoredComment<RxmAnchor>],
) -> (String, crate::analysis::Classified) {
    use crate::analysis::TokenClass as C;
    let mut out = String::new();
    let mut spans: crate::analysis::Classified = Vec::new();

    // The same writer the TM printer uses. One rule, one implementation.
    let cw = CommentWriter::new(comments);

    if let Some(h) = header {
        cw.own_line(&mut out, &mut spans, RxmAnchor::Result, "");
        push_span(&mut out, &mut spans, "result", C::Keyword);
        out.push(' ');
        crate::ty::show_mapped(&mut out, &mut spans, &h.result);
        cw.trailing(&mut out, &mut spans, RxmAnchor::Result);
        out.push('\n');
        // The declarations the result reaches, a line each in name order, right after the `result` that needs them.
        if let (_, Some(defs)) = crate::ty::peel(&h.result) {
            for (k, (name, def)) in defs.iter().enumerate() {
                cw.own_line(&mut out, &mut spans, RxmAnchor::Decl(k), "");
                crate::ty::show_def_mapped(&mut out, &mut spans, name, def);
                cw.trailing(&mut out, &mut spans, RxmAnchor::Decl(k));
                out.push('\n');
            }
        }
        out.push('\n');
    }

    // Bucket the labels by the index they precede, once. Rescanning `prog.labels` inside the loop over
    // `prog.code` would make printing O(code x labels), and both grow with program size.
    //
    // `prog.labels` ORDER is load-bearing: when several labels sit at one index they print in the order
    // they appear there, and the goldens pin that. Pushing into per-index buckets in `prog.labels` order
    // reproduces it exactly. The `code.len() + 1` length covers the one-past-the-end targets handled
    // below; a label further past the end is dropped by `get_mut`.
    //
    // `(usize, &str)` rather than `&str`: the anchor is the label's own index in `prog.labels`, because
    // several labels may sit at one instruction index and this bucketing is what reproduces their
    // order. The index has to travel with the name to reach the emit calls below.
    let mut labels_at: Vec<Vec<(usize, &str)>> = vec![Vec::new(); prog.code.len() + 1];
    for (li, (name, at)) in prog.labels.iter().enumerate() {
        if let Some(bucket) = labels_at.get_mut(*at) {
            bucket.push((li, name.as_str()));
        }
    }

    let emit_label = |o: &mut String, s: &mut crate::analysis::Classified, li: usize, name: &str| {
        cw.own_line(o, s, RxmAnchor::Label(li), "");
        push_span(o, s, name, C::Label);
        push_span(o, s, ":", C::Punct);
        cw.trailing(o, s, RxmAnchor::Label(li));
        o.push('\n');
    };

    for (idx, instr) in prog.code.iter().enumerate() {
        for (li, name) in labels_at.get(idx).into_iter().flatten() {
            emit_label(&mut out, &mut spans, *li, name);
        }
        cw.own_line(&mut out, &mut spans, RxmAnchor::Instr(idx), "    ");
        out.push_str("    ");
        write_instr(&mut out, &mut spans, instr);
        cw.trailing(&mut out, &mut spans, RxmAnchor::Instr(idx));
        out.push('\n');
    }
    // Any labels pointing one past the end (e.g. a trailing skip target) still print.
    for (li, name) in labels_at.get(prog.code.len()).into_iter().flatten() {
        emit_label(&mut out, &mut spans, *li, name);
    }
    cw.own_line(&mut out, &mut spans, RxmAnchor::Eof, "");
    (out, spans)
}

/// One instruction as `print_rxm_mapped` writes it, without the line's indentation or its newline: `cmpeq\tr1, r2,
/// r3`. The TM view's listing reads one of these per `prog.code` index.
///
/// **`print_rxm_mapped` WRITES EVERY INSTRUCTION THROUGH `write_instr`, AND SO DOES THIS**, so this line and
/// `print_rxm_mapped`'s line for the same instruction cannot disagree about the separator after the mnemonic or
/// between operands.
#[must_use]
pub fn print_instr(instr: &Instr) -> String {
    let mut out = String::new();
    write_instr(&mut out, &mut Vec::new(), instr);
    out
}

/// Append one instruction to `out` and a class per span of it to `spans`: the mnemonic, a tab, then the
/// operands separated by `, `. The one place an instruction becomes text.
fn write_instr(out: &mut String, spans: &mut crate::analysis::Classified, instr: &Instr) {
    use crate::analysis::TokenClass as C;
    let (mnemonic, operands) = instr_parts(instr);
    push_span(out, spans, mnemonic, C::Mnemonic);
    for (i, operand) in operands.iter().enumerate() {
        // The `\t` before the first operand and the space after each `,` are whitespace and belong
        // to no span; the `,` itself is punctuation, classified as the TM printer already does.
        if i == 0 {
            out.push('\t');
        } else {
            push_span(out, spans, ",", C::Punct);
            out.push(' ');
        }
        push_span(out, spans, &operand_str(operand), operand.class());
    }
}

/// Render a document — program, header and comments — as `.rxm` text.
///
/// `None` when the document has no program, for the reason `print_tm_doc` states.
#[must_use]
pub fn print_rxm_doc(d: &RxmDocument) -> Option<String> {
    let p = d.program.as_ref()?;
    Some(print_rxm_with_inner(p, d.header.as_ref(), &d.comments).0)
}

/// Resource caps for `run_rxm`, mirroring the reference interpreter's budget/depth guards.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Caps {
    pub steps: u64,
    pub stack: u64,
    pub heap: u64,
    /// Cap on total words held across saved call frames (bounds the per-`Call` `locals` clone
    /// accumulation).
    pub mem: u64,
}

/// Generous defaults: the demo suite terminates well within these; runaway programs hit a cap.
pub const DEFAULT_CAPS: Caps = Caps { steps: 5_000_000, stack: 100_000, heap: 5_000_000, mem: 64_000_000 };

/// Upper bound on a `Reg::Loc`/`Reg::Arg` index. A program with a million registers is absurd (real
/// ones use dozens); this caps each register bank at a million entries, well below allocation-abort
/// territory, while never rejecting a legitimate program. That is 10 MB of locals at 10 bytes each — an
/// 8-byte word, a 1-byte `WordTag` and a 1-byte written bit — and 9 MB of arguments, which have no
/// written bit; `Vec`'s doubling can reserve up to twice what a bank holds.
const MAX_REGISTERS: u32 = 1_000_000;

/// The result of a completed run: the word in `rr` plus the heap needed to reconstruct a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RxmOutcome {
    pub result: u64,
    pub heap: Vec<(u64, u64)>,
}

/// Why a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RxmRun {
    /// Ran to `halt`.
    Ran(RxmOutcome),
    /// Hit a step / stack / heap cap.
    HitCap,
    /// A runtime fault (e.g. `head` of nil) — matches a reference `RunError::Runtime`.
    Fault(String),
}

/// True if `r` is a bank register whose index reaches or exceeds `MAX_REGISTERS` (`Rr` never does).
fn reg_over_cap(r: Reg) -> bool {
    match r {
        Reg::Loc(n) | Reg::Arg(n) => n >= MAX_REGISTERS,
        Reg::Rr => false,
    }
}

/// True if any register operand of `i` reaches or exceeds `MAX_REGISTERS`.
pub(crate) fn instr_reg_over_cap(i: &Instr) -> bool {
    match i {
        Instr::Li(rd, _) | Instr::LiInt(rd, _) | Instr::Jz(rd, _) | Instr::Nil(rd) => reg_over_cap(*rd),
        Instr::Mov(a, b)
        | Instr::NatToInt(a, b)
        | Instr::IntToNat(a, b)
        | Instr::Head(a, b)
        | Instr::Tail(a, b)
        | Instr::IsEmpty(a, b)
        | Instr::Box(a, b)
        | Instr::BoxGet(a, b)
        | Instr::BoxSet(a, b) => reg_over_cap(*a) || reg_over_cap(*b),
        Instr::Bin(_, a, b, c) | Instr::Cons(a, b, c) => reg_over_cap(*a) || reg_over_cap(*b) || reg_over_cap(*c),
        Instr::Jmp(_) | Instr::Call(_) | Instr::Ret | Instr::Halt | Instr::Fail(_) => false,
    }
}

/// Execute `prog` starting at index 0, bounded by `caps`. Never panics, never hangs.
///
/// A loop over `trace::RxmCursor`, which holds the interpreter: the cursor is the one place an
/// instruction's meaning lives, and this is its run-to-the-end reading. A cursor stops only by latching a
/// status, so the `None` arm below cannot be reached; it answers `HitCap` rather than panicking, because
/// no library path may panic.
#[must_use]
pub fn run_rxm(prog: &Program, caps: Caps) -> RxmRun {
    let mut cursor = RxmCursor::new(prog, caps);
    for _ in cursor.by_ref() {}
    match cursor.status().cloned() {
        Some(RxmStatus::Halted) => RxmRun::Ran(cursor.into_outcome()),
        Some(RxmStatus::Faulted(why)) => RxmRun::Fault(why),
        Some(RxmStatus::Capped(_)) | None => RxmRun::HitCap,
    }
}

/// How `Int` words are represented in the decoded memory or registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignedRepr {
    TwosComplement,
    ZigZag,
}

/// Encode a signed 64-bit integer as an unsigned 64-bit `ZigZag` word (`0 -> 0, -1 -> 1, 1 -> 2, ...`).
pub(crate) const fn zigzag_encode(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)).cast_unsigned()
}

/// Decode a 64-bit ZigZag-encoded unsigned word back to a signed integer.
pub(crate) const fn zigzag_decode(u: u64) -> i64 {
    (u >> 1).cast_signed() ^ -(u & 1).cast_signed()
}

fn decode_int(word: u64, signed: SignedRepr) -> i64 {
    match signed {
        SignedRepr::TwosComplement => word.cast_signed(),
        SignedRepr::ZigZag => zigzag_decode(word),
    }
}

/// Decode a completed run's outcome to a `Value`, guided by the *shape* of `expected`, keeping WHY a failed
/// decode failed. Returns the actual decoded value (equal to `expected` iff the machine computed the right
/// answer). The value-directed twin of `decode_rxm_ty_reason`, and for the same reason: the two causes have
/// opposite fault attributions. A caller that only needs to know THAT it failed takes `.ok()`.
///
/// # Errors
///
/// `DecodeFailure::Mismatch` if `outcome`'s data does not have the shape `expected` describes.
/// `DecodeFailure::BudgetExhausted` if `MAX_DECODE_NODES` ran out on an otherwise-truthful decode.
pub fn decode_rxm_reason(outcome: &RxmOutcome, expected: &Value) -> Result<Value, DecodeFailure> {
    let mut budget = MAX_DECODE_NODES;
    decode_word(outcome.result, &outcome.heap, expected, SignedRepr::TwosComplement, &mut budget)
}

/// Memo for the value-directed decode, keyed `(heap pointer, address of the expectation node)`.
///
/// **Why address identity is sound, as the two ways it could not be.** Two structurally-equal
/// expectations at different addresses are different keys, so the memo MISSES — which costs time and
/// cannot change an answer. Two DIFFERENT expectations cannot share an address while both are alive,
/// and `expected` is borrowed for the whole decode, so nothing the memo has keyed is dropped and its
/// address reissued mid-walk. No pointer here is ever dereferenced; they are hashed and compared.
///
/// Keying on the expectation's STRUCTURE instead would be slower — hashing a `Value` is proportional
/// to the walk the memo exists to avoid — and no more correct, since sharing is precisely what
/// address identity detects and structure does not.
///
/// **Bounded, the same way `TyMemo` is.** Every insert happens in the `Cons` arm, right after the
/// `Cons`-node `spend` (see `MAX_DECODE_NODES`'s doc), and nothing else inserts — so the table can hold
/// at most one entry per budget unit spent, at most `MAX_DECODE_NODES` entries, on the order of a
/// gigabyte at the current constant, same as `TyMemo`.
type ValMemo = HashMap<(u64, *const Value), Value>;

/// `clippy::similar_names`: flags the local `head` against the `heap` parameter. Both are the
/// established domain terms (a cons cell's head; the HEAP tape/table) and neither can rename without
/// losing that.
#[allow(clippy::similar_names)]
pub(crate) fn decode_word(
    word: u64,
    heap: &[(u64, u64)],
    expected: &Value,
    signed: SignedRepr,
    budget: &mut usize,
) -> Result<Value, DecodeFailure> {
    let mut memo = ValMemo::new();
    decode_word_memo(word, heap, expected, signed, &mut memo, budget)
}

/// `decode_word`'s recursion, carrying the memo. Split out so the public path seeds one per decode.
///
/// **Recurses once per list element, unlike its type-directed sibling.** `decode_word_ty_at` is
/// iterative over the list spine — that two-pass loop structure is what it is for. This function
/// instead calls itself on `tail` for every `Cons`, so its stack depth is the list length. That is a
/// property of this recursion's SHAPE, and the memo does not change it: it changes how much work a
/// frame does, not how many frames there are (see
/// `crates/redextape-core/tests/sharing_aware_decode.rs`'s `value_directed_tails_is_linear` for a
/// measured depth).
///
/// **Accounting matches `decode_word_ty_at`'s `3L + 1` exactly: one unit per constructed node, one per
/// `Cons` descent.** A `Nat`/`Bool`/`Nil`/function leaf spends one unit for the node it builds; a `Cons`
/// spends one unit for the descent (the value-directed twin of a spine step) plus one more for the
/// node it builds from the decoded head/tail — see `MAX_DECODE_NODES`'s doc. A memo hit spends
/// nothing, exactly as `decode_word_ty_at`'s does, for the same reason: it constructs nothing.
///
/// `clippy::similar_names`: flags the local `head` against the `heap` parameter — see `decode_word`.
#[allow(clippy::similar_names)]
fn decode_word_memo(
    word: u64,
    heap: &[(u64, u64)],
    expected: &Value,
    signed: SignedRepr,
    memo: &mut ValMemo,
    budget: &mut usize,
) -> Result<Value, DecodeFailure> {
    match expected {
        Value::Nat(_) => {
            spend(budget)?;
            Ok(Value::Nat(word))
        }
        Value::Int(_) => {
            spend(budget)?;
            Ok(Value::Int(decode_int(word, signed)))
        }
        Value::Bool(_) => {
            let v = match word {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return Err(DecodeFailure::Mismatch),
            };
            spend(budget)?;
            Ok(v)
        }
        Value::Nil => {
            if word == 0 {
                spend(budget)?;
                Ok(Value::Nil)
            } else {
                Err(DecodeFailure::Mismatch)
            }
        }
        Value::Cons(exp_h, exp_t) => {
            // Only the `Cons` arm memoizes: a leaf costs one construction, where an entry costs a
            // hash, a key and a clone. `from_ref` rather than `as *const _` per `clippy::pedantic`.
            let key = (word, std::ptr::from_ref::<Value>(expected));
            if let Some(v) = memo.get(&key) {
                return Ok(v.clone());
            }
            if word == 0 {
                return Err(DecodeFailure::Mismatch); // expected a cons, got nil
            }
            spend(budget)?; // this descent — the value-directed twin of a spine step
            // `word` comes from a public, caller-supplied `RxmOutcome` (see `decode_rxm_reason`), not only
            // from a `run_rxm` run of this module's own bounded heap — a hand-built `word` may not fit
            // `usize` on a 32-bit target. Fold that into the existing "not a valid pointer" mismatch
            // rather than truncating into a wrong, in-range index.
            let Some(idx) = usize::try_from(word - 1).ok() else { return Err(DecodeFailure::Mismatch) };
            let Some(&(h, t)) = heap.get(idx) else { return Err(DecodeFailure::Mismatch) };
            let head = decode_word_memo(h, heap, exp_h, signed, memo, budget)?;
            let tail = decode_word_memo(t, heap, exp_t, signed, memo, budget)?;
            spend(budget)?; // the Cons node
            let out = Value::Cons(Rc::new(head), Rc::new(tail));
            memo.insert(key, out.clone());
            Ok(out)
        }
        // Any of the three says "a function here", and all three read the same opaque one.
        Value::Closure { .. } | Value::Builtin(_) | Value::Function => decode_function(word, heap, budget),
        Value::Unit | Value::Box(_) => Err(DecodeFailure::Mismatch),
    }
}

/// A function word as the opaque `Value::Function`, the leaf both decoders share. A function lowers to
/// a heap cell holding its tag and its captured environment, so the word must point at a cell; what is
/// in the cell is not read here (`decode_closure` reads a file's), because the tag numbering is the
/// compiler's own and no other backend could report it. One unit of `budget` for the node it constructs.
fn decode_function(word: u64, heap: &[(u64, u64)], budget: &mut usize) -> Result<Value, DecodeFailure> {
    let Some(idx) = word.checked_sub(1).and_then(|i| usize::try_from(i).ok()) else {
        return Err(DecodeFailure::Mismatch);
    };
    if idx >= heap.len() {
        return Err(DecodeFailure::Mismatch);
    }
    spend(budget)?;
    Ok(Value::Function)
}

/// A function word in a FILE's result, read as `decode_function` reads one once it is laid out as a
/// compiled closure: `cons(tag, env)`, `env` a nil-ended spine of captured values inside the heap. A
/// cycle or a tail outside the heap is the file's `Mismatch`; one unit of `budget` per env step, and a
/// walk stops at a cell in `walked` (see `Memo`). With `cx.tags`, which only an rxm run keeps (a tape
/// holds bare words), the word must also be made by `cons`, the cell's tag by `li` or arithmetic, and
/// every tail by `nil` or `cons`. Neither the tag nor a captured value is read, so a list of values,
/// laid out alike, passes.
fn decode_closure(
    word: u64,
    tag: Option<WordTag>,
    cx: DecodeCx<'_>,
    walked: &mut HashSet<u64>,
    budget: &mut usize,
) -> Result<Value, DecodeFailure> {
    let cell = |w: u64| {
        let i = usize::try_from(w.checked_sub(1)?).ok()?;
        Some((i, cx.heap.get(i)?.1))
    };
    let tags_of = |i: usize| cx.tags.map(|t| t.get(i).copied().unwrap_or_default());
    let Some((at, mut w)) = cell(word) else { return Err(DecodeFailure::Mismatch) };
    if tags_of(at).is_some_and(|made| tag != Some(WordTag::List) || made != (WordTag::Value, WordTag::List)) {
        return Err(DecodeFailure::Mismatch);
    }
    // The env spine's walk is `Ty::List`'s PASS 1: exhaustion is recorded and the walk goes on, so a
    // cycle is still found and wins its `Mismatch`. A cell in `walked` reaches nil, so stopping at one
    // is stopping at nil; this walk's cells join `walked` only once it has, so a cycle never stops at itself.
    let (mut steps, mut exhausted, mut fresh) = (0, false, Vec::new());
    while w != 0 && !walked.contains(&w) {
        if steps > cx.heap.len() {
            return Err(DecodeFailure::Mismatch);
        }
        let Some((i, tail)) = cell(w) else { return Err(DecodeFailure::Mismatch) };
        if tags_of(i).is_some_and(|(_, made)| made != WordTag::List) {
            return Err(DecodeFailure::Mismatch);
        }
        if !exhausted && spend(budget).is_err() {
            exhausted = true;
        }
        steps += 1;
        fresh.push(w);
        w = tail;
    }
    if exhausted {
        return Err(DecodeFailure::BudgetExhausted);
    }
    spend(budget)?;
    walked.insert(word);
    walked.extend(fresh);
    Ok(Value::Function)
}

/// The most `Value` nodes a single type-directed decode may construct.
///
/// A TOTALITY guard on untrusted input, not a language limit — and a SEPARATE guarantee from the
/// spine loop's bound. The loop bounds CYCLES: one step per heap cell, so a chain that never reaches
/// nil returns `None` instead of recursing forever. It does not bound SIZE, because nested list types
/// MULTIPLY — `List<List<Nat>>` over an n-cell heap is O(n²) nodes and `MAX_TY_DEPTH` nesting is
/// O(n^d). Both factors come from the file. Neither guard implies the other.
///
/// **That derivation is written for the RXM consumer; the other one is bounded by a DIFFERENT
/// constant.** `tm::decode::decode_tape_ty` reads a heap off a TM tape, bounded by `sim::DEFAULT_CAPS`
/// `.cells` (total tape cells), not by `rxm::DEFAULT_CAPS.heap`. It works out with room to spare —
/// a heap cons cell costs at least three cells (`@`, `#`, and one word cell), so 5,000,000 cells is
/// under ~1.6M cells' worth of cons cells and well inside this budget. Stated because the two
/// constants are numerically equal today and independently changeable: raising `sim`'s cell cap
/// without revisiting this would silently break the property on the TM path.
///
/// DERIVED, not picked, and the derivation counts WORK rather than nodes. A decode spends one unit per
/// constructed `Value` node and one per spine step, so a flat `List<Nat>` over an `L`-cell heap costs
/// `3L + 1`: `L` steps, `L` `Nat` leaves, one `Nil`, `L` `Cons` nodes. A run under `DEFAULT_CAPS` may
/// legitimately build `DEFAULT_CAPS.heap` = `5_000_000` cells, so the largest legitimate flat decode
/// is `3 * 5_000_000 + 1` = `15_000_001` against this constant's `20_000_000`. It fits with
/// `4_999_999` units of headroom, which is the figure to re-derive if `DEFAULT_CAPS.heap` ever rises:
/// above `6_666_666` cells the flat case alone exceeds the budget. The margin is 1.33x.
///
/// **WHY STEPS COST, AND NOT ONLY NODES.** The decode memoizes on `(pointer, type)`, and a memo hit
/// constructs nothing. Charging only constructed nodes would therefore leave a way to make progress for
/// free — and PASS 1's spine walk, which allocates nothing and stops the instant it reaches nil or a
/// pointer already in the memo, would be re-walkable for free from every spine that reaches it: `k`
/// distinct prefixes converging on one shared tail of length `s` each re-walk that whole tail before
/// PASS 1's own memo exit can answer, so an unbudgeted PASS 1 costs `k * s` rather than `k + s` —
/// quadratic on a convergent heap, and nothing else bounds it (see
/// `convergent_chains_walk_the_shared_tail_once`). Charging the step restores the bound. The invariant
/// that follows, and the one worth keeping in mind when editing either loop: **every memo entry is paid
/// for by a budget unit of its own, so the memo cannot outgrow the budget** — every insert happens in
/// PASS 2's cons-up loop, one per `Cons` `spend`, or in the tuple arm after its `Cons` `spend`s.
///
/// Memoization on `(pointer, type)` closes the residual gap that shared sub-lists would otherwise
/// leave (`Instr::Tail` is a pointer read rather than an allocation, so an ordinary `tails`-style
/// function returns a `List<List<Nat>>` whose inner lists share the outer spine). What remains is
/// honest — distinct `(pointer, type)` pairs are at most `heap.len()` times the distinct `List` and tuple
/// types in the type, so a 5,000,000-cell heap under a type with 64 of them can still present 320,000,000 distinct nodes
/// and be refused, and 320,000,000 distinct nodes is 320,000,000 nodes of real memory.
///
/// `decode_rxm_reason`/`decode_word`, the Value-directed siblings, are bounded the same way and for the same
/// reason; see `decode_word`.
///
/// Bounded by construction, not by a runtime check: `DEFAULT_CAPS.heap` is the literal constant
/// `5_000_000` (see `DEFAULT_CAPS`), so `4 * DEFAULT_CAPS.heap` is `20_000_000` — far under both
/// `u32::MAX` and `usize::MAX` on every target this workspace builds for (native 64-bit and wasm32).
#[allow(clippy::cast_possible_truncation)]
pub(crate) const MAX_DECODE_NODES: usize = 4 * DEFAULT_CAPS.heap as usize;

/// Why a type-directed decode failed. The two causes have OPPOSITE fault attributions (see
/// `redextape-cli::run`'s module doc, "the exit-code rule is whose fault is it"), which is the whole
/// reason this exists rather than collapsing straight to `None`.
///
/// **Mismatch is a claim about the DATA, never about the budget — and vice versa.** `Ty::Nat` and
/// `Ty::Unit` never mismatch (any word is a valid `Nat`; `Unit` ignores the word entirely), so every
/// failure they can produce is `BudgetExhausted`. Every OTHER arm but the limits on depth and types — an out-of-range
/// `Bool` word, a bad heap pointer (a function's too), a chain that never reaches nil (a cyclic heap or env), a closure
/// check failing, a `Fun` a refusing decode meets, a `Var` — is `Mismatch`, none touching `budget`.
///
/// **Tagged at the point of detection, not inferred from `budget` afterward.** Returning
/// `Option<Value>` from `decode_word_ty` and having the caller read `budget` after a `None` —
/// `budget == 0` meaning exhaustion, anything else a mismatch — would be UNSOUND. `budget` can
/// legitimately reach exactly `0` from prior, correctly-decremented nodes elsewhere in the same decode
/// — a sibling `Nat` leaf, an earlier list's `Nil`/`Cons` nodes — and every mismatch arm (`Ty::Bool`'s
/// `_ => ...`, both pointer-validity checks in `Ty::List`, a function word's range check, the cyclic-heap fallback)
/// checks its condition and returns BEFORE touching `budget`. So a mismatch discovered in that exact state would leave
/// `budget == 0` behind it, identical to what real exhaustion leaves — a real counterexample, not a hypothetical one,
/// which is why every arm below tags its own reason instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeFailure {
    /// The word/heap does not have the shape `ty` claims — a header (or a `result` directive) that
    /// lies about what the run actually produced. The FILE's fault. `redextape run` reads a file's
    /// result through a `_file_reason` decode, where a function word `decode_closure` refuses is the
    /// file's lie. Read from the tool's own runs, by an `_opaque` decode or under a function witness,
    /// a word that addresses no heap cell would be a lowering defect.
    Mismatch,
    /// The decode built past `MAX_DECODE_NODES`, or met a value nested past `MAX_VALUE_DEPTH` or one whose named
    /// types nest too deep or cost too much to expand. The declared type may be entirely truthful: this is the
    /// tool's limit.
    BudgetExhausted,
}

/// Spend one unit of `budget`, tagging exhaustion as `BudgetExhausted`. The ONE place that touches
/// `budget`, so every arm of `decode_word_ty` reports the same reason for running out — no arm ever
/// re-derives "exhausted" from `budget`'s value on its own.
fn spend(budget: &mut usize) -> Result<(), DecodeFailure> {
    *budget = budget.checked_sub(1).ok_or(DecodeFailure::BudgetExhausted)?;
    Ok(())
}

/// Type-directed decode of a run's outcome to a `Value` (the AOT sibling of `decode_rxm_reason`, which is
/// value-directed), keeping WHY a failed decode failed. Drives off the static `Ty` instead of a reference
/// `Value`, so the standalone binary can decode without a reference run. A non-value type (`Fun`/`Var`) is a
/// mismatch. See `DecodeFailure`'s doc for the two causes and why the distinction is worth keeping; a caller
/// that only needs to know THAT it failed takes `.ok()`.
///
/// # Errors
///
/// `DecodeFailure::Mismatch` if `outcome`'s data does not have the shape `ty` claims — the file's own
/// fault. `DecodeFailure::BudgetExhausted` if an otherwise-truthful decode passed one of the limits that
/// variant lists — this tool's limit, not the file's.
pub fn decode_rxm_ty_reason(outcome: &RxmOutcome, ty: &Ty) -> Result<Value, DecodeFailure> {
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(outcome.result, &outcome.heap, ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
}

/// `decode_rxm_ty_reason`, reading a function, bare or inside a list, as the opaque `Value::Function` rather
/// than refusing it — the form every backend reports a function in, so an rxm result can be compared
/// with the λ leg's and the reference's. A separate entry point rather than a change to
/// `decode_rxm_ty_reason`, which keeps refusing one, as `tests/function_results.rs` pins.
/// A function word need only address a cell: the tool's own runs lay every closure out right.
#[must_use]
pub fn decode_rxm_ty_opaque(outcome: &RxmOutcome, ty: &Ty) -> Option<Value> {
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(outcome.result, &outcome.heap, ty, Functions::Opaque, SignedRepr::TwosComplement, &mut budget).ok()
}

/// What `redextape run` decodes a `.rxm` file's result with: a halted run's `rr` and heap, each word
/// with the tag the run gave it (`trace::RxmCursor`'s `rr_tag` and `heap_tags`). A function prints as
/// `<fn>` once `decode_closure` finds it laid out, and made, as a compiled closure is; a header that
/// lies is still told apart from a value past one of this tool's limits.
///
/// # Errors
///
/// As `decode_rxm_ty_reason`; a function word `decode_closure` refuses is `DecodeFailure::Mismatch`.
pub fn decode_rxm_ty_file_reason(
    result: u64,
    result_tag: WordTag,
    heap: &[(u64, u64)],
    heap_tags: &[(WordTag, WordTag)],
    ty: &Ty,
) -> Result<Value, DecodeFailure> {
    let cx = DecodeCx { heap, fns: Functions::Closure, tags: Some(heap_tags), signed: SignedRepr::TwosComplement };
    let mut budget = MAX_DECODE_NODES;
    let (root, defs) = crate::ty::peel(ty);
    decode_word_ty_at(result, Some(result_tag), cx, root, &mut Memo::new(root, defs), &mut budget, 0)
}

/// `decode_rxm_ty_file_reason` for a symbolic `.tm` file, whose cells hold bare numbers with no record of what
/// made one. So a function's layout is all `decode_closure` checks, as on a char tape
/// (`tm::decode::decode_tape_ty_file_reason`).
///
/// # Errors
///
/// As `decode_rxm_ty_file_reason`.
pub(crate) fn decode_rxm_ty_untagged_reason(outcome: &RxmOutcome, ty: &Ty) -> Result<Value, DecodeFailure> {
    let mut budget = MAX_DECODE_NODES;
    decode_word_ty(outcome.result, &outcome.heap, ty, Functions::Closure, SignedRepr::TwosComplement, &mut budget)
}

/// Memo for the type-directed decode, keyed `(heap pointer, type id)`.
///
/// **The key names the TYPE a word is read at, by structure.** `Memo::key` gives equal types one id.
/// Depth alone does not distinguish different types at one depth, and keying by node address would
/// decode a list held in two equal parts twice.
///
/// Only LIST and TUPLE values are memoized. A `Nat`/`Bool`/`Unit` leaf costs one construction, where an
/// entry costs a hash, a key and a clone.
///
/// **The table's total size is bounded too, and by the same unit `MAX_DECODE_NODES` counts.** Every
/// insert happens in the list arm's cons-up loop, one per `Cons` `spend` (see `MAX_DECODE_NODES`'s doc), or
/// at the end of the tuple arm, after its `Cons` `spend`s, and nothing else inserts — so the table can hold at most one entry per budget unit spent, roughly
/// 20,000,000 entries at the current constant, on the order of a gigabyte.
type TyMemo = HashMap<(u64, usize), Value>;

/// What one type-directed decode remembers: the lists and tuples it built, and in `walked` every cell
/// `decode_closure` has followed to nil. A program builds a closure once and may hold it in a list any
/// number of times, so walking its env at every occurrence would cost occurrences times env length,
/// and a list that fits the budget when read `Opaque` could run out of it under `Closure`. With
/// `walked`, each cell is walked once per decode, and each entry was paid for by its env step or its
/// function node, so the set cannot outgrow the budget.
struct Memo<'d> {
    lists: TyMemo,
    walked: HashSet<u64>,
    /// `key`'s namer, and the reader of the decode's named types. Every type it names is a node of the type the
    /// decode was called with, which outlives the decode, or a part of a definition it unfolded and keeps, as
    /// `TyIds` needs.
    unfold: Unfolder<'d>,
    /// The key of each `(type id, container depth)` pair met so far.
    keys: HashMap<(usize, usize), usize>,
    root: &'d Ty,
    track_depth: Option<bool>,
}

impl<'d> Memo<'d> {
    fn new(root: &'d Ty, defs: Option<&'d TyDefs>) -> Self {
        Memo {
            lists: TyMemo::new(),
            walked: HashSet::new(),
            unfold: Unfolder::new(defs),
            keys: HashMap::new(),
            root,
            track_depth: None,
        }
    }

    /// A memo hit skips the subtree's depth checks. Reuse across depths only when the root
    /// type already proves every path fits.
    fn key(&mut self, ty: &Ty, depth: usize) -> usize {
        let id = self.unfold.id(ty);
        // Defer the type walk until a memo key is needed: a zero-budget decode must not allocate.
        if !*self.track_depth.get_or_insert_with(|| !type_bounds_value_depth(self.root)) {
            return id;
        }
        let next = self.keys.len();
        *self.keys.entry((id, depth)).or_insert(next)
    }
}

/// What a type-directed decode holds fixed from its root down: the heap, how a `Ty::Fun` reads, and,
/// from an rxm run, the tags it gave each cell's head and tail (`trace::RxmCursor::heap_tags`).
#[derive(Clone, Copy)]
struct DecodeCx<'a> {
    heap: &'a [(u64, u64)],
    fns: Functions,
    tags: Option<&'a [(WordTag, WordTag)]>,
    signed: SignedRepr,
}

/// Type-directed decode of one word. `pub(crate)` because `tm::decode::decode_tape_ty_reason`
/// decodes the same `(word, heap)` pair off a set of TAPES and must not carry a second copy of THIS
/// decoder — a second budget/cycle-bound pair could silently disagree with this one. The
/// VALUE-directed sibling `decode_word` is not duplicated either, for the same reason: a finite
/// reference `Value` bounds TERMINATION and not COST — an `Rc`-shared one is a DAG, and walking it
/// expands the DAG back into a tree.
///
/// The spine cycle check and the node budget guard different failure modes:
///
/// - A list spine is visited in a loop: a chain longer than the heap has cells must have revisited one.
///   Descending into elements and fields charges container depth instead.
///   The spine length bounds cycles, not size: it says nothing about how much a single
///   acyclic decode may construct. **A cycle wins a `Mismatch` against its OWN spine's cost,
///   unconditionally** — matching `DecodeFailure`'s doc, which lists this arm's failure as `Mismatch`
///   with no qualification — because the `Ty::List` arm below walks the spine to completion (or to the
///   cycle bound) in a pass that decodes no head at all, BEFORE a second pass decodes any head of THAT
///   spine. Interleaving the two — decoding each head as it walked past it — would let a cyclic heap
///   whose OWN elements were themselves expensive to decode exhaust `budget` on an early, repeated
///   element before the cycle bound ever fired, and get misreported as `BudgetExhausted`. Separating
///   the passes closes that hazard: a cycle can never be starved by the cost of DECODING its own
///   spine's elements. Nor, since PASS 1 charges one unit per step (see `MAX_DECODE_NODES`'s doc on
///   why), can it be starved by the cost of WALKING them: PASS 1 does not use `?` on its own `spend` —
///   it records exhaustion and keeps walking, still bounded by `steps > heap.len()`, so the cycle
///   bound gets its chance to fire regardless of how little budget the walk itself has left. Only if
///   the walk reaches nil (or a memo hit) without ever tripping the cycle bound is the recorded
///   exhaustion reported.
///
///   **That guarantee does not reach a cycle sitting behind an expensive SIBLING.** If an earlier
///   element of an enclosing `List` — decoded first, in a separate call to this function — exhausts
///   `budget` to `0` before this cyclic `List` is ever reached, `decode_word_ty` returns
///   `BudgetExhausted` for THAT element and the whole decode fails there, via `?`, without this arm
///   ever running: the cycle is never walked, so it cannot "win" a `Mismatch` it never gets to claim.
///   A sibling that leaves `budget` merely LOW does not stop this arm from reaching its own cycle bound,
///   because PASS 1's own exhaustion, if any, is deferred until the walk finishes — so a cycle reached
///   with any amount of budget remaining, including exactly `0`, still wins its `Mismatch`.
///   `BudgetExhausted` answers instead only where the decode stops before that walk: at an earlier
///   sibling, or a value around the list, that exhausts `budget` or is past a limit on depth or types,
///   or at a cyclic list that is itself nested past `MAX_VALUE_DEPTH`.
/// - `budget` bounds SIZE. It is decremented once per constructed `Value` node (every `Nat`/`Bool`/
///   `Unit`/function leaf and every `Cons`), via `spend`; a memo hit (see `TyMemo`) returns a clone
///   of a node already paid for and spends nothing. Decode fails with `BudgetExhausted` once `budget`
///   would go negative.
///
///   **That collapses total spends to the memo's distinct-entry count, regardless of the order a
///   spine's heads arrive in.** Both PASS 1 and PASS 2 in the `Ty::List` arm below stop the instant they
///   reach a pointer already in the memo, not only at nil — so a spine first reached from a SHORTER
///   suffix is never re-walked once a longer head later runs into it; it stops there instead, the same
///   way it would at nil. A `(pointer, type, depth)` key is inserted only after a complete decode,
///   so future visits to it spend nothing. See `convergent_chains_walk_the_shared_tail_once` for the
///   convergent-spine case this closes, and
///   `a_nested_type_over_a_shared_spine_decodes_instead_of_refusing`'s doc for the increasing-order case
///   it also closes.
///
/// Both matter because `redextape run`'s `tm::decode::decode_tape_ty_file_reason` reads a heap AND a type from
/// a `.tm` FILE, where neither acyclicity nor a small size is something the compiler guaranteed. Only
/// `.tm` can actually present a cyclic heap: the `.rxm` heap is built exclusively by `Instr::Cons`,
/// which only ever appends a new cell and never mutates an existing one (see its match arm above), so
/// a cell can only reference cells that already existed before it — an `.rxm` heap is acyclic by
/// construction, and this guard exists for `.tm`'s hand-writable heap.
pub(crate) fn decode_word_ty(
    word: u64,
    heap: &[(u64, u64)],
    ty: &Ty,
    fns: Functions,
    signed: SignedRepr,
    budget: &mut usize,
) -> Result<Value, DecodeFailure> {
    let (root, defs) = crate::ty::peel(ty);
    let mut memo = Memo::new(root, defs);
    decode_word_ty_at(word, None, DecodeCx { heap, fns, tags: None, signed }, root, &mut memo, budget, 0)
}

/// `decode_word_ty`'s recursion, carrying the memo. Split out so the public path seeds one memo per
/// decode and every recursive call shares it.
/// `cx` is fixed for the whole decode, and `tag` (`word`'s, when `cx` has tags) is read only at a
/// `Ty::Fun`, whose answer no memo holds (`Memo::walked` holds cells), so a `(pointer, type)` key
/// still names one answer.
fn decode_word_ty_at(
    word: u64,
    tag: Option<WordTag>,
    cx: DecodeCx<'_>,
    ty: &Ty,
    memo: &mut Memo<'_>,
    budget: &mut usize,
    depth: usize,
) -> Result<Value, DecodeFailure> {
    match ty {
        Ty::Nat | Ty::Char => {
            spend(budget)?;
            Ok(Value::Nat(word))
        }
        Ty::Int => {
            spend(budget)?;
            Ok(Value::Int(decode_int(word, cx.signed)))
        }
        Ty::Bool => {
            // The mismatch check runs BEFORE `spend` — see `DecodeFailure`'s doc on why that ordering
            // is exactly the hazard this enum exists to sidestep, rather than something to "fix" by
            // reordering: tagging the reason here, at the point of detection, is what makes the
            // ordering harmless.
            let v = match word {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return Err(DecodeFailure::Mismatch),
            };
            spend(budget)?;
            Ok(v)
        }
        Ty::Unit => {
            spend(budget)?;
            Ok(Value::Unit)
        }
        // A `String` is its `List<Char>` in a word, so it reads as one, named by its own node: no
        // temporary `List<Char>` is built for `Memo::key` to name by address.
        Ty::List(_) | Ty::String => decode_list_at(word, cx, ty, memo, budget, depth),
        // EXACTLY `parts.len()` cells, part `i` read at `parts[i]`, then nil: a spine of any other
        // length is not a value of this type, so it is a `Mismatch` rather than a truncated read. The
        // spine is walked to its nil BEFORE any part is decoded, so a wrong length is never reported as
        // the budget an expensive part ran out of — the order the `List` arm keeps for the same reason.
        // Memoized as a list is, so a tuple held in two places decodes once and a DAG of tuples costs its
        // cells, not its logical size, which doubles with every two cells. No cycle pass: the walk is
        // bounded by the TYPE's width and recursion is into strictly smaller types. Charged as a list of
        // the same length is — a step, a `Cons` and the final `Nil` — so `MAX_DECODE_NODES`'s derivation holds.
        Ty::Tuple(parts) => decode_tuple_at(word, cx, ty, parts, memo, budget, depth),
        Ty::Fun(..) => match cx.fns {
            Functions::Opaque => decode_function(word, cx.heap, budget),
            Functions::Closure => decode_closure(word, tag, cx, &mut memo.walked, budget),
            Functions::Refuse => Err(DecodeFailure::Mismatch),
        },
        // A bare type variable stays refused under `Opaque` too: it names no shape to check the word
        // against. A `WithDefs` is only ever the root, which every entry point peels.
        Ty::Var(_) | Ty::WithDefs(..) => Err(DecodeFailure::Mismatch),
        Ty::Named(..) => decode_named_at(word, cx, ty, memo, budget, depth),
    }
}

// Keep container frames separate from dispatch so the depth limit fits a small debug stack.

/// `decode_word_ty_at`'s `List`/`String` arm.
#[inline(never)]
#[allow(clippy::too_many_lines)]
fn decode_list_at(
    word: u64,
    cx: DecodeCx<'_>,
    ty: &Ty,
    memo: &mut Memo<'_>,
    budget: &mut usize,
    depth: usize,
) -> Result<Value, DecodeFailure> {
    if depth >= MAX_VALUE_DEPTH {
        return Err(DecodeFailure::BudgetExhausted);
    }
    let elem = if let Ty::List(elem) = ty { elem.as_ref() } else { &Ty::Char };
    // This list has been decoded already, at this same type. Cloning a `Value::Cons(Rc, Rc)`
    // bumps two refcounts, so the hit SHARES rather than rebuilds — which is not a side effect
    // of memoizing, it is the point: this clone costs no `spend` at all, and (see `budget`'s own
    // bullet on `decode_word_ty`'s doc) that holds for a spine reached from ANY suffix, not only
    // its longest — the result is a DAG whose distinct-node count is exactly what the budget
    // measures.
    // Named only once the memo holds something, since naming allocates and an empty memo answers
    // nothing; no head of this arm is read at this type, so `None` misses only what it would.
    let key_ty = if memo.lists.is_empty() { None } else { Some(memo.key(ty, depth)) };
    if let Some(v) = key_ty.and_then(|k| memo.lists.get(&(word, k))) {
        return Ok(v.clone());
    }

    // PASS 1 — walk the spine, decoding no head and allocating nothing, charging one `spend`
    // per step (see `MAX_DECODE_NODES`'s doc on why). Falling out of the loop means the chain
    // never reached nil, i.e. it is cyclic — a `Mismatch`, checked to completion BEFORE any
    // head of this spine is decoded, so an expensive element of THIS SPINE can never let
    // `budget` run out first and hide the cycle behind a `BudgetExhausted`.
    //
    // The spend is NOT `?`-ed here. Exhaustion is recorded in `exhausted` and the walk keeps
    // going — still bounded by `steps > heap.len()`, so the extra work past exhaustion is at
    // most one more pass over the heap, paid once for the whole decode — so the cycle bound
    // still gets its chance to fire even after `budget` is gone. Only once the walk finishes
    // without finding a cycle (nil, or a memo hit) does `exhausted` get reported. That is what
    // makes the cycle win unconditionally: neither an expensive head of THIS spine (PASS 2 never
    // runs while PASS 1 is still walking) nor `budget` merely running low or out DURING the walk
    // itself can stop PASS 1 short of the cycle bound.
    let mut w = word;
    let mut steps: usize = 0;
    let mut exhausted = false;
    loop {
        // Nil, or a pointer already proven finite and acyclic by a completed decode. The
        // second exit is what keeps CONVERGENT chains linear: without it each spine that runs
        // into a shared tail re-walks the whole tail before the memo can answer.
        if w == 0 || key_ty.is_some_and(|k| memo.lists.contains_key(&(w, k))) {
            break;
        }
        if steps > cx.heap.len() {
            return Err(DecodeFailure::Mismatch); // the chain never reached nil: a cyclic heap
        }
        let Some(idx) = usize::try_from(w - 1).ok() else { return Err(DecodeFailure::Mismatch) };
        let Some(&(_, t)) = cx.heap.get(idx) else { return Err(DecodeFailure::Mismatch) };
        if !exhausted && spend(budget).is_err() {
            exhausted = true; // remember, but keep walking — the cycle bound still must fire
        }
        steps += 1;
        w = t;
    }
    if exhausted {
        return Err(DecodeFailure::BudgetExhausted);
    }

    // PASS 2 — the spine is confirmed finite and acyclic (or ends at a memo hit, which is
    // proven finite and acyclic by the completed decode that produced it), so decoding every
    // head and spending `budget` on it is honest. Each cell's POINTER is carried alongside its
    // decoded head, which costs 8 bytes per entry and is what lets the cons-up loop below
    // memoize every suffix rather than only the finished list.
    let mut cells: Vec<(u64, Value)> = Vec::new();
    let mut w = word;
    let base = loop {
        if w == 0 {
            spend(budget)?; // the Nil node — only charged when the spine itself reaches nil; a
            // spine that stops at a memo hit below builds no `Nil` of its own
            break Value::Nil;
        }
        if let Some(v) = key_ty.and_then(|k| memo.lists.get(&(w, k))) {
            break v.clone(); // the rest of this spine is already built
        }
        // These two checks are unreachable in practice: PASS 1 above walks this identical chain
        // over the same immutable heap first, so an invalid pointer is already a `Mismatch`
        // raised there, before PASS 2 ever sees it. They stay rather than get deleted as dead
        // code because they are what keeps this arm total if the two passes ever diverge. Both
        // passes stop at the same memo hit, so the two chains coincide. No `spend` here —
        // PASS 1 already charged this step (see `MAX_DECODE_NODES`'s doc); charging it again
        // would double-count.
        let Some(idx) = usize::try_from(w - 1).ok() else { return Err(DecodeFailure::Mismatch) };
        let Some(&(h, t)) = cx.heap.get(idx) else { return Err(DecodeFailure::Mismatch) };
        let head_tag = cx.tags.map(|tags| tags.get(idx).copied().unwrap_or_default().0);
        cells.push((w, decode_word_ty_at(h, head_tag, cx, elem, memo, budget, depth + 1)?));
        w = t;
    };

    let mut out = base;
    let key_ty = if cells.is_empty() { 0 } else { key_ty.unwrap_or_else(|| memo.key(ty, depth)) };
    for (ptr, h) in cells.into_iter().rev() {
        spend(budget)?; // each Cons node
        out = Value::Cons(Rc::new(h), Rc::new(out));
        // SUFFIX MEMOIZATION. `out` at this point is exactly the value of the list starting
        // at `ptr`, so recording it here — rather than recording only the finished list once
        // the loop ends — is what makes an aliased suffix a hit. `tails`'s m elements ARE the
        // m suffixes of one spine, so the first element's decode answers all the others.
        memo.lists.insert((ptr, key_ty), out.clone());
    }
    Ok(out)
}

/// `decode_word_ty_at`'s `Tuple` arm, `parts` being `ty`'s.
#[inline(never)]
fn decode_tuple_at(
    word: u64,
    cx: DecodeCx<'_>,
    ty: &Ty,
    parts: &[Ty],
    memo: &mut Memo<'_>,
    budget: &mut usize,
    depth: usize,
) -> Result<Value, DecodeFailure> {
    if depth >= MAX_VALUE_DEPTH {
        return Err(DecodeFailure::BudgetExhausted);
    }
    let key_ty = if memo.lists.is_empty() { None } else { Some(memo.key(ty, depth)) };
    if let Some(v) = key_ty.and_then(|k| memo.lists.get(&(word, k))) {
        return Ok(v.clone());
    }
    let mut cells: Vec<(usize, u64)> = Vec::with_capacity(parts.len());
    let mut w = word;
    for _ in parts {
        if w == 0 {
            return Err(DecodeFailure::Mismatch);
        }
        let Some(idx) = usize::try_from(w - 1).ok() else { return Err(DecodeFailure::Mismatch) };
        let Some(&(h, t)) = cx.heap.get(idx) else { return Err(DecodeFailure::Mismatch) };
        spend(budget)?;
        cells.push((idx, h));
        w = t;
    }
    if w != 0 {
        return Err(DecodeFailure::Mismatch);
    }
    let mut heads: Vec<Value> = Vec::with_capacity(parts.len());
    for (&(idx, h), part) in cells.iter().zip(parts) {
        let head_tag = cx.tags.map(|tags| tags.get(idx).copied().unwrap_or_default().0);
        heads.push(decode_word_ty_at(h, head_tag, cx, part, memo, budget, depth + 1)?);
    }
    spend(budget)?; // the Nil node
    let mut out = Value::Nil;
    for h in heads.into_iter().rev() {
        spend(budget)?; // each Cons node
        out = Value::Cons(Rc::new(h), Rc::new(out));
    }
    let key_ty = key_ty.unwrap_or_else(|| memo.key(ty, depth));
    memo.lists.insert((word, key_ty), out.clone());
    Ok(out)
}

/// `decode_word_ty_at`'s `Named` arm: a sum read by the tag in its first cell, a record by its fields, each at the
/// declaration's field types with `ty`'s arguments in.
#[inline(never)]
fn decode_named_at(
    word: u64,
    cx: DecodeCx<'_>,
    ty: &Ty,
    memo: &mut Memo<'_>,
    budget: &mut usize,
    depth: usize,
) -> Result<Value, DecodeFailure> {
    if depth >= MAX_VALUE_DEPTH {
        return Err(DecodeFailure::BudgetExhausted);
    }
    let unfolded = memo
        .unfold
        .unfold(ty, || {
            let idx = usize::try_from(word.checked_sub(1)?).ok()?;
            usize::try_from(cx.heap.get(idx)?.0).ok()
        })
        .map_err(|err| match err {
            UnfoldError::Mismatch => DecodeFailure::Mismatch,
            UnfoldError::Limit => DecodeFailure::BudgetExhausted,
        })?;
    let Ty::Tuple(parts) = &unfolded.cells else {
        return Err(DecodeFailure::Mismatch);
    };
    decode_tuple_at(word, cx, &unfolded.cells, parts, memo, budget, depth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::parser::parse;
    use crate::tm::lower_rxm::lower_rxm;
    use crate::tm::test_fixtures::{arithmetic_program, branch_program, head_of_tail_program};

    #[test]
    fn registers_round_trip_through_their_labels() {
        assert_eq!(reg_label(Reg::Rr), Some(0));
        assert_eq!(reg_label(Reg::Arg(0)), Some(1));
        assert_eq!(reg_label(Reg::Loc(0)), Some(2));
        // Each bank's largest labelled index, and the next one, whose label would pass `u32::MAX`.
        assert_eq!(reg_label(Reg::Arg(2_147_483_647)), Some(u32::MAX));
        assert_eq!(reg_label(Reg::Arg(2_147_483_648)), None);
        assert_eq!(reg_label(Reg::Loc(2_147_483_646)), Some(4_294_967_294));
        assert_eq!(reg_label(Reg::Loc(2_147_483_647)), None);
        for n in [0, 1, 7, 1_000_000] {
            for r in [Reg::Rr, Reg::Arg(n), Reg::Loc(n)] {
                assert_eq!(label_reg(reg_label(r).unwrap()), r);
            }
        }
        for l in (0..=1_000).chain([u32::MAX - 1, u32::MAX]) {
            assert_eq!(reg_label(label_reg(l)), Some(l), "label {l}");
        }
    }

    /// A flat `List<Nat>` over L cells spends exactly `3L + 1`: L spine steps, L `Nat` leaves, one `Nil`,
    /// L `Cons` nodes. Asserted as an EQUATION at more than one L, so a constant offset cannot pass it.
    ///
    /// This is the derivation `MAX_DECODE_NODES`'s doc states, and it is checked here rather than in
    /// `tests/` because the budget is a parameter of `decode_word_ty` and readable only from inside.
    #[test]
    fn a_flat_list_spends_exactly_three_per_cell_plus_one() {
        for l in [1_u64, 2, 7, 50] {
            // cons(1, cons(2, ... nil)): cell i is (i+1, i+2), last tail nil. Pointer 1 is the head.
            let heap: Vec<(u64, u64)> = (1..=l).map(|i| (i, if i == l { 0 } else { i + 1 })).collect();
            let ty = Ty::List(Box::new(Ty::Nat));
            let start = 1_000_usize;
            let mut budget = start;
            decode_word_ty(1, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
                .expect("flat list decodes");
            let spent = start - budget;
            assert_eq!(spent as u64, 3 * l + 1, "L={l}");
        }
    }

    /// A function is a leaf like a `Nat`, one unit for the node it builds, so a list of `L` functions
    /// costs the `3L + 1` a list of `L` numbers does, and one unit less is `BudgetExhausted`. The same
    /// heap typed under `Refuse` is the `Mismatch` the `_ty` decoders answer.
    #[test]
    fn a_function_leaf_spends_one_unit_like_every_leaf() {
        // [f, g]: two closure cells (tag, nil env) at 1 and 2, the list cells at 3 and 4.
        let heap = vec![(0, 0), (1, 0), (2, 0), (1, 3)];
        let ty = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))));
        let mut budget = 7;
        let v = decode_word_ty(4, &heap, &ty, Functions::Opaque, SignedRepr::TwosComplement, &mut budget)
            .expect("fits exactly");
        assert_eq!(budget, 0);
        let f = Rc::new(Value::Function);
        assert_eq!(v, Value::Cons(f.clone(), Rc::new(Value::Cons(f, Rc::new(Value::Nil)))));
        let mut short = 6;
        let failure = decode_word_ty(4, &heap, &ty, Functions::Opaque, SignedRepr::TwosComplement, &mut short);
        assert_eq!(failure, Err(DecodeFailure::BudgetExhausted));
        let mut budget = 7;
        assert_eq!(
            decode_word_ty(4, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget),
            Err(DecodeFailure::Mismatch)
        );
    }

    /// A function word's range check runs before `spend`, as every mismatch arm's does, so a bad word
    /// is `Mismatch` even with no budget left and only a good one reaches `BudgetExhausted`. The type
    /// decoder and the witness decoder agree on both.
    #[test]
    fn a_function_word_is_checked_before_the_budget_is_spent() {
        let heap = [(0, 0)];
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        for (word, want) in
            [(0, DecodeFailure::Mismatch), (2, DecodeFailure::Mismatch), (1, DecodeFailure::BudgetExhausted)]
        {
            assert_eq!(
                decode_word_ty(word, &heap, &fun, Functions::Opaque, SignedRepr::TwosComplement, &mut 0),
                Err(want),
                "type, word {word}"
            );
            assert_eq!(
                decode_word(word, &heap, &Value::Function, SignedRepr::TwosComplement, &mut 0),
                Err(want),
                "witness, word {word}"
            );
        }
    }

    /// The decode `run` reads a `.rxm` file's result with: a closure's word is the opaque function, and
    /// word 0 under a function type is the file's `Mismatch`. The plain `_reason` decode still refuses
    /// the closure.
    #[test]
    fn the_file_decode_reads_a_closure_and_blames_the_file_for_word_zero() {
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let (heap, made) = ([(3, 0)], [(WordTag::Value, WordTag::List)]); // cons(tag 3, nil)
        assert_eq!(decode_rxm_ty_file_reason(1, WordTag::List, &heap, &made, &fun), Ok(Value::Function));
        let closure = RxmOutcome { result: 1, heap: heap.to_vec() };
        assert_eq!(decode_rxm_ty_reason(&closure, &fun), Err(DecodeFailure::Mismatch));
        assert_eq!(decode_rxm_ty_file_reason(0, WordTag::List, &heap, &made, &fun), Err(DecodeFailure::Mismatch));
    }

    /// The tags a `.rxm` file's run gave its words: a function word must be made by `cons`, its cell's
    /// tag by `li` or arithmetic, and that cell's tail and every env cell's tail by `nil` or `cons`; a
    /// captured value may be made by anything. In a list the word's tag is its cell's head tag.
    #[test]
    fn a_file_function_must_be_made_as_a_compiled_closure_is() {
        use WordTag::{List as L, Value as V};
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let heap = [(7, 0), (0, 1)]; // an env cell (captured 7, nil), then a closure cell (tag 0, env)
        let read = |word_tag, made: [(WordTag, WordTag); 2]| decode_rxm_ty_file_reason(2, word_tag, &heap, &made, &fun);
        assert_eq!(read(L, [(V, L), (V, L)]), Ok(Value::Function));
        assert_eq!(read(L, [(WordTag::Box, L), (V, L)]), Ok(Value::Function), "a captured value's tag is not read");
        for (word_tag, made, what) in [
            (V, [(V, L), (V, L)], "the word made by li"),
            (L, [(V, L), (L, L)], "the closure's tag made by cons"),
            (L, [(V, L), (V, V)], "the env pointer made by li"),
            (L, [(V, V), (V, L)], "an env cell's tail made by li"),
        ] {
            assert_eq!(read(word_tag, made), Err(DecodeFailure::Mismatch), "{what}");
        }
        let list = Ty::List(Box::new(fun.clone()));
        let heap = [(0, 0), (1, 0)]; // a closure (tag 0, nil), then the list cell holding it
        let read = |head: WordTag| decode_rxm_ty_file_reason(2, L, &heap, &[(V, L), (head, L)], &list);
        assert_eq!(read(L), Ok(Value::Cons(Rc::new(Value::Function), Rc::new(Value::Nil))));
        assert_eq!(read(V), Err(DecodeFailure::Mismatch), "a head made by li where a function stands");
    }

    /// A closure held many times has its env walked once per decode, one unit per env step, while
    /// every occurrence still spends its function node. `[a, a, b]`: `a` captured two values, and
    /// `b`'s env is one more cell in front of `a`'s, so `b` walks only that cell.
    #[test]
    fn a_closure_env_is_walked_once_per_decode() {
        // Env cells 1 = (5, nil) and 2 = (6, 1); a = 3 = (tag 0, 2); env cell 4 = (7, 2); b = 5 = (tag 1, 4);
        // the list cells 6 = (a, 7), 7 = (a, 8), 8 = (b, nil).
        let heap = [(5, 0), (6, 1), (0, 2), (7, 2), (1, 4), (3, 7), (3, 8), (5, 0)];
        let ty = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))));
        let start = 100;
        let mut budget = start;
        decode_word_ty(6, &heap, &ty, Functions::Closure, SignedRepr::TwosComplement, &mut budget)
            .expect("three closures");
        // 3 spine steps, a's 2 env steps, b's 1, 3 function nodes, the nil and 3 cons nodes.
        assert_eq!(start - budget, 13);
    }

    /// The heap a `while` loop builds when each pass conses a row of 100 copies of one closure that
    /// captured ten values: a file `emit` writes and `run` must print. `rows` is the fewest at which
    /// walking the env once per element would spend more than `MAX_DECODE_NODES`; walked once per
    /// decode, it fits, through the tagged rxm decode and the tape one alike.
    #[test]
    #[ignore = "slow tier: over 1 s in a debug build; run via scripts/check-slow.sh"]
    fn a_list_holding_one_closure_many_times_decodes_within_the_budget() {
        use WordTag::{List as L, Value as V};
        let (k, r) = (10_usize, 100_usize);
        // Per row: r spine steps, r function nodes, r cons nodes, a nil, and the outer step and cons.
        let rows = (MAX_DECODE_NODES - 1) / (r * (k + 3) + 3) + 1;
        assert!(rows * (r * (k + 3) + 3) + 1 > MAX_DECODE_NODES, "walked per element, the env would not fit");
        assert!(rows * (r * 3 + 3) + 1 + k <= MAX_DECODE_NODES, "walked once, it must fit");
        let mut heap: Vec<(u64, u64)> = (1..=k as u64).map(|i| (i, i - 1)).collect(); // env cells
        heap.push((0, k as u64)); // the closure, tag 0
        let mut made = vec![(V, L); heap.len()];
        let f = heap.len() as u64;
        let mut outer = 0;
        for _ in 0..rows {
            let mut row = 0;
            for _ in 0..r {
                heap.push((f, row));
                row = heap.len() as u64;
            }
            heap.push((row, outer));
            outer = heap.len() as u64;
        }
        made.resize(heap.len(), (L, L));
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let ty = Ty::List(Box::new(Ty::List(Box::new(fun))));
        decode_rxm_ty_file_reason(outer, L, &heap, &made, &ty).expect("the rxm file decode");
        let mut budget = MAX_DECODE_NODES;
        decode_word_ty(outer, &heap, &ty, Functions::Closure, SignedRepr::TwosComplement, &mut budget)
            .expect("the tape decode");
    }

    /// What keeps the memo from outgrowing the budget: every memo entry is paid for by exactly one
    /// budget unit. Checked on the sharing fixture, where hits actually happen, and on
    /// `a_closure_env_is_walked_once_per_decode`'s `[a, a, b]`, where the env walk's do.
    #[test]
    fn every_memo_entry_is_paid_for_by_one_budget_unit() {
        // tails([1..m]) at a small m: inner cell i = (i, i+1); outer cell m+j = (j, next).
        let m = 6_u64;
        let mut heap: Vec<(u64, u64)> = (1..=m).map(|i| (i, if i == m { 0 } else { i + 1 })).collect();
        for j in 1..=m {
            heap.push((j, if j == m { 0 } else { m + j + 1 }));
        }
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let start = 100_000_usize;
        let mut budget = start;
        let mut memo = Memo::new(&ty, None);
        let cx = DecodeCx { heap: &heap, fns: Functions::Refuse, tags: None, signed: SignedRepr::TwosComplement };
        decode_word_ty_at(m + 1, None, cx, &ty, &mut memo, &mut budget, 0).expect("tails decodes");
        let spent = start - budget;
        // Every insert accompanies exactly one `spend` in the cons-up loop, and nothing else inserts, so
        // entries can never exceed units spent. The linear-vs-quadratic claim is not asserted here,
        // because `m` is too small for the O(m^2) a no-memo run would cost to cross a linear threshold;
        // it belongs to `convergent_chains_walk_the_shared_tail_once` and its increasing-order case,
        // which use thresholds a quadratic run actually exceeds.
        assert!(memo.lists.len() <= spent, "memo {} entries against {spent} units spent", memo.lists.len());
        let heap = [(5, 0), (6, 1), (0, 2), (7, 2), (1, 4), (3, 7), (3, 8), (5, 0)];
        let ty = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))));
        let (mut budget, mut memo) = (start, Memo::new(&ty, None));
        let cx = DecodeCx { heap: &heap, fns: Functions::Closure, tags: None, signed: SignedRepr::TwosComplement };
        decode_word_ty_at(6, None, cx, &ty, &mut memo, &mut budget, 0).expect("three closures");
        let (spent, entries) = (start - budget, memo.lists.len() + memo.walked.len());
        assert!(entries <= spent, "memo {entries} entries against {spent} units spent");
    }

    /// One cell read as two parts of one tuple, at two types: under `(List<Nat>, List<List<Nat>>)`, cell 1
    /// is `[0]` as part 0 and `[[]]` as part 1. The two reads sit at one depth, so a memo keyed by depth
    /// answers the second with the first's list; keyed by the type, each read is its own.
    #[test]
    fn a_shared_cell_decodes_at_each_tuple_parts_type() {
        // cell 1 = (0, nil); cell 2 = (cell 1, cell 3); cell 3 = (cell 1, nil).
        let heap = [(0, 0), (1, 3), (1, 0)];
        let ty = crate::ty::parse_ty("(List<Nat>, List<List<Nat>>)").unwrap();
        let mut budget = MAX_DECODE_NODES;
        let got =
            decode_word_ty(2, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget).expect("decodes");
        let list = |vs: Vec<Value>| vs.into_iter().rev().fold(Value::Nil, |t, h| Value::Cons(Rc::new(h), Rc::new(t)));
        assert_eq!(got, list(vec![list(vec![Value::Nat(0)]), list(vec![Value::Nil])]));
        // The other order of parts reads the cell the other way round first.
        let swapped = crate::ty::parse_ty("(List<List<Nat>>, List<Nat>)").unwrap();
        let mut budget = MAX_DECODE_NODES;
        let got = decode_word_ty(2, &heap, &swapped, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
            .expect("decodes");
        assert_eq!(got, list(vec![list(vec![Value::Nil]), list(vec![Value::Nat(0)])]));
    }

    /// A tuple held in two places decodes once, as a list does: each level of `t(k) = (t(k-1), t(k-1))` adds
    /// two cells while the value it names doubles, so a decode that paid for every logical pair would refuse,
    /// as too large, a DAG the reference prints. Memoized on `(pointer, type)`, it pays for each cell once.
    #[test]
    fn a_shared_tuple_decodes_once_per_cell_and_type() {
        let list = |vs: Vec<Value>| vs.into_iter().rev().fold(Value::Nil, |t, h| Value::Cons(Rc::new(h), Rc::new(t)));
        // t(0) = (1, 1): cell 1 = (1, nil), cell 2 = (1, cell 1). t(k): a cell (t(k-1), nil), then (t(k-1), it).
        let mut heap: Vec<(u64, u64)> = vec![(1, 0), (1, 1)];
        let mut ty = Ty::Tuple(vec![Ty::Nat, Ty::Nat]);
        let mut want = list(vec![Value::Nat(1), Value::Nat(1)]);
        for _ in 0..12 {
            let prev = u64::try_from(heap.len()).unwrap();
            heap.push((prev, 0));
            heap.push((prev, prev + 1));
            ty = Ty::Tuple(vec![ty.clone(), ty]);
            want = list(vec![want.clone(), want]);
        }
        let root = u64::try_from(heap.len()).unwrap();
        let mut budget = 100;
        let got = decode_word_ty(root, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget);
        assert_eq!(got, Ok(want), "a tuple DAG pays for its cells, not its logical pairs");
    }

    /// One list held in two parts of one type, `(List<Nat>, List<Nat>)`, is decoded once and shared, as
    /// it is when held twice in a `List<List<Nat>>`: the memo names the two parts' types alike. Keyed
    /// by each part's own node, the second part would decode the whole list again.
    #[test]
    fn equal_tuple_parts_share_one_decode() {
        // cells 1..=n: the list [0, ..., 0]; cell n+1 = (cell 1, cell n+2); cell n+2 = (cell 1, nil).
        let n: u64 = 100;
        let mut heap: Vec<(u64, u64)> = (1..=n).map(|i| (0, if i == n { 0 } else { i + 1 })).collect();
        heap.extend([(1, n + 2), (1, 0)]);
        let spent = |ty: &str| {
            let ty = crate::ty::parse_ty(ty).unwrap();
            let mut budget = MAX_DECODE_NODES;
            decode_word_ty(n + 1, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
                .expect("decodes");
            MAX_DECODE_NODES - budget
        };
        let one_list = 3 * usize::try_from(n).unwrap() + 1;
        assert_eq!(spent("List<List<Nat>>"), one_list + 2 + 1 + 2);
        assert_eq!(spent("(List<Nat>, List<Nat>)"), one_list + 2 + 1 + 2);
    }

    fn push_tuple(heap: &mut Vec<(u64, u64)>, first: u64, second: u64) -> u64 {
        heap.push((second, 0));
        heap.push((first, heap.len() as u64));
        heap.len() as u64
    }

    fn shared_list_in_nested_tuples(len: u64, layers: usize) -> (u64, Ty, Vec<(u64, u64)>) {
        let mut heap: Vec<_> = (1..=len).map(|i| (i, if i == len { 0 } else { i + 1 })).collect();
        let list = Ty::List(Box::new(Ty::Nat));
        let mut ty = list.clone();
        let mut word = 1;
        for _ in 0..layers {
            word = push_tuple(&mut heap, 1, word);
            ty = Ty::Tuple(vec![list.clone(), ty]);
        }
        (word, ty, heap)
    }

    #[test]
    fn a_shared_list_decodes_once_across_container_depths() {
        let (word, ty, heap) = shared_list_in_nested_tuples(70_000, 60);
        let mut budget = 3 * 70_000 + 1 + 5 * 60;
        assert!(decode_word_ty(word, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget).is_ok());
        assert_eq!(budget, 0, "one list and sixty tuples");
    }

    #[test]
    fn a_shared_list_is_walked_once_across_container_depths() {
        let (word, ty, heap) = shared_list_in_nested_tuples(100, 60);
        let (reached, walked) = crate::tm::decode::reached_cells(word, &ty, &heap);
        assert_eq!(reached.len(), heap.len());
        assert_eq!(walked, heap.len(), "one visit per list or tuple cell");
    }

    #[test]
    fn sharing_cannot_hide_a_string_beyond_the_container_limit() {
        let mut heap = vec![(97, 0), (1, 0)]; // "a", then ["a"]
        let list = Ty::List(Box::new(Ty::String));
        let mut word = 2;
        let mut ty = list.clone();
        for _ in 0..MAX_VALUE_DEPTH - 2 {
            word = push_tuple(&mut heap, 0, word);
            ty = Ty::Tuple(vec![Ty::Nat, ty]);
        }
        let root = push_tuple(&mut heap, 2, word);
        let mut budget = MAX_DECODE_NODES;
        let shallow_first = Ty::Tuple(vec![list.clone(), ty.clone()]);
        assert!(matches!(
            decode_word_ty(root, &heap, &shallow_first, Functions::Refuse, SignedRepr::TwosComplement, &mut budget),
            Err(DecodeFailure::BudgetExhausted)
        ));

        let deep_only = Ty::Tuple(vec![Ty::Nat, ty.clone()]);
        let (reached, _) = crate::tm::decode::reached_cells(root, &deep_only, &heap);
        assert!(!reached.contains(&0), "the string is past the limit");
        let root = push_tuple(&mut heap, word, 2);
        let deep_first = Ty::Tuple(vec![ty, list]);
        let (reached, _) = crate::tm::decode::reached_cells(root, &deep_first, &heap);
        assert!(reached.contains(&0), "the same string is reachable through the shallow path");
    }

    /// A spine one cell too long for its tuple type is a `Mismatch` even where part 0 alone would run
    /// the budget out: the length is checked before any part is decoded, so the file's fault is never
    /// reported as this tool's limit.
    #[test]
    fn a_wrong_length_is_a_mismatch_before_any_part_decodes() {
        // cells 1..=n: a list of n zeros; cells n+1..=n+3: a three-cell spine whose first head is it.
        let n: u64 = 1_000;
        let mut heap: Vec<(u64, u64)> = (1..=n).map(|i| (0, if i == n { 0 } else { i + 1 })).collect();
        heap.extend([(1, n + 2), (0, n + 3), (0, 0)]);
        let ty = crate::ty::parse_ty("(List<Nat>, Nat)").unwrap();
        let mut budget = 10;
        assert_eq!(
            decode_word_ty(n + 1, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget),
            Err(DecodeFailure::Mismatch)
        );
    }

    /// A tuple type reads exactly its parts' count of cells and then nil.
    #[test]
    fn a_tuple_reads_exactly_its_parts_then_nil() {
        // cell 1 = (7, cell 2); cell 2 = (8, cell 3); cell 3 = (9, nil).
        let heap = [(7, 2), (8, 3), (9, 0)];
        let read = |word: u64, ty: &str| {
            let mut budget = MAX_DECODE_NODES;
            decode_word_ty(
                word,
                &heap,
                &crate::ty::parse_ty(ty).unwrap(),
                Functions::Refuse,
                SignedRepr::TwosComplement,
                &mut budget,
            )
        };
        assert_eq!(read(2, "(Nat, Nat)"), Ok(Value::list_of_nats(&[8, 9])));
        assert_eq!(read(1, "(Nat, Nat, Nat)"), Ok(Value::list_of_nats(&[7, 8, 9])));
        assert_eq!(read(1, "(Nat, Nat)"), Err(DecodeFailure::Mismatch), "a third cell where nil should be");
        assert_eq!(read(2, "(Nat, Nat, Nat)"), Err(DecodeFailure::Mismatch), "nil where a third cell should be");
        assert_eq!(read(0, "(Nat, Nat)"), Err(DecodeFailure::Mismatch), "nil is no tuple");
        assert_eq!(read(4, "(Nat, Nat)"), Err(DecodeFailure::Mismatch), "a pointer past the heap");
        // Charged as a list of its length: a step, a part and a `Cons` per cell, and the `Nil`.
        let mut budget = 7;
        assert!(
            decode_word_ty(
                2,
                &heap,
                &crate::ty::parse_ty("(Nat, Nat)").unwrap(),
                Functions::Refuse,
                SignedRepr::TwosComplement,
                &mut budget
            )
            .is_ok()
        );
        assert_eq!(budget, 0);
        let mut budget = 6;
        assert_eq!(
            decode_word_ty(
                2,
                &heap,
                &crate::ty::parse_ty("(Nat, Nat)").unwrap(),
                Functions::Refuse,
                SignedRepr::TwosComplement,
                &mut budget
            ),
            Err(DecodeFailure::BudgetExhausted)
        );
    }

    /// CONVERGENT CHAINS — the case suffix memoization alone does not fix, and the reason PASS 1 needs a
    /// memo exit of its own.
    ///
    /// `k` distinct spines of length `p`, each ending by pointing into ONE shared tail of length `s`. The
    /// answer is right with or without the exit; only the work differs, so this asserts on units spent.
    /// Without the exit each spine re-walks the whole shared tail: `k * (p + s)`. With it, the tail is
    /// walked once: `k * p + s`, plus nodes.
    ///
    /// A second, unrelated shape shares this test because the same exit keeps it linear: an outer list
    /// whose heads are pointers `1, 2, ..., n` in INCREASING order, over cells `i = (i - 1, i - 1)` (see
    /// `a_nested_type_over_a_shared_spine_decodes_instead_of_refusing`'s doc for the FAVOURABLE order
    /// this one inverts). Head `j` misses `(j, elem)` — only shorter suffixes were recorded before it
    /// runs — so without this exit PASS 2 re-decodes `j` heads per outer step: `Sigma(2j+1) ~= n^2`
    /// spends on a `2n`-cell heap. With it, head `j` stops the instant it reaches `(j-1, elem)`, so
    /// every cell is walked once across the whole decode.
    #[test]
    fn convergent_chains_walk_the_shared_tail_once() {
        let (k, p, s) = (20_u64, 3_u64, 200_u64);
        // Cells 1..=s are the shared tail: cell i = (i, i+1), last tail nil.
        let mut heap: Vec<(u64, u64)> = (1..=s).map(|i| (i, if i == s { 0 } else { i + 1 })).collect();
        // Then k prefixes of length p, each running into pointer 1 (the shared tail's head).
        let mut starts = Vec::new();
        for c in 0..k {
            let base = s + c * p;
            starts.push(base + 1);
            for q in 0..p {
                let tail = if q == p - 1 { 1 } else { base + q + 2 };
                heap.push((7, tail)); // head value is arbitrary; `Ty::Nat` accepts any word
            }
        }
        // An outer list whose j-th head is the pointer to the j-th prefix.
        let outer_base = heap.len() as u64;
        for (j, st) in starts.iter().enumerate() {
            let j = j as u64;
            let tail = if j == k - 1 { 0 } else { outer_base + j + 2 };
            heap.push((*st, tail));
        }
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let start = 10_000_000_usize;
        let mut budget = start;
        decode_word_ty(outer_base + 1, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
            .expect("convergent chains decode");
        let spent = start - budget;
        // Without the PASS 1 exit this is >= k * s = 4,000 steps of re-walking alone. With it, the shared
        // tail is walked once, so total work is linear in the heap: 3 * (s + k * p + k) + change.
        let cells = s + k * p + k;
        assert!(spent < 4 * cells as usize, "spent {spent} for {cells} cells — the shared tail is being re-walked");

        // INCREASING-ORDER SPINE — see this test's doc for the shape. `n` inner cells at pointers
        // `1..=n` (cell i = (i - 1, i - 1)), plus a SEPARATE outer spine of `n` more cells whose j-th
        // head is pointer `j`, walked in increasing `j` order.
        let n = 200_u64;
        let mut heap2: Vec<(u64, u64)> = (1..=n).map(|i| (i - 1, i - 1)).collect();
        for j in 1..=n {
            heap2.push((j, if j == n { 0 } else { n + j + 1 }));
        }
        let ty2 = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let start2 = 1_000_000_usize;
        let mut budget2 = start2;
        decode_word_ty(n + 1, &heap2, &ty2, Functions::Refuse, SignedRepr::TwosComplement, &mut budget2)
            .expect("increasing-order spine decodes");
        let spent2 = start2 - budget2;
        // Without the exit this is ~Sigma(2j+1) = n^2 + 2n, quadratic in a 2n-cell heap. With it, every
        // cell is walked once, so total work is linear.
        let cells2 = 2 * n;
        assert!(
            spent2 < 4 * cells2 as usize,
            "spent {spent2} for {cells2} cells — increasing-order heads are being re-walked"
        );
    }

    #[test]
    fn decodes_nat_and_bool_by_expected_shape() {
        let o = RxmOutcome { result: 5, heap: vec![] };
        assert_eq!(decode_rxm_reason(&o, &Value::Nat(0)).ok(), Some(Value::Nat(5))); // shape only, not contents
        let t = RxmOutcome { result: 1, heap: vec![] };
        assert_eq!(decode_rxm_reason(&t, &Value::Bool(false)).ok(), Some(Value::Bool(true)));
        // The identical word `0` decodes differently under different expectations:
        let z = RxmOutcome { result: 0, heap: vec![] };
        assert_eq!(decode_rxm_reason(&z, &Value::Nat(9)).ok(), Some(Value::Nat(0)));
        assert_eq!(decode_rxm_reason(&z, &Value::Bool(true)).ok(), Some(Value::Bool(false)));
        assert_eq!(decode_rxm_reason(&z, &Value::Nil).ok(), Some(Value::Nil));
    }

    #[test]
    fn decodes_a_list_by_following_the_heap() {
        // heap encodes cons(1, cons(2, nil)); result points at the outer cell.
        let o = RxmOutcome { result: 2, heap: vec![(2, 0), (1, 1)] };
        assert_eq!(decode_rxm_reason(&o, &Value::list_of_nats(&[1, 2])).ok(), Some(Value::list_of_nats(&[1, 2])));
    }

    #[test]
    fn wrong_shape_decodes_to_none() {
        // A Bool word > 1 under a Bool expectation is not a valid bool.
        let bad = RxmOutcome { result: 7, heap: vec![] };
        assert_eq!(decode_rxm_reason(&bad, &Value::Bool(false)).ok(), None);
        // Non-first-class expectations never decode.
        let o = RxmOutcome { result: 0, heap: vec![] };
        assert_eq!(decode_rxm_reason(&o, &Value::Unit).ok(), None);
    }

    #[test]
    fn decode_rxm_ty_reason_matches_decode_rxm_reason() {
        use crate::ty::Ty;
        // Nat, Bool, and a list [1,2] via the heap; agree with the Value-directed decoder.
        let nat = RxmOutcome { result: 5, heap: vec![] };
        assert_eq!(decode_rxm_ty_reason(&nat, &Ty::Nat).ok(), Some(Value::Nat(5)));
        let b = RxmOutcome { result: 1, heap: vec![] };
        assert_eq!(decode_rxm_ty_reason(&b, &Ty::Bool).ok(), Some(Value::Bool(true)));
        let bad = RxmOutcome { result: 7, heap: vec![] };
        assert_eq!(decode_rxm_ty_reason(&bad, &Ty::Bool).ok(), None); // Bool word > 1 invalid
        let list = RxmOutcome { result: 2, heap: vec![(2, 0), (1, 1)] }; // cons(1, cons(2, nil))
        assert_eq!(decode_rxm_ty_reason(&list, &Ty::List(Box::new(Ty::Nat))).ok(), Some(Value::list_of_nats(&[1, 2])));
        let nil = RxmOutcome { result: 0, heap: vec![] };
        assert_eq!(decode_rxm_ty_reason(&nil, &Ty::List(Box::new(Ty::Nat))).ok(), Some(Value::Nil));

        // CROSS-CHECK against `decode_rxm_reason`: for each shared concrete case, feed `decode_rxm_reason` a witness
        // `Value` of the SAME shape as the `Ty` (`Ty::Nat` <-> `Value::Nat(0)`, `Ty::Bool` <->
        // `Value::Bool(false)`, `Ty::List(Nat)` <-> a `Value::list_of_nats` of the SAME LENGTH as the
        // outcome actually decodes to -- `decode_rxm_reason` is shape-directed by its `expected` argument, so
        // a length-2 outcome needs a length-2 witness and a nil (length-0) outcome needs
        // `Value::Nil`/`list_of_nats(&[])`) and assert the two decoders produce the identical
        // `Option<Value>` on identical `RxmOutcome`s.
        assert_eq!(decode_rxm_ty_reason(&nat, &Ty::Nat).ok(), decode_rxm_reason(&nat, &Value::Nat(0)).ok());
        assert_eq!(decode_rxm_ty_reason(&b, &Ty::Bool).ok(), decode_rxm_reason(&b, &Value::Bool(false)).ok());
        assert_eq!(decode_rxm_ty_reason(&bad, &Ty::Bool).ok(), decode_rxm_reason(&bad, &Value::Bool(false)).ok());
        assert_eq!(
            decode_rxm_ty_reason(&list, &Ty::List(Box::new(Ty::Nat))).ok(),
            decode_rxm_reason(&list, &Value::list_of_nats(&[0, 0])).ok() // same length (2) as the actual list
        );
        assert_eq!(
            decode_rxm_ty_reason(&nil, &Ty::List(Box::new(Ty::Nat))).ok(),
            decode_rxm_reason(&nil, &Value::list_of_nats(&[])).ok() // same length (0) == Value::Nil
        );
    }

    #[test]
    fn program_resolves_labels_to_code_indices() {
        let prog = Program { code: vec![Instr::Li(Reg::Rr, 7), Instr::Ret], labels: vec![("f".to_string(), 0)] };
        assert_eq!(prog.label_index("f"), Some(0));
        assert_eq!(prog.label_index("missing"), None);
    }

    /// `jump_targets` answers as `label_index` does for every instruction that names a label: the first
    /// of two labels of one name, one past the end, and an undefined one included.
    #[test]
    fn jump_targets_are_what_label_index_says() {
        let label = |name: &str| name.to_string();
        let prog = Program {
            code: vec![
                Instr::Jmp(label("twice")),
                Instr::Li(Reg::Rr, 1),
                Instr::Jz(Reg::Rr, label("end")),
                Instr::Call(label("twice")),
                Instr::Jmp(label("nowhere")),
                Instr::Halt,
            ],
            labels: vec![(label("twice"), 5), (label("end"), 9), (label("twice"), 1)],
        };
        assert_eq!(prog.jump_targets(), [Some(5), None, Some(9), Some(5), None, None]);
        for (instr, target) in prog.code.iter().zip(prog.jump_targets()) {
            if let Instr::Jz(_, l) | Instr::Jmp(l) | Instr::Call(l) = instr {
                assert_eq!(target, prog.label_index(l), "{instr:?}");
            }
        }
    }

    #[test]
    fn reg_and_instr_are_comparable() {
        assert_eq!(Reg::Loc(1), Reg::Loc(1));
        assert_ne!(Reg::Loc(1), Reg::Arg(1));
        assert_eq!(
            Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
            Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1))
        );
    }

    #[test]
    fn print_rxm_mapped_classifies_every_piece() {
        use crate::analysis::TokenClass;
        let prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Jz(Reg::Loc(0), "done".to_string()), Instr::Halt],
            labels: vec![("done".to_string(), 3)],
        };
        let (text, spans) = print_rxm_mapped(&prog);
        for (s, _) in &spans {
            assert!(s.end <= text.len(), "span {s:?} out of bounds for {} bytes", text.len());
            assert!(s.start < s.end, "zero-width span {s:?}");
        }
        // Spans must be ordered and non-overlapping.
        for w in spans.windows(2) {
            assert!(w[0].0.end <= w[1].0.start, "spans overlap or are unordered: {:?} then {:?}", w[0], w[1]);
        }
        // Pin the separators here rather than relying on the goldens below: swapping `\t` and `, `
        // leaves every span well-formed and every class correct, so only exact text catches it.
        assert_eq!(text, concat!("    li\tr0, #5\n", "    jz\tr0, done\n", "    halt\n", "done:\n"));

        // Assert the whole ordered sequence. A `named.contains(&("done", Label))` is satisfied by
        // EITHER occurrence — "done" is both the `jz` operand and the trailing label definition —
        // so it cannot tell a broken operand classification from a correct one while the unrelated
        // definition span is still right. And per-text checks say nothing at all about `#5`.
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        assert_eq!(
            named,
            vec![
                ("li", TokenClass::Mnemonic),
                ("r0", TokenClass::Register),
                (",", TokenClass::Punct),
                ("#5", TokenClass::Nat),
                ("jz", TokenClass::Mnemonic),
                ("r0", TokenClass::Register),
                (",", TokenClass::Punct),
                ("done", TokenClass::Label),
                ("halt", TokenClass::Mnemonic),
                ("done", TokenClass::Label),
                (":", TokenClass::Punct),
            ]
        );
    }

    #[test]
    fn print_rxm_mapped_is_a_stable_readable_listing() {
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 5),
                Instr::Call("sum".to_string()),
                Instr::Halt,
                Instr::Mov(Reg::Loc(0), Reg::Arg(0)),
                Instr::Bin(BinOp::Eq, Reg::Loc(1), Reg::Loc(0), Reg::Loc(0)),
                Instr::Jz(Reg::Loc(1), "rec".to_string()),
                Instr::Ret,
            ],
            labels: vec![("sum".to_string(), 3), ("rec".to_string(), 6)],
        };
        // Written with explicit `\t` rather than a literal tab: the separator is the thing under test,
        // and a literal tab here is indistinguishable from spaces on screen and liable to be
        // "helpfully" re-indented by an editor.
        let expected = concat!(
            "    li\ta0, #5\n",
            "    call\tsum\n",
            "    halt\n",
            "sum:\n",
            "    mov\tr0, a0\n",
            "    cmpeq\tr1, r0, r0\n",
            "    jz\tr1, rec\n",
            "rec:\n",
            "    ret\n",
        );
        assert_eq!(print_rxm_mapped(&prog).0, expected);
    }

    /// Several labels at ONE index print in `prog.labels` order, and a label one past the end still
    /// prints last. `print_rxm_mapped` buckets labels by index rather than rescanning, and a bucket
    /// filled in the wrong order would emit the same two names swapped — which nothing else here would
    /// catch, because every golden above has at most one label per index.
    #[test]
    fn labels_sharing_an_index_print_in_prog_labels_order() {
        let prog = Program {
            code: vec![Instr::Halt],
            labels: vec![("second".into(), 0), ("first".into(), 0), ("past_end".into(), 1)],
        };
        assert_eq!(print_rxm_mapped(&prog).0, "second:\nfirst:\n    halt\npast_end:\n");
    }

    #[test]
    fn print_rxm_mapped_golden_for_a_small_demo() {
        // A regression guard on lower_rxm's codegen + print_rxm_mapped's format. If either changes, re-capture
        // the expected string below (run the test, copy the `left` from the panic) — a deliberate re-bless.
        let (prog, ds) = parse("let x = 1; let y = x + x; y * 3");
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let rxm = print_rxm_mapped(&lower_rxm(&core).expect("lowers")).0;
        let expected = concat!(
            "    ili\tr0, #1\n",
            "    mov\tr2, r0\n",
            "    mov\tr3, r0\n",
            "    iadd\tr1, r2, r3\n",
            "    mov\tr4, r1\n",
            "    ili\tr5, #3\n",
            "    imul\trr, r4, r5\n",
            "    halt\n",
        );
        assert_eq!(rxm, expected);
    }

    fn run(prog: Program) -> RxmRun {
        run_rxm(&prog, DEFAULT_CAPS)
    }

    fn ran(prog: Program) -> u64 {
        match run(prog) {
            RxmRun::Ran(o) => o.result,
            other => panic!("expected Ran, got {other:?}"),
        }
    }

    #[test]
    fn evaluates_straight_line_arithmetic() {
        let prog = arithmetic_program();
        assert_eq!(ran(prog), 20);
    }

    #[test]
    fn subtraction_is_monus() {
        // rr = 3 - 5 = 0 (truncated)
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Li(Reg::Loc(1), 5),
                Instr::Bin(BinOp::Sub, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(ran(prog), 0);
    }

    #[test]
    fn jz_and_jmp_branch() {
        let prog = branch_program();
        assert_eq!(ran(prog), 20);
    }

    #[test]
    fn recursive_call_preserves_locals_across_the_call() {
        // sum(n) = if n==0 {0} else { n + sum(n-1) };  sum(5) == 15
        // a0 holds the argument; each activation copies it to r0 (a frame-saved local).
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 5),
                Instr::Call("sum".to_string()),
                Instr::Halt,
                // sum:
                Instr::Mov(Reg::Loc(0), Reg::Arg(0)), // r0 = n
                Instr::Li(Reg::Loc(1), 0),
                Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Jz(Reg::Loc(2), "rec".to_string()),
                Instr::Li(Reg::Rr, 0),
                Instr::Ret,
                // rec:
                Instr::Li(Reg::Loc(3), 1),
                Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Loc(0), Reg::Loc(3)), // a0 = n - 1
                Instr::Call("sum".to_string()),                                // rr = sum(n-1)
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr),         // n + sum(n-1)
                Instr::Ret,
            ],
            labels: vec![("sum".to_string(), 3), ("rec".to_string(), 9)],
        };
        assert_eq!(ran(prog), 15);
    }

    #[test]
    fn step_cap_stops_an_infinite_loop() {
        // loop: jmp loop
        let prog = Program { code: vec![Instr::Jmp("loop".to_string())], labels: vec![("loop".to_string(), 0)] };
        assert!(matches!(run_rxm(&prog, Caps { steps: 1000, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    #[test]
    fn huge_register_index_faults_instead_of_aborting() {
        // A `Reg::Loc(n)` in the millions must not drive `Vec::resize` into a multi-GB allocation
        // (whose failure would abort the process); the pre-run scan turns it into a fault.
        let prog = Program { code: vec![Instr::Li(Reg::Loc(2_000_000), 1), Instr::Halt], labels: vec![] };
        assert!(matches!(run(prog), RxmRun::Fault(_)));
    }

    #[test]
    fn stack_cap_stops_unbounded_recursion() {
        // f: call f  — each activation pushes a frame and never returns; the stack cap must stop it.
        let prog = Program { code: vec![Instr::Call("f".to_string())], labels: vec![("f".to_string(), 0)] };
        assert!(matches!(run_rxm(&prog, Caps { stack: 3, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    #[test]
    fn mem_cap_stops_crafted_self_recursion_before_it_can_abort() {
        // A legal-but-wide register bank (r1000, well under `MAX_REGISTERS`) makes every `Call`
        // clone a ~1000-word `locals` vector into the frame stack. Self-recursion through `f` would
        // otherwise accumulate that clone on every activation, and with a wide enough register run
        // the process out of memory long before the stack's frame-COUNT cap could fire. With a tiny
        // `mem` cap, this must return `HitCap` after only a handful of frames — fast, and without
        // ever approaching an abort.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(1000), 1),
                // f:
                Instr::Call("f".to_string()),
            ],
            labels: vec![("f".to_string(), 1)],
        };
        assert!(matches!(run_rxm(&prog, Caps { mem: 5000, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    #[test]
    fn heap_cap_stops_unbounded_cons() {
        // r0 = nil; r1 = cons(r0, r0); r2 = cons(r1, r1) — with `heap: 1`, the *second* `cons` must
        // be the one that hits the cap (the first is allowed to fill the sole heap slot).
        let prog = Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::Cons(Reg::Loc(1), Reg::Loc(0), Reg::Loc(0)),
                Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert!(matches!(run_rxm(&prog, Caps { heap: 1, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    #[test]
    fn builds_and_reads_a_list() {
        let prog = head_of_tail_program();
        assert_eq!(ran(prog), 2);
    }

    #[test]
    fn is_empty_distinguishes_nil_from_cons() {
        let prog = Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::IsEmpty(Reg::Rr, Reg::Loc(0)), // 1
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(ran(prog), 1);
    }

    #[test]
    fn head_of_nil_is_a_fault() {
        let prog = Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        };
        assert!(matches!(run(prog), RxmRun::Fault(_)));
    }

    #[test]
    fn dangling_list_pointer_faults_instead_of_panicking() {
        // A non-null pointer (5) into an empty heap must fault, not index out of bounds: `run_rxm` is
        // `pub` and must never panic on any `Program`, not just compiler-generated ones.
        let head_prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        };
        assert!(matches!(run(head_prog), RxmRun::Fault(_)));

        let tail_prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Tail(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        };
        assert!(matches!(run(tail_prog), RxmRun::Fault(_)));
    }

    #[test]
    fn box_alloc_get_and_set_roundtrip() {
        // b = box(7); r1 = box_get(b) == 7; box_set(b, 9); rr = box_get(b) == 9
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 7),
                Instr::Box(Reg::Loc(1), Reg::Loc(0)),    // r1 = box(7), pointer 1
                Instr::BoxGet(Reg::Loc(2), Reg::Loc(1)), // r2 = box_get(r1) = 7
                Instr::Li(Reg::Loc(3), 9),
                Instr::BoxSet(Reg::Loc(1), Reg::Loc(3)), // *r1 = 9 (in place)
                Instr::BoxGet(Reg::Rr, Reg::Loc(1)),     // rr = box_get(r1) = 9
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(ran(prog), 9);
    }

    #[test]
    fn boxes_get_sequential_pointers_and_are_independent() {
        // two boxes are distinct cells; setting one does not touch the other
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Box(Reg::Loc(1), Reg::Loc(0)), // r1 = box(3) -> ptr 1
                Instr::Li(Reg::Loc(2), 4),
                Instr::Box(Reg::Loc(3), Reg::Loc(2)), // r3 = box(4) -> ptr 2
                Instr::Li(Reg::Loc(4), 5),
                Instr::BoxSet(Reg::Loc(1), Reg::Loc(4)), // *r1 = 5
                Instr::BoxGet(Reg::Rr, Reg::Loc(3)),     // rr = box_get(r3) = 4 (unchanged)
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(ran(prog), 4);
    }

    #[test]
    fn box_get_of_null_handle_faults() {
        let prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 0), Instr::BoxGet(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        };
        assert!(matches!(run(prog), RxmRun::Fault(_)));
    }

    #[test]
    fn box_set_of_dangling_handle_faults() {
        // pointer 5 into an empty box store: fault, never index out of bounds
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 5),
                Instr::Li(Reg::Loc(1), 1),
                Instr::BoxSet(Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert!(matches!(run(prog), RxmRun::Fault(_)));
    }

    #[test]
    fn box_alloc_respects_the_allocation_cap() {
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 1),
                Instr::Box(Reg::Loc(1), Reg::Loc(0)),
                Instr::Box(Reg::Loc(2), Reg::Loc(0)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        // cap of 1 box allocation: the second Box hits the cap
        assert!(matches!(run_rxm(&prog, Caps { heap: 1, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    /// A heap whose chain never reaches nil must decode to `None`, not overflow the stack.
    ///
    /// Unreachable from the compiler (a cons cell's tail points only at an EARLIER cell, so every
    /// compiled chain is acyclic and terminates), but `tm::decode::decode_tape_ty` reads a heap that can
    /// come from a hand-written `.tm` file's initial HEAP tape — i.e. from untrusted input. The
    /// Value-directed `decode_rxm_reason` needs no such guard: it recurses on a finite reference `Value`.
    #[test]
    fn a_cyclic_heap_decodes_to_none_rather_than_overflowing() {
        use crate::ty::Ty;
        // Cell 1 = (7, 1): its tail points at itself.
        let o = RxmOutcome { result: 1, heap: vec![(7, 1)] };
        assert_eq!(decode_rxm_ty_reason(&o, &Ty::List(Box::new(Ty::Nat))).ok(), None);
        // A two-cell cycle: 1 -> 2 -> 1.
        let o2 = RxmOutcome { result: 1, heap: vec![(7, 2), (8, 1)] };
        assert_eq!(decode_rxm_ty_reason(&o2, &Ty::List(Box::new(Ty::Nat))).ok(), None);
    }

    /// The cycle guard must not change any acyclic answer. This test checks the HEADS, not just the
    /// length, so a reversed rebuild (which would still produce a 1000-element nil-terminated list)
    /// fails it.
    #[test]
    fn a_long_acyclic_list_still_decodes() {
        use crate::ty::Ty;
        // cell i (1-based) = (i, i-1), so the chain 1000 -> 999 -> … -> 1 -> nil.
        let heap: Vec<(u64, u64)> = (1..=1000u64).map(|i| (i, i - 1)).collect();
        let o = RxmOutcome { result: 1000, heap };
        let v = decode_rxm_ty_reason(&o, &Ty::List(Box::new(Ty::Nat))).expect("decodes");

        // Collect the HEADS, not just the length: a reversed rebuild would still produce a
        // 1000-element `Nil`-terminated list, so a length-only assertion cannot tell the two apart —
        // and "the cycle guard must not change any acyclic answer" is a claim about the VALUES.
        let mut heads = Vec::new();
        let mut cur = &v;
        while let Value::Cons(h, t) = cur {
            let Value::Nat(n) = &**h else { panic!("expected a Nat head, got {h:?}") };
            heads.push(*n);
            cur = t;
        }
        assert_eq!(cur, &Value::Nil, "the chain must terminate in nil");
        assert_eq!(heads, (1..=1000u64).rev().collect::<Vec<u64>>());
    }

    /// The spine loop bounds CYCLES — one step per heap cell. It does not bound the number of DISTINCT
    /// nodes a decode with no sharing must construct. For a `List<List<Nat>>` where every inner list is
    /// its own unshared cells, each of up to n spine steps decodes an inner list that walks up to n
    /// cells: O(n^2) nodes, and `MAX_TY_DEPTH` nesting makes it O(n^d).
    ///
    /// **This heap is not that case, and that is the point.** Every cell here doubles as the next OUTER
    /// spine pointer AND the root of an INNER list — the identical "one big shared spine" shape `tails`
    /// exhibits (see `tests/sharing_aware_decode.rs`), just self-referential instead of split across two
    /// halves. Without `TyMemo`, decoding inner list `q` would re-walk cells `q, q-1, ..., 1` from
    /// scratch on every outer step, for the O(n^2) total the first paragraph derives. With it, the outer
    /// spine's first step decodes inner list `n - 1` in full and records every one of its suffixes at
    /// the inner type, `List<Nat>`, so every later outer step's inner decode is a memo hit.
    /// Refusing this decode would be the WRONG answer — `MAX_DECODE_NODES` measures DISTINCT nodes, and
    /// this decode produces far fewer than n^2 of them — so the assertion below is on the correct VALUE,
    /// not on refusal.
    ///
    /// **That DISTINCT-nodes claim holds in general, not only for this test's own spine order.** This
    /// outer spine walks pointers `n → 1`, so it reaches every inner list at its LONGEST suffix first —
    /// the same favorable order `tails`-shaped input has, and on its own that order is enough for the
    /// collapse above. A spine reached from a SHORTER suffix first (heads arriving in INCREASING order)
    /// is the harder case: the passes must check the memo mid-spine, not only at the very top of the arm,
    /// or a later, longer head would re-walk and re-charge a suffix already recorded. Both passes stop
    /// the instant they reach a pointer already in the memo, not only at nil, so the same collapse holds
    /// for that order too — see `convergent_chains_walk_the_shared_tail_once`'s second case, which walks
    /// this identical heap shape in increasing order and pins the same distinct-node bound.
    #[test]
    fn a_nested_type_over_a_shared_spine_decodes_instead_of_refusing() {
        use crate::ty::Ty;
        // Every cell points at the previous one, so the SAME n cells serve as both the outer spine and
        // every inner list's suffixes — see this test's doc.
        let n = 6000u64;
        let heap: Vec<(u64, u64)> = (1..=n).map(|i| (i - 1, i - 1)).collect();
        let o = RxmOutcome { result: n, heap };
        let nested = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));

        // Independently-built expected value. Inner list `q` (the decode of pointer `q`) is
        // `[q-1, q-2, ..., 0]`, `q` elements long; the outer spine's `p`-th cell (p = n downto 1) heads
        // with inner list `p - 1`. Each inner list is built once and shared via `Rc`, the same suffix
        // sharing `tests/sharing_aware_decode.rs::tails_value` relies on.
        let mut inner_by_q: Vec<Rc<Value>> = vec![Rc::new(Value::Nil)]; // inner_by_q[0] = []
        for q in 1..n {
            let prev = Rc::clone(&inner_by_q[(q - 1) as usize]);
            inner_by_q.push(Rc::new(Value::Cons(Rc::new(Value::Nat(q - 1)), prev)));
        }
        let mut want = Value::Nil;
        for q in 0..n {
            want = Value::Cons(Rc::clone(&inner_by_q[q as usize]), Rc::new(want));
        }

        let got = decode_rxm_ty_reason(&o, &nested).ok();
        assert!(
            got == Some(want),
            "the (pointer, type) memo must decode this shared spine, not refuse it; mismatch omitted \
             here because at n={n} the two structures would Debug-format to on the order of n^2 \
             (~36,000,000) nodes"
        );
    }

    /// The budget must not reject legitimate decodes. A flat list well under the cap still decodes, and
    /// a modest nested one does too.
    #[test]
    fn the_node_budget_admits_legitimate_decodes() {
        use crate::ty::Ty;
        let heap: Vec<(u64, u64)> = (1..=1000u64).map(|i| (i, i - 1)).collect();
        let o = RxmOutcome { result: 1000, heap };
        assert!(decode_rxm_ty_reason(&o, &Ty::List(Box::new(Ty::Nat))).is_ok(), "a 1000-element list must decode");
        // A small nested case: 20 cells, List<List<Nat>> -> at most ~400 nodes.
        let heap: Vec<(u64, u64)> = (1..=20u64).map(|i| (i - 1, i - 1)).collect();
        let o = RxmOutcome { result: 20, heap };
        let nested = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        assert!(decode_rxm_ty_reason(&o, &nested).is_ok(), "a small nested list must still decode");
    }

    /// Pins the per-node accounting exactly, in both directions: a flat `List<Nat>` of `L` elements
    /// costs `3L + 1` units (L spine steps + L `Cons` + L `Nat` leaves + 1 `Nil`), so it must decode iff
    /// `3L + 1 <= MAX_DECODE_NODES`. `L` is chosen at that boundary — `(MAX_DECODE_NODES - 1) / 3` is
    /// the largest `L` for which `3L + 1` still fits, so it must decode; `L + 1` pushes `3L + 1` one
    /// past the budget, so it must not. Neither an over-count nor an under-count of what a step or node
    /// costs (e.g. charging only for `Cons`, not for `Nat` leaves or spine steps) could pass both
    /// assertions at once — unlike the nested-heap test above, which a same-order miscount could still
    /// slip past.
    ///
    /// Ignored by default: allocates ~`L` (~6,666,666) heap cells and ~`MAX_DECODE_NODES` (~20,000,000)
    /// `Value`s — three `Value`s per cell, per the `3L + 1` accounting above — which is slow under a
    /// debug build. Run explicitly, or via the slow tier (`scripts/check-slow.sh`).
    #[test]
    #[ignore = "slow tier: allocates ~MAX_DECODE_NODES values"]
    fn the_node_budget_boundary_is_exact() {
        use crate::ty::Ty;
        let l_ok = (MAX_DECODE_NODES as u64 - 1) / 3;
        let cost_ok = 3 * l_ok + 1;
        let cost_over = 3 * (l_ok + 1) + 1;
        assert!(cost_ok <= MAX_DECODE_NODES as u64, "sanity: l_ok must fit the budget");
        assert!(cost_over > MAX_DECODE_NODES as u64, "sanity: l_ok must be the largest such L");

        let heap: Vec<(u64, u64)> = (1..=l_ok).map(|i| (i, i - 1)).collect();
        let o = RxmOutcome { result: l_ok, heap };
        assert!(
            decode_rxm_ty_reason(&o, &Ty::List(Box::new(Ty::Nat))).is_ok(),
            "a {l_ok}-element list costs {cost_ok} <= MAX_DECODE_NODES and must decode"
        );

        let l_over = l_ok + 1;
        let heap: Vec<(u64, u64)> = (1..=l_over).map(|i| (i, i - 1)).collect();
        let o = RxmOutcome { result: l_over, heap };
        assert_eq!(
            decode_rxm_ty_reason(&o, &Ty::List(Box::new(Ty::Nat))).ok(),
            None,
            "a {l_over}-element list costs one unit over budget and must not decode"
        );
    }

    /// PASS 1 must confirm a cycle from the spine's SHAPE alone, decoding no heads — never by decoding
    /// heads as it walks (see `decode_word_ty`'s doc on why the two passes are separate). Pins that
    /// directly: a small 2-cell cycle (pointers 6 <-> 7) whose own head (pointer 1, shared by both
    /// cells) is a 5-element acyclic `List<Nat>` — 11 nodes to decode in full (5 `Cons` + 5 `Nat` + 1
    /// `Nil`) — against a `budget` of only 3, far below that. An interleaved implementation decodes that
    /// head on the very first spine step, exhausts `budget` partway through it, and never gets far
    /// enough into the spine walk to notice it never reaches nil — misreporting `BudgetExhausted`
    /// instead of `Mismatch`.
    ///
    /// Calls `decode_word_ty` directly rather than through `decode_rxm_ty_reason` (whose budget is
    /// always `MAX_DECODE_NODES`), specifically so `budget` can be made this small: the whole point is
    /// that the OWN-element hazard bites at any scale, so pinning it needs only a handful of heap cells
    /// rather than the ~10,000,000 `a_cyclic_sibling_wins_only_against_its_own_spines_cost` below needs
    /// to exceed the real budget.
    #[test]
    fn a_cyclic_heap_is_mismatch_even_when_its_own_head_is_expensive() {
        use crate::ty::Ty;
        let heap: Vec<(u64, u64)> = vec![
            (10, 2), // idx0 (ptr 1): the acyclic sub-list 10 -> 20 -> 30 -> 40 -> 50 -> nil
            (20, 3), // idx1 (ptr 2)
            (30, 4), // idx2 (ptr 3)
            (40, 5), // idx3 (ptr 4)
            (50, 0), // idx4 (ptr 5): tail nil
            (1, 7),  // idx5 (ptr 6): the cycle's first cell -- head -> the sub-list, tail -> ptr 7
            (1, 6),  // idx6 (ptr 7): the cycle's second cell -- tail -> ptr 6, closing the loop
        ];
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let mut budget = 3;
        assert_eq!(
            decode_word_ty(6, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget), // 6 = pointer to the cycle's first cell
            Err(DecodeFailure::Mismatch),
            "a cycle must win a Mismatch against its own spine's cost, however expensive its own head is"
        );
    }

    /// Counts bytes requested through the global allocator for one call below, so
    /// `budget_zero_allocates_nothing_at_any_nesting_depth` can measure what `decode_word_ty` commits
    /// BEFORE its budget can act, instead of inferring it from wall-clock time, which cannot show it.
    ///
    /// An integration test under `tests/` — a separate crate — is the shape `redextape-core/tests/
    /// viewmodel_contract.rs` already uses for exactly this technique, and says so in its own comment,
    /// but that shape cannot be used here: `decode_word_ty` is `pub(crate)` (see its doc for why:
    /// `tm::decode` must not carry a second copy of this decoder), so only code inside THIS crate can
    /// call it with a hand-picked `budget` — which is what the test below needs (`budget = 0`, never
    /// reachable through the public `decode_rxm_ty_reason`, whose budget is always `MAX_DECODE_NODES`).
    /// So the counter lives here instead, in this module's own `#[cfg(test)]` unit tests, and
    /// `#[global_allocator]` makes it install for `redextape-core`'s ENTIRE `--lib` unit test binary —
    /// every `#[cfg(test)] mod tests` in the crate, not just this file's — rather than the one
    /// integration-test binary `viewmodel_contract.rs` has to itself.
    ///
    /// A process-wide `AtomicUsize` would be exact under cargo-nextest (one OS process per test) but
    /// not under plain `cargo test`, which runs every non-`#[ignore]`d lib test against the SAME
    /// counter, so concurrent tests' allocations would land inside the before/after window.
    ///
    /// The counter is per-THREAD, not per-process, and that is safe for a reason narrower than "less
    /// sharing": `libtest`'s default parallel runner spawns a genuinely new OS thread for every
    /// `#[test]` function (bounded concurrency via `--test-threads`, not a reused pool), so two tests
    /// never share a THREAD even when they share a process. A `thread_local!` counter therefore reads
    /// exact under every runner this repository has: nextest's one-process-per-test makes it exact
    /// trivially, and plain `cargo test`'s many concurrent OS threads each carry their own
    /// zero-initialized counter that only this test's own thread ever touches — a concurrent test on a
    /// SIBLING thread cannot add to it no matter how much it allocates. Unlike a process-wide counter,
    /// this scoping does not depend on which runner is asking, so it stays crate-global
    /// (`#[global_allocator]` cannot be anything else) without the hazard.
    ///
    /// A DIFFERENT hazard this thread-local scoping does not close: libtest's own spawn hook — the
    /// closure that sets up each test's thread and clones its output-capture sink — runs on the PARENT
    /// thread, not the new test thread, so any allocation IT does lands in the parent thread's counter.
    /// Not live today: the only call this counter ever measures (`decode_word_ty`, from this file's own
    /// tests) spawns no thread of its own, so that hook never runs inside a measurement window. But a
    /// future measurement here that wrapped a call containing a `thread::spawn` would need to account
    /// for that hook's allocation too — a hazard different in kind from a concurrent test on a SIBLING
    /// thread, which this counter is genuinely immune to.
    struct CountingAlloc;

    thread_local! {
        static BYTES_ALLOCATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
            BYTES_ALLOCATED.with(|bytes| bytes.set(bytes.get() + layout.size()));
            unsafe { std::alloc::System.alloc(layout) }
        }

        // The default `GlobalAlloc::alloc_zeroed` (inherited if this arm is omitted) is
        // `self.alloc(layout)` followed by `write_bytes(.., 0, ..)`: it zeroes the memory itself
        // instead of asking the underlying allocator for zeroed pages, which loses `calloc`'s
        // zero-page fast path for every `vec![0; n]` in this binary's tests. Delegating to
        // `System::alloc_zeroed` restores that path; accounting is unaffected either way, since
        // both routes commit exactly `layout.size()` new bytes.
        unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
            BYTES_ALLOCATED.with(|bytes| bytes.set(bytes.get() + layout.size()));
            unsafe { std::alloc::System.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
            unsafe { std::alloc::System.dealloc(ptr, layout) }
        }

        // The default `GlobalAlloc::realloc` (inherited if this arm is omitted) is alloc-copy-dealloc:
        // it always allocates `new_size` fresh, copies the old bytes in, and frees the original, even
        // when the underlying allocator could have grown the same block in place. Routing through
        // `System::realloc` restores in-place growth, and counting only `new_size`'s excess over the
        // OLD layout's size (never the full `new_size`, which would recount bytes the block already
        // held) matches what `alloc`/`dealloc` count: bytes newly committed, not bytes moved.
        unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
            if let Some(grew_by) = new_size.checked_sub(layout.size()) {
                BYTES_ALLOCATED.with(|bytes| bytes.set(bytes.get() + grew_by));
            }
            unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAlloc = CountingAlloc;

    /// Pins that at `budget = 0` the `Ty::List` arm must allocate NOTHING before the first `spend`
    /// anywhere in the call can even run, at any nesting depth — `cells` grows lazily and nothing
    /// buffers the spine's WORDS ahead of decoding them. `budget = 0` makes that first `spend` fail
    /// immediately, so whatever the allocator saw during the call is exactly what was committed before
    /// the budget could act.
    ///
    /// The heap is a single `l`-cell acyclic spine where EVERY cell's head word repoints at the spine's
    /// own start — "one big shared spine", so decoding any head at any nesting level re-walks the SAME
    /// `l` cells. `ty` nests that spine 4 levels deep (`List<List<List<List<Nat>>>>`). Collecting the
    /// spine's head WORDS into a `Vec<u64>` before decoding any of them would allocate one such `Vec`,
    /// sized to the FULL spine, PER nesting level, all before `budget = 0` ever gets to refuse anything:
    /// roughly `4 * l * 8` bytes for `l = 20,000`, around 640KB, decisively over the bound below. The
    /// arm allocates zero regardless of `l` or nesting depth.
    ///
    /// The bound is `assert_eq!(.., 0)`, not a generous margin, because the counter is exact (see
    /// `CountingAlloc`'s doc): a `thread_local!` counter cannot see a concurrent test's allocation, so
    /// there is no foreign noise left to leave headroom FOR. What remains is only whether THIS call
    /// allocates, and tracing it settles that exactly — PASS 1 counts without allocating, PASS 2's
    /// `cells` is `Vec::new()` (no allocation until a first successful push), and at `budget = 0` the
    /// first `spend` anywhere in the call — reached by recursing to the innermost `Ty::Nat`, before
    /// `cells.push` on any level ever returns — fails via `?` before any `Vec` grows or any `Cons`
    /// node's `Rc::new` runs.
    #[test]
    fn budget_zero_allocates_nothing_at_any_nesting_depth() {
        use crate::ty::Ty;
        let l: u64 = 20_000;
        // Every cell's head repoints at the spine's own start (`l`); tail counts down to nil, same
        // acyclic shape as `a_long_acyclic_list_still_decodes` above.
        let heap: Vec<(u64, u64)> = (1..=l).map(|i| (l, i - 1)).collect();
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))))))));

        let before = BYTES_ALLOCATED.with(std::cell::Cell::get);
        let mut budget = 0;
        let result = decode_word_ty(l, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget);
        let bytes_used = BYTES_ALLOCATED.with(std::cell::Cell::get) - before;

        assert_eq!(result, Err(DecodeFailure::BudgetExhausted), "budget = 0 must fail on the very first spend");
        assert_eq!(
            bytes_used, 0,
            "decoding at budget = 0 must allocate nothing before the first spend can act, got {bytes_used} bytes"
        );
    }

    /// The doc comment above (and `redextape-cli/README.md`) claims only that a cycle wins a
    /// `Mismatch` against ITS OWN spine's cost, never unconditionally: reached behind a SIBLING that
    /// alone exhausts `budget`, the same cyclic heap is never even walked, and the failure is
    /// `BudgetExhausted` instead. Pins that with one heap holding both an expensive, acyclic
    /// `List<Nat>` (one element over the `3L + 1` boundary `the_node_budget_boundary_is_exact` derives,
    /// on its own) and a cyclic `List<Nat>` (a single self-referencing cell), assembled into a
    /// two-element `List<List<Nat>>` both ways: the two orderings differ ONLY in which element is
    /// decoded first, and that alone flips the reported `DecodeFailure`.
    ///
    /// Ignored by default: same scale as `the_node_budget_boundary_is_exact` above, for the same
    /// reason — the expensive sibling alone needs ~6,666,667 heap cells to exceed the budget.
    #[test]
    #[ignore = "slow tier: allocates ~6,666,667 heap cells"]
    fn a_cyclic_sibling_wins_only_against_its_own_spines_cost() {
        use crate::ty::Ty;
        // The `3L + 1` boundary `the_node_budget_boundary_is_exact` derives: `l_ok` is the largest `L`
        // for which `3L + 1` still fits `MAX_DECODE_NODES`, so `l_ok + 1` is one element past it — "one
        // element over budget, alone" for the expensive sibling below.
        let l_ok = (MAX_DECODE_NODES as u64 - 1) / 3;
        let l_over = l_ok + 1;

        // The expensive, acyclic sibling: a flat `List<Nat>` of `l_over` elements, same construction
        // as `the_node_budget_boundary_is_exact`'s over-budget case. Its own pointer is `l_over`.
        let mut heap: Vec<(u64, u64)> = (1..=l_over).map(|i| (i, i - 1)).collect();
        let expensive_ptr = l_over;

        // The cyclic sibling: one cell whose tail points at itself, same shape as
        // `a_cyclic_heap_decodes_to_none_rather_than_overflowing`'s first case.
        heap.push((7, heap.len() as u64 + 1));
        let cyclic_ptr = heap.len() as u64;

        // Append the two-element outer spine (`cons(first, cons(second, nil))`) to a COPY of the
        // shared heap, so the two orderings below are otherwise identical.
        let build_outer = |mut heap: Vec<(u64, u64)>, first: u64, second: u64| -> RxmOutcome {
            heap.push((second, 0)); // second element, tail nil
            let second_cell = heap.len() as u64;
            heap.push((first, second_cell)); // first element, tail -> second cell
            let top = heap.len() as u64;
            RxmOutcome { result: top, heap }
        };

        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));

        let cycle_first = build_outer(heap.clone(), cyclic_ptr, expensive_ptr);
        assert_eq!(
            decode_rxm_ty_reason(&cycle_first, &ty),
            Err(DecodeFailure::Mismatch),
            "decoded first, the cyclic element must win its own Mismatch before the expensive sibling ever runs"
        );

        let cycle_behind_expensive = build_outer(heap, expensive_ptr, cyclic_ptr);
        assert_eq!(
            decode_rxm_ty_reason(&cycle_behind_expensive, &ty),
            Err(DecodeFailure::BudgetExhausted),
            "decoded first, the expensive sibling exhausts the budget before the cyclic element is ever reached"
        );
    }

    #[test]
    fn validate_accepts_a_lowered_program() {
        let prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 1), Instr::Jmp("done".to_string()), Instr::Halt],
            labels: vec![("done".to_string(), 2)],
        };
        assert_eq!(prog.validate(), Vec::<String>::new());
    }

    #[test]
    fn validate_flags_an_undefined_jump_target() {
        let prog = Program { code: vec![Instr::Jmp("nowhere".to_string())], labels: Vec::new() };
        let errs = prog.validate();
        assert!(errs.iter().any(|e| e.contains("nowhere")), "{errs:?}");
    }

    /// Every jumping instruction, not just `Jmp` — the defect this exists to catch is a typo, and a
    /// typo is as likely in a `jz` or a `call`.
    #[test]
    fn validate_flags_undefined_targets_of_jz_and_call() {
        let prog = Program {
            code: vec![Instr::Jz(Reg::Rr, "a".to_string()), Instr::Call("b".to_string())],
            labels: Vec::new(),
        };
        let errs = prog.validate();
        assert!(errs.iter().any(|e| e.contains('a')), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains('b')), "{errs:?}");
    }

    #[test]
    fn validate_flags_a_register_over_the_cap() {
        let prog = Program { code: vec![Instr::Nil(Reg::Loc(MAX_REGISTERS))], labels: Vec::new() };
        let errs = prog.validate();
        assert!(errs.iter().any(|e| e.contains("register")), "{errs:?}");
    }

    /// `label_index` takes the first match, so a duplicate is silently shadowed rather than reported.
    #[test]
    fn validate_flags_a_duplicate_label_name() {
        let prog =
            Program { code: vec![Instr::Halt, Instr::Halt], labels: vec![("f".to_string(), 0), ("f".to_string(), 1)] };
        let errs = prog.validate();
        assert!(errs.iter().any(|e| e.contains("duplicate")), "{errs:?}");
    }

    /// `String` admits names the form cannot represent. This is the rxm counterpart of
    /// `Machine::validate`'s `name_representable` check.
    #[test]
    fn validate_flags_an_unrepresentable_label_name() {
        for bad in ["", "two words", "colon:", "semi;colon", "com,ma"] {
            let prog = Program { code: vec![Instr::Halt], labels: vec![(bad.to_string(), 0)] };
            let errs = prog.validate();
            assert!(!errs.is_empty(), "`{bad}` must be rejected as a label name");
        }
    }

    /// The printer drops these silently. Validation is what makes the loss loud.
    #[test]
    fn validate_flags_a_label_index_past_the_end() {
        let prog = Program { code: vec![Instr::Halt], labels: vec![("far".to_string(), 2)] };
        let errs = prog.validate();
        assert!(errs.iter().any(|e| e.contains("far")), "{errs:?}");
        // One past the end is legal — the printer emits it, and a trailing skip target needs it.
        let ok = Program { code: vec![Instr::Halt], labels: vec![("end".to_string(), 1)] };
        assert_eq!(ok.validate(), Vec::<String>::new());
    }

    #[test]
    fn the_header_prints_before_the_listing() {
        let prog = Program { code: vec![Instr::Li(Reg::Rr, 7), Instr::Halt], labels: Vec::new() };
        let h = RxmHeader { result: Ty::Nat };
        let text = print_rxm_with(&prog, &h);
        assert!(text.starts_with("result Nat\n\n"), "header then a blank line, got:\n{text}");
        assert!(text.ends_with(&print_rxm_mapped(&prog).0), "the listing follows unchanged");
    }

    /// The whole point of the optional model: adding a header must not perturb the listing's bytes.
    #[test]
    fn the_listing_is_byte_identical_with_and_without_a_header() {
        let prog = Program {
            code: vec![Instr::Li(Reg::Loc(0), 1), Instr::Jmp("done".to_string()), Instr::Halt],
            labels: vec![("done".to_string(), 2)],
        };
        let bare = print_rxm_mapped(&prog).0;
        let headered = print_rxm_with(&prog, &RxmHeader { result: Ty::Bool });
        assert_eq!(headered.strip_prefix("result Bool\n\n"), Some(bare.as_str()));
    }

    /// A type is its own header, a function's included; a free variable is written as `Nat`, under lists and
    /// in a function too; a type that nests past `MAX_TY_DEPTH` has none.
    #[test]
    fn a_header_names_every_value_type_and_grounds_a_free_variable() {
        let list = |t: Ty| Ty::List(Box::new(t));
        let header = |ty: Ty| RxmHeader::for_type(&ty).map(|h| h.result);
        for ty in [Ty::Nat, Ty::Bool, Ty::Unit, list(Ty::Nat), list(list(Ty::Bool))] {
            assert_eq!(header(ty.clone()), Some(ty));
        }
        assert_eq!(header(Ty::Var(0)), Some(Ty::Nat));
        assert_eq!(header(list(Ty::Var(1))), Some(list(Ty::Nat)));
        assert_eq!(header(list(list(Ty::Var(2)))), Some(list(list(Ty::Nat))));
        let succ = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        assert_eq!(header(succ.clone()), Some(succ.clone()));
        assert_eq!(header(list(Ty::Fun(vec![Ty::Var(0)], Box::new(Ty::Var(0))))), Some(list(succ)));
        let nested = |depth: usize| (0..depth).fold(Ty::Nat, |t, _| list(t));
        assert!(header(nested(crate::ty::MAX_TY_DEPTH)).is_some());
        assert_eq!(header(nested(crate::ty::MAX_TY_DEPTH + 1)), None);
        let curried = |depth: usize| (0..depth).fold(Ty::Var(0), |t, _| Ty::Fun(vec![Ty::Nat], Box::new(t)));
        assert!(header(curried(crate::ty::MAX_TY_DEPTH)).is_some());
        assert_eq!(header(curried(crate::ty::MAX_TY_DEPTH + 1)), None);
    }

    #[test]
    fn a_list_result_prints_through_ty_show() {
        let prog = Program { code: vec![Instr::Halt], labels: Vec::new() };
        let h = RxmHeader { result: Ty::List(Box::new(Ty::Nat)) };
        assert!(print_rxm_with(&prog, &h).starts_with("result List<Nat>\n"));
    }

    /// Spans must cover the header too, and by construction rather than by re-scanning.
    #[test]
    fn the_headered_printer_classifies_its_own_directive() {
        use crate::analysis::TokenClass as C;
        let prog = Program { code: vec![Instr::Halt], labels: Vec::new() };
        let (text, spans) = print_rxm_with_mapped(&prog, &RxmHeader { result: Ty::Nat });
        // Every span must name the bytes it claims.
        for (span, _) in &spans {
            assert!(span.end <= text.len(), "span past end of text");
        }
        assert!(spans.iter().any(|(s, c)| *c == C::Keyword && &text[s.start..s.end] == "result"));
        assert!(spans.iter().any(|(s, c)| *c == C::Ident && &text[s.start..s.end] == "Nat"));
    }

    /// A function-typed `result` is classified a span per part, as the grammar parses it: each type name
    /// `Ident`, each bracket, `,` and `->` `Punct`.
    #[test]
    fn a_function_typed_result_is_classified_a_span_per_part() {
        use crate::analysis::TokenClass as C;
        let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
        let prog = Program { code: vec![Instr::Halt], labels: Vec::new() };
        let result = Ty::List(Box::new(fun(vec![fun(vec![Ty::Nat], Ty::Nat), Ty::Bool], fun(vec![], Ty::Unit))));
        let (text, spans) = print_rxm_with_mapped(&prog, &RxmHeader { result });
        assert!(text.starts_with("result List<((Nat) -> Nat, Bool) -> () -> Unit>\n"), "{text}");
        let named: Vec<(&str, C)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        assert_eq!(
            &named[..19],
            &[
                ("result", C::Keyword),
                ("List", C::Ident),
                ("<", C::Punct),
                ("(", C::Punct),
                ("(", C::Punct),
                ("Nat", C::Ident),
                (")", C::Punct),
                ("->", C::Punct),
                ("Nat", C::Ident),
                (",", C::Punct),
                ("Bool", C::Ident),
                (")", C::Punct),
                ("->", C::Punct),
                ("(", C::Punct),
                (")", C::Punct),
                ("->", C::Punct),
                ("Unit", C::Ident),
                (">", C::Punct),
                ("halt", C::Mnemonic),
            ]
        );
    }

    /// `Tree`'s declarations, as a header carries them: the type every named-value test below reads at.
    fn tree() -> Ty {
        crate::ty::declared("Tree", &["enum Tree { Leaf, Node(Tree, Nat, Tree) }"])
    }

    /// `Node(Leaf, 3, Leaf)` laid out as compiled code lays out a sum, `$cons(tag, fields)`: `Leaf` is the one-cell
    /// list `[0]` at 1, and the node the list `[1, leaf, 3, leaf]` at 5.
    const NODE: [(u64, u64); 5] = [(0, 0), (1, 0), (3, 2), (1, 3), (1, 4)];

    #[test]
    fn a_sum_decodes_by_its_tag_and_its_variant_fields() {
        let mut budget = MAX_DECODE_NODES;
        let v = decode_word_ty(5, &NODE, &tree(), Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
            .expect("a tree");
        let leaf = Rc::new(Value::Cons(Rc::new(Value::Nat(0)), Rc::new(Value::Nil)));
        let fields = Value::Cons(
            leaf.clone(),
            Rc::new(Value::Cons(Rc::new(Value::Nat(3)), Rc::new(Value::Cons(leaf, Rc::new(Value::Nil))))),
        );
        assert_eq!(v, Value::Cons(Rc::new(Value::Nat(1)), Rc::new(fields)));
        assert_eq!(crate::value::format_value_capped(&v, &tree(), 1_000).as_deref(), Some("Node(Leaf, 3, Leaf)"));
        let run = RxmOutcome { result: 5, heap: NODE.to_vec() };
        assert_eq!(decode_rxm_ty_reason(&run, &tree()), Ok(v));
    }

    /// A tag past the last variant, a variant given a field too many or too few, and a word that is no cell are each
    /// the file's fault, never this tool's.
    #[test]
    fn a_bad_tag_or_field_count_is_a_mismatch() {
        let mut bad_tag = NODE;
        bad_tag[4].0 = 2;
        let mut extra = NODE;
        extra[0] = (0, 2); // `Leaf` with a field: `[0, leaf]`
        let mut short = NODE;
        short[2] = (3, 0); // `Node(leaf, 3)`
        for (heap, word) in [(bad_tag, 5), (extra, 5), (short, 5), (NODE, 0), (NODE, 9)] {
            let mut budget = MAX_DECODE_NODES;
            assert_eq!(
                decode_word_ty(word, &heap, &tree(), Functions::Refuse, SignedRepr::TwosComplement, &mut budget),
                Err(DecodeFailure::Mismatch),
                "{heap:?} at {word}"
            );
        }
    }

    /// A generic declaration decodes at its argument: `Option<(Nat, Bool)>`'s field is the pair.
    #[test]
    fn a_generic_sum_decodes_its_field_at_the_argument() {
        let ty = crate::ty::declared("Option<(Nat, Bool)>", &["enum Option<T> { None, Some(T) }"]);
        // `Some((4, true))`: the pair `[4, 1]` at 2, then `[1, pair]` at 4.
        let heap = [(1, 0), (4, 1), (2, 0), (1, 3)];
        let mut budget = MAX_DECODE_NODES;
        let v =
            decode_word_ty(4, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget).expect("decodes");
        assert_eq!(crate::value::format_value_capped(&v, &ty, 1_000).as_deref(), Some("Some((4, true))"));
    }

    /// `S(... S(Z) ...)` with `n` `S`s, as a heap: `Z` at 1, each `S` two cells on.
    fn peano(n: u64) -> (u64, Vec<(u64, u64)>) {
        let mut heap = vec![(0, 0)];
        let mut at = 1;
        for _ in 0..n {
            heap.push((at, 0)); // the field list `[inner]`
            heap.push((1, heap.len() as u64)); // `[1, inner]`
            at = heap.len() as u64;
        }
        (at, heap)
    }

    /// `MAX_VALUE_DEPTH` named values on one path decode, the outermost counted, and one more is this tool's limit,
    /// not the file's fault. On a 2 MiB thread, so the recursion the cap bounds is shown to fit a small stack.
    #[test]
    fn named_values_nest_to_max_value_depth_on_a_small_stack() {
        let worker = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(|| {
                let ty = crate::ty::declared("N", &["enum N { Z, S(N) }"]);
                let read = |n: u64| {
                    let (word, heap) = peano(n);
                    let mut budget = MAX_DECODE_NODES;
                    let decoded =
                        decode_word_ty(word, &heap, &ty, Functions::Refuse, SignedRepr::TwosComplement, &mut budget)
                            .map(|_| ());
                    let lights_leaf = crate::viewmodel::reached_by_ty(word, &ty, &heap).contains(&0);
                    (decoded, lights_leaf)
                };
                let deepest = crate::value::MAX_VALUE_DEPTH as u64 - 1;
                (read(deepest), read(deepest + 1))
            })
            .expect("spawns");
        let (fits, past) = worker.join().expect("no stack overflow");
        assert_eq!(fits, (Ok(()), true));
        assert_eq!(past, (Err(DecodeFailure::BudgetExhausted), false));
    }

    #[test]
    fn decode_int_distinguishes_twos_complement_and_zigzag() {
        let cases = [
            (u64::MAX, SignedRepr::TwosComplement, Value::Int(-1)),
            (u64::MAX, SignedRepr::ZigZag, Value::Int(i64::MIN)),
            (1, SignedRepr::TwosComplement, Value::Int(1)),
            (1, SignedRepr::ZigZag, Value::Int(-1)),
            (2, SignedRepr::ZigZag, Value::Int(1)),
            (u64::MAX - 1, SignedRepr::ZigZag, Value::Int(i64::MAX)),
        ];
        for (word, repr, want) in cases {
            let mut budget = MAX_DECODE_NODES;
            assert_eq!(
                decode_word_ty(word, &[], &Ty::Int, Functions::Refuse, repr, &mut budget),
                Ok(want.clone()),
                "decode_word_ty word={word} repr={repr:?}"
            );
            let mut budget = MAX_DECODE_NODES;
            assert_eq!(
                decode_word(word, &[], &Value::Int(0), repr, &mut budget),
                Ok(want),
                "decode_word word={word} repr={repr:?}"
            );
        }
    }

    #[test]
    fn zigzag_encode_decode_roundtrip_boundaries() {
        let exact = [
            (0i64, 0u64),
            (-1, 1),
            (1, 2),
            (-2, 3),
            (2, 4),
            (-8, 15),
            (7, 14),
            (i64::MIN, u64::MAX),
            (i64::MIN + 1, u64::MAX - 2),
            (i64::MAX - 1, u64::MAX - 3),
            (i64::MAX, u64::MAX - 1),
        ];
        for (v, expected_u) in exact {
            let encoded = zigzag_encode(v);
            assert_eq!(encoded, expected_u, "zigzag_encode({v})");
            assert_eq!(zigzag_decode(encoded), v, "roundtrip({v})");
        }
    }
}
