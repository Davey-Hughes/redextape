//! The surface AST — the tree every front-end gives, before desugaring. Statements (`let`, `fn`,
//! assignment, `while`, `for`, expression statements) are distinct from value-producing expressions;
//! blocks used as values must carry a `tail` expression (the typechecker enforces this).

use crate::language::Language;
use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub block: Block,
    /// The language the program was written in, which is what its types and values print in.
    pub language: Language,
    /// True only for an rxML program parsed curried whose lowering split a function of several
    /// parameters or an application of several arguments into one per call, or that names a library
    /// function, `List.map`. So for a program that names one it is the mode it was parsed in, and the
    /// library it reaches (`library::of`) is the one built in that mode; otherwise it is a front-end
    /// hint that nothing after the parse reads but what says so to the user.
    pub curried: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

/// One parameter of a `fn` or a lambda: its name, and the span of that name in the source.
///
/// A parameter written as a pattern, `(a, b)` or `Point { x, y }`, keeps that pattern in
/// `pattern`; `name` is then a fresh `$arg` name user code cannot bind, and `span` is the pattern's.
///
/// A pair rather than `Vec<String>` beside `Vec<Span>`, because two parallel vectors carry a
/// length invariant nothing enforces — a front-end writes both and the printer reads one, so a
/// desync produces wrong spans rather than a failure. Navigation needs the span; nothing else does.
///
/// Holds no `Expr` or `Block`, so it stays outside the iterative `Drop` worklist below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub span: Span,
    /// The parameter's written type, `x: T`, or `None` when it has none. A `for` variable over a
    /// range is a `Param` that never has one.
    pub ty: Option<TypeExpr>,
    /// The pattern a `fn` or closure parameter was written as, when it is not a plain name or a lone `_`:
    /// a tuple pattern or a struct pattern. Always irrefutable, which typeck checks. `None` for a plain
    /// name, and for every `Param` that is not a parameter (a record field, an assignment path).
    pub pattern: Option<Box<Pattern>>,
}

/// A written type, as an annotation spells it. Front-end neutral: rxC's `list<nat>` and rxML's
/// `nat list` map onto the same nodes, and `typeck::resolve_type` gives each its `Ty`. Holds no `Expr`
/// or `Block`, and its nesting is bounded by the parser's `MAX_PARSE_DEPTH`, so the default recursive
/// `Drop` is safe here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    /// The whole written type. A grouping `(T)` is `T`'s node, with `T`'s span.
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeExprKind {
    /// A type name with its type arguments, if any: `Nat`, `T`, `List<Nat>`. Whether the name is a
    /// declared type parameter, a built-in or neither is typeck's question, not the parser's.
    Named { name: String, name_span: Span, args: Vec<TypeExpr> },
    /// Two or more parts.
    Tuple(Vec<TypeExpr>),
    /// A function type: its parameter types and its result type.
    Fun { params: Vec<TypeExpr>, ret: Box<TypeExpr> },
    /// A type left for inference to fill in: a fresh flexible variable.
    Infer,
    /// A type its parser has refused and reported. A program with one is not checked, so nothing that uses
    /// the type is reported. In the tree the editor recovers, inference reads it as `Infer`, and hover and
    /// navigation read `written`, whose `params` are the type parameters an rxML abbreviation declares and
    /// may not take.
    Refused { params: Vec<TypeParam>, written: Box<TypeExpr> },
}

impl TypeExpr {
    /// Mark this type refused, once its parser has reported it.
    pub(crate) fn refuse(&mut self, params: Vec<TypeParam>) {
        let kind = std::mem::replace(&mut self.kind, TypeExprKind::Infer);
        self.kind = TypeExprKind::Refused { params, written: Box::new(TypeExpr { kind, span: self.span }) };
    }

    /// The type as the source has it, refused or not.
    pub(crate) fn written(&self) -> &TypeExpr {
        if let TypeExprKind::Refused { written, .. } = &self.kind { written } else { self }
    }

    /// The span of the first `_` written anywhere in this type, or `None` when it has none. A refused type
    /// is reported already, so it has none.
    #[must_use]
    pub fn infer_span(&self) -> Option<Span> {
        match &self.kind {
            TypeExprKind::Infer => Some(self.span),
            TypeExprKind::Refused { .. } => None,
            TypeExprKind::Named { args, .. } | TypeExprKind::Tuple(args) => args.iter().find_map(TypeExpr::infer_span),
            TypeExprKind::Fun { params, ret } => {
                params.iter().find_map(TypeExpr::infer_span).or_else(|| ret.infer_span())
            }
        }
    }
}

/// A loop's label, or the one an exit names: `'a`, the quote included in both the name and the span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub span: Span,
}

/// The label a `break` or `continue` names, and where the parser found that it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExitLabel {
    pub label: Label,
    pub target: ExitTarget,
}

/// What a labelled exit leaves or steps, worked out once by the parser so that no later walk looks a label up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitTarget {
    /// The nearest enclosing loop of the name. `crossed` counts the loop bodies the exit leaves on the way:
    /// 0 for the loop a bare exit would take. `takes_value` is true for a `loop`, whose `break` may carry one.
    Loop { crossed: u32, takes_value: bool },
    /// No loop around the exit has the name.
    Unknown,
    /// The loop of the name is outside the closure or `fn` the exit stands in.
    OutsideBody,
    /// The exit stands in the condition of the `while` of the name.
    OwnCondition,
}

/// How many loop bodies an exit with this label leaves before the one it is for: 0 for a bare exit, and
/// `None` for a label that names no loop the exit can reach, which `exits::check` refuses.
#[must_use]
pub fn crossed(label: Option<&ExitLabel>) -> Option<u32> {
    match label.map(|l| l.target) {
        None => Some(0),
        Some(ExitTarget::Loop { crossed, .. }) => Some(crossed),
        Some(ExitTarget::Unknown | ExitTarget::OutsideBody | ExitTarget::OwnCondition) => None,
    }
}

/// One declared type parameter, `T` in `fn f<T>`: a rigid type variable inside its declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeParam {
    pub name: String,
    pub span: Span,
}

/// One variant of an `enum` declaration: its name and the types of its fields, in order. A variant with no
/// fields has none and is written without parentheses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    /// The span of the NAME.
    pub span: Span,
    pub fields: Vec<TypeExpr>,
}

/// The message a fault carries: a string literal's characters as one `String`, and the literal's
/// span, quotes included. A literal rather than an expression, so a fault costs no steps or heap to
/// say what went wrong.
///
/// Holds no `Expr` or `Block`, so it stays outside the iterative `Drop` worklist below, as `Param` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        value: Expr,
        /// The span of the NAME, not of the statement. `span` above covers the whole statement.
        name_span: Span,
        span: Span,
        /// The written type, `let x: T = e;`, or `None`.
        ty: Option<TypeExpr>,
    },
    Fn {
        name: String,
        params: Vec<Param>,
        body: Block,
        /// The span of the NAME, not of the statement. `span` above covers the whole statement.
        name_span: Span,
        span: Span,
        /// The declared type parameters, `<T, U>`; empty without `<`.
        type_params: Vec<TypeParam>,
        /// The written result type, `-> R`, or `None`.
        ret: Option<TypeExpr>,
        /// True when this `fn` opens a new run even after another `fn`: an ML `let rec` head. False
        /// for an ML `and` and for rxC and redextape functions, whose runs end at a non-`fn`.
        starts_run: bool,
    },
    Assign {
        target: String,
        /// The fields stored into, outermost first: empty for `x = e`, `[y]` for `x.y = e`.
        path: Vec<Param>,
        value: Expr,
        /// `None` for `x = e`; `Some(op)` for the compound `x op= e`, which stores `x op e` with `e`
        /// evaluated first.
        op: Option<BinOp>,
        /// The span of the NAME, not of the statement. `span` above covers the whole statement.
        target_span: Span,
        span: Span,
    },
    While {
        /// The label written before it, `'a:`, where `span` then starts.
        label: Option<Label>,
        cond: Expr,
        body: Block,
        span: Span,
    },
    Expr(Expr),
    /// `let (p, q, ...) = value;` or `let Point { x, .. } = value;`: a tuple or struct pattern matched
    /// against `value`. Nested patterns take parts apart too, as in `let (a, (b, c)) = t;`; a pattern
    /// that can fail to match is a type error. There is no `mut` form and no written type.
    LetPat {
        pattern: Pattern,
        value: Expr,
        span: Span,
    },
    /// `let pattern = value else { … };`: on a match, the pattern's names bind for the rest of the block;
    /// on a miss, `else_blk` runs, which must leave on every path. A statement of its own rather than a
    /// field on `LetPat`, so that a pass which overlooks the `else` does not compile. `else_blk` is read in
    /// the scope before the names.
    LetElse {
        /// Boxed so that the largest `Stmt`, which each nested block holds on the stack as it is read, stays
        /// the size the other kinds need.
        pattern: Box<Pattern>,
        value: Expr,
        else_blk: Block,
        /// The `else` block with both its braces, which `else_blk.span` leaves the first of out.
        else_span: Span,
        /// The `if`s with no `else` that end a block of `else_blk` and whose `;` matters to it: with one after it,
        /// such an `if` gives the block no value, and the `else` block may have none. No other `;` after such an `if`
        /// is in the tree, since nothing else depends on one. `never::deciding_ifs` picks them.
        ended_ifs: Vec<Span>,
        span: Span,
    },
    /// A statement the parser could not read, spanning the source it skipped past.
    ///
    /// In redextape, produced by `parser::parse_for_nav` and the test-only `parser::parse_recovering`, its two entry
    /// points that answer a partial tree. `parse_full` answers `None` for any input that produced one, so
    /// no consumer reached through `parse`/`parse_full`/`format` can meet it — which is why every
    /// arm answering it below is written as an answer and not an assertion.
    Error {
        span: Span,
    },
    /// An exclusive or inclusive range head counts directly, even in parentheses. The loop does
    /// not build the list that a range expression would.
    For {
        /// The label written before it, `'a:`, where `span` then starts.
        label: Option<Label>,
        var: Param,
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
        body: Block,
        span: Span,
    },
    /// `for pattern in list { body }`: `pattern` takes each element of `list`, evaluated once, in
    /// order. The pattern is irrefutable: a name, `_`, or a tuple or struct pattern. `desugar` lowers
    /// it to a `while` over a hidden rest-of-list.
    ForEach {
        /// The label written before it, `'a:`, where `span` then starts.
        label: Option<Label>,
        pattern: Pattern,
        list: Box<Expr>,
        body: Block,
        span: Span,
    },
    /// `assert(cond);` or `assert(cond, "message");`: stop the program with `message` (or `assertion
    /// failed`) unless `cond` holds. A statement, because its desugar makes the rest of the block the
    /// branch that runs when `cond` holds.
    Assert {
        cond: Expr,
        message: Option<Message>,
        span: Span,
    },
    /// `enum Name<P, ...> { V, W(T, ...) }`: a sum type, generic in its parameters and free to name itself in its
    /// fields. A declaration of the program's top level, visible to the whole program; a front end spelling a sum
    /// type another way (ML's `type t = A | B of int`, C's tagged union) builds the same node.
    SumType {
        name: String,
        /// The span of the NAME, not of the statement. `span` above covers the whole declaration.
        name_span: Span,
        type_params: Vec<TypeParam>,
        variants: Vec<Variant>,
        span: Span,
    },
    /// `struct P<T> { x: Nat, y: T }`: a record type, its fields in declaration order, each a `Param`
    /// whose type is always written. Allowed only at the top level of a program.
    RecordType {
        name: String,
        /// The span of the NAME, not of the statement. `span` above covers the whole statement.
        name_span: Span,
        type_params: Vec<TypeParam>,
        fields: Vec<Param>,
        span: Span,
    },
    /// An rxC `for (init; cond; step) body`, or with `body_first` a `do body while (cond);`, which has
    /// neither `init` nor `step`. `init` scopes over the loop alone; an absent `cond` holds. `step` runs
    /// after each turn that the body finishes or continues, and not after a `break` or `return`; the
    /// body's own names reach neither it nor `cond`. With `body_first` the body runs once before `cond`
    /// is first tested, and after it `cond` is tested where a `for` would step.
    StepLoop {
        /// The declarations or the one statement before the first `;`, in order; empty when none.
        init: Vec<Stmt>,
        cond: Option<Expr>,
        step: Option<Box<Stmt>>,
        body: Block,
        span: Span,
        body_first: bool,
    },
    /// An rxC `enum tag { A, B = 5, C };`: named integer constants, and with a tag, a type name that
    /// stands for `Int`. A compile-time declaration of the top level: each use is its value, so the
    /// declaration itself lowers to nothing.
    IntConsts {
        /// The tag and its span, or `None` for an anonymous group.
        name: Option<(String, Span)>,
        items: Vec<IntConstItem>,
        span: Span,
    },
    /// A type alias: redextape's `type name = target;`, rxC's `typedef target name;` and rxML's
    /// `type name = target`. `name` stands for `target` wherever a type is written. A compile-time
    /// declaration of the top level, which lowers to nothing.
    TypeAlias {
        name: String,
        name_span: Span,
        target: TypeExpr,
        span: Span,
    },
}

/// One enumerator of a `Stmt::IntConsts`: its name and the value the declaration gives it, written or
/// counted on from the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntConstItem {
    pub name: String,
    pub name_span: Span,
    pub value: i64,
    /// The name through its written `= n`, if any.
    pub span: Span,
}

/// The target type of an explicit rxC integer cast: `(int)e` or `(nat)e`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTarget {
    Int,
    Nat,
}

/// One field of a record literal, `x: e`, or the shorthand `x`, which reads the variable `x`: `value`
/// is then that `Expr::Var`, with the name's own span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInit {
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
    pub shorthand: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Nat {
        value: u64,
        span: Span,
    },
    Bool {
        value: bool,
        span: Span,
    },
    Var {
        name: String,
        span: Span,
    },
    List {
        items: Vec<Expr>,
        span: Span,
    },
    /// `head :: tail`: the list `tail` with `head` in front. Only the rxML front-end writes it.
    Cons {
        head: Box<Expr>,
        tail: Box<Expr>,
        span: Span,
    },
    /// `(e1, e2, ...)` — a tuple of two or more parts. `(e)` is grouping and never makes one.
    Tuple {
        items: Vec<Expr>,
        span: Span,
    },
    /// `recv.k` — part `k` of a tuple, counted from 0. `index_span` covers the digits only.
    Project {
        recv: Box<Expr>,
        index: u64,
        index_span: Span,
        span: Span,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    If {
        cond: Box<Expr>,
        then_blk: Block,
        /// `None` when the source wrote no `else`: the `if` is then a statement with no value.
        else_blk: Option<Block>,
        /// True when the source wrote `else if`. `else_blk` then holds nothing but the nested `if`,
        /// as its tail, with that `if`'s span. A flag rather than a span comparison, because the
        /// printer must tell `else if` from `else { if … }` and nothing would enforce the spans.
        /// False when `else_blk` is `None`.
        else_if: bool,
        span: Span,
    },
    Block {
        block: Box<Block>,
        span: Span,
    },
    Lambda {
        params: Vec<Param>,
        body: Box<Expr>,
        span: Span,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
    },
    Method {
        recv: Box<Expr>,
        name: String,
        args: Vec<Expr>,
        /// The span of the NAME, not of the call. `span` above covers the whole method call.
        name_span: Span,
        span: Span,
    },
    /// A character literal, `'a'`: one Unicode scalar value.
    Char {
        value: char,
        span: Span,
    },
    /// A string literal, `"hi"`: each character with the span of the source that spells it (one byte
    /// for `h`, the whole `\u{e9}` for an escape), which is what desugaring gives each its own node.
    Str {
        chars: Vec<(char, Span)>,
        span: Span,
    },
    /// An expression the parser could not read, spanning the source it consumed trying.
    ///
    /// Its existence is what lets `let x = $$$;` still bind `x`: the `value` field needs something
    /// to hold. See `Stmt::Error` for why the arms answering it never assert.
    Error {
        span: Span,
    },
    /// `!operand`. A node of its own rather than a `Binary`: it has one operand and its own binding
    /// power, between the infix operators and the postfix calls.
    Not {
        operand: Box<Expr>,
        span: Span,
    },
    /// `-operand`: unary negation of a signed integer or an integer literal.
    Neg {
        operand: Box<Expr>,
        span: Span,
    },
    /// `(int)operand` or `(nat)operand`: an explicit rxC integer conversion.
    Cast {
        target: CastTarget,
        operand: Box<Expr>,
        span: Span,
    },
    /// rxML's `(operand : ty)`: `operand` as a value of type `ty`, whose `_`s inference fills in. `span`
    /// covers the parentheses. It changes no value and lowers to its operand alone, so a pass that asks
    /// what an expression is made of reads through it (`unannotated`).
    Annotated {
        operand: Box<Expr>,
        ty: TypeExpr,
        span: Span,
    },
    /// `break`, or `break value` inside a `loop`: leaves the innermost loop of the same fn or closure
    /// body, or the one `label` names. A `loop` evaluates to the value its `break` carries, `Unit` for a
    /// bare one.
    Break {
        label: Option<ExitLabel>,
        value: Option<Box<Expr>>,
        span: Span,
    },
    /// `loop { body }`: repeats `body` until a `break` or `return` leaves it. Its value is the value
    /// of the `break` that leaves it; with no `break` it never ends normally and fits any type.
    Loop {
        /// The label written before it, `'a:`, where `span` then starts.
        label: Option<Label>,
        body: Box<Block>,
        span: Span,
    },
    /// `continue`: ends this turn of the innermost loop, or of the one `label` names; a `for` still steps
    /// its counter.
    Continue {
        label: Option<ExitLabel>,
        span: Span,
    },
    /// `return value`, or a bare `return` that gives `Unit`: leaves the innermost fn or closure.
    Return {
        value: Option<Box<Expr>>,
        span: Span,
    },
    /// A value taken apart by the first arm whose pattern matches it and whose guard, if any, holds.
    /// One or more arms; that they cover every value is checked in typeck. `form` says how it was
    /// written: an `if let` and the inside of a `while let` are matches too.
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        form: MatchForm,
        span: Span,
    },
    /// The numbers between `start` and `end`, including `end` only when `inclusive`.
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
        span: Span,
    },
    /// `panic("message")`: stop the program with `message`. It produces no value, so it fits any
    /// type, as a branch of an `if` whose other branch is a list or a number.
    Fail {
        message: Message,
        span: Span,
    },
    /// `Type::Variant`, a path naming one variant of a declared type: its constructor, called like a function
    /// when the variant has fields and a value itself when it has none.
    Qualified {
        ty: String,
        ty_span: Span,
        variant: String,
        variant_span: Span,
        span: Span,
    },
    /// `P { x: 1, y }` or `P { x: 2, ..base }`: a value of the record type `name`, with its fields as
    /// written, in source order, and the record the unwritten ones are taken from, if any.
    RecordLit {
        name: String,
        name_span: Span,
        fields: Vec<FieldInit>,
        base: Option<Box<Expr>>,
        /// The type as written when it is not `name` itself, as rxC's `(s_t){ … }` through a typedef
        /// of `struct s`: a mention of that typedef, which `name` holds at no width.
        written: Option<TypeExpr>,
        span: Span,
    },
    /// `recv.name`: a field of a record. `name_span` covers the name only.
    Field {
        recv: Box<Expr>,
        name: String,
        name_span: Span,
        span: Span,
    },
    /// A use of a declared integer constant, an rxC enumerator: its name as written and its value.
    IntConst {
        name: String,
        value: i64,
        span: Span,
    },
}

/// How a `Match` was written. An `if let` or `while let` has exactly two arms: the written pattern with
/// its block, then a `_` the parser made, which no source spells and which never warns as unreachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchForm {
    /// `match e { … }`.
    Match,
    /// C's `switch`, whose section exit proof follows literal conditions.
    Switch,
    /// `if let p = e { A }` and what follows it. The second arm's body is the `else` block, the next
    /// `if` or `if let` of an `else if` chain, or, when the chain ends here, an empty block at `if`.
    IfLet(IfLetElse),
    /// The match a `while let p = e { b }` loops on: `while true { match e { p => { b }, _ => break } }`,
    /// the `true` and the `break` at `while`.
    WhileLet,
    /// `e?`, with the span of its `?`: `match e { Option::Some($v) => $v, Option::None => return
    /// Option::None }`. `$v` and its read take the whole `e?`'s span, whose type they share, and the
    /// `None` arm the `?`'s. No source writes the arms, so a pass that names, prints or reports what is
    /// written reads the operand alone.
    Question(Span),
}

/// What follows an `if let`'s block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfLetElse {
    /// Nothing: the chain is open, so it has no value.
    None,
    /// `else { B }`.
    Block,
    /// `else if …` or `else if let …`, the next link of the chain.
    If,
}

/// One arm of a `Match`: a pattern, an optional `Bool` guard that sees the pattern's names, and the
/// body those names scope over. `span` runs from the pattern to the end of the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

/// A pattern: what a `Match` arm or a `LetPat` tests a value against, and the names it binds.
///
/// Holds no `Expr`, so it stays outside the iterative `Drop` worklist: its nesting is bounded by the
/// parser's `MAX_PARSE_DEPTH`, which every nested pattern counts against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternKind {
    /// Matches anything and binds nothing.
    Wildcard,
    /// Matches anything and binds it to this name, whatever the name is, a builtin's included.
    Binding(String),
    Nat(u64),
    Int(i64),
    Bool(bool),
    Char(char),
    /// A string literal, each character with the span that spells it, as `Expr::Str` holds one.
    Str(Vec<(char, Span)>),
    /// Two or more parts, matched part by part against a tuple of that many.
    Tuple(Vec<Pattern>),
    /// `items` matched against a list's first elements. Without a `tail` the list has exactly that
    /// many; with one it has at least that many and the rest matches `tail`.
    List {
        items: Vec<Pattern>,
        tail: Option<ListRest>,
    },
    /// Two or more alternatives; the value matches when any one does. Every alternative binds the
    /// same names at the same types.
    Or(Vec<Pattern>),
    /// `Name { x, y: p, .. }`: the value is a record of the struct type `name`, and each written field
    /// matches its pattern, in any order. `rest` is the span of a final `..`, which leaves the fields not
    /// written unmatched; without it every field is written. rxML's `{ x; y = p; _ }` always has one, at no
    /// width where no `_` is written. `Empty {}` names a struct with none.
    Record {
        name: String,
        name_span: Span,
        fields: Vec<FieldPat>,
        rest: Option<Span>,
    },
    /// `Type::Variant`, or `Type::Variant(p, …)` with a pattern per field: the value is that variant, and
    /// its fields match the patterns. Each component of the path keeps its own span, as an expression
    /// path's does. `fields` is `None` when no parentheses follow the path.
    Variant {
        ty: String,
        ty_span: Span,
        variant: String,
        variant_span: Span,
        fields: Option<Vec<Pattern>>,
    },
    /// A declared integer constant, an rxC `case` label naming an enumerator: matches its value.
    IntConst {
        name: String,
        value: i64,
    },
    /// `a..=b`, or `a..b`, which stops short of `b`: the value is a number, or a character by its code
    /// point, between the two. The parser refuses ends that are not two numbers or two characters.
    Range {
        start: RangeEnd,
        end: RangeEnd,
        inclusive: bool,
    },
    /// redextape's `x @ p` or rxML's `p as x`: the value matches `pattern`, and `name` binds the whole of
    /// it. The spans tell which was written: see `Pattern::name_comes_first`.
    As {
        pattern: Box<Pattern>,
        name: String,
        name_span: Span,
    },
}

/// One end of a range pattern, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeEnd {
    pub value: RangeValue,
    pub span: Span,
}

/// The literal an end of a range pattern is. `Int` is one written with a `-`, as `PatternKind::Int` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeValue {
    Nat(u64),
    Int(i64),
    Char(char),
}

impl RangeEnd {
    /// Where the end stands among all numbers, or a character's among all code points.
    #[must_use]
    pub fn position(self) -> i128 {
        match self.value {
            RangeValue::Nat(n) => i128::from(n),
            RangeValue::Int(n) => i128::from(n),
            RangeValue::Char(c) => i128::from(u32::from(c)),
        }
    }
}

/// One field of a struct pattern, `x: p`, or the shorthand `x`, which binds the field to the name `x`:
/// `pattern` is then that `PatternKind::Binding`, with the name's own span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldPat {
    pub name: String,
    pub name_span: Span,
    pub pattern: Pattern,
    pub shorthand: bool,
}

/// What follows the items of a list pattern that does not stop at them: `..`, or `name @ ..`, which
/// binds the rest of the list. `span` covers the whole of it, the name and `@` included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRest {
    pub binding: Option<RestBinding>,
    pub span: Span,
}

/// A rest name has no type annotation. Keeping parameter types out also bounds the stack space
/// occupied by each `Pattern` during parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestBinding {
    pub name: String,
    pub span: Span,
}

impl Pattern {
    /// Each name the pattern binds, with the span of the name, in source order. A name every
    /// alternative of an or-pattern binds is listed once per alternative.
    ///
    /// Recursive: a pattern's nesting is bounded by `MAX_PARSE_DEPTH`.
    #[must_use]
    pub fn bindings(&self) -> Vec<(&str, Span)> {
        let mut out = Vec::new();
        self.collect_bindings(&mut out);
        out
    }

    /// Whether a `PatternKind::As` over `pattern` was written `name @ pattern`, not `pattern as name`:
    /// whatever lists or binds a pattern's names in source order asks this.
    pub(crate) fn name_comes_first(name_span: Span, pattern: &Pattern) -> bool {
        name_span.start < pattern.span.start
    }

    /// The pattern under every `name @` written before it.
    pub(crate) fn under_ats(&self) -> &Pattern {
        let mut p = self;
        while let PatternKind::As { pattern, name_span, .. } = &p.kind
            && Self::name_comes_first(*name_span, pattern)
        {
            p = pattern;
        }
        p
    }

    fn collect_bindings<'a>(&'a self, out: &mut Vec<(&'a str, Span)>) {
        match &self.kind {
            PatternKind::Binding(name) => out.push((name.as_str(), self.span)),
            PatternKind::Tuple(parts) | PatternKind::Or(parts) | PatternKind::Variant { fields: Some(parts), .. } => {
                for p in parts {
                    p.collect_bindings(out);
                }
            }
            PatternKind::Record { fields, .. } => {
                for f in fields {
                    f.pattern.collect_bindings(out);
                }
            }
            PatternKind::List { items, tail } => {
                for p in items {
                    p.collect_bindings(out);
                }
                if let Some(RestBinding { name, span }) = tail.as_ref().and_then(|t| t.binding.as_ref()) {
                    out.push((name.as_str(), *span));
                }
            }
            PatternKind::As { pattern, name, name_span } => {
                let first = Self::name_comes_first(*name_span, pattern);
                if first {
                    out.push((name.as_str(), *name_span));
                }
                pattern.collect_bindings(out);
                if !first {
                    out.push((name.as_str(), *name_span));
                }
            }
            PatternKind::Wildcard
            | PatternKind::Nat(_)
            | PatternKind::Int(_)
            | PatternKind::IntConst { .. }
            | PatternKind::Bool(_)
            | PatternKind::Char(_)
            | PatternKind::Str(_)
            | PatternKind::Range { .. }
            | PatternKind::Variant { fields: None, .. } => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Div,
    Mod,
    /// rxML's `^`, which joins two strings: `+` there adds numbers only.
    Concat,
    /// `&&` and `||`: `Binary` like the rest, so a long chain reuses the iterative spine walks.
    And,
    Or,
}

/// A dummy span for the trivial leaves that iterative drop swaps in for moved-out children. These
/// placeholders are only ever dropped, never inspected, so the span value is irrelevant.
const DROP_SPAN: Span = Span { start: 0, end: 0 };

/// Worklist item for the iterative destructor: `Expr`/`Block`/`Stmt` are mutually recursive, so a
/// single-type worklist is insufficient — a deep tree can alternate between them.
enum DropItem {
    E(Expr),
    B(Block),
    S(Stmt),
}

/// Hand-written iterative destructor. The front-ends build left-nested `Binary`/`Call`/`Method` chains
/// up to ~`MAX_TOKENS`/2 deep; the compiler-generated recursive `drop_in_place` would recurse once
/// per level and abort the process (SIGABRT) when such a chain is dropped in `analyze`. We unlink
/// every owned child (`Expr`, `Block`, or `Stmt`) into a heap worklist and drain it iteratively.
///
/// Only `Expr` needs an explicit `Drop`: any deep structure is reached through an owned `Expr`
/// somewhere (a `Program`/`Block` tail, an `Expr::Block`, a statement's value), and once that
/// `Expr`'s drop fires it routes the whole mutually-recursive subtree through the worklist. The
/// default field-drop of a `Block`/`Stmt` reached outside the worklist likewise bottoms out at an
/// `Expr` whose iterative `Drop` takes over.
impl Drop for Expr {
    fn drop(&mut self) {
        let mut work: Vec<DropItem> = Vec::new();
        take_expr_children(self, &mut work);
        drain(work);
    }
}

fn drain(mut work: Vec<DropItem>) {
    while let Some(item) = work.pop() {
        match item {
            DropItem::E(mut e) => take_expr_children(&mut e, &mut work),
            DropItem::B(mut b) => take_block_children(&mut b, &mut work),
            DropItem::S(mut s) => take_stmt_children(&mut s, &mut work),
        }
        // The popped node is now childless, so its re-entrant/default drop here is shallow.
    }
}

fn leaf_expr() -> Expr {
    Expr::Nat { value: 0, span: DROP_SPAN }
}

fn leaf_block() -> Block {
    Block { stmts: Vec::new(), tail: None, span: DROP_SPAN }
}

/// Move every owned `Expr`/`Block` child of `e` into `work`, leaving trivial leaves behind.
fn take_expr_children(e: &mut Expr, work: &mut Vec<DropItem>) {
    match e {
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            work.extend(std::mem::take(items).into_iter().map(DropItem::E));
        }
        Expr::Project { recv, .. } | Expr::Field { recv, .. } => {
            work.push(DropItem::E(*std::mem::replace(recv, Box::new(leaf_expr()))));
        }
        Expr::RecordLit { fields, base, .. } => {
            work.extend(std::mem::take(fields).into_iter().map(|f| DropItem::E(f.value)));
            if let Some(base) = base.take() {
                work.push(DropItem::E(*base));
            }
        }
        Expr::Binary { lhs, rhs, .. } | Expr::Cons { head: lhs, tail: rhs, .. } => {
            work.push(DropItem::E(*std::mem::replace(lhs, Box::new(leaf_expr()))));
            work.push(DropItem::E(*std::mem::replace(rhs, Box::new(leaf_expr()))));
        }
        Expr::If { cond, then_blk, else_blk, .. } => {
            work.push(DropItem::E(*std::mem::replace(cond, Box::new(leaf_expr()))));
            work.push(DropItem::B(std::mem::replace(then_blk, leaf_block())));
            if let Some(else_blk) = else_blk.take() {
                work.push(DropItem::B(else_blk));
            }
        }
        Expr::Block { block, .. } => {
            work.push(DropItem::B(*std::mem::replace(block, Box::new(leaf_block()))));
        }
        Expr::Lambda { body, .. } => {
            work.push(DropItem::E(*std::mem::replace(body, Box::new(leaf_expr()))));
        }
        Expr::Call { callee, args, .. } => {
            work.push(DropItem::E(*std::mem::replace(callee, Box::new(leaf_expr()))));
            work.extend(std::mem::take(args).into_iter().map(DropItem::E));
        }
        Expr::Method { recv, args, .. } => {
            work.push(DropItem::E(*std::mem::replace(recv, Box::new(leaf_expr()))));
            work.extend(std::mem::take(args).into_iter().map(DropItem::E));
        }
        Expr::Not { operand, .. }
        | Expr::Neg { operand, .. }
        | Expr::Cast { operand, .. }
        | Expr::Annotated { operand, .. } => {
            work.push(DropItem::E(*std::mem::replace(operand, Box::new(leaf_expr()))));
        }
        Expr::Return { value, .. } | Expr::Break { value, .. } => {
            if let Some(value) = value.take() {
                work.push(DropItem::E(*value));
            }
        }
        Expr::Loop { body, .. } => {
            work.push(DropItem::B(*std::mem::replace(body, Box::new(leaf_block()))));
        }
        Expr::Match { scrutinee, arms, .. } => {
            work.push(DropItem::E(*std::mem::replace(scrutinee, Box::new(leaf_expr()))));
            for arm in std::mem::take(arms) {
                let MatchArm { guard, body, .. } = arm;
                work.extend(guard.map(DropItem::E));
                work.push(DropItem::E(body));
            }
        }
        Expr::Range { start, end, .. } => {
            work.push(DropItem::E(*std::mem::replace(start, Box::new(leaf_expr()))));
            work.push(DropItem::E(*std::mem::replace(end, Box::new(leaf_expr()))));
        }
        // Childless leaves.
        // A string's characters are values, not expressions.
        Expr::Nat { .. }
        | Expr::Bool { .. }
        | Expr::Var { .. }
        | Expr::Error { .. }
        | Expr::Char { .. }
        | Expr::Str { .. }
        | Expr::Continue { .. }
        | Expr::Fail { .. }
        | Expr::Qualified { .. }
        | Expr::IntConst { .. } => {}
    }
}

/// Move every owned `Stmt`/`Expr` child of `b` into `work`, leaving trivial leaves behind.
fn take_block_children(b: &mut Block, work: &mut Vec<DropItem>) {
    work.extend(std::mem::take(&mut b.stmts).into_iter().map(DropItem::S));
    if let Some(tail) = std::mem::take(&mut b.tail) {
        work.push(DropItem::E(*tail));
    }
}

/// Move every owned `Expr`/`Block` child of `s` into `work`, leaving trivial leaves behind.
fn take_stmt_children(s: &mut Stmt, work: &mut Vec<DropItem>) {
    match s {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::LetPat { value, .. } => {
            work.push(DropItem::E(std::mem::replace(value, leaf_expr())));
        }
        Stmt::LetElse { value, else_blk, .. } => {
            work.push(DropItem::E(std::mem::replace(value, leaf_expr())));
            work.push(DropItem::B(std::mem::replace(else_blk, leaf_block())));
        }
        Stmt::Fn { body, .. } => {
            work.push(DropItem::B(std::mem::replace(body, leaf_block())));
        }
        Stmt::While { cond, body, .. } => {
            work.push(DropItem::E(std::mem::replace(cond, leaf_expr())));
            work.push(DropItem::B(std::mem::replace(body, leaf_block())));
        }
        Stmt::Expr(e) => {
            work.push(DropItem::E(std::mem::replace(e, leaf_expr())));
        }
        // Childless: an error statement holds a span and nothing to unlink, and a declaration's fields are
        // types, which hold no expression.
        Stmt::Error { .. }
        | Stmt::SumType { .. }
        | Stmt::RecordType { .. }
        | Stmt::IntConsts { .. }
        | Stmt::TypeAlias { .. } => {}
        Stmt::For { start, end, body, .. } => {
            work.push(DropItem::E(*std::mem::replace(start, Box::new(leaf_expr()))));
            work.push(DropItem::E(*std::mem::replace(end, Box::new(leaf_expr()))));
            work.push(DropItem::B(std::mem::replace(body, leaf_block())));
        }
        Stmt::ForEach { list, body, .. } => {
            work.push(DropItem::E(*std::mem::replace(list, Box::new(leaf_expr()))));
            work.push(DropItem::B(std::mem::replace(body, leaf_block())));
        }
        Stmt::Assert { cond, .. } => {
            work.push(DropItem::E(std::mem::replace(cond, leaf_expr())));
        }
        Stmt::StepLoop { init, cond, step, body, .. } => {
            work.extend(std::mem::take(init).into_iter().map(DropItem::S));
            work.extend(cond.take().map(DropItem::E));
            work.extend(step.take().map(|s| DropItem::S(*s)));
            work.push(DropItem::B(std::mem::replace(body, leaf_block())));
        }
    }
}

impl Expr {
    /// True for an `if` whose chain ends without an `else`: `if a { .. }` or `if a { .. } else if b
    /// { .. }`, with any link an `if let`. Such an `if` is a statement: it has no value and takes no
    /// operator, call or method.
    ///
    /// A loop over the `else if` links, not recursion: a chain is as long as the parser allows.
    #[must_use]
    pub fn is_open_if(&self) -> bool {
        let mut e = self;
        loop {
            match e {
                Expr::If { else_blk: None, .. } | Expr::Match { form: MatchForm::IfLet(IfLetElse::None), .. } => {
                    return true;
                }
                Expr::If { else_blk: Some(b), else_if: true, .. } => match b.tail.as_deref() {
                    Some(nested) => e = nested,
                    None => return false,
                },
                Expr::Match { form: MatchForm::IfLet(IfLetElse::If), arms, .. } => match arms.get(1) {
                    Some(fallback) => e = &fallback.body,
                    None => return false,
                },
                _ => return false,
            }
        }
    }

    /// The expression under every annotation written around it: `e` for `((e : t) : u)`.
    #[must_use]
    pub fn unannotated(&self) -> &Expr {
        let mut e = self;
        while let Expr::Annotated { operand, .. } = e {
            e = operand;
        }
        e
    }

    /// True for `e?`: a `Match` in the tree, but a postfix in the source, so it ends at its `?` and not at a
    /// `}` that could end a statement or a `match` arm.
    #[must_use]
    pub fn is_question(&self) -> bool {
        matches!(self, Expr::Match { form: MatchForm::Question(_), .. })
    }

    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            Expr::Nat { span, .. }
            | Expr::Bool { span, .. }
            | Expr::Var { span, .. }
            | Expr::List { span, .. }
            | Expr::Cons { span, .. }
            | Expr::Tuple { span, .. }
            | Expr::Project { span, .. }
            | Expr::Binary { span, .. }
            | Expr::If { span, .. }
            | Expr::Block { span, .. }
            | Expr::Lambda { span, .. }
            | Expr::Call { span, .. }
            | Expr::Method { span, .. }
            | Expr::Error { span, .. }
            | Expr::Not { span, .. }
            | Expr::Neg { span, .. }
            | Expr::Cast { span, .. }
            | Expr::Annotated { span, .. }
            | Expr::Char { span, .. }
            | Expr::Str { span, .. }
            | Expr::Break { span, .. }
            | Expr::Loop { span, .. }
            | Expr::Continue { span, .. }
            | Expr::Return { span, .. }
            | Expr::Match { span, .. }
            | Expr::Range { span, .. }
            | Expr::Fail { span, .. }
            | Expr::Qualified { span, .. }
            | Expr::RecordLit { span, .. }
            | Expr::Field { span, .. }
            | Expr::IntConst { span, .. } => *span,
        }
    }
}

impl Stmt {
    /// The statement's own span. `Let` and `Assign` include their terminating `;` where they have one;
    /// `Fn`, `While`, `For` and `ForEach` end at their body's closing brace; `Stmt::Expr`
    /// carries no span of its own and reports its expression's, which stops short of the `;`. `Assert` includes its `;`.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            Stmt::Let { span, .. }
            | Stmt::LetPat { span, .. }
            | Stmt::LetElse { span, .. }
            | Stmt::Fn { span, .. }
            | Stmt::Assign { span, .. }
            | Stmt::While { span, .. }
            | Stmt::Error { span, .. }
            | Stmt::For { span, .. }
            | Stmt::ForEach { span, .. }
            | Stmt::Assert { span, .. }
            | Stmt::SumType { span, .. }
            | Stmt::RecordType { span, .. }
            | Stmt::IntConsts { span, .. }
            | Stmt::TypeAlias { span, .. }
            | Stmt::StepLoop { span, .. } => *span,
            Stmt::Expr(e) => e.span(),
        }
    }
}

/// The maximal run of consecutive `Stmt::Fn` containing `i`, where a `starts_run` `fn` opens a new one.
///
/// A run is the unit `typeck::infer_fn_run` pre-binds: every name in it is bound before any body
/// is checked, so a member may forward-reference or mutually recurse with any other member, and
/// any non-`fn` statement ends it. Five passes need that boundary — `typeck`, `lints`, `binder`
/// and `desugar` twice.
///
/// **Scans both ways, and the backward half is not dead weight.** `desugar`'s statement lowering
/// walks right-to-left and so meets a run's END first; it asks at the run's last statement. The
/// other four walk left-to-right and ask at the first, where the backward scan stops on its first
/// test. Answering the same range from any index inside a run is what lets one function serve
/// both directions.
///
/// # Panics
///
/// Panics when `stmts[i]` is not a `Stmt::Fn`. That is a caller bug — every call site is already
/// inside a `matches!(.., Stmt::Fn { .. })` arm — and not a reaction to source text, so it does
/// not breach the no-panics-on-user-input rule. The alternative, an empty range, would stall
/// every forward caller's `i = run.end` in an infinite loop.
#[must_use]
pub(crate) fn fn_run_at(stmts: &[Stmt], i: usize) -> std::ops::Range<usize> {
    assert!(matches!(stmts.get(i), Some(Stmt::Fn { .. })), "fn_run_at asked at a statement that is not a `fn`");
    let mut start = i;
    while start > 0
        && !matches!(stmts[start], Stmt::Fn { starts_run: true, .. })
        && matches!(stmts.get(start - 1), Some(Stmt::Fn { .. }))
    {
        start -= 1;
    }
    let mut end = i + 1;
    while matches!(stmts.get(end), Some(Stmt::Fn { starts_run: false, .. })) {
        end += 1;
    }
    start..end
}

#[cfg(test)]
mod tests {
    #[test]
    fn stmt_span_covers_each_variant() {
        use crate::parser::parse;
        let src =
            "let x = 1; fn f(a) { a } x = 2; while x > 0 { x = 0; } x; for i in 0..n + 1 { i; } for y in [x] { y; } 0";
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "{diags:?}");
        let stmts = &program.expect("parses").block.stmts;
        for s in stmts {
            let sp = s.span();
            assert!(sp.start < sp.end, "empty span for {s:?}");
            assert!(sp.end <= src.len());
        }
        // Each variant's boundary is pinned individually, not just bounds-checked, because the
        // asymmetry `Stmt::span`'s doc comment describes (`Let`/`Assign` swallow their `;`,
        // `Fn`/`While` stop at the body's `}`, a bare `Expr` stops short of its `;`) is consumed by
        // later blank-line logic that measures gaps from these exact ends. "Tidying" any one of
        // these assertions to match its neighbours would silently change formatted output.
        let text = |s: &super::Stmt| &src[s.span().start..s.span().end];
        assert_eq!(text(&stmts[0]), "let x = 1;");
        assert_eq!(text(&stmts[1]), "fn f(a) { a }");
        assert_eq!(text(&stmts[2]), "x = 2;");
        assert_eq!(text(&stmts[3]), "while x > 0 { x = 0; }");
        assert_eq!(text(&stmts[4]), "x");
        // A `for` runs from its keyword to its body's `}`, as `while` does: not to its end
        // expression, which `n + 1` shows is the whole sum and not just `n`.
        assert_eq!(text(&stmts[5]), "for i in 0..n + 1 { i; }");
        let super::Stmt::For { end, .. } = &stmts[5] else { panic!("a `for`: {:?}", stmts[5]) };
        assert_eq!(&src[end.span().start..end.span().end], "n + 1");
        // A list loop is a loop like the others: from its keyword to its body's `}`.
        assert_eq!(text(&stmts[6]), "for y in [x] { y; }");
        assert!(matches!(stmts[6], super::Stmt::ForEach { .. }), "a list loop: {:?}", stmts[6]);
    }

    /// Every index inside one run answers that run, not just its first.
    ///
    /// The four forward callers only ever ask at a run's first statement, so a scan that looked
    /// forward alone would satisfy all of them and still be wrong for `desugar`'s statement
    /// lowering, which walks right-to-left and meets a run's END first. This is the property that
    /// separates the two.
    #[test]
    fn fn_run_at_answers_the_same_range_from_every_index_in_the_run() {
        use crate::ast::{Stmt, fn_run_at};
        use crate::parser::parse_recovering;

        for n in 1..=4usize {
            let mut src = String::from("let before = 0;");
            for k in 0..n {
                src.push_str(&format!(" fn f{k}(a) {{ a }}"));
            }
            src.push_str(" let after = 1; after");
            let (parsed, _diags) = parse_recovering(&src);
            let stmts = &parsed.program.block.stmts;
            // This parses to [Let, Fn * n, Let] with `after` as the tail, so the run is
            // bracketed by a non-`fn` on both sides rather than by the block's ends.
            let first = stmts.iter().position(|s| matches!(s, Stmt::Fn { .. })).expect("a run");
            assert_eq!(first, 1, "n={n}");
            let expected = first..first + n;
            for i in expected.clone() {
                assert_eq!(fn_run_at(stmts, i), expected, "n={n}, asked at {i}");
            }
        }
    }

    /// A `fn` marked `starts_run` opens a fresh run with no statement between: `[Fn, Fn{starts_run},
    /// Fn]` is the runs 0..1 and 1..3 from every index. The backward scan stops at the marked `fn`
    /// and the forward scan stops before it, so each half is pinned by an index on its own side.
    #[test]
    fn a_fn_that_starts_a_run_splits_two_adjacent_runs() {
        use crate::ast::{Stmt, fn_run_at};
        use crate::parser::parse_recovering;

        let (mut parsed, _diags) = parse_recovering("fn a(n) { n } fn b(n) { n } fn c(n) { n } 0");
        let stmts = &mut parsed.program.block.stmts;
        let Stmt::Fn { starts_run, .. } = &mut stmts[1] else { panic!("a `fn`: {:?}", stmts[1]) };
        *starts_run = true;
        assert_eq!(fn_run_at(stmts, 0), 0..1);
        assert_eq!(fn_run_at(stmts, 1), 1..3);
        assert_eq!(fn_run_at(stmts, 2), 1..3);
    }

    /// A non-`fn` statement ends a run, and a `fn` after it starts a fresh one — the rule
    /// `typeck::infer_fn_run` enforces, asserted on the boundary rather than on a single run.
    #[test]
    fn a_non_fn_statement_separates_two_runs() {
        use crate::ast::fn_run_at;
        use crate::parser::parse_recovering;

        // The parse is [Fn, Let, Fn] with `0` as the tail.
        let (parsed, _diags) = parse_recovering("fn a(n) { n } let x = 0; fn b(n) { n } 0");
        let stmts = &parsed.program.block.stmts;
        assert_eq!(fn_run_at(stmts, 0), 0..1);
        assert_eq!(fn_run_at(stmts, 2), 2..3);
    }

    #[test]
    fn drop_deep_neg_does_not_overflow() {
        let s = crate::span::Span::new(0, 1);
        let worker = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                let mut e = super::Expr::Nat { value: 1, span: s };
                for _ in 0..50_000 {
                    e = super::Expr::Neg { operand: Box::new(e), span: s };
                }
                drop(e);
            })
            .expect("spawn");
        worker.join().expect("iterative drop handles deep Neg");
    }

    /// Each block the parser is inside holds a few `Stmt`s on the stack, so one large kind of statement costs every
    /// nested program.
    #[test]
    fn a_statement_is_no_larger_than_two_expressions() {
        let (stmt, expr) = (std::mem::size_of::<super::Stmt>(), std::mem::size_of::<super::Expr>());
        assert!(stmt <= 2 * expr, "{stmt} {expr}");
    }

    #[test]
    fn drop_deep_else_blocks_does_not_overflow() {
        let s = crate::span::Span::new(0, 1);
        let worker = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                let mut b = super::Block { stmts: Vec::new(), tail: None, span: s };
                for _ in 0..50_000 {
                    let miss = super::Stmt::LetElse {
                        pattern: Box::new(super::Pattern { kind: super::PatternKind::Nat(1), span: s }),
                        value: super::Expr::Nat { value: 1, span: s },
                        else_blk: b,
                        else_span: s,
                        ended_ifs: Vec::new(),
                        span: s,
                    };
                    b = super::Block { stmts: vec![miss], tail: None, span: s };
                }
                drop(super::Expr::Block { block: Box::new(b), span: s });
            })
            .expect("spawn");
        worker.join().expect("iterative drop handles deep `else` blocks");
    }
}
