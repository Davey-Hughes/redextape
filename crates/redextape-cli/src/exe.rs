//! `emit --lang exe`: a lowered program as the bytes of an executable for this computer.

use redextape_core::flags::CraneliftOpt;
use redextape_core::language::Language;
use redextape_core::tm::{DEFAULT_CAPS, Program};
use redextape_core::ty::Ty;
use redextape_native::{AotError, LinkOptions, emit_object, link_executable};

use crate::native::{cranelift_level, no_native_code};

/// An executable that runs `prog` and prints its value, of the ground type `ty`, as `language` writes it.
///
/// It is linked in a temporary directory of its own, since the link leaves the object beside its output and a failed
/// one can leave part of the output too. The directory goes on every path out of here.
///
/// # Errors
/// What to say after `error: `: `prog` has no native code, or the link lacks something it needs or failed.
pub fn build(prog: &Program, ty: &Ty, language: Language, opt: CraneliftOpt) -> Result<Vec<u8>, String> {
    let object = emit_object(prog, DEFAULT_CAPS, ty, language, cranelift_level(opt)).map_err(|e| match e {
        AotError::Lower(e) => no_native_code(&e),
        e => no_native_code(&e),
    })?;
    let dir = tempfile::TempDir::new().map_err(|e| format!("cannot make a temporary directory to link in: {e}"))?;
    let program = dir.path().join("program");
    link_executable(&object, &program, &LinkOptions::default()).map_err(|e| e.to_string())?;
    std::fs::read(&program).map_err(|e| format!("cannot read the linked executable `{}`: {e}", program.display()))
}
