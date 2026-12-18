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
