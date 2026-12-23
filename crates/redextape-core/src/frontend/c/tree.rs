//! What an rxC file writes, as the parser read it; `lower` turns it into the shared tree. A name is its span:
//! the text is the source's.

use crate::ast::{BinOp, CastTarget};
use crate::span::Span;
use std::collections::HashMap;

/// A whole file.
pub(super) struct Unit {
    /// In source order.
    pub items: Vec<Item>,
    /// By where they start, the declarations that stand inside an item that could not be read. Each still declares
    /// its names.
    pub skipped: Vec<Item>,
}

/// What stands at the top level.
pub(super) enum Item {
    Enum(EnumDecl),
    Struct(StructDecl),
    Typedef(Typedef),
    Fn(Function),
    /// What could not be read, and was reported.
    Error {
        span: Span,
    },
}

/// `enum tag { … };`, the tag optional.
pub(super) struct EnumDecl {
    pub body: EnumBody,
    pub span: Span,
}

/// `struct tag { … };`
pub(super) struct StructDecl {
    pub tag: Span,
    pub body: StructBody,
    pub span: Span,
}

/// `enum tag { … }`, from the `enum` through the `}`.
pub(super) struct EnumBody {
    pub tag: Option<Span>,
    pub items: Vec<Enumerator>,
    pub span: Span,
}

/// `A` or `A = 3`
pub(super) struct Enumerator {
    pub name: Span,
    /// As written, or one past the enumerator before.
    pub value: i64,
    pub span: Span,
}

/// `struct tag { … }`, from the `struct` through the `}`. What holds it has the tag, which only a `typedef` may
/// leave out.
pub(super) struct StructBody {
    pub members: Vec<Member>,
    pub span: Span,
}

/// `T a;` or `T a, b;`
pub(super) struct Member {
    pub ty: Type,
    pub names: Vec<Span>,
}

/// `typedef T name;`
pub(super) struct Typedef {
    pub target: TypedefTarget,
    pub name: Span,
    pub span: Span,
}

pub(super) enum TypedefTarget {
    Type(Type),
    Struct { tag: Option<Span>, body: StructBody },
    Enum(EnumBody),
}

/// `T name(params) { … }`
pub(super) struct Function {
    pub ret: Type,
    pub name: Span,
    pub params: Vec<Param>,
    pub body: Block,
    /// The first `T` it writes, where a library file's function writes one.
    pub type_param: Option<Span>,
    pub span: Span,
}

/// `T name`
pub(super) struct Param {
    pub ty: Type,
    pub name: Span,
}

/// A written type.
pub(super) struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

pub(super) enum TypeKind {
    Nat,
    Int,
    Char,
    Bool,
    /// `list<item>`; `word` is the `list`.
    List {
        word: Span,
        item: Box<Type>,
    },
    Struct {
        tag: Span,
    },
    Enum {
        tag: Span,
    },
    /// A typedef's name, or a library file's `T`.
    Name,
    /// A type refused with a diagnostic, left to inference so that what it declares still binds its name.
    Refused,
}

/// `{ … }`
pub(super) struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

/// One written statement, from its first token through the `;` or `}` that ends it.
pub(super) struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

pub(super) enum StmtKind {
    /// `;`
    Empty,
    Block(Block),
    If {
        cond: Expr,
        then: Body,
        other: Option<Body>,
    },
    While {
        cond: Expr,
        body: Body,
    },
    /// `for (init; cond; step) body`
    For {
        init: Option<Box<ForInit>>,
        cond: Option<Expr>,
        step: Option<Box<Simple>>,
        body: Body,
    },
    /// `do body while (cond);`
    Do {
        body: Body,
        cond: Expr,
    },
    /// `close` is the `}`, or where it is missing, no width after the last token.
    Switch {
        scrutinee: Expr,
        sections: Vec<Section>,
        close: Span,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Decl(Decl),
    Simple(Simple),
    /// What could not be read, and was reported.
    Error,
}

/// What an `if` or a loop runs: a block, or one statement without braces. An `else if` is a `Bare` that holds
/// an `If`.
pub(super) enum Body {
    Block(Block),
    Bare(Box<Stmt>),
}

pub(super) enum ForInit {
    Decl(Decl),
    Simple(Simple),
}

/// `T a = e, b = e`, without its `;`.
pub(super) struct Decl {
    /// Where its first token starts, which a refused qualifier puts before `ty`.
    pub start: usize,
    pub ty: Type,
    pub names: Vec<Declarator>,
}

/// `name = value`
pub(super) struct Declarator {
    pub name: Span,
    pub value: Expr,
}

/// What can stand in a clause of a `for` as well as before a `;`, which is not part of it. A stored-into name
/// is `target`, and `path` the members after it.
pub(super) enum Simple {
    /// `x.a = e`, or `x.a += e` with the operator `op`.
    Assign {
        target: Span,
        path: Vec<Span>,
        op: Option<BinOp>,
        value: Expr,
    },
    /// `x.a++` or `++x.a`: `op` is `Add` or `Sub`, and `op_span` the `++` or `--`.
    Step {
        op: BinOp,
        op_span: Span,
        target: Span,
        path: Vec<Span>,
    },
    Expr(Expr),
}

/// The labels of a `switch` that stand together, and the statements after them.
pub(super) struct Section {
    pub labels: Vec<Label>,
    pub stmts: Vec<Stmt>,
}

/// `case 1:` or `default:`
pub(super) struct Label {
    /// The `case` or `default`.
    pub kw: Span,
    pub kind: LabelKind,
    /// The `:`, or where it is missing, no width after the last token taken.
    pub colon: Span,
}

pub(super) enum LabelKind {
    Case(Constant),
    Default,
    /// A `case` whose value was refused.
    Refused,
}

/// A value the program fixes, where C asks for one.
pub(super) struct Constant {
    pub kind: ConstantKind,
    pub span: Span,
}

pub(super) enum ConstantKind {
    Number(u64),
    /// `-1`
    Negative(i64),
    Char(char),
    /// An enumerator. `Facts::consts` has it.
    Name,
}

/// A written expression. Parentheses round one leave nothing of themselves: no node, and no wider span.
pub(super) enum Expr {
    Number {
        value: u64,
        span: Span,
    },
    Bool {
        value: bool,
        span: Span,
    },
    /// `value` is `None` where the lexer refused the literal, and reported it.
    Char {
        value: Option<char>,
        span: Span,
    },
    /// Adjacent string literals, which C joins.
    Str {
        parts: Vec<StrPart>,
        span: Span,
    },
    /// A variable or an enumerator.
    Name {
        span: Span,
    },
    Call {
        name: Span,
        args: Vec<Expr>,
        span: Span,
    },
    /// `base.a.b`; `base` is never another `Fields`, so a chain of any length is one node.
    Fields {
        base: Box<Expr>,
        names: Vec<Span>,
        span: Span,
    },
    List {
        items: Vec<Expr>,
        span: Span,
    },
    /// `{.x = e}`, its `{` at the offset `open`.
    Record {
        ty: RecordTy,
        open: usize,
        fields: Vec<Designator>,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
        span: Span,
    },
    /// Operators of one level, left to right. `first` is never a run of that level, so a run of any length is
    /// one node.
    Binary {
        first: Box<Expr>,
        rest: Vec<Link>,
        span: Span,
    },
    /// `cond ? then : other`.
    Cond {
        cond: Box<Expr>,
        then: Box<Expr>,
        other: Box<Expr>,
        span: Span,
    },
}

/// The parser's frames hold an `Expr` or a `Stmt` by value at every level of a nest, so a larger one costs stack
/// at each.
const _: () = assert!(size_of::<Expr>() <= size_of::<crate::ast::Expr>());
const _: () = assert!(size_of::<Stmt>() <= size_of::<crate::ast::Stmt>());

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Number { span, .. }
            | Expr::Bool { span, .. }
            | Expr::Char { span, .. }
            | Expr::Str { span, .. }
            | Expr::Name { span }
            | Expr::Call { span, .. }
            | Expr::Fields { span, .. }
            | Expr::List { span, .. }
            | Expr::Record { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Cond { span, .. } => *span,
        }
    }
}

/// One string literal.
pub(super) struct StrPart {
    /// Each character and the source that spells it; `None` where the lexer refused the literal.
    pub chars: Option<Vec<(char, Span)>>,
}

/// How a struct's value says which struct it is.
pub(super) enum RecordTy {
    /// It does not: the type of what it initializes does.
    Context,
    /// `(struct tag){…}`
    Struct { tag: Span },
    /// `(point){…}`, a typedef's name.
    Alias(Span),
}

/// `.name = value`
pub(super) struct Designator {
    pub name: Span,
    pub value: Expr,
}

/// One operator of a run and the operand after it.
pub(super) struct Link {
    pub op: BinOp,
    pub operand: Expr,
}

pub(super) enum UnaryOp {
    Not,
    Neg,
    Cast(CastTarget),
}

/// What the parser's tables resolved and the tree leaves out.
#[derive(Default)]
pub(super) struct Facts {
    /// Each enumerator, the first where two have one name.
    pub consts: HashMap<String, EnumeratorValue>,
    /// The struct each `Expr::Record` builds, by its `open`. Every one has an entry, made where it is built.
    pub records: HashMap<usize, String>,
    /// Each `typedef` whose name declares nothing, by where the name starts.
    pub typedefs: HashMap<usize, TypedefFate>,
}

/// An enumerator's value, and from which offset on its name means it.
pub(super) struct EnumeratorValue {
    pub value: i64,
    /// 0 for one the parser knew before it read any function. An `enum` that a broken item hides is read only
    /// after the functions above it, where its enumerators' names are variables.
    pub from: usize,
}

/// Why the name of a `typedef` declares nothing.
pub(super) enum TypedefFate {
    /// It is its type's own already, as in `typedef struct pt pt;`.
    SameTag,
    /// It was taken, and that was reported.
    Refused,
}
