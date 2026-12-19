//! The work desugar does over a `return` at the bottom of a long method chain, a deep nest of blocks, or a
//! chain inside a closure an argument holds, grows with the program and not with its square. Work here is
//! the bytes desugar allocates: copying a subtree, or building a table for one, allocates however it is
//! written, so a copy made and dropped at every level shows as surely as one kept. One property to a test:
//! a sabotage stops at its first failed assertion, so a property that shared a test with an earlier one
//! could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// The system allocator, counting the bytes each thread asks it for.
struct Counting;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: every call goes straight to `System` with the caller's own arguments. The count is a
// thread-local `Cell` with a const initializer and no destructor, so keeping it allocates nothing and
// cannot call back into the allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATED.try_with(|n| n.set(n.get() + layout.size()));
        // SAFETY: as `GlobalAlloc::alloc`'s caller promised.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as `GlobalAlloc::dealloc`'s caller promised.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCATED.try_with(|n| n.set(n.get() + new_size));
        // SAFETY: as `GlobalAlloc::realloc`'s caller promised.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The bytes `desugar` allocates for `src`, parsed beforehand, on a thread with room for a deep tree.
fn desugar_bytes(src: String) -> usize {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            let program = redextape_core::parser::parse(&src).0.expect("parses");
            let before = ALLOCATED.with(Cell::get);
            let core = redextape_core::desugar::desugar(&program);
            let after = ALLOCATED.with(Cell::get);
            drop(core);
            after - before
        })
        .expect("spawns")
        .join()
        .expect("desugars")
}

/// `small` and `large` programs of one shape, `large` twice the size: doubling a linear cost about
/// doubles it, where copying or walking the rest of the program at every level makes it four times. The
/// first desugar in a process also builds what every later one shares, so one runs before either is
/// counted.
fn assert_linear(what: &str, small: String, large: String) {
    desugar_bytes("1".to_string());
    let (small, large) = (desugar_bytes(small), desugar_bytes(large));
    assert!(large < 3 * small, "{what}: {small} bytes, then {large} bytes at twice the size");
}

/// `n` links of `.m()` on a receiver that may `return`.
fn chain(n: usize) -> String {
    format!("(if x == 0 {{ return 0 }} else {{ 1 }}){}", ".m()".repeat(n))
}

#[test]
fn a_chain_over_an_exit_desugars_in_proportion_to_its_length() {
    let program = |n| format!("fn m(a: Nat) -> Nat {{ a }} fn f(x: Nat) -> Nat {{ {} }} f(0)", chain(n));
    assert_linear("a chain", program(700), program(1400));
}

#[test]
fn a_nest_of_blocks_over_an_exit_desugars_in_proportion_to_its_depth() {
    let program = |n: usize| {
        let mut s = String::from("if x == 0 { return 0 } else { 1 }");
        for _ in 0..n {
            s = format!("{{ let v = {s}; v }}");
        }
        format!("fn f(x: Nat) -> Nat {{ {s} }} f(0)")
    };
    assert_linear("a nest", program(70), program(140));
}

/// The closure comes after an exit in the arguments, so lowering copies it into what is left of the call.
#[test]
fn a_chain_in_a_closure_after_an_exit_desugars_in_proportion_to_its_length() {
    let program = |n| {
        format!(
            "fn m(a: Nat) -> Nat {{ a }} fn h(a: Nat, g: fn(Nat) -> Nat) -> Nat {{ g(a) }} \
             fn f(c: Bool) -> Nat {{ h(if c {{ return 0 }} else {{ 1 }}, |x: Nat| {}) }} f(false)",
            chain(n)
        )
    };
    assert_linear("a closure after the exit", program(700), program(1400));
}

/// The closure comes before the exit, so lowering keeps a copy of it to read again in place.
#[test]
fn a_chain_in_a_closure_before_an_exit_desugars_in_proportion_to_its_length() {
    let program = |n| {
        format!(
            "fn m(a: Nat) -> Nat {{ a }} fn h(g: fn(Nat) -> Nat, a: Nat) -> Nat {{ g(a) }} \
             fn f(c: Bool) -> Nat {{ h(|x: Nat| {}, if c {{ return 0 }} else {{ 1 }}) }} f(false)",
            chain(n)
        )
    };
    assert_linear("a closure before the exit", program(700), program(1400));
}
