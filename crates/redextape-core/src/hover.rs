//! What hover says, for each text form that has anything to say.
//!
//! **THE WORDS LIVE HERE, NOT IN THE SERVER.** `redextape-lsp` renders what this module returns and
//! decides nothing about it. The reason is the drift test: the rxm table `tm/rxm_syntax.rs` carries
//! is held to `MNEMONICS`, which carries no visibility modifier at all inside `tm::rxm_syntax` —
//! private even to the rest of `tm`, so a table living in `redextape-lsp` could only be held to it by
//! widening that constant across a crate boundary — a weaker claim than
//! `table_agrees_with_the_printer`, the sibling it copies. That table and its drift tests are
//! `rxm_syntax.rs`'s own; this module only calls `instr_at`. Core already owns user-facing English;
//! every `Diagnostic` message is core's.
//!
//! **`None` IS THE ORDINARY ANSWER.** A cursor on whitespace, on a keyword, or in `.rxlambda` has
//! nothing to say about it, and LSP spells that `null`. Nothing here is an error path.

use crate::ast::{
    Block, Expr, MatchForm, Param, Pattern, PatternKind, Program, RangeValue, Stmt, TypeExpr, TypeExprKind, TypeParam,
};
use crate::language::{Language, ParseFor};
use crate::nav::NameIndex;
use crate::span::Span;
use crate::tm::file::Form;
use crate::tm::symbolic::SymbolicRuleFacts;
use crate::tm::{Move, RuleFacts};
use crate::ty::Ty;
use crate::typeck::NodeTypes;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// One hover answer, carrying no markup.
///
/// Markup is the server's business: the same answer renders as plaintext or as markdown depending
/// on what the client advertised, and authoring it twice would be two copies of one sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverAnswer {
    /// The first line — a signature, a mnemonic, a literal's type.
    pub title: String,
    /// Everything under the title, one entry per line.
    pub lines: Vec<String>,
    /// What the answer is about, for `Hover.range`. Byte offsets, as every span in this crate is.
    pub span: Span,
}

/// What the cursor landed on, when it landed on a literal.
#[derive(Clone, Copy)]
enum Lit {
    Nat(u64),
    Int(i64),
    Bool(bool),
    Char(char),
    /// A string literal, by its length in characters.
    Str(usize),
}

/// Everything one walk of the tree answers.
///
/// **ONE WALK, TWO ANSWERS, BECAUSE TWO WALKS DRIFT.** The literal row and the arity row both need
/// the AST and both need every block reached; written separately, one of them ends up missing a
/// construct the other visits, and the symptom is a row that silently never answers inside a
/// `while` body.
#[derive(Default)]
pub(crate) struct Walked {
    literal: Option<(Span, Lit)>,
    /// Every `fn` declaration, as the span of its NAME, its head as written (`fn id<T>(x: T) -> T`)
    /// and its parameter count. The span is the key because it is exactly what `NameIndex` stores for
    /// the same declaration, which is what lets a hover on a CALL resolve to its definition and read
    /// that definition's head and arity.
    fns: HashMap<Span, (String, usize)>,
    /// Every `enum`'s name and every variant's, each keyed by the span `NameIndex` stores for it, with
    /// the title and lines hover answers for it.
    sums: Rows,
    /// The span of every method call's NAME, beside the whole call's: a library method is reached only
    /// as one, so a name spelled like one elsewhere is not one, and typeck records the receiver's type,
    /// which picks among methods several types share (`len`), at the call's span.
    methods: Vec<(Span, Span)>,
    /// Every `struct` declaration, by the span of its NAME as `fns` is keyed: its head as written
    /// (`struct P<T>`) and each field's line (`x: Nat`).
    records: Rows,
    /// Every declared field, by the span of its name, with its line as written and any lines under it.
    fields: Rows,
    /// Each rxC `enum` tag, which a C type names as `enum kind` rather than `struct kind`.
    enums: HashSet<String>,
    /// The span of every type name a written type spells, and of every path's type: where a library
    /// type's name is a mention of it, unlike a value spelled the same.
    type_names: Vec<Span>,
    /// Every path's variant, by the span of its name, beside the type the path writes: a library
    /// variant is reached only through one, so a bare name spelled like it is not it.
    paths: Vec<(Span, String)>,
    /// The span of the name of each `let` or parameter that holds a function of a parameter, as `fns` is keyed:
    /// its value is a closure, or its written type says so. Such a name has no head to show, but a method call
    /// reaches it, so completion offers it after a `.`.
    closures: HashSet<Span>,
    /// The type written for the first parameter of a function, by the span of the name that holds it: a `fn`, or
    /// one of `closures`.
    first_types: HashMap<Span, TypeExpr>,
    /// Every name a `fn` declares as a type parameter.
    type_params: HashSet<String>,
}

/// A title and lines by the span of the name they are of. The first of two at one span stands (`add`).
type Rows = HashMap<Span, (String, Vec<String>)>;

fn add(rows: &mut Rows, span: Span, title: String, lines: Vec<String>) {
    rows.entry(span).or_insert((title, lines));
}

impl Walked {
    /// The title and lines of the declaration whose name is at `span`, where hover has any: a function's, a
    /// type's, a variant's, an enumerator's or a field's. A parameter and a `let` have none.
    pub(crate) fn declared(&self, span: Span) -> Option<(&str, Vec<String>)> {
        // An `enum` or one of its variants, from the declaration or any path or type that names it. A type
        // shows its head and its fields, a field its own line, each found by its definition's span.
        for rows in [&self.sums, &self.records, &self.fields] {
            if let Some((title, lines)) = rows.get(&span) {
                return Some((title, lines.clone()));
            }
        }
        let (head, arity) = self.fns.get(&span)?;
        Some((head, vec![format!("{arity} parameter{}", if *arity == 1 { "" } else { "s" })]))
    }

    /// Whether the name at `span` declares a function, as hover reads one.
    pub(crate) fn is_fn(&self, span: Span) -> bool {
        self.fns.contains_key(&span)
    }

    /// Whether the name at `span` is a function or closure that takes a parameter.
    pub(crate) fn takes_a_parameter(&self, span: Span) -> bool {
        self.fns.get(&span).is_some_and(|(_, arity)| *arity > 0) || self.closures.contains(&span)
    }

    /// The type written for the first parameter of the function the name at `span` holds.
    pub(crate) fn first_type(&self, span: Span) -> Option<&TypeExpr> {
        self.first_types.get(&span)
    }

    /// Whether some `fn` declares `name` as a type parameter.
    pub(crate) fn is_type_param(&self, name: &str) -> bool {
        self.type_params.contains(name)
    }
}

/// What a `fn`'s or closure's parameters add: their types' names, their patterns' literals, and which of them a
/// written type makes a function.
fn record_params(out: &mut Walked, params: &[Param], offset: usize) {
    for p in params {
        record_type_names(out, p.ty.as_ref());
        record_function_type(out, p.span, p.ty.as_ref());
        if let Some(pattern) = &p.pattern {
            pattern_literal(pattern, offset, out);
        }
    }
}

/// Note the name at `span` as one that holds a function of a parameter, when its written type `ty` is of one.
fn record_function_type(out: &mut Walked, span: Span, ty: Option<&TypeExpr>) {
    if let Some(TypeExprKind::Fun { params, .. }) = ty.map(|t| &t.kind)
        && let Some(first) = params.first()
    {
        out.closures.insert(span);
        out.first_types.insert(span, first.clone());
    }
}

/// Note every type name `ty` spells, each type argument's too. A worklist, as the walk is.
fn record_type_names(out: &mut Walked, ty: Option<&TypeExpr>) {
    let mut work: Vec<&TypeExpr> = ty.into_iter().collect();
    while let Some(t) = work.pop() {
        match &t.kind {
            TypeExprKind::Named { name_span, args, .. } => {
                out.type_names.push(*name_span);
                work.extend(args);
            }
            TypeExprKind::Tuple(parts) => work.extend(parts),
            TypeExprKind::Fun { params, ret } => {
                work.extend(params);
                work.push(ret);
            }
            TypeExprKind::Refused { written, .. } => work.push(written),
            TypeExprKind::Infer => {}
        }
    }
}

/// Note a path's type and variant.
fn record_path(out: &mut Walked, ty: &str, ty_span: Span, variant_span: Span) {
    out.type_names.push(ty_span);
    out.paths.push((variant_span, ty.to_string()));
}

/// Note a `struct` declaration's head and field lines as the formatter writes them, keyed by name spans.
fn record_struct(out: &mut Walked, name: &str, name_span: Span, type_params: &[TypeParam], fields: &[Param]) {
    let mut head = String::new();
    crate::printer::struct_head(&mut head, name, type_params);
    let mut lines = Vec::with_capacity(fields.len());
    for field in fields {
        let mut line = String::new();
        crate::printer::field_line(&mut line, field);
        add(&mut out.fields, field.span, line.clone(), Vec::new());
        lines.push(line);
    }
    add(&mut out.records, name_span, head, lines);
}

/// An rxC `struct` declaration: `struct shape` over a line per member as C declares it, `nat w;`, and
/// each member as `nat w` over the line naming its `struct`. An untagged one a `typedef` names is
/// `typedef struct { … } point`, and its members are `point`'s.
fn record_c_struct(out: &mut Walked, name: &str, name_span: Span, fields: &[Param], untagged: bool) {
    let (head, owner) = if untagged {
        (format!("typedef struct {{ … }} {name}"), name.to_string())
    } else {
        (format!("struct {name}"), format!("struct {name}"))
    };
    let mut lines = Vec::with_capacity(fields.len());
    // A name after the first of `T a, b;` writes no type: it shows the one written before it.
    let mut written = None;
    for field in fields {
        written = field.ty.as_ref().filter(|ty| ty.span.start < ty.span.end).or(written);
        let member = crate::frontend::c::member(&field.name, written, &out.enums);
        add(&mut out.fields, field.span, member.clone(), vec![format!("A member of `{owner}`.")]);
        lines.push(format!("{member};"));
    }
    add(&mut out.records, name_span, head, lines);
}

/// An rxC `enum`: its tag, if it has one, as `enum kind` over a line per enumerator, `SQUARE = 0`,
/// and each enumerator as that line over the one naming its `enum`. An untagged one a `typedef` names
/// is `typedef enum { … } kind_t`, and its enumerators are `kind_t`'s.
fn record_int_consts(
    out: &mut Walked,
    name: Option<&(String, Span)>,
    items: &[crate::ast::IntConstItem],
    untagged: bool,
) {
    let lines: Vec<String> = items.iter().map(|item| format!("{} = {}", item.name, item.value)).collect();
    let owner = match name {
        Some((alias, _)) if untagged => format!("`{alias}`"),
        Some((tag, _)) => format!("`enum {tag}`"),
        None => "an anonymous `enum`".to_string(),
    };
    for (item, line) in items.iter().zip(&lines) {
        add(&mut out.sums, item.name_span, line.clone(), vec![format!("An enumerator of {owner}.")]);
    }
    if let Some((tag, tag_span)) = name {
        let head = if untagged { format!("typedef enum {{ … }} {tag}") } else { format!("enum {tag}") };
        add(&mut out.sums, *tag_span, head, lines);
    }
}

/// An rxC `typedef`: `typedef nat u64`, its target as written, at its name.
fn record_typedef(out: &mut Walked, name: &str, name_span: Span, target: &TypeExpr) {
    let mut head = String::from("typedef ");
    crate::frontend::c::type_expr(&mut head, target, &out.enums);
    head.push(' ');
    head.push_str(name);
    add(&mut out.records, name_span, head, Vec::new());
}

fn record_enum(out: &mut Walked, name: &str, name_span: Span, params: &[TypeParam], variants: &[crate::ast::Variant]) {
    let (head, lines) = crate::printer::sum_head(name, params, variants);
    add(&mut out.sums, name_span, head, lines);
    for v in variants {
        let (sig, built) = crate::printer::variant_signature(name, params, v);
        add(&mut out.sums, v.span, sig, vec![format!("A variant of `{built}`.")]);
    }
}

/// An ML `type`: `type 'a option` over a line per constructor, `| Some of 'a`, and each constructor
/// as its declaration writes it over the line naming its type.
fn record_ml_type(
    out: &mut Walked,
    name: &str,
    name_span: Span,
    params: &[TypeParam],
    variants: &[crate::ast::Variant],
) {
    use crate::frontend::ml::display::{constructor_text, type_head};
    let built = type_head(name, params);
    let mut lines = Vec::with_capacity(variants.len());
    for v in variants {
        let constructor = constructor_text(v, params);
        lines.push(format!("| {constructor}"));
        add(&mut out.sums, v.span, constructor, vec![format!("A constructor of `{built}`.")]);
    }
    add(&mut out.sums, name_span, format!("type {built}"), lines);
}

/// An ML record `type`: `type 'a box` over a line per field, `value : 'a;`, and each field as its
/// declaration writes it over the line naming its type.
fn record_ml_record(out: &mut Walked, name: &str, name_span: Span, params: &[TypeParam], fields: &[Param]) {
    use crate::frontend::ml::display::{field_text, type_head};
    let built = type_head(name, params);
    let mut lines = Vec::with_capacity(fields.len());
    for field in fields {
        let text = field_text(field, params);
        lines.push(format!("{text};"));
        add(&mut out.fields, field.span, text, vec![format!("A field of `{built}`.")]);
    }
    add(&mut out.records, name_span, format!("type {built}"), lines);
}

/// Walk every block and expression for the literal at `offset`, and every `fn` declaration reached
/// along the way.
///
/// **THE ANSWER IS THE UNIQUE LEAF WHOSE SPAN HOLDS `offset`.** Only `Expr::Nat`, `Expr::Bool`,
/// `Expr::Char` and `Expr::Str` ever assign `out.literal` — every other arm exists to reach further into
/// the tree, not to compete for the answer — and two literal spans cannot nest, so there is no outer/inner pair for a
/// "closest wins" rule to arbitrate. What has to be right is reaching that leaf at all: a literal
/// sits inside a call inside a binary inside a `let`, and skipping any one of those constructs on
/// the way down is a hover that silently never answers there.
///
/// **EXHAUSTIVE MATCHES, NO `_` ARM.** A new `Stmt` or `Expr` variant must be a compile error here
/// rather than a construct hover silently never reaches — the same argument `outline_kind` makes for
/// matching `DefKind` exhaustively.
#[allow(clippy::too_many_lines, reason = "the statement and expression walks share one worklist of each kind")]
pub(crate) fn walk(program: &Program, offset: usize) -> Walked {
    // An explicit worklist rather than recursion: `ast.rs` builds trees up to roughly `MAX_TOKENS`/2
    // deep and states that its own `Drop` is iterative for exactly that reason. A recursive walk here
    // would overflow on the documents that module already guards against.
    let mut out = Walked::default();
    if program.language == Language::C {
        out.enums = crate::frontend::c::enum_tags(program);
    }
    let mut blocks: Vec<&Block> = vec![&program.block];
    let mut exprs: Vec<&Expr> = Vec::new();

    while let Some(block) = blocks.pop() {
        for stmt in &block.stmts {
            match stmt {
                // An ML `let f x y = …` is a function as written, so it hovers as one; a redextape `let`
                // is a value whatever it holds, and so is an ML `let f = fun x -> …`.
                Stmt::Let { name, name_span, value, ty, .. } => {
                    record_type_names(&mut out, ty.as_ref());
                    let arity = sugar_arity(Some(value));
                    if program.language == Language::Ml && arity > 0 {
                        out.fns.entry(*name_span).or_insert((format!("let {name}"), arity));
                    }
                    if let Expr::Lambda { params, .. } = value
                        && let Some(first) = params.first()
                    {
                        out.closures.insert(*name_span);
                        out.first_types.extend(first.ty.clone().map(|ty| (*name_span, ty)));
                    }
                    record_function_type(&mut out, *name_span, ty.as_ref());
                    exprs.push(value);
                }
                Stmt::Assign { value, .. } | Stmt::Expr(value) => exprs.push(value),
                Stmt::LetPat { pattern, value, .. } => {
                    exprs.push(value);
                    pattern_literal(pattern, offset, &mut out);
                }
                Stmt::LetElse { pattern, value, else_blk, .. } => {
                    exprs.push(value);
                    pattern_literal(pattern, offset, &mut out);
                    blocks.push(else_blk);
                }
                Stmt::Fn { name_span, body, params, type_params, ret, .. } => {
                    record_params(&mut out, params, offset);
                    out.type_params.extend(type_params.iter().map(|p| p.name.clone()));
                    out.first_types.extend(params.first().and_then(|p| p.ty.clone()).map(|ty| (*name_span, ty)));
                    record_type_names(&mut out, ret.as_ref());
                    let head = fn_head(program.language, stmt, &out.enums);
                    if let Some(head) = head {
                        out.fns.entry(*name_span).or_insert(head);
                    }
                    blocks.push(body);
                }
                // A `while` holds both an expression and a block: a walk that visited neither would
                // leave a literal in a loop condition with no hover.
                // A `while let`'s condition is the parser's `true` at the keyword, which no one wrote.
                Stmt::While { cond, body, .. } => {
                    let while_let = body.stmts.is_empty()
                        && matches!(body.tail.as_deref(), Some(Expr::Match { form: MatchForm::WhileLet, .. }));
                    if !while_let {
                        exprs.push(cond);
                    }
                    blocks.push(body);
                }
                Stmt::Error { .. } => {}
                Stmt::RecordType { name, name_span, fields, .. } if program.language == Language::C => {
                    record_c_struct(&mut out, name, *name_span, fields, crate::frontend::c::untagged(stmt));
                }
                Stmt::RecordType { name, name_span, type_params, fields, .. } if program.language == Language::Ml => {
                    for f in fields {
                        record_type_names(&mut out, f.ty.as_ref());
                    }
                    record_ml_record(&mut out, name, *name_span, type_params, fields);
                }
                Stmt::RecordType { name, name_span, type_params, fields, .. } => {
                    for f in fields {
                        record_type_names(&mut out, f.ty.as_ref());
                    }
                    record_struct(&mut out, name, *name_span, type_params, fields);
                }
                Stmt::IntConsts { name, items, .. } => {
                    record_int_consts(&mut out, name.as_ref(), items, crate::frontend::c::untagged(stmt));
                }
                Stmt::TypeAlias { name, name_span, target, .. } if program.language == Language::Ml => {
                    record_type_names(&mut out, Some(target));
                    let head = crate::frontend::ml::display::abbreviation_text(name, target);
                    add(&mut out.records, *name_span, head, Vec::new());
                }
                Stmt::TypeAlias { name, name_span, target, .. } if program.language == Language::C => {
                    record_typedef(&mut out, name, *name_span, target);
                }
                Stmt::TypeAlias { name, name_span, target, .. } => {
                    record_type_names(&mut out, Some(target));
                    let mut head = String::new();
                    crate::printer::type_alias(&mut head, name, target);
                    add(&mut out.records, *name_span, head, Vec::new());
                }
                // Both bounds and the body: a literal can sit in any of the three.
                Stmt::For { start, end, body, .. } => {
                    exprs.push(start);
                    exprs.push(end);
                    blocks.push(body);
                }
                Stmt::ForEach { pattern, list, body, .. } => {
                    pattern_literal(pattern, offset, &mut out);
                    exprs.push(list);
                    blocks.push(body);
                }
                Stmt::StepLoop { init, cond, step, body, .. } => {
                    exprs.extend(crate::exits::clause_values(init.iter().chain(step.as_deref())).chain(cond));
                    blocks.push(body);
                }
                // The condition can hold a literal; the message is not an expression, and says nothing
                // on hover that its text does not.
                Stmt::Assert { cond, .. } => exprs.push(cond),
                Stmt::SumType { name, name_span, type_params, variants, .. } => {
                    for f in variants.iter().flat_map(|v| &v.fields) {
                        record_type_names(&mut out, Some(f));
                    }
                    let record = if program.language == Language::Ml { record_ml_type } else { record_enum };
                    record(&mut out, name, *name_span, type_params, variants);
                }
            }
        }
        exprs.extend(block.tail.as_deref());

        while let Some(expr) = exprs.pop() {
            match expr {
                Expr::Nat { value, span } => record_literal(&mut out, offset, *span, Lit::Nat(*value)),
                Expr::Bool { value, span } => record_literal(&mut out, offset, *span, Lit::Bool(*value)),
                Expr::List { items, .. } | Expr::Tuple { items, .. } => exprs.extend(items),
                // The index is not a literal: `t.0` names a part, it does not hold the number 0.
                Expr::Project { recv, .. } | Expr::Field { recv, .. } => exprs.push(recv),
                Expr::RecordLit { fields, base, .. } => {
                    exprs.extend(fields.iter().map(|f| &f.value));
                    exprs.extend(base.as_deref());
                }
                Expr::Binary { lhs, rhs, .. }
                | Expr::Range { start: lhs, end: rhs, .. }
                | Expr::Cons { head: lhs, tail: rhs, .. } => {
                    exprs.push(lhs);
                    exprs.push(rhs);
                }
                Expr::Call { callee, args, .. } => {
                    exprs.push(callee);
                    exprs.extend(args);
                }
                Expr::Method { recv, args, name_span, span, .. } => {
                    out.methods.push((*name_span, *span));
                    exprs.push(recv);
                    exprs.extend(args);
                }
                Expr::If { cond, then_blk, else_blk, .. } => {
                    exprs.push(cond);
                    blocks.push(then_blk);
                    blocks.extend(else_blk);
                }
                Expr::Block { block, .. } => blocks.push(block),
                Expr::Lambda { params, body, .. } => {
                    record_params(&mut out, params, offset);
                    exprs.push(body);
                }
                Expr::Qualified { ty, ty_span, variant_span, .. } => record_path(&mut out, ty, *ty_span, *variant_span),
                Expr::Var { .. }
                | Expr::IntConst { .. }
                | Expr::Error { .. }
                | Expr::Fail { .. }
                | Expr::Continue { .. } => {}
                Expr::Not { operand, .. } | Expr::Cast { operand, .. } => {
                    exprs.push(operand);
                }
                Expr::Annotated { operand, ty, .. } => {
                    record_type_names(&mut out, Some(ty));
                    exprs.push(operand);
                }
                Expr::Neg { operand, span } => {
                    if let Expr::Nat { value, .. } = operand.as_ref() {
                        if *value <= 1u64 << 63 {
                            record_literal(&mut out, offset, *span, Lit::Int(value.wrapping_neg().cast_signed()));
                        }
                    } else {
                        exprs.push(operand);
                    }
                }
                Expr::Return { value, .. } | Expr::Break { value, .. } => exprs.extend(value.as_deref()),
                Expr::Loop { body, .. } => blocks.push(body),
                Expr::Char { value, span } => record_literal(&mut out, offset, *span, Lit::Char(*value)),
                Expr::Str { chars, span } => record_literal(&mut out, offset, *span, Lit::Str(chars.len())),
                // A literal in a pattern hovers as one in an expression does.
                Expr::Match { scrutinee, arms, .. } => {
                    exprs.push(scrutinee);
                    for arm in arms {
                        pattern_literal(&arm.pattern, offset, &mut out);
                        exprs.extend(arm.guard.as_ref());
                        exprs.push(&arm.body);
                    }
                }
            }
        }
    }
    out
}

/// The hover of a library type the program sees (`library::types_for`) at `span`: its head, its
/// variants, its doc line and where it comes from at a type name; a variant's signature at a path's
/// variant. `None` anywhere else, so a bare name spelled like a variant is not one.
fn library_type(program: &Program, walked: &Walked, name: &str, span: Span) -> Option<HoverAnswer> {
    let declared = |ty: &str| crate::library::types_for(program).find(|t| t.name() == ty);
    if walked.type_names.contains(&span) {
        let t = declared(name)?;
        let (title, mut lines) = library_type_head(program.language, t)?;
        lines.extend([t.doc.clone(), "standard library".to_string()]);
        return Some(HoverAnswer { title, lines, span });
    }
    let (_, ty) = walked.paths.iter().find(|(s, _)| *s == span)?;
    let (title, line) = library_variant(program.language, declared(ty)?, name)?;
    Some(HoverAnswer { title, lines: vec![line, "standard library".to_string()], span })
}

/// A library type's head and a line per variant, as hover writes a program's own.
pub(crate) fn library_type_head(language: Language, t: &crate::library::Type) -> Option<(String, Vec<String>)> {
    let Stmt::SumType { name, type_params, variants, .. } = &t.stmt else { return None };
    Some(if language == Language::Ml {
        // As `record_ml_type` writes a program's own: `type 'a option` over `| Some of 'a`.
        use crate::frontend::ml::display::{constructor_text, type_head};
        let lines = variants.iter().map(|v| format!("| {}", constructor_text(v, type_params))).collect();
        (format!("type {}", type_head(name, type_params)), lines)
    } else {
        crate::printer::sum_head(name, type_params, variants)
    })
}

/// The signature of variant `name` of a library type, and the line naming its type.
pub(crate) fn library_variant(language: Language, t: &crate::library::Type, name: &str) -> Option<(String, String)> {
    let Stmt::SumType { name: ty, type_params, variants, .. } = &t.stmt else { return None };
    let variant = variants.iter().find(|v| v.name == name)?;
    Some(if language == Language::Ml {
        use crate::frontend::ml::display::{constructor_text, type_head};
        (constructor_text(variant, type_params), format!("A constructor of `{}`.", type_head(ty, type_params)))
    } else {
        let (sig, built) = crate::printer::variant_signature(ty, type_params, variant);
        (sig, format!("A variant of `{built}`."))
    })
}

/// A `fn`'s head as its language writes it, `fn id<T>(x: T) -> T` or `let rec add`, and how many
/// parameters it takes as written.
fn fn_head(language: Language, stmt: &Stmt, enums: &HashSet<String>) -> Option<(String, usize)> {
    let Stmt::Fn { name, params, body, type_params, ret, starts_run, .. } = stmt else { return None };
    if language == Language::Ml {
        let keyword = if *starts_run { "let rec" } else { "and" };
        return Some((format!("{keyword} {name}"), params.len() + sugar_arity(body.tail.as_deref())));
    }
    if language == Language::C {
        return Some((crate::frontend::c::fn_head(name, params, ret.as_ref(), enums), params.len()));
    }
    let mut head = String::new();
    crate::printer::fn_head(&mut head, name, type_params, params, ret.as_ref());
    Some((head, params.len()))
}

/// How many parameters ML function sugar wrote before `=`, counted from the lambdas it lowered to.
/// A sugar lambda starts at its own parameter, where a written `fun` starts at the keyword before it,
/// so the count stops at the first lambda the program spelled out.
fn sugar_arity(mut e: Option<&Expr>) -> usize {
    let mut arity = 0;
    while let Some(Expr::Lambda { params, body, span }) = e
        && let [param] = params.as_slice()
        && param.span.start == span.start
    {
        arity += 1;
        e = Some(body);
    }
    arity
}

fn record_literal(out: &mut Walked, offset: usize, span: Span, literal: Lit) {
    if offset >= span.start && offset < span.end {
        out.literal = Some((span, literal));
    }
}

/// Record the literal in `pattern` whose span holds `offset`, if one does. A worklist, as `walk` is.
///
/// **EXHAUSTIVE, NO `_` ARM**, for `walk`'s reason: a new kind of pattern must answer here.
fn pattern_literal(pattern: &Pattern, offset: usize, out: &mut Walked) {
    let mut pats = vec![pattern];
    while let Some(p) = pats.pop() {
        let lit = match &p.kind {
            PatternKind::Nat(value) => Lit::Nat(*value),
            PatternKind::Int(value) => Lit::Int(*value),
            PatternKind::Bool(value) => Lit::Bool(*value),
            PatternKind::Char(value) => Lit::Char(*value),
            PatternKind::Str(chars) => Lit::Str(chars.len()),
            PatternKind::Range { start, end, .. } => {
                for at in [start, end] {
                    let lit = match at.value {
                        RangeValue::Nat(value) => Lit::Nat(value),
                        RangeValue::Int(value) => Lit::Int(value),
                        RangeValue::Char(value) => Lit::Char(value),
                    };
                    record_literal(out, offset, at.span, lit);
                }
                continue;
            }
            PatternKind::Variant { ty, ty_span, variant_span, fields, .. } => {
                record_path(out, ty, *ty_span, *variant_span);
                pats.extend(fields.iter().flatten());
                continue;
            }
            PatternKind::Tuple(subpatterns) | PatternKind::Or(subpatterns) => {
                pats.extend(subpatterns);
                continue;
            }
            // The type and its labels hover through the binder's references, as a record literal's do.
            PatternKind::Record { fields, .. } => {
                pats.extend(fields.iter().map(|f| &f.pattern));
                continue;
            }
            PatternKind::List { items, .. } => {
                pats.extend(items);
                continue;
            }
            PatternKind::As { pattern, .. } => {
                pats.push(pattern);
                continue;
            }
            // A path hovers as the variant it names, through the binder's reference; an enumerator as its
            // declaration, through the name index.
            PatternKind::Wildcard | PatternKind::Binding(_) | PatternKind::IntConst { .. } => {
                continue;
            }
        };
        record_literal(out, offset, p.span, lit);
    }
}

/// The signature and description of a builtin, or `None` for a name that is not one.
///
/// **THE LOOKUP IS `type_env`, NOT `BUILTIN_NAMES`.** One lookup answers both "is this a builtin" and
/// "what is its type", and `prelude`'s own test holds `BUILTIN_NAMES` to exactly `type_env`'s names, so
/// the two cannot disagree on which names are builtins.
pub(crate) fn builtin(language: Language, name: &str) -> Option<(String, &'static str)> {
    let scheme = crate::prelude::type_env().into_iter().find(|(n, _)| n == name).map(|(_, s)| s)?;
    // Authored, because a type cannot say any of it. The `fault` halves are `interp`'s behaviour,
    // which the signatures above give no hint of.
    let description = match name {
        "nil" => "The empty list.",
        "cons" => "Prepends an element to a list.",
        "head" => "The first element. Faults on an empty list.",
        "tail" => "Everything after the first element. Faults on an empty list.",
        "is_empty" => "Whether a list has no elements.",
        "chars" => "The characters of a string, as a list.",
        "string" => "The string a list of characters spells.",
        "code" => "A character's code point, as a number.",
        "char" => "The character with a code point. Any number is accepted, including one no character has.",
        "int" => "Converts a natural number to an integer. Faults on overflow.",
        "nat" => "Converts an integer to a natural number. Faults on a negative one.",
        _ => return None,
    };
    Some((signature(language, name, &scheme.ty), description))
}

/// The library methods a call of `name` at `call` may reach: the one so spelled, the one of the
/// receiver type typeck recorded at `call` when several types share the name, or all of them when it
/// recorded none (the receiver's type is not known there, or the program does not check).
fn library_methods<'t>(
    language: Language,
    program: &crate::ast::Program,
    types: impl FnOnce() -> &'t NodeTypes,
    name: &str,
    call: Span,
) -> Vec<&'static crate::library::Function> {
    let all: Vec<_> = crate::library::of(language, program.curried).methods(name).collect();
    if all.len() < 2 {
        return all;
    }
    let types = types();
    let Some(receiver) = types.get(&(call, crate::typeck::TypedSite::Receiver)) else { return all };
    let picked: Vec<_> = all.iter().copied().filter(|f| f.receiver().is_some_and(|r| r.holds(receiver))).collect();
    if picked.is_empty() { all } else { picked }
}

/// The title and doc lines of the library methods `methods`, which share the name `name`: one row a type,
/// `List::map : …`, or `None` when there is none. A single method's doc line stands alone.
pub(crate) fn methods_text(
    language: Language,
    name: &str,
    methods: &[&crate::library::Function],
) -> Option<(String, Vec<String>)> {
    let rows: Vec<_> = methods.iter().filter_map(|m| m.receiver().map(|r| (r, *m))).collect();
    if rows.is_empty() {
        return None;
    }
    let title = rows
        .iter()
        .map(|(r, m)| format!("{}::{name} : {}", r.name(), language.type_text(&m.scheme.ty)))
        .collect::<Vec<_>>()
        .join("\n");
    let docs = match rows.as_slice() {
        [(_, method)] => vec![method.doc.clone()],
        rows => rows.iter().map(|(r, m)| format!("{}::{name}: {}", r.name(), m.doc)).collect(),
    };
    Some((title, docs))
}

/// Hover for the `.rxt` source form.
///
/// `nav` is the caller's already-built `NameIndex` for `src` — `binder::nav_rxt(src)`, or `None`
/// where the caller has none (an `.rxt` above `MAX_TOKENS` refuses to parse, so `nav_rxt` answers
/// `None` too; passing that straight through changes no answer, since the name-resolution branch
/// below would find nothing to resolve against either way). Building it here instead would be a
/// second parse of `src` on every request — see `redextape-lsp`'s `Document::nav` for the cost.
#[must_use]
pub fn rxt(src: &str, offset: usize, nav: Option<&NameIndex>) -> Option<HoverAnswer> {
    source(Language::Redextape, src, offset, nav)
}

/// A library function source names, `List.map` or rxC's `length`, the latter in its C head. Hover reads the default mode, as it parses, so the
/// type is the curried one.
fn library_function(language: Language, program: &Program, name: &str, span: Span) -> Option<HoverAnswer> {
    let function = crate::library::of(language, program.curried).named(name)?;
    Some(HoverAnswer {
        title: signature(language, name, &function.scheme.ty),
        lines: vec![function.doc.clone(), "standard library".to_string()],
        span,
    })
}

/// A builtin's or library function's name and type: `head : (List<t0>) -> t0`, or as C declares one.
pub(crate) fn signature(language: Language, name: &str, ty: &Ty) -> String {
    match language {
        Language::C => crate::frontend::c::builtin_head(name, ty),
        Language::Redextape | Language::Ml => format!("{name} : {}", language.type_text(ty)),
    }
}

/// `fst` or `snd` at `span`, typed as `typeck` types it where nothing binds the name.
pub(crate) fn pair_part(language: Language, name: &str, span: Span) -> Option<HoverAnswer> {
    let first = crate::typeck::pair_part(name)?;
    let part = Ty::Var(u32::from(!first));
    let ty = Ty::Fun(vec![Ty::Tuple(vec![Ty::Var(0), Ty::Var(1)])], Box::new(part));
    let line = if first { "The first part of a pair." } else { "The second part of a pair." };
    Some(HoverAnswer { title: format!("{name} : {}", language.type_text(&ty)), lines: vec![line.to_string()], span })
}

fn literal_answer<'t>(
    language: Language,
    types: impl FnOnce() -> &'t NodeTypes,
    diags: &[crate::diagnostic::Diagnostic],
    span: Span,
    lit: Lit,
) -> Option<HoverAnswer> {
    // A literal the lexer refused still stands in the tree, holding what it could read; it has no value to show.
    let refused = diags.iter().any(|d| d.span.start < span.end && span.start < d.span.end);
    if refused && matches!(lit, Lit::Char(_) | Lit::Str(_)) {
        return None;
    }
    Some(match lit {
        Lit::Nat(n) => {
            let ty = types().get(&(span, crate::typeck::TypedSite::Literal)).unwrap_or(&Ty::Int);
            HoverAnswer {
                title: language.type_text(ty),
                // Decimal, hex and binary. The source grammar has no radix prefix — `lexer.rs` takes
                // digits and nothing else — so these are informational and cannot be typed back.
                lines: vec![format!("{n}  ·  {n:#x}  ·  {n:#b}")],
                span,
            }
        }
        Lit::Int(i) => HoverAnswer {
            title: language.type_text(&Ty::Int),
            lines: vec![format!("{i}  ·  {u:#x}  ·  {u:#b}", u = i.cast_unsigned())],
            span,
        },
        Lit::Bool(b) => HoverAnswer {
            title: language.type_text(&Ty::Bool),
            // A Bool has no bases. What it has is a lowering: `lower_rxm`'s `Core::Bool` arm
            // emits `Li(dst, u64::from(*b))`, so the value below is that arm's and not a
            // convention invented here.
            lines: vec![format!("lowers to {} in a register", u64::from(b))],
            span,
        },
        // A character is its code point everywhere it runs, so the code point is what to show.
        Lit::Char(c) => HoverAnswer {
            title: language.type_text(&Ty::Char),
            lines: vec![format!("U+{:04X}  ·  {}", u32::from(c), u32::from(c))],
            span,
        },
        Lit::Str(len) => HoverAnswer {
            title: language.type_text(&Ty::String),
            lines: vec![format!("{len} character{}", if len == 1 { "" } else { "s" })],
            span,
        },
    })
}

/// `rxt` for `src` written in `language`; `nav` is `binder::nav(language, src)`.
///
/// This parses `src` each time. A caller that asks about one text more than once keeps a [`Parsed`].
#[must_use]
pub fn source(language: Language, src: &str, offset: usize, nav: Option<&NameIndex>) -> Option<HoverAnswer> {
    Parsed::new(language, src).hover(src, offset, nav)
}

/// One source text parsed for hover, to be asked about more than once.
///
/// The parse is made here, once. The inference a number literal's type and a shared method name's
/// receiver are read from is made at the first question that needs it, and kept.
pub struct Parsed {
    language: Language,
    program: Option<Program>,
    diags: Vec<crate::diagnostic::Diagnostic>,
    types: OnceCell<NodeTypes>,
}

impl Parsed {
    #[must_use]
    pub fn new(language: Language, src: &str) -> Self {
        // `ParseFor::Nav`, not `Run`: the file hover is worth most on is the one being typed into, which
        // is exactly the file a whole parse answers `None` for. This is the same choice `binder::nav`
        // states for itself.
        let (program, diags) = language.parse(src, ParseFor::Nav);
        Parsed { language, program, diags, types: OnceCell::new() }
    }

    /// What [`source`] answers at `offset`. `src` is the text this was parsed from, and `nav` its index.
    #[must_use]
    pub fn hover(&self, src: &str, offset: usize, nav: Option<&NameIndex>) -> Option<HoverAnswer> {
        let program = self.program.as_ref()?;
        let types = || self.types.get_or_init(|| crate::typeck::node_types(program));
        answer(self.language, program, &self.diags, types, src, offset, nav)
    }
}

fn answer<'t>(
    language: Language,
    program: &Program,
    diags: &[crate::diagnostic::Diagnostic],
    types: impl FnOnce() -> &'t NodeTypes,
    src: &str,
    offset: usize,
    nav: Option<&NameIndex>,
) -> Option<HoverAnswer> {
    let walked = walk(program, offset);
    if let Some((span, lit)) = walked.literal {
        return literal_answer(language, types, diags, span, lit);
    }

    // A name, resolved through the index `definition` and `references` already share — the one
    // passed in above, not rebuilt here. The literal branch ran first because a literal is not an
    // occurrence and the two cannot both match.
    let nav = nav?;
    let (i, occurrence) = nav.at(offset)?;
    let name = occurrence.name.clone();
    let span = occurrence.span;

    // A name this document BINDS is never the builtin of the same name, whatever it is called.
    if nav.definition_of(i).is_none()
        && let Some((signature, description)) = builtin(language, &name)
    {
        return Some(HoverAnswer { title: signature, lines: vec![description.to_string()], span });
    }

    // rxML's `fst` and `snd` are no prelude names: `typeck` types each where nothing binds it.
    if language == Language::Ml
        && nav.definition_of(i).is_none()
        && let Some(answer) = pair_part(language, &name, span)
    {
        return Some(answer);
    }

    // A method call nothing in the document binds reaches the standard library, as `typeck` decides:
    // a user `fn map` in scope is a definition, so it answers `fn map` below instead.
    if nav.definition_of(i).is_none()
        && let Some(&(_, call)) = walked.methods.iter().find(|(name_span, _)| *name_span == span)
    {
        // A name several types share, on a receiver whose type is not known here, shows every row it may be.
        let methods = library_methods(language, program, types, &name, call);
        if let Some((title, mut lines)) = methods_text(language, &name, &methods) {
            lines.push("standard library".to_string());
            return Some(HoverAnswer { title, lines, span });
        }
    }

    // A library type, at a written type or a path's type, and a variant at a path through one: the
    // program declares neither, so neither has a definition to read.
    if nav.definition_of(i).is_none()
        && let Some(answer) = library_type(program, &walked, &name, span)
    {
        return Some(answer);
    }

    // A library function: `List.map`, which no binding can answer since no name holds a `.`, or a free
    // rxC name nothing in the document binds, as `typeck` decides: a program's own `length`, or a local
    // `sum`, is a definition and answers below instead.
    if nav.definition_of(i).is_none()
        && let Some(answer) = library_function(language, program, &name, span)
    {
        return Some(answer);
    }

    // **ARITY IS KEYED ON THE DEFINITION'S SPAN, NOT ON THE NAME.** `DefKind::Fn` is a bare
    // discriminant and the count is `params.len()` on `Stmt::Fn`, which only the AST has — but
    // looking that `fn` up BY NAME would answer the wrong one wherever a name is shadowed. The span
    // `NameIndex` stores for a declaration is the same `name_span` the AST carries, so matching on
    // it is exact. A cursor on a `let` resolves to a definition no `fn` declares, and falls through.
    let definition = nav.get(nav.definition_of(i)?)?;
    // ML lowers `'a` to `A` for binding, so use the source spelling at its declaration.
    if matches!(definition.role, crate::nav::Role::Definition { kind: crate::nav::DefKind::TypeParam, .. }) {
        let name = if language == Language::Ml { src.get(definition.span.start..definition.span.end)? } else { &name };
        return Some(HoverAnswer { title: format!("type parameter {name}"), lines: Vec::new(), span });
    }
    let (title, lines) = walked.declared(definition.span)?;
    Some(HoverAnswer { title: title.to_string(), lines, span })
}

/// Hover for the `.tm` text form.
///
/// `nav` is the caller's already-built `NameIndex` for `src` — `tm::parse_tm_file_nav(src).1`, which is
/// always `Some` for a form with no `MAX_TOKENS`-style ceiling. Building it here instead would be a
/// second parse of `src` on every request — see `redextape-lsp`'s `Document::nav` for the cost.
#[must_use]
pub fn tm(src: &str, offset: usize, nav: Option<&NameIndex>) -> Option<HoverAnswer> {
    // The rule row runs first. A rule line can hold a state name — a `goto` target pushes a
    // `Reference` occurrence for it, exactly like `start q0` does — so what keeps the two rows apart
    // is the `Role::Definition { kind: DefKind::State, .. }` guard below, which a `goto`'s
    // `Reference` fails and a `state <name>:` header's `Definition` passes. Delete that guard as
    // "redundant" and hovering `q0` on a `start q0` line would answer a rule count scanned forward
    // from the `start` line — a number about nothing.
    let forms = crate::tm::file::line_forms(src);
    let rule = forms.iter().find_map(|form| match form {
        Form::Char => crate::tm::rule_at(src, offset).map(|(span, facts)| char_rule(span, &facts)),
        Form::Symbolic => crate::tm::symbolic::rule_at(src, offset).map(|(span, facts)| symbolic_rule(span, &facts)),
    });
    if rule.is_some() {
        return rule;
    }

    let nav = nav?;
    let (_, occurrence) = nav.at(offset)?;
    if !matches!(occurrence.role, crate::nav::Role::Definition { kind: crate::nav::DefKind::State, .. }) {
        return None;
    }
    let count = crate::tm::state_rule_count(src, occurrence.span, forms);
    Some(HoverAnswer {
        title: format!("state {}", occurrence.name),
        lines: vec![format!("{count} rule{}", if count == 1 { "" } else { "s" })],
        span: occurrence.span,
    })
}

/// What a char machine's rule does, a part for each tape on every line.
fn char_rule(span: Span, facts: &RuleFacts) -> HoverAnswer {
    let sym = |s: &Option<char>| s.map_or_else(|| "any symbol".to_string(), |c| format!("`{c}`"));
    let reads = facts.reads.iter().map(sym).collect::<Vec<_>>().join(", ");
    let writes = facts.writes.iter().map(sym).collect::<Vec<_>>().join(", ");
    let moves = facts.moves.iter().copied().map(direction).collect::<Vec<_>>().join(", ");
    rule_answer(span, &facts.goto, vec![format!("reads {reads}"), format!("writes {writes}"), format!("moves {moves}")])
}

/// What a symbolic machine's rule does. It names the tapes it touches, so a line with nothing on it is left out.
fn symbolic_rule(span: Span, facts: &SymbolicRuleFacts) -> HoverAnswer {
    let quoted = |texts: &[String]| texts.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ");
    let mut lines = vec![match facts.when.as_slice() {
        [] => "always".to_string(),
        when => format!("when {}", quoted(when)),
    }];
    if !facts.writes.is_empty() {
        lines.push(format!("writes {}", quoted(&facts.writes)));
    }
    if !facts.moves.is_empty() {
        let moves: Vec<String> = facts.moves.iter().map(|(t, way)| format!("`{t}` {}", direction(*way))).collect();
        lines.push(format!("moves {}", moves.join(", ")));
    }
    rule_answer(span, &facts.goto, lines)
}

/// The answer for a rule of either form that goes to `goto`, whose `lines` say what it does before that.
fn rule_answer(span: Span, goto: &str, mut lines: Vec<String>) -> HoverAnswer {
    lines.push(format!("then goes to `{goto}`"));
    HoverAnswer { title: format!("rule → {goto}"), lines, span }
}

fn direction(way: Move) -> &'static str {
    match way {
        Move::L => "left",
        Move::R => "right",
        Move::S => "stays",
    }
}

/// The 1-based line number `offset` falls on.
///
/// Line numbers, not byte offsets, are what a hover ANSWER says — this crate's `file:line` ban is on
/// citations in tracked source, not on a location this module hands the person reading the editor.
fn line_of(src: &str, offset: usize) -> usize {
    src.get(..offset).unwrap_or(src).matches('\n').count() + 1
}

/// Hover for the `.rxm` text form.
///
/// `nav` is the caller's already-built `NameIndex` for `src` — `tm::parse_rxm_nav(src).1`, which is
/// always `Some` for a form with no `MAX_TOKENS`-style ceiling. Building it here instead would be a
/// second parse of `src` on every request — see `redextape-lsp`'s `Document::nav` for the cost.
#[must_use]
pub fn rxm(src: &str, offset: usize, nav: Option<&NameIndex>) -> Option<HoverAnswer> {
    if let Some((span, doc)) = crate::tm::instr_at(src, offset) {
        let mut lines = vec![doc.summary.to_string()];
        if !doc.operands.is_empty() {
            lines.push(format!("operands: {}", doc.operands.join(", ")));
        }
        return Some(HoverAnswer { title: doc.mnemonic.to_string(), lines, span });
    }

    let nav = nav?;
    let (i, occurrence) = nav.at(offset)?;
    // BOTH ARMS ARE STRUCT VARIANTS. `Role::Reference` carries a `def: Option<usize>` — a
    // dangling reference is an ordinary value here, because `parse_rxm_full` accepts
    // `jmp nowhere` with zero diagnostics — so this matches `{ .. }` rather than a bare name.
    //
    // **THE REFERENCE ROW NAMES A LINE, NOT JUST A ROLE**: the role alone ("A jump or call target.")
    // never says where the label is defined. `NameIndex::definition_of` resolves the reference to its
    // definition, and that definition's span, run through `line_of`, is the location the row is named
    // for. A dangling reference — the `def: None` case above — has no definition to name, and the row
    // says only what it is.
    let lines = match occurrence.role {
        crate::nav::Role::Definition { .. } => vec!["Defined here.".to_string()],
        crate::nav::Role::Reference { .. } => {
            let mut lines = vec!["A jump or call target.".to_string()];
            if let Some(def) = nav.definition_of(i).and_then(|d| nav.get(d)) {
                lines.push(format!("Defined on line {}.", line_of(src, def.span.start)));
            }
            lines
        }
    };
    Some(HoverAnswer { title: format!("label {}", occurrence.name), lines, span: occurrence.span })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::RxmForm;
    use crate::tm::symbolic::{every_form, print_symbolic};
    use crate::tm::test_fixtures::symbolic_text;

    /// The answer's title and lines joined, for assertions that do not care about the split.
    fn text(a: &HoverAnswer) -> String {
        std::iter::once(a.title.clone()).chain(a.lines.iter().cloned()).collect::<Vec<_>>().join("\n")
    }

    /// `source` in the rxML front-end at the `nth` occurrence of `needle`, with a fresh index.
    fn ml_at(src: &str, needle: &str, nth: usize) -> Option<HoverAnswer> {
        let offset = src.match_indices(needle).nth(nth).expect("the needle").0;
        let nav = crate::binder::nav(Language::Ml, src);
        source(Language::Ml, src, offset, nav.as_ref())
    }

    #[test]
    fn an_ml_function_hovers_with_its_written_keyword_and_arity() {
        let src = "let rec add a b = a + b\nlet main = add 1 2\n";
        for nth in [0, 1] {
            let a = ml_at(src, "add", nth).expect("a hover");
            assert_eq!(text(&a), "let rec add\n2 parameters", "occurrence {nth}");
        }
        let src = "let add a b = a + b\nlet main = add 1 2\n";
        assert_eq!(ml_at(src, "add", 1).map(|a| text(&a)).as_deref(), Some("let add\n2 parameters"));
        let src = "let rec ev n = od n\nand od n = fun m -> m\nlet main = ev 1 2\n";
        assert_eq!(ml_at(src, "od", 1).map(|a| text(&a)).as_deref(), Some("and od\n1 parameter"));
        // A written `fun` is a value bound to a name, as in redextape, so there is no arity to show.
        assert_eq!(ml_at("let id = fun x -> x\nlet main = id 1\n", "id", 1), None);
    }

    #[test]
    fn an_ml_literal_hovers_with_its_ml_type() {
        let a = ml_at("let main = 41 + 1\n", "41", 0).expect("a hover");
        assert_eq!((a.title.as_str(), a.span), ("int", Span::new(11, 13)));
        assert_eq!(ml_at("let main = true\n", "true", 0).map(|a| a.title).as_deref(), Some("bool"));
    }

    /// `rxt`, building its own `NameIndex` fresh. What every name-resolving test below needs: the
    /// cache `rxt` takes instead of building lives one crate up, in `redextape-lsp`'s `Document`,
    /// which no test here constructs.
    fn rxt_with_nav(src: &str, offset: usize) -> Option<HoverAnswer> {
        let nav = crate::binder::nav_rxt(src);
        rxt(src, offset, nav.as_ref())
    }

    /// `tm`, building its own `NameIndex` fresh — the state-name row's sibling of `rxt_with_nav`.
    fn tm_with_nav(src: &str, offset: usize) -> Option<HoverAnswer> {
        let nav = crate::tm::parse_tm_file_nav(src).1;
        tm(src, offset, Some(&nav))
    }

    /// `rxm`, building its own `NameIndex` fresh — the label row's sibling of `rxt_with_nav`.
    fn rxm_with_nav(src: &str, offset: usize) -> Option<HoverAnswer> {
        let nav = crate::tm::parse_rxm_nav(src).1;
        rxm(src, offset, Some(&nav))
    }

    /// A kept parse infers nothing for a name, which the tree and the index answer, and infers once for
    /// the first number asked about, however many are asked about after it.
    #[test]
    fn a_kept_parse_infers_at_the_first_number_and_never_for_a_name() {
        let src = "fn f(n) { n }\nf(41) + 7";
        let nav = crate::binder::nav_rxt(src);
        let at = |needle: &str| src.rfind(needle).expect("fixture holds it");
        let parsed = Parsed::new(Language::Redextape, src);

        let name = parsed.hover(src, at("f"), nav.as_ref()).expect("a call answers");
        assert_eq!(text(&name), "fn f(n)\n1 parameter");
        assert!(parsed.types.get().is_none(), "a name needs no types");

        let number = parsed.hover(src, at("41"), nav.as_ref()).expect("a literal answers");
        let kept: *const NodeTypes = parsed.types.get().expect("a number's type is inferred");
        assert_eq!(Some(number), source(Language::Redextape, src, at("41"), nav.as_ref()));
        assert!(parsed.hover(src, at("7"), nav.as_ref()).is_some());
        assert!(std::ptr::eq(kept, parsed.types.get().expect("still there")), "and inferred once");

        // A text that gave no tree answers nothing, as `source` does.
        let over = "1 ".repeat(crate::parser::MAX_TOKENS + 1);
        assert_eq!(Parsed::new(Language::Redextape, &over).hover(&over, 0, None), None);
    }

    #[test]
    fn a_number_literal_hovers_with_its_other_bases() {
        let src = "let x = 42;\nx\n";
        let at = src.find("42").expect("fixture holds it");
        let a = rxt(src, at, None).expect("a literal answers");
        assert_eq!(a.span, Span { start: at, end: at + 2 });
        assert!(text(&a).contains("Int"), "{}", text(&a));
        assert!(text(&a).contains("0x2a"), "{}", text(&a));
        assert!(text(&a).contains("0b101010"), "{}", text(&a));
    }

    #[test]
    fn a_bool_literal_hovers_with_what_it_lowers_to() {
        // `1` and `0` are `lower_rxm`'s, not this module's invention: `Core::Bool(_, b)` emits
        // `Li(dst, u64::from(*b))`. A Bool has no bases, which is why this row says something else.
        let src = "let b = true;\nb\n";
        let at = src.find("true").expect("fixture holds it");
        let a = rxt(src, at, None).expect("a literal answers");
        assert!(text(&a).contains("Bool"), "{}", text(&a));
        assert!(text(&a).contains('1'), "{}", text(&a));

        let src = "let b = false;\nb\n";
        let at = src.find("false").expect("fixture holds it");
        let a = rxt(src, at, None).expect("a literal answers");
        assert!(text(&a).contains('0'), "{}", text(&a));
    }

    /// A character hovers with its code point, as `U+` hex and as the number it runs as; a string with
    /// its length, counted in characters rather than bytes. The cursor anywhere in the literal, quotes and
    /// escapes included, answers for the whole literal.
    #[test]
    fn a_char_and_a_string_literal_hover_with_their_type() {
        let src = "let c = 'h';
let s = \"h\\né\";
c\n";
        let at = src.find("'h'").expect("fixture holds it");
        let a = rxt(src, at + 2, None).expect("a character answers");
        assert_eq!((a.title.as_str(), a.span), ("Char", Span { start: at, end: at + 3 }));
        assert_eq!(a.lines, ["U+0068  ·  104"]);
        let at = src.find('"').expect("fixture holds it");
        let a = rxt(src, at + 3, None).expect("a string answers");
        assert_eq!(a.title, "String");
        assert_eq!(a.span, Span { start: at, end: src.rfind('"').expect("its closing quote") + 1 });
        assert_eq!(a.lines, ["3 characters"]);
        let a = rxt("\"!\"\n", 0, None).expect("a string answers");
        assert_eq!(a.lines, ["1 character"]);
    }

    /// A literal the lexer refused answers nothing, rather than the character or length it was cut to.
    #[test]
    fn a_refused_literal_hovers_with_nothing() {
        for src in ["''", "'ab'", "'\\u{d800}'", "\"\\q\"", "\"ab"] {
            assert!(rxt(src, 1, None).is_none(), "{src:?} should answer nothing");
        }
    }

    #[test]
    fn a_cursor_on_nothing_answers_nothing() {
        let src = "let x = 42;\nx\n";
        // On the `let` keyword, and past the end of the document.
        assert!(rxt(src, 1, None).is_none());
        assert!(rxt(src, src.len() + 99, None).is_none());
    }

    #[test]
    fn a_literal_hovers_in_every_construct_that_can_hold_one() {
        // ONE ROW PER STATEMENT KIND THAT CARRIES AN EXPRESSION. A walk that visited `Let`, `Assign`
        // and `Fn` only would answer nothing for a literal in a `while` condition, a `while` body or
        // a bare expression statement — and the bare expression statement is the commonest shape a
        // program has.
        let cases = [
            ("let x = 7;\nx\n", "a let"),
            ("fn f(a) { 7 }\nf(1)\n", "a fn body"),
            ("let mut i = 0;\nwhile i < 7 { i = i + 1; }\ni\n", "a while condition"),
            ("let mut i = 0;\nwhile i < 3 { i = i + 7; }\ni\n", "a while body"),
            ("fn f(a) { a }\nf(7);\n0\n", "a bare expression statement"),
            ("let x = if true { 7 } else { 0 };\nx\n", "an if branch"),
            ("let xs = [7];\nxs\n", "a list element"),
            ("let b = !(7 > 1);\nb\n", "a bang's operand"),
            ("let mut s = 0;\nfor i in 7..9 { s = s + i; }\ns\n", "a for range's start"),
            ("let mut s = 0;\nfor i in 0..7 { s = s + i; }\ns\n", "a for range's end"),
            ("let mut s = 0;\nfor i in 0..3 { s = s + i + 7; }\ns\n", "a for body"),
            ("let t = (1, 7);\nt\n", "a tuple part"),
            ("let (a, b) = (1, 7);\na + b\n", "a destructured tuple"),
            ("match 1 {\n    7 => 0,\n    _ => 1,\n}\n", "a match pattern"),
            ("match 7 {\n    _ => 0,\n}\n", "a match scrutinee"),
            ("match 1 {\n    x if x > 7 => 0,\n    _ => 1,\n}\n", "a match guard"),
            ("match 1 {\n    _ => 7,\n}\n", "a match arm's body"),
            ("match [1] {\n    [_, (2, 7), ..] => 0,\n    _ => 1,\n}\n", "a nested pattern"),
            ("let t = ((1, 2), 3);\nt.0.1 + (5, 7).1\n", "a projection's receiver"),
            ("fn f(a) { if a > 1 { return 7; } 0 }\nf(1)\n", "a return's value"),
            ("let mut i = 0;\nif i < 3 { i = 7; }\ni\n", "an if without else"),
            ("let mut s = 0;\nfor x in [1, 7] { s += x; }\ns\n", "a list loop's list"),
            ("let mut s = 0;\nfor i in 0..=7 { s += i; }\ns\n", "an inclusive range's end"),
            ("let mut s = 0;\ns += 7;\ns\n", "a compound assignment's value"),
            ("let 7 = 1 else { panic(\"no\"); };\n0\n", "a let … else's pattern"),
            ("let 1 = 7 else { panic(\"no\"); };\n0\n", "a let … else's value"),
            ("fn f(x) { let 1 = x else { return 7; }; 0 }\nf(1)\n", "a let … else's else"),
        ];
        for (src, what) in cases {
            let at = src.find('7').unwrap_or_else(|| panic!("fixture for {what} must hold a 7"));
            assert!(rxt(src, at, None).is_some(), "no hover for a literal in {what}");
        }
    }

    /// A projection's index is digits, but it is not a `Nat` literal: hovering it answers no bases.
    #[test]
    fn a_projection_index_is_not_a_literal() {
        let src = "let t = (1, 2);\nt.1\n";
        let at = src.rfind('1').expect("fixture holds it");
        assert!(rxt(src, at, None).is_none(), "{:?}", rxt(src, at, None).map(|a| text(&a)));
    }

    #[test]
    fn the_walk_descends_into_call_args_and_binary_operands_rather_than_stopping_at_the_statement() {
        // A literal inside a call inside a binary: the walk must reach through both constructs, or a
        // literal hover anywhere but the top of a statement answers nothing.
        let src = "fn f(a) { a }\nlet y = f(7) + 100;\ny\n";
        let at = src.find('7').expect("fixture holds it");
        let a = rxt(src, at, None).expect("the literal answers");
        assert_eq!(a.span, Span { start: at, end: at + 1 });
        assert!(text(&a).contains('7'), "{}", text(&a));
    }

    #[test]
    fn a_fn_name_hovers_with_its_arity() {
        let src = "fn add3(a, b, c) { a + b + c }\nadd3(1, 2, 3)\n";
        // On the declaration.
        let at = src.find("add3").expect("fixture holds it");
        let a = rxt_with_nav(src, at).expect("a fn name answers");
        assert!(text(&a).contains("add3"), "{}", text(&a));
        assert!(text(&a).contains('3'), "arity missing from {}", text(&a));

        // And on the CALL, which resolves through the same index `definition` uses.
        let call = src.rfind("add3").expect("fixture holds it twice");
        assert!(text(&rxt_with_nav(src, call).expect("a call answers")).contains("add3"));
    }

    #[test]
    fn a_builtin_hovers_with_its_signature_and_its_one_line() {
        let src = "head(cons(1, nil))\n";
        let at = src.find("head").expect("fixture holds it");
        let a = rxt_with_nav(src, at).expect("a builtin answers");
        // The signature is COMPUTED from `prelude::type_env` through `ty::show`, so this asserts the
        // shape rather than a string this module authored.
        assert!(text(&a).contains("head"), "{}", text(&a));
        assert!(text(&a).contains("List<"), "{}", text(&a));
        // The authored half: a type cannot say this.
        assert!(text(&a).to_lowercase().contains("empty"), "{}", text(&a));
    }

    #[test]
    fn every_builtin_has_a_line_of_its_own() {
        // A table with a hole answers `None` for one name and nothing says so. `type_env` is the
        // authority for WHICH names exist, so the loop is over it rather than over this module's table.
        for (name, _) in crate::prelude::type_env() {
            let src = format!("{name}\n");
            let a = rxt_with_nav(&src, 0).unwrap_or_else(|| panic!("no hover for builtin `{name}`"));
            assert!(!a.lines.is_empty(), "builtin `{name}` has a signature and no line");
        }
    }

    #[test]
    fn the_conversions_hover_with_the_same_words_in_redextape_and_rxml() {
        for (name, line) in [
            ("int", "Converts a natural number to an integer. Faults on overflow."),
            ("nat", "Converts an integer to a natural number. Faults on a negative one."),
        ] {
            let rxt = rxt_with_nav(&format!("{name}(3)\n"), 0).expect("a hover in redextape");
            let ml = ml_at(&format!("let main = {name} 3\n"), name, 0).expect("a hover in rxML");
            assert_eq!((rxt.lines, ml.lines), (vec![line.to_string()], vec![line.to_string()]), "{name}");
        }
    }

    #[test]
    fn a_shadowed_fn_name_answers_the_declaration_the_cursor_resolves_to() {
        // The reason arity is keyed on the DEFINITION'S SPAN rather than looked up by name: both
        // `f`s below are declared, with different arities, and a name lookup answers whichever the
        // walk happened to reach first for both cursors.
        let src = "fn f(p) { fn f(q, r) { q } f(1, 2) }\nf(0)\n";
        let outer = src.find("f(0)").expect("fixture holds the outer call");
        let a = rxt_with_nav(src, outer).expect("the outer call answers");
        assert!(text(&a).contains('1'), "the outer f takes one parameter: {}", text(&a));

        let inner = src.find("f(1, 2)").expect("fixture holds the inner call");
        let a = rxt_with_nav(src, inner).expect("the inner call answers");
        assert!(text(&a).contains('2'), "the inner f takes two parameters: {}", text(&a));
    }

    #[test]
    fn a_local_binding_is_not_mistaken_for_a_builtin() {
        // `head` shadowed by a `let` must not answer with the builtin's signature.
        let src = "let head = 1;\nhead\n";
        let at = src.rfind("head").expect("fixture holds it");
        let a = rxt_with_nav(src, at);
        assert!(
            a.as_ref().is_none_or(|a| !text(a).contains("List<")),
            "a shadowed name answered as the builtin: {a:?}"
        );
    }

    const MACHINE: &str = "\
tapes 1
start q0

state q0:
  [a] -> write [b], move [R], goto q1
  [b] -> write [a], move [L], goto q0
state q1: accept
";

    #[test]
    fn a_rule_hovers_with_what_it_does_in_words() {
        let at = MACHINE.find("write [b]").expect("fixture holds it");
        let a = tm(MACHINE, at, None).expect("a rule answers");
        let t = text(&a);
        assert!(t.contains('b'), "{t}");
        assert!(t.contains("q1"), "the goto target is missing from {t}");
        // The move, in words rather than as the letter the file already shows.
        assert!(t.to_lowercase().contains("right"), "{t}");

        // MACHINE's SECOND rule moves LEFT and goes to `q0` — the opposite of the first rule on both
        // counts. Asserted too, so the direction and the goto target are both shown to vary with the
        // rule under the cursor rather than being constants an implementation could have hardcoded
        // from the first rule alone (an implementation that always said "right" would still pass the
        // assertions above, since the first rule really does move right).
        let at = MACHINE.find("write [a]").expect("fixture holds it");
        let a = tm(MACHINE, at, None).expect("a rule answers");
        let t = text(&a);
        assert!(t.contains('a'), "{t}");
        assert!(t.contains("q0"), "the goto target is missing from {t}");
        assert!(t.to_lowercase().contains("left"), "{t}");
    }

    #[test]
    fn a_wildcard_and_multi_tape_rule_hovers_with_every_element() {
        // A two-tape rule with a `*` wildcard in it, so ONE fixture exercises both gaps: the `sym`
        // closure's `None => "any symbol"` branch (never run by `MACHINE`, which has no wildcard),
        // and the `", "`-joining of reads/writes/moves across more than one element (never run by
        // `MACHINE`, which is single-tape). The syntax is `parse_rule_line`'s: one space-separated
        // symbol/move per tape, inside each `[..]` group.
        let src = "\
tapes 2
start q0

state q0:
  [a *] -> write [* b], move [R L], goto q1
state q1: accept
";
        assert!(
            crate::tm::parse_tm_full(src).machine.is_some(),
            "the fixture must actually parse, or this test proves nothing about the wildcard/multi-tape paths"
        );
        let at = src.find("write [* b]").expect("fixture holds it");
        let a = tm(src, at, None).expect("a rule answers");
        let t = text(&a);
        assert!(t.contains("any symbol"), "the wildcard's `None` branch never ran: {t}");
        assert!(t.contains("`a`"), "the first tape's read is missing from {t}");
        assert!(t.contains("`b`"), "the second tape's write is missing from {t}");
        assert!(t.to_lowercase().contains("right"), "{t}");
        assert!(t.to_lowercase().contains("left"), "the second tape's move is missing from {t}");
    }

    #[test]
    fn a_state_name_hovers_with_how_many_rules_it_has() {
        let at = MACHINE.find("q0:").expect("fixture holds it");
        let a = tm_with_nav(MACHINE, at).expect("a state answers");
        assert!(text(&a).contains('2'), "q0 has two rules: {}", text(&a));

        let at = MACHINE.find("q1:").expect("fixture holds it");
        let a = tm_with_nav(MACHINE, at).expect("a state answers");
        assert!(text(&a).contains('0'), "q1 has none: {}", text(&a));
    }

    #[test]
    fn a_rule_in_a_file_carrying_an_error_still_hovers() {
        // The hover sibling of `definition_in_a_broken_file_still_answers`. The broken line is a
        // DIFFERENT line from the one under the cursor: `TmDocument::machine` is `None` for this whole
        // document, so a hover built on the machine answers nothing here.
        let broken = "tapes 1\nstart q0\n\nstate q0:\n  [a] -> write [b], move [R], goto q1\n  this line is not a rule\nstate q1: accept\n";
        assert!(
            crate::tm::parse_tm_full(broken).machine.is_none(),
            "the fixture must really be broken, or this test proves nothing"
        );
        let at = broken.find("write [b]").expect("fixture holds it");
        let a = tm(broken, at, None).expect("a rule in a broken file still answers");
        assert!(text(&a).contains("q1"), "{}", text(&a));
    }

    #[test]
    fn a_malformed_rule_line_answers_nothing() {
        let broken = "tapes 1\nstart q0\n\nstate q0:\n  this line is not a rule\n";
        let at = broken.find("not a rule").expect("fixture holds it");
        assert!(tm(broken, at, None).is_none());
    }

    /// `sum(3)`'s symbolic file, optimized.
    fn symbolic_sum() -> String {
        let src = "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(3)";
        symbolic_text(src, RxmForm::Optimized)
    }

    /// Asserts that every offset of `line`, a whole line of `src`, hovers with `want` over all of that line.
    fn assert_line_hovers(src: &str, line: &str, want: &str) {
        let start = src.find(line).unwrap_or_else(|| panic!("no {line:?} in:\n{src}"));
        for offset in start..=start + line.len() {
            let a = tm(src, offset, None).unwrap_or_else(|| panic!("no hover at {offset} in {line:?}"));
            assert_eq!((text(&a).as_str(), a.span), (want, Span::new(start, start + line.len())), "{line:?}");
        }
    }

    #[test]
    fn a_symbolic_rule_hovers_with_what_it_does_in_words() {
        let sum = symbolic_sum();
        let every_form = print_symbolic(&every_form(), &Ty::Nat);
        for (src, line, want) in [
            (&sum, "  if r1 == 0 -> goto pc7", "rule → pc7\nwhen `r1 == 0`\nthen goes to `pc7`"),
            (
                &sum,
                "  -> stack := r0, move stack R, goto pc10.push",
                "rule → pc10.push\nalways\nwrites `stack := r0`\nmoves `stack` right\nthen goes to `pc10.push`",
            ),
            (
                &sum,
                "  if stack == 0 -> stack := _, move stack L, goto ret.pop0.r0",
                "rule → ret.pop0.r0\nwhen `stack == 0`\nwrites `stack := _`\nmoves `stack` left\n\
                 then goes to `ret.pop0.r0`",
            ),
            (
                &every_form,
                "  if stack is number and box == # and ((rr - r0) + 1) > 0 -> r0 := stack, stack := _, move stack L, \
                 move heap R, goto pc0",
                "rule → pc0\nwhen `stack is number`, `box == #`, `((rr - r0) + 1) > 0`\n\
                 writes `r0 := stack`, `stack := _`\nmoves `stack` left, `heap` right\nthen goes to `pc0`",
            ),
        ] {
            assert_line_hovers(src, line, want);
        }
    }

    /// The char rows' two properties, on this form: a rule hovers whatever is wrong with the rest of the file, and a
    /// line that is no rule does not hover. A comment and a CRLF are no part of the rule.
    #[test]
    fn a_symbolic_rule_is_read_from_its_own_line() {
        let sum = symbolic_sum();
        let rule = "  if r1 == 0 -> goto pc7";
        let commented = format!("{rule} ; why");
        let broken = sum.replace("tapes rr", "tapes what").replace(rule, &commented).replace('\n', "\r\n");
        assert!(!crate::tm::parse_tm_file(&broken).has_machine(), "the fixture must really be broken");
        assert_line_hovers(&broken, &commented, "rule → pc7\nwhen `r1 == 0`\nthen goes to `pc7`");

        for not_a_rule in ["  if r1 == -> goto pc7", "  if r1 == 0 goto pc7", "  -> goto", "; if r1 == 0 -> goto pc7"] {
            let src = sum.replace(rule, not_a_rule);
            assert_eq!(tm(&src, sum.find(rule).expect("fixture holds it"), None), None, "{not_a_rule:?}");
        }
    }

    #[test]
    fn a_symbolic_state_name_hovers_with_how_many_rules_it_has() {
        // The `bogus` line in `ret` is no rule, so it does not count.
        let sum = symbolic_sum().replace("state ret:\n", "state ret: ; why\n  bogus\n");
        for (name, rules) in [("ret", "3 rules"), ("pc4", "2 rules"), ("pc0", "1 rule"), ("halt", "0 rules")] {
            let at = sum.find(&format!("state {name}:")).expect("fixture holds it") + "state ".len();
            let a = tm_with_nav(&sum, at).expect("a state answers");
            assert_eq!((text(&a), a.span), (format!("state {name}\n{rules}"), Span::new(at, at + name.len())));
        }
    }

    /// `state` lines whose name or `:` is still to be typed, or that have no space right after `state`. Such a line
    /// ends the state above it as a finished one does, so the rules below it are not counted as that state's. A
    /// symbolic file takes the tab of the last one for the space, and a char file refuses it.
    const HALF_TYPED_STATES: [&str; 9] = [
        "state",
        "state:",
        "state: accept",
        "state:accept",
        "state:new:",
        "state: new: accept",
        "state new",
        "state : accept",
        "state\tnew:",
    ];

    #[test]
    fn a_half_typed_state_line_ends_the_char_state_above_it() {
        let q1 = "state q1: accept\n";
        assert!(MACHINE.contains(q1), "{MACHINE}");
        let hovers = HALF_TYPED_STATES.map(|half| {
            let src = MACHINE.replace(q1, &format!("{half}\n  [a] -> write [a], move [S], goto q1\n{q1}"));
            let q0 = tm_with_nav(&src, src.find("q0:").expect("fixture holds it")).expect("a state answers");
            (half, text(&q0))
        });
        assert_eq!(hovers, HALF_TYPED_STATES.map(|half| (half, "state q0\n2 rules".to_string())));
    }

    #[test]
    fn a_half_typed_state_line_ends_the_symbolic_state_above_it() {
        let sum = symbolic_sum();
        assert!(sum.contains("state pc5:\n"), "{sum}");
        for half in HALF_TYPED_STATES {
            let src = sum.replace("state pc5:\n", &format!("{half}\n  -> goto pc7\nstate pc5:\n"));
            let pc4 = tm_with_nav(&src, src.find("pc4:").expect("fixture holds it")).expect("a state answers");
            assert_eq!(text(&pc4), "state pc4\n2 rules", "{half:?}");
        }
    }

    /// A file's lines are read in its own form, as its parser reads them, so a rule of the other form is no rule: it
    /// neither hovers nor counts.
    #[test]
    fn a_rule_of_the_other_form_does_not_hover() {
        let symbolic_rule = "  -> goto q1";
        let chars = MACHINE.replace("state q1", &format!("{symbolic_rule}\nstate q1"));
        assert_eq!(tm_with_nav(&chars, chars.find(symbolic_rule).expect("just written") + 2), None);
        let q0 = tm_with_nav(&chars, chars.find("q0:").expect("fixture holds it")).expect("a state answers");
        assert_eq!(text(&q0), "state q0\n2 rules");

        let char_rule = "  [a] -> write [b], move [R], goto pc7";
        let symbolic = symbolic_sum().replace("state pc7:\n", &format!("state pc7:\n{char_rule}\n"));
        assert_eq!(tm_with_nav(&symbolic, symbolic.find(char_rule).expect("just written") + 2), None);
        let pc7 = tm_with_nav(&symbolic, symbolic.find("pc7:").expect("fixture holds it")).expect("a state answers");
        assert_eq!(text(&pc7), "state pc7\n1 rule");
    }

    /// An `encoding` line that names no encoding, as while its word is being typed, does not say which form the file
    /// has, so each rule is read by its own shape. One that names an encoding settles the form.
    #[test]
    fn an_unfinished_encoding_leaves_each_rule_to_its_own_shape() {
        let state_hover = |src: &str, name: &str| {
            let at = src.find(&format!("state {name}:")).expect("fixture holds it") + "state ".len();
            text(&tm_with_nav(src, at).expect("a state answers"))
        };
        let rule = "  if r1 == 0 -> goto pc7";
        let char_rule = "  [a] -> write [b], move [R], goto pc7";
        // Only the symbolic form ends the word `state` at a `(`, so `pc7`'s rules end at one line in one form alone.
        let sum = symbolic_sum()
            .replace("state pc7:\n", &format!("state pc7:\n{char_rule}\n"))
            .replace("state pc8:", "state(pc8:");
        assert!(sum.contains("state(pc8:"), "{sum}");

        for unfinished in ["encoding", "encoding symb", "encoding bin", "encoding symbolic too", "encoding ; symbolic"]
        {
            let src = sum.replace("encoding symbolic", unfinished);
            assert_line_hovers(&src, rule, "rule → pc7\nwhen `r1 == 0`\nthen goes to `pc7`");
            assert_line_hovers(&src, char_rule, "rule → pc7\nreads `a`\nwrites `b`\nmoves right\nthen goes to `pc7`");
            for (name, rules) in [("ret", "3 rules"), ("pc0", "1 rule"), ("pc7", "2 rules"), ("halt", "0 rules")] {
                assert_eq!(state_hover(&src, name), format!("state {name}\n{rules}"), "{unfinished:?}");
            }
        }
        for named in ["encoding unary", "encoding binary ; symb"] {
            let src = sum.replace("encoding symbolic", named);
            assert_eq!(tm(&src, src.find(rule).expect("fixture holds it"), None), None, "{named:?}");
            assert_eq!(state_hover(&src, "pc7"), "state pc7\n1 rule", "{named:?}");
            assert_eq!(state_hover(&src, "ret"), "state ret\n0 rules", "{named:?}");
        }
    }

    const PROGRAM: &str = "\
result Nat
f:
    li\tr0, #1
    ret
";

    #[test]
    fn an_instruction_hovers_with_what_it_does_and_its_operand_roles() {
        let at = PROGRAM.find("li").expect("fixture holds it");
        let a = rxm(PROGRAM, at, None).expect("an instruction answers");
        let t = text(&a);
        assert!(t.contains("li"), "{t}");
        assert!(t.to_lowercase().contains("immediate"), "{t}");
        assert!(t.contains("destination"), "the operand roles are missing from {t}");
    }

    /// `g` is defined once (line 6, `g:`) and referenced twice — `jz`'s second operand (line 4) and
    /// `jmp`'s operand (line 5).
    const LABELED: &str = "result Nat\nf:\n\tli\tr0, #1\n\tjz\tr0, g\n\tjmp\tg\ng:\n\tret\n";

    #[test]
    fn a_label_hovers_with_where_it_is_defined() {
        // This fixture hovers a REFERENCE (`g`, used twice) and checks the actual LINE NUMBER its
        // definition (`g:`) sits on. Hovering a DEFINITION (`PROGRAM`'s `f:`) would not pin the location:
        // its title is `label f`, so `text(&a).contains('f')` passes off that title alone, with `lines`
        // never read.
        let g_line = LABELED.lines().position(|l| l == "g:").expect("fixture holds it") + 1;
        assert_eq!(g_line, 6, "fixture drifted under the test that assumes this");

        let at = LABELED.find("jz\tr0, g").map(|i| i + "jz\tr0, ".len()).expect("fixture holds it");
        let reference = rxm_with_nav(LABELED, at).expect("a reference answers");
        assert!(
            text(&reference).contains(&format!("line {g_line}")),
            "a reference must name where `g` is defined: {}",
            text(&reference)
        );

        let at = LABELED.find("g:\n").expect("fixture holds it");
        let definition = rxm_with_nav(LABELED, at).expect("a definition answers");
        assert!(text(&definition).contains("Defined here."), "{}", text(&definition));

        // The two arms answer differently; the `line {g_line}` assertion above is what pins the location.
        assert_ne!(text(&reference), text(&definition));
    }

    /// The title is the head as written, annotations and all, wherever the name is hovered.
    #[test]
    fn a_fn_name_hovers_with_its_written_head_on_a_call() {
        let src = "fn id<T>(x: T) -> T { x }\nid(1)\n";
        let call = src.rfind("id").expect("fixture holds it twice");
        let a = rxt_with_nav(src, call).expect("a call answers");
        assert_eq!(a.title, "fn id<T>(x: T) -> T");
        let decl = src.find("id").expect("fixture holds it");
        assert_eq!(rxt_with_nav(src, decl).expect("the declaration answers").title, "fn id<T>(x: T) -> T");
    }

    /// A type parameter answers as one, both where it is declared and where a type uses it.
    #[test]
    fn a_type_parameter_hovers_as_one() {
        let src = "fn id<T>(x: T) -> T { x }\nid(1)\n";
        let decl = src.find('T').expect("fixture holds it");
        let a = rxt_with_nav(src, decl).expect("the declaration answers");
        assert_eq!((a.title.as_str(), a.span), ("type parameter T", Span { start: decl, end: decl + 1 }));
        let used = src.find(": T").expect("fixture holds it") + 2;
        assert_eq!(rxt_with_nav(src, used).expect("a use answers").title, "type parameter T");
    }

    #[test]
    fn a_literal_in_a_pattern_hovers_as_one_in_an_expression() {
        let src = "fn c(n) { match n { 0 | 1 => 10, x if x > 10 => 20, _ => 30 } } [c(1), c(11), c(5)]";
        let at = src.find("0 |").unwrap();
        let a = rxt(src, at, None).expect("a pattern literal answers");
        assert_eq!(a.span, Span { start: at, end: at + 1 });
        assert!(text(&a).contains("Int"), "{}", text(&a));
        let src = "match 'c' { 'c' => 1, _ => 0 }";
        let at = src.rfind("'c'").unwrap();
        assert!(text(&rxt(src, at, None).expect("a char pattern answers")).contains("Char"));
    }

    #[test]
    fn an_enum_and_its_variants_hover_with_their_signatures() {
        let src = "enum Option<T> { None, Some(T) } let x: Option<Nat> = Option::Some(1); x";
        let at = |needle: &str, nth: usize| src.match_indices(needle).nth(nth).expect("present").0;
        let some = rxt_with_nav(src, at("Some", 1)).expect("hover on a path's variant");
        assert_eq!(text(&some), "Option::Some : (T) -> Option<T>\nA variant of `Option<T>`.");
        assert_eq!(&src[some.span.start..some.span.end], "Some");
        let none = rxt_with_nav(src, at("None", 0)).expect("hover on a declared variant");
        assert_eq!(text(&none), "Option::None : Option<T>\nA variant of `Option<T>`.");
        let ty = rxt_with_nav(src, at("Option", 1)).expect("hover on an annotation's type");
        assert_eq!(text(&ty), "enum Option<T>\nNone\nSome(T)");
    }

    /// The library's `Option`, which this program does not declare: at an annotation, a path's type, a
    /// path's variant and a pattern's, with its doc line and where it comes from.
    #[test]
    fn the_library_option_hovers_as_a_declared_enum_from_the_library() {
        let src = "let x: Option<Nat> = Option::Some(1); match x { Option::None => 0, Option::Some(n) => n }";
        let at = |needle: &str, nth: usize| src.match_indices(needle).nth(nth).expect("present").0;
        let head =
            "enum Option<T>\nNone\nSome(T)\nA value that may be missing: `None`, or `Some` of it.\nstandard library";
        for nth in 0..4 {
            let ty = rxt_with_nav(src, at("Option", nth)).expect("hover on the library's type");
            assert_eq!(text(&ty), head, "Option #{nth}");
            assert_eq!(&src[ty.span.start..ty.span.end], "Option");
        }
        let some = "Option::Some : (T) -> Option<T>\nA variant of `Option<T>`.\nstandard library";
        for nth in 0..2 {
            assert_eq!(text(&rxt_with_nav(src, at("Some", nth)).expect("hover on a path's variant")), some);
        }
        let none = rxt_with_nav(src, at("None", 0)).expect("hover on a pattern's variant");
        assert_eq!(text(&none), "Option::None : Option<T>\nA variant of `Option<T>`.\nstandard library");
    }

    /// A bare `Some` is an unbound value, not the variant: only a path reaches it.
    #[test]
    fn a_bare_variant_name_is_not_the_library_variant() {
        let src = "Some(1)";
        assert_eq!(rxt_with_nav(src, 0), None);
    }

    /// A program's own `Option` hovers as its own declaration, without the library's lines.
    #[test]
    fn a_programs_own_option_hovers_as_its_own() {
        let src = "enum Option { A } let x: Option = Option::A; x";
        let at = src.match_indices("Option").nth(1).expect("present").0;
        assert_eq!(text(&rxt_with_nav(src, at).expect("hover on the annotation")), "enum Option\nA");
    }

    #[test]
    fn hover_shows_inferred_int_or_nat_and_negated_literal() {
        let int_src = "let x = 5; x";
        let int_at = int_src.find('5').expect("fixture holds 5");
        let a = rxt(int_src, int_at, None).expect("hover on 5");
        assert_eq!(a.title, "Int");

        let nat_src = "let x: Nat = 5; x";
        let nat_at = nat_src.find('5').expect("fixture holds 5");
        let a = rxt(nat_src, nat_at, None).expect("hover on 5");
        assert_eq!(a.title, "Nat");

        let neg_src = "let x = -5; x";
        let neg_at = neg_src.find("-5").expect("fixture holds -5");
        let a = rxt(neg_src, neg_at, None).expect("hover on -5");
        assert_eq!(a.title, "Int");
        assert_eq!(a.span, Span::new(neg_at, neg_at + 2));
        let body = text(&a);
        assert!(body.contains("-5"), "{body}");
        assert!(body.contains("0xfffffffffffffffb"), "{body}");
    }
}
