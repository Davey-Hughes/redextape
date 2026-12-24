//! The rxML front-end, `.rxml`: OCaml's spelling of curried functions, lists and `match`.

mod abbreviations;
mod arity;
pub(crate) mod display;
pub mod lexer;
mod lower;
pub(crate) mod parser;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod currying_tests;
