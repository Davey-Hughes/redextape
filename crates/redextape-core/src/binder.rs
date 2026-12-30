//! Which binding each name in a `.rxt` document refers to.
//!
//! `.tm` and `.rxm` resolve a name by looking it up in a flat table, which `NameIndex::link` does
//! for both. `.rxt` names are SCOPED: an occurrence resolves to a binding, and in
//! `let x = 1; let x = x + 1;` the two `x`es on the second line resolve to different ones. So this
//! is a pass and not a lookup.
//!
//! **Iterative, and the guarantee it cannot borrow is the reason.** `lints.rs`'s `check` walks the
//! same surface tree recursively, and its module doc records that this is safe only because it
//! runs AFTER typechecking has added no error-severity diagnostic — so
//! `MAX_TYPE_DEPTH` has already rejected anything nested deeper than a recursive walk survives.
//! Navigation runs BEFORE typechecking, on a tree that may not typecheck and may not have parsed
//! completely either (parse recovery). It cannot borrow that gate, and what it would buy is not a
//! diagnostic: a recursive walk over adversarial nesting is an uncatchable native stack overflow
//! that takes the editor's server process with it. The front-ends build left-nested
//! `Binary`/`Call`/`Method` chains up to roughly `MAX_TOKENS`/2 deep — `ast.rs`'s hand-written
//! iterative `Drop` exists for exactly those — so the depth is reachable from ordinary source.
//! `desugar.rs`'s `free_member_refs` already walks this scoping shape over an explicit worklist;
//! this follows it rather than reinventing it.
//!
//! **The resolution rules are the typechecker's, not a second reading of the grammar.** A jump
//! that disagrees with `typeck` is wrong rather than merely different, so each rule below names
//! the function it copies: `TyEnv::lookup`'s reverse scan for shadowing, `infer_stmt`'s `Let` arm
//! for a value that cannot see its own binding, `infer_block_inner` and `infer_fn_run` for the
//! mutually-recursive run, and `infer_stmt`'s `Assign` arm for a target that is a reference. One
//! divergence: `typeck` seeds its environment from `prelude::type_env()` (`nil`, `cons`, `head`,
//! `tail`, `is_empty`), and this pass starts from an empty chain. The binder's scope is therefore
//! a strict subset of typeck's, so this can never produce a WRONG jump — a builtin resolves to
//! nothing here, which is the right answer for a name with no definition in the source.

use crate::Span;
use crate::ast::{
    Block, ExitLabel, Expr, Label, MatchForm, Param, Pattern, PatternKind, Program, Stmt, TypeExpr, TypeExprKind,
    TypeParam, Variant, crossed, fn_run_at,
};
use crate::language::{Language, ParseFor};
use crate::nav::{DefKind, NameIndex};
use crate::prelude::BUILTIN_TYPES;
use crate::ty::{HEADER_TYPE_NAMES, Ty};
use crate::typeck::{NodeTypes, TypedSite};
use std::collections::{HashMap, HashSet};

/// One binding in the shadow chain: `(enclosing scope, the name it binds, the event that defines
/// it)`. Scopes live in a flat arena addressed by index, and `ROOT` is an index no slot can have.
///
/// **PERSISTENT AND NEVER POPPED, WHICH IS WHAT LETS THE WALK BE OUT OF ORDER.** A mutable
/// push/pop scope stack needs the walk to visit in tree order; a worklist does not, so each work
/// item carries its own scope index instead. `free_member_refs`'s `Shadow` is the same structure
/// with one field fewer.
///
/// The fourth field is the binding's namespace. A type parameter and a value may share a name, as in
/// `fn f<x>(x: x)`, and each occurrence resolves only among bindings of its own namespace.
type Scope<'a> = (usize, &'a str, usize, Ns);
const ROOT: usize = usize::MAX;

/// Which kind of name a binding introduces: a value (`let`, `fn`, a parameter), a type (a declared
/// type parameter or a declared type) or a loop's label. Variants and fields are reached through their type, and a
/// built-in type name binds nothing here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ns {
    Value,
    Type,
    Label,
}

/// One name occurrence, before it has an index. `Ref`'s `def` is an EVENT id, not an occurrence
/// index: occurrences are numbered only once the events are in source order.
enum Ev<'a> {
    Def { name: &'a str, span: Span, kind: DefKind, extent: Option<Span> },
    Ref { name: &'a str, span: Span, def: Option<usize> },
}

/// Worklist item. `Expr` and `Block` are mutually recursive, so one type is not enough — the same
/// reason `ast.rs`'s iterative `Drop` carries three.
enum Work<'a> {
    E(&'a Expr, usize),
    B(&'a Block, usize),
}

#[derive(Default)]
struct Binder<'a> {
    chain: Vec<Scope<'a>>,
    events: Vec<Ev<'a>>,
    /// Each declared type's definition event, by name: what a path, a struct literal or a struct pattern
    /// names, through no scope. The checker refuses one of the wrong kind there, such as an `enum` written as
    /// a struct pattern, and the name still leads to its declaration.
    declared: HashMap<&'a str, usize>,
    /// Every name a type parameter has had so far (`resolve_type`).
    type_param_names: HashSet<&'a str>,
    /// Each declared `enum`'s variants, with their definition events.
    enums: HashMap<&'a str, HashMap<&'a str, usize>>,
    /// Each declared `struct`'s fields' definition events, by record and field name: a field is found through
    /// its record's type, not through any scope.
    fields: HashMap<(&'a str, &'a str), usize>,
    /// The checker's record type at each field read and path segment (`TypedSite::Field`), inferred on the
    /// recovered tree, and only for a program that declares a `struct`: no other has a field to find.
    types: NodeTypes,
    /// The event of each assignment's target, in walk order.
    assigned: Vec<usize>,
    /// Each rxC enumerator's definition event, by name: a use names its value, through no scope.
    int_consts: HashMap<&'a str, usize>,
    /// The library types the program sees (`library::types_for`): an annotation naming one that nothing
    /// in scope binds is an unresolved mention, as a path through it is.
    library_types: HashSet<&'static str>,
    /// The type names the language itself has, which no file declares.
    built_in_types: HashSet<&'static str>,
    /// Every record field written as its name alone, a label and a variable at one span: the index holds the
    /// variable, and `rename` writes the label out.
    shorthands: Vec<Span>,
    /// `Reading`'s lists of names that the index leaves out.
    unknown: Vec<Span>,
    refused: Vec<Span>,
    /// The name completion put in the source (`cursor`), and where the walk first met it.
    wanted: Option<&'a str>,
    met: Option<(Place, usize)>,
}

/// Every name written in one `.rxt` document, each reference pointed at the binding it resolves
/// to. `None` when the document was never parsed.
///
/// Built from `parse_for_nav`, never `parse` or `parse_full`: those answer `None` for exactly the
/// broken files navigation is worth most on. `parse_for_nav` rather than the test-only
/// `parse_recovering` because the two disagree in one case — above `MAX_TOKENS`, where
/// `parse_recovering` answers an empty tree and this must not answer an empty index, since an
/// empty index is the claim that the document contains no names.
#[must_use]
pub fn nav_rxt(src: &str) -> Option<NameIndex> {
    nav(Language::Redextape, src)
}

/// `nav_rxt` for `src` written in `language`, through the dispatcher's `ParseFor::Nav`, which keeps
/// `parse_for_nav`'s answer for redextape. `None` when the parser cannot recover a tree.
#[must_use]
pub fn nav(language: Language, src: &str) -> Option<NameIndex> {
    read(language, src).map(|reading| reading.index)
}

/// What `rename` reads of a text: its names, and what the index cannot say of them.
#[derive(Default)]
pub(crate) struct Reading {
    pub index: NameIndex,
    /// Every shorthand field a literal or a pattern writes, in source order.
    pub shorthands: Vec<Span>,
    /// Each written name of a type that neither the file nor the language declares, and each label and each name read or
    /// stored after a `.` that no declared field answers.
    pub unknown: Vec<Span>,
    /// The name of each type declaration that is refused, for its place or for a name already taken, and its
    /// variants' names, and each variant or field that repeats one of its own declaration: written as definitions,
    /// they define nothing.
    pub refused: Vec<Span>,
}

/// `nav`, with the rest of a `Reading`.
pub(crate) fn read(language: Language, src: &str) -> Option<Reading> {
    let (program, _diags) = language.parse(src, ParseFor::Nav);
    let program = program?;
    let mut b = Binder::default();
    b.walk(&program);
    let mut shorthands = std::mem::take(&mut b.shorthands);
    shorthands.sort_by_key(|s| s.start);
    Some(Reading {
        shorthands,
        unknown: std::mem::take(&mut b.unknown),
        refused: std::mem::take(&mut b.refused),
        index: b.finish(),
    })
}

/// Where completion's placeholder stands in a tree (`cursor`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A name an expression reads, calls or stores into, or the type a struct literal starts with.
    Name,
    /// The type an expression's path starts with.
    Path,
    /// The variant of a path through the type `ty`, in an expression or a pattern.
    Variant { ty: String },
    /// A function of the rxML library module named.
    Module(String),
    /// A field read, or a method: `typeck` records its receiver's type at `site` (`TypedSite::Missing`).
    Member { site: Span },
    /// A member an assignment stores into, where no method can stand; `site` as in `Member`.
    Stored { site: Span },
    /// A name being declared, a label or a written type, which completion leaves alone.
    Other,
}

/// A value in scope at the placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bound {
    pub name: String,
    /// The span of its definition's name, as `NameIndex` stores it.
    pub span: Span,
    pub kind: DefKind,
}

/// Where the name `wanted`, which `program` writes once, stands in it, and the values in scope there as
/// `resolve` finds them: innermost first, and no name another hides. `None` when the tree does not hold it.
pub(crate) fn cursor(program: &Program, wanted: &str) -> Option<(Place, Vec<Bound>)> {
    let mut b = Binder { wanted: Some(wanted), ..Binder::default() };
    b.walk(program);
    let (place, scope) = b.met.take()?;
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    let mut cur = scope;
    while let Some(&(parent, name, ev, ns)) = b.chain.get(cur) {
        if ns == Ns::Value
            && seen.insert(name)
            && let Some(Ev::Def { span, kind, .. }) = b.events.get(ev)
        {
            values.push(Bound { name: name.to_string(), span: *span, kind: *kind });
        }
        cur = parent;
    }
    Some((place, values))
}

/// The name span of every binding an assignment in `program` resolves to: what a front-end with no
/// `mut` marks mutable. Resolved by the same walk as navigation, so a shadowing binding is told from
/// the one it shadows exactly as `typeck` tells them apart.
pub(crate) fn assigned_bindings(program: &Program) -> HashSet<Span> {
    let mut b = Binder::default();
    b.walk(program);
    b.assigned
        .iter()
        .filter_map(|&ev| match &b.events[ev] {
            Ev::Ref { def: Some(def), .. } => match &b.events[*def] {
                Ev::Def { span, .. } => Some(*span),
                Ev::Ref { .. } => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether `program` binds a value called `name` anywhere, so that a mention of it may not be the builtin.
pub(crate) fn binds_value(program: &Program, name: &str) -> bool {
    let mut b = Binder::default();
    b.walk(program);
    b.chain.iter().any(|&(_, bound, _, ns)| bound == name && ns == Ns::Value)
}

impl<'a> Binder<'a> {
    /// Note that `name` stands at `place` in `scope`, when it is completion's placeholder. The first place
    /// stands: a shorthand label is met as a label before it is met as the variable it reads.
    fn meet(&mut self, name: &str, scope: usize, place: impl FnOnce() -> Place) {
        if self.wanted == Some(name) && self.met.is_none() {
            self.met = Some((place(), scope));
        }
    }

    /// Introduce `name`, and answer the scope that has it. Emits the definition event here, so a
    /// binding and the occurrence that records it cannot get out of step.
    fn bind(&mut self, scope: usize, name: &'a str, span: Span, kind: DefKind, extent: Option<Span>) -> usize {
        let ns = if matches!(
            kind,
            DefKind::TypeParam | DefKind::SumType | DefKind::RecordType | DefKind::IntConsts | DefKind::TypeAlias
        ) {
            Ns::Type
        } else if kind == DefKind::LoopLabel {
            Ns::Label
        } else {
            Ns::Value
        };
        self.meet(name, scope, || Place::Other);
        let ev = self.events.len();
        self.events.push(Ev::Def { name, span, kind, extent });
        self.chain.push((scope, name, ev, ns));
        self.chain.len() - 1
    }

    /// The event that defines `name` at `scope`, or `None` when nothing does.
    ///
    /// Walks the chain to the root and takes the FIRST match, which is the innermost and latest
    /// binding — the same answer as `TyEnv::lookup`'s reverse scan over its stack. A loop, not
    /// recursion. Cost is the number of bindings in scope at this point — **not only nesting
    /// depth**: `block` threads `cur` across CONSECUTIVE statements, so a flat run of N `let`s at
    /// one nesting depth still produces a chain N deep. `resolve` returns on the FIRST match, so
    /// that N is a worst case, not every case: a miss, or a name bound near the root of the chain,
    /// walks all N, while the most recently bound name resolves after one link.
    ///
    /// `TyEnv::lookup` pays the same reverse scan, to the same depth, on every program that
    /// typechecks. `lints.rs`'s scope walk pays it too, but only when `check` runs at all, and its
    /// own module doc says that is after typechecking has added no error-severity diagnostic: a
    /// file that does not parse completely or does not typecheck cleanly — exactly the files this
    /// pass exists for — never reaches `lints.rs`, so this pass pays a cost there that `lints.rs`
    /// does not. It is written down because the obvious reading of an arena chain — that it holds
    /// only enclosing blocks — is the wrong one.
    fn resolve(&self, scope: usize, name: &str, ns: Ns) -> Option<usize> {
        let mut cur = scope;
        // `get` answers `None` for `ROOT`, which ends the walk.
        while let Some(&(parent, bound, ev, bound_ns)) = self.chain.get(cur) {
            if bound == name && bound_ns == ns {
                return Some(ev);
            }
            cur = parent;
        }
        None
    }

    /// The event that defines the type `name` at `scope`. Every declared type is on the root's chain before
    /// anything is walked, so only a name that some type parameter has can mean another, and the chain, as long
    /// as the file has declarations, is walked for no other.
    fn resolve_type(&self, scope: usize, name: &str) -> Option<usize> {
        if self.type_param_names.contains(name) {
            self.resolve(scope, name, Ns::Type)
        } else {
            self.declared.get(name).copied()
        }
    }

    /// Record a mention of a value, resolved against `scope` as it is written.
    fn note(&mut self, scope: usize, name: &'a str, span: Span) {
        self.meet(name, scope, || Place::Name);
        // rxML's `List.map` is one name, and no other language's holds a `.`.
        if let Some((module, function)) = name.split_once('.') {
            self.meet(function, scope, || Place::Module(module.to_string()));
        }
        let def = self.resolve(scope, name, Ns::Value);
        self.events.push(Ev::Ref { name, span, def });
    }

    /// The scope of a loop's body: `scope` with the loop's label, which nothing outside the body sees. A `while
    /// let`'s value stands in the body of the `while` the parser made, so it sees the label too.
    fn loop_label(&mut self, scope: usize, label: Option<&'a Label>) -> usize {
        label.map_or(scope, |l| self.bind(scope, &l.name, l.span, DefKind::LoopLabel, None))
    }

    /// The label an exit names. One the parser found no loop for has no definition, even where a loop of its
    /// name is around the exit's closure or `fn`.
    fn exit_label(&mut self, scope: usize, label: Option<&'a ExitLabel>) {
        let Some(ExitLabel { label: Label { name, span }, .. }) = label else { return };
        let def = crossed(label).and_then(|_| self.resolve(scope, name, Ns::Label));
        self.events.push(Ev::Ref { name, span: *span, def });
    }

    /// Each parameter's written type against `scope`, then the parameters themselves.
    fn params(&mut self, scope: usize, params: &'a [Param]) -> usize {
        let mut inner = scope;
        for p in params {
            self.types(scope, p.ty.as_ref());
            // A `$` name is one a front-end minted for a parameter written as a pattern or `_`; the
            // names the pattern binds are the definitions, and no source spells this one.
            if !p.name.starts_with('$') {
                inner = self.bind(inner, p.name.as_str(), p.span, DefKind::Param, None);
            }
            if let Some(pattern) = &p.pattern {
                inner = self.bind_pattern(inner, pattern, DefKind::Param, None);
            }
        }
        inner
    }

    /// The names an irrefutable pattern binds, on `scope`, and the paths and enumerators it mentions.
    /// Every name binds at its first occurrence; a later one, in another alternative of an or-pattern,
    /// mentions that first one, as a `match` arm's does.
    fn bind_pattern(&mut self, scope: usize, pattern: &'a Pattern, kind: DefKind, extent: Option<Span>) -> usize {
        self.pattern_paths(pattern);
        self.pattern_int_consts(pattern);
        let mut cur = scope;
        let mut bound: Vec<&str> = Vec::new();
        for (name, name_span) in pattern.bindings() {
            if bound.contains(&name) {
                self.note(cur, name, name_span);
            } else {
                bound.push(name);
                cur = self.bind(cur, name, name_span, kind, extent);
            }
        }
        cur
    }

    /// Bind a declaration's `<T, U>` in the type namespace, without extent, as `typeck`'s
    /// `declare_type_params` does, and answer the scope that has them. A `fn`'s go on a scope branched
    /// for its signature and body alone; wave 2's declarations reuse this.
    fn type_params(&mut self, scope: usize, params: &'a [TypeParam]) -> usize {
        let mut inner = scope;
        let mut seen = HashSet::new();
        for p in params {
            // Resolve even invalid source the same way as the type checker: a duplicate cannot
            // replace its first declaration, and a built-in cannot acquire a definition.
            if !BUILTIN_TYPES.iter().any(|(name, _)| *name == p.name) && seen.insert(p.name.as_str()) {
                self.type_param_names.insert(&p.name);
                inner = self.bind(inner, p.name.as_str(), p.span, DefKind::TypeParam, None);
            }
        }
        inner
    }

    /// Bind declared types before walking their uses, with the same first-declaration rule as typeck.
    fn declare_types(&mut self, program: &'a Program) -> usize {
        let mut cur = ROOT;
        for stmt in &program.block.stmts {
            if let Stmt::IntConsts { name, items, span } = stmt {
                cur = self.declare_int_consts(cur, name.as_ref(), items, *span);
                continue;
            }
            let (name, name_span, span, kind) = match stmt {
                Stmt::SumType { name, name_span, variants, span, .. } if !variants.is_empty() => {
                    (name, name_span, span, DefKind::SumType)
                }
                Stmt::RecordType { name, name_span, span, .. } => (name, name_span, span, DefKind::RecordType),
                // redextape's `type _` is refused, and has not taken the name.
                Stmt::TypeAlias { name, name_span, span, .. }
                    if program.language != Language::Redextape || name != "_" =>
                {
                    (name, name_span, span, DefKind::TypeAlias)
                }
                _ => continue,
            };
            if HEADER_TYPE_NAMES.contains(&name.as_str()) || self.declared.contains_key(name.as_str()) {
                continue;
            }
            cur = self.bind(cur, name.as_str(), *name_span, kind, Some(*span));
            self.declared.insert(name, self.chain[cur].2);
            match stmt {
                Stmt::SumType { variants, .. } => {
                    let mut named: HashMap<&'a str, usize> = HashMap::new();
                    for Variant { name, span, .. } in variants {
                        if let std::collections::hash_map::Entry::Vacant(entry) = named.entry(name) {
                            entry.insert(self.events.len());
                            self.events.push(Ev::Def { name, span: *span, kind: DefKind::Variant, extent: None });
                        } else {
                            self.refused.push(*span);
                        }
                    }
                    self.enums.insert(name, named);
                }
                Stmt::RecordType { fields, .. } => {
                    for field in fields {
                        let key = (name.as_str(), field.name.as_str());
                        if let std::collections::hash_map::Entry::Vacant(entry) = self.fields.entry(key) {
                            entry.insert(self.events.len());
                            let extent = field.ty.as_ref().map_or(field.span, |t| field.span.merge(t.span));
                            self.events.push(Ev::Def {
                                name: &field.name,
                                span: field.span,
                                kind: DefKind::Field,
                                extent: Some(extent),
                            });
                        } else {
                            self.refused.push(field.span);
                        }
                    }
                }
                _ => {}
            }
        }
        cur
    }

    /// The type a struct literal or struct pattern names. One written at no width is no mention: rxML writes no
    /// type there, and rxC's initializer takes the one its declaration wrote.
    fn record_name(&mut self, name: &'a str, span: Span) {
        if span.start == span.end {
            return;
        }
        match self.declared.get(name).copied() {
            Some(def) => self.events.push(Ev::Ref { name, span, def: Some(def) }),
            None => self.unknown_type(name, span),
        }
    }

    /// Note a written type name that nothing declares, unless the language has a type of that name.
    fn unknown_type(&mut self, name: &str, span: Span) {
        if !self.built_in_types.contains(name) && !self.library_types.contains(name) {
            self.unknown.push(span);
        }
    }

    /// Note a type declaration's names when `declare_types` made no definition of it.
    fn refused_names(&mut self, stmt: &Stmt) {
        let (name, span, variants) = match stmt {
            Stmt::IntConsts { name: Some((name, span)), .. } => (name, *span, [].as_slice()),
            Stmt::TypeAlias { name, name_span, .. } | Stmt::RecordType { name, name_span, .. } => {
                (name, *name_span, [].as_slice())
            }
            Stmt::SumType { name, name_span, variants, .. } => (name, *name_span, variants.as_slice()),
            _ => return,
        };
        let def = self.declared.get(name.as_str()).and_then(|&ev| self.events.get(ev));
        if !matches!(def, Some(Ev::Def { span: own, .. }) if *own == span) {
            self.refused.push(span);
            self.refused.extend(variants.iter().map(|v| v.span));
        }
    }

    /// An rxC `enum`: its tag, if it has one and the tag namespace has no such name yet, then each
    /// enumerator, the first declaration of a name keeping it, as the parser keeps it.
    fn declare_int_consts(
        &mut self,
        mut cur: usize,
        name: Option<&'a (String, Span)>,
        items: &'a [crate::ast::IntConstItem],
        span: Span,
    ) -> usize {
        if let Some((name, name_span)) = name
            && !self.declared.contains_key(name.as_str())
        {
            cur = self.bind(cur, name.as_str(), *name_span, DefKind::IntConsts, Some(span));
            self.declared.insert(name, self.chain[cur].2);
        }
        for item in items {
            if let std::collections::hash_map::Entry::Vacant(entry) = self.int_consts.entry(item.name.as_str()) {
                entry.insert(self.events.len());
                self.events.push(Ev::Def {
                    name: &item.name,
                    span: item.name_span,
                    kind: DefKind::IntConst,
                    extent: None,
                });
            }
        }
        cur
    }

    /// A use of an rxC enumerator, at its name.
    fn note_int_const(&mut self, name: &'a str, span: Span) {
        let def = self.int_consts.get(name).copied();
        self.events.push(Ev::Ref { name, span, def });
    }

    /// Constructors name a declared enum even where a type parameter shadows it in annotations.
    fn path(&mut self, ty: &'a str, ty_span: Span, variant: &'a str, variant_span: Span) {
        // No scope: a path's type is found by name, and so are its variants. An expression has already met
        // the type it starts with, so one met here starts a pattern.
        self.meet(ty, ROOT, || Place::Other);
        self.meet(variant, ROOT, || Place::Variant { ty: ty.to_string() });
        // An ML constructor writes no type: its type's span is empty, and names nothing to navigate.
        if ty_span.start != ty_span.end {
            let def = self.declared.get(ty).copied();
            self.events.push(Ev::Ref { name: ty, span: ty_span, def });
        }
        let target = self.enums.get(ty).and_then(|variants| variants.get(variant)).copied();
        self.events.push(Ev::Ref { name: variant, span: variant_span, def: target });
    }

    /// Each variant path a pattern writes: its type and its variant, as an expression's path. A worklist,
    /// as the walk is.
    fn pattern_paths(&mut self, pattern: &'a Pattern) {
        let mut work = vec![pattern];
        while let Some(p) = work.pop() {
            match &p.kind {
                PatternKind::Variant { ty, ty_span, variant, variant_span, fields } => {
                    self.path(ty, *ty_span, variant, *variant_span);
                    work.extend(fields.iter().flatten());
                }
                // The type is found by name and each written label through it, as a record literal's
                // are. A shorthand label is the name it binds, so it is that binding's definition and
                // nothing else: one span holds one occurrence.
                PatternKind::Record { name, name_span, fields, .. } => {
                    self.meet(name, ROOT, || Place::Other);
                    self.record_name(name, *name_span);
                    for f in fields {
                        self.meet(&f.name, ROOT, || Place::Other);
                        if f.shorthand {
                            self.shorthands.push(f.name_span);
                        } else {
                            self.label(name, &f.name, f.name_span);
                        }
                        work.push(&f.pattern);
                    }
                }
                PatternKind::Tuple(parts) | PatternKind::Or(parts) => work.extend(parts),
                PatternKind::List { items, .. } => work.extend(items),
                PatternKind::As { pattern, .. } => work.push(pattern),
                PatternKind::Wildcard
                | PatternKind::Binding(_)
                | PatternKind::Nat(_)
                | PatternKind::Int(_)
                | PatternKind::IntConst { .. }
                | PatternKind::Bool(_)
                | PatternKind::Char(_)
                | PatternKind::Str(_)
                | PatternKind::Range { .. } => {}
            }
        }
    }

    /// Every name in a written type, against `scope`, as `typeck::resolve_type` reads it. A name that
    /// resolves to a type parameter is a reference to it; a library type's name is an unresolved
    /// mention, so references on it meet its paths; a built-in or unknown name is no occurrence,
    /// since it has no definition in the source and an `Occurrence` names no namespace. Recursive,
    /// bounded by the parser's `MAX_PARSE_DEPTH`, which every written type passed through.
    fn types(&mut self, scope: usize, ty: Option<&'a TypeExpr>) {
        let Some(ty) = ty else { return };
        match &ty.kind {
            TypeExprKind::Named { name, name_span, args } => {
                self.meet(name, scope, || Place::Other);
                let def = self.resolve_type(scope, name);
                // A name at no width is a type no source writes again, as an rxC declarator after the
                // first: its declaration's written type already mentions it.
                if name_span.start < name_span.end {
                    if def.is_some() || self.library_types.contains(name.as_str()) {
                        self.events.push(Ev::Ref { name, span: *name_span, def });
                    } else {
                        self.unknown_type(name, *name_span);
                    }
                }
                for a in args {
                    self.types(scope, Some(a));
                }
            }
            TypeExprKind::Tuple(parts) => {
                for p in parts {
                    self.types(scope, Some(p));
                }
            }
            TypeExprKind::Fun { params, ret } => {
                for p in params {
                    self.types(scope, Some(p));
                }
                self.types(scope, Some(ret));
            }
            TypeExprKind::Refused { params, written } => {
                let inner = self.type_params(scope, params);
                self.types(inner, Some(written));
            }
            TypeExprKind::Infer => {}
        }
    }
}

impl<'a> Binder<'a> {
    fn walk(&mut self, program: &'a Program) {
        self.library_types = crate::library::types_for(program).map(crate::library::Type::name).collect();
        self.built_in_types = BUILTIN_TYPES.iter().map(|(name, _)| *name).collect();
        if program.language == Language::C {
            // Not in the table: the checker reads it as `Int`.
            self.built_in_types.insert("char");
        }
        let root = self.declare_types(program);
        // `cursor` asks for no field's record, and is run again for each guess at the rest of the text.
        if !self.fields.is_empty() && self.wanted.is_none() {
            self.types = crate::typeck::node_types(program);
        }
        let mut work = vec![Work::B(&program.block, root)];
        while let Some(item) = work.pop() {
            match item {
                Work::E(e, scope) => self.expr(e, scope, &mut work),
                Work::B(b, scope) => self.block(b, scope, &mut work),
            }
        }
    }

    /// Each enumerator a pattern names, as a use. A worklist over its alternatives and parts.
    fn pattern_int_consts(&mut self, pattern: &'a crate::ast::Pattern) {
        use crate::ast::PatternKind;
        let mut work = vec![pattern];
        while let Some(p) = work.pop() {
            match &p.kind {
                PatternKind::IntConst { name, .. } => self.note_int_const(name, p.span),
                PatternKind::Variant { fields, .. } => work.extend(fields.iter().flatten()),
                PatternKind::Record { fields, .. } => work.extend(fields.iter().map(|f| &f.pattern)),
                PatternKind::Tuple(parts) | PatternKind::Or(parts) => work.extend(parts),
                PatternKind::List { items, .. } => work.extend(items),
                PatternKind::As { pattern, .. } => work.push(pattern),
                PatternKind::Wildcard
                | PatternKind::Binding(_)
                | PatternKind::Nat(_)
                | PatternKind::Int(_)
                | PatternKind::Bool(_)
                | PatternKind::Char(_)
                | PatternKind::Str(_)
                | PatternKind::Range { .. } => {}
            }
        }
    }

    /// A mention of field `name` at `span`, of the record the checker found at `site`. No occurrence when the
    /// record is unknown there: like an unknown type, such a field has no definition to point at.
    fn note_field(&mut self, site: Span, name: &'a str, span: Span) {
        let def = match self.types.get(&(site, TypedSite::Field)) {
            Some(Ty::Named(record, _)) => self.fields.get(&(record.as_str(), name)).copied(),
            _ => None,
        };
        match def {
            Some(def) => self.events.push(Ev::Ref { name, span, def: Some(def) }),
            None => self.unknown.push(span),
        }
    }

    /// The written label `name` of a struct literal or struct pattern of type `record`.
    fn label(&mut self, record: &'a str, name: &'a str, span: Span) {
        match self.fields.get(&(record, name)).copied() {
            Some(def) => self.events.push(Ev::Ref { name, span, def: Some(def) }),
            None => self.unknown.push(span),
        }
    }

    /// `meet` each name `e` writes that is no name of a value: the type a path or struct literal starts with, a
    /// literal's labels, and a field or method.
    fn meet_in(&mut self, e: &Expr, scope: usize) {
        match e {
            Expr::Qualified { ty, .. } => self.meet(ty, scope, || Place::Path),
            Expr::Field { name, span, .. } | Expr::Method { name, span, .. } => {
                self.meet(name, scope, || Place::Member { site: *span });
            }
            Expr::RecordLit { name, name_span, fields, base, written, .. } => {
                if written.is_none() {
                    self.meet(name, scope, || Place::Name);
                }
                // A lone name in rxML's braces, whose type is never written, may be the record of `{ r with … }`.
                let ml = name_span.start == name_span.end;
                if let ([f], None) = (fields.as_slice(), base)
                    && ml
                    && f.shorthand
                {
                    self.meet(&f.name, scope, || Place::Name);
                }
                for f in fields {
                    self.meet(&f.name, scope, || Place::Other);
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_lines, reason = "one arm per expression form, over one worklist")]
    fn expr(&mut self, e: &'a Expr, scope: usize, work: &mut Vec<Work<'a>>) {
        self.meet_in(e, scope);
        match e {
            // A string's synthetic `$cons`/`$nil` are no references, as a list literal's are not, a
            // fault's message is text, naming nothing.
            Expr::Nat { .. }
            | Expr::Bool { .. }
            | Expr::Error { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Fail { .. } => {}
            // A zero-width name is the call a front-end appends, `main()`, which no source spells.
            Expr::Var { span, .. } if span.start == span.end => {}
            // A minted `$` name stands where its pattern is written, over the names the pattern binds.
            Expr::Var { name, .. } if name.starts_with('$') => {}
            Expr::Var { name, span } => self.note(scope, name.as_str(), *span),
            Expr::IntConst { name, span, .. } => self.note_int_const(name, *span),
            Expr::Qualified { ty, ty_span, variant, variant_span, .. } => {
                self.path(ty, *ty_span, variant, *variant_span);
            }
            // A list literal's synthetic `$cons`/`$nil` are deliberately not references: `typeck`
            // types a list structurally without consulting either name, so recording them would
            // make navigation disagree with the scope the typechecker checked against.
            Expr::List { items, .. } => work.extend(items.iter().map(|i| Work::E(i, scope))),
            // A tuple's synthetic `$cons`/`$nil` and a projection's `$head`/`$tail` are not
            // references either, for the same reason, and `$` names no source binding anyway.
            Expr::Tuple { items, .. } => work.extend(items.iter().map(|i| Work::E(i, scope))),
            Expr::Project { recv, .. } => work.push(Work::E(recv, scope)),
            Expr::Field { recv, name, name_span, span } => {
                self.note_field(*span, name, *name_span);
                work.push(Work::E(recv, scope));
            }
            // The type is found by name, as `typeck::infer_record_lit` finds it, and each written label
            // through it. A shorthand label is its own value, so it is the variable it names and nothing
            // else: one span holds one occurrence.
            Expr::RecordLit { name, name_span, fields, base, written, .. } => {
                self.types(scope, written.as_ref());
                self.record_name(name, *name_span);
                for f in fields {
                    if f.shorthand {
                        self.shorthands.push(f.name_span);
                    } else {
                        self.label(name, &f.name, f.name_span);
                    }
                    work.push(Work::E(&f.value, scope));
                }
                work.extend(base.as_deref().map(|b| Work::E(b, scope)));
            }
            Expr::Binary { lhs, rhs, .. } | Expr::Cons { head: lhs, tail: rhs, .. } => {
                work.push(Work::E(lhs, scope));
                work.push(Work::E(rhs, scope));
            }
            Expr::If { cond, then_blk, else_blk, .. } => {
                work.push(Work::E(cond, scope));
                work.push(Work::B(then_blk, scope));
                if let Some(else_blk) = else_blk {
                    work.push(Work::B(else_blk, scope));
                }
            }
            Expr::Block { block, .. } => work.push(Work::B(block, scope)),
            Expr::Lambda { params, body, .. } => {
                let inner = self.params(scope, params);
                work.push(Work::E(body, inner));
            }
            Expr::Call { callee, args, .. } => {
                work.push(Work::E(callee, scope));
                work.extend(args.iter().map(|a| Work::E(a, scope)));
            }
            Expr::Method { recv, name, name_span, args, .. } => {
                // UFCS: `recv.m(args)` is a reference to whatever `m` names in scope, which is how
                // `typeck` resolves it and how `free_member_refs` counts it.
                self.note(scope, name.as_str(), *name_span);
                work.push(Work::E(recv, scope));
                work.extend(args.iter().map(|a| Work::E(a, scope)));
            }
            Expr::Not { operand, .. } | Expr::Neg { operand, .. } | Expr::Cast { operand, .. } => {
                work.push(Work::E(operand, scope));
            }
            Expr::Annotated { operand, ty, .. } => {
                self.types(scope, Some(ty));
                work.push(Work::E(operand, scope));
            }
            Expr::Continue { label, .. } => self.exit_label(scope, label.as_ref()),
            Expr::Break { label, value, .. } => {
                self.exit_label(scope, label.as_ref());
                work.extend(value.as_deref().map(|v| Work::E(v, scope)));
            }
            Expr::Return { value, .. } => work.extend(value.as_deref().map(|v| Work::E(v, scope))),
            Expr::Loop { label, body, .. } => work.push(Work::B(body, self.loop_label(scope, label.as_ref()))),
            // The `Option` paths of a `?`'s arms are the parser's, and mention nothing.
            Expr::Match { scrutinee, form: MatchForm::Question(_), .. } => work.push(Work::E(scrutinee, scope)),
            // `infer_expr_inner`'s `Match` arm: the scrutinee in the scope in hand, each arm's names on
            // a scope branched for its guard and body alone. A name's first occurrence in the pattern
            // defines it; a later one, in another alternative, mentions that first one, as typeck
            // gives both one type.
            Expr::Match { scrutinee, arms, .. } => {
                work.push(Work::E(scrutinee, scope));
                for arm in arms {
                    self.pattern_paths(&arm.pattern);
                    self.pattern_int_consts(&arm.pattern);
                    let mut inner = scope;
                    let mut bound: Vec<&str> = Vec::new();
                    for (name, span) in arm.pattern.bindings() {
                        if bound.contains(&name) {
                            self.note(inner, name, span);
                        } else {
                            bound.push(name);
                            inner = self.bind(inner, name, span, DefKind::Pattern, None);
                        }
                    }
                    if let Some(guard) = &arm.guard {
                        work.push(Work::E(guard, inner));
                    }
                    work.push(Work::E(&arm.body, inner));
                }
            }
            // The functions a range is built by are no source binding, so the bounds are all it
            // mentions.
            Expr::Range { start, end, .. } => {
                work.push(Work::E(start, scope));
                work.push(Work::E(end, scope));
            }
        }
    }

    /// Statements bind progressively: a `let`'s name covers the rest of the block but NOT its own
    /// value, which is why the value is pushed against the scope in hand before `bind` replaces it.
    fn block(&mut self, b: &'a Block, scope: usize, work: &mut Vec<Work<'a>>) {
        let mut cur = scope;
        let mut i = 0;
        while let Some(stmt) = b.stmts.get(i) {
            self.refused_names(stmt);
            match stmt {
                Stmt::Fn { .. } => {
                    // The maximal run of consecutive `Stmt::Fn`, which is the unit
                    // `infer_block_inner` groups and `infer_fn_run` binds. Every name in the run
                    // is bound before ANY body is walked, so a member may forward-reference or
                    // mutually recurse with any other member; a non-`fn` statement ends the run
                    // and a `fn` after it starts a fresh one that the earlier run cannot see.
                    let range = fn_run_at(&b.stmts, i);
                    i = range.end;
                    let run = &b.stmts[range];
                    for stmt in run {
                        if let Stmt::Fn { name, name_span, span, .. } = stmt {
                            cur = self.bind(cur, name.as_str(), *name_span, DefKind::Fn, Some(*span));
                        }
                    }
                    for stmt in run {
                        if let Stmt::Fn { params, body, type_params, ret, .. } = stmt {
                            // Each body gets its OWN parameter scope branching off the run's
                            // shared one, so one member's parameters never reach the next. Its type
                            // parameters come first, so its signature and body both see them.
                            let sig = self.type_params(cur, type_params);
                            let inner = self.params(sig, params);
                            self.types(sig, ret.as_ref());
                            work.push(Work::B(body, inner));
                        }
                    }
                }
                Stmt::Let { .. } | Stmt::Assign { .. } | Stmt::Expr(_) => {
                    cur = self.clause(stmt, cur, work);
                    i += 1;
                }
                // Every name binds against the scope the value saw.
                Stmt::LetPat { pattern, value, span } => {
                    work.push(Work::E(value, cur));
                    cur = self.bind_pattern(cur, pattern, DefKind::Let, Some(*span));
                    i += 1;
                }
                // The `else` block sees the names the value did, not the pattern's.
                Stmt::LetElse { pattern, value, else_blk, span, .. } => {
                    work.push(Work::E(value, cur));
                    work.push(Work::B(else_blk, cur));
                    cur = self.bind_pattern(cur, pattern, DefKind::Let, Some(*span));
                    i += 1;
                }
                Stmt::While { label, cond, body, .. } => {
                    work.push(Work::E(cond, cur));
                    let inner = self.loop_label(cur, label.as_ref());
                    work.push(Work::B(body, inner));
                    i += 1;
                }
                // An error statement binds nothing and mentions nothing: the source it covers is
                // the source the parser could not read. An `enum`'s names were defined before the walk.
                Stmt::Error { .. } | Stmt::IntConsts { .. } => {
                    i += 1;
                }
                // An alias's name, in any of the three languages, was defined before the walk; the type it
                // stands for mentions the declared types.
                Stmt::TypeAlias { target, .. } => {
                    self.types(cur, Some(target));
                    i += 1;
                }
                // The name and fields were defined before the walk (`declare_types`); the field types
                // mention the declaration's own parameters and the declared types.
                Stmt::RecordType { type_params, fields, .. } => {
                    let sig = self.type_params(cur, type_params);
                    for f in fields {
                        self.types(sig, f.ty.as_ref());
                    }
                    i += 1;
                }
                // `infer_stmt`'s `For` arm: the bounds in the statement's own scope, the variable
                // on a scope branched for the body alone, so it reaches neither the bounds nor the
                // statements after the loop.
                Stmt::For { label, var, start, end, body, .. } => {
                    work.push(Work::E(start, cur));
                    work.push(Work::E(end, cur));
                    let inner = self.loop_label(cur, label.as_ref());
                    let inner = self.params(inner, std::slice::from_ref(var));
                    work.push(Work::B(body, inner));
                    i += 1;
                }
                // As `For`, the list standing for the bounds.
                Stmt::ForEach { label, pattern, list, body, .. } => {
                    work.push(Work::E(list, cur));
                    let inner = self.loop_label(cur, label.as_ref());
                    let inner = self.bind_pattern(inner, pattern, DefKind::Param, None);
                    work.push(Work::B(body, inner));
                    i += 1;
                }
                // The condition reads names in the statement's scope and binds none.
                Stmt::Assert { cond, .. } => {
                    work.push(Work::E(cond, cur));
                    i += 1;
                }
                // Bound by `declare_types` before the walk when it stands at the top level; only its
                // fields are read here, with its own type parameters in scope. One anywhere else is an
                // error `typeck` reports, and binds nothing.
                Stmt::SumType { type_params, variants, .. } => {
                    let sig = self.type_params(cur, type_params);
                    for field in variants.iter().flat_map(|v| &v.fields) {
                        self.types(sig, Some(field));
                    }
                    i += 1;
                }
                // `infer_stmt`'s `StepLoop` arm: `init` binds on a scope branched for the loop alone,
                // which the condition, the step and the body all see; the body's own names branch
                // again and reach none of the others.
                Stmt::StepLoop { init, cond, step, body, .. } => {
                    let inner = init.iter().fold(cur, |scope, s| self.clause(s, scope, work));
                    work.extend(cond.as_ref().map(|c| Work::E(c, inner)));
                    if let Some(step) = step.as_deref() {
                        self.clause(step, inner, work);
                    }
                    work.push(Work::B(body, inner));
                    i += 1;
                }
            }
        }
        if let Some(tail) = &b.tail {
            work.push(Work::E(tail, cur));
        }
    }
}

impl<'a> Binder<'a> {
    /// One `StepLoop` clause, a declaration, an assignment or an expression, against `scope`; answers
    /// the scope after it. No front-end puts any other statement there.
    fn clause(&mut self, s: &'a Stmt, scope: usize, work: &mut Vec<Work<'a>>) -> usize {
        match s {
            Stmt::Let { name, name_span, span, value, ty, .. } => {
                self.types(scope, ty.as_ref());
                work.push(Work::E(value, scope));
                // A minted `$` name, as in `params`: rxML's `a |> f` binds one over all of `a`.
                if name.starts_with('$') {
                    return scope;
                }
                self.bind(scope, name.as_str(), *name_span, DefKind::Let, Some(*span))
            }
            Stmt::Assign { target, target_span, path, value, .. } => {
                // Each field is a reference; only the root target determines mutability.
                self.assigned.push(self.events.len());
                self.note(scope, target.as_str(), *target_span);
                for seg in path {
                    self.meet(&seg.name, scope, || Place::Stored { site: seg.span });
                    self.note_field(seg.span, &seg.name, seg.span);
                }
                work.push(Work::E(value, scope));
                scope
            }
            Stmt::Expr(e) => {
                work.push(Work::E(e, scope));
                scope
            }
            _ => scope,
        }
    }
}

impl Binder<'_> {
    /// Order the events by position and hand them to `NameIndex`.
    ///
    /// **SOURCE ORDER IS A PROPERTY OF THIS SORT, NOT OF THE PUSH SITES.** `NameIndex::definitions`
    /// promises source order and `documentSymbol` renders it, but a worklist pops LIFO — the `if`
    /// arm above pushes `cond`, `then_blk`, `else_blk` and pops them backwards. The alternative was
    /// to push every child reversed so that pop order is source order, which is a discipline held
    /// at ten sites with nothing to enforce it, and getting it wrong is close to invisible: `at`
    /// finds an occurrence by containment and is indifferent to order, so `definition` and
    /// `references` would both still be right and only the outline would be scrambled.
    ///
    /// A reference's `def` is an EVENT id until here, because an occurrence index does not exist
    /// until the order does. `remap` is that renumbering.
    fn finish(self) -> NameIndex {
        let span_of = |e: &Ev<'_>| match e {
            Ev::Def { span, .. } | Ev::Ref { span, .. } => (span.start, span.end),
        };
        let mut order: Vec<usize> = (0..self.events.len()).collect();
        order.sort_by_key(|&i| span_of(&self.events[i]));
        // rxML keeps the types a function writes at its parameters and in its whole type as well, so one written
        // name can be met twice.
        order.dedup_by(|b, a| match (&self.events[*a], &self.events[*b]) {
            (Ev::Ref { span: a, def: x, .. }, Ev::Ref { span: b, def: y, .. }) => a == b && x == y,
            _ => false,
        });
        let mut remap = vec![0usize; self.events.len()];
        for (occurrence, &event) in order.iter().enumerate() {
            remap[event] = occurrence;
        }
        let mut index = NameIndex::default();
        for &event in &order {
            match &self.events[event] {
                Ev::Def { name, span, kind, extent } => index.push_definition(name, *span, *kind, *extent),
                Ev::Ref { name, span, def } => {
                    index.push_resolved_reference(name, *span, def.map(|d| remap[d]));
                }
            }
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Byte offsets below are from a `parse_recovering` run, not from counting characters by eye.

    #[test]
    fn a_reference_resolves_to_the_binding_in_scope_and_not_to_the_name() {
        // `let x = 1; let x = x + 1; x`
        //  ^4          ^15   ^19       ^26
        // The value of the second `let` is walked BEFORE its own name is bound, so the `x` at 19
        // is the FIRST binding and the tail at 26 is the second. Asserting INDICES: every
        // occurrence here is spelled `x`, so a name-only assertion passes against everything.
        let n = nav_rxt("let x = 1; let x = x + 1; x").expect("within the token cap");
        let rhs = n.at(19).expect("a name at 19").0;
        let tail = n.at(26).expect("a name at 26").0;
        assert_eq!(n.definition_of(rhs), Some(0), "the right-hand x is the FIRST let");
        assert_eq!(n.definition_of(tail), Some(1), "the tail x is the SECOND let");
        assert_eq!(n.get(0).map(|o| o.span), Some(Span::new(4, 5)));
        assert_eq!(n.get(1).map(|o| o.span), Some(Span::new(15, 16)));
    }

    #[test]
    fn a_parameter_shadows_an_outer_binding_inside_its_body_and_not_outside_it() {
        // `let x = 1; fn f(x) { x } x`
        //      ^4        ^14 ^16   ^21  ^25
        let n = nav_rxt("let x = 1; fn f(x) { x } x").expect("within the token cap");
        let body = n.at(21).expect("a name at 21").0;
        let tail = n.at(25).expect("a name at 25").0;
        assert_eq!(n.get(n.definition_of(body).expect("resolved")).map(|o| o.span), Some(Span::new(16, 17)));
        assert_eq!(n.get(n.definition_of(tail).expect("resolved")).map(|o| o.span), Some(Span::new(4, 5)));
    }

    #[test]
    fn a_block_scoped_binding_does_not_escape_its_block() {
        // `let g = { let y = 1; y }; y`
        //      ^4        ^14      ^21  ^26
        // The bare-block form `{ let y = 1; y } y` cannot be used: its trailing `y` parses as a
        // `Stmt::Error`, so there is no occurrence to assert on.
        let n = nav_rxt("let g = { let y = 1; y }; y").expect("within the token cap");
        let inner = n.at(21).expect("a name at 21").0;
        let outer = n.at(26).expect("a name at 26").0;
        assert_eq!(n.get(n.definition_of(inner).expect("resolved")).map(|o| o.span), Some(Span::new(14, 15)));
        assert_eq!(n.definition_of(outer), None, "the block's y does not escape it");
    }

    /// The library's `Option` is no binding: an annotation naming it is an unresolved mention, as a
    /// path through it is, so the two find each other. An unknown type name is still no occurrence, and
    /// a program's own `Option` is a reference to its declaration.
    #[test]
    fn a_library_type_in_an_annotation_is_an_unresolved_mention() {
        // `let x: Option<Nat> = Option::None; let y: Foo = 1; x`
        //         ^7             ^21                  ^42
        let n = nav_rxt("let x: Option<Nat> = Option::None; let y: Foo = 1; x").expect("within the token cap");
        let annotation = n.at(7).expect("a name at 7").0;
        assert_eq!(n.definition_of(annotation), None);
        let like: Vec<_> = n.dangling_like(annotation).map(|o| o.span.start).collect();
        assert_eq!(like, vec![7, 21]);
        assert!(n.at(42).is_none_or(|(_, o)| o.name != "Foo"), "an unknown type name is no occurrence");
        let own = nav_rxt("enum Option { A } let x: Option = Option::A; x").expect("within the token cap");
        let annotation = own.at(25).expect("a name at 25").0;
        assert_eq!(own.definition_of(annotation), Some(0));
    }

    #[test]
    fn an_assignment_target_is_a_reference_and_not_a_definition() {
        // `let mut x = 1; x = 2; x` — three occurrences of `x`, ONE definition.
        let n = nav_rxt("let mut x = 1; x = 2; x").expect("within the token cap");
        assert_eq!(n.definitions().count(), 1, "an assignment must not define");
        let target = n.at(15).expect("a name at 15").0;
        assert_eq!(n.definition_of(target), Some(0));
        assert_eq!(n.definition_of(n.at(22).expect("a name at 22").0), Some(0));
    }

    #[test]
    fn a_method_name_resolves_to_the_binding_it_calls() {
        // `fn m(v) { v } 1.m()` — UFCS: typeck looks `m` up in the environment, so it is a
        //  ^3 ^5     ^10   ^16     reference like any other and navigation must agree.
        let n = nav_rxt("fn m(v) { v } 1.m()").expect("within the token cap");
        let call = n.at(16).expect("a name at 16").0;
        assert_eq!(n.definition_of(call), Some(0));
        assert_eq!(n.get(0).map(|o| o.span), Some(Span::new(3, 4)));
    }

    #[test]
    fn definitions_come_back_in_source_order_when_the_walk_order_is_not() {
        // The worklist pops `else_blk` before `then_blk`, so without the sort `a` precedes `z`.
        // Names chosen so source order and alphabetical order DISAGREE — against `c, p, q` the
        // two are the same list and this test would pass against a sort by name.
        let n = nav_rxt("let c = true; if c { let z = 1; z } else { let a = 2; a }").expect("within the token cap");
        let defs: Vec<_> = n.definitions().map(|o| (o.name.as_str(), o.span)).collect();
        assert_eq!(
            defs,
            vec![("c", Span::new(4, 5)), ("z", Span::new(25, 26)), ("a", Span::new(47, 48))],
            "source order, which is neither walk order nor alphabetical order"
        );
    }

    #[test]
    fn a_file_that_does_not_parse_still_indexes_what_it_has() {
        // These fixtures exercise parse recovery: each reports exactly one diagnostic and each keeps the
        // occurrences asserted here.
        let n = nav_rxt("let x = ; x").expect("within the token cap");
        assert_eq!(n.definitions().count(), 1, "the binding survives losing its value");
        assert_eq!(n.definition_of(n.at(10).expect("a name at 10").0), Some(0));

        let n = nav_rxt("fn f(a) { a").expect("within the token cap");
        assert_eq!(n.definitions().count(), 2, "the fn and its parameter");
        let body = n.at(10).expect("a name at 10").0;
        assert_eq!(n.get(n.definition_of(body).expect("resolved")).map(|o| o.span), Some(Span::new(5, 6)));
    }

    #[test]
    fn a_fn_forward_references_its_own_run() {
        // `fn a(n) { b(n) } fn b(n) { a(n) } 0`
        //     ^3 ^5   ^10 ^12        ^20 ^22   ^27 ^29
        // `infer_block_inner` binds every name in a maximal run of consecutive `fn`s before
        // checking any body, so `b` inside `a` is a forward reference the language allows.
        let n = nav_rxt("fn a(n) { b(n) } fn b(n) { a(n) } 0").expect("within the token cap");
        let b_in_a = n.at(10).expect("a name at 10").0;
        let a_in_b = n.at(27).expect("a name at 27").0;
        assert_eq!(n.get(n.definition_of(b_in_a).expect("resolved")).map(|o| o.span), Some(Span::new(20, 21)));
        assert_eq!(n.get(n.definition_of(a_in_b).expect("resolved")).map(|o| o.span), Some(Span::new(3, 4)));

        // The two parameters are both spelled `n` and must NOT cross-link. This is what separates
        // run binding done right from a run that leaks one body's parameters into the next.
        let n_in_a = n.at(12).expect("a name at 12").0;
        let n_in_b = n.at(29).expect("a name at 29").0;
        assert_eq!(n.get(n.definition_of(n_in_a).expect("resolved")).map(|o| o.span), Some(Span::new(5, 6)));
        assert_eq!(n.get(n.definition_of(n_in_b).expect("resolved")).map(|o| o.span), Some(Span::new(22, 23)));
    }

    #[test]
    fn a_fn_does_not_forward_reference_past_a_run_boundary() {
        // `fn a(n) { b(n) } let z = 1; fn b(n) { n } 0`
        //              ^10                  ^31
        // A non-`fn` statement ends the run, so `b` is not yet bound inside `a`. THE LANGUAGE'S
        // OWN ANSWER, not this pass's invention: `analyze` on this source reports exactly
        // "unbound variable `b`".
        let src = "fn a(n) { b(n) } let z = 1; fn b(n) { n } 0";
        let diags = crate::analyze(src).diagnostics;
        assert!(
            diags.iter().any(|d| d.message.contains("unbound variable `b`")),
            "the fixture must be one the language rejects: {diags:?}"
        );
        let n = nav_rxt(src).expect("within the token cap");
        assert_eq!(n.definition_of(n.at(10).expect("a name at 10").0), None, "b is not bound yet");
        // The later `fn b` is still a definition — it is only unreachable FROM `a`.
        assert!(n.definitions().any(|o| o.span == Span::new(31, 32)), "fn b is still defined");
    }

    #[test]
    fn a_deep_chain_indexes_without_overflowing_the_stack() {
        // **A DEFAULT TEST THREAD CANNOT FAIL THIS.** `.cargo/config.toml` sets RUST_MIN_STACK to
        // 32 MiB, so a recursive binder would pass at any depth this input can reach. The
        // `drop_tests` module carries the same problem and the same remedy: an EXPLICIT 512 KiB
        // thread, at the same 40,000 depth. `nav_rxt` and nothing else is called inside it —
        // `analyze` recurses to MAX_TYPE_DEPTH and overflows 512 KiB on its own, which would
        // redden this test for a reason that is not the one it is about.
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let src = format!("let x = 1; {}", vec!["x"; 40_000].join(" + "));
                let n = nav_rxt(&src).expect("within the token cap");
                assert_eq!(n.definitions().count(), 1);
                let last = n.at(src.len() - 1).expect("a name at the end").0;
                assert_eq!(n.definition_of(last), Some(0), "every x in the chain is the one binding");
            })
            .expect("spawn")
            // A genuine stack overflow here aborts the whole process (SIGABRT) rather than making
            // `join` return `Err`, so this `expect` can only ever fire on an ordinary assertion
            // panic inside the closure. A recursive walk still fails the test — not because this
            // message prints, but because there is no process left to print it.
            .join()
            .expect("the spawned thread panicked");
    }

    #[test]
    fn a_lambda_branches_its_own_scope_a_list_walks_every_element_and_a_while_walks_both_arms() {
        // `let x = 1; let f = |x| [x, x]; while f(0) { x }`
        //      ^4          ^15   ^20 ^24 ^27       ^37 ^44
        // Three arms nothing else in this module reaches. A STANDALONE `Expr::Lambda`: its param
        // `x` at 20 shadows the outer one, and its body is `Expr::List`, so both list elements
        // (24 and 27) must resolve to the PARAMETER, not the outer `let` — which also exercises
        // `Expr::List` walking every item rather than just the first. And `Stmt::While`, whose
        // `cond` (the `f` at 37) and `body` (the `x` at 44) are both reachable only if the arm
        // pushes both. The `x` inside `while`'s body is the OUTER `x`: the lambda's branched scope
        // must not have leaked into it.
        let n = nav_rxt("let x = 1; let f = |x| [x, x]; while f(0) { x }").expect("within the token cap");
        let outer_x = n.at(4).expect("a name at 4").0;
        let f = n.at(15).expect("a name at 15").0;
        let param_x = n.at(20).expect("a name at 20").0;
        let list_first = n.at(24).expect("a name at 24").0;
        let list_second = n.at(27).expect("a name at 27").0;
        let cond_f = n.at(37).expect("a name at 37").0;
        let body_x = n.at(44).expect("a name at 44").0;

        assert_eq!(n.definition_of(list_first), Some(param_x), "the list's first element is the PARAMETER");
        assert_eq!(n.definition_of(list_second), Some(param_x), "and so is its second — the whole list is walked");
        assert_eq!(n.definition_of(cond_f), Some(f), "while's cond resolves `f`");
        assert_eq!(n.definition_of(body_x), Some(outer_x), "while's body sees the OUTER x, not the lambda's");
    }

    #[test]
    fn a_leading_parse_error_binds_nothing_and_does_not_disturb_what_follows() {
        // `} let z = 1; z` — the stray `}` recovers into a `Stmt::Error` at 0..1 (see
        // `parser::recovery_makes_progress_on_a_token_it_cannot_start_a_statement_with`), and the
        // `let` after it must resolve exactly as if the `Stmt::Error` were not there.
        let n = nav_rxt("} let z = 1; z").expect("within the token cap");
        assert_eq!(n.definitions().count(), 1, "the error binds nothing");
        let def = n.at(6).expect("a name at 6").0;
        let reference = n.at(13).expect("a name at 13").0;
        assert_eq!(n.definition_of(reference), Some(def));
    }

    /// `let a0 = 0; let a1 = a0; … let a<n-1> = a0;` — five tokens per statement plus `Eof`.
    fn let_chain(n: usize) -> String {
        let mut s = String::from("let a0 = 0;");
        for i in 1..n {
            s.push_str(&format!(" let a{i} = a0;"));
        }
        s
    }

    /// An over-cap file is NOT indexed, which is a different claim from containing no names.
    ///
    /// **The token counts are asserted, not assumed.** The fixture is generated, so a lexer change
    /// that moves the boundary would otherwise leave this quietly comparing two under-cap
    /// programs and passing for the wrong reason.
    #[test]
    fn a_program_over_the_token_cap_is_not_indexed_and_one_under_it_is() {
        let under = let_chain(19_999);
        let over = let_chain(20_000);
        assert_eq!(crate::parser::MAX_TOKENS, 100_000);
        assert_eq!(crate::lexer::lex(&under).0.len(), 99_996);
        assert_eq!(crate::lexer::lex(&over).0.len(), 100_001);

        let indexed = nav_rxt(&under).expect("99,996 tokens is within the cap");
        assert_eq!(indexed.definitions().count(), 19_999);
        assert_eq!(nav_rxt(&over), None);
    }

    /// Recovery is not refusal, and this is the assertion that separates the two states.
    ///
    /// Mapping `Completeness::Recovered` to `None` would leave the cap test above green and redden
    /// only this one, which is what makes the three-state enum earn its third state.
    #[test]
    fn a_file_that_did_not_parse_completely_is_still_indexed() {
        let n = nav_rxt("fn f(a) { a").expect("a recovered file is indexed");
        // `f` and its parameter `a`.
        assert_eq!(n.definitions().count(), 2);
    }

    /// A `.rxt` definition carries the span of the statement that introduces it, which is the
    /// span `documentSymbol` needs and the name span cannot supply.
    #[test]
    fn a_definition_carries_the_extent_of_its_statement() {
        let src = "fn f(a) {\n  let x = 1;\n  x\n}\nlet y = 2;\ny";
        let n = nav_rxt(src).expect("within the token cap");
        let extents: Vec<_> = n
            .definitions()
            .map(|o| (o.name.as_str(), o.def_kind(), (o.span.start, o.span.end), o.extent().map(|e| (e.start, e.end))))
            .collect();
        assert_eq!(
            extents,
            vec![
                ("f", Some(DefKind::Fn), (3, 4), Some((0, 28))),
                ("a", Some(DefKind::Param), (5, 6), None),
                ("x", Some(DefKind::Let), (16, 17), Some((12, 22))),
                ("y", Some(DefKind::Let), (33, 34), Some((29, 39))),
            ]
        );
    }

    /// Each name of a tuple pattern is a `let` of its own, at its own span, with the pattern's statement
    /// as its extent; a reference after it resolves to the name it spells, the second one included.
    #[test]
    fn each_name_of_a_tuple_pattern_is_a_definition() {
        let src = "let t = (1, 2);\nlet (a, b) = t;\na + b";
        let n = nav_rxt(src).expect("within the token cap");
        let defs: Vec<_> = n
            .definitions()
            .map(|o| {
                (
                    o.name.as_str(),
                    o.def_kind(),
                    &src[o.span.start..o.span.end],
                    o.extent().map(|e| &src[e.start..e.end]),
                )
            })
            .collect();
        assert_eq!(
            defs,
            vec![
                ("t", Some(DefKind::Let), "t", Some("let t = (1, 2);")),
                ("a", Some(DefKind::Let), "a", Some("let (a, b) = t;")),
                ("b", Some(DefKind::Let), "b", Some("let (a, b) = t;")),
            ]
        );
        let at = src.rfind('b').expect("the tail's b");
        let use_b = n.at(at).expect("a name at the tail's b").0;
        let def = n.get(n.definition_of(use_b).expect("resolved")).expect("a definition");
        assert_eq!((def.name.as_str(), def.span.start), ("b", src.find("b)").unwrap()));
        // The pattern's value is walked before its names are bound, as a `let`'s is.
        let n = nav_rxt("let a = (1, 2); let (a, b) = a; b").expect("within the token cap");
        let rhs = n.at(30).expect("the right-hand a").0;
        assert_eq!(n.definition_of(rhs), Some(0));
    }

    /// A parameter is navigable and has no extent: its statement is the whole `fn`, which is its
    /// parent's extent and not its own.
    #[test]
    fn a_parameter_has_no_extent() {
        let n = nav_rxt("fn f(a) { a }").expect("within the token cap");
        let a = n.definitions().find(|o| o.name == "a").expect("the parameter is indexed");
        assert_eq!(a.extent(), None);
    }

    #[test]
    fn a_name_under_a_bang_resolves_to_its_binding() {
        // `let x = true; !x`
        //      ^4         ^15
        let n = nav_rxt("let x = true; !x").expect("within the token cap");
        let operand = n.at(15).expect("a name at 15").0;
        assert_eq!(n.get(n.definition_of(operand).expect("resolved")).map(|o| o.span), Some(Span::new(4, 5)));
    }

    /// The span of the definition that the name at `offset` resolves to.
    fn resolves_to(n: &NameIndex, offset: usize) -> Option<Span> {
        let at = n.at(offset)?.0;
        n.get(n.definition_of(at)?).map(|o| o.span)
    }

    /// Types and values are separate namespaces: every `x` in a type position reaches `<x>`, and the
    /// `x` in the value reaches the parameter, though all five are spelled the same.
    #[test]
    fn a_type_parameter_and_a_value_of_the_same_name_resolve_apart() {
        let src = "fn f<x>(x: x) -> x { let y: x = x; y }";
        let n = nav_rxt(src).expect("within the token cap");
        let type_param = Span::new(5, 6);
        let value_param = Span::new(8, 9);
        for offset in [11, 17, 28] {
            assert_eq!(resolves_to(&n, offset), Some(type_param), "the type `x` at {offset}");
        }
        assert_eq!(resolves_to(&n, 32), Some(value_param), "the value `x`");
        assert_eq!(n.get(n.at(5).unwrap().0).and_then(crate::nav::Occurrence::def_kind), Some(DefKind::TypeParam));
        assert_eq!(n.references_to(n.at(5).unwrap().0).count(), 3);
    }

    #[test]
    fn a_nested_type_parameter_shadows_the_outer_one_in_its_own_fn_only() {
        let src = "fn f<T>(a: T) -> T { fn g<T>(b: T) -> T { b } a }";
        let n = nav_rxt(src).expect("within the token cap");
        let outer = Span::new(5, 6);
        let inner = Span::new(26, 27);
        assert_eq!(&src[inner.start..inner.end], "T");
        assert_eq!(resolves_to(&n, 11), Some(outer), "`a: T`");
        assert_eq!(resolves_to(&n, 17), Some(outer), "the outer result");
        assert_eq!(resolves_to(&n, 32), Some(inner), "`b: T`");
        assert_eq!(resolves_to(&n, 38), Some(inner), "the inner result");
    }

    /// A built-in type name is not a name occurrence: nothing defines it, so nothing navigates.
    #[test]
    fn a_built_in_type_name_is_no_occurrence() {
        let n = nav_rxt("let n: List<Nat> = []; n").expect("within the token cap");
        assert!(n.at(7).is_none(), "`List`");
        assert!(n.at(12).is_none(), "`Nat`");
        assert!(n.at(4).is_some(), "the binding `n` still is one");
    }

    #[test]
    fn malformed_declarations_do_not_shadow_valid_type_names() {
        let src = "fn f<T, T, Nat>(x: T, y: Nat) -> T { x }";
        let n = nav_rxt(src).expect("within the token cap");
        assert_eq!(resolves_to(&n, src.find(": T").unwrap() + 2), Some(Span::new(5, 6)));
        assert!(n.at(src.rfind("Nat").unwrap()).is_none());
    }

    #[test]
    fn paths_resolve_to_enums_that_can_declare_a_constructor() {
        let src = "enum Unit { A } enum E {} enum E { Z } (Unit::A, E::Z)";
        let n = nav_rxt(src).expect("within the token cap");
        assert_eq!(resolves_to(&n, src.find("Unit::").unwrap()), None);
        let declared = src.find("E { Z").unwrap();
        assert_eq!(resolves_to(&n, src.find("E::").unwrap()), Some(Span::new(declared, declared + 1)));
        let variant = src.find("Z }").unwrap();
        assert_eq!(resolves_to(&n, src.rfind('Z').unwrap()), Some(Span::new(variant, variant + 1)));
    }

    /// redextape's `type _` is refused and has not taken the name, so what comes after it does. `_` is a name
    /// like any other to an rxC `typedef`.
    #[test]
    fn a_refused_blank_alias_leaves_its_name_to_a_later_type() {
        let src = "type _ = Int; enum _ { A(Int) } _::A(1)";
        let n = nav_rxt(src).expect("within the token cap");
        assert_eq!(resolves(&n, src.rfind('_').unwrap()), Some((Some(DefKind::SumType), src.find("_ {").unwrap())));
        assert_eq!(resolves(&n, src.rfind('A').unwrap()), Some((Some(DefKind::Variant), src.find("A(").unwrap())));
        let src = "type _ = Int; struct _ { x: Int } _ { x: 1 }";
        let n = nav_rxt(src).expect("within the token cap");
        assert_eq!(resolves(&n, src.rfind('_').unwrap()), Some((Some(DefKind::RecordType), src.find("_ {").unwrap())));
        let src = "typedef int _; int main() { _ x = 1; return x; }";
        let n = nav(Language::C, src).expect("within the token cap");
        assert_eq!(resolves(&n, src.rfind('_').unwrap()), Some((Some(DefKind::TypeAlias), src.find("_;").unwrap())));
    }

    /// The checker refuses each of these, and the name still leads to what the file declares under it.
    #[test]
    fn a_type_written_as_another_kind_leads_to_its_declaration() {
        for src in [
            "enum T { A(Nat) } fn f(t: T) -> Nat { match t { T { x } => x, _ => 0 } } f(T::A(1))",
            "enum T { A } T { x: 1 }",
            "struct T { x: Nat } T::A",
            "struct T { x: Nat } match 1 { T::A => 1, _ => 2 }",
        ] {
            let n = nav_rxt(src).expect("within the token cap");
            let mentions: Vec<usize> = src.match_indices('T').map(|(i, _)| i).collect();
            for &at in &mentions {
                assert_eq!(resolves(&n, at).map(|(_, start)| start), Some(mentions[0]), "at {at} of {src}");
            }
            let (def, _) = n.at(mentions[0]).expect("the declared name");
            assert_eq!(n.references_to(def).count(), mentions.len() - 1, "{src}");
        }
    }

    // --- `match` ---

    #[test]
    fn a_name_in_an_arm_resolves_to_its_pattern() {
        let src = "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])";
        let n = nav_rxt(src).expect("within the token cap");
        let use_at = src.find("sum(t)").unwrap() + 4;
        let def = n.definition_of(n.at(use_at).expect("the `t` in `sum(t)`").0).expect("resolved");
        let def = n.get(def).expect("an occurrence");
        assert_eq!(def.span.start, src.find("t @").unwrap());
        assert_eq!(def.def_kind(), Some(crate::nav::DefKind::Pattern));
    }

    #[test]
    fn every_alternative_names_the_first_occurrence() {
        let src = "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }";
        let n = nav_rxt(src).expect("within the token cap");
        let xs: Vec<usize> = src.match_indices('x').map(|(i, _)| i).collect();
        assert_eq!(xs.len(), 3);
        let first = n.at(xs[0]).expect("the first `x`").0;
        for &at in &xs[1..] {
            assert_eq!(n.definition_of(n.at(at).expect("an `x`").0), Some(first), "the `x` at {at}");
        }
        // Outside the arm the name is not in scope.
        let src = "match 1 { x => x, _ => 0 }; x";
        let n = nav_rxt(src).expect("within the token cap");
        let tail = n.at(src.len() - 1).expect("the tail `x`").0;
        assert_eq!(n.definition_of(tail), None);
        // A `let`'s alternatives name its first occurrence too.
        let src = "let ((x, 0) | (0, x), y) = ((0, 5), 1); x + y";
        let n = nav_rxt(src).expect("within the token cap");
        let xs: Vec<usize> = src.match_indices('x').map(|(i, _)| i).collect();
        let first = n.at(xs[0]).expect("the first `x`").0;
        for &at in &xs[1..] {
            assert_eq!(n.definition_of(n.at(at).expect("an `x`").0), Some(first), "the `x` at {at}");
        }
    }

    /// rxML's `a |> f` binds `a` to a minted `$arg` name spanning all of `a`, which no source spells:
    /// it is no definition, and the names inside `a` are still the ones under the cursor.
    #[test]
    fn a_pipes_hidden_binding_is_no_definition_and_hides_no_name() {
        let src = "let double x = x * 2\nlet y = 5\nlet main = (1 + y) |> double\n";
        let n = nav(Language::Ml, src).expect("within the token cap");
        let names: Vec<&str> = n.definitions().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["double", "x", "y"]);
        let y = occurrence_at(src, "y", 0);
        assert_eq!(resolves(&n, occurrence_at(src, "y", 1)), Some((Some(DefKind::Let), y)));
        let (def, _) = n.at(y).expect("the definition of y");
        assert_eq!(n.references_to(def).count(), 1);
    }

    /// The occurrence whose span starts at the `nth` (from 0) appearance of `needle` in `src`.
    fn occurrence_at(src: &str, needle: &str, nth: usize) -> usize {
        src.match_indices(needle).nth(nth).unwrap_or_else(|| panic!("no {needle} #{nth}")).0
    }

    /// The definition an occurrence at `offset` resolves to, as its kind and its start.
    fn resolves(n: &NameIndex, offset: usize) -> Option<(Option<DefKind>, usize)> {
        let (i, _) = n.at(offset)?;
        let def = n.get(n.definition_of(i)?)?;
        Some((def.def_kind(), def.span.start))
    }

    #[test]
    fn a_path_above_its_declaration_reaches_the_type_and_the_variant() {
        let src = "fn leaf() -> Tree { Tree::Leaf } enum Tree { Leaf, Node(Tree, Nat, Tree) } leaf()";
        let n = nav_rxt(src).expect("within the token cap");
        let tree = occurrence_at(src, "Tree", 2);
        let leaf = occurrence_at(src, "Leaf", 1);
        assert_eq!(
            resolves(&n, occurrence_at(src, "Tree", 0)),
            Some((Some(DefKind::SumType), tree)),
            "the return type"
        );
        assert_eq!(
            resolves(&n, occurrence_at(src, "Tree", 1)),
            Some((Some(DefKind::SumType), tree)),
            "the path's type"
        );
        assert_eq!(
            resolves(&n, occurrence_at(src, "Leaf", 0)),
            Some((Some(DefKind::Variant), leaf)),
            "the path's variant"
        );
        assert_eq!(resolves(&n, occurrence_at(src, "Tree", 3)), Some((Some(DefKind::SumType), tree)), "a field");
        let (_, def) = n.at(tree).expect("the declaration's name");
        let extent = def.extent().expect("a declaration has an extent");
        assert_eq!(&src[extent.start..extent.end], "enum Tree { Leaf, Node(Tree, Nat, Tree) }");
        let (_, variant) = n.at(leaf).expect("the variant's name");
        assert_eq!(variant.extent(), None);
    }

    /// `Rose::Rose` names the type `Rose`, then the variant `Rose` among that type's variants; a value of
    /// the same name is neither.
    #[test]
    fn a_type_and_its_variant_of_one_name_resolve_apart() {
        let src = "enum Forest { Empty, Grove(Rose, Forest) } enum Rose { Rose(Nat, Forest) } let Rose = 1; Rose::Rose(Rose, Forest::Empty)";
        let n = nav_rxt(src).expect("within the token cap");
        let ty = occurrence_at(src, "Rose", 1);
        let variant = occurrence_at(src, "Rose", 2);
        let value = occurrence_at(src, "Rose", 3);
        assert_eq!(resolves(&n, occurrence_at(src, "Rose", 0)), Some((Some(DefKind::SumType), ty)), "a field");
        assert_eq!(resolves(&n, occurrence_at(src, "Rose", 4)), Some((Some(DefKind::SumType), ty)), "the path's type");
        assert_eq!(
            resolves(&n, occurrence_at(src, "Rose", 5)),
            Some((Some(DefKind::Variant), variant)),
            "the path's variant"
        );
        assert_eq!(resolves(&n, occurrence_at(src, "Rose", 6)), Some((Some(DefKind::Let), value)), "the argument");
        // A variant its type does not declare points nowhere.
        let src = "enum Rose { Rose(Nat) } Rose::Bud";
        let n = nav_rxt(src).expect("within the token cap");
        let (i, _) = n.at(occurrence_at(src, "Bud", 0)).expect("an occurrence");
        assert_eq!(n.definition_of(i), None);
    }
}
