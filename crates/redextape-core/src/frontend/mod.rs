//! The front-ends beside redextape's own syntax: one module each, `c` for `.rxc` and `ml` for `.rxml`.
//!
//! A front-end owns its lexer, its parser and the spelling `language::Language`'s display seam prints
//! in; it parses into the shared surface AST (`ast.rs`) and hands that to everything after the parse.
//! Its entry point is the arm `Language::parse` gives it. redextape's own lexer and parser stay in
//! `lexer.rs` and `parser.rs`.

pub mod c;
pub mod ml;
