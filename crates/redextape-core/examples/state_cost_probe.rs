//! What a `Machine` state COSTS, and what that makes representable — the measurements behind
//! `tm::build::MAX_MACHINE_STATES` and `core::MAX_NODE_ID`.
//!
//!     cargo run --release --example state_cost_probe -p redextape-core
//!
//! **RUN IT UNDER A MEMORY CAP ANYWAY.** Section F deliberately walks a balanced expression tree
//! upward. `Builder::state`/`accept` bounds every lowering this file can reach at
//! `MAX_MACHINE_STATES`, so a fresh run is not expected to need the cap (see the note on reading D, F
//! and H below); it stays as belt-and-suspenders:
//!
//!     systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=0 --quiet \
//!       cargo run --release --example state_cost_probe -p redextape-core
//!
//! The run takes minutes, nearly all of them in the type checker on the widest programs of A and E. A long
//! silence there is not a hang.
//!
//! | section | question |
//! | --- | --- |
//! | H | bytes per state |
//! | A | how big can `code.len()` get from source |
//! | B | states per instruction, by kind and encoding |
//! | C | the bisected `code.len()` ceiling |
//! | D | the largest machine a depth-limited program builds |
//! | E | the largest `NodeId` minted from source |
//! | G | what the entries of `FIRST_ORDER_DEMOS` cost |
//! | I | what the site's examples cost |
//! | F | the balanced tree, which no depth guard bounds |
//!
//! Section G hand-copies every entry of `tests/three_way_oracle.rs`'s `FIRST_ORDER_DEMOS` as the
//! `FIRST_ORDER_DEMOS` const in `examples/common/demos.rs` — an example cannot `use` an integration
//! test's items, so this file cannot import that array. **That explains why this is a copy, not why the
//! copy could drift unnoticed**: `tests/three_way_oracle.rs`'s
//! `first_order_demos_stay_synced_across_every_copy` is a TEXTUAL, path-based check, not an import — it
//! `read_to_string`s `examples/common/demos.rs` and asserts its array is byte-identical to the canonical
//! one, so a drifted copy fails the test suite rather than going quiet. Keep the binding a module-level
//! `const` named `FIRST_ORDER_DEMOS`, exactly as every other copy is shaped: that is both what the sync
//! test's extractor looks for and what the audit method that test's own doc names finds. If
//! `FIRST_ORDER_DEMOS` grows a new entry, re-copy the array from that file into
//! `examples/common/demos.rs`. G measures how far those entries are under `MAX_MACHINE_STATES`, and
//! `guard_counterexamples.rs` asserts the relation this section measures.
//!
//! Section I does the same for the examples the site ships, most of which are not entries. It reads their
//! directory, as `guard_counterexamples.rs`'s `every_site_example_lowers_well_below_the_state_ceiling`
//! does, so a new example needs no edit in either, and no copy has to be kept in step.
//!
//! Re-run this probe when `FIRST_ORDER_DEMOS` or a gadget changes. `tm/build.rs`'s `MAX_MACHINE_STATES`
//! doc says how far the largest entry's `Binary` machine is under the ceiling: check it against the new count.
//! If another entry now builds the largest `Binary` machine, update every one of these, because no test
//! compares them:
//!
//!   * its source, in both `guard_counterexamples.rs`'s `WORST_SHIPPED_DEMO` and `reduction.rs`'s
//!     `worst_shipped_demo`, which sets `single_tape.rs`'s `state_budget`;
//!   * its name, in the docs of `worst_shipped_demo` and `MAX_MACHINE_STATES`, and in the message of the
//!     test that holds `WORST_SHIPPED_DEMO`;
//!   * the comments in `one_way.rs` and `single_tape.rs` that describe it without naming it. Each cites
//!     `single_tape.rs`'s `the_worst_shipped_demo_measured_directly`, or is that test's own doc.
//!
//! Section order is deliberate: F runs LAST — not because it can exhaust memory (see below), but
//! because it is the section most likely to outgrow the memory cap if a future edit weakens the guard.
//!
//! **READING D, F AND H UNDER `MAX_MACHINE_STATES`.** `Builder::state`/`accept` (`tm/build.rs`) is the
//! ONE choke point every one of `lower_tm`, `lower_tm_guarded` and `lower_tm_mapped` shares, so NOTHING
//! built through any of them can exceed `MAX_MACHINE_STATES` — including a fresh run of this file.
//! Sections D, F and H below therefore print `REFUSED` rather than a number for any row whose true cost
//! would have crossed the ceiling — `guard_counterexamples.rs`'s
//! `the_balanced_tree_is_admitted_below_the_ceiling_and_refused_above_it` asserts the balanced tree's
//! admit/refuse boundary under `Binary`, at the identical sizes. **That is the guard working, not a
//! regression in this probe.** The figures above the ceiling are in
//! `docs/superpowers/specs/2026-08-11-count-bounds-design.md` §3; this file cannot reach them by design,
//! and should not be made to.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::BinOp;
use redextape_core::desugar::{desugar, desugar_mapped};
use redextape_core::language::ParseFor;
use redextape_core::parser::{MAX_TOKENS, parse};
use redextape_core::tm::build::MAX_MACHINE_STATES;
use redextape_core::tm::rxm::{Instr, Program, Reg};
use redextape_core::tm::{
    Binary, Encoding, Machine, State, Unary, lower_program, lower_rxm, lower_tm_guarded, n_slots_of,
};
use redextape_core::typeck::result_type;

#[path = "common/demos.rs"]
mod demos;

use demos::FIRST_ORDER_DEMOS;

#[path = "../tests/common/site_examples.rs"]
mod site_examples;

use site_examples::site_examples;

/// A named source generator: `(label, n -> source)`.
type Gen = (&'static str, fn(usize) -> String);

/// A named source generator paired with the fixed `n` it is run at.
type GenAt = (&'static str, fn(usize) -> String, usize);

/// `lower_tm_guarded`'s machine, or `None` if a guard refused the layout — `MAX_MACHINE_STATES` for
/// every program this file builds, verified by construction (modest `code.len()`/slots, no `Mul`,
/// bounded `Call` counts) the same way `guard_counterexamples.rs` verifies it for the identical
/// balanced-tree shape.
///
/// **PREFER THIS TO BARE `lower_tm` ANYWHERE NEAR THE CEILING.** Past `MAX_MACHINE_STATES`,
/// `lower_tm` does not fail — `Builder::state`/`accept` is the one choke point every lowering
/// function shares, so `lower_tm` silently returns a degenerate machine pinned at EXACTLY the
/// ceiling. Printed bare, `1000000` reads as a real measurement; it is the refusal `lower_tm_guarded`
/// was built to make visible (see that function's own doc comment), wearing the costume of a number.
fn lowered(prog: &Program, enc: &dyn Encoding) -> Option<Machine> {
    lower_tm_guarded(prog, enc).map(|(m, _)| m)
}

/// A table cell for a `lowered` result: the state count, or the refusal spelled out instead of a
/// number that would otherwise look like one.
fn states_col(m: &Option<Machine>) -> String {
    m.as_ref().map_or_else(|| format!("REFUSED(>={MAX_MACHINE_STATES})"), |m| m.states.len().to_string())
}

/// Token-cheap statement whose lowering is instruction-rich.
fn wide_src(n: usize) -> String {
    let mut s = String::from("fn main() {\n");
    for i in 0..n {
        s.push_str(&format!("  let v{i} = {i} + 1;\n"));
    }
    s.push_str("  0\n}\nmain()");
    s
}

/// A chain of `Bin` ops in one expression: maximum instructions per token.
fn chain_src(n: usize) -> String {
    let mut s = String::from("1");
    for _ in 0..n {
        s.push_str(" + 1");
    }
    s
}

/// FLAT and WIDE: `n` sibling top-level functions, each of constant depth. This is the direction
/// `MAX_LOWER_DEPTH` does NOT bound — siblings live in a `LetRecGroup`'s `Vec`, not nested.
fn wide_fns_src(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        s.push_str(&format!("fn f{i}(x) {{ x + {i} }}\n"));
    }
    s.push_str("f0(1)");
    s
}

/// BALANCED, so depth is log2(n) and `MAX_LOWER_DEPTH` never bites: this is the shape that can spend
/// the whole `MAX_TOKENS` budget on instructions. `n` is rounded up to a power of two.
fn balanced_src(n: usize) -> String {
    fn build(lo: usize, hi: usize) -> String {
        if hi - lo <= 1 {
            return "1".into();
        }
        let mid = (lo + hi) / 2;
        format!("({} + {})", build(lo, mid), build(mid, hi))
    }
    build(0, n.max(2))
}

fn token_count(src: &str) -> usize {
    redextape_core::lexer::lex(src).0.len()
}

/// `src` parsed, or `None` if it is over `MAX_TOKENS` or the parser reports anything.
fn front_door(src: &str) -> Option<redextape_core::ast::Program> {
    if token_count(src) > MAX_TOKENS {
        return None;
    }
    let (prog, ds) = parse(src);
    prog.filter(|_| ds.is_empty())
}

/// `src` parsed, or `None` if the front door or the type checker refuses it.
///
/// No section may desugar what the type checker refuses. It refuses the depth that `desugar` does not
/// guard: a program within `MAX_TOKENS` can still nest deeply enough to overflow the stack there.
fn accepted(src: &str) -> Option<redextape_core::ast::Program> {
    front_door(src).filter(|prog| result_type(prog).is_ok())
}

/// The largest `n` that `ok` accepts, and the first it refuses. It doubles and then bisects, so `ok`
/// must refuse every `n` past the first it refuses.
///
/// If `ok` refuses 1, both are 1. If `ok` still holds where the doubling stops, the second was not
/// refused.
fn last_accepted(ok: impl Fn(usize) -> bool) -> (usize, usize) {
    let (mut lo, mut hi) = (1usize, 1usize);
    while ok(hi) && hi < 200_000 {
        lo = hi;
        hi *= 2;
    }
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if ok(mid) { lo = mid } else { hi = mid }
    }
    (lo, hi)
}

fn part_a() {
    println!("=== A. how far each generator gets: source -> code.len() (MAX_TOKENS = {MAX_TOKENS}) ===");
    println!("{:<14} {:>10} {:>10} {:>10} {:>10}", "generator", "n", "tokens", "code.len", "instr/tok");
    for (name, mk) in
        [("wide_let", wide_src as fn(usize) -> String), ("bin_chain", chain_src), ("wide_fns", wide_fns_src)]
    {
        for n in [100usize, 1_000, 5_000, 8_000, 12_000, 20_000] {
            let src = mk(n);
            let toks = token_count(&src);
            if toks > MAX_TOKENS {
                println!("{name:<14} {n:>10} {toks:>10}   REJECTED at the front door");
                break;
            }
            let (prog, ds) = parse(&src);
            let (Some(prog), true) = (prog, ds.is_empty()) else {
                println!("{name:<14} {n:>10} {toks:>10}   parse errors: {ds:?}");
                break;
            };
            // Asked here and not through `accepted`, so that the row can give the reason.
            if let Err(ds) = result_type(&prog) {
                println!("{name:<14} {n:>10} {toks:>10}   REJECTED by the type checker: {}", ds[0].message);
                break;
            }
            let core = desugar(&prog);
            match lower_rxm(&core) {
                Ok(p) => {
                    let ratio = p.code.len() as f64 / toks as f64;
                    println!(
                        "{name:<14} {n:>10} {toks:>10} {:>10} {ratio:>10.3}   slots={}",
                        p.code.len(),
                        n_slots_of(&p)
                    );
                }
                Err(e) => println!("{name:<14} {n:>10} {toks:>10}   lower_rxm {e:?}"),
            }
        }
    }
}

/// One `Program` of `n` copies of `instr`, terminated by `Halt`.
fn repeated(instr: Instr, n: usize) -> Program {
    let mut code: Vec<Instr> = std::iter::repeat_n(instr, n).collect();
    code.push(Instr::Halt);
    Program { code, labels: Vec::new() }
}

fn part_b() {
    println!();
    println!("=== B. states per instruction, by kind and encoding ===");
    println!("{:<12} {:>8} {:>12} {:>12} {:>10} {:>10}", "instr", "n", "unary", "binary", "u/instr", "b/instr");
    let kinds: Vec<(&str, Instr)> = vec![
        ("Halt", Instr::Halt),
        ("Li", Instr::Li(Reg::Loc(1), 7)),
        ("Mov", Instr::Mov(Reg::Loc(1), Reg::Loc(2))),
        ("Bin(Add)", Instr::Bin(BinOp::Add, Reg::Loc(1), Reg::Loc(2), Reg::Loc(3))),
        ("Bin(Lt)", Instr::Bin(BinOp::Lt, Reg::Loc(1), Reg::Loc(2), Reg::Loc(3))),
        ("Nil", Instr::Nil(Reg::Loc(1))),
        ("Cons", Instr::Cons(Reg::Loc(1), Reg::Loc(2), Reg::Loc(3))),
        ("Head", Instr::Head(Reg::Loc(1), Reg::Loc(2))),
        ("Tail", Instr::Tail(Reg::Loc(1), Reg::Loc(2))),
        ("IsEmpty", Instr::IsEmpty(Reg::Loc(1), Reg::Loc(2))),
        ("Box", Instr::Box(Reg::Loc(1), Reg::Loc(2))),
        ("BoxGet", Instr::BoxGet(Reg::Loc(1), Reg::Loc(2))),
        ("BoxSet", Instr::BoxSet(Reg::Loc(1), Reg::Loc(2))),
        ("Jmp", Instr::Jmp("end".into())),
        ("Jz", Instr::Jz(Reg::Loc(1), "end".into())),
    ];
    for (name, instr) in kinds {
        for n in [64usize, 256] {
            let mut prog = repeated(instr.clone(), n);
            // `Jmp`/`Jz` need their target to exist, or the gadget degenerates.
            prog.labels.push(("end".into(), prog.code.len() - 1));
            // `lowered()`, not bare `lower_tm` — see that helper's doc: a refusal printed bare reads as
            // a real state count. None of these small (n <= 256) programs is expected to refuse; this
            // is what makes that honest rather than assumed.
            let mu = lowered(&prog, &Unary::default());
            let mb = lowered(&prog, &Binary::default());
            if n == 256 {
                let u_ratio =
                    mu.as_ref().map_or_else(|| "-".to_string(), |m| format!("{:.2}", m.states.len() as f64 / n as f64));
                let b_ratio =
                    mb.as_ref().map_or_else(|| "-".to_string(), |m| format!("{:.2}", m.states.len() as f64 / n as f64));
                println!(
                    "{name:<12} {n:>8} {:>12} {:>12} {u_ratio:>10} {b_ratio:>10}",
                    states_col(&mu),
                    states_col(&mb)
                );
            }
        }
    }

    println!();
    println!("--- Call/Ret: the O(n_loc^2) frame gadget, scaled in BOTH directions ---");
    println!(
        "{:>8} {:>8} {:>10} {:>12} {:>12} {:>10} {:>10}",
        "n_loc", "calls", "code.len", "unary", "binary", "u/instr", "b/instr"
    );
    for n_loc in [4usize, 16, 64, 128] {
        for n in [16usize, 64] {
            let mut code = vec![Instr::Li(Reg::Loc(n_loc as u32), 1)];
            for _ in 0..n {
                code.push(Instr::Call("sub".into()));
            }
            code.push(Instr::Halt);
            let sub_at = code.len();
            code.push(Instr::Li(Reg::Rr, 1));
            code.push(Instr::Ret);
            let prog = Program { code, labels: vec![("sub".into(), sub_at)] };
            let len = prog.code.len();
            let mu = lowered(&prog, &Unary::default());
            let mb = lowered(&prog, &Binary::default());
            let u_ratio =
                mu.as_ref().map_or_else(|| "-".to_string(), |m| format!("{:.1}", m.states.len() as f64 / len as f64));
            let b_ratio =
                mb.as_ref().map_or_else(|| "-".to_string(), |m| format!("{:.1}", m.states.len() as f64 / len as f64));
            println!(
                "{n_loc:>8} {n:>8} {len:>10} {:>12} {:>12} {u_ratio:>10} {b_ratio:>10}",
                states_col(&mu),
                states_col(&mb)
            );
        }
    }
}

/// The largest `code.len()` each generator reaches before SOMETHING upstream refuses it. Bisects on
/// `n` so the answer is the real ceiling, not the coarsest grid point below it.
fn part_c() {
    println!();
    println!("=== C. bisected ceiling: the largest code.len() reachable from source ===");
    let gens: Vec<Gen> = vec![("wide_let", wide_src), ("bin_chain", chain_src), ("wide_fns", wide_fns_src)];
    for (name, mk) in gens {
        let ok = |n: usize| -> Option<usize> {
            let core = desugar(&accepted(&mk(n))?);
            lower_rxm(&core).ok().map(|p| p.code.len())
        };
        let (lo, hi) = last_accepted(|n| ok(n).is_some());
        let src = mk(lo);
        let code_len = ok(lo).unwrap_or(0);
        println!(
            "{name:<12} max n={lo:<8} tokens={:<8} code.len={code_len:<8}  (n={hi} is the first refusal)",
            token_count(&src)
        );
    }
}

/// The largest machine a depth-limited program builds. Its `wide_let` and `bin_chain` rows print
/// `REFUSED`, so this section is not a floor the ceiling must clear; the largest entry in section G is.
/// See the design doc's §3.2.
fn part_d() {
    println!();
    println!("=== D. depth-limited machine shape ===");
    println!("size_of::<State>() = {} bytes (heap for `name` and `rules` is on top)", size_of::<State>());
    println!("{:<12} {:>8} {:>10} {:>12} {:>12} {:>12}", "generator", "n", "code.len", "unary", "binary", "u rules");
    let gens: Vec<GenAt> = vec![
        ("wide_let", wide_src as fn(usize) -> String, 577),
        ("bin_chain", chain_src, 579),
        ("wide_fns", wide_fns_src, 578),
    ];
    for (name, mk, n) in gens {
        let Some(prog) = accepted(&mk(n)) else {
            println!("{name:<12} {n:>8}   refused by the front door or the type checker");
            continue;
        };
        let core = desugar(&prog);
        let Ok(p) = lower_rxm(&core) else {
            println!("{name:<12} {n:>8}   lower_rxm refused");
            continue;
        };
        let mu = lowered(&p, &Unary::default());
        let mb = lowered(&p, &Binary::default());
        let rules = mu
            .as_ref()
            .map_or_else(|| "-".to_string(), |m| m.states.iter().map(|s| s.rules.len()).sum::<usize>().to_string());
        println!("{name:<12} {n:>8} {:>10} {:>12} {:>12} {rules:>12}", p.code.len(), states_col(&mu), states_col(&mb));
    }
}

/// The largest `NodeId` each generator mints in a program the type checker accepts. This is the floor a
/// `seeded` ceiling must clear.
fn part_e() {
    println!();
    println!("=== E. largest NodeId minted from source ===");
    let gens: Vec<Gen> =
        vec![("wide_let", wide_src as fn(usize) -> String), ("bin_chain", chain_src), ("wide_fns", wide_fns_src)];
    for (name, mk) in gens {
        // Checking the widest programs is slow, so ask first about the longest one the front door admits:
        // if that is accepted, there is nothing left to search.
        let (longest, _) = last_accepted(|n| front_door(&mk(n)).is_some());
        let (n, prog) = accepted(&mk(longest)).map(|prog| (longest, prog)).unwrap_or_else(|| {
            let (n, _) = last_accepted(|n| accepted(&mk(n)).is_some());
            (n, accepted(&mk(n)).expect("the type checker accepts every generator at n = 1"))
        });
        let (_core, spans) = desugar_mapped(&prog);
        let max_id = spans.iter().map(|(id, _)| *id).max().unwrap_or(0);
        println!("{name:<12} n={n:<8} tokens={:<8} max NodeId={max_id}", token_count(&mk(n)));
    }
}

/// THE REAL FRONT-DOOR WORST CASE. A balanced tree is depth-log, so `MAX_LOWER_DEPTH` never fires and
/// the whole `MAX_TOKENS` budget goes into instructions AND slots — both of which the per-instruction
/// state cost scales with. Ramps upward and prints each step, so an OOM kill still leaves the last
/// good row on stdout.
fn part_f() {
    println!();
    println!("=== F. balanced tree: the shape MAX_LOWER_DEPTH does not bound ===");
    println!(
        "{:>8} {:>8} {:>10} {:>8} {:>14} {:>14} {:>10}",
        "n", "tokens", "code.len", "slots", "unary", "binary", "b/instr"
    );
    for n in [64usize, 256, 1_024, 4_096, 8_192, 16_384, 32_768] {
        let src = balanced_src(n);
        let toks = token_count(&src);
        if toks > MAX_TOKENS {
            println!("{n:>8} {toks:>8}   REJECTED at the front door (MAX_TOKENS)");
            break;
        }
        let Some(prog) = accepted(&src) else {
            println!("{n:>8} {toks:>8}   refused by the parser or the type checker");
            break;
        };
        let core = desugar(&prog);
        let Ok(p) = lower_rxm(&core) else {
            println!("{n:>8} {toks:>8}   lower_rxm refused (TooDeep)");
            continue;
        };
        let slots = n_slots_of(&p);
        let mu = lowered(&p, &Unary::default());
        let mb = lowered(&p, &Binary::default());
        let b_ratio = mb
            .as_ref()
            .map_or_else(|| "-".to_string(), |m| format!("{:.0}", m.states.len() as f64 / p.code.len() as f64));
        println!(
            "{n:>8} {toks:>8} {:>10} {slots:>8} {:>14} {:>14} {b_ratio:>10}",
            p.code.len(),
            states_col(&mu),
            states_col(&mb)
        );
    }
}

/// A FLOOR FOR THE CEILING: what the entries of `FIRST_ORDER_DEMOS` cost. A cap must clear the largest of
/// these by a wide margin. Most of the site's examples are not entries, and some of those build larger
/// machines, so section I shows how close the site comes to the ceiling.
fn part_g() {
    println!();
    println!("=== G. the entries of FIRST_ORDER_DEMOS ===");
    println!("{:>6} {:>8} {:>8} {:>10} {:>10}  program", "tokens", "code.len", "slots", "unary", "binary");
    let (mut worst_u, mut worst_b, mut refused) = (0usize, 0usize, 0usize);
    for src in FIRST_ORDER_DEMOS {
        let short: String = src.chars().take(46).collect();
        let Some((u, b)) = cost_row(token_count(src), accepted(src), &short) else {
            refused += 1;
            continue;
        };
        worst_u = worst_u.max(u);
        worst_b = worst_b.max(b);
    }
    println!("MOST STATES OF ANY FIRST_ORDER_DEMOS ENTRY: unary={worst_u} binary={worst_b}{}", refused_note(refused));
}

/// Prints one row of section G or I and returns its `Unary` and `Binary` state counts, or `None` when the
/// program or either machine was refused.
///
/// Uses `lowered()`, not bare `lower_tm` — see that helper's doc. A refusal printed bare would read as a real
/// state count in the two sections that recalibrate `MAX_MACHINE_STATES`. No row is expected to refuse, but
/// `states_col` says so honestly if a future one ever does, instead of printing a number that lies.
fn cost_row(size: usize, prog: Option<redextape_core::ast::Program>, label: &str) -> Option<(usize, usize)> {
    let Some(prog) = prog else {
        println!("  refused before lowering: {label}");
        return None;
    };
    let Ok(p) = lower_program(&desugar(&prog)) else {
        println!("  lower refused: {label}");
        return None;
    };
    let mu = lowered(&p, &Unary::default());
    let mb = lowered(&p, &Binary::default());
    println!(
        "{size:>6} {:>8} {:>8} {:>10} {:>10}  {label}",
        p.code.len(),
        n_slots_of(&p),
        states_col(&mu),
        states_col(&mb)
    );
    Some((mu?.states.len(), mb?.states.len()))
}

/// The end of section G's and I's last line. A row whose program or either machine is refused is left out
/// whole, so a largest found without it must not read as the largest of all.
fn refused_note(refused: usize) -> String {
    if refused == 0 { String::new() } else { format!(" WITHOUT THE {refused} REFUSED ABOVE") }
}

/// How close the site comes to the ceiling: what each example it ships costs, measured as section G
/// measures its entries. `bytes` stands where G has `tokens`, because `token_count` lexes redextape alone.
fn part_i() {
    println!();
    println!("=== I. the site's examples ===");
    println!("{:>6} {:>8} {:>8} {:>10} {:>10}  example", "bytes", "code.len", "slots", "unary", "binary");
    let (mut worst_u, mut worst_b, mut refused) = ((0usize, String::new()), (0usize, String::new()), 0usize);
    for (name, language, src) in site_examples() {
        let (prog, ds) = language.parse(&src, ParseFor::Run);
        let prog = prog.filter(|prog| ds.is_empty() && result_type(prog).is_ok());
        let Some((u, b)) = cost_row(src.len(), prog, &name) else {
            refused += 1;
            continue;
        };
        worst_u = worst_u.max((u, name.clone()));
        worst_b = worst_b.max((b, name));
    }
    println!(
        "MOST STATES OF ANY SITE EXAMPLE: unary={} ({}) binary={} ({}), {:.1}x under the ceiling{}",
        worst_u.0,
        worst_u.1,
        worst_b.0,
        worst_b.1,
        MAX_MACHINE_STATES as f64 / worst_u.0.max(worst_b.0) as f64,
        refused_note(refused)
    );
}

/// Bytes per state, measured as RSS delta rather than estimated from `size_of`. `State` carries a
/// heap `String` name and a `Vec<Rule>`, so `size_of::<State>()` understates it badly.
fn part_h() {
    println!();
    println!("=== H. measured bytes per state (RSS delta) ===");
    fn rss_kb() -> usize {
        std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<usize>().ok()))
            .map_or(0, |pages| pages * 4)
    }
    println!("{:>10} {:>12} {:>12} {:>14} {:>12}", "tokens", "code.len", "states", "RSS delta MB", "bytes/state");
    for n in [256usize, 1_024, 2_048] {
        let src = balanced_src(n);
        let Some(prog) = accepted(&src) else {
            println!("{:>10}   refused by the front door or the type checker", token_count(&src));
            continue;
        };
        let core = desugar(&prog);
        let Ok(p) = lower_rxm(&core) else {
            println!("{:>10}   lower_rxm refused", token_count(&src));
            continue;
        };
        let before = rss_kb();
        let m = lowered(&p, &Binary::default());
        let after = rss_kb();
        let delta_kb = after.saturating_sub(before);
        match &m {
            Some(mach) => {
                let states = mach.states.len();
                println!(
                    "{:>10} {:>12} {states:>12} {:>14.1} {:>12.0}",
                    token_count(&src),
                    p.code.len(),
                    delta_kb as f64 / 1024.0,
                    (delta_kb * 1024) as f64 / states as f64
                );
            }
            None => println!(
                "{:>10} {:>12} {:>12} {:>14.1}   REFUSED(>={MAX_MACHINE_STATES}) -- bytes/state cannot be measured past the ceiling",
                token_count(&src),
                p.code.len(),
                "-",
                delta_kb as f64 / 1024.0
            ),
        }
        drop(m);
    }
}

fn main() {
    part_h();
    part_a();
    part_b();
    part_c();
    part_d();
    part_e();
    part_g();
    part_i();
    part_f();
}
