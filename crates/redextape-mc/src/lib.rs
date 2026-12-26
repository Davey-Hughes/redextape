//! The `asm` view's machine code: the code Cranelift makes from a program on one target, as
//! `redextape_native::machine_code` compiles it, turned into rows for the view to list. Each instruction row
//! carries its offset, its bytes, the rxm pc its source range names and, where a relocation falls in
//! it, the function the call or address is filled in with when the code is linked.
//!
//! A target is a feature: `x86` (x86-64, with AT&T and Intel text, by `iced-x86`) and `arm64`
//! (by `yaxpeax-arm`). A wasm32 package turns on one, so each target is a download of its own.

#[cfg(feature = "arm64")]
mod arm64;
#[cfg(test)]
#[cfg(any(feature = "x86", feature = "arm64"))]
mod compiled;
mod exec;
mod runtime;
#[cfg(feature = "x86")]
mod x86;

use std::collections::HashMap;
use std::fmt::Write;

use redextape_core::core::NodeId;
use redextape_core::language::Language;
use redextape_core::tm::{Caps, LowerError, Program};
use redextape_core::ty::Ty;
use redextape_native::analysis::partition;
use redextape_native::{CodeRange, CodeReloc, Listing, MachineFunction, RtFn, machine_code};

pub use exec::{
    BLINK_STACK_BUDGET, McCodeRange, McCodeReloc, McExecFunction, McExecutable, McRtImport, machine_executable,
};
pub use redextape_native::decline_reason;
pub use runtime::{AsmDecodeOutcome, AsmHeapWindow, AsmOutcomeKind, NativeRuntime, RtCallOutcome};

/// What a listing is built from: the `clifInput()` value the clif package takes, of which only the
/// program is read, so its type, caps and language cross and are ignored.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct McInput {
    pub program: Program,
}

/// What machine-code execution and runtime bridges are built from: the full `clifInput()` value,
/// carrying the program, result type, execution caps, and the source language the result prints in.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct McExecInput {
    pub program: Program,
    pub ty: Ty,
    pub caps: Caps,
    pub language: Language,
}

/// A target this build can compile for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    #[cfg(feature = "x86")]
    X86_64,
    #[cfg(feature = "arm64")]
    Arm64,
}

impl Target {
    /// The triple the snapshot gate compiles this target for, Linux on both.
    #[must_use]
    pub fn triple(self) -> &'static str {
        match self {
            #[cfg(feature = "x86")]
            Target::X86_64 => "x86_64-unknown-linux-gnu",
            #[cfg(feature = "arm64")]
            Target::Arm64 => "aarch64-unknown-linux-gnu",
        }
    }

    /// The name each package's `target()` returns: `x86-64` or `arm64`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "x86")]
            Target::X86_64 => "x86-64",
            #[cfg(feature = "arm64")]
            Target::Arm64 => "arm64",
        }
    }
}

/// A listing's target, serialised as `Target::name` names it, which is what each package's `target()` returns. It
/// has both targets in every build, since the type exported to the page names both.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum McTarget {
    #[serde(rename = "x86-64")]
    X86_64,
    #[serde(rename = "arm64")]
    Arm64,
}

impl From<Target> for McTarget {
    fn from(target: Target) -> Self {
        match target {
            #[cfg(feature = "x86")]
            Target::X86_64 => McTarget::X86_64,
            #[cfg(feature = "arm64")]
            Target::Arm64 => McTarget::Arm64,
        }
    }
}

/// What a listing row shows.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum McRowKind {
    /// A function's header: its name, label and size are its `McFunction`'s.
    Function,
    /// One instruction, or one word of data placed among the instructions.
    Inst,
    /// The empty line between two functions.
    Blank,
}

/// One row of the listing.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McRow {
    pub kind: McRowKind,
    /// The function its row belongs to, an index into `McListing::functions`.
    pub function: u32,
    /// An `Inst` row's offset in its function's code; 0 on every other row.
    pub offset: u32,
    /// An `Inst` row's bytes in hex, two digits each, in order; empty on every other row.
    pub bytes: String,
    /// The rxm pc of the source range the row's first byte is in; `None` outside every range (the prologue,
    /// the exit path) and on every row that is not `Inst`.
    pub pc: Option<u32>,
    /// The instruction as the target's assembly prints it, in AT&T syntax on x86-64; empty on every row that
    /// is not `Inst`.
    pub text: String,
    /// On x86-64 the same instruction in Intel syntax; `None` on arm64, which has one syntax, and on every row
    /// that is not `Inst`.
    pub intel: Option<String>,
    /// The function a relocation inside the row names, or that a call through a register reaches by the load that
    /// filled the register: `u0:8 rt_enter`, `u0:16 fact.0`. `None` for none.
    pub callee: Option<String>,
}

/// One function of the listing.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McFunction {
    /// Its name as the clif listing prints it, `u0:16`.
    pub name: String,
    /// The rxm subroutine it was built from, as `partition` names it: `$main`, `fact.0`.
    pub label: String,
    /// Its code's size in bytes.
    pub size: u32,
    /// The index of its `Function` row in `McListing::rows`.
    pub first_row: u32,
}

/// The rows of a program's machine code on one target.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McListing {
    pub target: McTarget,
    pub functions: Vec<McFunction>,
    pub rows: Vec<McRow>,
}

/// One decoded piece of a function's code, before it is placed in a row.
pub(crate) struct Decoded {
    pub(crate) len: u32,
    pub(crate) text: String,
    pub(crate) intel: Option<String>,
}

/// Where a target's reader stopped because what follows may be data or code, and reading it as either could show
/// the wrong one: the first instruction that shows such data, at `offset` in its function, and what it is.
#[cfg_attr(not(any(feature = "x86", feature = "arm64")), allow(dead_code))]
#[derive(Debug)]
pub(crate) struct Unplaced {
    pub(crate) offset: u32,
    pub(crate) why: &'static str,
}

/// `prog`'s machine code on `target` at `listing`'s level, as rows.
///
/// # Errors
/// `machine_code`'s and `partition`'s, and `LowerError::Unsupported` naming the function, the byte and the kind
/// of instruction where a function's code holds data its target's reader cannot place.
pub fn machine_listing(prog: &Program, listing: Listing, target: Target) -> Result<McListing, LowerError> {
    let funcs = machine_code(prog, listing, target.triple())?;
    let names: Vec<String> = partition(prog)?.into_iter().map(|sub| sub.name).collect();
    list(&funcs, &names, target)
}

/// `funcs`, the code of the subroutines `names` names in order, as `target`'s rows.
///
/// # Errors
/// `LowerError::Unsupported`, as `decline` words it, where a function's code holds data its target's reader cannot
/// place: the first such function declines the whole listing, the functions before it included.
pub(crate) fn list(funcs: &[MachineFunction], names: &[String], target: Target) -> Result<McListing, LowerError> {
    let callee = |index: u32| -> String {
        let name = symbol_name(names, index).unwrap_or("");
        format!("u0:{index} {name}")
    };
    let mut out = McListing { target: target.into(), functions: Vec::new(), rows: Vec::new() };
    for (k, func) in funcs.iter().enumerate() {
        let function = u32::try_from(k).unwrap_or(u32::MAX);
        if k > 0 {
            out.rows.push(label_row(McRowKind::Blank, function));
        }
        out.functions.push(McFunction {
            name: format!("u0:{}", RtFn::ALL.len() + k),
            label: names.get(k).cloned().unwrap_or_default(),
            size: u32::try_from(func.bytes.len()).unwrap_or(u32::MAX),
            first_row: u32::try_from(out.rows.len()).unwrap_or(u32::MAX),
        });
        out.rows.push(label_row(McRowKind::Function, function));
        let mut loads = CalleeLoads::default();
        let relocs = Relocs::new(&func.relocs);
        let pieces = decode(target, func, &relocs, names).map_err(|unplaced| decline(k, target, &unplaced))?;
        let ranges = Ranges::new(&func.ranges);
        for (offset, piece) in pieces {
            let start = offset as usize;
            let end = (start + piece.len as usize).min(func.bytes.len());
            let bytes = func.bytes[start..end].iter().fold(String::new(), |mut hex, b| {
                let _ = write!(hex, "{b:02x}");
                hex
            });
            let relocated = relocs.within(u64::from(offset), u64::from(offset) + u64::from(piece.len)).next();
            let loaded = relocated.map(|r| callee(r.callee));
            let through = loads.row(offset, &piece.text, loaded.as_deref());
            out.rows.push(McRow {
                kind: McRowKind::Inst,
                function,
                offset,
                bytes,
                pc: ranges.pc_at(offset),
                text: piece.text,
                intel: piece.intel,
                callee: loaded.or(through),
            });
        }
    }
    Ok(out)
}

/// A runtime call's address is a relocation the call does not hold: x86-64 loads it with `movabsq $0x0, %reg`
/// and arm64 with `ldr xN` from an `.8byte` beside the code, and each then calls through the register. This
/// follows the name from the load to the register's indirect call, so the call row names what it calls too.
#[derive(Default)]
struct CalleeLoads {
    /// arm64: the register each `ldr xN, 0x…` loads, by the literal's offset.
    literal: HashMap<u32, String>,
    /// The callee each register holds, until the call through it.
    held: HashMap<String, String>,
}

impl CalleeLoads {
    /// Note the row at `offset` reading `text`, which names `named`; the callee of an indirect call through a
    /// register a load filled, or `None`.
    fn row(&mut self, offset: u32, text: &str, named: Option<&str>) -> Option<String> {
        if let Some(rest) = text.strip_prefix("ldr ")
            && let Some((reg, at)) = rest.split_once(", 0x")
            && let Ok(at) = u32::from_str_radix(at, 16)
        {
            self.literal.insert(at, reg.to_string());
        }
        if let Some(callee) = named {
            let reg = text
                .strip_prefix("movabsq ")
                .and_then(|rest| rest.rsplit_once(", %"))
                .map(|(_, reg)| reg.to_string())
                .or_else(|| self.literal.get(&offset).cloned());
            if let Some(reg) = reg {
                self.held.insert(reg, callee.to_string());
            }
            return None;
        }
        let reg = text.strip_prefix("callq *%").or_else(|| text.strip_prefix("blr "))?;
        self.held.remove(reg)
    }
}

/// The decline for the `k`th function's code on `target`, which holds data its reader cannot place: a page shows it
/// as the reason no code is listed, so it names the function as the clif listing does, the byte and the kind of instruction.
fn decline(k: usize, target: Target, unplaced: &Unplaced) -> LowerError {
    let Unplaced { offset, why } = unplaced;
    let what = format!(
        "u0:{}'s {} code holds data the listing cannot place: at byte {offset:#x}, {why}",
        RtFn::ALL.len() + k,
        target.name()
    );
    LowerError::Unsupported { node: NodeId::default(), what }
}

fn label_row(kind: McRowKind, function: u32) -> McRow {
    McRow { kind, function, offset: 0, bytes: String::new(), pc: None, text: String::new(), intel: None, callee: None }
}

/// A function's relocations, read by offset. Cranelift lists them in offset order, so those in a range
/// of bytes are found by binary search, where a search of the whole list for each row would take time
/// quadratic in a function's size. A list in any other order is searched whole, which finds the same
/// ones.
pub(crate) struct Relocs<'a> {
    all: &'a [CodeReloc],
    sorted: bool,
}

impl<'a> Relocs<'a> {
    pub(crate) fn new(all: &'a [CodeReloc]) -> Self {
        Self { all, sorted: all.is_sorted_by_key(|r| r.offset) }
    }

    /// The relocations at an offset in `start..end`, in the list's order.
    pub(crate) fn within(&self, start: u64, end: u64) -> impl Iterator<Item = &'a CodeReloc> + use<'a> {
        let sorted = self.sorted;
        let from = if sorted { self.all.partition_point(|r| u64::from(r.offset) < start) } else { 0 };
        self.all[from..]
            .iter()
            .take_while(move |r| !sorted || u64::from(r.offset) < end)
            .filter(move |r| (start..end).contains(&u64::from(r.offset)))
    }
}

/// A function's source ranges, read by offset: as `Relocs`, for ranges in order and apart, as
/// Cranelift's are, of which at most one holds an offset.
struct Ranges<'a> {
    all: &'a [CodeRange],
    apart: bool,
}

impl<'a> Ranges<'a> {
    fn new(all: &'a [CodeRange]) -> Self {
        let apart = all.iter().all(|r| r.start <= r.end) && all.windows(2).all(|w| w[0].end <= w[1].start);
        Self { all, apart }
    }

    /// The pc of the first range `offset` is in.
    fn pc_at(&self, offset: u32) -> Option<u32> {
        let holds = |r: &&CodeRange| r.start <= offset && offset < r.end;
        if !self.apart {
            return self.all.iter().find(holds).map(|r| r.pc);
        }
        // Of ranges in order and apart, only the last that starts at or before `offset` can hold it.
        let after = self.all.partition_point(|r| r.start <= offset);
        self.all[..after].last().filter(holds).map(|r| r.pc)
    }
}

/// The short symbol name of module function `index`, or `None` when out of bounds or empty.
fn symbol_name(names: &[String], index: u32) -> Option<&str> {
    let i = index as usize;
    let name = match RtFn::ALL.get(i) {
        Some(rt) => rt.symbol(),
        None => names.get(i - RtFn::ALL.len()).map_or("", String::as_str),
    };
    (!name.is_empty()).then_some(name)
}

/// `func`'s code decoded from its first byte to its last by `relocs`, its relocations, each piece with its offset,
/// or where the target's reader cannot place its data.
#[cfg_attr(not(any(feature = "x86", feature = "arm64")), allow(unused_variables))]
fn decode(
    target: Target,
    func: &MachineFunction,
    relocs: &Relocs<'_>,
    names: &[String],
) -> Result<Vec<(u32, Decoded)>, Unplaced> {
    match target {
        #[cfg(feature = "x86")]
        Target::X86_64 => x86::decode(&func.bytes, relocs, |index| symbol_name(names, index)),
        #[cfg(feature = "arm64")]
        Target::Arm64 => arm64::decode(&func.bytes, relocs, |index| symbol_name(names, index)),
    }
}

/// `bytes` as a data directive, `.byte 0x0f, 0x0b`, for code no decoder reads.
#[cfg(any(feature = "x86", feature = "arm64"))]
pub(crate) fn data_text(directive: &str, bytes: &[u8]) -> String {
    let words: Vec<String> = bytes.iter().map(|b| format!("0x{b:02x}")).collect();
    format!("{directive} {}", words.join(", "))
}

/// Whether a relocation fills in an absolute address placed as data in the code, which arm64's
/// far calls load from beside the instruction that reads it.
#[cfg(feature = "arm64")]
pub(crate) fn is_data(reloc: &CodeReloc) -> bool {
    reloc.absolute
}

#[cfg(test)]
mod tests {
    #[cfg(any(feature = "x86", feature = "arm64"))]
    use super::{LowerError, McListing, Target, compiled, list};

    /// `Relocs` and `Ranges` answer as a search of the whole list does, for a list in offset order,
    /// which they search by halves, and for the same list in another order.
    #[test]
    fn a_search_by_halves_finds_what_a_search_of_the_whole_list_finds() {
        use super::{Ranges, Relocs};
        use redextape_native::{CodeRange, CodeReloc};

        let reloc = |offset| CodeReloc { offset, callee: offset, absolute: offset % 8 == 0 };
        let in_order: Vec<CodeReloc> = [0, 3, 3, 4, 8, 13, 16, 16, 21, 40].map(reloc).to_vec();
        let mut shuffled = in_order.clone();
        shuffled.swap(1, 8);
        shuffled.swap(4, 6);
        for list in [&in_order, &shuffled, &Vec::new()] {
            let relocs = Relocs::new(list);
            for start in 0..44u64 {
                for len in 0..10 {
                    let end = start + len;
                    let whole: Vec<&CodeReloc> =
                        list.iter().filter(|r| u64::from(r.offset) >= start && u64::from(r.offset) < end).collect();
                    assert_eq!(relocs.within(start, end).collect::<Vec<_>>(), whole, "{start}..{end} of {list:?}");
                }
            }
        }

        let range = |(start, end)| CodeRange { start, end, pc: start * 100 + end };
        let apart: Vec<CodeRange> = [(2, 5), (5, 5), (5, 9), (12, 13), (13, 20)].map(range).to_vec();
        let mut out_of_order = apart.clone();
        out_of_order.swap(0, 3);
        let overlapping: Vec<CodeRange> = [(2, 9), (4, 6), (6, 12)].map(range).to_vec();
        for list in [&apart, &out_of_order, &overlapping, &Vec::new()] {
            let ranges = Ranges::new(list);
            for offset in 0..24 {
                let whole = list.iter().find(|r| r.start <= offset && offset < r.end).map(|r| r.pc);
                assert_eq!(ranges.pc_at(offset), whole, "{offset} of {list:?}");
            }
        }
    }

    #[cfg(any(feature = "x86", feature = "arm64"))]
    fn names() -> Vec<String> {
        vec!["$main".to_string(), "f.0".to_string()]
    }

    /// The decline `list` returns, or a panic naming the listing it returned instead.
    #[cfg(any(feature = "x86", feature = "arm64"))]
    fn declined(listed: Result<McListing, LowerError>) -> String {
        match listed {
            Err(LowerError::Unsupported { what, .. }) => what,
            other => panic!("the listing was not declined as `Unsupported`: {other:?}"),
        }
    }

    /// A function holding data its reader cannot place declines the whole listing, the function before it, which
    /// lists alone, included: Cranelift's `br_table` places its jump table in the code.
    #[cfg(feature = "x86")]
    #[test]
    fn a_jump_table_declines_the_whole_x86_64_listing() {
        let target = Target::X86_64;
        let plain = compiled::plain(target);
        assert!(list(std::slice::from_ref(&plain), &names(), target).is_ok());
        assert_eq!(
            declined(list(&[plain, compiled::jump_table(target)], &names(), target)),
            "u0:16's x86-64 code holds data the listing cannot place: at byte 0x22, an indirect jump, as through a \
             jump table placed in the code"
        );
    }

    /// As on x86-64, with the data arm64 cannot place and x86-64 can: an `f64` constant, which arm64 loads from a pool.
    #[cfg(feature = "arm64")]
    #[test]
    fn a_constant_pool_declines_the_whole_arm64_listing() {
        let target = Target::Arm64;
        let plain = compiled::plain(target);
        assert!(list(std::slice::from_ref(&plain), &names(), target).is_ok());
        assert_eq!(
            declined(list(&[plain, compiled::f64_constant(target)], &names(), target)),
            "u0:16's arm64 code holds data the listing cannot place: at byte 0x4, a literal load from data no \
             relocation marks, as from a constant pool"
        );
    }

    #[cfg(feature = "x86")]
    #[test]
    fn a_decline_names_the_function_the_target_the_byte_and_the_kind_of_instruction() {
        use super::{Target, Unplaced, decline, decline_reason};
        let unplaced = Unplaced { offset: 0x2c, why: "an indirect jump, as through a jump table placed in the code" };
        assert_eq!(
            decline_reason(&decline(1, Target::X86_64, &unplaced)),
            "u0:16's x86-64 code holds data the listing cannot place: at byte 0x2c, an indirect jump, as through a \
             jump table placed in the code"
        );
    }

    #[cfg(feature = "x86")]
    #[test]
    fn callee_loads_attaches_callee_on_x86_indirect_and_direct_calls() {
        use redextape_native::{CodeReloc, MachineFunction, RtFn};

        let rt_enter = u32::try_from(RtFn::ALL.iter().position(|r| r.symbol() == "rt_enter").unwrap()).unwrap();
        let sub_idx = u32::try_from(RtFn::ALL.len() + 1).unwrap();
        let func = MachineFunction {
            bytes: vec![
                0x48, 0xb9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // movabsq $0x0, %rcx
                0xff, 0xd1, // callq *%rcx
                0xe8, 0x00, 0x00, 0x00, 0x00, // callq sum_to.0
                0xc3, // retq
            ],
            ranges: Vec::new(),
            relocs: vec![
                CodeReloc { offset: 2, callee: rt_enter, absolute: true },
                CodeReloc { offset: 13, callee: sub_idx, absolute: false },
            ],
        };
        let listed = list(&[func], &["$main".into(), "sum_to.0".into()], Target::X86_64).unwrap();
        let insts: Vec<(&str, Option<&str>)> = listed
            .rows
            .iter()
            .filter(|r| r.kind == super::McRowKind::Inst)
            .map(|r| (r.text.as_str(), r.callee.as_deref()))
            .collect();
        let rt_callee = format!("u0:{rt_enter} rt_enter");
        let sub_callee = format!("u0:{sub_idx} sum_to.0");
        assert_eq!(
            insts,
            [
                ("movabsq $0x0, %rcx", Some(rt_callee.as_str())),
                ("callq *%rcx", Some(rt_callee.as_str())),
                ("callq sum_to.0", Some(sub_callee.as_str())),
                ("retq", None),
            ]
        );
    }

    #[cfg(feature = "arm64")]
    #[test]
    fn callee_loads_attaches_callee_on_arm64_indirect_and_direct_calls() {
        use redextape_native::{CodeReloc, MachineFunction, RtFn};

        let rt_enter = u32::try_from(RtFn::ALL.iter().position(|r| r.symbol() == "rt_enter").unwrap()).unwrap();
        let sub_idx = u32::try_from(RtFn::ALL.len() + 1).unwrap();
        let words: [u32; 7] = [
            0x5800_0050, // 0x00: ldr x16, 0x0008
            0x1400_0003, // 0x04: b 0x0010
            0,
            0,           // 0x08: .8byte 0x0
            0xd63f_0200, // 0x10: blr x16
            0x9400_0000, // 0x14: bl sum_to.0
            0xd65f_03c0, // 0x18: ret
        ];
        let func = MachineFunction {
            bytes: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
            ranges: Vec::new(),
            relocs: vec![
                CodeReloc { offset: 8, callee: rt_enter, absolute: true },
                CodeReloc { offset: 20, callee: sub_idx, absolute: false },
            ],
        };
        let listed = list(&[func], &["$main".into(), "sum_to.0".into()], Target::Arm64).unwrap();
        let insts: Vec<(&str, Option<&str>)> = listed
            .rows
            .iter()
            .filter(|r| r.kind == super::McRowKind::Inst)
            .map(|r| (r.text.as_str(), r.callee.as_deref()))
            .collect();
        let rt_callee = format!("u0:{rt_enter} rt_enter");
        let sub_callee = format!("u0:{sub_idx} sum_to.0");
        assert_eq!(
            insts,
            [
                ("ldr x16, 0x0008", None),
                ("b 0x0010", None),
                (".8byte 0x0", Some(rt_callee.as_str())),
                ("blr x16", Some(rt_callee.as_str())),
                ("bl sum_to.0", Some(sub_callee.as_str())),
                ("ret", None),
            ]
        );
    }
}
