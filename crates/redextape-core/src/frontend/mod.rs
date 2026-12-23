//! The front-ends beside redextape's own syntax: one module each, `c` for `.rxc` and `ml` for `.rxml`.
//!
//! A front-end owns its lexer, its parser and the spelling `language::Language`'s display seam prints
//! in, and hands the shared surface AST (`ast.rs`) to everything after the parse. `ml`'s parser builds
//! that AST itself; `c`'s builds a tree of its own, which `c` then lowers. A front-end's entry point is
//! the arm `Language::parse` gives it. redextape's own lexer and parser stay in `lexer.rs` and
//! `parser.rs`.

pub mod c;
pub mod ml;
