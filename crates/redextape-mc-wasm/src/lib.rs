//! The `#[wasm_bindgen]` surface for `redextape-mc`, built once per target: into `pkg-mc-x86-64/` with the default
//! `x86` feature and into `pkg-mc-arm64/` with `--no-default-features --features arm64`. Marshalling only: every
//! decision lives in `redextape-mc`. It keeps no state, so a page asks again for each program and listing.
//!
//! A panic under wasm aborts the module, so the export returns `Result<_, JsValue>`.

#[cfg(feature = "x86")]
use redextape_mc::{McExecInput, NativeRuntime, machine_executable};
use redextape_mc::{McInput, Target, decline_reason, machine_listing};
use redextape_native::Listing;
#[cfg(feature = "x86")]
use redextape_wire::to_value;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[cfg(all(feature = "x86", feature = "arm64"))]
compile_error!("a machine code package holds one target: build it with `x86` or with `arm64`, not both");
#[cfg(not(any(feature = "x86", feature = "arm64")))]
compile_error!("a machine code package needs its target: build it with `x86` or with `arm64`");

/// The target this package compiles for.
#[cfg(feature = "x86")]
const TARGET: Target = Target::X86_64;
#[cfg(all(feature = "arm64", not(feature = "x86")))]
const TARGET: Target = Target::Arm64;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

/// `machineCode(input, listing)`, where `input` is a `clifInput()` and `listing` is `"as-built"` or
/// `"optimised"`: the program's machine code on this package's target, an `McListing`.
///
/// # Errors
///
/// `machineCode: not a clifInput(): <error>` when `input` does not deserialize, `unknown listing "<name>"`
/// for a name `Listing::parse` refuses, and `decline_reason`'s sentence when the code cannot be built.
#[wasm_bindgen(js_name = machineCode)]
pub fn machine_code(input: JsValue, listing: &str) -> Result<JsValue, JsValue> {
    let input: McInput = serde_wasm_bindgen::from_value(input)
        .map_err(|e| JsValue::from_str(&format!("machineCode: not a clifInput(): {e}")))?;
    let listing = Listing::parse(listing).ok_or_else(|| JsValue::from_str(&format!("unknown listing {listing:?}")))?;
    let rows = machine_listing(&input.program, listing, TARGET).map_err(|e| JsValue::from_str(&decline_reason(&e)))?;
    rows.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| JsValue::from_str(&format!("machineCode: {e}")))
}

/// The target this package compiles for, `x86-64` or `arm64`.
#[wasm_bindgen]
#[must_use]
pub fn target() -> String {
    TARGET.name().to_string()
}

/// `machineCodeExecutable(input, listing)`: raw function bytes, relocations, imports, `safe_depth`, and listing.
/// # Errors
/// Fails when `input` is not a `clifInput()`, `listing` is unknown, lowering declines, or marshalling fails.
#[cfg(feature = "x86")]
#[wasm_bindgen(js_name = machineCodeExecutable)]
pub fn machine_code_executable(input: JsValue, listing: &str) -> Result<JsValue, JsValue> {
    let input: McExecInput = serde_wasm_bindgen::from_value(input)
        .map_err(|e| JsValue::from_str(&format!("machineCodeExecutable: not a clifInput(): {e}")))?;
    let listing = Listing::parse(listing).ok_or_else(|| JsValue::from_str(&format!("unknown listing {listing:?}")))?;
    let exec =
        machine_executable(&input.program, listing, TARGET).map_err(|e| JsValue::from_str(&decline_reason(&e)))?;
    to_value(&exec)
}

/// Browser handle to `redextape_mc::NativeRuntime`, executing `rt_*` calls against `redextape-native-rt`.
#[cfg(feature = "x86")]
#[wasm_bindgen(js_name = NativeRuntime)]
pub struct WasmNativeRuntime(NativeRuntime);

#[cfg(feature = "x86")]
#[wasm_bindgen(js_class = NativeRuntime)]
impl WasmNativeRuntime {
    /// Create a runtime from `clifInput()` and the frame-size-aware `safe_depth` computed for Blink.
    /// # Errors
    /// Fails when `input` does not deserialize as a `clifInput()`.
    #[wasm_bindgen(constructor)]
    pub fn new(input: JsValue, safe_depth: u32) -> Result<WasmNativeRuntime, JsValue> {
        let input: McExecInput = serde_wasm_bindgen::from_value(input)
            .map_err(|e| JsValue::from_str(&format!("NativeRuntime: not a clifInput(): {e}")))?;
        let messages = input.program.fail_messages();
        let rt = NativeRuntime::new(input.caps, u64::from(safe_depth), input.ty, input.language);
        Ok(WasmNativeRuntime(rt.with_messages(messages)))
    }

    /// Execute one runtime import slot with raw 64-bit ABI arguments and return an `RtCallOutcome`.
    /// # Errors
    /// Fails when `rt_index` is unknown or marshalling the outcome fails.
    pub fn call(&mut self, rt_index: u32, arg0: u64, arg1: u64) -> Result<JsValue, JsValue> {
        let outcome = self.0.call(rt_index, arg0, arg1).map_err(|e| JsValue::from_str(&e))?;
        to_value(&outcome)
    }

    /// Raise the step cap to `new_steps` and undo a paused `rt_tick` trip.
    #[wasm_bindgen(js_name = raiseStepCap)]
    pub fn raise_step_cap(&mut self, new_steps: u64) {
        self.0.raise_step_cap(new_steps);
    }

    /// Return a windowed snapshot (`AsmHeapWindow`) of cells and boxes without result markings.
    /// # Errors
    /// Fails only if marshalling the window fails.
    #[wasm_bindgen(js_name = heapWindow)]
    pub fn heap_window(&self, max_cells: usize, max_boxes: usize) -> Result<JsValue, JsValue> {
        to_value(&self.0.heap_window(max_cells, max_boxes))
    }

    /// Decode `raw_word` against the program type and return an `AsmDecodeOutcome`.
    /// # Errors
    /// Fails only if marshalling the outcome fails.
    #[wasm_bindgen(js_name = decodeResult)]
    pub fn decode_result(
        &self,
        raw_word: u64,
        max_cells: usize,
        max_boxes: usize,
        max_result: usize,
    ) -> Result<JsValue, JsValue> {
        to_value(&self.0.decode_result(raw_word, max_cells, max_boxes, max_result))
    }
}
