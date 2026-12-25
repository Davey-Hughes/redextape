//! The `#[wasm_bindgen]` surface for `redextape-llvm`, built into `pkg-llvm/`. Marshalling only: every decision
//! lives in `redextape-llvm`.
//!
//! A panic under wasm aborts the module, so every export that can fail returns `Result<_, JsValue>`.

use redextape_llvm::{LlvmInput, LlvmLeg, LlvmRunInput, LlvmWindow, decline_reason, llvm_listing};
use redextape_wire::to_value;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

/// `llvmIr(input)`, where `input` is a `clifInput()`: the LLVM IR the LLVM backend builds from the program,
/// before any pass, an `LlvmListing`.
///
/// # Errors
///
/// `llvmIr: not a clifInput(): <error>` when `input` does not deserialize, and `decline_reason`'s sentence when
/// the LLVM backend would refuse the program.
#[wasm_bindgen(js_name = llvmIr)]
pub fn llvm_ir(input: JsValue) -> Result<JsValue, JsValue> {
    let input: LlvmInput = serde_wasm_bindgen::from_value(input)
        .map_err(|e| JsValue::from_str(&format!("llvmIr: not a clifInput(): {e}")))?;
    let listing = llvm_listing(&input.program).map_err(|e| JsValue::from_str(&decline_reason(&e)))?;
    listing
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| JsValue::from_str(&format!("llvmIr: {e}")))
}

/// An llvm leg, built from what `pkg/`'s `Session::clifInputFor` wrote, or its `clifInput`.
#[wasm_bindgen]
pub struct LlvmSession(LlvmLeg);

#[wasm_bindgen]
impl LlvmSession {
    /// `new LlvmSession(input)`, where `input` is a `clifInput()`, with the cursor and the scout at step 0 under
    /// the input's caps.
    ///
    /// # Errors
    ///
    /// `LlvmSession: not a clifInput(): <error>` when `input` does not deserialize, and `decline_reason`'s sentence
    /// alone when the LLVM backend would refuse the program, since the page shows it after words of its own.
    #[wasm_bindgen(constructor)]
    pub fn new(input: JsValue) -> Result<LlvmSession, JsValue> {
        let input: LlvmRunInput = serde_wasm_bindgen::from_value(input)
            .map_err(|e| JsValue::from_str(&format!("LlvmSession: not a clifInput(): {e}")))?;
        let leg = LlvmLeg::new(input).map_err(|e| JsValue::from_str(&decline_reason(&e)))?;
        Ok(LlvmSession(leg))
    }

    /// The listing, each function's setup and the room the temporaries need, an `LlvmProgram`.
    ///
    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the program; not expected for the types this crate marshals.
    pub fn program(&self) -> Result<JsValue, JsValue> {
        to_value(self.0.program())
    }

    /// Steps the scout at most `budget` steps; `true` once it has found the run's end. `u32` and widened, so that
    /// the budget crosses as a number rather than a `BigInt`.
    #[wasm_bindgen(js_name = findEnd)]
    pub fn find_end(&mut self, budget: u32) -> bool {
        self.0.find_end(u64::from(budget))
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the status; not expected for the types this crate marshals.
    pub fn status(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.status())
    }

    /// Back to step 0 under the input's caps.
    pub fn rewind(&mut self) {
        self.0.rewind();
    }

    /// `false` once the cursor has ended or paused at a cap; `status()` says which.
    pub fn step(&mut self) -> bool {
        self.0.step()
    }

    /// `state(window)`, where `window` is an `LlvmWindow`, `{ slots, frames, cells, boxes, result }`, each a count,
    /// read as `Session::rxmState` reads an `RxmWindow`.
    ///
    /// # Errors
    ///
    /// `state: not an LlvmWindow: <error>` when `window` does not deserialize.
    pub fn state(&self, window: JsValue) -> Result<JsValue, JsValue> {
        let window: LlvmWindow = serde_wasm_bindgen::from_value(window)
            .map_err(|e| JsValue::from_str(&format!("state: not an LlvmWindow: {e}")))?;
        to_value(&self.0.state(window))
    }

    /// # Errors
    ///
    /// Returns `Err` only if `to_value` cannot marshal the `Decoded`; not expected for the types this crate marshals.
    pub fn value(&self) -> Result<JsValue, JsValue> {
        to_value(&self.0.value())
    }

    /// `u32` and widened, for `findEnd`'s reason.
    #[wasm_bindgen(js_name = raiseCap)]
    pub fn raise_cap(&mut self, extra_steps: u32) {
        self.0.raise_cap(u64::from(extra_steps));
    }
}
