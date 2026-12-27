//! rxC's own tree to the shared one. Lowering never fails and reports nothing: every check is the parser's, and
//! what it refused is already marked so in the tree.
//!
//! A program is a run of functions, its value a call of `main()`. That call stands at the end of `main`'s written
//! name with no width, so the binder can tell it from a written one. The declarations stand before the functions,
//! and what could not be read after them, so that neither splits the run.
//!
//! A character is its code, an `Expr::Nat`, and a string the list of its characters' codes, with no terminating zero.
//! `c ? a : b` is an `if` whose blocks hold only a tail, so only the chosen value runs. A use of an enumerator is
//! `Expr::IntConst`, its value already known.
//!
//! Each statement maps onto a redextape one: a declaration is an immutable `let` for each name, which
//! `mutability::mark_assigned_mutable` later marks when an assignment reaches it, `if` and a block are expression
//! statements whose blocks have no tail, `for (init; cond; step)` is `StepLoop`, and so is
//! `do body while (cond);`, marked to run its body first. A `switch` is a `Match` with an arm for each section.

use super::tree::{
    Block, Body, Constant, ConstantKind, Decl, Declarator, Designator, EnumBody, Enumerator, Expr, Facts, ForInit,
    Function, Item, LabelKind, Link, Member, RecordTy, Section, Simple, Stmt, StmtKind, StrPart, StructBody, Type,
    TypeKind, Typedef, TypedefFate, TypedefTarget, UnaryOp, Unit,
};
use crate::ast::{
    self, FieldInit, IntConstItem, MatchArm, MatchForm, Param, Pattern, PatternKind, TypeExpr, TypeExprKind, TypeParam,
};
use crate::language::Language;
use crate::span::Span;
use std::collections::HashMap;

pub(super) struct Lower<'a> {
    pub src: &'a str,
    pub facts: &'a Facts,
    /// Where the result is only asked how control leaves it, or where a statement before the first label stands:
    /// the answers for each `switch` already closed, by where it starts. One is lowered to a stand-in that gives
    /// the same answers and has the `switch`'s own span, so `unit` runs with `None`.
    pub closed: Option<&'a HashMap<usize, Exits>>,
}

/// How control leaves a `switch`: what `exits::falls_through` and `exits::step_loop_exits_on_first_turn` ask of one
/// inside another statement. `exits::step_loop_skips_step` asks for a `continue` alone, which this does not tell.
#[derive(Clone, Copy)]
pub(super) struct Exits {
    /// Some path reaches the statement after it.
    pub falls_through: bool,
    /// Some path is a `break` or `continue` of a loop around it.
    pub to_loop: bool,
}

impl Lower<'_> {
    // Items.

    /// The whole program. It has no value where no `main` was read, or where the first one takes parameters, even
    /// if a later one takes none.
    pub fn unit(&self, unit: &Unit) -> ast::Program {
        let mut stmts = Vec::new();
        for item in unit.items.iter().chain(&unit.skipped) {
            self.item(item, &mut stmts);
        }
        // Stable, so the functions and the errors keep the order they are in.
        stmts.sort_by_key(|s| match s {
            ast::Stmt::Fn { .. } => (1, 0),
            ast::Stmt::Error { .. } => (2, 0),
            declaration => (0, declaration.span().start),
        });
        let main = unit.items.iter().find_map(|item| match item {
            Item::Fn(f) if self.text(f.name) == "main" => Some(f),
            _ => None,
        });
        let tail = main.filter(|f| f.params.is_empty()).map(|f| {
            let at = Span::new(f.name.end, f.name.end);
            let callee = Box::new(ast::Expr::Var { name: "main".to_string(), span: at });
            Box::new(ast::Expr::Call { callee, args: Vec::new(), span: at })
        });
        let block = ast::Block { stmts, tail, span: Span::new(0, self.src.len()) };
        ast::Program { block, language: Language::C, curried: false }
    }

    /// `item` onto `out`: a `typedef` can declare two things, or none.
    fn item(&self, item: &Item, out: &mut Vec<ast::Stmt>) {
        let read = match item {
            Item::Enum(e) => self.int_consts(e.body.tag, &e.body, e.span),
            Item::Struct(s) => self.record_type(s.tag, &s.body, s.span),
            Item::Typedef(t) => {
                self.typedef(t, out);
                return;
            }
            Item::Fn(f) => self.function(f),
            Item::Error { span } => ast::Stmt::Error { span: *span },
        };
        out.push(read);
    }

    fn int_consts(&self, name: Option<Span>, body: &EnumBody, span: Span) -> ast::Stmt {
        let item = |&Enumerator { name, value, span }: &Enumerator| IntConstItem {
            name: self.text(name).to_string(),
            name_span: name,
            value,
            span,
        };
        let name = name.map(|name| (self.text(name).to_string(), name));
        ast::Stmt::IntConsts { name, items: body.items.iter().map(item).collect(), span }
    }

    fn record_type(&self, name: Span, body: &StructBody, span: Span) -> ast::Stmt {
        let mut fields = Vec::new();
        for Member { ty, names } in &body.members {
            fields.extend(names.iter().enumerate().map(|(i, name)| self.param(*name, Some(self.ty_of(ty, i, *name)))));
        }
        let (name, name_span) = (self.text(name).to_string(), name);
        ast::Stmt::RecordType { name, name_span, type_params: Vec::new(), fields, span }
    }

    fn typedef(&self, t: &Typedef, out: &mut Vec<ast::Stmt>) {
        match &t.target {
            TypedefTarget::Type(ty) => out.extend(self.alias(t, self.ty(ty))),
            TypedefTarget::Struct { tag, body } => {
                self.typedef_body(t, *tag, body.span, |name, span| self.record_type(name, body, span), out);
            }
            TypedefTarget::Enum(b) => {
                self.typedef_body(t, b.tag, b.span, |name, span| self.int_consts(Some(name), b, span), out);
            }
        }
    }

    /// The name of `t` as an alias of `target`: an error where it was refused, and nothing where it is `target`'s
    /// own.
    fn alias(&self, t: &Typedef, target: TypeExpr) -> Option<ast::Stmt> {
        match self.facts.typedefs.get(&t.name.start) {
            None => {
                let name = self.text(t.name).to_string();
                Some(ast::Stmt::TypeAlias { name, name_span: t.name, target, span: t.span })
            }
            Some(TypedefFate::SameTag) => None,
            Some(TypedefFate::Refused) => Some(ast::Stmt::Error { span: t.span }),
        }
    }

    /// `t` where it writes a `struct` or `enum` over `body`, which `declare` makes of a name and a span. One with no
    /// tag takes the typedef's name as its own. One with a `tag` is declared as it would be alone, with the
    /// typedef's name beside it.
    fn typedef_body(
        &self,
        t: &Typedef,
        tag: Option<Span>,
        body: Span,
        declare: impl Fn(Span, Span) -> ast::Stmt,
        out: &mut Vec<ast::Stmt>,
    ) {
        let Some(tag) = tag else {
            let refused = self.facts.typedefs.contains_key(&t.name.start);
            out.push(if refused { ast::Stmt::Error { span: t.span } } else { declare(t.name, t.span) });
            return;
        };
        // The tag's declaration already mentions it, so the typedef's own mention takes no width.
        let name_span = Span::new(tag.end, tag.end);
        let kind = TypeExprKind::Named { name: self.text(tag).to_string(), name_span, args: Vec::new() };
        let alias = self.alias(t, TypeExpr { kind, span: Span::new(body.start, tag.end) });
        // Alone, the tag's declaration is the whole of what is written.
        out.push(declare(tag, if alias.is_some() { body } else { t.span }));
        out.extend(alias);
    }

    fn function(&self, f: &Function) -> ast::Stmt {
        ast::Stmt::Fn {
            starts_run: false,
            name: self.text(f.name).to_string(),
            params: f.params.iter().map(|p| self.param(p.name, Some(self.ty(&p.ty)))).collect(),
            body: self.block(&f.body),
            name_span: f.name,
            span: f.span,
            type_params: f.type_param.iter().map(|t| TypeParam { name: self.text(*t).to_string(), span: *t }).collect(),
            ret: Some(self.ty(&f.ret)),
        }
    }

    fn param(&self, name: Span, ty: Option<TypeExpr>) -> Param {
        Param { name: self.text(name).to_string(), span: name, ty, pattern: None }
    }

    // Types.

    pub fn ty(&self, ty: &Type) -> TypeExpr {
        self.placed(ty, &|span| span)
    }

    /// The type of `name`, the `i`th of the names that `ty` stands before. One after the first writes no type of its
    /// own, so its type is `ty` again at no width, the span holding one mention of it.
    fn ty_of(&self, ty: &Type, i: usize, name: Span) -> TypeExpr {
        if i == 0 { self.ty(ty) } else { self.placed(ty, &|_| Span::new(name.start, name.start)) }
    }

    /// `ty` with each span where `place` puts it. Recursive over the written type, bounded by the parser's
    /// `MAX_PARSE_DEPTH`.
    fn placed(&self, ty: &Type, place: &dyn Fn(Span) -> Span) -> TypeExpr {
        let named = |name: &str, name_span, args| TypeExprKind::Named {
            name: name.to_string(),
            name_span: place(name_span),
            args,
        };
        let kind = match &ty.kind {
            TypeKind::Nat => named("Nat", ty.span, Vec::new()),
            TypeKind::Int => named("Int", ty.span, Vec::new()),
            // `char` and a typedef's name stay as written: typeck reads them through, and hover writes them back.
            TypeKind::Char => named("char", ty.span, Vec::new()),
            TypeKind::Name => named(self.text(ty.span), ty.span, Vec::new()),
            TypeKind::Bool => named("Bool", ty.span, Vec::new()),
            TypeKind::List { word, item } => named("List", *word, vec![self.placed(item, place)]),
            TypeKind::Struct { tag } | TypeKind::Enum { tag } => named(self.text(*tag), *tag, Vec::new()),
            TypeKind::Refused => TypeExprKind::Infer,
        };
        TypeExpr { kind, span: place(ty.span) }
    }

    // Statements.

    /// No tail: a C block has no value.
    fn block(&self, b: &Block) -> ast::Block {
        ast::Block { stmts: self.stmts(&b.stmts), tail: None, span: b.span }
    }

    fn stmts(&self, stmts: &[Stmt]) -> Vec<ast::Stmt> {
        let mut out = Vec::new();
        for s in stmts {
            self.stmt(s, &mut out);
        }
        out
    }

    /// The statements of a `switch` section. A `;` there is an empty block rather than nothing: it is a
    /// statement, so a `break;` before it is not the section's last.
    pub fn section(&self, section: &Section) -> Vec<ast::Stmt> {
        let mut out = Vec::new();
        for s in &section.stmts {
            match s.kind {
                StmtKind::Empty => out.push(block_stmt(ast::Block { stmts: Vec::new(), tail: None, span: s.span })),
                _ => self.stmt(s, &mut out),
            }
        }
        out
    }

    /// `s` onto `out`: an empty `;` adds none, and a declaration one for each name. Recursive over the tree,
    /// bounded by the parser's `MAX_PARSE_DEPTH`. As in `expr`, helpers keep this frame small.
    fn stmt(&self, s: &Stmt, out: &mut Vec<ast::Stmt>) {
        let span = s.span;
        let read = match &s.kind {
            StmtKind::Empty => return,
            StmtKind::Decl(d) => {
                self.decl(d, Some(span.end), out);
                return;
            }
            StmtKind::Block(b) => block_stmt(self.block(b)),
            StmtKind::If { cond, then, other } => self.if_else(span.start, cond, then, other.as_ref()),
            StmtKind::While { cond, body } => self.while_loop(span.start, cond, body),
            StmtKind::For { init, cond, step, body } => {
                self.for_loop(span.start, init.as_deref(), cond.as_ref(), step.as_deref(), body)
            }
            StmtKind::Do { body, cond } => self.do_loop(body, cond, span),
            StmtKind::Switch { scrutinee, sections, close } => match self.closed.and_then(|c| c.get(&span.start)) {
                Some(exits) => stand_in(*exits, span),
                None => self.switch(scrutinee, sections, *close, span),
            },
            StmtKind::Return(value) => {
                let value = value.as_ref().map(|e| Box::new(self.expr(e)));
                ast::Stmt::Expr(ast::Expr::Return { value, span })
            }
            StmtKind::Break => ast::Stmt::Expr(ast::Expr::Break { label: None, value: None, span }),
            StmtKind::Continue => ast::Stmt::Expr(ast::Expr::Continue { label: None, span }),
            StmtKind::Simple(simple) => self.simple(simple, Some(span.end)),
            StmtKind::Error => ast::Stmt::Error { span },
        };
        out.push(read);
    }

    /// A statement without braces is alone in a block of its own.
    fn body(&self, body: &Body) -> ast::Block {
        let s = match body {
            Body::Block(b) => return self.block(b),
            Body::Bare(s) => s,
        };
        let stmts = self.stmts(std::slice::from_ref(s));
        let span = around(&stmts, s.span.start);
        ast::Block { stmts, tail: None, span }
    }

    /// The span ends with the last body's, so before the `;` of a body that is an expression without braces.
    fn if_else(&self, start: usize, cond: &Expr, then: &Body, other: Option<&Body>) -> ast::Stmt {
        let then_blk = self.body(then);
        let else_blk = other.map(|b| self.body(b));
        let span = Span::new(start, else_blk.as_ref().unwrap_or(&then_blk).span.end);
        let cond = Box::new(self.expr(cond));
        ast::Stmt::Expr(ast::Expr::If { cond, then_blk, else_blk, else_if: false, span })
    }

    fn while_loop(&self, start: usize, cond: &Expr, body: &Body) -> ast::Stmt {
        let body = self.body(body);
        ast::Stmt::While { label: None, cond: self.expr(cond), span: Span::new(start, body.span.end), body }
    }

    fn for_loop(
        &self,
        start: usize,
        init: Option<&ForInit>,
        cond: Option<&Expr>,
        step: Option<&Simple>,
        body: &Body,
    ) -> ast::Stmt {
        let mut first = Vec::new();
        match init {
            Some(ForInit::Decl(d)) => self.decl(d, None, &mut first),
            Some(ForInit::Simple(s)) => first.push(self.simple(s, None)),
            None => {}
        }
        let cond = cond.map(|e| self.expr(e));
        let step = step.map(|s| Box::new(self.simple(s, None)));
        let body = self.body(body);
        let span = Span::new(start, body.span.end);
        ast::Stmt::StepLoop { init: first, cond, step, body, span, body_first: false }
    }

    fn do_loop(&self, body: &Body, cond: &Expr, span: Span) -> ast::Stmt {
        let (body, cond) = (self.body(body), Some(self.expr(cond)));
        ast::Stmt::StepLoop { init: Vec::new(), cond, step: None, body, span, body_first: true }
    }

    /// One `Let` for each name, in order, so each value sees the names before it. `end` is where the `;` ends, which
    /// the last `Let` runs through; a clause of a `for` has none.
    fn decl(&self, d: &Decl, end: Option<usize>, out: &mut Vec<ast::Stmt>) {
        for (i, Declarator { name, value }) in d.names.iter().enumerate() {
            let start = if i == 0 { d.start } else { name.start };
            let end = end.filter(|_| i + 1 == d.names.len()).unwrap_or(value.span().end);
            out.push(ast::Stmt::Let {
                name: self.text(*name).to_string(),
                mutable: false,
                value: self.expr(value),
                name_span: *name,
                span: Span::new(start, end),
                ty: Some(self.ty_of(&d.ty, i, *name)),
            });
        }
    }

    /// `x++` is `x += 1`, the `1` at the operator. An expression's span never holds its `;`, which ends at
    /// `end` as in `decl`.
    fn simple(&self, s: &Simple, end: Option<usize>) -> ast::Stmt {
        let (target, path, op, value, written) = match s {
            Simple::Expr(e) => return ast::Stmt::Expr(self.expr(e)),
            Simple::Assign { target, path, op, value } => {
                (*target, path, *op, self.expr(value), target.merge(value.span()))
            }
            Simple::Step { op, op_span, target, path } => {
                let one = ast::Expr::Nat { value: 1, span: *op_span };
                (*target, path, Some(*op), one, op_span.merge(*target).merge(*path.last().unwrap_or(target)))
            }
        };
        ast::Stmt::Assign {
            target: self.text(target).to_string(),
            path: path.iter().map(|member| self.param(*member, None)).collect(),
            value,
            op,
            target_span: target,
            span: Span::new(written.start, end.unwrap_or(written.end)),
        }
    }

    /// The arms stand in source order but for the first `default`, which goes last, as a `Match` tries them in
    /// order. With no `default` the last is one that does nothing, of no width just before the `}`.
    pub fn switch(&self, scrutinee: &Expr, sections: &[Section], close: Span, span: Span) -> ast::Stmt {
        let mut arms = Vec::new();
        let mut default = None;
        for arm in sections.iter().filter_map(|s| self.arm(s)) {
            if default.is_none() && matches!(arm.pattern.kind, PatternKind::Wildcard) {
                default = Some(arm);
            } else {
                arms.push(arm);
            }
        }
        arms.push(default.unwrap_or_else(|| {
            let at = Span::new(close.start, close.start);
            match_arm(Pattern { kind: PatternKind::Wildcard, span: at }, Vec::new(), at, at)
        }));
        let scrutinee = Box::new(self.expr(scrutinee));
        ast::Stmt::Expr(ast::Expr::Match { scrutinee, arms, form: MatchForm::Switch, span })
    }

    /// `None` where every label was refused. The `break;` that ends a section is dropped, as an arm never runs
    /// into the next, but the body's span holds it.
    fn arm(&self, section: &Section) -> Option<MatchArm> {
        let (first, last) = (section.labels.first()?, section.labels.last()?);
        let pattern = self.pattern(section)?;
        let mut stmts = self.section(section);
        let body = around(&stmts, last.colon.end);
        if matches!(stmts.last(), Some(ast::Stmt::Expr(ast::Expr::Break { .. }))) {
            stmts.pop();
        }
        Some(match_arm(pattern, stmts, body, first.kw.merge(body)))
    }

    /// Any value at the `default` of a section that has one, or else each value its labels give.
    fn pattern(&self, section: &Section) -> Option<Pattern> {
        let mut values = Vec::new();
        for label in &section.labels {
            match &label.kind {
                LabelKind::Default => return Some(Pattern { kind: PatternKind::Wildcard, span: label.kw }),
                LabelKind::Case(value) => values.push(self.constant(value)),
                LabelKind::Refused => {}
            }
        }
        if values.len() > 1 {
            let span = values[0].span.merge(values[values.len() - 1].span);
            return Some(Pattern { kind: PatternKind::Or(values), span });
        }
        values.pop()
    }

    fn constant(&self, c: &Constant) -> Pattern {
        let kind = match c.kind {
            ConstantKind::Number(value) => PatternKind::Nat(value),
            ConstantKind::Negative(value) => PatternKind::Int(value),
            ConstantKind::Char(c) => PatternKind::Nat(u64::from(u32::from(c))),
            ConstantKind::Name => {
                let name = self.text(c.span).to_string();
                PatternKind::IntConst { value: self.facts.consts[&name].value, name }
            }
        };
        Pattern { kind, span: c.span }
    }

    // Expressions.

    /// Recursive over the tree, which nests up to eight deep in each of the `MAX_PARSE_DEPTH` levels the parser
    /// counts: a call, six levels of operator, and a `?:`, charged only once the condition that holds them is
    /// read. A helper builds each variant that holds more than its span and a value, so that this frame holds none
    /// of their temporaries.
    fn expr(&self, e: &Expr) -> ast::Expr {
        match e {
            Expr::Number { value, span } => ast::Expr::Nat { value: *value, span: *span },
            Expr::Bool { value, span } => ast::Expr::Bool { value: *value, span: *span },
            Expr::Char { value: Some(c), span } => code(*c, *span),
            Expr::Char { value: None, span } => ast::Expr::Error { span: *span },
            Expr::Str { parts, span } => string(parts, *span),
            Expr::Name { span } => self.name(*span),
            Expr::Call { name, args, span } => self.call(*name, args, *span),
            Expr::Fields { base, names, .. } => self.fields(base, names),
            Expr::List { items, span } => self.list(items, *span),
            Expr::Record { ty, open, fields, span } => self.record(ty, *open, fields, *span),
            Expr::Unary { op, operand, span } => self.unary(op, operand, *span),
            Expr::Binary { first, rest, .. } => self.binary(first, rest),
            Expr::Cond { cond, then, other, span } => self.cond(cond, then, other, *span),
        }
    }

    fn name(&self, span: Span) -> ast::Expr {
        let name = self.text(span).to_string();
        match self.facts.consts.get(&name).filter(|c| c.from <= span.start) {
            Some(c) => ast::Expr::IntConst { name, value: c.value, span },
            None => ast::Expr::Var { name, span },
        }
    }

    fn call(&self, name: Span, args: &[Expr], span: Span) -> ast::Expr {
        let callee = ast::Expr::Var { name: self.text(name).to_string(), span: name };
        ast::Expr::Call { callee: Box::new(callee), args: self.exprs(args), span }
    }

    /// One node a member, each from the start of the base through its own name.
    fn fields(&self, base: &Expr, names: &[Span]) -> ast::Expr {
        let mut e = self.expr(base);
        for name in names {
            let span = base.span().merge(*name);
            e = ast::Expr::Field { recv: Box::new(e), name: self.text(*name).to_string(), name_span: *name, span };
        }
        e
    }

    fn list(&self, items: &[Expr], span: Span) -> ast::Expr {
        ast::Expr::List { items: self.exprs(items), span }
    }

    fn exprs(&self, es: &[Expr]) -> Vec<ast::Expr> {
        es.iter().map(|e| self.expr(e)).collect()
    }

    /// Where the source does not write the struct's own name, `name_span` has no width, so that navigation finds
    /// no mention of the struct there.
    fn record(&self, ty: &RecordTy, open: usize, fields: &[Designator], span: Span) -> ast::Expr {
        let name = self.facts.records[&open].clone();
        let (name_span, written) = match *ty {
            RecordTy::Context => (Span::new(open, open), None),
            RecordTy::Struct { tag } => (tag, None),
            // The typedef is named as the struct's tag is, or names an untagged one.
            RecordTy::Alias(alias) if self.text(alias) == name => (alias, None),
            RecordTy::Alias(alias) => {
                let kind =
                    TypeExprKind::Named { name: self.text(alias).to_string(), name_span: alias, args: Vec::new() };
                (Span::new(alias.start, alias.start), Some(TypeExpr { kind, span: alias }))
            }
        };
        let field = |f: &Designator| FieldInit {
            name: self.text(f.name).to_string(),
            name_span: f.name,
            value: self.expr(&f.value),
            shorthand: false,
        };
        let fields = fields.iter().map(field).collect();
        ast::Expr::RecordLit { name, name_span, fields, base: None, written, span }
    }

    fn unary(&self, op: &UnaryOp, operand: &Expr, span: Span) -> ast::Expr {
        let operand = Box::new(self.expr(operand));
        match *op {
            UnaryOp::Not => ast::Expr::Not { operand, span },
            UnaryOp::Neg => ast::Expr::Neg { operand, span },
            UnaryOp::Cast(target) => ast::Expr::Cast { target, operand, span },
        }
    }

    /// One node a link, leaning left, each from the start of the first operand through its own.
    fn binary(&self, first: &Expr, rest: &[Link]) -> ast::Expr {
        let mut lhs = self.expr(first);
        for Link { op, operand } in rest {
            let span = first.span().merge(operand.span());
            lhs = ast::Expr::Binary { op: *op, lhs: Box::new(lhs), rhs: Box::new(self.expr(operand)), span };
        }
        lhs
    }

    fn cond(&self, cond: &Expr, then: &Expr, other: &Expr, span: Span) -> ast::Expr {
        ast::Expr::If {
            cond: Box::new(self.expr(cond)),
            then_blk: self.tail(then),
            else_blk: Some(self.tail(other)),
            else_if: false,
            span,
        }
    }

    /// A block that holds nothing but the value `e`.
    fn tail(&self, e: &Expr) -> ast::Block {
        ast::Block { stmts: Vec::new(), tail: Some(Box::new(self.expr(e))), span: e.span() }
    }

    fn text(&self, span: Span) -> &str {
        &self.src[span.start..span.end]
    }
}

fn block_stmt(block: ast::Block) -> ast::Stmt {
    let span = block.span;
    ast::Stmt::Expr(ast::Expr::Block { block: Box::new(block), span })
}

/// `{ if (…) continue; return; }`, each statement only where `exits` has its path. A `break` reaches the loop as
/// well as a `continue` does, but the parser's `switch_breaks` would report it.
fn stand_in(exits: Exits, span: Span) -> ast::Stmt {
    let mut stmts = Vec::new();
    if exits.to_loop {
        let then_blk =
            ast::Block { stmts: vec![ast::Stmt::Expr(ast::Expr::Continue { label: None, span })], tail: None, span };
        let cond = Box::new(ast::Expr::Error { span });
        stmts.push(ast::Stmt::Expr(ast::Expr::If { cond, then_blk, else_blk: None, else_if: false, span }));
    }
    if !exits.falls_through {
        stmts.push(ast::Stmt::Expr(ast::Expr::Return { value: None, span }));
    }
    block_stmt(ast::Block { stmts, tail: None, span })
}

/// From the first of `stmts` through the last, or no width at `at` where there is none.
fn around(stmts: &[ast::Stmt], at: usize) -> Span {
    match (stmts.first(), stmts.last()) {
        (Some(first), Some(last)) => first.span().merge(last.span()),
        _ => Span::new(at, at),
    }
}

/// An arm that runs `stmts`, a block over `body`.
fn match_arm(pattern: Pattern, stmts: Vec<ast::Stmt>, body: Span, span: Span) -> MatchArm {
    let block = Box::new(ast::Block { stmts, tail: None, span: body });
    MatchArm { pattern, guard: None, body: ast::Expr::Block { block, span: body }, span }
}

fn code(c: char, span: Span) -> ast::Expr {
    ast::Expr::Nat { value: u64::from(u32::from(c)), span }
}

/// Each character's code at the source that spells it. One refused part refuses the whole, as no list would be
/// what is written.
fn string(parts: &[StrPart], span: Span) -> ast::Expr {
    let read: Option<Vec<_>> = parts.iter().map(|part| part.chars.as_deref()).collect();
    match read {
        Some(parts) => {
            ast::Expr::List { items: parts.into_iter().flatten().map(|(c, span)| code(*c, *span)).collect(), span }
        }
        None => ast::Expr::Error { span },
    }
}

#[cfg(test)]
mod tests {
    use super::super::parser;
    use crate::ast::{Expr, Program, Stmt};
    use crate::span::Span;
    use std::fmt::Debug;

    fn parse(src: &str) -> Program {
        parser::parse(src).program.expect("a tree")
    }

    /// What `span` covers, or where it has no width, a `^` between the characters on either side.
    fn covered(src: &str, span: Span) -> String {
        if span.start < span.end {
            return src[span.start..span.end].to_string();
        }
        let (before, after) = src.split_at(span.start);
        before.chars().next_back().into_iter().chain(['^']).chain(after.chars().next()).collect()
    }

    /// Each span in `tree` with the node that has it, `Let`, or `Let name_span` where it is not the whole node's.
    /// They are in the order of the tree's fields. Read from the `Debug` text, which leaves out no field.
    fn spans(src: &str, tree: &impl Debug) -> Vec<(String, String)> {
        let text = format!("{tree:#?}");
        let mut lines = text.lines().map(str::trim);
        let (mut nodes, mut field, mut out) = (Vec::new(), "", Vec::new());
        while let Some(line) = lines.next() {
            if line.starts_with('}') {
                nodes.pop();
            }
            if let Some((name, _)) = line.split_once(": ") {
                field = name;
            }
            let Some(node) = line.strip_suffix(" {").and_then(|line| line.rsplit(": ").next()) else { continue };
            nodes.push(node);
            if node == "Span" {
                let mut offset = || {
                    let (_, n) = lines.next()?.trim_end_matches(',').split_once(": ")?;
                    n.parse().ok()
                };
                let span = Span::new(offset().expect("a start"), offset().expect("an end"));
                let node = nodes[nodes.len() - 2];
                let label = if field == "span" { node.to_string() } else { format!("{node} {field}") };
                out.push((label, covered(src, span)));
            }
        }
        out
    }

    /// A source, and what each span of the nodes named covers in it.
    type Row = (&'static str, &'static [(&'static str, &'static [&'static str])]);

    /// Compares only the nodes that `want` names, so a wrong span of any other in `tree` passes.
    fn assert_spans(src: &str, tree: &impl Debug, want: &[(&str, &[&str])]) {
        let all = spans(src, tree);
        for (node, want) in want {
            let found: Vec<_> = all.iter().filter(|(name, _)| name == node).map(|(_, text)| text).collect();
            assert_eq!(found, *want, "the spans of each `{node}` in: {src}");
        }
    }

    /// `rows` hold statements of `main`.
    fn assert_statement_spans(rows: &[Row]) {
        for (body, want) in rows {
            let types = "enum e { A }; struct s { nat x; }; typedef struct s p; typedef struct { nat y; } q;";
            let src = format!("{types} nat main() {{ {body} }}");
            let program = parse(&src);
            let Some(Stmt::Fn { body, .. }) = program.block.stmts.last() else { panic!("no function in: {src}") };
            assert_spans(&src, &body.stmts, want);
        }
    }

    /// `rows` hold whole programs.
    fn assert_program_spans(rows: &[Row]) {
        for (src, want) in rows {
            assert_spans(src, &parse(src), want);
        }
    }

    /// Parentheses are outside the span of what they hold, so a node that ends with them has its own rule for the
    /// `)`: `!` leaves it out, `-` and a cast hold it.
    #[test]
    fn each_expression_spans_what_it_is_written_as() {
        assert_statement_spans(&[
            ("x = a - b + c;", &[("Binary", &["a - b", "a - b + c"])]),
            ("x = (a - b) * c;", &[("Binary", &["a - b", "a - b) * c"])]),
            ("x = a.b.c;", &[("Field", &["a.b", "a.b.c"]), ("Field name_span", &["b", "c"])]),
            ("x = (a).b;", &[("Field", &["a).b"])]),
            ("x = true;", &[("Bool", &["true"])]),
            ("x = !(a);", &[("Not", &["!(a"])]),
            ("x = -(a);", &[("Neg", &["-(a)"])]),
            ("x = (int)(a);", &[("Cast", &["(int)(a)"])]),
            ("x = a ? b : c;", &[("If", &["a ? b : c"]), ("Block", &["b", "c"])]),
            ("x = (a) ? (b) : (c);", &[("If", &["a) ? (b) : (c"]), ("Block", &["b", "c"])]),
            // The parser's own span of a run or a member, which only what holds one shows.
            ("x = !(a - (b));", &[("Not", &["!(a - (b"]), ("Binary", &["a - (b"])]),
            ("x = !(a - b - c);", &[("Not", &["!(a - b - c"])]),
            ("x = !a.b && !a.b.c;", &[("Not", &["!a.b", "!a.b.c"])]),
            ("x = (a).b + c;", &[("Binary", &["a).b + c"])]),
            ("x = f(a);", &[("Call", &["f(a)"]), ("Var", &["f", "a"])]),
            ("x = {'a', 1};", &[("List", &["{'a', 1}"]), ("Nat", &["'a'", "1"])]),
            (r#"x = "a\n" "c";"#, &[("List", &[r#""a\n" "c""#]), ("Nat", &["a", r"\n", "c"])]),
            (r#"x = "ab" "\q";"#, &[("Error", &[r#""ab" "\q""#]), ("Nat", &[])]),
            ("x = '';", &[("Error", &["''"])]),
            (
                "struct s v = {.x = 1};",
                &[
                    ("RecordLit", &["{.x = 1}"]),
                    ("RecordLit name_span", &[" ^{"]),
                    ("FieldInit name_span", &["x"]),
                    ("TypeExpr", &["struct s"]),
                ],
            ),
            (
                "list<struct s> v = {{.x = 1}, {.x = 2}};",
                &[("List", &["{{.x = 1}, {.x = 2}}"]), ("RecordLit", &["{.x = 1}", "{.x = 2}"])],
            ),
            (
                "x = (struct s){.x = 1};",
                &[("RecordLit", &["(struct s){.x = 1}"]), ("RecordLit name_span", &["s"]), ("TypeExpr", &[])],
            ),
            // The struct's own name is `s`, and the literal says it by another.
            (
                "x = (p){.x = 1};",
                &[
                    ("RecordLit", &["(p){.x = 1}"]),
                    ("RecordLit name_span", &["(^p"]),
                    ("TypeExpr", &["p"]),
                    ("Named name_span", &["p"]),
                ],
            ),
            ("x = (q){.y = 1};", &[("RecordLit name_span", &["q"]), ("TypeExpr", &[])]),
        ]);
    }

    /// The span of a statement holds its `;`, but for an expression's, so an `if` or a loop without braces can end
    /// before one.
    #[test]
    fn each_statement_spans_what_it_is_written_as() {
        assert_statement_spans(&[
            ("a;", &[("Var", &["a"])]),
            ("{ f(); }", &[("Block", &["{ f(); }", "{ f(); }"])]),
            ("nat *a = 1;", &[("Error", &["nat *a = 1;"])]),
            // Nothing stands where the body should, so its error has no width.
            ("if (a)", &[("If", &["if (a) "]), ("Error", &[" ^}"])]),
            (
                "while (a) { break; continue; return; return b; }",
                &[("Break", &["break;"]), ("Continue", &["continue;"]), ("Return", &["return;", "return b;"])],
            ),
            // A later name writes no type, so its type has no width.
            (
                "list<struct s> a = {}, b = {};",
                &[
                    ("Let", &["list<struct s> a = {}", "b = {};"]),
                    ("Let name_span", &["a", "b"]),
                    ("TypeExpr", &["struct s", "list<struct s>", " ^b", " ^b"]),
                    ("Named name_span", &["list", "s", " ^b", " ^b"]),
                ],
            ),
            ("const nat a = 1;", &[("Let", &["const nat a = 1;"]), ("TypeExpr", &["nat"])]),
            // A refused type is left to inference, over every word of it.
            ("unsigned long a = 1;", &[("TypeExpr", &["unsigned long"]), ("Named name_span", &[])]),
            ("string a = {};", &[("TypeExpr", &["string"]), ("Named name_span", &[])]),
            ("nat a = (b), c = (d);", &[("Let", &["nat a = (b", "c = (d);"])]),
            ("a.b += 1;", &[("Assign", &["a.b += 1;"]), ("Assign target_span", &["a"]), ("Param", &["b"])]),
            ("a.b++;", &[("Assign", &["a.b++;"]), ("Assign target_span", &["a"]), ("Nat", &["++"])]),
            ("--a.b;", &[("Assign", &["--a.b;"]), ("Assign target_span", &["a"]), ("Nat", &["--"])]),
            ("if (a) { f(); }", &[("If", &["if (a) { f(); }"]), ("Block", &["{ f(); }"])]),
            (
                "if (a) f(); else if (b) g();",
                &[("If", &["if (b) g()", "if (a) f(); else if (b) g()"]), ("Block", &["f()", "g()", "if (b) g()"])],
            ),
            ("while (a) ;", &[("While", &["while (a) "]), ("Block", &[" ^;"])]),
            ("while (a) (f());", &[("While", &["while (a) (f()"]), ("Block", &["f()"])]),
            ("while (a) nat b = 1, c = 2;", &[("Block", &["nat b = 1, c = 2;"])]),
            (
                "for (nat i = 0, j = 1; i < j; ++i) f();",
                &[
                    ("StepLoop", &["for (nat i = 0, j = 1; i < j; ++i) f()"]),
                    ("Let", &["nat i = 0", "j = 1"]),
                    ("Assign", &["++i"]),
                    ("Block", &["f()"]),
                ],
            ),
            (
                "for (i = 0; ; i += 1) i = 2;",
                &[("StepLoop", &["for (i = 0; ; i += 1) i = 2;"]), ("Assign", &["i = 0", "i += 1", "i = 2;"])],
            ),
            ("for (nat i = (a); ; i += (b)) { }", &[("Let", &["nat i = (a"]), ("Assign", &["i += (b"])]),
            ("for (; ; ++a.b.c) { }", &[("Assign", &["++a.b.c"]), ("Param", &["b", "c"])]),
            ("for (; ; a.b++) { }", &[("Assign", &["a.b++"])]),
            ("do f(); while (a);", &[("StepLoop", &["do f(); while (a);"]), ("Block", &["f()"])]),
        ]);
    }

    /// `else_if` is for an `if` that is the value of its `else`. This one is a statement there.
    #[test]
    fn an_else_if_is_an_else_that_holds_an_if() {
        let program = parse("nat main() { if (1) ; else if (2) ; }");
        let Some(Stmt::Fn { body, .. }) = program.block.stmts.first() else { panic!("no function") };
        let Some(Stmt::Expr(Expr::If { else_blk: Some(other), else_if, .. })) = body.stmts.first() else {
            panic!("no `if` with an `else`: {:?}", body.stmts)
        };
        assert!(!else_if);
        assert!(other.tail.is_none() && matches!(other.stmts[..], [Stmt::Expr(Expr::If { .. })]), "{other:?}");
    }

    /// The arms are in source order but for the first `default`, or the arm added where there is none, which stands
    /// last. An arm's body holds the `break;` that lowering drops, and each body is a block twice over: the
    /// expression's and its own.
    #[test]
    fn each_arm_of_a_switch_spans_its_section() {
        assert_statement_spans(&[
            (
                "switch (a) { case 1: f(); break; case 2: case 3: }",
                &[
                    ("Match", &["switch (a) { case 1: f(); break; case 2: case 3: }"]),
                    ("MatchArm", &["case 1: f(); break;", "case 2: case 3:", " ^}"]),
                    ("Pattern", &["1", "2", "3", "2: case 3", " ^}"]),
                    ("Block", &["f(); break;", "f(); break;", ":^ ", ":^ ", " ^}", " ^}"]),
                    ("Break", &[]),
                ],
            ),
            (
                "switch (a) { default: ; case 4: f(); break; case 5: default: g(); }",
                &[
                    ("MatchArm", &["case 4: f(); break;", "case 5: default: g()", "default: ;"]),
                    ("Pattern", &["4", "default", "default"]),
                    ("Block", &["f(); break;", "f(); break;", "g()", "g()", ";", ";", ";", ";"]),
                ],
            ),
            // No arm where each label was refused.
            ("switch (a) { case b: f(); break; case 1: ; }", &[("MatchArm", &["case 1: ;", " ^}"])]),
            // An arm starts at its first label, and its pattern at the first that was not refused.
            (
                "switch (a) { case b: case 1: case c: case 2: ; }",
                &[
                    ("MatchArm", &["case b: case 1: case c: case 2: ;", " ^}"]),
                    ("Pattern", &["1", "2", "1: case c: case 2", " ^}"]),
                ],
            ),
            (
                "switch (a) { case -1: case 'a': case A: ; }",
                &[("Pattern", &["-1", "'a'", "A", "-1: case 'a': case A", " ^}"])],
            ),
            // A `:` that is missing stands after the last token taken.
            ("switch (a) { case 1 }", &[("MatchArm", &["case 1", " ^}"]), ("Block", &["1^ ", "1^ ", " ^}", " ^}"])]),
            (
                "switch (a) { case 1 2: }",
                &[("MatchArm", &["case 1 2:", " ^}"]), ("Block", &[":^ ", ":^ ", " ^}", " ^}"])],
            ),
        ]);
    }

    #[test]
    fn each_item_spans_what_it_is_written_as() {
        assert_program_spans(&[
            (
                "enum e { A, B = 2 };",
                &[
                    ("IntConsts", &["enum e { A, B = 2 };"]),
                    ("IntConsts name", &["e"]),
                    ("IntConstItem", &["A", "B = 2"]),
                    ("IntConstItem name_span", &["A", "B"]),
                ],
            ),
            (
                "struct s { nat a, b; };",
                &[
                    ("RecordType", &["struct s { nat a, b; };"]),
                    ("RecordType name_span", &["s"]),
                    ("Param", &["a", "b"]),
                    ("TypeExpr", &["nat", " ^b"]),
                ],
            ),
            // A refused qualifier stands before the type, and starts the function.
            (
                "static bool f(nat a) { return a; }",
                &[
                    ("Fn", &["static bool f(nat a) { return a; }"]),
                    ("Fn name_span", &["f"]),
                    ("Param", &["a"]),
                    ("TypeExpr", &["nat", "bool"]),
                ],
            ),
            (
                "enum e { A }; typedef nat t; nat f(int a, char b, bool c, t d, list<enum e> g) { return 1; }",
                &[
                    ("Param", &["a", "b", "c", "d", "g"]),
                    ("TypeExpr", &["nat", "int", "char", "bool", "t", "enum e", "list<enum e>", "nat"]),
                    ("Named name_span", &["nat", "int", "char", "bool", "t", "list", "e", "nat"]),
                ],
            ),
            // The call of `main` and the whole program.
            (
                " nat main() { return 1; } ",
                &[("Call", &["n^("]), ("Var", &["n^("]), ("Block", &["{ return 1; }", " nat main() { return 1; } "])],
            ),
            // A `}` that is missing stands after the last token, not at the end of the file.
            (
                "nat f() { switch (a) { case 1: ; ",
                &[
                    ("Fn", &["nat f() { switch (a) { case 1: ;"]),
                    ("Match", &["switch (a) { case 1: ;"]),
                    ("MatchArm", &["case 1: ;", ";^ "]),
                ],
            ),
        ]);
    }

    /// Through its `;` or `}` where it has one, and not into what stands after.
    #[test]
    fn a_refused_item_is_one_error_over_all_of_it() {
        assert_program_spans(&[
            ("struct { nat a; };", &[("Error", &["struct { nat a; };"])]),
            ("enum e { A = x, B };", &[("Error", &["enum e { A = x, B };"])]),
            ("nat f(nat a);", &[("Error", &["nat f(nat a);"])]),
            ("f { } g { }", &[("Error", &["f { }", "g { }"])]),
            ("nat f() { return 1; } } ", &[("Error", &["}"])]),
            ("#define a 1\nnat g = 2\n#define b 3\n", &[("Error", &["#define a 1", "nat g = 2", "#define b 3"])]),
        ]);
    }

    /// An enumerator whose value is refused still has one, and the next counts on from it.
    #[test]
    fn a_refused_enumerator_has_a_value() {
        let src =
            r"enum { A = 9223372036854775808, B = -9223372036854775809, C = 9223372036854775807, D, E = '\q', F };";
        let program = parse(src);
        let Some(Stmt::IntConsts { items, .. }) = program.block.stmts.first() else { panic!("no `enum`") };
        let values: Vec<_> = items.iter().map(|item| item.value).collect();
        assert_eq!(values, [i64::MAX, i64::MIN, i64::MAX, i64::MAX, 0, 1]);
    }

    /// A type past the nesting cap is left to inference as a refused word is, so type checking looks up no name for
    /// it.
    #[test]
    fn a_type_past_the_nesting_cap_names_nothing() {
        let deepest = crate::parser::MAX_PARSE_DEPTH - 1;
        let chain: String = (1..=deepest).map(|n| format!("typedef list<t{}> t{n}; ", n - 1)).collect();
        let src = format!("typedef nat t0; {chain}nat main() {{ t{deepest} x = {{}}; }}");
        let program = parse(&src);
        let Some(Stmt::Fn { body, .. }) = program.block.stmts.last() else { panic!("no `main`") };
        assert_spans(&src, &body.stmts, &[("TypeExpr", &[&format!("t{deepest}")]), ("Named name_span", &[])]);
    }

    /// No span shows these, and each has another value that only another front-end gives.
    #[test]
    fn the_tree_is_marked_as_rxc_s() {
        let src = "struct s { nat x; }; nat main() { struct s v = {.x = 1}; switch (v.x) { default: ; } return 1; }";
        let tree = format!("{:?}", parse(src));
        for field in ["language: C, curried: false", "shorthand: false", "form: Switch"] {
            assert!(tree.contains(field), "`{field}` in {tree}");
        }
    }

    /// A `typedef` declares its name as an alias, as the type itself where that has no other name, or not at all:
    /// where the name is the tag's already, or was refused. Its tag is declared whatever becomes of the name.
    #[test]
    fn a_typedef_declares_its_name_and_its_tag() {
        assert_program_spans(&[
            (
                "typedef nat t;",
                &[("TypeAlias", &["typedef nat t;"]), ("TypeAlias name_span", &["t"]), ("TypeExpr", &["nat"])],
            ),
            ("struct s { nat a; }; typedef struct s s;", &[("TypeAlias", &[]), ("Error", &[])]),
            ("enum { t }; typedef nat t;", &[("TypeAlias", &[]), ("Error", &["typedef nat t;"])]),
            // With a tag. The alias mentions it at no width, as the declaration does so already.
            (
                "typedef struct s { nat a; } t;",
                &[
                    ("RecordType", &["struct s { nat a; }"]),
                    ("RecordType name_span", &["s"]),
                    ("TypeAlias", &["typedef struct s { nat a; } t;"]),
                    ("TypeAlias name_span", &["t"]),
                    ("TypeExpr", &["struct s", "nat"]),
                    ("Named name_span", &["s^ ", "nat"]),
                ],
            ),
            (
                "typedef enum e { A } t;",
                &[
                    ("IntConsts", &["enum e { A }"]),
                    ("IntConsts name", &["e"]),
                    ("TypeAlias", &["typedef enum e { A } t;"]),
                    ("TypeExpr", &["enum e"]),
                    ("Named name_span", &["e^ "]),
                ],
            ),
            (
                "typedef struct s { nat a; } s;",
                &[
                    ("RecordType", &["typedef struct s { nat a; } s;"]),
                    ("RecordType name_span", &["s"]),
                    ("TypeAlias", &[]),
                    ("Error", &[]),
                ],
            ),
            (
                "enum { t }; typedef struct s { nat a; } t;",
                &[
                    ("RecordType", &["struct s { nat a; }"]),
                    ("TypeAlias", &[]),
                    ("Error", &["typedef struct s { nat a; } t;"]),
                ],
            ),
            // With none.
            (
                "typedef struct { nat a; } t;",
                &[
                    ("RecordType", &["typedef struct { nat a; } t;"]),
                    ("RecordType name_span", &["t"]),
                    ("TypeAlias", &[]),
                ],
            ),
            (
                "typedef enum { A } t;",
                &[("IntConsts", &["typedef enum { A } t;"]), ("IntConsts name", &["t"]), ("TypeAlias", &[])],
            ),
            (
                "enum { t }; typedef struct { nat a; } t;",
                &[("RecordType", &[]), ("Error", &["typedef struct { nat a; } t;"])],
            ),
        ]);
    }

    /// Declarations by where they start, then functions, then what could not be read as the parser came to it: what
    /// a broken item hides comes last, though it starts before some of the rest.
    #[test]
    fn declarations_stand_before_functions_and_errors_after() {
        let src = "nat f() { return 1; } union u typedef nat a, b; union v enum { A }; nat g = 1; struct w; \
                   typedef struct s { nat x; } t; union y typedef nat c, d; nat main() { return A; }";
        let program = parse(src);
        let found: Vec<_> = program.block.stmts.iter().map(|s| covered(src, s.span())).collect();
        assert_eq!(
            found,
            [
                "enum { A };",
                // The alias starts at its `typedef`, before the `struct`.
                "typedef struct s { nat x; } t;",
                "struct s { nat x; }",
                "nat f() { return 1; }",
                "nat main() { return A; }",
                "union u typedef nat a, b;",
                "union v enum { A };",
                "nat g = 1;",
                "struct w;",
                "union y typedef nat c, d;",
                "typedef nat a, b;",
                "typedef nat c, d;",
            ]
        );
    }

    /// An `enum` is read before the functions, so its names are constants above it too. The `{` that the second
    /// program leaves open hides the `enum` until `f` has been read, so there its name is a variable in `f`.
    #[test]
    fn an_enumerator_holds_from_where_the_parser_read_it() {
        for (src, uses) in [
            ("nat f() { return A; } enum { A = 3 }; nat main() { return A; }", ["IntConst", "IntConst"]),
            ("nat f() { return A; x = {1; } enum { A = 3 }; nat main() { return A; }", ["Var", "IntConst"]),
        ] {
            let program = parse(src);
            let found = spans(src, &program).into_iter().filter(|(_, text)| text == "A").map(|(node, _)| node);
            let declared = ["IntConstItem name_span"];
            assert_eq!(found.collect::<Vec<_>>(), declared.into_iter().chain(uses).collect::<Vec<_>>(), "{src}");
        }
    }

    /// A library file's function takes the first `T` it writes, in its head or its body, and not one that the item
    /// before it wrote.
    #[test]
    fn a_library_function_s_type_parameter_is_its_first_t() {
        let src = "T k = 1; nat g() { return 1; } nat f(nat n) { list<T> a = {}; T b = n; return n; } \
                   list<T> h(T x) { return {x}; }";
        let written: Vec<_> = src.match_indices('T').map(|(at, _)| at).collect();
        let program = parser::parse_library(src).program.expect("a tree");
        let found: Vec<_> = program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Fn { name, type_params, .. } => {
                    Some((name.as_str(), type_params.iter().map(|t| t.span.start).collect::<Vec<_>>()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(found, [("g", vec![]), ("f", vec![written[1]]), ("h", vec![written[3]])]);
    }

    /// The first `main` is the program's, even where it takes parameters, which is refused, and a later one takes
    /// none.
    #[test]
    fn a_program_calls_its_first_main() {
        let end = "nat main".len();
        for (src, called) in [
            ("nat main() { return 1; } nat main() { return 2; }", Some(end)),
            ("nat main() { return 1; } nat main(nat a) { return a; }", Some(end)),
            ("nat main(nat a) { return a; } nat main() { return 2; }", None),
            ("nat f() { return 1; }", None),
        ] {
            let tail = parse(src).block.tail;
            assert_eq!(tail.as_deref().map(Expr::span), called.map(|at| Span::new(at, at)), "{src}");
        }
    }
}
