//! Church `Nat`, canonical sign-magnitude `Int`, and Scott `Bool`/`List` encodings as closed
//! de Bruijn lambda-terms, plus the arithmetic, comparison, and list combinators the lowering uses.
//! Behavioral correctness (these reduce to the right normal forms) is covered in `reduce.rs`'s tests.
//!
//! THESE COMBINATORS REQUIRE NORMAL-ORDER REDUCTION, and the sharpest reason is defined right here:
//! `head`/`tail` pass a deliberately non-normalizing term (`diverge()`) as their `nil` branch on EVERY
//! call, so an applicative-order reducer evaluates it even for a non-empty list and hangs on
//! `head(cons(7, nil))` — a correct program. The Scott booleans below are the other half of a second
//! reason: `lower.rs` hands them both `if` branches unthunked, so call-by-value evaluates the branch not
//! taken. `reduce.rs`'s module doc states the requirement in full, with the third reason (the
//! call-by-name fixpoint combinator) and why confluence does not excuse it.
//!
//! Signed `Int` uses a canonical sign-magnitude Scott pair `\s. s sign mag` (de Bruijn
//! `Abs(App(App(Var 0, sign), mag))`):
//!
//!   * `sign` is a Scott `Bool`: `fls()` (`\t.\f. f`) for `v >= 0`, `tru()` (`\t.\f. t`) for `v < 0`.
//!   * `mag` is a Church numeral `church(|v|)` (`\f.\x. f^|v| x`).
//!   * Both `sign` and `mag` are closed terms, so a normal form needs no shifting under `\s.`.
//!   * Canonical zero invariant: `0` is ALWAYS `\s. s fls 0` (`(false, 0)`). `mk_int` normalizes
//!     computed zeros, `iadd_sub`'s `|b| > |a|` branch guarantees a nonzero difference (`mb - ma >= 1`),
//!     and `nat_to_int` hardcodes `fls()`, so `(true, 0)` is unreachable and a decoder must reject `(true, 0)`.
//!   * Range: for `sign == false`, `mag <= i64::MAX`; for `sign == true`, `1 <= mag <= 2^63` (`2^63`
//!     decodes to `i64::MIN`).
//!     The arithmetic below holds no result to that range, as Church numerals have none: a product past it
//!     is a number a comparison still reads, where the other backends report an overflow
//!     (`docs/language.md`, under λ).
//!
//! THE ENCODINGS COLLIDE, so a normal form CANNOT be decoded without a result type supplied from
//! outside. This is a property of the encodings, not a shortcoming of any particular decoder, and it
//! holds for an independent implementation exactly as it holds for ours:
//!
//!   * `tru()` (`\t.\f. t`) and `nil()` (`\n.\c. n`) are the SAME de Bruijn term, `Abs(Abs(Var 1))`.
//!   * `fls()` (`\t.\f. f`) and `church(0)` (`\f.\x. x`) are both `Abs(Abs(Var 0))`.
//!
//! The collision propagates through structure rather than staying at the leaves: a one-element Scott
//! list holding either one is a single term, so `[0]` and `[false]` are indistinguishable, and so is
//! every larger structure built over them. Nothing recoverable from a printed or reduced term says
//! which was meant. A reader handed only a normal form is therefore not merely inconvenienced — it
//! has strictly insufficient information, and must be told the result type by its caller.

use crate::core::BinOp;
use crate::lambda::term::{LambdaTerm, abs, app, var};

/// Church numeral `n` = `\f.\x. fⁿ x`.
#[must_use]
pub fn church(n: u64) -> LambdaTerm {
    let mut body = var(0); // x
    for _ in 0..n {
        body = app(var(1), body); // f (…)
    }
    abs("f", abs("x", body))
}

/// `succ = \n.\f.\x. f (n f x)`
#[must_use]
pub fn succ() -> LambdaTerm {
    abs("n", abs("f", abs("x", app(var(1), app(app(var(2), var(1)), var(0))))))
}

/// `plus = \m.\n.\f.\x. m f (n f x)`
#[must_use]
pub fn plus() -> LambdaTerm {
    abs("m", abs("n", abs("f", abs("x", app(app(var(3), var(1)), app(app(var(2), var(1)), var(0)))))))
}

/// `mult = \m.\n.\f. m (n f)`
#[must_use]
pub fn mult() -> LambdaTerm {
    abs("m", abs("n", abs("f", app(var(2), app(var(1), var(0))))))
}

/// `pred = \n.\f.\x. n (\g.\h. h (g f)) (\u. x) (\u. u)`  (standard Church predecessor)
#[must_use]
pub fn pred() -> LambdaTerm {
    abs(
        "n",
        abs(
            "f",
            abs(
                "x",
                app(
                    app(app(var(2), abs("g", abs("h", app(var(0), app(var(1), var(3)))))), abs("u", var(1))),
                    abs("u", var(0)),
                ),
            ),
        ),
    )
}

/// `monus = \m.\n. n pred m`  (truncated subtraction: apply `pred` `n` times to `m`).
#[must_use]
pub fn monus() -> LambdaTerm {
    abs("m", abs("n", app(app(var(0), pred()), var(1))))
}

/// `pair = \a.\b.\s. s a b`; `p true` is the first, `p false` the second.
fn pair() -> LambdaTerm {
    abs("a", abs("b", abs("s", app(app(var(0), var(2)), var(1)))))
}

/// `div_mod_loop = \m.\n. m STEP (pair 0 m)`, `STEP = \p. p (\q.\r. le n r (pair (succ q) (monus r n)) (pair q r))`:
/// `m` rounds of "take `n` from the remainder while it fits", ending at `pair (m / n) (m % n)`. `m`
/// rounds suffice, as each that subtracts takes at least 1. At `n = 0` every round fits, so the bare
/// loop ends at `pair m m`, which is why `div` and `modulo` test the divisor first.
///
/// STEP opens its pair rather than passing `p` to `fst` and `snd`: normal order substitutes an
/// argument unreduced, so naming `p` three times would rebuild the previous round three times, and
/// the rounds would cost 3^m.
fn div_mod_loop() -> LambdaTerm {
    // Under \m.\n.\p.\q.\r: r = 0, q = 1, p = 2, n = 3.
    let fits = app(app(le(), var(3)), var(0));
    let taken = app(app(pair(), app(succ(), var(1))), app(app(monus(), var(0)), var(3)));
    let kept = app(app(pair(), var(1)), var(0));
    let step = abs("p", app(var(0), abs("q", abs("r", app(app(fits, taken), kept)))));
    abs("m", abs("n", app(app(var(1), step), app(app(pair(), church(0)), var(1)))))
}

/// `div = \m.\n. is_zero n DIVERGE (div_mod_loop m n true)`: truncating `/`. A zero divisor
/// selects `diverge()`, as `head` does on nil, so the leg ends `HitCap` where the reference faults.
#[must_use]
pub fn div() -> LambdaTerm {
    div_or_mod(tru())
}

/// `modulo = \m.\n. is_zero n DIVERGE (div_mod_loop m n false)`: `%`, faulting as `div` does.
#[must_use]
pub fn modulo() -> LambdaTerm {
    div_or_mod(fls())
}

/// `\m.\n. is_zero n DIVERGE (div_mod_loop m n pick)`, `pick` a closed selector.
fn div_or_mod(pick: LambdaTerm) -> LambdaTerm {
    let pair = app(app(div_mod_loop(), var(1)), var(0));
    abs("m", abs("n", app(app(app(is_zero(), var(0)), diverge()), app(pair, pick))))
}

/// `is_zero = \n. n (\x. false) true`
#[must_use]
pub fn is_zero() -> LambdaTerm {
    abs("n", app(app(var(0), abs("x", fls())), tru()))
}

/// Scott/Church `true = \t.\f. t`.
#[must_use]
pub fn tru() -> LambdaTerm {
    abs("t", abs("f", var(1)))
}

/// Scott/Church `false = \t.\f. f`.
#[must_use]
pub fn fls() -> LambdaTerm {
    abs("t", abs("f", var(0)))
}

/// `not = \b. b false true`
#[must_use]
pub fn not() -> LambdaTerm {
    abs("b", app(app(var(0), fls()), tru()))
}

/// `and = \a.\b. a b false`
#[must_use]
pub fn and() -> LambdaTerm {
    abs("a", abs("b", app(app(var(1), var(0)), fls())))
}

/// Scott `nil = \n.\c. n`.
#[must_use]
pub fn nil() -> LambdaTerm {
    abs("n", abs("c", var(1)))
}

/// Scott `cons = \h.\t.\n.\c. c h t`.
#[must_use]
pub fn cons() -> LambdaTerm {
    abs("h", abs("t", abs("n", abs("c", app(app(var(0), var(3)), var(2))))))
}

/// `head = \l. l DIVERGE (\h.\t. h)` — the `nil` branch is an arbitrary closed term; the
/// interpreter's `head(nil)` is a runtime error, and the oracle only compares programs that do not
/// evaluate it. Use `\h.\t. h` for the cons branch.
#[must_use]
pub fn head() -> LambdaTerm {
    abs("l", app(app(var(0), diverge()), abs("h", abs("t", var(1)))))
}

/// `tail = \l. l DIVERGE (\h.\t. t)`
#[must_use]
pub fn tail() -> LambdaTerm {
    abs("l", app(app(var(0), diverge()), abs("h", abs("t", var(0)))))
}

/// `is_empty = \l. l true (\h.\t. false)`
#[must_use]
pub fn is_empty() -> LambdaTerm {
    abs("l", app(app(var(0), tru()), abs("h", abs("t", fls()))))
}

/// `identity = \x. x`: `chars`, `string`, `code` and `char`. A `Char` is its Church numeral and a
/// `String` its Scott list of them, so each conversion answers its argument.
#[must_use]
pub fn identity() -> LambdaTerm {
    abs("x", var(0))
}

/// A closed non-normalizing term used as the `nil` branch of `head`/`tail` and the zero-divisor
/// branch of `div`/`modulo`. Never selected by a well-typed program that does not take `head`/`tail`
/// of an empty list or divide by zero. Also what `lower.rs` lowers a `Core::Fail` to: λ has no fault, so
/// a fault is a term with no normal form, and the leg ends `HitCap` where the reference faults.
pub(crate) fn diverge() -> LambdaTerm {
    // (\x. x x) (\x. x x)
    let omega = abs("x", app(var(0), var(0)));
    app(omega.clone(), omega)
}

/// Comparison combinators on Church numerals -> Scott bool. `le m n = is_zero (monus m n)`.
fn le() -> LambdaTerm {
    abs("m", abs("n", app(is_zero(), app(app(monus(), var(1)), var(0)))))
}

/// `eq m n = and (le m n) (le n m)`
fn eq() -> LambdaTerm {
    abs("m", abs("n", app(app(and(), app(app(le(), var(1)), var(0))), app(app(le(), var(0)), var(1)))))
}

/// Canonical sign-magnitude `Int`: `\s. s sign (church |v|)`, with `sign = false` for `v >= 0`
/// and `sign = true` for `v < 0`. Normal form; zero is always `\s. s false 0`.
#[must_use]
pub fn signed_int(v: i64) -> LambdaTerm {
    let sign = if v < 0 { tru() } else { fls() };
    abs("s", app(app(var(0), sign), church(v.unsigned_abs())))
}

/// `eq_bool = \p.\q. p q (not q)`
fn eq_bool() -> LambdaTerm {
    abs("p", abs("q", app(app(var(1), var(0)), app(not(), var(0)))))
}

/// `xor_bool = \p.\q. p (not q) q`
fn xor_bool() -> LambdaTerm {
    abs("p", abs("q", app(app(var(1), app(not(), var(0))), var(0))))
}

/// `mk_int = \neg.\mag. is_zero mag (\s. s false 0) (\s. s neg mag)`:
/// enforces canonical zero so `(true, 0)` is unreachable from any reduced combinator.
fn mk_int() -> LambdaTerm {
    abs("neg", abs("mag", app(app(app(is_zero(), var(0)), signed_int(0)), abs("s", app(app(var(0), var(2)), var(1))))))
}

/// Unpack two `Int` operands once each: `\a.\b. a (\sa.\ma. b (\sb.\mb. body))`.
/// Under `body`, de Bruijn indices are `mb = 0`, `sb = 1`, `ma = 2`, `sa = 3`.
fn unpack_two_ints(body: LambdaTerm) -> LambdaTerm {
    abs("a", abs("b", app(var(1), abs("sa", abs("ma", app(var(2), abs("sb", abs("mb", body))))))))
}

/// Signed addition (`flip_b == false`) or subtraction (`flip_b == true`).
/// Unpacks `a` and `b` once so normal order never duplicates an unreduced operand.
fn iadd_sub(flip_b: bool) -> LambdaTerm {
    let (sa, ma, sb_raw, mb) = (var(3), var(2), var(1), var(0));
    let sb = if flip_b { app(not(), sb_raw) } else { sb_raw };
    let same_sign = app(app(eq_bool(), sa.clone()), sb.clone());
    let sum_branch = app(app(mk_int(), sa.clone()), app(app(plus(), ma.clone()), mb.clone()));
    let a_ge_b = app(app(mk_int(), sa), app(app(monus(), ma.clone()), mb.clone()));
    let b_gt_a = app(app(pair(), sb), app(app(monus(), mb.clone()), ma.clone()));
    let diff_branch = app(app(app(app(le(), mb), ma), a_ge_b), b_gt_a);
    unpack_two_ints(app(app(same_sign, sum_branch), diff_branch))
}

fn iadd() -> LambdaTerm {
    iadd_sub(false)
}

fn isub() -> LambdaTerm {
    iadd_sub(true)
}

/// `imul = \a.\b. a (\sa.\ma. b (\sb.\mb. mk_int (xor_bool sa sb) (mult ma mb)))`
fn imul() -> LambdaTerm {
    let sign = app(app(xor_bool(), var(3)), var(1));
    let mag = app(app(mult(), var(2)), var(0));
    unpack_two_ints(app(app(mk_int(), sign), mag))
}

/// Shared zero-divisor guard and sign-magnitude dispatch for `idiv` and `imod`.
fn idiv_or_imod(sign: LambdaTerm, pick: LambdaTerm) -> LambdaTerm {
    let zero_div = app(is_zero(), var(0));
    let q_or_r = app(app(app(div_mod_loop(), var(2)), var(0)), pick);
    let res = app(app(mk_int(), sign), q_or_r);
    unpack_two_ints(app(app(zero_div, diverge()), res))
}

/// `idiv = \a.\b. a (\sa.\ma. b (\sb.\mb. is_zero mb DIVERGE (mk_int (xor_bool sa sb) (div_mod_loop ma mb true))))`
fn idiv() -> LambdaTerm {
    idiv_or_imod(app(app(xor_bool(), var(3)), var(1)), tru())
}

/// `imod = \a.\b. a (\sa.\ma. b (\sb.\mb. is_zero mb DIVERGE (mk_int sa (div_mod_loop ma mb false))))`
fn imod() -> LambdaTerm {
    idiv_or_imod(var(3), fls())
}

/// `ieq = \a.\b. a (\sa.\ma. b (\sb.\mb. and (eq_bool sa sb) (eq ma mb)))`
fn ieq() -> LambdaTerm {
    let same_sign = app(app(eq_bool(), var(3)), var(1));
    let same_mag = app(app(eq(), var(2)), var(0));
    unpack_two_ints(app(app(and(), same_sign), same_mag))
}

/// `ine = \a.\b. not (ieq a b)`
fn ine() -> LambdaTerm {
    abs("a", abs("b", app(not(), app(app(ieq(), var(1)), var(0)))))
}

/// `ile = \a.\b. a (\sa.\ma. b (\sb.\mb. sa (sb (le mb ma) true) (sb false (le ma mb))))`
fn ile() -> LambdaTerm {
    let neg_a = app(app(var(1), app(app(le(), var(0)), var(2))), tru());
    let pos_a = app(app(var(1), fls()), app(app(le(), var(2)), var(0)));
    unpack_two_ints(app(app(var(3), neg_a), pos_a))
}

/// `ilt = \a.\b. not (ile b a)`
fn ilt() -> LambdaTerm {
    abs("a", abs("b", app(not(), app(app(ile(), var(0)), var(1)))))
}

/// `igt = \a.\b. not (ile a b)`
fn igt() -> LambdaTerm {
    abs("a", abs("b", app(not(), app(app(ile(), var(1)), var(0)))))
}

/// `ige = \a.\b. ile b a`
fn ige() -> LambdaTerm {
    abs("a", abs("b", app(app(ile(), var(0)), var(1))))
}

/// `nat_to_int = \n.\s. s false n`: injects a Church `Nat` into canonical `Int`.
#[must_use]
pub fn nat_to_int() -> LambdaTerm {
    abs("n", abs("s", app(app(var(0), fls()), var(1))))
}

/// `int_to_nat = \x. x (\s.\m. s DIVERGE m)`: extracts magnitude for non-negative `Int`,
/// diverging on negative inputs (hitting cap where strict backends fault).
#[must_use]
pub fn int_to_nat() -> LambdaTerm {
    abs("x", app(var(0), abs("s", abs("m", app(app(var(1), diverge()), var(0))))))
}

/// The lambda-term implementing a Core binary operator.
#[must_use]
pub fn binop(op: BinOp) -> LambdaTerm {
    match op {
        BinOp::Add => plus(),
        BinOp::Sub => monus(),
        BinOp::Mul => mult(),
        BinOp::Eq => eq(),
        BinOp::Ne => abs("m", abs("n", app(not(), app(app(eq(), var(1)), var(0))))),
        BinOp::Lt => abs("m", abs("n", app(app(le(), app(succ(), var(1))), var(0)))), // m+1 <= n
        BinOp::Le => le(),
        BinOp::Gt => abs("m", abs("n", app(app(le(), app(succ(), var(0))), var(1)))), // n+1 <= m
        BinOp::Ge => abs("m", abs("n", app(app(le(), var(0)), var(1)))),              // n <= m
        BinOp::Div => div(),
        BinOp::Mod => modulo(),
        BinOp::IAdd => iadd(),
        BinOp::ISub => isub(),
        BinOp::IMul => imul(),
        BinOp::IDiv => idiv(),
        BinOp::IMod => imod(),
        BinOp::IEq => ieq(),
        BinOp::INe => ine(),
        BinOp::ILt => ilt(),
        BinOp::ILe => ile(),
        BinOp::IGt => igt(),
        BinOp::IGe => ige(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn church_zero_and_two_have_the_right_shape() {
        // 0 = \f.\x. x
        assert_eq!(church(0), abs("f", abs("x", var(0))));
        // 2 = \f.\x. f (f x)
        assert_eq!(church(2), abs("f", abs("x", app(var(1), app(var(1), var(0))))));
    }

    #[test]
    fn scott_booleans_have_the_right_shape() {
        // true = \t.\f. t ; false = \t.\f. f
        assert_eq!(tru(), abs("t", abs("f", var(1))));
        assert_eq!(fls(), abs("t", abs("f", var(0))));
    }

    #[test]
    fn scott_nil_and_cons_have_the_right_shape() {
        // nil = \n.\c. n ; cons = \h.\t.\n.\c. c h t
        assert_eq!(nil(), abs("n", abs("c", var(1))));
        assert_eq!(cons(), abs("h", abs("t", abs("n", abs("c", app(app(var(0), var(3)), var(2)))))));
    }

    #[test]
    fn signed_int_has_canonical_sign_magnitude_shape() {
        assert_eq!(signed_int(0), abs("s", app(app(var(0), fls()), church(0))));
        assert_eq!(signed_int(3), abs("s", app(app(var(0), fls()), church(3))));
        assert_eq!(signed_int(-3), abs("s", app(app(var(0), tru()), church(3))));
        assert_eq!(signed_int(0).depth(), 5);
        for n in [1i64, 2, 3, 7] {
            let expected = u32::try_from(n).unwrap() + 4;
            assert_eq!(signed_int(n).depth(), expected, "+{n}");
            assert_eq!(signed_int(-n).depth(), expected, "-{n}");
        }
    }

    #[test]
    fn binop_dispatches_arith_and_comparison() {
        use crate::core::BinOp;
        for op in [
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
            BinOp::Div,
            BinOp::Mod,
            BinOp::IAdd,
            BinOp::ISub,
            BinOp::IMul,
            BinOp::IDiv,
            BinOp::IMod,
            BinOp::IEq,
            BinOp::INe,
            BinOp::ILt,
            BinOp::ILe,
            BinOp::IGt,
            BinOp::IGe,
        ] {
            assert_eq!(binop(op).maxfree(), 0, "{op:?} must be closed");
        }
        assert_eq!(nat_to_int().maxfree(), 0);
        assert_eq!(int_to_nat().maxfree(), 0);
    }
}
