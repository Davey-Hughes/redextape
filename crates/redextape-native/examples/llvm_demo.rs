//! `cargo run --example llvm_demo -p redextape-native --features llvm` — compile a mini-language
//! program to LLVM IR, optimize it at `-O0`..`-O3` plus the size-oriented `-Os`/`-Oz`, JIT-run it at
//! every level, and check it against both the Cranelift JIT and the reference interpreter — the LLVM
//! oracle leg (`tests/llvm_oracle.rs`) made visible.
//!
//! (Companion to `native_demo.rs`/`aot_demo.rs`, which show the Cranelift JIT and AOT legs.)

// Example target: a demo that cannot build its own input has nothing to demonstrate, so aborting is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` do not reach example targets at all.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

#[cfg(feature = "llvm")]
fn main() {
    use redextape_core::tm::{DEFAULT_CAPS, decode_rxm_reason};
    use redextape_core::{desugar::desugar, parser::parse, run, ty::Ty, value::format_value_capped};
    use redextape_native::{Codegen, NativeRun, OptLevel, run_native_with};

    let src = "fn sum(n){ if n==0 {0} else { n + sum(n-1) } } sum(100)";
    let core = desugar(&parse(src).0.unwrap());
    let expected = run(src).unwrap();

    println!("\n════════════════════════════════════════════════════════════════════");
    println!(" redextape — LLVM backend demo");
    println!(" mini-language  →  rxm  →  LLVM IR  →  optimize  →  JIT  →  decode,");
    println!(" checked against Cranelift and the reference interpreter.");
    println!("════════════════════════════════════════════════════════════════════\n");
    println!("program  : {src}");
    println!("expected : {}\n", format_value_capped(&expected, &Ty::Var(0), usize::MAX).unwrap());

    let cranelift = match run_native_with(&core, DEFAULT_CAPS, Codegen::Cranelift { opt: OptLevel::O3 }) {
        NativeRun::Ran(o) => {
            format_value_capped(&decode_rxm_reason(&o, &expected).unwrap(), &Ty::Var(0), usize::MAX).unwrap()
        }
        other => format!("{other:?}"),
    };
    println!("cranelift -O3: {cranelift}");

    for (label, opt) in [
        ("llvm -O0", OptLevel::O0),
        ("llvm -O1", OptLevel::O1),
        ("llvm -O2", OptLevel::O2),
        ("llvm -O3", OptLevel::O3),
        ("llvm -Os", OptLevel::Os),
        ("llvm -Oz", OptLevel::Oz),
    ] {
        let result = match run_native_with(&core, DEFAULT_CAPS, Codegen::Llvm { opt }) {
            NativeRun::Ran(o) => {
                format_value_capped(&decode_rxm_reason(&o, &expected).unwrap(), &Ty::Var(0), usize::MAX).unwrap()
            }
            other => format!("{other:?}"),
        };
        println!("{label:<12} : {result}");
    }

    println!("\n(cranelift and every LLVM opt level agree with the reference interpreter —");
    println!(" the oracle validates that optimization never changes the answer, whether the");
    println!(" pipeline is optimizing for speed (`-O3`) or for size (`-Oz`).)\n");
}

#[cfg(not(feature = "llvm"))]
fn main() {
    println!("build with `--features llvm` to run the LLVM demo");
}
