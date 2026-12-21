//! Helpers the native crate's integration tests share.

use redextape_core::RunError;
use redextape_core::ast::Program;
use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::language::{Language, Options, ParseFor};
use redextape_core::value::Value;

/// Parse + desugar `src` to Core, panicking on a parse error (every demo string its
/// callers pass is known-good).
pub fn core_of(src: &str) -> Core {
    core_of_in(Language::Redextape, src)
}

/// `core_of` over `src` written in `language`.
pub fn core_of_in(language: Language, src: &str) -> Core {
    let (prog, ds) = language.parse(src, ParseFor::Run);
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    desugar(&prog.unwrap())
}

/// `src` parsed in `language` under `options`, for an oracle twin whose reference leg ran it with
/// `run_with` and the same options. The twin types and desugars this one `Program`, so its reference
/// run and this parse are its only two reads of the language, and this is where they meet.
///
/// The reference must refuse `src` when this parse does: one that ran it read `src` in another
/// language, and the legs would be compared against a value from a program the oracle never built.
/// Asserted before the parse's own assertion because a twin's test drives it in a language whose
/// front-end refuses everything, and the first assertion to fail hides every later one.
pub fn parsed_with(language: Language, options: Options, src: &str, reference: &Result<Value, RunError>) -> Program {
    let (prog, ds) = language.parse_with(src, ParseFor::Run, options);
    assert!(
        ds.is_empty() || matches!(reference, Err(RunError::Static(_))),
        "the reference ran `{src}`, which does not parse as {}: {reference:?}",
        language.label()
    );
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    prog.unwrap()
}

/// Panics unless `f` panics at the assertion whose message starts with `at`, carrying `language`'s
/// refusal of redextape syntax. The test input parses successfully as redextape, so a read that
/// ignores the requested language will pass its own parse step. If the other leg refused the
/// program, that disagreement can still produce a panic further along in the test. Pinning the
/// assertion as well as the refusal ensures the panic came from the parse being checked.
/// The prefix is supplied by the caller because the oracle and its helpers label inputs differently.
pub fn assert_refused_at(at: &str, language: Language, f: impl FnOnce()) {
    let refusal = match language {
        Language::C => "expected a function, found",
        Language::Ml => "a top-level item is a `let`",
        Language::Redextape => unreachable!("the program is written in redextape"),
    };
    let msg = redextape_test_support::panic_message(f).expect("a program ran though its parse refuses it");
    assert!(msg.starts_with(at), "stopped somewhere other than {at:?}: {msg}");
    assert!(msg.contains(refusal), "{msg}");
}

/// Hand-built straight-line rxm programs in which an instruction's destination may repeat an operand,
/// as an optimizer would write them and `lower_rxm` never does: every instruction with a destination
/// over every choice of its registers from `rr`, `r0`, `r1` and `a0`, at two value pairs. Each returns
/// only the destination (`box` and `box_set` read their box back), so a backend that writes `rd`
/// before it has read an operand that is `rd` returns a different word.
///
/// Three cons cells and three boxes are made first, in other registers, so a value read as a pointer
/// names a cell or box (3, 2), dangles (7) or is nil (0). Each program's label says what it is.
pub fn repeated_register_programs() -> Vec<(String, redextape_core::tm::Program)> {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program as Rxm, Reg, print_instr};

    const REGS: [Reg; 4] = [Reg::Rr, Reg::Loc(0), Reg::Loc(1), Reg::Arg(0)];
    // `ra`'s value first. (7, 2) gives `add rr, r0, rr` the two words that tell 9 from 14.
    const PAIRS: [(u64, u64); 2] = [(7, 2), (3, 0)];
    const OPS: [BinOp; 11] = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Mod,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Lt,
        BinOp::Le,
        BinOp::Gt,
        BinOp::Ge,
    ];
    let (r2, r3, r4) = (Reg::Loc(2), Reg::Loc(3), Reg::Loc(4));
    let prelude = [
        Instr::Nil(r2),
        Instr::Li(r3, 9),
        Instr::Cons(r4, r3, r2),
        Instr::Li(r3, 8),
        Instr::Cons(r2, r3, r4),
        Instr::Li(r3, 7),
        Instr::Cons(r4, r3, r2),
        Instr::Li(r3, 5),
        Instr::Box(r2, r3),
        Instr::Li(r3, 6),
        Instr::Box(r2, r3),
        Instr::Li(r3, 7),
        Instr::Box(r2, r3),
    ];
    // (instruction, register given the first value, register given the second, register to return)
    let mut shapes: Vec<(Instr, Reg, Reg, Reg)> = Vec::new();
    for d in REGS {
        for a in REGS {
            for b in REGS {
                for op in OPS {
                    shapes.push((Instr::Bin(op, d, a, b), a, b, d));
                }
                shapes.push((Instr::Cons(d, a, b), a, b, d));
            }
            shapes.extend([
                (Instr::Mov(d, a), d, a, d),
                (Instr::Head(d, a), d, a, d),
                (Instr::Tail(d, a), d, a, d),
                (Instr::IsEmpty(d, a), d, a, d),
                (Instr::Box(d, a), d, a, d),
                (Instr::BoxGet(d, a), d, a, d),
                (Instr::BoxSet(d, a), d, a, d),
            ]);
        }
    }
    let mut out = Vec::new();
    for (instr, ra, rb, rd) in shapes {
        for (x, y) in PAIRS {
            let mut code = prelude.to_vec();
            code.extend(REGS.map(|r| Instr::Li(r, 1)));
            code.extend([Instr::Li(ra, x), Instr::Li(rb, y), instr.clone()]);
            code.push(match instr {
                Instr::Box(p, _) | Instr::BoxSet(p, _) => Instr::BoxGet(Reg::Rr, p),
                _ => Instr::Mov(Reg::Rr, rd),
            });
            code.push(Instr::Halt);
            let label = format!("`{}` of {x} and {y}", print_instr(&instr).replace('\t', " "));
            out.push((label, Rxm { code, labels: Vec::new() }));
        }
    }
    out
}

/// Signed rxm test programs covering `LiInt` boundaries, signed arithmetic, truncating div/rem
/// quadrants (including non-overflowing `y = -1`), signed comparisons, conversions, and all four
/// `rt_trap` fault paths.
pub fn signed_oracle_programs() -> Vec<(String, redextape_core::tm::Program)> {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program as Rxm, Reg};

    let (r0, r1) = (Reg::Loc(0), Reg::Loc(1));
    let sub_bin = |op: BinOp, a: i64, b: i64| -> (String, Rxm) {
        (
            format!("sub {op:?}({a}, {b})"),
            Rxm {
                code: vec![
                    Instr::Jmp("main".to_owned()),
                    Instr::Bin(op, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                    Instr::Ret,
                    Instr::LiInt(Reg::Arg(0), a),
                    Instr::LiInt(Reg::Arg(1), b),
                    Instr::Call("f".to_owned()),
                    Instr::Halt,
                ],
                labels: vec![("f".to_owned(), 1), ("main".to_owned(), 3)],
            },
        )
    };

    let bin = |op: BinOp, a: i64, b: i64| -> (String, Rxm) {
        (
            format!("{op:?}({a}, {b})"),
            Rxm {
                code: vec![Instr::LiInt(r0, a), Instr::LiInt(r1, b), Instr::Bin(op, Reg::Rr, r0, r1), Instr::Halt],
                labels: Vec::new(),
            },
        )
    };

    let mut out = Vec::new();
    for v in [0i64, -42, i64::MIN, i64::MAX] {
        out.push((
            format!("LiInt({v})"),
            Rxm { code: vec![Instr::LiInt(Reg::Rr, v), Instr::Halt], labels: Vec::new() },
        ));
    }
    for (op, a, b) in [
        (BinOp::IAdd, i64::MIN, i64::MAX),
        (BinOp::IAdd, -10, 3),
        (BinOp::IAdd, 10, -3),
        (BinOp::IAdd, -10, -3),
        (BinOp::ISub, i64::MIN, i64::MIN),
        (BinOp::ISub, -10, 3),
        (BinOp::ISub, 3, -10),
        (BinOp::ISub, 0, i64::MAX),
        (BinOp::IMul, i64::MIN, 0),
        (BinOp::IMul, i64::MIN, 1),
        (BinOp::IMul, -3, -4),
        (BinOp::IMul, -3, 4),
        // Truncating division and remainder across all four sign quadrants, plus non-overflowing `y = -1`.
        (BinOp::IDiv, 7, 2),
        (BinOp::IDiv, 7, -2),
        (BinOp::IDiv, -7, 2),
        (BinOp::IDiv, -7, -2),
        (BinOp::IDiv, 5, -1),
        (BinOp::IDiv, -5, -1),
        (BinOp::IDiv, i64::MIN, 1),
        (BinOp::IDiv, i64::MIN, 2),
        (BinOp::IDiv, 0, -5),
        (BinOp::IMod, 7, 2),
        (BinOp::IMod, 7, -2),
        (BinOp::IMod, -7, 2),
        (BinOp::IMod, -7, -2),
        (BinOp::IMod, 5, -1),
        (BinOp::IMod, -5, -1),
        (BinOp::IMod, i64::MIN, 1),
        (BinOp::IMod, i64::MIN, 2),
        (BinOp::IMod, 0, -5),
        // Trap cases: integer overflow, division by zero, remainder by zero.
        (BinOp::IAdd, i64::MAX, 1),
        (BinOp::IAdd, i64::MIN, -1),
        (BinOp::ISub, i64::MIN, 1),
        (BinOp::ISub, 0, i64::MIN),
        (BinOp::IMul, i64::MIN, -1),
        (BinOp::IMul, 1i64 << 32, 1i64 << 32),
        (BinOp::IDiv, i64::MIN, -1),
        (BinOp::IMod, i64::MIN, -1),
        (BinOp::IDiv, 7, 0),
        (BinOp::IDiv, i64::MIN, 0),
        (BinOp::IMod, 7, 0),
        (BinOp::IMod, i64::MIN, 0),
    ] {
        out.push(bin(op, a, b));
    }
    for (a, b) in [
        (-1, 0),
        (0, -1),
        (i64::MIN, i64::MAX),
        (i64::MAX, i64::MIN),
        (-5, -2),
        (-2, -5),
        (0, 0),
        (-5, -5),
        (i64::MIN, i64::MIN),
        (i64::MAX, i64::MAX),
    ] {
        for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
            out.push(bin(op, a, b));
        }
    }
    for n in [0u64, 42, i64::MAX.cast_unsigned(), 1u64 << 63, u64::MAX] {
        out.push((
            format!("NatToInt({n})"),
            Rxm { code: vec![Instr::Li(r0, n), Instr::NatToInt(Reg::Rr, r0), Instr::Halt], labels: Vec::new() },
        ));
    }
    for i in [0i64, 42, i64::MAX, -1, i64::MIN] {
        out.push((
            format!("IntToNat({i})"),
            Rxm { code: vec![Instr::LiInt(r0, i), Instr::IntToNat(Reg::Rr, r0), Instr::Halt], labels: Vec::new() },
        ));
    }
    for (op, a, b) in [
        (BinOp::IDiv, 5, -1),
        (BinOp::IDiv, -5, -1),
        (BinOp::IMod, 5, -1),
        (BinOp::IMod, -5, -1),
        (BinOp::IDiv, i64::MIN, -1),
        (BinOp::IMod, i64::MIN, -1),
    ] {
        out.push(sub_bin(op, a, b));
    }
    // A trapping instruction must latch the fault rather than letting a later write to `rr` overwrite it.
    out.push((
        "post-trap write guard".to_owned(),
        Rxm {
            code: vec![
                Instr::LiInt(r0, i64::MAX),
                Instr::LiInt(r1, 1),
                Instr::Bin(BinOp::IAdd, Reg::Rr, r0, r1),
                Instr::Li(Reg::Rr, 99),
                Instr::Halt,
            ],
            labels: Vec::new(),
        },
    ));
    // A callee trap must stay latched when the caller keeps running into another trap, a `fail`, or `halt`.
    out.push((
        "callee-trap-caller-continues-traps".to_owned(),
        Rxm {
            code: vec![
                Instr::Jmp("main".to_owned()),
                Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                Instr::Ret,
                Instr::LiInt(Reg::Arg(0), 7),
                Instr::LiInt(Reg::Arg(1), 0),
                Instr::Call("f".to_owned()),
                Instr::LiInt(r0, i64::MAX),
                Instr::LiInt(r1, 1),
                Instr::Bin(BinOp::IAdd, Reg::Rr, r0, r1),
                Instr::Li(Reg::Rr, 99),
                Instr::Halt,
            ],
            labels: vec![("f".to_owned(), 1), ("main".to_owned(), 3)],
        },
    ));
    out.push((
        "callee-trap-caller-continues-fail".to_owned(),
        Rxm {
            code: vec![
                Instr::Jmp("main".to_owned()),
                Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                Instr::Ret,
                Instr::LiInt(Reg::Arg(0), 7),
                Instr::LiInt(Reg::Arg(1), 0),
                Instr::Call("f".to_owned()),
                Instr::Li(Reg::Rr, 99),
                Instr::Fail("caller fail".to_owned()),
            ],
            labels: vec![("f".to_owned(), 1), ("main".to_owned(), 3)],
        },
    ));
    out.push((
        "callee-trap-caller-continues-halt".to_owned(),
        Rxm {
            code: vec![
                Instr::Jmp("main".to_owned()),
                Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                Instr::Ret,
                Instr::LiInt(Reg::Arg(0), 7),
                Instr::LiInt(Reg::Arg(1), 0),
                Instr::Call("f".to_owned()),
                Instr::Li(Reg::Rr, 99),
                Instr::Halt,
            ],
            labels: vec![("f".to_owned(), 1), ("main".to_owned(), 3)],
        },
    ));
    out
}

/// Hand-built straight-line rxm programs covering every signed `BinOp` (`IAdd..=IGe`) across all
/// aliasing shapes (`rd == ra`, `rd == rb`, `ra == rb`, `rd == ra == rb`) plus `NatToInt(r, r)` and
/// `IntToNat(r, r)` on representative signed and boundary inputs.
pub fn signed_repeated_register_programs() -> Vec<(String, redextape_core::tm::Program)> {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program as Rxm, Reg, print_instr};

    const REGS: [Reg; 4] = [Reg::Rr, Reg::Loc(0), Reg::Loc(1), Reg::Arg(0)];
    const PAIRS: [(i64, i64); 2] = [(-7, 2), (5, -2)];
    const OPS: [BinOp; 11] = [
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

    let mut out = Vec::new();
    for d in REGS {
        for a in REGS {
            for b in REGS {
                if d != a && d != b && a != b {
                    continue;
                }
                for op in OPS {
                    let instr = Instr::Bin(op, d, a, b);
                    for (x, y) in PAIRS {
                        let mut code = REGS.map(|r| Instr::LiInt(r, 1)).to_vec();
                        code.extend([
                            Instr::LiInt(a, x),
                            Instr::LiInt(b, y),
                            instr.clone(),
                            Instr::Mov(Reg::Rr, d),
                            Instr::Halt,
                        ]);
                        let label = format!("`{}` of {x} and {y}", print_instr(&instr).replace('\t', " "));
                        out.push((label, Rxm { code, labels: Vec::new() }));
                    }
                }
            }
        }
    }
    // Also exercise trapping operands on each canonical aliasing shape (`rd == ra`, `rd == rb`, `ra == rb`, `rd == ra == rb`).
    let alias_shapes = [
        (Reg::Rr, Reg::Rr, Reg::Loc(0)),
        (Reg::Rr, Reg::Loc(0), Reg::Rr),
        (Reg::Loc(0), Reg::Rr, Reg::Rr),
        (Reg::Rr, Reg::Rr, Reg::Rr),
    ];
    for (op, x, y) in [
        (BinOp::IAdd, i64::MAX, 1),
        (BinOp::ISub, i64::MIN, 1),
        (BinOp::IMul, i64::MIN, -1),
        (BinOp::IDiv, i64::MIN, -1),
        (BinOp::IDiv, 7, 0),
        (BinOp::IMod, i64::MIN, -1),
        (BinOp::IMod, 7, 0),
    ] {
        for (d, a, b) in alias_shapes {
            let instr = Instr::Bin(op, d, a, b);
            let mut code = REGS.map(|r| Instr::LiInt(r, 1)).to_vec();
            code.extend([Instr::LiInt(a, x), Instr::LiInt(b, y), instr.clone(), Instr::Mov(Reg::Rr, d), Instr::Halt]);
            let label = format!("`{}` trap of {x} and {y}", print_instr(&instr).replace('\t', " "));
            out.push((label, Rxm { code, labels: Vec::new() }));
        }
    }
    for r in REGS {
        for n in [0u64, 42, 1u64 << 63, u64::MAX] {
            let instr = Instr::NatToInt(r, r);
            let code = vec![Instr::Li(r, n), instr.clone(), Instr::Mov(Reg::Rr, r), Instr::Halt];
            let label = format!("`{}` of {n}", print_instr(&instr).replace('\t', " "));
            out.push((label, Rxm { code, labels: Vec::new() }));
        }
        for i in [0i64, 42, -1, i64::MIN] {
            let instr = Instr::IntToNat(r, r);
            let code = vec![Instr::LiInt(r, i), instr.clone(), Instr::Mov(Reg::Rr, r), Instr::Halt];
            let label = format!("`{}` of {i}", print_instr(&instr).replace('\t', " "));
            out.push((label, Rxm { code, labels: Vec::new() }));
        }
    }
    out
}
