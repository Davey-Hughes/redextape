//! Regenerates the checked-in `.tm` fixtures `tests/tm_header.rs` pins against.
//!
//! This is not an `#[ignore]`d test in `tests/tm_header.rs`: `scripts/check-slow.sh` runs
//! `cargo test --release --workspace -- --ignored`, which selects *every* ignored test regardless of its
//! reason string, so the "slow tier" job — whose whole purpose is verification — would silently rewrite
//! a checked-in source file on every run. Under `--all` it would be worse: the regenerator and the drift
//! check (`the_fixture_is_what_the_compiler_emits`) would share a binary, so if the regenerator ran
//! first the drift check would compare the fixture against a file it had just written and pass
//! unconditionally. A function that asserts nothing and writes to the source tree is not a test, so it
//! lives here instead, run only when a developer deliberately asks:
//!
//!     cargo run --example regen_fixtures -p redextape-core
//!
//! Regenerates ALL fixtures — do not add a second `#[ignore]`d writer for a new one; extend the
//! list below instead.

// Example target: a demo that cannot build its own input has nothing to demonstrate, so aborting is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` do not reach example targets at all.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::{BinOp, Core, NodeGen};
use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{EncodingKind, TM_DEFAULT_CAPS, print_tm_with, run_tm_described};
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;

#[path = "common/allocator.rs"]
mod allocator;

/// Parse, typecheck and desugar `src`, returning the `Core` and its top-level type together. The
/// integration tests share one copy in `tests/common/mod.rs`; this example keeps its own.
fn core_and_ty(src: &str) -> (Core, Ty) {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors for {src}: {ds:?}");
    let prog = prog.expect("a program");
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors for {src}: {e:?}"));
    (desugar(&prog), ty)
}

/// Compile `core` with top-level type `ty` under `kind` and write the self-describing text to
/// `relative_path` (under this crate's manifest directory), printing the path so the developer sees
/// what changed.
fn write_core_fixture(core: &Core, ty: Ty, kind: EncodingKind, relative_path: &str) {
    let d = run_tm_described(core, kind, ty, TM_DEFAULT_CAPS)
        .unwrap_or_else(|r| panic!("{relative_path} did not run: {r:?}"));
    let path = format!("{}/{relative_path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&path, print_tm_with(&d.machine, &d.header)).unwrap_or_else(|e| panic!("write {path}: {e}"));
    println!("wrote {path}");
}

/// Compile `src` under `kind` and write the self-describing text to `relative_path`.
fn write_fixture(src: &str, kind: EncodingKind, relative_path: &str) {
    let (core, ty) = core_and_ty(src);
    write_core_fixture(&core, ty, kind, relative_path);
}

fn signed_list_neg1_2() -> (Core, Ty) {
    let mut g = NodeGen::default();
    let cons = |g: &mut NodeGen, head: Core, tail: Core| {
        let callee = Box::new(Core::Var(g.fresh(), "cons".into()));
        Core::Apply(g.fresh(), callee, vec![head, tail])
    };
    let nil = Core::Var(g.fresh(), "nil".into());
    let lhs = Box::new(Core::Int(g.fresh(), 1));
    let rhs = Box::new(Core::Int(g.fresh(), 2));
    let diff = Core::BinOp(g.fresh(), BinOp::ISub, lhs, rhs);
    let two = Core::Int(g.fresh(), 2);
    let tail = cons(&mut g, two, nil);
    (cons(&mut g, diff, tail), Ty::List(Box::new(Ty::Int)))
}

fn main() {
    // The unary fixture: `Unary::init_work()` is empty, so this one carries no `tape 1` line.
    write_fixture("cons(1, cons(2, nil))", EncodingKind::Unary, "tests/fixtures/list_1_2.tm");
    // The binary fixture: `Binary::init_work()` lays out a real `#`-delimited bank, so this is the one
    // that exercises a `tape 1` line round-tripping through an actual file.
    write_fixture("cons(1, cons(2, nil))", EncodingKind::Binary, "tests/fixtures/list_1_2_binary.tm");
    // The signed unary fixture: exercises ZigZag negative integers inside a cons list (`[-1, 2]`).
    let (signed_core, signed_ty) = signed_list_neg1_2();
    write_core_fixture(&signed_core, signed_ty, EncodingKind::Unary, "tests/fixtures/list_neg1_2.tm");
}
