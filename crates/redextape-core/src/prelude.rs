//! Builtin bindings shared by the typechecker and the interpreter. The list primitives live here
//! so `map`/`fold` can be written in the language itself. (`nil`/`cons`/`head`/`tail`/`is_empty`
//! are first-class values, not keywords.)

use crate::language::Language;
use crate::ty::{Scheme, Ty};
use crate::value::{Builtin, Value};

/// Names of the builtin values, in a stable order.
pub const BUILTIN_NAMES: [&str; 11] =
    ["nil", "cons", "head", "tail", "is_empty", "chars", "string", "code", "char", "int", "nat"];

/// Builtins with an uncapturable `$` alias in `runtime_env`, each beside its alias. Standard
/// library code calls a builtin only through its alias, so a user `fn head` cannot capture it; this
/// is the map `desugar` renames by and `library::Library::build` checks against.
pub const ALIASED_BUILTINS: [(&str, &str); 11] = [
    ("cons", "$cons"),
    ("nil", "$nil"),
    ("head", "$head"),
    ("tail", "$tail"),
    ("is_empty", "$is_empty"),
    ("chars", "$chars"),
    ("string", "$string"),
    ("code", "$code"),
    ("char", "$char"),
    ("int", "$int"),
    ("nat", "$nat"),
];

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
        // The four identity conversions (`chars`, `string`, `code`, `char`): a `Char` is its code point and
        // a `String` its `List<Char>` at run time; only these types tell the two readings apart.
        ("chars".into(), Scheme::mono(Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char)))))),
        ("string".into(), Scheme::mono(Ty::Fun(vec![Ty::List(Box::new(Ty::Char))], Box::new(Ty::String)))),
        ("code".into(), Scheme::mono(Ty::Fun(vec![Ty::Char], Box::new(Ty::Nat)))),
        ("char".into(), Scheme::mono(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Char)))),
        // Checked numeric conversions between `Nat` and `Int`.
        ("int".into(), Scheme::mono(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Int)))),
        ("nat".into(), Scheme::mono(Ty::Fun(vec![Ty::Int], Box::new(Ty::Nat)))),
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
        ("int".into(), Value::Builtin(Builtin::NatToInt)),
        ("nat".into(), Value::Builtin(Builtin::IntToNat)),
        ("$box".into(), Value::Builtin(Builtin::Box)),
        ("$box_get".into(), Value::Builtin(Builtin::BoxGet)),
        ("$box_set".into(), Value::Builtin(Builtin::BoxSet)),
        // `$` is unforgeable in source, so these aliases protect synthesized list operations in
        // desugar, defunctionalization and library bodies from user bindings such as `fn head`.
        // Every alias means the same thing as its bare builtin, including faults; `$nil` is a value.
        // Typechecking sees surface names only. Other Core names such as `$list_{name}`, `$range`,
        // and `$range_inclusive` have no bare builtin counterpart.
        ("$cons".into(), Value::Builtin(Builtin::Cons)),
        ("$head".into(), Value::Builtin(Builtin::Head)),
        ("$tail".into(), Value::Builtin(Builtin::Tail)),
        ("$nil".into(), Value::Nil),
        ("$is_empty".into(), Value::Builtin(Builtin::IsEmpty)),
        ("$chars".into(), Value::Builtin(Builtin::Identity)),
        ("$string".into(), Value::Builtin(Builtin::Identity)),
        ("$code".into(), Value::Builtin(Builtin::Identity)),
        ("$char".into(), Value::Builtin(Builtin::Identity)),
        ("$int".into(), Value::Builtin(Builtin::NatToInt)),
        ("$nat".into(), Value::Builtin(Builtin::IntToNat)),
    ]
}

/// The built-in type names an annotation can write, each with how many type arguments it takes. `Unit`
/// is not one: it stays internal, typing statements, and no annotation can name it.
pub const BUILTIN_TYPES: [(&str, usize); 6] =
    [("Nat", 0), ("Int", 0), ("Bool", 0), ("Char", 0), ("String", 0), ("List", 1)];

/// Whether `name` is the `_` that redextape refuses as the name of a declared type: a written type reads it as one to
/// infer. Such a declaration declares nothing. rxC takes `_` as a name.
pub(crate) fn is_blank_type_name(language: Language, name: &str) -> bool {
    language == Language::Redextape && name == "_"
}

/// The type a name in `BUILTIN_TYPES` stands for, given its arguments, or `None` for a name not in the
/// table or a count of arguments it does not take. `typeck::resolve_type` reports those two cases.
#[must_use]
pub fn builtin_type(name: &str, mut args: Vec<Ty>) -> Option<Ty> {
    match (name, args.len()) {
        ("Nat", 0) => Some(Ty::Nat),
        ("Int", 0) => Some(Ty::Int),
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
