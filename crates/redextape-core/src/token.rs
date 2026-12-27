//! Tokens. `TokenKind` is `Copy` — identifier/keyword spelling is recovered from the source by
//! span, not stored here.

use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    // Literals & names.
    /// A number's value, or `None` for one past every `Nat`, which the lexer has refused: no reader can take
    /// another number for it.
    Nat(Option<u64>),
    Ident,
    // Keywords.
    Fn,
    Let,
    Mut,
    If,
    Else,
    While,
    True,
    False,
    // Operators.
    Plus,
    Minus,
    Star,
    Eq,     // ==
    Ne,     // !=
    Lt,     // <
    Le,     // <=
    Gt,     // >
    Ge,     // >=
    Assign, // =
    Slash,
    Percent,
    // Delimiters & punctuation.
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Pipe, // | (closure delimiter)
    Dot,  // . (UFCS method call)
    // Boolean operators.
    AndAnd, // &&
    OrOr,   // || (also a closure with no parameters, or two closure bars run together: the parser splits it)
    Bang,   // !
    // `for` loops, and the exclusive range a counting one reads.
    For,
    In,
    DotDot, // .. (an exclusive range, wherever an expression stands)
    // Character and string literals. A string carries no payload: the parser reads its characters back
    // from its span through `escape::scan`, which is what gives each one a span of its own.
    Char(char),
    Str,
    // Type annotations: `let x: T`, `fn f(x: T) -> R`, and a function type's `fn(A) -> R`.
    Colon, // :
    Arrow, // ->
    // Early exits: `break` and `continue` leave or restart the innermost loop, `return` its fn or closure.
    Break,
    Continue,
    Return,
    // `loop { ... }`, which repeats its body until a `break` or `return` leaves it.
    Loop,
    // `'name`, a loop's label, where it is written and where an exit names it.
    Label,
    // An inclusive range.
    DotDotEq, // ..=
    // Compound assignment: `x op= e` stores `x op e`.
    PlusAssign,    // +=
    MinusAssign,   // -=
    StarAssign,    // *=
    SlashAssign,   // /=
    PercentAssign, // %=
    // `match` and its punctuation: `=>` ends an arm's pattern, `@` names a list pattern's rest.
    Match,
    FatArrow, // =>
    At,       // @
    // Faults: `panic("m")` and `assert(c, "m");`.
    Panic,
    Assert,
    // Sum types: `enum Name<T> { V, W(T) }`, and the path `Name::V` that names one of its variants.
    Enum,
    ColonColon, // ::
    Question,   // ? (gives an `Option`'s value, or leaves the function with `None`)
    // Record types: `struct P { x: Nat }`.
    Struct,
    // Type aliases: `type P = (Nat, Nat);`. The keyword only where a name follows it.
    Type,
    // End of input.
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// A `//` line comment the lexer kept instead of discarding. The TEXT is not stored —
/// `src[span.start..span.end]` recovers it, for the same reason `TokenKind` is `Copy` and identifier
/// spelling is recovered by span rather than held.
///
/// The span covers `//` through the last byte before the newline, so a CRLF line ending leaves the
/// `\r` inside it; the printer trims trailing whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment {
    pub span: Span,
    /// True when only whitespace separates this comment from the previous newline (or the start of
    /// input). Decided HERE, where the backward scan is already in reach, rather than recomputed by
    /// the printer — two places deciding what "own line" means is one place too many, and only one of
    /// them would be tested.
    pub own_line: bool,
}
