//! The ML-like front-end, `.rxml`: OCaml's spelling of curried functions, lists and `match`.

pub(crate) mod display;
pub mod lexer;
mod lower;
pub(crate) mod parser;

#[cfg(test)]
mod tests;
