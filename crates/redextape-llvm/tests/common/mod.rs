//! What the stepper's tests share: the snapshot corpus, the signed programs, the unsigned comparisons and the
//! faulting programs, the instruction forms a program runs, the tight caps, and agreement with a JIT.
//!
//! The corpus is read back from `redextape-native`'s snapshot files, whose headers hold each program's key
//! and source, because the lists it is built from are that crate's test code, which no other crate can use.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use redextape_core::core::BinOp;
use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program, Reg, lower_program, parse_rxm};
use redextape_core::trace::RxmCap;
use redextape_llvm::{LlvmEnd, Stepper};
use redextape_native::{Intrinsic, LlInst, LlModule, LlPart, LlPred, NativeRun, RtFn, llvm_text};

const SNAPSHOT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../redextape-native/snapshots");
const BUILT: &str = "\n;; ==== built: O0 O1 O2 O3 ====\n";

/// Caps tight enough that some corpus programs stop at each of the steps, stack and heap caps.
pub const TIGHT: Caps = Caps { steps: 40, stack: 6, heap: 4, mem: DEFAULT_CAPS.mem };

/// Every `.ll` snapshot's program with its key, in file name order.
pub fn corpus() -> Vec<(String, Program)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(SNAPSHOT_DIR)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ll"))
        .filter(|path| !path.to_string_lossy().ends_with(".opt.ll"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no .ll snapshots in {SNAPSHOT_DIR}");
    let programs = paths.iter().map(|path| {
        let (key, src) = source_in(&std::fs::read_to_string(path).unwrap());
        let prog = program_of(&key, &src);
        (key, prog)
    });
    programs.collect()
}

/// The source `key`'s snapshot was made from.
pub fn source(key: &str) -> String {
    source_in(&snapshot(key)).1
}

fn snapshot(key: &str) -> String {
    let path = format!("{SNAPSHOT_DIR}/{key}.ll");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The key and source in a snapshot's header: `;; <key>`, `;; source:`, then each source line as
/// `;;   <line>`, or a bare `;;` when blank, up to the first section's header. Any other line fails, so a
/// misread header cannot pass as a program.
fn source_in(text: &str) -> (String, String) {
    let mut lines = text.lines();
    let key = lines.next().and_then(|line| line.strip_prefix(";; ")).unwrap().to_string();
    assert_eq!(lines.next(), Some(";; source:"), "{key}: no source marker");
    let mut src = String::new();
    for line in lines.take_while(|line| !line.starts_with(";; ==== ")) {
        let source_line = if line == ";;" {
            ""
        } else {
            line.strip_prefix(";;   ").unwrap_or_else(|| panic!("{key}: not a source line: {line:?}"))
        };
        src.push_str(source_line);
        src.push('\n');
    }
    (key, src)
}

/// The module `key`'s snapshot records as built, as LLVM prints it.
pub fn built(key: &str) -> String {
    let text = snapshot(key);
    let at = text.find(BUILT).unwrap_or_else(|| panic!("{key}: no built section"));
    let built = &text[at + BUILT.len()..];
    built.find("\n;; ==== ").map_or(built, |end| &built[..=end]).to_string()
}

/// `src` parsed with no diagnostics: as rxm under an `rxm-` key, and otherwise as λ, then desugared and
/// lowered.
pub fn program_of(key: &str, src: &str) -> Program {
    if key.starts_with("rxm-") {
        return rxm(key, src);
    }
    let (ast, diagnostics) = parse(src);
    assert!(diagnostics.is_empty(), "{key}: parse diagnostics {diagnostics:?}");
    lower_program(&desugar(&ast.unwrap())).unwrap_or_else(|e| panic!("{key}: does not lower: {e:?}"))
}

/// `src` parsed as rxm with no diagnostics, which would name `key`.
fn rxm(key: &str, src: &str) -> Program {
    let (prog, diagnostics) = parse_rxm(src);
    assert!(diagnostics.is_empty(), "{key}: parse diagnostics {diagnostics:?}");
    prog.unwrap()
}

/// `key`'s program in the corpus.
pub fn corpus_program(key: &str) -> Program {
    corpus().into_iter().find(|(k, _)| k == key).unwrap_or_else(|| panic!("no {key} in the corpus")).1
}

/// `prog`'s module, shared as a stepper takes it.
pub fn module_of(prog: &Program) -> Rc<LlModule> {
    Rc::new(llvm_text(prog).unwrap())
}

/// A stepper at `prog`'s first instruction under `caps`.
pub fn stepper(prog: &Program, caps: Caps) -> Stepper {
    Stepper::new(module_of(prog), caps, prog.fail_messages())
}

/// `prog` stepped to its end under `caps`: the end, and the steps `run` reports.
pub fn run_to_end(prog: &Program, caps: Caps) -> (LlvmEnd, u64) {
    let mut stepper = stepper(prog, caps);
    let steps = stepper.run(u64::MAX);
    assert_eq!(steps, stepper.steps_taken());
    (stepper.status().expect("run(u64::MAX) returns only at an end").clone(), steps)
}

/// The instruction line `line` of `module` prints.
pub fn inst_at(module: &LlModule, line: u32) -> &LlInst {
    let line = line as usize;
    module
        .functions
        .iter()
        .flat_map(|function| &function.body.blocks)
        .find_map(|block| block.insts.get(line.checked_sub(block.first_line + 1)?))
        .unwrap_or_else(|| panic!("line {line} is no instruction: {:?}", module.lines.get(line)))
}

/// A function that names an enum's variants, and the list of their names. The `match` has no wildcard arm, so a new
/// variant does not compile until it is listed. One that no program runs would otherwise be in neither what ran nor
/// what should have, and the two would agree.
macro_rules! variants {
    ($name:ident, $all:ident, $ty:ident: $($variant:ident $({ $($rest:tt)* })?),*) => {
        fn $name(value: &$ty) -> &'static str {
            match value {
                $($ty::$variant $({ $($rest)* })? => stringify!($variant),)*
            }
        }
        const $all: &[&str] = &[$(stringify!($variant)),*];
    };
}
variants!(opcode, OPCODES, LlInst: Alloca { .. }, Load { .. }, Store { .. }, Br { .. }, CondBr { .. }, CallRt { .. },
    CallSub { .. }, CallIntrinsic { .. }, Extract { .. }, Icmp { .. }, Zext { .. }, Select { .. }, And { .. },
    Sdiv { .. }, Srem { .. }, Ret { .. });
variants!(predicate, PREDICATES, LlPred: Eq, Ne, Ult, Ule, Ugt, Uge, Slt, Sle, Sgt, Sge);
variants!(half, HALVES, LlPart: Word, Flag);
variants!(intrinsic, INTRINSICS, Intrinsic: UaddSat, UsubSat, UmulOverflow, SaddOverflow, SsubOverflow, SmulOverflow);

/// The name of `inst`'s form: its opcode, then the runtime import or the intrinsic a call calls, the half an
/// `extractvalue` takes or an `icmp`'s predicate.
fn form(inst: &LlInst) -> String {
    let opcode = opcode(inst);
    match inst {
        LlInst::CallRt { f, .. } => format!("{opcode} {f:?}"),
        LlInst::CallIntrinsic { f, .. } => format!("{opcode} {}", intrinsic(f)),
        LlInst::Extract { part, .. } => format!("{opcode} {}", half(part)),
        LlInst::Icmp { pred, .. } => format!("{opcode} {}", predicate(pred)),
        _ => opcode.to_string(),
    }
}

/// Every instruction form there is, as `forms_run` names them.
pub fn every_form() -> BTreeSet<String> {
    let forms = OPCODES.iter().flat_map(|opcode| -> Vec<String> {
        match *opcode {
            "CallRt" => RtFn::ALL.iter().map(|f| format!("{opcode} {f:?}")).collect(),
            "CallIntrinsic" => INTRINSICS.iter().map(|name| format!("{opcode} {name}")).collect(),
            "Extract" => HALVES.iter().map(|half| format!("{opcode} {half}")).collect(),
            "Icmp" => PREDICATES.iter().map(|pred| format!("{opcode} {pred}")).collect(),
            _ => vec![opcode.to_string()],
        }
    });
    forms.collect()
}

/// The forms of the instructions `prog` runs under the default caps.
pub fn forms_run(prog: &Program) -> BTreeSet<String> {
    let module = module_of(prog);
    let mut stepper = stepper(prog, DEFAULT_CAPS);
    let mut ran = BTreeSet::new();
    loop {
        let at = stepper.at();
        if !stepper.step() {
            return ran;
        }
        ran.insert(form(inst_at(&module, at)));
    }
}

/// Each way an instruction can fault: its name, the instructions before it, and the one that faults.
pub fn faulting() -> [(&'static str, Vec<Instr>, Instr); 16] {
    let (l0, l1, rr) = (Reg::Loc(0), Reg::Loc(1), Reg::Rr);
    [
        ("head", vec![Instr::Nil(l0)], Instr::Head(rr, l0)),
        ("tail", vec![Instr::Nil(l0)], Instr::Tail(rr, l0)),
        ("box_get", vec![Instr::Li(l0, 0)], Instr::BoxGet(rr, l0)),
        ("box_set", vec![Instr::Li(l0, 0), Instr::Li(l1, 1)], Instr::BoxSet(l0, l1)),
        ("div", vec![Instr::Li(l0, 7), Instr::Li(l1, 0)], Instr::Bin(BinOp::Div, rr, l0, l1)),
        ("mod", vec![Instr::Li(l0, 7), Instr::Li(l1, 0)], Instr::Bin(BinOp::Mod, rr, l0, l1)),
        ("fail", vec![], Instr::Fail("boom".to_string())),
        ("iadd_ovf", vec![Instr::LiInt(l0, i64::MAX), Instr::LiInt(l1, 1)], Instr::Bin(BinOp::IAdd, rr, l0, l1)),
        ("isub_ovf", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, 1)], Instr::Bin(BinOp::ISub, rr, l0, l1)),
        ("imul_ovf", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IMul, rr, l0, l1)),
        ("idiv_zero", vec![Instr::LiInt(l0, 7), Instr::LiInt(l1, 0)], Instr::Bin(BinOp::IDiv, rr, l0, l1)),
        ("idiv_min", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IDiv, rr, l0, l1)),
        ("imod_zero", vec![Instr::LiInt(l0, 7), Instr::LiInt(l1, 0)], Instr::Bin(BinOp::IMod, rr, l0, l1)),
        ("imod_min", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IMod, rr, l0, l1)),
        ("n2i_ovf", vec![Instr::Li(l0, 1 << 63)], Instr::NatToInt(rr, l0)),
        ("i2n_neg", vec![Instr::LiInt(l0, -1)], Instr::IntToNat(rr, l0)),
    ]
}

/// Signed programs that run to their end, by name: constants and arithmetic at the bounds, truncating division in
/// each quadrant, comparisons, and conversions.
pub fn signed_programs() -> Vec<(String, Program)> {
    let mut cases: Vec<(String, String)> = vec![
        ("ili-zero".into(), "\tili\trr, #0\n\thalt\n".into()),
        ("ili-neg".into(), "\tili\trr, #-42\n\thalt\n".into()),
        ("ili-min".into(), format!("\tili\trr, #{}\n\thalt\n", i64::MIN)),
        ("ili-max".into(), format!("\tili\trr, #{}\n\thalt\n", i64::MAX)),
        (
            "min-plus-max".into(),
            format!("\tili\tr0, #{}\n\tili\tr1, #{}\n\tiadd\trr, r0, r1\n\thalt\n", i64::MIN, i64::MAX),
        ),
        ("min-sub-min".into(), format!("\tili\tr0, #{}\n\tisub\trr, r0, r0\n\thalt\n", i64::MIN)),
        ("min-mul-zero".into(), format!("\tili\tr0, #{}\n\tili\tr1, #0\n\timul\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-mul-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\timul\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-div-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tidiv\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-mod-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\timod\trr, r0, r1\n\thalt\n", i64::MIN)),
        (
            "sub-div-const-2".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #2\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-7\n\tcall\tf\n\thalt\n"
                .into(),
        ),
        (
            "sub-div-const-max".into(),
            format!(
                "\tjmp\tmain\nf:\n\tili\tr0, #{}\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #{}\n\tcall\tf\n\thalt\n",
                i64::MAX,
                i64::MIN,
            ),
        ),
        (
            "sub-mod-const-max".into(),
            format!(
                "\tjmp\tmain\nf:\n\tili\tr0, #{}\n\timod\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #{}\n\tcall\tf\n\thalt\n",
                i64::MAX,
                i64::MIN,
            ),
        ),
        (
            "sub-div-const-neg3".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #-3\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-10\n\tcall\tf\n\thalt\n"
                .into(),
        ),
        (
            "sub-mod-const-neg3".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #-3\n\timod\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-10\n\tcall\tf\n\thalt\n"
                .into(),
        ),
    ];

    for (a, b) in [(7, 2), (7, -2), (-7, 2), (-7, -2), (5, -1), (-5, -1)] {
        for op in ["idiv", "imod"] {
            cases.push((
                format!("{op}-{a}-{b}"),
                format!(
                    "\tjmp\tmain\nf:\n\t{op}\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{a}\n\tili\ta1, #{b}\n\tcall\tf\n\thalt\n"
                ),
            ));
        }
    }

    for (a, b) in [(-1, 0), (0, -1), (i64::MIN, i64::MAX), (i64::MAX, i64::MIN), (-5, -2), (-5, -5)] {
        for op in ["icmpeq", "icmpne", "icmplt", "icmple", "icmpgt", "icmpge"] {
            cases.push((
                format!("{op}-{a}-{b}"),
                format!(
                    "\tjmp\tmain\nf:\n\t{op}\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{a}\n\tili\ta1, #{b}\n\tcall\tf\n\thalt\n"
                ),
            ));
        }
    }

    for n in [0u64, 42, i64::MAX as u64] {
        cases.push((
            format!("n2i-{n}"),
            format!("\tjmp\tmain\nf:\n\tn2i\trr, a0\n\tret\nmain:\n\tli\ta0, #{n}\n\tcall\tf\n\thalt\n"),
        ));
    }
    for i in [0i64, 42, i64::MAX] {
        cases.push((
            format!("i2n-{i}"),
            format!("\tjmp\tmain\nf:\n\ti2n\trr, a0\n\tret\nmain:\n\tili\ta0, #{i}\n\tcall\tf\n\thalt\n"),
        ));
    }
    cases.into_iter().map(|(name, src)| (name.clone(), rxm(&name, &src))).collect()
}

/// Unsigned comparisons, by name, over pairs that a signed comparison orders the other way, and one equal pair.
pub fn unsigned_programs() -> Vec<(String, Program)> {
    const HALF: u64 = 1 << 63;
    let mut cases = Vec::new();
    for (a, b) in [(0, u64::MAX), (u64::MAX, 0), (HALF - 1, HALF), (HALF, HALF - 1), (1, HALF), (u64::MAX, u64::MAX)] {
        for op in ["cmpeq", "cmpne", "cmplt", "cmple", "cmpgt", "cmpge"] {
            let name = format!("{op}-{a}-{b}");
            let src = format!(
                "\tjmp\tmain\nf:\n\t{op}\trr, a0, a1\n\tret\nmain:\n\tli\ta0, #{a}\n\tli\ta1, #{b}\n\tcall\tf\n\thalt\n"
            );
            let prog = rxm(&name, &src);
            cases.push((name, prog));
        }
    }
    cases
}

/// Signed programs that fault, by name, each with the pc of the instruction that faults.
pub fn signed_faults() -> Vec<(String, u32, Program)> {
    let cases: Vec<(String, u32, String)> = vec![
        (
            "iadd-max-plus-1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tiadd\trr, r0, r1\n\tili\trr, #99\n\thalt\n", i64::MAX),
        ),
        (
            "iadd-min-plus-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tiadd\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        (
            "isub-min-minus-1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tisub\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        (
            "isub-zero-minus-min".into(),
            2,
            format!("\tili\tr0, #0\n\tili\tr1, #{}\n\tisub\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        (
            "imul-min-times-neg1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #-1\n\timul\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        ("imul-2p32-sq".into(), 1, format!("\tili\tr0, #{}\n\timul\trr, r0, r0\n\thalt\n", 1i64 << 32)),
        ("idiv-zero".into(), 2, "\tili\tr0, #7\n\tili\tr1, #0\n\tidiv\trr, r0, r1\n\tili\trr, #99\n\thalt\n".into()),
        (
            "idiv-min-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        ("imod-zero".into(), 2, "\tili\tr0, #7\n\tili\tr1, #0\n\timod\trr, r0, r1\n\tili\trr, #99\n\thalt\n".into()),
        (
            "imod-min-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\timod\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        ("n2i-overflow".into(), 1, format!("\tli\tr0, #{}\n\tn2i\trr, r0\n\tili\trr, #99\n\thalt\n", 1u64 << 63)),
        ("i2n-negative".into(), 1, "\tili\tr0, #-1\n\ti2n\trr, r0\n\tili\trr, #99\n\thalt\n".into()),
        (
            "callee-trap-caller-continues-traps".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tili\tr0, #{}\n\tili\tr1, #1\n\tiadd\trr, r0, r1\n\tli\trr, #99\n\thalt\n",
                i64::MAX
            ),
        ),
        (
            "callee-trap-caller-continues-fail".into(),
            1,
            "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tli\trr, #99\n\tfail\t\"caller fail\"\n"
                .into(),
        ),
        (
            "callee-trap-caller-continues-halt".into(),
            1,
            "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tli\trr, #99\n\thalt\n"
                .into(),
        ),
    ];
    cases.into_iter().map(|(name, pc, src)| (name.clone(), pc, rxm(&name, &src))).collect()
}

/// The first characters of `value`'s debug text: a `Ran` holds the whole heap.
pub fn short(value: &impl std::fmt::Debug) -> String {
    format!("{value:?}").chars().take(160).collect()
}

/// Whether the stepper ended where the JIT did: the same value and heap, the same fault text, or a stop at
/// the steps, stack or heap cap, which the JIT reports alike.
pub fn agrees(end: &LlvmEnd, jit: &NativeRun) -> bool {
    match (end, jit) {
        (LlvmEnd::Ran(stepped), NativeRun::Ran(compiled)) => stepped == compiled,
        (LlvmEnd::Fault { why, .. }, NativeRun::Fault(text)) => why == text,
        (LlvmEnd::Capped(RxmCap::Steps | RxmCap::Stack | RxmCap::Heap), NativeRun::HitCap) => true,
        _ => false,
    }
}
