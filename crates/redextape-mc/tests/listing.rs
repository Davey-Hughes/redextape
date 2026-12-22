//! The machine code listing over the snapshot corpus, on each target the build has and both listings: its rows
//! cover each function's bytes, every byte decodes, every relocation is named on its row, and every pc a row
//! carries is one a clif row of the same listing carries.

// Test target: a failure IS the report, so panicking is deliberate, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
#![cfg(any(feature = "x86", feature = "arm64"))]

use std::collections::BTreeSet;
use std::path::PathBuf;

use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{Program, lower_program, parse_rxm};
use redextape_mc::{McListing, McRowKind, Target, machine_listing};
use redextape_native::{Listing, build_listing, machine_code};

const SNAPSHOT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../redextape-native/snapshots");

/// Every snapshot's program with its key, read back from its header as `redextape-clif`'s tests read it.
fn corpus() -> Vec<(String, Program)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(SNAPSHOT_DIR)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "clif"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            let mut lines = text.lines();
            let key = lines.next().and_then(|line| line.strip_prefix(";; ")).unwrap().to_string();
            assert_eq!(lines.next(), Some(";; source:"), "{key}: no source marker");
            let mut src = String::new();
            for line in lines.take_while(|line| !line.starts_with(";; ==== ")) {
                src.push_str(if line == ";;" { "" } else { line.strip_prefix(";;   ").unwrap() });
                src.push('\n');
            }
            let prog = if key.starts_with("rxm-") {
                parse_rxm(&src).0.unwrap()
            } else {
                lower_program(&desugar(&parse(&src).0.unwrap())).unwrap()
            };
            (key, prog)
        })
        .collect()
}

const TARGETS: &[Target] = &[
    #[cfg(feature = "x86")]
    Target::X86_64,
    #[cfg(feature = "arm64")]
    Target::Arm64,
];
const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimized];

fn each(mut check: impl FnMut(&str, &Program, Target, Listing, &McListing)) {
    for (key, prog) in corpus() {
        for &target in TARGETS {
            for listing in LISTINGS {
                let rows = machine_listing(&prog, listing, target).unwrap();
                check(&key, &prog, target, listing, &rows);
            }
        }
    }
}

#[test]
fn the_rows_cover_each_functions_bytes_in_order() {
    each(|key, prog, target, listing, rows| {
        let funcs = machine_code(prog, listing, target.triple()).unwrap();
        assert_eq!(rows.functions.len(), funcs.len(), "{key}");
        for (k, func) in funcs.iter().enumerate() {
            assert_eq!(rows.functions[k].size as usize, func.bytes.len(), "{key}");
            let insts: Vec<_> =
                rows.rows.iter().filter(|r| r.kind == McRowKind::Inst && r.function as usize == k).collect();
            let mut at = 0;
            let mut hex = String::new();
            for row in &insts {
                assert_eq!(row.offset, at, "{key} {target:?} {listing:?} u{k}: a gap or an overlap");
                at += u32::try_from(row.bytes.len() / 2).unwrap();
                hex.push_str(&row.bytes);
            }
            let want: String = func.bytes.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, want, "{key} {target:?} {listing:?} u{k}");
            let first = rows.functions[k].first_row as usize;
            assert_eq!(rows.rows[first].kind, McRowKind::Function, "{key}");
        }
    });
}

/// No row the decoder refused, and no zeros decoded as code, which no refusal shows since `00 00` decodes (x86-64's
/// `addb %al, (%rax)`): no instruction Cranelift emits for the corpus is all zeros.
#[test]
fn every_byte_of_the_corpus_decodes_and_no_zeros_read_as_code() {
    let mut wrong = Vec::new();
    each(|key, _, target, listing, rows| {
        for row in rows.rows.iter().filter(|r| r.kind == McRowKind::Inst) {
            let refused = row.text.starts_with(".byte") || row.text.starts_with(".inst");
            let zeros_as_code = !row.text.starts_with('.') && row.bytes.bytes().all(|b| b == b'0');
            if refused || zeros_as_code {
                wrong.push(format!("{key} {target:?} {listing:?} u{} {:04x}: {}", row.function, row.offset, row.text));
            }
        }
    });
    assert!(wrong.is_empty(), "{} rows:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_relocation_is_named_on_its_row_and_every_direct_call_has_one() {
    let mut indirect_calls = std::collections::BTreeMap::new();
    let mut direct_calls = std::collections::BTreeMap::new();
    each(|key, prog, target, listing, rows| {
        let funcs = machine_code(prog, listing, target.triple()).unwrap();
        for (k, func) in funcs.iter().enumerate() {
            for reloc in &func.relocs {
                let row = rows
                    .rows
                    .iter()
                    .find(|r| {
                        r.kind == McRowKind::Inst
                            && r.function as usize == k
                            && r.offset <= reloc.offset
                            && reloc.offset < r.offset + u32::try_from(r.bytes.len() / 2).unwrap()
                    })
                    .unwrap();
                assert!(
                    row.callee.as_deref().is_some_and(|c| c.starts_with(&format!("u0:{} ", reloc.callee))),
                    "{key}"
                );
            }
        }
        for row in &rows.rows {
            let call = row.text.starts_with("callq ") || row.text.starts_with("bl ") || row.text.starts_with("blr ");
            assert!(!call || row.callee.is_some(), "{key} {target:?}: {} names nothing", row.text);
            if row.text.starts_with("callq *%") || row.text.starts_with("blr ") {
                *indirect_calls.entry(target.name()).or_insert(0usize) += 1;
            } else if call {
                *direct_calls.entry(target.name()).or_insert(0usize) += 1;
            }
        }
    });
    assert_eq!(indirect_calls.len(), TARGETS.len(), "missing indirect calls for a target: {indirect_calls:?}");
    assert_eq!(direct_calls.len(), TARGETS.len(), "missing direct calls for a target: {direct_calls:?}");
}

#[test]
fn every_pc_a_row_carries_is_a_clif_rows() {
    each(|key, prog, target, listing, rows| {
        let clif = build_listing(prog, listing).unwrap();
        for (k, func) in clif.iter().enumerate() {
            let pcs: BTreeSet<u32> = func
                .layout
                .blocks()
                .flat_map(|b| func.layout.block_insts(b))
                .map(|inst| func.srcloc(inst))
                .filter(|loc| !loc.is_default())
                .map(|loc| loc.bits())
                .collect();
            for row in rows.rows.iter().filter(|r| r.function as usize == k) {
                if let Some(pc) = row.pc {
                    assert!(pcs.contains(&pc), "{key} {target:?} {listing:?}: pc{pc} is on no clif row of u{k}");
                }
            }
        }
    });
}

/// Spec §8: every row inside a source-location range carries that range's pc, asked of the ranges `machine_code`
/// returns rather than through `pc_at`, and a row in no range, or one that is not an instruction, carries none.
#[test]
fn every_row_inside_a_range_carries_its_pc() {
    let mut in_range = 0;
    each(|key, prog, target, listing, rows| {
        let funcs = machine_code(prog, listing, target.triple()).unwrap();
        for (k, func) in funcs.iter().enumerate() {
            for row in rows.rows.iter().filter(|r| r.function as usize == k) {
                let range = func.ranges.iter().find(|r| r.start <= row.offset && row.offset < r.end);
                let want = if row.kind == McRowKind::Inst { range.map(|r| r.pc) } else { None };
                assert_eq!(
                    row.pc, want,
                    "{key} {target:?} {listing:?} u{k} {:04x} {:?}: {}",
                    row.offset, row.kind, row.text
                );
                in_range += usize::from(want.is_some());
            }
        }
    });
    assert!(in_range > 0, "no row of the corpus is inside a range");
}

/// Spec §8: prologue rows carry no pc. The prologue is the code before a function's first range; it carries no source
/// location, so `machine_code` makes no range there, which the test above cannot tell from a range carrying the
/// default location's bits. It must occur on every target and at every level, so that a range made for one of them
/// cannot hide its prologue from the test.
#[test]
fn prologue_rows_carry_no_pc() {
    let mut prologue = std::collections::BTreeMap::new();
    each(|key, prog, target, listing, rows| {
        let funcs = machine_code(prog, listing, target.triple()).unwrap();
        for (k, func) in funcs.iter().enumerate() {
            let first_range = func.ranges.first().map_or(u32::MAX, |r| r.start);
            for row in rows.rows.iter().filter(|r| r.function as usize == k && r.kind == McRowKind::Inst) {
                if row.offset < first_range {
                    assert_eq!(row.pc, None, "{key} {target:?} {listing:?} u{k} {:04x}: {}", row.offset, row.text);
                    *prologue.entry((target.name(), format!("{listing:?}"))).or_insert(0) += 1;
                }
            }
        }
    });
    assert_eq!(prologue.len(), TARGETS.len() * LISTINGS.len(), "a target or level with no prologue row: {prologue:?}");
}

#[test]
fn x86_rows_have_both_syntaxes_and_arm64_rows_one() {
    each(|key, _, target, _, rows| {
        for row in rows.rows.iter().filter(|r| r.kind == McRowKind::Inst) {
            assert_eq!(row.intel.is_some(), target.name() == "x86-64", "{key}: {}", row.text);
        }
    });
}

/// A listing's target serialises as the string its package's `target()` export returns, `Target::name`'s, so a page
/// can compare the two.
#[test]
fn a_listings_target_serialises_as_its_packages_target_export() {
    let (key, prog) = corpus().swap_remove(0);
    for &target in TARGETS {
        let rows = machine_listing(&prog, Listing::AsBuilt, target).unwrap();
        assert_eq!(serde_json::to_value(rows.target).unwrap(), serde_json::json!(target.name()), "{key}");
    }
}

#[cfg(feature = "x86")]
#[test]
fn machine_executable_matches_machine_listing_and_exposes_raw_bytes_and_relocs() {
    let src = include_str!("../../../web/src/examples/sum-to.rxt");
    let ast = redextape_core::parser::parse(src).0.unwrap();
    let prog = redextape_core::tm::lower_program(&redextape_core::desugar::desugar(&ast)).unwrap();
    let exec =
        redextape_mc::machine_executable(&prog, redextape_native::Listing::AsBuilt, redextape_mc::Target::X86_64)
            .unwrap();
    let listed =
        redextape_mc::machine_listing(&prog, redextape_native::Listing::AsBuilt, redextape_mc::Target::X86_64).unwrap();
    assert_eq!(exec.listing, listed);
    assert_eq!(exec.functions.len(), 2);
    assert_eq!(exec.functions[0].bytes.len(), 136);
    assert_eq!(exec.functions[1].bytes.len(), 176);
    assert_eq!(exec.rt_imports.len(), redextape_native::RtFn::ALL.len());
    assert!(exec.safe_depth > 0 && exec.safe_depth < 100_000);
    // Verify rt_enter (8), sum_to.0 (16), rt_leave (9) in $main and rt_tick (7) in Nat sum_to.0.
    let main_callees: Vec<(u32, bool)> = exec.functions[0].relocs.iter().map(|r| (r.callee, r.absolute)).collect();
    assert_eq!(main_callees, [(8, true), (16, false), (9, true)]);
    let sum_callees: Vec<(u32, bool)> = exec.functions[1].relocs.iter().map(|r| (r.callee, r.absolute)).collect();
    assert_eq!(sum_callees, [(7, true)]);

    // Signed arithmetic in signed.rxt keeps rt_trap (14) relocations pinned.
    let signed_src = include_str!("../../../web/src/examples/signed.rxt");
    let signed_ast = redextape_core::parser::parse(signed_src).0.unwrap();
    let signed_prog = redextape_core::tm::lower_program(&redextape_core::desugar::desugar(&signed_ast)).unwrap();
    let signed_exec = redextape_mc::machine_executable(
        &signed_prog,
        redextape_native::Listing::AsBuilt,
        redextape_mc::Target::X86_64,
    )
    .unwrap();
    assert_eq!(
        signed_exec.functions.iter().flat_map(|f| &f.relocs).filter(|r| r.callee == 14 && r.absolute).count(),
        2,
        "expected rt_trap relocations for signed addition and subtraction in signed.rxt"
    );
}

#[cfg(feature = "x86")]
#[test]
fn sum_to_x86_disassembly_uses_clean_symbols_hex_and_rip_relative() {
    let src = include_str!("../../../web/src/examples/sum-to.rxt");
    let ast = redextape_core::parser::parse(src).0.unwrap();
    let prog = redextape_core::tm::lower_program(&redextape_core::desugar::desugar(&ast)).unwrap();
    let listed = machine_listing(&prog, Listing::AsBuilt, Target::X86_64).unwrap();
    let insts: Vec<(&str, &str, Option<&str>)> = listed
        .rows
        .iter()
        .filter(|r| r.kind == McRowKind::Inst)
        .map(|r| (r.text.as_str(), r.intel.as_deref().unwrap(), r.callee.as_deref()))
        .collect();
    for expected in [
        ("movabsq $0x0, %rcx", "mov rcx, 0x0", Some("u0:8 rt_enter")),
        ("callq *%rcx", "call rcx", Some("u0:8 rt_enter")),
        ("jne 0x006e", "jne 0x006e", None),
        ("callq sum_to.0", "call sum_to.0", Some("u0:16 sum_to.0")),
        ("movq %r13, 0x8(%rsp)", "mov [rsp+0x8], r13", None),
        ("cmovbq 0x00a8(%rip), %rax", "cmovb rax, [rip+0x00a8]", None),
    ] {
        assert!(insts.contains(&expected), "missing expected row {expected:?}");
    }
    assert!(insts.iter().all(|(_, intel, _)| !intel.contains("short ")));
}

#[cfg(feature = "arm64")]
#[test]
fn sum_to_arm64_disassembly_uses_clean_symbols_and_padded_targets() {
    let src = include_str!("../../../web/src/examples/sum-to.rxt");
    let ast = redextape_core::parser::parse(src).0.unwrap();
    let prog = redextape_core::tm::lower_program(&redextape_core::desugar::desugar(&ast)).unwrap();
    let listed = machine_listing(&prog, Listing::AsBuilt, Target::Arm64).unwrap();
    let insts: Vec<(&str, Option<&str>)> = listed
        .rows
        .iter()
        .filter(|r| r.kind == McRowKind::Inst)
        .map(|r| (r.text.as_str(), r.callee.as_deref()))
        .collect();
    for expected in [
        ("ldr x11, 0x001c", None),
        (".8byte 0x0", Some("u0:8 rt_enter")),
        ("blr x11", Some("u0:8 rt_enter")),
        ("bl sum_to.0", Some("u0:16 sum_to.0")),
        ("cbnz x0, 0x0068", None),
    ] {
        assert!(insts.contains(&expected), "missing expected row {expected:?}");
    }
}

#[test]
fn signed_rxm_programs_decode_cleanly_on_x86_64_and_arm64() {
    let signed_arith_and_conv = "\
\tjmp\tmain
f:
\tiadd\tr0, a0, a1
\timul\tr1, r0, a1
\tisub\tr2, r1, a0
\tidiv\tr3, r2, a1
\timod\tr4, a0, a1
\tn2i\tr5, a1
\tiadd\tr6, r3, r4
\tiadd\tr7, r5, r6
\ti2n\trr, r7
\tret
main:
\tili\ta0, #-9223372036854775808
\tili\ta1, #9223372036854775807
\tcall\tf
\thalt
";
    let signed_comparisons = "\
\tjmp\tmain
f:
\ticmpeq\tr2, a0, a1
\ticmpne\tr3, a0, a1
\ticmplt\tr4, a0, a1
\ticmple\tr5, a0, a1
\ticmpgt\tr6, a0, a1
\ticmpge\tr7, a0, a1
\tili\tr8, #2
\tmul\tr3, r3, r8
\tili\tr8, #4
\tmul\tr4, r4, r8
\tili\tr8, #8
\tmul\tr5, r5, r8
\tili\tr8, #16
\tmul\tr6, r6, r8
\tili\tr8, #32
\tmul\tr7, r7, r8
\tadd\tr8, r2, r3
\tadd\tr9, r4, r5
\tadd\tr10, r6, r7
\tadd\tr11, r8, r9
\tadd\trr, r11, r10
\tret
main:
\tili\ta0, #-9223372036854775808
\tili\ta1, #9223372036854775807
\tcall\tf
\thalt
";

    for (name, src, expects_trap_call) in
        [("signed_arith_and_conv", signed_arith_and_conv, true), ("signed_comparisons", signed_comparisons, false)]
    {
        let (prog, ds) = parse_rxm(src);
        assert!(ds.is_empty(), "{name}: parse_rxm errors: {ds:?}");
        let prog = prog.unwrap();
        for &target in TARGETS {
            for listing in LISTINGS {
                let funcs = machine_code(&prog, listing, target.triple())
                    .unwrap_or_else(|e| panic!("{name} {target:?} {listing:?}: machine_code failed: {e:?}"));
                let rows = machine_listing(&prog, listing, target)
                    .unwrap_or_else(|e| panic!("{name} {target:?} {listing:?}: machine_listing failed: {e:?}"));
                let exec = redextape_mc::machine_executable(&prog, listing, target)
                    .unwrap_or_else(|e| panic!("{name} {target:?} {listing:?}: machine_executable failed: {e:?}"));

                assert!(
                    exec.rt_imports.iter().any(|imp| imp.symbol == "rt_trap"),
                    "{name} {target:?} {listing:?}: rt_trap missing from rt_imports"
                );
                assert_eq!(rows.functions.len(), funcs.len(), "{name} {target:?} {listing:?}");

                for (k, func) in funcs.iter().enumerate() {
                    let mut at = 0;
                    let mut hex = String::new();
                    for row in rows.rows.iter().filter(|r| r.kind == McRowKind::Inst && r.function as usize == k) {
                        assert!(
                            !row.text.starts_with(".byte") && !row.text.starts_with(".inst"),
                            "{name} {target:?} {listing:?} u{k} {:04x}: undecoded {}",
                            row.offset,
                            row.text
                        );
                        assert!(
                            row.text.starts_with('.') || !row.bytes.bytes().all(|b| b == b'0'),
                            "{name} {target:?} {listing:?} u{k} {:04x}: zero bytes decoded as {}",
                            row.offset,
                            row.text
                        );
                        assert_eq!(row.offset, at, "{name} {target:?} {listing:?} u{k}: gap or overlap");
                        at += u32::try_from(row.bytes.len() / 2).unwrap();
                        hex.push_str(&row.bytes);
                    }
                    let want: String = func.bytes.iter().map(|b| format!("{b:02x}")).collect();
                    assert_eq!(hex, want, "{name} {target:?} {listing:?} u{k}");
                }

                if expects_trap_call {
                    assert!(
                        rows.rows.iter().any(|r| r.callee.as_deref().is_some_and(|c| c.ends_with(" rt_trap"))),
                        "{name} {target:?} {listing:?}: expected rt_trap call relocation in listing"
                    );
                    let has_signed_div = match target {
                        #[cfg(feature = "x86")]
                        Target::X86_64 => rows.rows.iter().any(|r| r.text.starts_with("idivq ")),
                        #[cfg(feature = "arm64")]
                        Target::Arm64 => rows.rows.iter().any(|r| r.text.starts_with("sdiv ")),
                    };
                    assert!(has_signed_div, "{name} {target:?} {listing:?}: expected signed division instruction");
                }
            }
        }
    }
}
