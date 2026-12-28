//! The text of `emit --lang clif` and `--lang llvm`, the IR the native code is made from, for x86-64 Linux, and of
//! `--lang asm`, the code itself, for x86-64 or arm64 Linux.

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use redextape_core::flags::{CraneliftOpt, Target};
use redextape_core::tm::{LowerError, Program};
use redextape_mc::{McListing, McRow, McRowKind, machine_listing};
use redextape_native::analysis::partition;
use redextape_native::{Listing, build_listing, llvm_text};

/// How x86-64 assembly is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Syntax {
    /// AT&T's, with the source operand first.
    #[default]
    Att,
    /// Intel's, with the destination operand first.
    Intel,
}

/// Clap value parser for `--target`. The values are core's `Target::ALL` by core's names, which the site's flags box
/// takes too.
pub fn target_arg() -> impl TypedValueParser<Value = Target> {
    let values = Target::ALL.map(|target| PossibleValue::new(target.name()).help(target_help(target)));
    PossibleValuesParser::new(values).try_map(|name| Target::parse(&name).ok_or("not a target"))
}

/// What `--help` says of each `--target` value.
fn target_help(target: Target) -> &'static str {
    match target {
        Target::X86_64 => "64-bit x86 Linux",
        Target::Arm64 => "64-bit Arm Linux",
    }
}

/// The library's listing that shows Cranelift's IR at the setting `opt`.
pub fn listing_of(opt: CraneliftOpt) -> Listing {
    match opt {
        CraneliftOpt::None => Listing::AsBuilt,
        CraneliftOpt::Speed => Listing::Optimized,
    }
}

/// Each function of `prog` as Cranelift prints it, under a comment with its name: the clif calls it by a number.
///
/// # Errors
/// `build_listing`'s: `prog` has no native code.
pub fn clif_text(prog: &Program, opt: CraneliftOpt) -> Result<String, LowerError> {
    // `build_listing` builds its functions in `partition`'s order.
    let funcs = build_listing(prog, listing_of(opt))?;
    let subs = partition(prog)?;
    let labelled = subs.iter().zip(&funcs).map(|(sub, func)| format!("; {}\n{}", sub.name, func.display()));
    Ok(labelled.collect::<Vec<_>>().join("\n"))
}

/// `prog`'s LLVM module before any of LLVM's own passes, which needs no LLVM to write.
///
/// # Errors
/// `llvm_text`'s: `prog` has no native code.
pub fn llvm_listing_text(prog: &Program) -> Result<String, LowerError> {
    Ok(llvm_text(prog)?.text())
}

/// The machine code Cranelift makes of `prog` for `target`, in columns as the site's asm view lists it. `syntax` is
/// x86-64's alone: arm64 has one.
///
/// # Errors
/// `machine_listing`'s: `prog` has no native code, or its code holds data the listing cannot place.
pub fn asm_text(prog: &Program, opt: CraneliftOpt, target: Target, syntax: Syntax) -> Result<String, LowerError> {
    let target = match target {
        Target::X86_64 => redextape_mc::Target::X86_64,
        Target::Arm64 => redextape_mc::Target::Arm64,
    };
    Ok(mc_text(&machine_listing(prog, listing_of(opt), target)?, syntax))
}

/// `listing`'s rows as lines. An instruction's are its offset, its rxm pc, its mnemonic and its operands, then the
/// function a call or an address in it is filled in with. An offset has at least four hex digits, and the offset,
/// the pc and the mnemonic are each padded to the widest in any function, so the columns run straight down the file.
fn mc_text(listing: &McListing, syntax: Syntax) -> String {
    let insts = || listing.rows.iter().filter(|row| row.kind == McRowKind::Inst);
    let offsets = insts().map(|row| offset_column(row).len()).max().unwrap_or(0);
    let pcs = insts().map(|row| pc_column(row).len()).max().unwrap_or(0);
    let mnemonics = insts().map(|row| split_asm(row, syntax).0.len()).max().unwrap_or(0);
    let line = |row: &McRow| match row.kind {
        McRowKind::Function => {
            let f = &listing.functions[row.function as usize];
            let bytes = if f.size == 1 { "byte" } else { "bytes" };
            format!("{} {}  {} {bytes}\n", f.name, f.label, f.size)
        }
        McRowKind::Inst => {
            let (mnemonic, operands) = split_asm(row, syntax);
            let (offset, pc) = (offset_column(row), pc_column(row));
            let inst = format!("{offset:offsets$} {pc:pcs$} {mnemonic:mnemonics$} {operands}");
            let callee = row.callee.as_ref().map_or_else(String::new, |callee| format!("  ; {callee}"));
            format!("{}{callee}\n", inst.trim_end())
        }
        McRowKind::Blank => "\n".to_owned(),
    };
    listing.rows.iter().map(line).collect()
}

fn offset_column(row: &McRow) -> String {
    format!("{:04x}", row.offset)
}

fn pc_column(row: &McRow) -> String {
    row.pc.map_or_else(String::new, |pc| format!("pc{pc}"))
}

/// The instruction's mnemonic and its operands in `syntax`, or in the one syntax its target has.
fn split_asm(row: &McRow, syntax: Syntax) -> (&str, &str) {
    let text = match syntax {
        Syntax::Att => &row.text,
        Syntax::Intel => row.intel.as_ref().unwrap_or(&row.text),
    }
    .trim();
    text.split_once(char::is_whitespace).map_or((text, ""), |(mnemonic, operands)| (mnemonic, operands.trim_start()))
}

#[cfg(test)]
mod tests {
    use redextape_core::language::{Language, Options};
    use redextape_core::tm::{OptConfig, lower_program_with};
    use redextape_mc::{McFunction, McTarget};

    use super::*;

    /// A program of two functions, `$main` and `f`, as built.
    fn two_functions() -> Program {
        let src = "fn f(n: Nat) -> Nat { if n == 0 { 1 } else { n * f(n - 1) } } f(4)";
        let front = redextape_core::front_end_with(Language::Redextape, Options::default(), src).1.unwrap();
        lower_program_with(&front.prepared.into_core(), OptConfig::default()).unwrap()
    }

    #[test]
    fn clif_text_reads_back_as_a_function_for_each_subroutine_under_its_label() {
        let prog = two_functions();
        let labels: Vec<String> = partition(&prog).unwrap().iter().map(|sub| format!("; {}", sub.name)).collect();
        assert_eq!(labels.len(), 2, "{labels:?}");
        for opt in CraneliftOpt::ALL {
            let text = clif_text(&prog, opt).unwrap();
            assert_eq!(cranelift_reader::parse_functions(&text).unwrap().len(), labels.len(), "{opt:?}: {text}");
            assert!(text.starts_with("; $main\nfunction "), "{opt:?}: {text}");
            assert!(text.contains(&format!("\n}}\n\n{}\nfunction ", labels[1])), "{opt:?}: {text}");
        }
    }

    #[test]
    fn each_cranelift_setting_has_its_own_listing() {
        assert_eq!(CraneliftOpt::ALL.map(listing_of), [Listing::AsBuilt, Listing::Optimized]);
        let prog = two_functions();
        let [none, speed] = CraneliftOpt::ALL.map(|opt| clif_text(&prog, opt).unwrap());
        assert_ne!(none, speed);
    }

    #[test]
    fn llvm_listing_text_defines_each_subroutine_once() {
        let prog = two_functions();
        let subs = partition(&prog).unwrap();
        let text = llvm_listing_text(&prog).unwrap();
        let defines: Vec<&str> = text.lines().filter(|line| line.starts_with("define ")).collect();
        assert_eq!((subs.len(), defines.len()), (2, 2), "{text}");
        for (sub, define) in subs.iter().zip(defines) {
            assert!(define.contains(&sub.name), "{}: {define}", sub.name);
        }
    }

    /// An `Inst` row of the function at index `function`.
    fn inst(
        function: u32,
        offset: u32,
        pc: Option<u32>,
        text: &str,
        intel: Option<&str>,
        callee: Option<&str>,
    ) -> McRow {
        McRow {
            kind: McRowKind::Inst,
            function,
            offset,
            bytes: "90".to_owned(),
            pc,
            text: text.to_owned(),
            intel: intel.map(str::to_owned),
            callee: callee.map(str::to_owned),
        }
    }

    /// Two functions, the first of `first_size` bytes and the second of one, with each function's header row and the
    /// blank row between them.
    fn listing(target: McTarget, first_size: u32, first: Vec<McRow>, second: McRow) -> McListing {
        let row = |kind, function| McRow { kind, bytes: String::new(), ..inst(function, 0, None, "", None, None) };
        let function = |name: &str, label: &str, size, first_row| McFunction {
            name: name.to_owned(),
            label: label.to_owned(),
            size,
            first_row,
        };
        let blank = u32::try_from(first.len()).unwrap() + 1;
        let mut rows = vec![row(McRowKind::Function, 0)];
        rows.extend(first);
        rows.extend([row(McRowKind::Blank, 1), row(McRowKind::Function, 1), second]);
        let functions = vec![function("u0:15", "$main", first_size, 0), function("u0:16", "f.0", 1, blank + 1)];
        McListing { target, functions, rows }
    }

    /// The first function's widest offset, pc and mnemonic set the second's columns too.
    #[test]
    fn x86_64_columns_are_the_listings_widest_in_either_syntax() {
        let listing = listing(
            McTarget::X86_64,
            0x1_0001,
            vec![
                inst(0, 0, None, "pushq %rbp", Some("push rbp"), None),
                inst(0, 0x14, Some(16), "movabsq $0x0, %rax", Some("movabs rax, 0x0"), Some("u0:8 rt_enter")),
                inst(0, 0x1e, Some(16), "ud2", Some("ud2"), Some("u0:9 rt_leave")),
                inst(0, 0x12b, Some(4), "retq", Some("ret"), None),
                inst(0, 0x1_0000, Some(4), "retq", Some("ret"), None),
            ],
            inst(1, 0, Some(7), "retq", Some("ret"), None),
        );
        let att = "\
u0:15 $main  65537 bytes
0000       pushq   %rbp
0014  pc16 movabsq $0x0, %rax  ; u0:8 rt_enter
001e  pc16 ud2  ; u0:9 rt_leave
012b  pc4  retq
10000 pc4  retq

u0:16 f.0  1 byte
0000  pc7  retq
";
        let intel = "\
u0:15 $main  65537 bytes
0000       push   rbp
0014  pc16 movabs rax, 0x0  ; u0:8 rt_enter
001e  pc16 ud2  ; u0:9 rt_leave
012b  pc4  ret
10000 pc4  ret

u0:16 f.0  1 byte
0000  pc7  ret
";
        assert_eq!(mc_text(&listing, Syntax::Att), att);
        assert_eq!(mc_text(&listing, Syntax::Intel), intel);
    }

    #[test]
    fn an_arm64_listing_reads_its_one_syntax() {
        let first = vec![
            inst(0, 0, None, "stp x29, x30, [sp, #-0x10]!", None, None),
            inst(0, 0x10, Some(3), ".8byte 0x0", None, Some("u0:8 rt_enter")),
        ];
        let listing = listing(McTarget::Arm64, 300, first, inst(1, 0, Some(12), "ret", None, None));
        let text = "\
u0:15 $main  300 bytes
0000      stp    x29, x30, [sp, #-0x10]!
0010 pc3  .8byte 0x0  ; u0:8 rt_enter

u0:16 f.0  1 byte
0000 pc12 ret
";
        for syntax in [Syntax::Att, Syntax::Intel] {
            assert_eq!(mc_text(&listing, syntax), text, "{syntax:?}");
        }
    }

    #[test]
    fn asm_text_lists_each_subroutine_at_every_setting() {
        let prog = two_functions();
        let subs = partition(&prog).unwrap();
        let mut texts = Vec::new();
        for target in Target::ALL {
            for opt in CraneliftOpt::ALL {
                let text = asm_text(&prog, opt, target, Syntax::Att).unwrap();
                let headers: Vec<&str> = text.lines().filter(|line| line.starts_with("u0:")).collect();
                assert_eq!((subs.len(), headers.len()), (2, 2), "{target:?} {opt:?}: {text}");
                for (sub, header) in subs.iter().zip(headers) {
                    assert!(header.contains(&format!(" {}  ", sub.name)), "{}: {header}", sub.name);
                }
                assert!(text.lines().all(|line| line == line.trim_end()), "{target:?} {opt:?}: {text}");
                texts.push(text);
            }
        }
        texts.sort();
        texts.dedup();
        assert_eq!(texts.len(), 4, "each target and setting has code of its own");
    }
}
