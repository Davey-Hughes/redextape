//! Builtin bindings shared by the typechecker and the interpreter. The list primitives live here
//! so `map`/`fold` can be written in the language itself. (`nil`/`cons`/`head`/`tail`/`is_empty`
//! are first-class values, not keywords.)

use crate::ty::{Scheme, Ty};
use crate::value::{Builtin, Value};

/// Names of the builtin values, in a stable order.
pub const BUILTIN_NAMES: [&str; 9] = ["nil", "cons", "head", "tail", "is_empty", "chars", "string", "code", "char"];

/// The initial type environment: `name -> polymorphic scheme`.
#[must_use]
pub fn type_env() -> Vec<(String, Scheme)> {
    // Type variable 0 stands for the list element type `a`; each scheme quantifies over it.
    let a = || Ty::Var(0);
    let list = || Ty::List(Box::new(a()));
    vec![
        ("nil".into(), Scheme { vars: vec![0], ty: list() }),
        ("cons".into(), Scheme { vars: vec![0], ty: Ty::Fun(vec![a(), list()], Box::new(list())) }),
        ("head".into(), Scheme { vars: vec![0], ty: Ty::Fun(vec![list()], Box::new(a())) }),
        ("tail".into(), Scheme { vars: vec![0], ty: Ty::Fun(vec![list()], Box::new(list())) }),
        ("is_empty".into(), Scheme { vars: vec![0], ty: Ty::Fun(vec![list()], Box::new(Ty::Bool)) }),
        // The four conversions. A `Char` is its code point and a `String` its `List<Char>` at run time, so
        // each is the identity there; only these types tell the two readings apart.
        ("chars".into(), Scheme::mono(Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char)))))),
        ("string".into(), Scheme::mono(Ty::Fun(vec![Ty::List(Box::new(Ty::Char))], Box::new(Ty::String)))),
        ("code".into(), Scheme::mono(Ty::Fun(vec![Ty::Char], Box::new(Ty::Nat)))),
        ("char".into(), Scheme::mono(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Char)))),
    ]
}

/// The initial runtime environment: `name -> builtin value`.
#[must_use]
pub fn runtime_env() -> Vec<(String, Value)> {
    vec![
        ("nil".into(), Value::Nil),
        ("cons".into(), Value::Builtin(Builtin::Cons)),
        ("head".into(), Value::Builtin(Builtin::Head)),
        ("tail".into(), Value::Builtin(Builtin::Tail)),
        ("is_empty".into(), Value::Builtin(Builtin::IsEmpty)),
        ("chars".into(), Value::Builtin(Builtin::Identity)),
        ("string".into(), Value::Builtin(Builtin::Identity)),
        ("code".into(), Value::Builtin(Builtin::Identity)),
        ("char".into(), Value::Builtin(Builtin::Identity)),
        ("$box".into(), Value::Builtin(Builtin::Box)),
        ("$box_get".into(), Value::Builtin(Builtin::BoxGet)),
        ("$box_set".into(), Value::Builtin(Builtin::BoxSet)),
        // Uncapturable aliases of five list names, which a user program can otherwise bind
        // (`cons`/`head`/`tail`/`nil`/`is_empty`, all five in `BUILTIN_NAMES` above). Two passes synthesize calls to
        // them and must not have those captured by a user `fn`/value of the same name: `desugar` builds every list,
        // string and tuple literal from `$cons`/`$nil`, every projection and pattern from `$head`/`$tail`/`$is_empty` and
        // every `==`/`!=` helper from `$is_empty`/`$head`/`$tail`, and `defunc` builds its closure scaffolding
        // (`$applyN`'s tag test, the `cons(tag, env)` representation, and the empty-list terminator that closes a
        // closed closure's env / a captured-value env list / a dispatcher's fault sentinel) from the first four. `$` is
        // unforgeable in user source, so a user `fn head` cannot capture a projection. Other synthesized names —
        // `$a{i}`/`$env`/`$clos`/`$apply{arity}`/`$boxh{k}`/`$box`/`$box_get`/`$box_set`/`$match{n}`/`$part{n}`/`$for{n}`/`$end{n}`/
        // `$eq{n}`/`$xs`/`$ys`/`$break{n}`/`$continue{n}`/`$return{f}`/`$more{n}`/`$rest{n}`/`$rhs{n}` — are `$`-prefixed,
        // so they have no bare form to shadow. Same `Value`/`Builtin` variant as the bare name — identical behaviour,
        // including faults (`$nil` is `Value::Nil`, same as `nil`, not a `Builtin` — it is a value, not a function) —
        // see `lower_rxm.rs`'s `dollar_aliases_match_their_bare_builtins`, which pins both a value and a fault pair per
        // alias. Every backend takes them: `lower_rxm` dispatches on them, `lambda::lower`'s `resolve` gives each its
        // bare name's encoder, and `defunc` keeps the four functions as direct calls (`BUILTIN_FNS`) and `$nil` as the
        // empty list (`dollar_aliases_stay_direct_calls`). Runtime env ONLY, by convention rather than anything that
        // enforces it: like `$box*`, these are not added to the typecheck env or to `BUILTIN_NAMES` above, but neither
        // omission is load-bearing — `defunc` (`BUILTIN_NAMES`' one reader) counts a builtin only beside a root binder
        // of its name, never an alias's, and `typeck` sees only a `$`-free user AST, typing tuples structurally.
        ("$cons".into(), Value::Builtin(Builtin::Cons)),
        ("$head".into(), Value::Builtin(Builtin::Head)),
        ("$tail".into(), Value::Builtin(Builtin::Tail)),
        ("$nil".into(), Value::Nil),
        ("$is_empty".into(), Value::Builtin(Builtin::IsEmpty)),
    ]
}

/// The built-in type names an annotation can write, each with how many type arguments it takes. `Unit`
/// is not one: it stays internal, typing statements, and no annotation can name it.
pub const BUILTIN_TYPES: [(&str, usize); 5] = [("Nat", 0), ("Bool", 0), ("Char", 0), ("String", 0), ("List", 1)];

/// The type a name in `BUILTIN_TYPES` stands for, given its arguments, or `None` for a name not in the
/// table or a count of arguments it does not take. `typeck::resolve_type` reports those two cases.
#[must_use]
pub fn builtin_type(name: &str, mut args: Vec<Ty>) -> Option<Ty> {
    match (name, args.len()) {
        ("Nat", 0) => Some(Ty::Nat),
        ("Bool", 0) => Some(Ty::Bool),
        ("Char", 0) => Some(Ty::Char),
        ("String", 0) => Some(Ty::String),
        ("List", 1) => args.pop().map(|elem| Ty::List(Box::new(elem))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `defunc` reads `BUILTIN_NAMES` to tell which free names are builtins, while the typechecker and
    /// hover read `type_env`, so the two list exactly the same names, in the same order.
    #[test]
    fn builtin_names_are_exactly_the_type_envs() {
        let typed: Vec<String> = type_env().into_iter().map(|(name, _)| name).collect();
        assert_eq!(typed, BUILTIN_NAMES);
    }

    /// Every name in `BUILTIN_TYPES` builds a type at its own arity and at no other, so the table and
    /// `builtin_type` cannot disagree about which names are types.
    #[test]
    fn builtin_types_build_at_exactly_their_arity() {
        for (name, arity) in BUILTIN_TYPES {
            for n in 0..3 {
                let built = builtin_type(name, vec![Ty::Nat; n]);
                assert_eq!(built.is_some(), n == arity, "{name} with {n} arguments: {built:?}");
            }
        }
        assert_eq!(builtin_type("List", vec![Ty::Bool]), Some(Ty::List(Box::new(Ty::Bool))));
        assert_eq!(builtin_type("Unit", Vec::new()), None);
    }
}
