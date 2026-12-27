//! Whether the `else` block of a `let` has Rust's type `!`, worked out from the tree as rustc works it out.
//!
//! `exits::always_exits` asks which code never runs, and the lowering and the dead-code warning read its answer. This
//! asks what type a block has, so an arm no value reaches still has to leave, and a value after an exit still counts.
//! It is stricter than rustc in rare forms, such as a `loop` left only by a `break` whose value leaves and a `for` whose
//! head leaves: `always_exits` is false of both, so nothing would lower them as code that leaves.
//!
//! rustc gives a name bound to an exit a type still open, which becomes `!` where nothing decides it. Here the name has
//! it only where one read is all the `else` block has of that name. A `mut`, a written type, an `@` and a second arm
//! with a pattern rule it out, for each could decide the type. An inner `else` and a closure's body see no such name.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use crate::ast::{BinOp, Block, Expr, MatchForm, Pattern, PatternKind, Stmt};
use crate::desugar::reads;
use crate::exits::{always_exits, block_always_exits, breaks_loop};
use crate::pattern::Sums;
use crate::span::Span;

/// What keeps an `else` block from having the type `!`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Some path runs past its end.
    Stays,
    /// This stands after an exit, and would have no value with a `;` after it.
    Follows(Span),
    /// This `while` or `for` stands after an exit. The language has no `;` after one.
    LoopFollows(Span),
    /// This holds an exit, and would have no value with a `;` after it.
    Holds(Span),
    /// This arm's body has a value, though no value of the `match` reaches it.
    DeadArm(Span),
}

/// What keeps `b` from the type `!`, if anything. `ended` is its `Stmt::LetElse::ended_ifs`.
pub(crate) fn fault(b: &Block, ended: &[Span], sums: &Sums) -> Option<Fault> {
    if !block_always_exits(b, sums) {
        return Some(Fault::Stays);
    }
    let mut walk = Walk::new(b, ended);
    let Type::Value { fault, .. } = walk.block(b).ty else { return None };
    fault.or_else(|| {
        // The innermost of the arms that hold one another ends first.
        let dead = walk.dead_arms.into_iter().filter(|(m, _)| always_exits(m, sums)).map(|(_, arm)| arm);
        Some(dead.min_by_key(|arm| (arm.end, Reverse(arm.start))).map_or(Fault::Stays, Fault::DeadArm))
    })
}

/// Those of `ended`, the `if`s with no `else` that end a block of `b` with a `;` after them, whose `;` matters:
/// without it `b` would lose the type `!`. Where `b` has another type, those that stand after an exit.
pub(crate) fn deciding_ifs(b: &Block, ended: Vec<Span>) -> Vec<Span> {
    if ended.is_empty() {
        return ended;
    }
    let mut walk = Walk::new(b, &ended);
    let keep = match walk.block(b).ty {
        Type::Never(ifs) | Type::Open(ifs) => ifs,
        Type::Value { .. } => walk.after_exit,
    };
    keep.into_iter().map(|i| ended[i]).collect()
}

/// The most types a tuple's parts are followed through. Each `let` can put the tuple before it in another, so with no
/// limit a run of them would take time in its square.
const MAX_PARTS: usize = 128;

/// The `;`s an answer rests on, each by its place in `Walk::ended`.
type Ifs = BTreeSet<usize>;

#[derive(Clone)]
enum Type {
    Never(Ifs),
    /// The open type of a name bound to an exit. It ends a block as `!` does, but reading the name does not leave.
    Open(Ifs),
    /// Any other type: what gives a block that leaves a value all the same, and the parts of a tuple.
    Value {
        fault: Option<Fault>,
        parts: Vec<Type>,
    },
}

impl Type {
    const VALUE: Self = Type::Value { fault: None, parts: Vec::new() };

    /// The type of an `if` or `match` with these two branches. Both have to be repaired, so a fault that a `;` inside
    /// one branch would end is none where the other has a value that no `;` ends.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Type::Never(a), Type::Never(b)) => Type::Never(&a | &b),
            (Type::Never(a) | Type::Open(a), Type::Never(b) | Type::Open(b)) => Type::Open(&a | &b),
            (Type::Never(_) | Type::Open(_), value) | (value, Type::Never(_) | Type::Open(_)) => value,
            (Type::Value { fault: a, parts: xs }, Type::Value { fault: b, parts: ys }) => {
                let parts =
                    if xs.len() == ys.len() { xs.into_iter().zip(ys).map(|(x, y)| x.or(y)).collect() } else { vec![] };
                Type::Value { fault: a.filter(|_| b.is_some()), parts }
            }
        }
    }

    /// The type of a name bound to a value of this one, whose fault is told where the value stands.
    fn bound(&self) -> Self {
        match self {
            Type::Never(ifs) | Type::Open(ifs) => Type::Open(ifs.clone()),
            Type::Value { parts, .. } => Type::Value { fault: None, parts: parts.clone() },
        }
    }

    /// A tuple of `parts`, which are kept only where one of them says anything, and no more than `MAX_PARTS` in all.
    fn tuple(parts: Vec<Self>) -> Self {
        let says = parts.iter().any(|part| !part.is_plain());
        let few = parts.iter().map(Type::size).sum::<usize>() <= MAX_PARTS;
        Type::Value { fault: None, parts: if says && few { parts } else { Vec::new() } }
    }

    fn is_plain(&self) -> bool {
        matches!(self, Type::Value { parts, .. } if parts.is_empty())
    }

    fn size(&self) -> usize {
        match self {
            Type::Never(_) | Type::Open(_) => 1,
            Type::Value { parts, .. } => 1 + parts.iter().map(Type::size).sum::<usize>(),
        }
    }
}

/// What an expression or block does: whether some part that always runs leaves, and its type.
struct Flow {
    leaves: Option<Ifs>,
    ty: Type,
}

impl Flow {
    fn exit() -> Self {
        Flow { leaves: Some(Ifs::new()), ty: Type::Never(Ifs::new()) }
    }

    fn value(leaves: Option<Ifs>) -> Self {
        Flow { leaves, ty: Type::VALUE }
    }
}

/// Whether one part or the other leaves, resting on as few `;`s as it can.
fn either(a: Option<Ifs>, b: Option<Ifs>) -> Option<Ifs> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.len() < a.len() { b } else { a }),
        (a, b) => a.or(b),
    }
}

fn both(a: Option<Ifs>, b: Option<Ifs>) -> Option<Ifs> {
    Some(&a? | &b?)
}

struct Walk<'a> {
    whole: &'a Block,
    ended: HashMap<Span, usize>,
    /// The names in scope bound to an exit or to a tuple with one in it, and those that hide one, innermost last.
    names: Vec<(&'a str, Type)>,
    /// How often `whole` reads each name, counted once a name is bound to an exit.
    reads: Option<HashMap<&'a str, usize>>,
    after_exit: Ifs,
    /// Each `match` written with an arm that does not leave, and the body of its first such arm.
    dead_arms: Vec<(&'a Expr, Span)>,
}

impl<'a> Walk<'a> {
    fn new(whole: &'a Block, ended: &[Span]) -> Self {
        let ended = ended.iter().enumerate().map(|(i, span)| (*span, i)).collect();
        Walk { whole, ended, names: Vec::new(), reads: None, after_exit: Ifs::new(), dead_arms: Vec::new() }
    }

    fn block(&mut self, b: &'a Block) -> Flow {
        let scope = self.names.len();
        let mut leaves = None;
        let mut left_before_last = false;
        for s in &b.stmts {
            left_before_last = leaves.is_some();
            let by = self.stmt(s);
            leaves = either(leaves, by);
        }
        let mut ty = Type::VALUE;
        // What still gives the block a value once it has left.
        let mut last = None;
        if let Some(tail) = b.tail.as_deref() {
            left_before_last = leaves.is_some();
            let flow = self.expr(tail);
            leaves = either(leaves, flow.leaves);
            last = matches!(flow.ty, Type::Value { fault: None, .. }).then_some(tail.span());
            ty = flow.ty;
        } else if let Some(ifs) = &leaves {
            ty = Type::Never(ifs.clone());
            match b.stmts.last() {
                Some(Stmt::While { span, .. } | Stmt::For { span, .. } | Stmt::ForEach { span, .. }) => {
                    ty = Type::Value { fault: Some(Fault::LoopFollows(*span)), parts: Vec::new() };
                }
                Some(Stmt::Expr(e)) if e.is_open_if() => {
                    if let Some(&i) = self.ended.get(&e.span()) {
                        self.after_exit.insert(i);
                        ty = Type::Never(ifs | &Ifs::from([i]));
                    } else {
                        ty = Type::VALUE;
                        last = Some(e.span());
                    }
                }
                _ => {}
            }
        }
        if let (Some(at), Some(_), Type::Value { fault, .. }) = (last, &leaves, &mut ty) {
            *fault = Some(if left_before_last { Fault::Follows(at) } else { Fault::Holds(at) });
        }
        self.names.truncate(scope);
        Flow { leaves, ty }
    }

    /// Whether `s` leaves. A closure or `fn` owns the exits inside it, and a loop's body may not run.
    fn stmt(&mut self, s: &'a Stmt) -> Option<Ifs> {
        match s {
            Stmt::Let { name, value, ty, mutable, .. } => {
                let flow = self.expr(value);
                self.name(name, if ty.is_none() && !mutable { flow.ty.bound() } else { Type::VALUE });
                flow.leaves
            }
            Stmt::LetPat { pattern, value, .. } => self.bind_value(pattern, value),
            Stmt::LetElse { pattern, value, .. } => self.bind_value(pattern, value),
            Stmt::Expr(e) | Stmt::Assert { cond: e, .. } | Stmt::Assign { value: e, .. } => self.expr(e).leaves,
            Stmt::Fn { name, .. } => {
                self.name(name, Type::VALUE);
                None
            }
            _ => None,
        }
    }

    fn bind_value(&mut self, pattern: &'a Pattern, value: &'a Expr) -> Option<Ifs> {
        let flow = self.expr(value);
        self.bind(pattern, &flow.ty);
        flow.leaves
    }

    /// Bring the names of `p`, matched against a value of type `ty`, into scope.
    fn bind(&mut self, p: &'a Pattern, ty: &Type) {
        match (&p.kind, ty) {
            (PatternKind::Binding(name), _) => self.name(name, ty.bound()),
            (PatternKind::Tuple(ps), Type::Value { parts, .. }) if ps.len() == parts.len() => {
                for (p, ty) in ps.iter().zip(parts) {
                    self.bind(p, ty);
                }
            }
            _ => p.bindings().into_iter().for_each(|(name, _)| self.name(name, Type::VALUE)),
        }
    }

    /// Most programs bind no name to an exit, and then there is none to look up. Another read of the name, whichever
    /// binding it is of, may decide the type.
    fn name(&mut self, name: &'a str, ty: Type) {
        if ty.is_plain() {
            if !self.names.is_empty() {
                self.names.push((name, ty));
            }
            return;
        }
        let reads = self.reads.get_or_insert_with(|| reads(self.whole));
        let once = reads.get(name).is_none_or(|&n| n == 1);
        self.names.push((name, if once { ty } else { Type::VALUE }));
    }

    /// Recursive over nested positions, so the parser's `MAX_PARSE_DEPTH` bounds it; `operands` takes a long chain.
    fn expr(&mut self, e: &'a Expr) -> Flow {
        match e {
            Expr::Break { .. } | Expr::Continue { .. } | Expr::Return { .. } | Expr::Fail { .. } => Flow::exit(),
            Expr::Loop { body, .. } if !breaks_loop(body) => Flow::exit(),
            Expr::Block { block, .. } => self.block(block),
            Expr::If { cond, then_blk, else_blk, else_if, .. } => {
                let head = self.expr(cond).leaves;
                let found = self.block(then_blk);
                match else_blk {
                    None => Flow::value(head),
                    Some(else_blk) => {
                        // An `else if` is no block of its own: no `;` can go after the nested `if` alone.
                        let missed = match else_blk.tail.as_deref() {
                            Some(nested) if *else_if => self.expr(nested),
                            _ => self.block(else_blk),
                        };
                        let leaves = either(head, both(found.leaves, missed.leaves));
                        Flow { leaves, ty: found.ty.or(missed.ty) }
                    }
                }
            }
            Expr::Match { scrutinee, arms, form, .. } => {
                let head = self.expr(scrutinee);
                // Two patterns share the value's type, and one may decide it for a name in the other.
                let patterns = arms.iter().filter(|arm| arm.pattern.kind != PatternKind::Wildcard).count();
                let bound = if patterns > 1 { &Type::VALUE } else { &head.ty };
                let mut stays = None;
                let mut all: Option<Flow> = None;
                for arm in arms {
                    let scope = self.names.len();
                    self.bind(&arm.pattern, bound);
                    let body = self.expr(&arm.body);
                    self.names.truncate(scope);
                    if body.leaves.is_none() {
                        stays = stays.or(Some(arm.body.span()));
                    }
                    all = Some(match all {
                        Some(all) => Flow { leaves: both(all.leaves, body.leaves), ty: all.ty.or(body.ty) },
                        None => body,
                    });
                }
                if !matches!(form, MatchForm::IfLet(_)) {
                    self.dead_arms.extend(stays.map(|arm| (e, arm)));
                }
                let all = all.unwrap_or(Flow::value(None));
                Flow { leaves: either(head.leaves, all.leaves), ty: all.ty }
            }
            Expr::Var { name, .. } => {
                let bound = self.names.iter().rev().find(|(n, _)| n == name);
                Flow { leaves: None, ty: bound.map_or(Type::VALUE, |(_, ty)| ty.clone()) }
            }
            Expr::Not { operand, .. } => {
                let flow = self.expr(operand);
                if matches!(flow.ty, Type::Never(_)) { flow } else { Flow::value(flow.leaves) }
            }
            Expr::Tuple { items, .. } => {
                let (mut leaves, mut parts) = (None, Vec::with_capacity(items.len()));
                for item in items {
                    let flow = self.expr(item);
                    leaves = either(leaves, flow.leaves);
                    parts.push(flow.ty.bound());
                }
                Flow { leaves, ty: Type::tuple(parts) }
            }
            Expr::Project { recv, index, .. } => {
                let Flow { leaves, ty } = self.expr(recv);
                let part = match &ty {
                    Type::Value { parts, .. } => usize::try_from(*index).ok().and_then(|k| parts.get(k)),
                    Type::Never(_) | Type::Open(_) => None,
                };
                Flow { leaves, ty: part.cloned().unwrap_or(Type::VALUE) }
            }
            // The right side runs only when the left does not decide the answer.
            Expr::Binary { op: BinOp::And | BinOp::Or, lhs, .. } => {
                let mut first = lhs;
                while let Expr::Binary { op: BinOp::And | BinOp::Or, lhs, .. } = first.as_ref() {
                    first = lhs;
                }
                Flow::value(self.expr(first).leaves)
            }
            _ => {
                let (mut leaves, mut work) = (None, operands(e));
                while let Some(e) = work.pop() {
                    let inner = operands(e);
                    if inner.is_empty() {
                        leaves = either(leaves, self.expr(e).leaves);
                    }
                    work.extend(inner);
                }
                Flow::value(leaves)
            }
        }
    }
}

/// The parts of `e` where each one always runs and none decides its type; none for any other expression.
fn operands(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Binary { op: BinOp::And | BinOp::Or, .. } => Vec::new(),
        Expr::Binary { lhs, rhs, .. }
        | Expr::Range { start: lhs, end: rhs, .. }
        | Expr::Cons { head: lhs, tail: rhs, .. } => vec![lhs, rhs],
        Expr::List { items, .. } => items.iter().collect(),
        Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
            std::iter::once(recv.as_ref()).chain(args).collect()
        }
        Expr::Field { recv, .. }
        | Expr::Neg { operand: recv, .. }
        | Expr::Cast { operand: recv, .. }
        | Expr::Annotated { operand: recv, .. } => vec![recv],
        Expr::RecordLit { fields, base, .. } => fields.iter().map(|f| &f.value).chain(base.as_deref()).collect(),
        _ => Vec::new(),
    }
}
