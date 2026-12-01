//! Executable machine-code payload for browser emulation: raw function bytes, relocations, runtime import
//! descriptors, and a conservative recursion-depth limit paired with the human-readable listing.

use redextape_core::tm::{LowerError, Program};
use redextape_native::analysis::partition;
use redextape_native::{Listing, RtFn, machine_code, safe_depth_for_stack};

use crate::{McListing, Target, list};

/// Guest stack budget (7 MiB) passed to `safe_depth_for_stack` so native frames fit within Blink's 8 MiB stack
/// with headroom for runtime calls.
pub const BLINK_STACK_BUDGET: u64 = 7 * 1024 * 1024;

/// Byte range `start..end` inside a function's machine code mapped to rxm `pc`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McCodeRange {
    pub start: u32,
    pub end: u32,
    pub pc: u32,
}

/// Relocation at byte `offset` targeting module function index `callee`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McCodeReloc {
    pub offset: u32,
    pub callee: u32,
    pub absolute: bool,
}

/// Runtime import metadata for one `RtFn` slot in the Cranelift module table.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McRtImport {
    pub index: u32,
    pub name: String,
    pub symbol: String,
    pub word_params: u32,
    pub returns_word: bool,
}

/// One compiled subroutine with its raw bytes, source-location ranges, and relocations.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McExecFunction {
    pub index: u32,
    pub id: u32,
    pub name: String,
    pub label: String,
    pub bytes: Vec<u8>,
    pub ranges: Vec<McCodeRange>,
    pub relocs: Vec<McCodeReloc>,
}

/// Compiled program payload for browser execution alongside its disassembled listing.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct McExecutable {
    pub listing: McListing,
    pub functions: Vec<McExecFunction>,
    pub rt_imports: Vec<McRtImport>,
    pub safe_depth: u32,
}

/// Compile `prog` for `target` at `listing`'s level into raw bytes, relocations, runtime import signatures,
/// `safe_depth` under [`BLINK_STACK_BUDGET`], and the matching [`McListing`].
///
/// # Errors
/// Returns [`LowerError`] if `machine_code`, `partition`, `list`, or `safe_depth_for_stack` fails.
pub fn machine_executable(prog: &Program, listing: Listing, target: Target) -> Result<McExecutable, LowerError> {
    let funcs = machine_code(prog, listing, target.triple())?;
    let names: Vec<String> = partition(prog)?.into_iter().map(|sub| sub.name).collect();
    let listed = list(&funcs, &names, target)?;
    let safe_depth = u32::try_from(safe_depth_for_stack(prog, BLINK_STACK_BUDGET)?).unwrap_or(u32::MAX);
    let rt_count = RtFn::ALL.len();
    let functions = funcs
        .into_iter()
        .enumerate()
        .map(|(k, func)| {
            let index = u32::try_from(k).unwrap_or(u32::MAX);
            let id = u32::try_from(rt_count + k).unwrap_or(u32::MAX);
            McExecFunction {
                index,
                id,
                name: format!("u0:{id}"),
                label: names.get(k).cloned().unwrap_or_default(),
                bytes: func.bytes,
                ranges: func.ranges.into_iter().map(|r| McCodeRange { start: r.start, end: r.end, pc: r.pc }).collect(),
                relocs: func
                    .relocs
                    .into_iter()
                    .map(|r| McCodeReloc { offset: r.offset, callee: r.callee, absolute: r.absolute })
                    .collect(),
            }
        })
        .collect();
    let rt_imports = RtFn::ALL
        .iter()
        .enumerate()
        .map(|(i, rt)| {
            let index = u32::try_from(i).unwrap_or(u32::MAX);
            McRtImport {
                index,
                name: format!("u0:{index}"),
                symbol: rt.symbol().to_string(),
                word_params: u32::try_from(rt.word_params()).unwrap_or(u32::MAX),
                returns_word: rt.returns_word(),
            }
        })
        .collect();
    Ok(McExecutable { listing: listed, functions, rt_imports, safe_depth })
}
