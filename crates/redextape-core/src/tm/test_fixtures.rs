//! Fixtures that several test modules build the same way, so each is defined once.

use crate::core::{BinOp, Core};
use crate::desugar::desugar;
use crate::language::{Language, ParseFor};
use crate::parser::parse;
use crate::tm::machine::{Machine, Move, Rule, State, Symbol};
use crate::tm::rxm::{Instr, Program, Reg};
use crate::tm::symbolic::{self, RegTapes, lower_for, print_symbolic};
use crate::tm::{OptConfig, RxmForm, lower_program_as};
use crate::ty::Ty;
use crate::typeck::result_type;

/// A one-tape unary incrementer: skip the `1`s, write a `1` on the first blank, accept.
pub(crate) fn increment() -> Machine {
    scan_ones(None, Some('1'))
}

/// A one-tape machine that walks right over `1`s writing `on_one`, writes `on_blank` on the first
/// blank, and accepts.
pub(crate) fn scan_ones(on_one: Option<Symbol>, on_blank: Option<Symbol>) -> Machine {
    Machine {
        tapes: 1,
        start: 0,
        states: vec![
            State {
                name: "scan".into(),
                accept: false,
                rules: vec![
                    Rule { read: vec![Some('1')], write: vec![on_one], moves: vec![Move::R], next: 0 },
                    Rule { read: vec![None], write: vec![on_blank], moves: vec![Move::S], next: 1 },
                ],
            },
            State { name: "halt".into(), accept: true, rules: vec![] },
        ],
    }
}

/// A machine of one non-accepting state, `name`, whose only rule is `rule`, with as many tapes as
/// `rule` reads.
pub(crate) fn one_rule_machine(name: &str, rule: Rule) -> Machine {
    Machine {
        tapes: rule.read.len(),
        start: 0,
        states: vec![State { name: name.into(), accept: false, rules: vec![rule] }],
    }
}

/// Every `BinOp`. A new one breaks the match, which is where it joins the list.
pub(crate) fn every_op() -> Vec<BinOp> {
    let ops = vec![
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
    for op in &ops {
        match op {
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::Div
            | BinOp::Mod
            | BinOp::IAdd
            | BinOp::ISub
            | BinOp::IMul
            | BinOp::IDiv
            | BinOp::IMod
            | BinOp::IEq
            | BinOp::INe
            | BinOp::ILt
            | BinOp::ILe
            | BinOp::IGt
            | BinOp::IGe => {}
        }
    }
    ops
}

/// `rr = (2 + 3) * 4`, which is 20.
pub(crate) fn arithmetic_program() -> Program {
    Program {
        code: vec![
            Instr::Li(Reg::Loc(0), 2),
            Instr::Li(Reg::Loc(1), 3),
            Instr::Bin(BinOp::Add, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
            Instr::Li(Reg::Loc(3), 4),
            Instr::Bin(BinOp::Mul, Reg::Rr, Reg::Loc(2), Reg::Loc(3)),
            Instr::Halt,
        ],
        labels: vec![],
    }
}

/// `if (1 == 2) rr = 10 else rr = 20`, which is 20.
pub(crate) fn branch_program() -> Program {
    Program {
        code: vec![
            Instr::Li(Reg::Loc(0), 1),
            Instr::Li(Reg::Loc(1), 2),
            Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)), // 0 (false)
            Instr::Jz(Reg::Loc(2), "else".to_string()),
            Instr::Li(Reg::Rr, 10),
            Instr::Jmp("end".to_string()),
            Instr::Li(Reg::Rr, 20), // else:
            Instr::Halt,            // end:
        ],
        labels: vec![("else".to_string(), 6), ("end".to_string(), 7)],
    }
}

/// `rr = head(tail(cons(1, cons(2, nil))))`, which is 2.
pub(crate) fn head_of_tail_program() -> Program {
    Program {
        code: vec![
            Instr::Nil(Reg::Loc(0)), // r0 = nil
            Instr::Li(Reg::Loc(1), 2),
            Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)), // r2 = cons(2, nil)
            Instr::Li(Reg::Loc(3), 1),
            Instr::Cons(Reg::Loc(4), Reg::Loc(3), Reg::Loc(2)), // r4 = cons(1, r2)
            Instr::Tail(Reg::Loc(5), Reg::Loc(4)),              // r5 = tail(r4) -> ptr to (2,nil)
            Instr::Head(Reg::Rr, Reg::Loc(5)),                  // rr = head(r5) = 2
            Instr::Halt,
        ],
        labels: vec![],
    }
}

/// The machine `src` lowers to under `enc`, and the initial tapes its header lays out.
pub(crate) fn demo_machine(src: &str, enc: crate::tm::EncodingKind) -> (Machine, Vec<Vec<Symbol>>) {
    let (prog, ds) = crate::parser::parse(src);
    assert!(ds.is_empty(), "parse errors for {src}: {ds:?}");
    let prog = prog.expect("a program");
    let ty = crate::typeck::result_type(&prog).unwrap_or_else(|e| panic!("type errors for {src}: {e:?}"));
    let core = crate::desugar::desugar(&prog);
    let d = crate::tm::run_tm_described(&core, enc, ty, crate::tm::TM_DEFAULT_CAPS)
        .unwrap_or_else(|r| panic!("{src} did not run: {r:?}"));
    let init = d.header.init(d.machine.tapes);
    (d.machine, init)
}

pub(crate) fn core_of(src: &str) -> Core {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    desugar(&prog.unwrap())
}

/// The symbolic machine `src` lowers to in `form`, with as many register tapes as `RegTapes::Auto` gives it, and
/// the type of its answer.
pub(crate) fn symbolic_machine(language: Language, src: &str, form: RxmForm) -> (symbolic::Machine, Ty) {
    let (prog, ds) = language.parse(src, ParseFor::Run);
    assert!(ds.is_empty(), "parse errors for {src}: {ds:?}");
    let prog = prog.expect("a program");
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors for {src}: {e:?}"));
    let rxm = lower_program_as(&desugar(&prog), form).unwrap_or_else(|e| panic!("{src} does not lower: {e:?}"));
    let config = OptConfig::for_level(form.level());
    let lowering = lower_for(&rxm, config, RegTapes::Auto).expect("the automatic count is in range");
    (lowering.expect("not refused").machine, ty)
}

/// `symbolic_machine`'s file, for a redextape program.
pub(crate) fn symbolic_text(src: &str, form: RxmForm) -> String {
    let (machine, ty) = symbolic_machine(Language::Redextape, src, form);
    print_symbolic(&machine, &ty)
}

/// `n` of the shape `what` names, the shapes the two lowerings' `TooDeep` tests hold their sentence to: a list
/// literal of `0`s or of `[0]`s, or a block of `let`s or of `1 + 1;` statements ending in `0`.
pub(crate) fn too_deep_shape(what: &str, n: usize) -> String {
    match what {
        "[0, …]" => format!("[{}]", vec!["0"; n].join(", ")),
        "[[0], …]" => format!("[{}]", vec!["[0]"; n].join(", ")),
        "let …; 0" => format!("{}0", (0..n).map(|i| format!("let a{i} = 0; ")).collect::<String>()),
        "1 + 1; … 0" => format!("{}0", "1 + 1; ".repeat(n)),
        _ => panic!("no shape named {what}"),
    }
}
