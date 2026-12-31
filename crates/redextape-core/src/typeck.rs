//! Hindley–Milner type inference (Algorithm W) over the surface AST. A `fn` and an immutable `let`
//! of a syntactic value are generalized (the value restriction); a `let mut`, and a `let` of
//! anything else outside rxML, stay monomorphic.

use crate::ast::{
    BinOp, Block, Expr, FieldInit, MatchArm, MatchForm, Param, Pattern, PatternKind, Program, RangeEnd, RangeValue,
    Stmt, TypeExpr, TypeExprKind, TypeParam, crossed, fn_run_at,
};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::library::{self, OPTION};
use crate::never::{self, Fault};
use crate::parser::MAX_PARSE_DEPTH;
use crate::pattern;
use crate::prelude::{BUILTIN_TYPES, builtin_type, is_blank_type_name, type_env};
use crate::span::Span;
use crate::ty::{
    HEADER_TYPE_NAMES, MAX_INSTANTIATION_WORK, MAX_TY_DEPTH, Scheme, Ty, TyDef, TyDefKind, TyDefs, TypeVars,
    reserve_type, subst_params,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

#[must_use]
pub fn typecheck(program: &Program) -> Vec<Diagnostic> {
    infer_program(program).diags
}

/// Infer the program's top-level result type (the value `run` would produce), fully resolved.
/// `Err` carries the type errors when the program is ill-typed. Used by the AOT backend to decode
/// and print a standalone binary's result without a reference run.
///
/// # Errors
///
/// Returns `Err` with the complete diagnostic list if inference recorded at least one
/// `Severity::Error` diagnostic (the list may also carry non-error diagnostics alongside it) — the
/// caller should report all of them, not just the first.
pub fn result_type(program: &Program) -> Result<Ty, Vec<Diagnostic>> {
    infer_program(program).result_type()
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has run `infer_program`, so a test can check that a front-end pass infers once.
    pub(crate) static INFERENCES: Cell<usize> = const { Cell::new(0) };
}

/// Infer `program` once, for a caller that reads more than one of `typecheck`, `result_type` and the
/// tables `desugar` lowers by: each of those infers the whole program again when called on its own.
#[must_use]
pub(crate) fn infer(program: &Program) -> Inferred {
    infer_program(program)
}

impl Inferred {
    /// What `typecheck` returns.
    #[must_use]
    pub(crate) fn diagnostics(&self) -> &[Diagnostic] {
        &self.diags
    }

    /// What `result_type` returns.
    ///
    /// # Errors
    ///
    /// As `result_type`'s.
    pub(crate) fn result_type(&self) -> Result<Ty, Vec<Diagnostic>> {
        if self.diags.iter().any(|d| d.severity == crate::diagnostic::Severity::Error) {
            return Err(self.diags.clone());
        }
        Ok(self.ty())
    }

    /// The result type of a program this run found no error in.
    pub(crate) fn ty(&self) -> Ty {
        crate::ty::with_defs(self.ty.clone(), &self.defs)
    }

    /// What `node_types_and_defs` returns.
    pub(crate) fn tables(&self) -> (&NodeTypes, &TyDefs) {
        (&self.node_types, &self.defs)
    }
}

/// What a `NodeTypes` entry records the type of, at the span of the node it keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TypedSite {
    /// The operand type of an `==`, `!=`, `+` or ordering, at the operator's own span (no two `Binary`
    /// nodes share one), or of a compound `+=` at its statement's span. `desugar` reads it to lower a
    /// comparison of `Bool`s, strings, lists, tuples or declared types, which the backends cannot compare
    /// as numbers, and a `+` or ordering of `String`s.
    Operands,
    /// The record type a field is read from or stored into: at a `p.x` access's own span, or at a field's
    /// name span in the path of `p.x = e`. `desugar` reads it to find the field's place among the cells.
    Field,
    /// The receiver type of a method call the standard library answers, at the whole call's span.
    /// `desugar` reads it to pick which type's method a name several types share (`len`) means.
    Receiver,
    /// The type of an rxML `fst` or `snd` that no binding answers, at the name's span. `desugar` reads
    /// it to lower the name to a one-parameter function that takes its part of a pair.
    PairPart,
    /// The type of a value that may go unread: a `let`'s, a `let (a, b)`'s or an assignment's value, a
    /// `for` loop's list or bounds, a `match`'s scrutinee, a record literal's base, an expression statement,
    /// or one of `desugar::kept_parts`, at the value's own span. `desugar` reads it for the shape the
    /// λ-calculus walks the value in, so that a fault in a value nothing reads still happens there. A
    /// variable nothing constrains is `Nat` here (`Infer::settle_unconstrained`): only a value that never
    /// arrives, like `head([])`'s, can have such a type, and any shape walks that into its fault.
    Value,
    /// The operand type of an explicit rxC `(int)e` or `(nat)e` cast, at the cast's own span. `desugar`
    /// reads it to pick `$int`, `$nat`, or a no-op when the operand already has the target type.
    Cast,
    /// The resolved type (`Int` or `Nat`) of an unsuffixed integer literal expression or pattern, at its
    /// own span. `desugar` reads it to emit `Core::Nat`/`Check::Nat` vs `Core::Int`/`Check::Int`, and
    /// `hover` reads it to show the inferred type.
    Literal,
    /// The resolved bound type (`Int` or `Nat`) of an `Expr::Range` or `Stmt::For`, at its own span.
    /// `desugar` reads it to pick `$range_int`/`$range_inclusive_int` and signed loop ops vs unsigned.
    Range,
    /// The receiver type of a field or method that was not found, where `Field` or `Receiver` would have
    /// stood: a field access's or a whole call's span, or a field's name span in an assignment's path. Only
    /// `complete` reads it. A variable here is a type nothing in the program settles; a declared type
    /// parameter, which has no field or method, is recorded as `Unit`, which has none either, also where it is a
    /// list's item.
    Missing,
    /// Beside a `Missing`, the other types its receiver could have been, as a tuple: none, unless its own is only
    /// what the checker makes of one nothing settled, as an `Int` is of any number. Only `complete` reads it.
    Others,
}

/// The resolved type at each typed site of a program, for `desugar` to read what lowering a node needs.
pub type NodeTypes = HashMap<(Span, TypedSite), Ty>;

/// Infer `program` and return the resolved type at each of its typed sites. An ill-typed program still
/// gets a table: a comparison whose type stayed open reads `Int`, as on a well-typed one.
#[must_use]
pub fn node_types(program: &Program) -> NodeTypes {
    infer_program(program).node_types
}

/// The library types `program` declares at its top level with another shape (`Decls::mismatched`): a use of a
/// library function whose type mentions one is refused, so completion does not offer it.
#[must_use]
pub(crate) fn reshaped_library_types(program: &Program) -> BTreeSet<String> {
    declare(program).0.mismatched
}

/// `node_types`, with the types the program declares from the same inference run: what `desugar` reads to
/// lower a comparison of declared types field by field.
#[must_use]
pub(crate) fn node_types_and_defs(program: &Program) -> (NodeTypes, TyDefs) {
    let inferred = infer_program(program);
    (inferred.node_types, inferred.defs)
}

/// What one inference run over a whole program found. `typecheck`, `result_type` and `node_types` each
/// read one field of it, so the three cannot disagree about a program.
pub(crate) struct Inferred {
    diags: Vec<Diagnostic>,
    ty: Ty,
    node_types: NodeTypes,
    /// The program's declared types, which `result_type` wraps the result's in.
    defs: TyDefs,
}

/// The types a program declares, built before any body is checked and shared by every inference run over it,
/// the replays and the dead-code checks included.
#[derive(Default)]
struct Decls {
    defs: TyDefs,
    /// Each declared `enum`'s constructors, in declaration order: `Option::Some` is
    /// `forall T. (T) -> Option<T>` and `Option::None` is `forall T. Option<T>`. A scheme's variables
    /// belong to no inference run, so each use instantiates it as a library scheme is.
    ctors: HashMap<String, Vec<(String, Scheme)>>,
    /// The span of every declaration at the program's top level, the refused ones included; one
    /// anywhere else is reported where `infer_stmt` meets it.
    top: HashSet<Span>,
    /// The accepted `enum`s as coverage reads them: the same table lints and desugar build.
    sums: pattern::Sums,
    /// Each rxC `enum` tag, a name for `Int` wherever a type is written.
    enums: HashSet<String>,
    /// Each type alias's name and the type it stands for wherever a type is written. A variable in one is a
    /// part that was refused and reported, or that nests an rxC type too deep, and each use of redextape's takes a
    /// fresh one there; `REFUSED_ALIAS` is an alias refused whole.
    aliases: HashMap<String, Ty>,
    /// What the declarations left of `Infer::alias_type_work`, which `infer_program`'s runs start from. A library
    /// file, which `fn_schemes` reads, declares no alias.
    alias_type_work: Option<usize>,
    /// Each library type the program declares at its top level with another shape. Library code lowers
    /// against the program's declaration of the name, so a method whose type mentions it would build or
    /// read the program's values by the library's shape; a call of one is refused.
    mismatched: BTreeSet<String>,
    /// Where each of the program's own record types is declared: an rxML field read on an open receiver
    /// takes only a type declared before it, as the parser names a literal's type.
    record_spans: HashMap<String, Span>,
}

/// What a type alias stands for once it is refused, and until its target is read.
const REFUSED_ALIAS: Ty = Ty::Var(u32::MAX);

/// How many names the message for an alias that stands for itself writes before it ends in `…`.
const MAX_CYCLE_NAMES: usize = 8;

/// A type alias as its declaration writes it: its name, the name's span and its target.
type WrittenAlias<'s> = (&'s str, Span, &'s TypeExpr);

/// One accepted declaration: its name, its definition and its constructors' schemes.
type Declared = (String, TyDef, Vec<(String, Scheme)>);

/// Why a type cannot be declared as `name`: a built-in type's, a compiled header's or a declared type's. Only
/// redextape spells its built-in types as headers do, so in another language such a name is the header's.
fn taken_type_name(language: Language, decls: &Decls, name: &str) -> Option<String> {
    if language == Language::Redextape && BUILTIN_TYPES.iter().any(|(b, _)| *b == name) {
        Some(format!("`{name}` is a built-in type and cannot be declared"))
    } else if HEADER_TYPE_NAMES.contains(&name) {
        Some(format!("`{name}` is reserved by compiled headers"))
    } else if decls.defs.contains_key(name) || decls.enums.contains(name) || decls.aliases.contains_key(name) {
        Some(format!("the type `{name}` is declared twice"))
    } else {
        None
    }
}

/// Collect the program's types before any body is checked, the library's it does not declare at its top
/// level first (`library::types_for`), and note each library type it declares with another shape.
fn declare(program: &Program) -> (Decls, Vec<Diagnostic>) {
    let library = library::types_for(program).map(|t| (&t.stmt, false));
    let own = program.block.stmts.iter().map(|stmt| (stmt, true));
    let (mut decls, diags) = declare_stmts(program.language, program.curried, library.chain(own));
    for t in library::types(program.language) {
        let name = t.name();
        if !library::declares_at_top(program, name) {
            continue;
        }
        let (shipped, _) = declare_stmts(program.language, program.curried, std::iter::once((&t.stmt, false)));
        let same = |a: &TyDef, b: &TyDef| a.params.len() == b.params.len() && a.kind == b.kind;
        if !decls.defs.get(name).zip(shipped.defs.get(name)).is_some_and(|(a, b)| same(a, b)) {
            decls.mismatched.insert(name.to_string());
        }
    }
    decls.sums = pattern::Sums::of(program);
    debug_assert!(decls.ctors.iter().all(|(name, ctors)| {
        decls.sums.get(name).is_some_and(|sum| sum.variants.iter().map(|(v, _)| v).eq(ctors.iter().map(|(v, _)| v)))
    }));
    (decls, diags)
}

/// Read each alias's target into `inf`'s table. An rxC or rxML target names only the aliases above it, and
/// rxML's parser orders a group that way, so theirs are read as they come. redextape's may stand in any order:
/// the aliases a target names are read before it, and a set of them that reach one another is refused at its
/// first. An alias refused here keeps `REFUSED_ALIAS`, which it was noted with. Iterative over a chain of
/// aliases, which only `MAX_TOKENS` bounds.
fn resolve_aliases(inf: &mut Infer<'_>, aliases: &[WrittenAlias<'_>]) {
    if inf.language != Language::Redextape {
        // A name whose alias is still to come is an unknown type, not a refused one.
        if let Some(decls) = Rc::get_mut(&mut inf.decls) {
            decls.aliases.clear();
        }
        for &alias in aliases {
            inf.read_alias(alias, false);
        }
        return;
    }
    let at: HashMap<&str, usize> = aliases.iter().enumerate().map(|(i, (name, ..))| (*name, i)).collect();
    let named: Vec<Vec<usize>> = aliases
        .iter()
        .map(|(_, _, target)| {
            let mut out = Vec::new();
            aliases_named(target, &at, &mut out);
            out
        })
        .collect();
    let mut oversized = vec![false; aliases.len()];
    for group in crate::desugar::strongly_connected(&named) {
        let alias @ (name, name_span, _) = aliases[group[0]];
        if let Some(cycle) = alias_cycle(&named, &group) {
            let mut shown: Vec<String> =
                cycle.iter().take(MAX_CYCLE_NAMES).map(|&i| format!("`{}`", aliases[i].0)).collect();
            shown.push(if cycle.len() > MAX_CYCLE_NAMES { "…".to_string() } else { format!("`{name}`") });
            inf.error(name_span, format!("the type alias `{name}` stands for itself: {}", shown.join(" → ")));
            continue;
        }
        let names_oversized = named[group[0]].iter().any(|&i| oversized[i]);
        oversized[group[0]] = inf.read_alias(alias, names_oversized);
    }
    inf.diags.sort_by_key(|d| d.span.start);
}

/// Add to `out` the index `at` gives each alias `ty` names, in the order it names them. Recursive, bounded
/// by the parser's `MAX_PARSE_DEPTH`.
fn aliases_named(ty: &TypeExpr, at: &HashMap<&str, usize>, out: &mut Vec<usize>) {
    let parts = match &ty.kind {
        TypeExprKind::Infer | TypeExprKind::Refused { .. } => return,
        TypeExprKind::Named { name, args, .. } => {
            out.extend(at.get(name.as_str()));
            args
        }
        TypeExprKind::Tuple(parts) => parts,
        TypeExprKind::Fun { params, .. } => params,
    };
    for part in parts {
        aliases_named(part, at, out);
    }
    if let TypeExprKind::Fun { ret, .. } = &ty.kind {
        aliases_named(ret, at, out);
    }
}

/// The shortest way from the first alias of `group`, a strongly connected set sorted ascending, back to
/// itself, starting at it; `None` for a lone alias that does not name itself.
fn alias_cycle(named: &[Vec<usize>], group: &[usize]) -> Option<Vec<usize>> {
    let first = *group.first()?;
    let mut reached_from: HashMap<usize, usize> = HashMap::new();
    let mut queue = VecDeque::from([first]);
    while let Some(i) = queue.pop_front() {
        for &j in &named[i] {
            if j == first {
                let mut cycle: Vec<usize> = std::iter::successors(Some(i), |i| reached_from.get(i).copied()).collect();
                cycle.reverse();
                return Some(cycle);
            }
            if group.binary_search(&j).is_ok() && !reached_from.contains_key(&j) {
                reached_from.insert(j, i);
                queue.push_back(j);
            }
        }
    }
    None
}

/// Declare `stmts`, each beside whether it is the program's own top-level statement: first every name
/// with its parameters, so the declarations may name each other in any order, then each variant's fields
/// against those names. A refused declaration is reported here and declares nothing, so a later use of
/// it reads as unknown. Only a program's own declaration is in `top`: a library type's span is in
/// another file, and a nested declaration at the same offsets must still be refused.
#[allow(
    clippy::too_many_lines,
    reason = "one pass names every kind of declaration, so later ones can be refused against it"
)]
fn declare_stmts<'s>(
    language: Language,
    curried: bool,
    stmts: impl Iterator<Item = (&'s Stmt, bool)>,
) -> (Decls, Vec<Diagnostic>) {
    let mut decls = Decls::default();
    let mut diags = Vec::new();
    let mut accepted: Vec<&Stmt> = Vec::new();
    let mut aliases: Vec<WrittenAlias<'_>> = Vec::new();
    for (stmt, own) in stmts {
        if let Stmt::TypeAlias { name, name_span, target, span } = stmt {
            if own {
                decls.top.insert(*span);
            }
            let refusal = if is_blank_type_name(language, name) {
                Some("`_` cannot name a type alias".to_string())
            } else {
                taken_type_name(language, &decls, name)
            };
            if let Some(msg) = refusal {
                diags.push(Diagnostic::error(*name_span, msg));
                continue;
            }
            // What it stands for is read once every name is declared.
            aliases.push((name, *name_span, target));
            decls.aliases.insert(name.clone(), REFUSED_ALIAS);
            continue;
        }
        if let Stmt::IntConsts { name, span, .. } = stmt {
            if own {
                decls.top.insert(*span);
            }
            if let Some((name, name_span)) = name {
                match taken_type_name(language, &decls, name) {
                    Some(msg) => diags.push(Diagnostic::error(*name_span, msg)),
                    None => {
                        decls.enums.insert(name.clone());
                    }
                }
            }
            continue;
        }
        let (name, name_span, type_params, span, kind) = match stmt {
            Stmt::SumType { name, name_span, type_params, span, .. } => {
                (name, name_span, type_params, span, TyDefKind::Sum(Vec::new()))
            }
            Stmt::RecordType { name, name_span, type_params, span, .. } => {
                (name, name_span, type_params, span, TyDefKind::Record(Vec::new()))
            }
            _ => continue,
        };
        if own {
            decls.top.insert(*span);
        }
        let refusal = if is_blank_type_name(language, name) {
            let what = if matches!(stmt, Stmt::SumType { .. }) { "an enum" } else { "a struct" };
            Some(format!("`_` cannot name {what}"))
        } else {
            taken_type_name(language, &decls, name)
        };
        let refusal = refusal.or_else(|| {
            matches!(stmt, Stmt::SumType { variants, .. } if variants.is_empty())
                .then(|| format!("`{name}` declares no variants"))
        });
        if let Some(msg) = refusal {
            diags.push(Diagnostic::error(*name_span, msg));
            continue;
        }
        let mut params: Vec<String> = Vec::new();
        for tp in type_params {
            let msg = if BUILTIN_TYPES.iter().any(|(b, _)| *b == tp.name) {
                format!("`{}` is a built-in type and cannot name a type parameter", tp.name)
            } else if HEADER_TYPE_NAMES.contains(&tp.name.as_str()) {
                format!("`{}` is reserved by compiled headers", tp.name)
            } else if params.contains(&tp.name) {
                format!("type parameter `{}` is declared twice", tp.name)
            } else {
                params.push(tp.name.clone());
                continue;
            };
            diags.push(Diagnostic::error(tp.span, msg));
        }
        decls.defs.insert(name.clone(), TyDef { params, kind });
        if own && matches!(stmt, Stmt::RecordType { .. }) {
            decls.record_spans.insert(name.clone(), *span);
        }
        accepted.push(stmt);
    }
    // Fields are read as annotations are, with a definition's parameters as positional variables. Those
    // variables, and any a bad field leaves behind, are numbered far above anything a run makes.
    let mut inf = Infer::new(language, curried, HashSet::new());
    inf.next = u32::MAX / 2;
    inf.decls = Rc::new(Decls {
        defs: decls.defs.clone(),
        enums: decls.enums.clone(),
        aliases: std::mem::take(&mut decls.aliases),
        ..Decls::default()
    });
    resolve_aliases(&mut inf, &aliases);
    let mut built: Vec<Declared> = Vec::new();
    for stmt in accepted {
        if let Stmt::RecordType { name, fields, .. } = stmt {
            let params = decls.defs[name].params.clone();
            let scope: Vec<_> = (0u32..).zip(&params).map(|(i, p)| (p.clone(), Ty::Var(i))).collect();
            let kind = TyDefKind::Record(inf.record_fields(&scope, fields));
            built.push((name.clone(), TyDef { params, kind }, Vec::new()));
            continue;
        }
        let Stmt::SumType { name, variants, .. } = stmt else { continue };
        let params = decls.defs[name].params.clone();
        let scope: Vec<(String, Ty)> = (0u32..).zip(&params).map(|(i, p)| (p.clone(), Ty::Var(i))).collect();
        let result = Ty::Named(name.clone(), (0u32..).zip(&params).map(|(i, _)| Ty::Var(i)).collect());
        let mut sum: Vec<(String, Vec<Ty>)> = Vec::new();
        let mut ctors: Vec<(String, Scheme)> = Vec::new();
        let mut names: HashSet<&str> = HashSet::new();
        for v in variants {
            if !names.insert(&v.name) {
                inf.error(v.span, format!("`{}` is declared twice in `{name}`", v.name));
                continue;
            }
            let fields: Vec<_> = v.fields.iter().map(|f| inf.declared_field_type(&scope, f)).collect();
            let ty = if fields.is_empty() { result.clone() } else { Ty::Fun(fields.clone(), Box::new(result.clone())) };
            let mut vars: Vec<u32> = (0u32..).take(params.len()).collect();
            inf.free_vars(&ty, &mut vars);
            vars.sort_unstable();
            vars.dedup();
            ctors.push((v.name.clone(), Scheme { vars, ty }));
            sum.push((v.name.clone(), fields));
        }
        built.push((name.clone(), TyDef { params, kind: TyDefKind::Sum(sum) }, ctors));
    }
    diags.append(&mut inf.diags);
    decls.alias_type_work = inf.alias_type_work;
    if let Some(shared) = Rc::get_mut(&mut inf.decls) {
        decls.aliases = std::mem::take(&mut shared.aliases);
    }
    for (name, def, ctors) in built {
        if matches!(&def.kind, TyDefKind::Sum(_)) {
            decls.ctors.insert(name.clone(), ctors);
        }
        decls.defs.insert(name, def);
    }
    (decls, diags)
}

fn infer_program(program: &Program) -> Inferred {
    #[cfg(test)]
    INFERENCES.with(|n| n.set(n.get() + 1));
    let (decls, mut decl_diags) = declare(program);
    let decls = Rc::new(decls);
    let kept = Rc::new(crate::desugar::kept_parts(program));
    let (ty, mut inf) = infer_with_replay(|shared| {
        let mut inf = Infer::new(program.language, program.curried, shared);
        inf.decls = Rc::clone(&decls);
        inf.alias_type_work = decls.alias_type_work;
        inf.kept = Rc::clone(&kept);
        inf.current_span = program.block.span;
        let mut env = TyEnv::new();
        for (name, scheme) in type_env() {
            env.insert(name, scheme, false);
        }
        let ty = inf.infer_block(&env, &program.block);
        (ty, inf)
    });
    // Exit placement diagnostics come first, but do not decide which inference pass to keep. The
    // declarations' own come next, ahead of any body's.
    let mut diags = crate::exits::check(&program.block);
    diags.append(&mut decl_diags);
    diags.append(&mut inf.diags);
    inf.diags = diags;
    inf.finish(&ty)
}

fn infer_with_replay<'a, Output>(run: impl Fn(HashSet<Span>) -> (Output, Infer<'a>)) -> (Output, Infer<'a>) {
    let checked = |shared| {
        let (output, mut inf) = run(shared);
        let shared = inf.shared_projection_sources();
        inf.settle_constraints();
        (output, inf, shared)
    };
    let (output, inferred, mut shared) = checked(HashSet::new());
    while !shared.is_empty() {
        // Early generalization can hide constraints that source-order inference shares. Keep
        // the implicated ordinary signatures shared on a fresh pass, and use that pass only
        // if all of its constraints agree. Independent generic schemes retain their meaning.
        let (retry_output, retry, more) = checked(shared.clone());
        if retry.diags.is_empty() && retry.expansion_limit.get().is_none() {
            return (retry_output, retry);
        }
        // Resolving one projection can expose the shape needed by another. Each retry must
        // discover a new ordinary component; a fixed set cannot change on another pass.
        let previous = shared.len();
        shared.extend(more);
        if shared.len() == previous {
            break;
        }
    }
    (output, inferred)
}

fn contains_tuple(ty: &Ty) -> bool {
    match ty {
        Ty::Tuple(_) => true,
        Ty::List(elem) => contains_tuple(elem),
        Ty::Fun(params, result) => params.iter().any(contains_tuple) || contains_tuple(result),
        Ty::Named(_, args) => args.iter().any(contains_tuple),
        Ty::WithDefs(_, root) => contains_tuple(root),
        Ty::Var(_) | Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => false,
    }
}

/// The generalized scheme of each top-level `fn` of `program`, in source order, the diagnostics
/// inference recorded and the typed sites it found, discarded code's included: what
/// `library::Library::build` keeps and checks for a library file, which it checks against the builtins
/// alone and the library's types. Every statement is taken as one run of `fn`s, as `build` refuses any
/// other statement before it asks; a non-`fn` statement here is skipped by `infer_fn_run`.
pub(crate) fn fn_schemes(program: &Program) -> (Vec<(String, Scheme)>, Vec<Diagnostic>, NodeTypes) {
    let (decls, mut decl_diags) = declare(program);
    let decls = Rc::new(decls);
    let ((env, mark), mut inf) = infer_with_replay(|shared| {
        let mut inf = Infer::new(program.language, program.curried, shared);
        inf.current_span = program.block.span;
        inf.decls = Rc::clone(&decls);
        let mut env = TyEnv::new();
        for (name, scheme) in type_env() {
            env.insert(name, scheme, false);
        }
        let mark = env.mark();
        inf.infer_fn_run(&mut env, &program.block.stmts);
        ((env, mark), inf)
    });
    let schemes = env.stack[mark..]
        .iter()
        .map(|b| (b.name.to_string(), Scheme { vars: b.scheme.vars.clone(), ty: inf.resolve(&b.scheme.ty) }))
        .collect();
    let mut diags = crate::exits::check(&program.block);
    diags.append(&mut decl_diags);
    diags.append(&mut inf.diags);
    inf.diags = diags;
    let inferred = inf.finish(&Ty::Unit);
    (schemes, inferred.diags, inferred.node_types)
}

/// A typed operator whose operands met at one type: an `==` or `!=`, a `+` (or `+=`), or an ordering.
/// Its span, its operator and its operands' type. It waits in `operand_pending` while that type still
/// holds a variable, and is checked once it is ground: `==` against `comparable`, `+` against `addable`,
/// an ordering against `orderable`.
struct OperandSite {
    span: Span,
    op: BinOp,
    ty: Ty,
    /// False when the operands failed to unify, which was reported already: one bad comparison gets one
    /// error.
    check: bool,
    /// A compound assignment's `+=`, which its message spells so.
    compound: bool,
    free: Free,
}

/// An unsuffixed integer literal expression or pattern awaiting final `Int`/`Nat` resolution and
/// range validation (`<= i64::MAX` when `Int`).
struct LiteralSite {
    span: Span,
    value: u64,
    ty: Ty,
}

/// A deferred call to an overloaded numeric/element-typed method (`to_string`, `sum`, `sort`) whose
/// receiver (`{integer}` or `List<{integer}>`) is still open.
struct MethodSite {
    span: Span,
    recv: Ty,
    elem_var: u32,
    free: Free,
}

/// A range expression or `for` loop whose bound type is still open.
struct RangeSite {
    span: Span,
    ty: Ty,
    free: Free,
}

/// An rxC cast `(int)e` or `(nat)e` whose operand was an open flexible variable.
struct CastSite {
    span: Span,
    operand_span: Span,
    ty: Ty,
    dst: Ty,
    free: Free,
}

struct ProjectionSite {
    recv: Ty,
    result: Ty,
    index: u64,
    span: Span,
    body: Option<usize>,
}

#[derive(Default)]
struct ProjectionScope {
    body: Option<usize>,
    early_env_mark: Option<usize>,
    pending: Vec<ProjectionSite>,
    shared_signatures: Vec<Ty>,
    /// Quantified variables of provisional ordinary schemes and their fresh instances.
    ordinary_origins: HashMap<u32, HashSet<Span>>,
}

struct OrdinaryInstances {
    group: Span,
    vars: Vec<u32>,
}

/// Whether `ty` mentions the declared type `name`. Types match by name, so a program's own type of a
/// library type's name is the one a library scheme mentions.
pub(crate) fn mentions(ty: &Ty, name: &str) -> bool {
    let mut work = vec![ty];
    while let Some(ty) = work.pop() {
        match ty {
            Ty::Named(n, args) => {
                if n == name {
                    return true;
                }
                work.extend(args);
            }
            Ty::List(e) => work.push(e),
            Ty::Fun(ps, r) => {
                work.extend(ps);
                work.push(r);
            }
            Ty::Tuple(ps) => work.extend(ps),
            Ty::WithDefs(_, root) => work.push(root),
            Ty::Var(_) | Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
        }
    }
    false
}

/// The variables free in a type a generalization reads again and again, a binding's or a pending site's,
/// as `Infer::refresh` last found them. The type is priced and read again only once one of them is
/// bound, or `Infer::rebound` moves: until then it resolves to what it did, so a long program does not
/// walk every type in scope at every `let`.
#[derive(Default)]
struct Free {
    /// Each variable once, or `None` before the first reading.
    vars: RefCell<Option<Vec<u32>>>,
    /// How many variables `Infer::bind` had bound at that reading.
    at: Cell<usize>,
}

impl Free {
    fn is_ground(&self) -> bool {
        self.vars.borrow().as_ref().is_some_and(Vec::is_empty)
    }
}

/// One `let`-scope entry.
#[derive(Clone)]
struct Binding {
    /// Shared, as the scheme is: every block copies the scope it opens in.
    name: Rc<str>,
    /// Scopes share immutable schemes so a closure body need not copy the enclosing signatures.
    scheme: Rc<Scheme>,
    mutable: bool,
    /// A diagnostic-only suffix can capture this binding before its siblings finish inference.
    fn_id: Option<u32>,
    /// Of `scheme.ty`, shared by the copies of this binding in the scopes of one inference run.
    free: Rc<Free>,
    /// The variables that a `let` of no syntactic value left open in `scheme.ty`, if a closure around the
    /// value would have them at any type: for `one_type_name`.
    left_open: Option<Rc<[u32]>>,
}

impl Binding {
    fn new(name: Rc<str>, scheme: Scheme, mutable: bool, fn_id: Option<u32>) -> Self {
        Binding { name, scheme: Rc::new(scheme), mutable, fn_id, free: Rc::default(), left_open: None }
    }

    /// Give this copy of the binding another type, which nothing has read yet.
    fn set_scheme(&mut self, scheme: Scheme) {
        self.scheme = Rc::new(scheme);
        self.free = Rc::default();
    }
}

/// What `infer_fn_run`'s first pass builds for one `fn` of a run: its parameter, result and whole
/// function types, and its declared type parameters as `(span, name, rigid variable)`.
struct Sig {
    param_tys: Vec<Ty>,
    ret: Ty,
    /// The written result was refused, so `ret` says nothing of what the function gives.
    ret_refused: bool,
    fun: Ty,
    declared: Vec<(Span, String, u32)>,
    id: u32,
}

struct RecursiveParam {
    // The first declared parameter's fresh id identifies the component even during nested runs.
    component: u32,
    // A class can include one parameter from each member, never two of the same member.
    owners: HashSet<usize>,
}

/// What an open variable can still be, the least first, so that of two uses the lesser says it. `Mapped` is of a
/// variable `map` made a list, which could have been an `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum OpenTo {
    Number,
    /// What `+` and `sort` take: a number or a `String`.
    Added,
    /// What `<` and `contains` take: a number, a `String` or a `Char`.
    Ordered,
    Mapped,
    Any,
}

#[derive(Clone, Copy)]
enum EqDefault {
    Defer,
    Int,
}

#[derive(Default)]
struct TyEnv {
    stack: Vec<Binding>,
    /// The type names in scope for annotations, innermost last: each declared type parameter with the
    /// rigid variable it stands for. Built-in names are not here; `resolve_type` falls back to them.
    types: Vec<(String, Ty)>,
}

impl TyEnv {
    fn new() -> Self {
        TyEnv::default()
    }

    fn insert(&mut self, name: String, scheme: Scheme, mutable: bool) {
        self.stack.push(Binding::new(name.into(), scheme, mutable, None));
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.stack.iter().rev().find(|b| &*b.name == name)
    }

    /// A cheap scope marker: bindings pushed after this length are dropped by `truncate`.
    fn mark(&self) -> usize {
        self.stack.len()
    }

    fn truncate(&mut self, mark: usize) {
        self.stack.truncate(mark);
    }
}

/// Maximum recursion depth of `infer_expr`/`infer_block` before inference gives up on a branch.
/// Every nested expression and block passes through one of these two functions, so counting their
/// combined recursion depth bounds the typechecker's native stack usage; input nested deeper than
/// this yields a `Diagnostic` instead of a typechecker stack overflow (an uncatchable process
/// abort). Set at roughly half the depth that overflows an 8 MiB debug main thread.
const MAX_TYPE_DEPTH: u32 = 1500;
const MAX_FIELD_TYPE_WORK: usize = 16 * MAX_INSTANTIATION_WORK;

/// What is wrong with the `else` block of a `let … else` that has this fault, and where. The block with its braces is
/// at `whole`.
fn else_refusal(fault: Fault, whole: Span) -> (Span, &'static str) {
    match fault {
        Fault::Stays => (whole, "the `else` block must leave: end it with `return`, `break`, `continue` or `panic`"),
        Fault::Follows(at) => (at, "nothing may follow the exit here: remove this, or end the statement with `;`"),
        Fault::LoopFollows(at) => (at, "nothing may follow the exit here: remove this"),
        Fault::Holds(at) => (at, "the `else` block cannot end in a value: end the statement with `;`"),
        Fault::DeadArm(at) => (
            at,
            "every arm must leave here, one that is never reached too: remove this one, or end it with `return`, \
             `break`, `continue` or `panic`",
        ),
    }
}

/// A loop a `break` may leave: a `while`, `for` or step loop, which has no value, or a `loop`,
/// with the type its `break`s give it.
enum LoopTarget {
    Statement,
    Value(Ty),
}

#[derive(Clone, Copy)]
enum ReturnSite {
    None,
    Single(Span),
    Ambiguous,
}

/// The result of a function or closure body being checked.
struct Returns {
    ty: Ty,
    /// The types of the body's own parameters.
    params: Vec<Ty>,
    site: ReturnSite,
    /// The first `?` that made an open result an `Option`: where a result that turns out to be something
    /// else is reported.
    question: Option<Span>,
    /// The open result that `?` made an `Option`, until the `?` is refused, and the open type inside that `Option`.
    opened: Option<(u32, u32)>,
    /// A `?` in this body has been refused for the body's result, which is reported once.
    refused: bool,
    /// The result is written, with an error of its own, so whether it is an `Option` is not known.
    unknown: bool,
}

impl Returns {
    fn new(ty: Ty, params: Vec<Ty>) -> Self {
        Returns { ty, params, site: ReturnSite::None, question: None, opened: None, refused: false, unknown: false }
    }
}

enum DeadSite<'a, Scrutinee> {
    Items(&'a [Stmt], Option<&'a Expr>),
    Arm(&'a MatchArm, Scrutinee),
}

struct DeadCode<'a, Scrutinee> {
    env: TyEnv,
    site: DeadSite<'a, Scrutinee>,
    depth: u32,
}

struct SettledScrutinee {
    ty: Ty,
    rigid: HashMap<u32, String>,
}

struct SettledDeadCode<'a> {
    code: DeadCode<'a, Rc<SettledScrutinee>>,
    rigid: HashMap<u32, String>,
    int_vars: HashSet<u32>,
    quiet: HashSet<u32>,
    next: u32,
}

struct Infer<'a> {
    subst: HashMap<u32, Ty>,
    /// Every variable `subst` binds, in the order `bind` bound them: what has changed since a count of
    /// them was taken.
    bound: Vec<u32>,
    /// The count of `bound` before which no reading of a `Free` holds: `refuse_question` gives variables that are
    /// bound already another type.
    rebound: usize,
    next: u32,
    diags: Vec<Diagnostic>,
    depth: u32,
    /// Flexible type variables constrained to be either `Ty::Int` or `Ty::Nat`.
    /// Never rigid, never quantified in `Scheme::vars`.
    int_vars: HashSet<u32>,
    /// What the uses of an open variable leave it, where `int_vars` does not say it.
    narrowed: HashMap<u32, OpenTo>,
    /// The variables in each `Missing` site's receiver that were numbers already where the site was noted.
    numbers_at: HashMap<Span, HashSet<u32>>,
    /// The variables the checker chose a type for only because nothing had settled them, and what else each could
    /// have been. A receiver that is one was open where it was written (`resolve_missing`).
    defaulted: HashMap<u32, OpenTo>,
    /// Type variables that are open only because a `?`, a call or a name was refused, with what was made of them: a
    /// lookup that needs a known type adds no error on one. Empty in a program with no such refusal.
    quiet: HashSet<u32>,
    /// Typed-operator sites whose operand type is still open. A site leaves once its type is ground.
    operand_pending: Vec<OperandSite>,
    /// Pending unsuffixed integer literal sites (expressions and patterns).
    literal_pending: Vec<LiteralSite>,
    /// Pending overloaded numeric/element-typed method calls (`sum`, `sort`, `to_string`).
    method_pending: Vec<MethodSite>,
    /// Pending `Expr::Range` and `Stmt::For` sites whose bound type is still open.
    range_pending: Vec<RangeSite>,
    /// Pending rxC casts whose operand was an open flexible variable.
    cast_pending: Vec<CastSite>,
    /// The typed sites recorded so far. A comparison's enters once its operand type is ground, checked and
    /// final; any other's enters as inferred, and `finish` resolves it once constraints are settled.
    node_types: NodeTypes,
    field_type_work: usize,
    /// What the uses of type aliases may still copy: `MAX_FIELD_TYPE_WORK` nodes for the whole program, its
    /// declarations, its bodies and its discarded code in turn, and `None` once one use was refused for want of
    /// it, which stands for every use after it.
    alias_type_work: Option<usize>,
    /// The literals, patterns and paths met that name a refused alias, which was reported where it is
    /// declared: `reported` counts each as the error it stands in for.
    refused_uses: usize,
    current_span: Span,
    expansion_limit: Cell<Option<Span>>,
    /// An early-checked helper can need an input type its sibling has not yet supplied.
    projections: Vec<ProjectionScope>,
    shared_functions: HashSet<Span>,
    projection_sources: HashSet<Span>,
    tuple_sources: HashSet<Span>,
    ordinary_instances: HashMap<u32, OrdinaryInstances>,
    /// What a message spells a type in: every type in a message goes through `type_text`.
    language: Language,
    /// The program's `Program.curried`, which picks the library a free name reaches (`library::of`).
    curried: bool,
    /// Rigid parameters cannot become concrete types. A flexible variable can bind to one.
    rigid: HashMap<u32, String>,
    /// Equivalence classes of rigid parameters in recursive groups still being checked.
    recursive_params: HashMap<u32, RecursiveParam>,
    /// The rigid variables of the `fn` runs being checked, outermost first. `generalize` quantifies
    /// none of them: inside its `fn`, `T` is one type, not any type.
    live_rigid: Vec<u32>,
    /// Every variable a `fn` or a `let` quantified, for `resolve_node_types` to tell an open variable of a
    /// polymorphic binding from one nothing constrains.
    quantified: HashSet<u32>,
    /// The function or closure body being checked, numbered from 1; 0 is the program's top level.
    body: u32,
    /// How many bodies have been numbered.
    bodies: u32,
    /// The variables a `let` quantified, each with the `body` the `let` is in. Where a value of that same
    /// body has one in its type, nothing the value was built from has that type, so the value can only
    /// fault: rxML's `let x = List.hd []` is `x: forall a. a`. In a closure inside the `let`'s value the variable
    /// may be a parameter's type, which is open. One that a `let` left open is not here: a later use can make it
    /// the type of a value that a caller gives, by a parameter or through a closure over a `let mut`. Nor is one
    /// quantified only for a refusal, since such a program is never lowered.
    own_vars: HashSet<(u32, u32)>,
    /// The `body` each `TypedSite::Value` was recorded in.
    value_bodies: HashMap<Span, u32>,
    /// `desugar::kept_parts` of the program: the expressions whose type `desugar` needs as a
    /// `TypedSite::Value` though no statement names their value.
    kept: Rc<HashSet<*const Expr>>,
    /// Results of active function bodies, innermost last, with enough provenance to place a mismatch.
    returns: Vec<Returns>,
    /// The loops a `break` in the current fn or closure body may leave, innermost last.
    loops: Vec<LoopTarget>,
    /// Whether any `Binding::left_open` is set, which few programs have.
    one_type_lets: bool,
    /// Open `if` tails waiting for the type at this substitution root to become known.
    unit_tails: HashMap<u32, Vec<Span>>,
    /// Tails resolved to a value since the last diagnostic check.
    value_tails: Vec<Span>,
    /// Code already cut off within the current function, where returns cannot set its result type.
    dead: bool,
    dead_code: Vec<DeadCode<'a, usize>>,
    // One input type per match, even if many shadowed arms need it.
    dead_scrutinees: Vec<Ty>,
    /// Only unfinished signatures captured by a discarded region need to be saved.
    dead_signatures: HashMap<u32, Option<Scheme>>,
    /// The program's declared types. Empty until a run sets them; every run over one program shares one table.
    decls: Rc<Decls>,
    /// The parameter types a closure argument is expected to take, set by `infer_args` just before it checks
    /// that argument and taken by the `Lambda` it is, so the body meets them already known.
    expected_params: Option<Vec<Ty>>,
    /// Every name a pattern, `let` or closure parameter binds, checked once the run's types settle for
    /// a name that spells a field-less variant of its own type.
    spelling: Vec<SpellingSite>,
}

/// A bound name, its type and, from a later arm, the `enum` it sits where a variant of was written.
struct SpellingSite {
    name: String,
    ty: Ty,
    span: Span,
    hint: Option<String>,
}

/// One step from a pattern to a part of it: which part of a tuple, a variant's fields or a list's
/// items. Alternatives take no step: each is tried.
#[derive(Clone, PartialEq, Eq)]
enum PatternStep<'p> {
    Part(usize, usize),
    Field(&'p str, &'p str, usize),
    Item(usize),
}

/// The steps from `p` to the binding written at `target`. Recursion is per nested pattern, which the
/// parser bounds.
fn steps_to<'p>(p: &'p Pattern, target: Span, out: &mut Vec<PatternStep<'p>>) -> bool {
    let parts = |out: &mut Vec<PatternStep<'p>>, ps: &'p [Pattern], step: &dyn Fn(usize) -> PatternStep<'p>| {
        for (i, q) in ps.iter().enumerate() {
            out.push(step(i));
            if steps_to(q, target, out) {
                return true;
            }
            out.pop();
        }
        false
    };
    match &p.kind {
        PatternKind::Binding(_) => p.span == target,
        PatternKind::Tuple(ps) => parts(out, ps, &|i| PatternStep::Part(ps.len(), i)),
        PatternKind::Variant { ty, variant, fields: Some(ps), .. } => {
            parts(out, ps, &|i| PatternStep::Field(ty, variant, i))
        }
        PatternKind::List { items, .. } => parts(out, items, &PatternStep::Item),
        PatternKind::Or(alternatives) => alternatives.iter().any(|q| steps_to(q, target, out)),
        PatternKind::As { pattern, name_span, .. } => *name_span == target || steps_to(pattern, target, out),
        _ => false,
    }
}

/// Follow the same tuple parts, variant fields and list items to a declared variant.
fn variant_at<'p>(p: &'p Pattern, steps: &[PatternStep<'_>], sums: &pattern::Sums) -> Option<&'p str> {
    match (&p.kind, steps.split_first()) {
        (PatternKind::Or(alternatives), _) => alternatives.iter().find_map(|q| variant_at(q, steps, sums)),
        (PatternKind::As { pattern, .. }, _) => variant_at(pattern, steps, sums),
        (PatternKind::Tuple(ps), Some((PatternStep::Part(n, i), rest))) if ps.len() == *n => {
            variant_at(&ps[*i], rest, sums)
        }
        (PatternKind::Variant { ty, variant, fields, .. }, next) => {
            let fields = fields.as_deref().unwrap_or_default();
            let (_, arity) = sums.variant(ty, variant)?;
            if fields.len() != arity {
                return None;
            }
            match next {
                None => Some(ty),
                Some((PatternStep::Field(t, v, i), rest)) if ty == t && variant == v => {
                    fields.get(*i).and_then(|q| variant_at(q, rest, sums))
                }
                _ => None,
            }
        }
        (PatternKind::List { items, .. }, Some((PatternStep::Item(i), rest))) => {
            items.get(*i).and_then(|q| variant_at(q, rest, sums))
        }
        _ => None,
    }
}

/// The `enum` the first of `later` arms names a variant of where `pattern` binds the name at `target`.
fn later_variant(later: &[MatchArm], pattern: &Pattern, target: Span, sums: &pattern::Sums) -> Option<String> {
    let mut steps = Vec::new();
    if !steps_to(pattern, target, &mut steps) {
        return None;
    }
    later.iter().find_map(|arm| variant_at(&arm.pattern, &steps, sums)).map(str::to_string)
}

impl<'a> Infer<'a> {
    fn new(language: Language, curried: bool, shared_functions: HashSet<Span>) -> Self {
        // Prelude schemes quantify over var 0, so start fresh ids above it.
        Infer {
            subst: HashMap::new(),
            bound: Vec::new(),
            rebound: 0,
            next: 1,
            diags: Vec::new(),
            depth: 0,
            int_vars: HashSet::new(),
            narrowed: HashMap::new(),
            numbers_at: HashMap::new(),
            defaulted: HashMap::new(),
            quiet: HashSet::new(),
            operand_pending: Vec::new(),
            literal_pending: Vec::new(),
            method_pending: Vec::new(),
            range_pending: Vec::new(),
            cast_pending: Vec::new(),
            node_types: HashMap::new(),
            field_type_work: MAX_FIELD_TYPE_WORK,
            alias_type_work: Some(MAX_FIELD_TYPE_WORK),
            refused_uses: 0,
            current_span: Span::new(0, 0),
            expansion_limit: Cell::new(None),
            projections: Vec::new(),
            shared_functions,
            projection_sources: HashSet::new(),
            tuple_sources: HashSet::new(),
            ordinary_instances: HashMap::new(),
            language,
            curried,
            rigid: HashMap::new(),
            recursive_params: HashMap::new(),
            live_rigid: Vec::new(),
            quantified: HashSet::new(),
            body: 0,
            bodies: 0,
            own_vars: HashSet::new(),
            value_bodies: HashMap::new(),
            kept: Rc::default(),
            returns: Vec::new(),
            loops: Vec::new(),
            one_type_lets: false,
            unit_tails: HashMap::new(),
            value_tails: Vec::new(),
            dead: false,
            dead_code: Vec::new(),
            dead_scrutinees: Vec::new(),
            dead_signatures: HashMap::new(),
            decls: Rc::default(),
            expected_params: None,
            spelling: Vec::new(),
        }
    }

    fn settle_constraints(&mut self) {
        let open_ints: Vec<u32> = self
            .int_vars
            .iter()
            .copied()
            .filter(|v| !self.is_rigid(*v) && matches!(self.resolve(&Ty::Var(*v)), Ty::Var(w) if w == *v))
            .collect();
        for v in open_ints {
            self.default_to_int(v);
        }
        self.settle_operand_sites();
        self.settle_method_sites();
        self.settle_range_sites();
        self.settle_cast_sites();
        self.settle_literal_sites();
        self.report_value_tails();
        self.report_variant_spellings();
        for v in std::mem::take(&mut self.unit_tails).into_keys() {
            self.bind(v, Ty::Unit);
        }
    }

    fn finish(mut self, ty: &Ty) -> Inferred {
        let ty = self.resolve(ty);
        self.resolve_node_types();
        let mut pending = Vec::new();
        if self.expansion_limit.get().is_none() {
            self.prepare_dead_code(&mut pending);
        }
        while let Some(SettledDeadCode { code, rigid, int_vars, quiet, next }) = pending.pop() {
            // Check against the completed live environment, but keep each discarded region's
            // substitutions and deferred constraints local to it.
            let (_, mut check) = infer_with_replay(|shared| {
                let mut check = Self::new(self.language, self.curried, shared);
                check.decls = Rc::clone(&self.decls);
                check.alias_type_work = self.alias_type_work;
                check.current_span = self.current_span;
                check.next = next;
                check.depth = code.depth;
                check.dead = true;
                check.rigid.clone_from(&rigid);
                check.int_vars.clone_from(&int_vars);
                check.quiet.clone_from(&quiet);
                if let DeadSite::Arm(_, scrutinee) = &code.site {
                    check.rigid.extend(scrutinee.rigid.clone());
                }
                check.live_rigid.extend(check.rigid.keys().copied());
                check.quantified.clone_from(&self.quantified);
                check.kept = Rc::clone(&self.kept);
                let mut env = clone_env(&code.env);
                // Each replay is a run of its own, with its own substitution.
                for binding in &mut env.stack {
                    binding.free = Rc::default();
                }
                let ty = match &code.site {
                    DeadSite::Items(stmts, tail) => check.infer_items(&mut env, stmts, *tail),
                    DeadSite::Arm(arm, scrutinee) => {
                        let mut names = Vec::new();
                        check.infer_pattern(&arm.pattern, &scrutinee.ty, &mut names);
                        check.infer_arm(&mut env, arm, names)
                    }
                };
                (ty, check)
            });
            if check.expansion_limit.get().is_none() {
                check.prepare_dead_code(&mut pending);
            }
            check.resolve_node_types();
            check.report_expansion_limit();
            self.alias_type_work = check.alias_type_work;
            self.diags.extend(check.diags);
            self.node_types.extend(check.node_types);
        }
        self.report_expansion_limit();
        Inferred { diags: self.diags, ty, node_types: self.node_types, defs: self.decls.defs.clone() }
    }

    /// Resolve every recorded site's type through this run's substitution, which only this run can read:
    /// a discarded region's sites are resolved in its own check, before they join the live run's.
    fn resolve_node_types(&mut self) {
        let mut types: Vec<_> = self.node_types.drain().collect();
        types.sort_unstable_by_key(|((span, _), _)| (span.start, span.end));
        let mut left = MAX_FIELD_TYPE_WORK;
        let mut missing = Vec::new();
        for ((span, site), ty) in types {
            let ty = if site == TypedSite::Field {
                if !reserve_field_work(&ty, TypeVars::Inferred(&self.subst), &mut left) {
                    self.error(span, "field receiver type exceeds the field type expansion limit");
                    continue;
                }
                self.clone_resolved(&ty)
            } else if site == TypedSite::Missing {
                missing.push((span, ty));
                continue;
            } else if site == TypedSite::Value {
                self.settle_unconstrained(span, &ty)
            } else {
                self.resolve(&ty)
            };
            self.node_types.insert((span, site), ty);
        }
        self.resolve_missing(missing);
    }

    /// Record each `Missing` site's receiver as it was before any default: the checker makes an untyped parameter an
    /// `Int` where its `fn` ends, or a list where `map` is called on it, and the call being written stands before that.
    /// The defaults are taken out of `subst` for this alone and put back, so nothing read later differs, and no
    /// diagnostic comes of it.
    fn resolve_missing(&mut self, missing: Vec<(Span, Ty)>) {
        if missing.is_empty() {
            return;
        }
        let defaults: HashMap<u32, Ty> =
            self.defaulted.keys().filter_map(|v| Some((*v, self.subst.remove(v)?))).collect();
        // The error is already reported, so a type too large to build is dropped.
        let mut left = MAX_FIELD_TYPE_WORK;
        for (span, ty) in missing {
            if !reserve_field_work(&ty, TypeVars::Inferred(&self.subst), &mut left) {
                continue;
            }
            let ty = self.clone_resolved(&ty);
            // A number here may have been bound to another variable since, which is then the one in `ty`.
            let mut numbers = Vec::new();
            for v in self.numbers_at.get(&span).into_iter().flatten() {
                vars_in(&self.clone_resolved(&Ty::Var(*v)), &mut numbers);
            }
            let open_to = |v: &u32| {
                let to = *self.defaulted.get(v)?;
                Some(if numbers.contains(v) { OpenTo::Number } else { to })
            };
            let (ty, others) = match (&ty, if let Ty::Var(v) = &ty { open_to(v) } else { None }) {
                (_, Some(OpenTo::Number)) => (Ty::Int, vec![Ty::Nat]),
                (_, Some(OpenTo::Added)) => (Ty::Int, vec![Ty::Nat, Ty::String]),
                (_, Some(OpenTo::Ordered)) => (Ty::Int, vec![Ty::Nat, Ty::String, Ty::Char]),
                (Ty::Var(v), Some(OpenTo::Mapped)) => {
                    let Some(Ty::List(item)) = defaults.get(v) else { continue };
                    if !reserve_field_work(item, TypeVars::Inferred(&self.subst), &mut left) {
                        continue;
                    }
                    let item = self.clone_resolved(item);
                    (Ty::List(Box::new(item.clone())), vec![Ty::Named(OPTION.to_string(), vec![item])])
                }
                _ => (ty, Vec::new()),
            };
            let closed = |ty: &Ty| {
                let mut vars = Vec::new();
                vars_in(ty, &mut vars);
                let number = |v| (open_to(&v) == Some(OpenTo::Number)).then_some((v, Ty::Int));
                let known = |v| if self.is_rigid(v) { Some((v, Ty::Unit)) } else { number(v) };
                subst_vars(ty, &vars.into_iter().filter_map(known).collect())
            };
            let (ty, others) = (closed(&ty), closed(&Ty::Tuple(others)));
            self.node_types.insert((span, TypedSite::Missing), ty);
            self.node_types.insert((span, TypedSite::Others), others);
        }
        self.subst.extend(defaults);
    }

    /// Number the function or closure body about to be checked, and return the one around it.
    fn enter_body(&mut self) -> u32 {
        self.bodies += 1;
        std::mem::replace(&mut self.body, self.bodies)
    }

    /// Record `ty` as the type of the value at `span`, a `TypedSite::Value`.
    fn record_value(&mut self, span: Span, ty: &Ty) {
        self.node_types.insert((span, TypedSite::Value), ty.clone());
        self.value_bodies.insert(span, self.body);
    }

    /// `ty` resolved, with each variable nothing bound, no annotation made rigid and no scheme but a `let`
    /// in the value's own body quantifies as `Nat`: what `TypedSite::Value` records at `span`.
    fn settle_unconstrained(&self, span: Span, ty: &Ty) -> Ty {
        let ty = self.resolve(ty);
        let mut vars = Vec::new();
        self.free_vars(&ty, &mut vars);
        let body = self.value_bodies.get(&span).copied().unwrap_or(0);
        let open: HashMap<u32, Ty> = vars
            .into_iter()
            .filter(|v| (self.own_vars.contains(&(*v, body)) || !self.quantified.contains(v)) && !self.is_rigid(*v))
            .map(|v| (v, Ty::Nat))
            .collect();
        if open.is_empty() { ty } else { subst_vars(&ty, &open) }
    }

    fn prepare_dead_code(&mut self, pending: &mut Vec<SettledDeadCode<'a>>) {
        let scrutinees: Vec<_> = std::mem::take(&mut self.dead_scrutinees)
            .into_iter()
            .map(|ty| {
                let ty = self.resolve(&ty);
                let mut vars = Vec::new();
                self.free_vars(&ty, &mut vars);
                Rc::new(SettledScrutinee { ty, rigid: self.captured_rigids(vars) })
            })
            .collect();
        for DeadCode { mut env, site, depth } in std::mem::take(&mut self.dead_code).into_iter().rev() {
            let mut vars = Vec::new();
            for binding in &mut env.stack {
                let scheme = if let Some(id) = binding.fn_id.take()
                    && let Some(Some(scheme)) = self.dead_signatures.get(&id)
                {
                    scheme
                } else {
                    &binding.scheme
                };
                let ty = self.resolve(&scheme.ty);
                self.free_vars(&ty, &mut vars);
                let scheme = Scheme { vars: scheme.vars.clone(), ty };
                binding.set_scheme(scheme);
            }
            for (_, ty) in &mut env.types {
                *ty = self.resolve(ty);
                self.free_vars(ty, &mut vars);
            }
            let site = match site {
                DeadSite::Items(stmts, tail) => DeadSite::Items(stmts, tail),
                DeadSite::Arm(arm, index) => DeadSite::Arm(arm, Rc::clone(&scrutinees[index])),
            };
            let code = DeadCode { env, site, depth };
            pending.push(SettledDeadCode {
                code,
                rigid: self.captured_rigids(vars),
                int_vars: self.int_vars.clone(),
                quiet: self.quiet.clone(),
                next: self.next,
            });
        }
    }

    fn captured_rigids(&self, vars: Vec<u32>) -> HashMap<u32, String> {
        vars.into_iter().filter_map(|v| self.rigid.get(&v).map(|name| (v, name.clone()))).collect()
    }

    fn queue_dead_code(&mut self, env: &TyEnv, refs: crate::desugar::ScopeRefs<'_>, site: DeadSite<'a, usize>) {
        let env = TyEnv {
            stack: visible_captures(&env.stack, refs.values, |binding| &*binding.name),
            types: visible_captures(&env.types, refs.types, |(name, _)| name),
        };
        for id in env.stack.iter().filter_map(|binding| binding.fn_id) {
            self.dead_signatures.entry(id).or_insert(None);
        }
        self.dead_code.push(DeadCode { env, site, depth: self.depth });
    }

    fn named_vars(&self, tys: &[&Ty]) -> std::borrow::Cow<'_, HashMap<u32, String>> {
        if self.int_vars.is_empty() && self.quiet.is_empty() {
            return std::borrow::Cow::Borrowed(&self.rigid);
        }
        let mut vars = Vec::new();
        for ty in tys {
            self.free_vars(ty, &mut vars);
        }
        vars.retain(|v| !self.is_rigid(*v) && (self.int_vars.contains(v) || self.quiet.contains(v)));
        if vars.is_empty() {
            return std::borrow::Cow::Borrowed(&self.rigid);
        }
        let mut map = self.rigid.clone();
        for v in vars {
            map.insert(v, if self.int_vars.contains(&v) { "{integer}" } else { "_" }.to_string());
        }
        std::borrow::Cow::Owned(map)
    }

    fn type_text(&self, ty: &Ty) -> String {
        self.language.type_text_named(ty, &self.named_vars(&[ty]))
    }

    /// A record type's name as a message gives it: C's has its `struct`.
    fn record_name(&self, name: &str) -> String {
        if self.language == Language::C { format!("struct {name}") } else { name.to_string() }
    }

    /// Two types for one message, so a variable in both has one name: `'a -> 'a` against `'b list`.
    fn type_pair(&self, a: &Ty, b: &Ty) -> (String, String) {
        let mut texts = self.language.types_text(&[a, b], &self.named_vars(&[a, b])).into_iter();
        (texts.next().unwrap_or_default(), texts.next().unwrap_or_default())
    }

    fn is_rigid(&self, v: u32) -> bool {
        self.rigid.contains_key(&v)
    }

    fn fresh(&mut self) -> Ty {
        Ty::Var(self.fresh_id())
    }

    fn fresh_id(&mut self) -> u32 {
        let v = self.next;
        self.next += 1;
        v
    }

    fn error(&mut self, span: Span, msg: impl Into<String>) {
        if self.expansion_limit.get().is_none() {
            self.diags.push(Diagnostic::error(span, msg));
        }
    }

    /// How many problems this run has met: a check that would only repeat one is skipped when this has grown.
    fn reported(&self) -> usize {
        self.diags.len() + self.refused_uses
    }

    fn report_expansion_limit(&mut self) {
        if let Some(span) = self.expansion_limit.get() {
            self.diags.push(Diagnostic::error(span, "inferred type exceeds the type expansion limit"));
        }
    }

    fn resolve(&self, ty: &Ty) -> Ty {
        self.resolve_at(ty, self.current_span)
    }

    /// A substitution can use one variable in several positions. Price the expanded tree before
    /// copying it, including when the enclosing type only became large through aliases.
    fn resolve_at(&self, ty: &Ty, span: Span) -> Ty {
        if self.expansion_limit.get().is_some() {
            return Ty::Nat;
        }
        let mut left = MAX_INSTANTIATION_WORK;
        if reserve_type(ty, TypeVars::Inferred(&self.subst), MAX_TYPE_DEPTH as usize, &mut left).is_err() {
            self.expansion_limit.set(Some(span));
            return Ty::Nat;
        }
        self.clone_resolved(ty)
    }

    fn clone_resolved<'t>(&'t self, mut ty: &'t Ty) -> Ty {
        #[cfg(test)]
        enum_tests::RESOLVED_NODES.with(|n| n.set(n.get() + 1));
        while let Ty::Var(v) = ty
            && let Some(next) = self.subst.get(v)
        {
            ty = next;
        }
        match ty {
            Ty::List(t) => Ty::List(Box::new(self.clone_resolved(t))),
            Ty::Fun(ps, r) => {
                Ty::Fun(ps.iter().map(|p| self.clone_resolved(p)).collect(), Box::new(self.clone_resolved(r)))
            }
            Ty::Tuple(ps) => Ty::Tuple(ps.iter().map(|p| self.clone_resolved(p)).collect()),
            Ty::Named(name, args) => Ty::Named(name.clone(), args.iter().map(|a| self.clone_resolved(a)).collect()),
            // Inference never builds one: `result_type` wraps its answer after inference ends.
            Ty::Var(_) | Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => {
                ty.clone()
            }
        }
    }

    fn occurs(v: u32, ty: &Ty) -> bool {
        match ty {
            Ty::Var(w) => v == *w,
            Ty::List(t) => Self::occurs(v, t),
            Ty::Fun(ps, r) => ps.iter().any(|p| Self::occurs(v, p)) || Self::occurs(v, r),
            Ty::Tuple(ps) | Ty::Named(_, ps) => ps.iter().any(|p| Self::occurs(v, p)),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => false,
        }
    }

    fn bind(&mut self, v: u32, ty: Ty) {
        if let Ty::Var(w) = &ty {
            self.leave_open(*w, self.open_to(v));
        }
        // Keep `{integer}` on the representative variable if a caller binds an `int_var` to another var.
        if self.int_vars.remove(&v)
            && let Ty::Var(w) = &ty
            && !self.is_rigid(*w)
        {
            self.int_vars.insert(*w);
        }
        if self.quiet.contains(&v) {
            let mut vars = Vec::new();
            self.free_vars(&ty, &mut vars);
            // A written `T` is known, so a mistake on it is still told.
            vars.retain(|w| !self.is_rigid(*w));
            self.quiet.extend(vars);
        }
        if let Some(mut tails) = self.unit_tails.remove(&v) {
            match &ty {
                Ty::Unit => {}
                Ty::Var(w) if !self.is_rigid(*w) => {
                    // Keep constraints on the representative so generalization can check them
                    // without revisiting unrelated tails. Move the smaller list when roots merge.
                    let root_tails = self.unit_tails.entry(*w).or_default();
                    if tails.len() > root_tails.len() {
                        std::mem::swap(&mut tails, root_tails);
                    }
                    root_tails.append(&mut tails);
                }
                _ => self.value_tails.append(&mut tails),
            }
        }
        if self.projections.iter().any(|scope| scope.ordinary_origins.contains_key(&v)) {
            // A part's shape can depend on an instance that was first used as a whole.
            let mut vars = Vec::new();
            self.free_vars(&ty, &mut vars);
            let shaped = contains_tuple(&ty);
            for scope in &mut self.projections {
                if let Some(origins) = scope.ordinary_origins.get(&v).cloned() {
                    if shaped {
                        self.tuple_sources.extend(&origins);
                    }
                    for &w in &vars {
                        scope.ordinary_origins.entry(w).or_default().extend(&origins);
                    }
                }
            }
        }
        self.subst.insert(v, ty);
        self.bound.push(v);
    }

    /// Make `v`, which nothing settled, an `Int`.
    fn default_to_int(&mut self, v: u32) {
        self.defaulted.insert(v, self.open_to(v));
        self.bind(v, Ty::Int);
    }

    /// What the uses of the open variable `v` leave it.
    fn open_to(&self, v: u32) -> OpenTo {
        let number = if self.int_vars.contains(&v) { OpenTo::Number } else { OpenTo::Any };
        self.narrowed.get(&v).copied().unwrap_or(number)
    }

    /// Note a use of `v` that takes `to` alone. Only `resolve_missing` reads it, so it changes no type.
    fn leave_open(&mut self, v: u32, to: OpenTo) {
        let least = self.open_to(v).min(to);
        if least != OpenTo::Any {
            self.narrowed.insert(v, least);
        }
    }

    fn align_recursive_params(&mut self, a: u32, b: u32) -> bool {
        let (Some(left), Some(right)) = (self.recursive_params.get(&a), self.recursive_params.get(&b)) else {
            return false;
        };
        if left.component != right.component || !left.owners.is_disjoint(&right.owners) {
            return false;
        }
        // Attach the smaller class to keep substitution chains short in long recursive runs.
        let (from, to) = if left.owners.len() < right.owners.len() { (a, b) } else { (b, a) };
        if let Some(from_class) = self.recursive_params.remove(&from)
            && let Some(to_class) = self.recursive_params.get_mut(&to)
        {
            to_class.owners.extend(from_class.owners);
            self.bind(from, Ty::Var(to));
            return true;
        }
        false
    }

    /// Unify `a` and `b`; on failure report a mismatch at `span` and continue.
    fn unify(&mut self, a: &Ty, b: &Ty, span: Span) {
        let a = self.resolve_at(a, span);
        let b = self.resolve_at(b, span);
        if self.expansion_limit.get().is_some() {
            return;
        }
        match (&a, &b) {
            (Ty::Var(v), Ty::Var(w)) if v == w => {}
            // When an `{integer}` variable meets an unconstrained flexible variable, bind the
            // unconstrained one to the `{integer}` variable so the constraint is preserved.
            // Otherwise bind the newer (larger id) variable to the older one so chains stay short
            // in long lists of literals.
            (Ty::Var(v), Ty::Var(w)) if !self.is_rigid(*v) && !self.is_rigid(*w) => {
                let v_int = self.int_vars.contains(v);
                let w_int = self.int_vars.contains(w);
                if v_int && !w_int {
                    self.bind(*w, Ty::Var(*v));
                } else if !v_int && w_int {
                    self.bind(*v, Ty::Var(*w));
                } else if *w > *v {
                    self.bind(*w, Ty::Var(*v));
                } else {
                    self.bind(*v, Ty::Var(*w));
                }
            }
            (Ty::Var(v), Ty::Int | Ty::Nat) | (Ty::Int | Ty::Nat, Ty::Var(v)) if !self.is_rigid(*v) => {
                let concrete = if matches!(a, Ty::Int | Ty::Nat) { a.clone() } else { b.clone() };
                self.bind(*v, concrete);
            }
            // Only a non-`{integer}` flexible variable may bind to an arbitrary type or rigid param.
            (Ty::Var(v), other) | (other, Ty::Var(v)) if !self.is_rigid(*v) && !self.int_vars.contains(v) => {
                if Self::occurs(*v, other) {
                    self.error(span, "recursive type (occurs check failed)");
                } else {
                    self.bind(*v, other.clone());
                }
            }
            // Recursive siblings can spell the same unknown type with different parameter names.
            (Ty::Var(v), Ty::Var(w)) if self.align_recursive_params(*v, *w) => {}
            // Without `Char` and `String` here, `Char` meeting `Char` falls to the wildcard below as a mismatch.
            (Ty::Nat, Ty::Nat)
            | (Ty::Int, Ty::Int)
            | (Ty::Bool, Ty::Bool)
            | (Ty::Unit, Ty::Unit)
            | (Ty::Char, Ty::Char)
            | (Ty::String, Ty::String) => {}
            (Ty::List(x), Ty::List(y)) => self.unify(x, y, span),
            (Ty::Fun(p1, r1), Ty::Fun(p2, r2)) => {
                if p1.len() == p2.len() {
                    for (x, y) in p1.iter().zip(p2) {
                        self.unify(x, y, span);
                    }
                    self.unify(r1, r2, span);
                } else {
                    self.error(
                        span,
                        format!("this function takes {} argument(s) but {} were supplied", p1.len(), p2.len()),
                    );
                }
            }
            // By name, then argument by argument: a definition is never expanded. A name has one definition,
            // so its argument counts agree wherever the name does.
            (Ty::Named(n1, xs), Ty::Named(n2, ys)) if n1 == n2 && xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys) {
                    self.unify(x, y, span);
                }
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => {
                if xs.len() == ys.len() {
                    for (x, y) in xs.iter().zip(ys) {
                        self.unify(x, y, span);
                    }
                } else {
                    let (expected, found) = self.type_pair(&a, &b);
                    self.error(
                        span,
                        format!(
                            "type mismatch: expected `{expected}`, found `{found}` (a tuple of {} parts where {} were expected)",
                            ys.len(),
                            xs.len()
                        ),
                    );
                }
            }
            _ => {
                let (expected, found) = self.type_pair(&a, &b);
                let mut message = format!("type mismatch: expected `{expected}`, found `{found}`");
                if let (Ty::Var(v), Ty::Var(w)) = (&a, &b)
                    && self.is_rigid(*v)
                    && self.is_rigid(*w)
                    && expected == found
                {
                    message.push_str(" (distinct type parameters)");
                }
                self.error(span, message);
            }
        }
    }

    /// Type variables free in `ty` after resolution, each once, in the order the resolved type has them.
    fn free_vars(&self, ty: &Ty, out: &mut Vec<u32>) {
        self.each_free_var(ty, &mut |v| {
            if !out.contains(&v) {
                out.push(v);
            }
        });
    }

    /// Hand `found` each variable free in `ty` after resolution, in order, as often as it occurs. The type
    /// is priced once, whole, as `resolve` prices it, and then read in place, not copied.
    fn each_free_var(&self, ty: &Ty, found: &mut impl FnMut(u32)) {
        if self.expansion_limit.get().is_some() {
            return;
        }
        let mut left = MAX_INSTANTIATION_WORK;
        if reserve_type(ty, TypeVars::Inferred(&self.subst), MAX_TYPE_DEPTH as usize, &mut left).is_err() {
            self.expansion_limit.set(Some(self.current_span));
            return;
        }
        self.walk_free_vars(ty, found);
    }

    fn walk_free_vars<'t>(&'t self, mut ty: &'t Ty, found: &mut impl FnMut(u32)) {
        #[cfg(test)]
        enum_tests::RESOLVED_NODES.with(|n| n.set(n.get() + 1));
        while let Ty::Var(v) = ty
            && let Some(next) = self.subst.get(v)
        {
            ty = next;
        }
        match ty {
            Ty::Var(v) => found(*v),
            Ty::List(t) => self.walk_free_vars(t, found),
            Ty::Fun(ps, r) => {
                for p in ps {
                    self.walk_free_vars(p, found);
                }
                self.walk_free_vars(r, found);
            }
            Ty::Tuple(ps) | Ty::Named(_, ps) => {
                for p in ps {
                    self.walk_free_vars(p, found);
                }
            }
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => {}
        }
    }

    /// Whether none of `vars` is bound, when none was after the first `at` binds.
    fn unbound_since(&self, vars: &[u32], at: usize) -> bool {
        vars.is_empty()
            || match self.bound.get(at..) {
                Some(new) if new.len() <= 16 => !new.iter().any(|v| vars.contains(v)),
                _ => !vars.iter().any(|v| self.subst.contains_key(v)),
            }
    }

    /// Bring `free` up to date with `ty`, the type it is of: `free_vars` of it, asked again only if this
    /// is the first reading or a variable the last one found has been bound since.
    fn refresh(&self, ty: &Ty, free: &Free) {
        let current = self.expansion_limit.get().is_none()
            && free.at.get() >= self.rebound
            && free.vars.borrow().as_ref().is_some_and(|vars| self.unbound_since(vars, free.at.get()));
        if !current {
            let mut vars = Vec::new();
            self.free_vars(ty, &mut vars);
            *free.vars.borrow_mut() = Some(vars);
        }
        free.at.set(self.bound.len());
    }

    /// `refresh`, then add to `out` each of `wanted` that is free in `ty`.
    fn wanted_in(&self, ty: &Ty, free: &Free, wanted: &[u32], out: &mut Vec<u32>) {
        self.refresh(ty, free);
        if !wanted.is_empty() {
            out.extend(free.vars.borrow().iter().flatten().filter(|v| wanted.contains(v)));
        }
    }

    /// Those of `wanted` that are free in a type of `bindings` and not quantified there.
    fn env_free_among(&self, bindings: &[Binding], wanted: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for b in bindings {
            if self.expansion_limit.get().is_some() {
                break;
            }
            self.refresh(&b.scheme.ty, &b.free);
            if !wanted.is_empty() {
                let free = b.free.vars.borrow();
                out.extend(free.iter().flatten().filter(|v| wanted.contains(v) && !b.scheme.vars.contains(v)));
            }
        }
        out
    }

    /// Generalize `ty` over the variables not free in `env`.
    ///
    /// A variable constrained by `{integer}` or an operator/method/range/cast site cannot be
    /// quantified: desugar needs one lowering. At a local `let` or provisional function boundary it
    /// stays open; at final `fn` generalization it defaults to `Int` unless an outer binding holds it.
    fn generalize(&mut self, bindings: &[Binding], ty: &Ty, eq_default: EqDefault) -> Scheme {
        let scheme = self.generalizable(bindings, ty, eq_default);
        self.quantified.extend(scheme.vars.iter().copied());
        scheme
    }

    /// The binding of a name an immutable `let` gives `value` or a part of it, whose type is `ty`. Only a syntactic
    /// value (`is_syntactic_value`) is generalized. Anything else may have made a mutable variable that a closure in
    /// its result shares, so its variables stay open and the first use fixes each. One that is open only for a refusal
    /// (`quiet`) is quantified all the same. rxML assigns nothing, so every `let` of it is generalized. `otherwise` is
    /// a `let … else`'s `else` block.
    fn let_binding(
        &mut self,
        bindings: &[Binding],
        name: String,
        ty: &Ty,
        value: &Expr,
        otherwise: Option<&Block>,
    ) -> Binding {
        let mut scheme = self.generalizable(bindings, ty, EqDefault::Defer);
        let mut left_open = None;
        if self.language == Language::Ml || is_syntactic_value(value) {
            self.own_vars.extend(scheme.vars.iter().map(|&v| (v, self.body)));
            self.quantified.extend(scheme.vars.iter().copied());
        } else {
            // What only a refusal left open is as unknown at one use as at the next: uses that differ are no error.
            let (unknown, open): (Vec<_>, Vec<_>) =
                std::mem::take(&mut scheme.vars).into_iter().partition(|v| self.quiet.contains(v));
            self.quantified.extend(&unknown);
            scheme.vars = unknown;
            // An exit inside a closure would leave only the closure.
            if !open.is_empty() && !crate::exits::expr_has_exit(value) && !otherwise.is_some_and(crate::exits::has_exit)
            {
                left_open = Some(open.into());
                self.one_type_lets = true;
            }
        }
        Binding { left_open, ..Binding::new(name.into(), scheme, false, None) }
    }

    /// The name that keeps `callee` and `call`, the type its use asks for, from unifying only because its `let` gave
    /// it one type: with types of its own for what the `let` left open they would unify. `callee_expr` is what has
    /// the type `callee`, and `args` are the call's. Asked before `unify`, which can bind some of a call it refuses.
    fn one_type_name<'e>(
        &mut self,
        env: &TyEnv,
        (callee, call): (&Ty, &Ty),
        callee_expr: Option<&'e Expr>,
        args: impl IntoIterator<Item = &'e Expr>,
    ) -> Option<&'e str> {
        if !self.one_type_lets {
            return None;
        }
        let args = args.into_iter().enumerate().map(|(i, arg)| (Some(i), arg));
        let held: Vec<_> = callee_expr
            .into_iter()
            .map(|e| (None, e))
            .chain(args)
            .filter_map(|(at, e)| {
                let Expr::Var { name, .. } = e else { return None };
                let binding = env.lookup(name)?;
                Some((at, name.as_str(), &binding.scheme.ty, binding.left_open.as_ref()?))
            })
            .collect();
        if held.is_empty() || self.unifiable(callee, call) != Some(false) {
            return None;
        }
        held.into_iter().find_map(|(at, name, ty, left_open)| {
            let own = left_open.iter().map(|&v| (v, self.fresh())).collect();
            let ty = subst_vars(ty, &own);
            let fits = match (at, call) {
                (None, _) => self.unifiable(&ty, call),
                (Some(i), Ty::Fun(tys, ret)) => {
                    let mut tys = tys.clone();
                    *tys.get_mut(i)? = ty;
                    self.unifiable(callee, &Ty::Fun(tys, ret.clone()))
                }
                _ => None,
            };
            (fits == Some(true)).then_some(name)
        })
    }

    /// Add to the first error since there were `reported` of them that `name`'s `let` is why, and the way round it. A
    /// `fn` is not named: it joins the `fn`s next to it, in whose bodies each of them has one type.
    fn say_one_type(&mut self, reported: usize, name: Option<&str>) {
        if let (Some(name), Some(first)) = (name, self.diags.get_mut(reported)) {
            let why = format!(
                "; the `let` of `{name}` gives it one type: to use it at several types, write `let {name} = || …;` and \
                 `{name}()` at each use, which works it out again each time"
            );
            first.message.push_str(&why);
        }
    }

    /// `unify` a function's type with the type its call asks for, and say so where a `let` is why they differ.
    /// Where `callee` is no function of that many arguments, the call's result is matched with nothing, so it stays
    /// unknown and a lookup on it adds no error. A function given an argument of the wrong type gives what it says.
    /// `callee_expr` and `args` are as in `one_type_name`.
    fn unify_call<'e>(
        &mut self,
        env: &TyEnv,
        (callee, call): (&Ty, &Ty),
        callee_expr: Option<&'e Expr>,
        args: impl IntoIterator<Item = &'e Expr>,
        span: Span,
    ) {
        let one_type = self.one_type_name(env, (callee, call), callee_expr, args);
        let reported = self.diags.len();
        self.unify(callee, call, span);
        self.say_one_type(reported, one_type);
        if self.diags.len() > reported
            && let Ty::Fun(args, ret) = call
            && !matches!(self.resolve(callee), Ty::Fun(params, _) if params.len() == args.len())
        {
            self.leave_quiet(ret);
        }
    }

    /// `generalize`, before its variables are recorded as quantified.
    fn generalizable(&mut self, bindings: &[Binding], ty: &Ty, eq_default: EqDefault) -> Scheme {
        self.settle_projections();
        self.report_value_tails();
        let mut ty_free = Vec::new();
        self.free_vars(ty, &mut ty_free);
        // Only these are asked about below. An `{integer}` variable a `let` leaves open stays as it is
        // wherever else it occurs, so a `let` of a number asks about none.
        let deferred = matches!(eq_default, EqDefault::Defer);
        let mut wanted = ty_free.clone();
        wanted.retain(|v| !(deferred && self.int_vars.contains(v) && !self.is_rigid(*v)));
        let mut held = self.env_free_among(bindings, &wanted);
        for signature in self.projections.iter().flat_map(|scope| &scope.shared_signatures) {
            self.each_free_var(signature, &mut |v| held.push(v));
        }
        if self.expansion_limit.get().is_some() {
            // A type in scope past the limit ends inference before this one's variables are read.
            ty_free.clear();
        }
        // Sibling uses must share these variables until the receiver's shape is known.
        for site in self.projections.iter().flat_map(|scope| &scope.pending) {
            self.each_free_var(&site.recv, &mut |v| held.push(v));
            self.each_free_var(&site.result, &mut |v| held.push(v));
        }
        let mut site_vars = Vec::new();
        for site in &self.operand_pending {
            self.wanted_in(&site.ty, &site.free, &wanted, &mut site_vars);
        }
        for site in &self.method_pending {
            self.wanted_in(&site.recv, &site.free, &wanted, &mut site_vars);
            site_vars.push(site.elem_var);
        }
        for site in &self.range_pending {
            self.wanted_in(&site.ty, &site.free, &wanted, &mut site_vars);
        }
        for site in &self.cast_pending {
            self.wanted_in(&site.ty, &site.free, &wanted, &mut site_vars);
        }
        let mut vars = Vec::new();
        // A parameter of a `fn` still being checked is not quantified though no binding in `env` holds it:
        // `|x: T| x` inside `fn f<T>` is `(T) -> T` for that `T` alone. A rigid one is never bound to `Int`.
        ty_free.retain(|v| !held.contains(v) && !self.live_rigid.contains(v));
        for v in ty_free {
            let constrained = site_vars.contains(&v) || self.int_vars.contains(&v);
            if constrained && !self.is_rigid(v) {
                if matches!(eq_default, EqDefault::Int) {
                    self.default_to_int(v);
                }
            } else if !self.unit_tails.contains_key(&v) {
                vars.push(v);
            }
        }
        self.settle_ground_operand_sites();
        self.settle_ground_method_sites();
        self.settle_ground_range_sites();
        self.settle_ground_cast_sites();
        Scheme { vars, ty: self.resolve(ty) }
    }

    /// Check and record every pending operator site whose operand type no longer holds a variable.
    fn settle_ground_operand_sites(&mut self) {
        let pending = std::mem::take(&mut self.operand_pending);
        for site in pending {
            self.refresh(&site.ty, &site.free);
            if site.free.is_ground() {
                self.settle_operand_site(&site);
            } else {
                self.operand_pending.push(site);
            }
        }
    }

    /// After the program's block: every variable a site still holds becomes `Int`, and every site is
    /// checked and recorded.
    fn settle_operand_sites(&mut self) {
        let pending = std::mem::take(&mut self.operand_pending);
        for site in &pending {
            let mut vs = Vec::new();
            self.free_vars(&site.ty, &mut vs);
            vs.retain(|v| !self.is_rigid(*v));
            for v in vs {
                self.default_to_int(v);
            }
        }
        for site in &pending {
            self.settle_operand_site(site);
        }
    }

    fn settle_ground_method_sites(&mut self) {
        let pending = std::mem::take(&mut self.method_pending);
        for site in pending {
            self.refresh(&site.recv, &site.free);
            if site.free.is_ground() {
                let recv = self.resolve(&site.recv);
                self.node_types.insert((site.span, TypedSite::Receiver), recv);
            } else {
                self.method_pending.push(site);
            }
        }
    }

    fn settle_method_sites(&mut self) {
        let pending = std::mem::take(&mut self.method_pending);
        for site in &pending {
            let mut vs = Vec::new();
            self.free_vars(&site.recv, &mut vs);
            if !vs.contains(&site.elem_var) {
                vs.push(site.elem_var);
            }
            for v in vs {
                if !self.is_rigid(v) && matches!(self.resolve(&Ty::Var(v)), Ty::Var(w) if w == v) {
                    self.bind(v, Ty::Int);
                }
            }
        }
        for site in pending {
            let recv = self.resolve(&site.recv);
            self.node_types.insert((site.span, TypedSite::Receiver), recv);
        }
    }

    fn push_range_site(&mut self, site: RangeSite) {
        self.refresh(&site.ty, &site.free);
        if site.free.is_ground() {
            self.node_types.insert((site.span, TypedSite::Range), self.resolve(&site.ty));
        } else {
            self.range_pending.push(site);
        }
    }

    fn settle_ground_range_sites(&mut self) {
        let pending = std::mem::take(&mut self.range_pending);
        for site in pending {
            self.refresh(&site.ty, &site.free);
            if site.free.is_ground() {
                let ty = self.resolve(&site.ty);
                self.node_types.insert((site.span, TypedSite::Range), ty);
            } else {
                self.range_pending.push(site);
            }
        }
    }

    fn settle_range_sites(&mut self) {
        let pending = std::mem::take(&mut self.range_pending);
        for site in &pending {
            let mut vs = Vec::new();
            self.free_vars(&site.ty, &mut vs);
            for v in vs {
                if !self.is_rigid(v) {
                    self.bind(v, Ty::Int);
                }
            }
        }
        for site in pending {
            let ty = self.resolve(&site.ty);
            self.node_types.insert((site.span, TypedSite::Range), ty);
        }
    }

    fn settle_ground_cast_sites(&mut self) {
        let pending = std::mem::take(&mut self.cast_pending);
        for site in pending {
            self.refresh(&site.ty, &site.free);
            if site.free.is_ground() {
                let ty = self.resolve(&site.ty);
                self.settle_cast_site(&site, ty);
            } else {
                self.cast_pending.push(site);
            }
        }
    }

    fn settle_cast_sites(&mut self) {
        let pending = std::mem::take(&mut self.cast_pending);
        for site in &pending {
            let mut vs = Vec::new();
            self.free_vars(&site.ty, &mut vs);
            for v in vs {
                if !self.is_rigid(v) {
                    self.bind(v, Ty::Int);
                }
            }
        }
        for site in pending {
            let ty = self.resolve(&site.ty);
            self.settle_cast_site(&site, ty);
        }
    }

    fn settle_cast_site(&mut self, site: &CastSite, resolved: Ty) {
        match resolved {
            Ty::Int | Ty::Nat => {
                self.node_types.insert((site.span, TypedSite::Cast), resolved);
            }
            other => {
                self.error(
                    site.operand_span,
                    format!(
                        "cannot cast value of type `{}` to `{}`",
                        self.type_text(&other),
                        self.type_text(&site.dst),
                    ),
                );
            }
        }
    }

    fn settle_literal_sites(&mut self) {
        let pending = std::mem::take(&mut self.literal_pending);
        for site in pending {
            let mut ty = self.resolve(&site.ty);
            if let Ty::Var(v) = ty
                && !self.is_rigid(v)
            {
                self.bind(v, Ty::Int);
                ty = Ty::Int;
            }
            if ty == Ty::Int && site.value > i64::MAX.cast_unsigned() {
                let ty_text = self.type_text(&Ty::Int);
                self.error(site.span, format!("integer literal `{}` is out of range for `{ty_text}`", site.value));
            }
            self.node_types.insert((site.span, TypedSite::Literal), ty);
        }
    }

    /// Check a site whose operand type is ground, and record it. Checked only once the type is ground,
    /// not at the comparison, since a function type can arrive after it:
    /// `fn g(x) { let b = x == x; x(1) } 0` compares functions.
    fn settle_operand_site(&mut self, site: &OperandSite) {
        let ty = self.resolve(&site.ty);
        let refusal = match site.op {
            BinOp::Eq | BinOp::Ne => {
                let op = match (self.language, site.op == BinOp::Ne) {
                    (Language::Ml, false) => "=",
                    (Language::Ml, true) => "<>",
                    (_, false) => "==",
                    (_, true) => "!=",
                };
                match comparable(&ty, &self.rigid, &self.decls.defs, self.language) {
                    Ok(()) => None,
                    Err(why) => Some(("compare", op, self.incomparable_ending(&ty, why, op))),
                }
            }
            BinOp::Add if !addable(&ty) => Some(("add", if site.compound { "+=" } else { "+" }, None)),
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge if !orderable(&ty) => {
                Some(("order", crate::printer::op_text(site.op), None))
            }
            _ => None,
        };
        if site.check
            && let Some((verb, op, ending)) = refusal
        {
            let ending = ending.unwrap_or_default();
            self.error(
                site.span,
                format!("cannot {verb} values of type `{}` with `{op}`{ending}", self.type_text(&ty)),
            );
        }
        self.node_types.insert((site.span, TypedSite::Operands), ty);
    }

    /// What a refused comparison's message says after the operand type, `op` being its operator: nothing for a
    /// part outside every declared type's fields, which the operand type already shows.
    fn incomparable_ending(&self, ty: &Ty, why: Incomparable, op: &str) -> Option<String> {
        match why {
            Incomparable::Bare => None,
            Incomparable::Holds(part) => {
                let (_, part) = self.type_pair(ty, &part);
                Some(format!(": it holds a value of type `{part}`"))
            }
            Incomparable::Limit => Some(": its fields exceed the type expansion limit".to_string()),
            Incomparable::Struct => Some(format!(": C has no `{op}` on a struct, so compare the members")),
        }
    }

    /// Wait for, or settle, an operator site whose operands have just been unified.
    fn push_operand_site(&mut self, site: OperandSite) {
        self.refresh(&site.ty, &site.free);
        if site.free.is_ground() {
            self.settle_operand_site(&site);
        } else {
            self.operand_pending.push(site);
        }
    }

    /// Instantiate a scheme with fresh variables for each quantified variable.
    fn instantiate(&mut self, scheme: &Scheme) -> Ty {
        let mapping: HashMap<u32, Ty> = scheme
            .vars
            .iter()
            .map(|&v| {
                let fresh = self.fresh_id();
                if self.quiet.contains(&v) {
                    self.quiet.insert(fresh);
                }
                if let Some(instances) = self.ordinary_instances.get_mut(&v) {
                    instances.vars.push(fresh);
                }
                // A local alias can re-generalize the instance of a provisional scheme.
                for scope in &mut self.projections {
                    if let Some(origins) = scope.ordinary_origins.get(&v).cloned() {
                        scope.ordinary_origins.insert(fresh, origins);
                    }
                }
                (v, Ty::Var(fresh))
            })
            .collect();
        if mapping.is_empty() {
            return scheme.ty.clone();
        }
        // A sibling's inferred parameter or result may resolve to a declared variable since the
        // signature entered the environment. Instantiate that variable in both positions.
        subst_vars(&self.resolve(&scheme.ty), &mapping)
    }

    /// The scheme of `ty::variant`, or whether the type (`true`) or the variant (`false`) is unknown. A
    /// record is a known type with no variants, and so is rxML's alias: rxML reads a `Some` above a
    /// `type option = int` as `option`'s, before it knows that the program has an `option` of its own.
    /// redextape's names no type a path can start with, which `no_such_type` says.
    fn constructor(&self, ty: &str, variant: &str) -> Result<Scheme, bool> {
        let Some(ctors) = self.decls.ctors.get(ty) else {
            let alias = self.language != Language::Redextape && self.decls.aliases.contains_key(ty);
            return Err(!alias && !self.decls.defs.contains_key(ty));
        };
        ctors.iter().find(|(n, _)| n == variant).map(|(_, s)| s.clone()).ok_or(false)
    }

    fn instantiate_library(&mut self, scheme: &Scheme) -> Ty {
        // Library IDs belong to a separate inference run; they have no caller substitutions or
        // projection provenance.
        let mapping: HashMap<u32, Ty> = scheme.vars.iter().map(|&v| (v, self.fresh())).collect();
        subst_vars(&scheme.ty, &mapping)
    }

    // --- Inference ---

    /// Infer a block; returns its value type (`Unit` if there is no tail expression).
    ///
    /// Wraps `infer_block_inner` with the depth guard so every nesting level (mutually recursive
    /// with `infer_expr`) is counted and every return path decrements `self.depth`.
    fn infer_block(&mut self, env: &TyEnv, block: &'a Block) -> Ty {
        self.depth += 1;
        if self.depth > MAX_TYPE_DEPTH {
            // Only the first level over the limit reports, to avoid a flood of duplicate diagnostics.
            if self.depth == MAX_TYPE_DEPTH + 1 {
                self.error(block.span, "expression nested too deeply");
            }
            self.depth -= 1;
            return Ty::Unit;
        }
        let ty = self.infer_block_inner(env, block);
        self.depth -= 1;
        ty
    }

    fn infer_block_inner(&mut self, env: &TyEnv, block: &'a Block) -> Ty {
        let mut env = clone_env(env);
        let tail = block.tail.as_deref();
        if let Some(cut) = crate::exits::first_always_exiting(&block.stmts, &self.decls.sums) {
            let (live, dead) = block.stmts.split_at(cut + 1);
            self.infer_items(&mut env, live, None);
            if !dead.is_empty() || tail.is_some() {
                let refs = crate::desugar::discarded_scope_refs(dead, tail);
                self.queue_dead_code(&env, refs, DeadSite::Items(dead, tail));
            }
            self.fresh()
        } else {
            self.infer_items(&mut env, &block.stmts, tail)
        }
    }

    fn infer_items(&mut self, env: &mut TyEnv, stmts: &'a [Stmt], tail: Option<&'a Expr>) -> Ty {
        let outer = self.current_span;
        let mut i = 0;
        while let Some(stmt) = stmts.get(i) {
            if self.expansion_limit.get().is_some() {
                break;
            }
            self.current_span = stmt.span();
            if matches!(stmt, Stmt::Fn { .. }) {
                // The maximal run of consecutive `Stmt::Fn`: pre-bind every name in the run
                // monomorphically before checking any body, so a `fn` may forward-reference (or
                // mutually recurse with) any other `fn` in the same run. A non-`fn` statement — a
                // `let`, an `Assign`, a `while`, a bare `Expr` — ends the run; a `fn` after that
                // point starts a fresh one and cannot see the earlier run's names.
                let run = fn_run_at(stmts, i);
                i = run.end;
                self.infer_fn_run(env, &stmts[run]);
            } else {
                if let Stmt::SumType { name_span, span, .. }
                | Stmt::RecordType { name_span, span, .. }
                | Stmt::TypeAlias { name_span, span, .. } = stmt
                {
                    self.declared_at_top(*name_span, *span);
                }
                self.infer_stmt(env, stmt);
                i += 1;
            }
        }
        self.current_span = outer;
        tail.map_or(Ty::Unit, |e| self.infer_expr(env, e))
    }

    /// Every name in a run is visible to every body. References inside a recursive component share
    /// monotypes. Generic components and the helpers they depend on can be generalized as soon as
    /// the component is checked. Unrelated functions still share inference in source order.
    ///
    /// Two members of one run may NOT share a name — that is an error, reported here. Pre-binding the
    /// whole run makes `fn a … fn a …` genuinely ambiguous rather than just shadowing: last-wins
    /// requires the second `a` to be the INNERMOST binding, while a sibling that calls `a` requires
    /// `a` to be OUTSIDE it, and with `fn b(z){ a(z) } fn a(x){ x } fn a(y){ true }` no ordering
    /// satisfies both — the program typechecks as `Bool` (last-wins) but evaluates through the first
    /// `a` to a `Nat`. There is no winner to pick, so the honest move is to reject, as Rust does
    /// ("the name `a` is defined multiple times"). Two runs separated by a non-`fn` statement are
    /// unaffected: those are ordinary shadowing, not a duplicate, and stay legal.
    fn infer_fn_run(&mut self, env: &mut TyEnv, fns: &'a [Stmt]) {
        let rec_mark = env.mark();
        let live_mark = self.live_rigid.len();
        // A written type builds its signature before any body is checked, including in a cycle.
        let mut sigs: Vec<Sig> = Vec::with_capacity(fns.len());
        let mut defined: HashSet<&str> = HashSet::with_capacity(fns.len());
        for stmt in fns {
            let Stmt::Fn { name, params, span, type_params, ret, .. } = stmt else {
                continue;
            };
            if !defined.insert(name.as_str()) {
                // Report and carry on binding it: recovery keeps the rest of the block checkable, and
                // `sigs` must stay index-aligned with `fns` for pass 2.
                self.error(
                    *span,
                    format!("the name `{name}` is defined multiple times in the same group of functions"),
                );
            }
            let declared = self.declare_type_params(type_params);
            let types_mark = env.types.len();
            env.types.extend(declared.iter().map(|(_, name, v)| (name.clone(), Ty::Var(*v))));
            let param_tys: Vec<Ty> = params.iter().map(|p| self.annotated(&env.types, p.ty.as_ref())).collect();
            // A written result that is still open has an error of its own, here or where its alias is declared.
            let ret_written = ret.as_ref().is_some_and(|ty| !matches!(ty.kind, TypeExprKind::Infer));
            let ret = self.annotated(&env.types, ret.as_ref());
            let ret_refused = ret_written && matches!(ret, Ty::Var(v) if !self.is_rigid(v));
            env.types.truncate(types_mark);
            let fun = Ty::Fun(param_tys.clone(), Box::new(ret.clone()));
            let id = self.fresh_id();
            env.stack.push(Binding::new(name.as_str().into(), Scheme::mono(fun.clone()), false, Some(id)));
            sigs.push(Sig { param_tys, ret, ret_refused, fun, declared, id });
        }
        // Keep source order for runs without generic parameters and for duplicate-name recovery.
        if defined.len() == fns.len() && sigs.iter().any(|sig| !sig.declared.is_empty()) {
            self.infer_generic_dependencies(env, fns, &sigs, rec_mark);
        } else {
            for (stmt, sig) in fns.iter().zip(&sigs) {
                self.infer_fn_body(env, stmt, sig);
            }
        }
        env.truncate(rec_mark);
        self.live_rigid.truncate(live_mark);
        self.finish_fn_run(env, fns, &sigs);
    }

    fn infer_generic_dependencies(&mut self, env: &mut TyEnv, fns: &'a [Stmt], sigs: &[Sig], mark: usize) {
        let edges = crate::desugar::fn_run_dependencies(fns, &self.decls.sums);
        let mut needed = vec![false; sigs.len()];
        let mut pending: Vec<_> =
            sigs.iter().enumerate().filter(|(_, sig)| !sig.declared.is_empty()).map(|(i, _)| i).collect();
        while let Some(i) = pending.pop() {
            if !std::mem::replace(&mut needed[i], true) {
                pending.extend(&edges[i]);
            }
        }
        self.projections.push(ProjectionScope::default());
        for group in crate::desugar::strongly_connected(&edges) {
            if needed[group[0]] {
                self.infer_fn_group(env, fns, sigs, mark, &group);
            }
        }
        // A forward ordinary call can determine its callee's type before an operation in the
        // callee needs it, as in `proj((1, true))` before a body containing `p.0`.
        for (i, (stmt, sig)) in fns.iter().zip(sigs).enumerate() {
            if !needed[i] {
                if let Some(scope) = self.projections.last_mut() {
                    scope.body = Some(i);
                }
                self.infer_fn_body(env, stmt, sig);
                self.settle_projections();
            }
        }
        if let Some(scope) = self.projections.pop() {
            for site in scope.pending {
                let recv = self.resolve(&site.recv);
                if self.is_quiet(&recv) {
                    continue;
                }
                if let Ty::Var(recv) = recv {
                    self.projection_sources.extend(scope.ordinary_origins.get(&recv).into_iter().flatten());
                    self.note_active_projection_sources(recv);
                }
                self.unknown_projection(site.index, site.span);
            }
        }
    }

    fn infer_fn_group(&mut self, env: &mut TyEnv, fns: &'a [Stmt], sigs: &[Sig], mark: usize, group: &[usize]) {
        let declared = group.iter().flat_map(|&i| sigs[i].declared.iter().map(move |&(_, _, v)| (i, v)));
        if group.len() > 1
            && let Some((_, component)) = declared.clone().next()
        {
            for (i, v) in declared.clone() {
                self.recursive_params.insert(v, RecursiveParam { component, owners: HashSet::from([i]) });
            }
        }
        for &i in group {
            let body_mark = env.mark();
            if let Some(scope) = self.projections.last_mut() {
                scope.body = Some(i);
                scope.early_env_mark = Some(body_mark);
            }
            self.infer_fn_body(env, &fns[i], &sigs[i]);
            self.settle_projections();
        }
        if let Some(scope) = self.projections.last_mut() {
            scope.body = None;
            scope.early_env_mark = None;
        }
        let ordinary_origin = match &fns[group[0]] {
            Stmt::Fn { span, .. } if declared.clone().next().is_none() => Some(*span),
            _ => None,
        };
        if ordinary_origin.is_some_and(|origin| self.shared_functions.contains(&origin)) {
            if let Some(scope) = self.projections.last_mut() {
                scope.shared_signatures.extend(group.iter().map(|&i| sigs[i].fun.clone()));
            }
            return;
        }
        // Publish a scheme only after all bodies in the component share their constraints.
        // A helper used by two generic callers must not retain either caller's rigid parameter.
        // Keep captured outer types monomorphic and quantify this group's own rigid parameters.
        let mut quantified = HashSet::new();
        for (_, v) in declared {
            self.recursive_params.remove(&v);
            if let Ty::Var(w) = self.resolve(&Ty::Var(v)) {
                quantified.insert(w);
            }
        }
        for &i in group {
            let mut scheme = self.generalize(&env.stack[..mark], &sigs[i].fun, EqDefault::Defer);
            let mut own = Vec::new();
            self.free_vars(&scheme.ty, &mut own);
            own.retain(|v| quantified.contains(v));
            scheme.vars.extend(own);
            if let Some(origin) = ordinary_origin
                && let Some(scope) = self.projections.last_mut()
            {
                for &v in &scheme.vars {
                    scope.ordinary_origins.entry(v).or_default().insert(origin);
                    self.ordinary_instances.entry(v).or_insert(OrdinaryInstances { group: origin, vars: Vec::new() });
                }
            }
            env.stack[mark + i].set_scheme(scheme);
        }
    }

    fn infer_fn_body(&mut self, env: &mut TyEnv, stmt: &'a Stmt, sig: &Sig) {
        let Stmt::Fn { params, body, span, ret, .. } = stmt else {
            return;
        };
        let body_mark = env.mark();
        let types_mark = env.types.len();
        env.types.extend(sig.declared.iter().map(|(_, name, v)| (name.clone(), Ty::Var(*v))));
        // Parameters are assignable within their own function, even without `let mut`; the names a
        // patterned parameter binds are not, as a `let (a, b)`'s are not.
        self.refuse_repeated_parameters(params);
        for (p, pt) in params.iter().zip(&sig.param_tys) {
            self.bind_param(env, p, pt);
        }
        let was_dead = std::mem::take(&mut self.dead);
        let loops = std::mem::take(&mut self.loops);
        let returns = Returns::new(sig.ret.clone(), sig.param_tys.clone());
        self.returns.push(Returns { unknown: sig.ret_refused, ..returns });
        let outer_body = self.enter_body();
        let body_ty = self.infer_block(env, body);
        self.body = outer_body;
        self.loops = loops;
        self.dead = was_dead;
        let at = match ret {
            Some(_) => body.tail.as_deref().map_or(body.span, Expr::span),
            None => *span,
        };
        self.finish_return(&body_ty, at, ret.is_some());
        env.truncate(body_mark);
        env.types.truncate(types_mark);
    }

    fn finish_fn_run(&mut self, env: &mut TyEnv, fns: &[Stmt], sigs: &[Sig]) {
        let mut outer_free = Vec::new();
        if sigs.iter().any(|sig| !sig.declared.is_empty()) {
            let declared = sigs.iter().flat_map(|sig| &sig.declared);
            let wanted: Vec<u32> = declared
                .filter_map(|(_, _, v)| match self.resolve(&Ty::Var(*v)) {
                    Ty::Var(w) => Some(w),
                    _ => None,
                })
                .collect();
            outer_free = self.env_free_among(&env.stack, &wanted);
        }
        let mut escaped = HashSet::new();
        for (stmt, sig) in fns.iter().zip(sigs) {
            let Stmt::Fn { name, .. } = stmt else {
                continue;
            };
            for (span, tp, v) in &sig.declared {
                if let Ty::Var(w) = self.resolve(&Ty::Var(*v))
                    && outer_free.contains(&w)
                {
                    self.error(
                        *span,
                        format!("type parameter `{tp}` of `{name}` is tied to a binding outside `{name}`"),
                    );
                    escaped.insert(w);
                }
            }
        }
        // Keep a private copy of the escaped parameters in the inferred signatures and pending
        // comparisons. The original variables still reach outer bindings, which need to recover
        // as flexible types without losing any aliases between those bindings.
        let mut recovered = HashMap::new();
        for v in escaped {
            let copy = self.fresh_id();
            self.rigid.insert(copy, self.rigid[&v].clone());
            recovered.insert(v, Ty::Var(copy));
        }
        for (stmt, sig) in fns.iter().zip(sigs) {
            let Stmt::Fn { name, .. } = stmt else {
                continue;
            };
            let mut scheme = self.generalize(&env.stack, &sig.fun, EqDefault::Int);
            // Quantify escaped parameters for recovery so callers do not repeat the error.
            if !recovered.is_empty() {
                let mut free = Vec::new();
                self.free_vars(&scheme.ty, &mut free);
                scheme.vars.extend(free.into_iter().filter_map(|v| match recovered.get(&v) {
                    Some(Ty::Var(copy)) => Some(*copy),
                    _ => None,
                }));
                scheme.ty = subst_vars(&scheme.ty, &recovered);
            }
            if let Some(slot) = self.dead_signatures.get_mut(&sig.id) {
                *slot = Some(scheme.clone());
            }
            env.insert(name.clone(), scheme, false);
        }
        if !recovered.is_empty() {
            let mut pending = std::mem::take(&mut self.operand_pending);
            for site in &mut pending {
                site.ty = subst_vars(&self.resolve(&site.ty), &recovered);
            }
            self.operand_pending = pending;
            let mut method_pending = std::mem::take(&mut self.method_pending);
            for site in &mut method_pending {
                site.recv = subst_vars(&self.resolve(&site.recv), &recovered);
            }
            self.method_pending = method_pending;
            let mut range_pending = std::mem::take(&mut self.range_pending);
            for site in &mut range_pending {
                site.ty = subst_vars(&self.resolve(&site.ty), &recovered);
            }
            self.range_pending = range_pending;
            let mut cast_pending = std::mem::take(&mut self.cast_pending);
            for site in &mut cast_pending {
                site.ty = subst_vars(&self.resolve(&site.ty), &recovered);
            }
            self.cast_pending = cast_pending;
            for v in recovered.into_keys() {
                let recovery = self.fresh();
                self.bind(v, recovery);
            }
        }
    }

    /// A `fn`'s `<T, U>`: a fresh rigid variable per name, live until its run is generalized, with
    /// each name's span. A name declared twice, or one a built-in type has, is reported and skipped,
    /// so the first `T`, or the built-in, is what the name means.
    fn declare_type_params(&mut self, type_params: &[TypeParam]) -> Vec<(Span, String, u32)> {
        let mut declared: Vec<(Span, String, u32)> = Vec::with_capacity(type_params.len());
        for tp in type_params {
            if BUILTIN_TYPES.iter().any(|(n, _)| *n == tp.name) {
                let msg = format!("`{}` is a built-in type and cannot name a type parameter", tp.name);
                self.error(tp.span, msg);
                continue;
            }
            if declared.iter().any(|(_, n, _)| *n == tp.name) {
                self.error(tp.span, format!("type parameter `{}` is declared twice", tp.name));
                continue;
            }
            let v = self.fresh_id();
            self.rigid.insert(v, tp.name.clone());
            self.live_rigid.push(v);
            declared.push((tp.span, tp.name.clone(), v));
        }
        declared
    }

    /// The type a written annotation stands for, or a fresh variable where none is written.
    fn annotated(&mut self, scope: &[(String, Ty)], ty: Option<&TypeExpr>) -> Ty {
        match ty {
            Some(ty) => self.resolve_type(scope, ty),
            None => self.fresh(),
        }
    }

    /// The `Ty` a written type stands for. A name is a type parameter in `scope`, innermost first, then
    /// rxC's `char`, which is `Int`, then a built-in from `prelude::BUILTIN_TYPES`, then a declared type or
    /// alias; `_` is a fresh flexible variable. A part that names no type, or gives a name the wrong number
    /// of arguments, is reported at the name and becomes a fresh variable, so one bad name adds no mismatch
    /// of its own.
    fn resolve_type(&mut self, scope: &[(String, Ty)], ty: &TypeExpr) -> Ty {
        self.resolve_type_at(scope, ty, 0)
    }

    /// `resolve_type` of a part `depth` levels inside a written type. Recursive, bounded by the parser's
    /// `MAX_PARSE_DEPTH`, which every written type passed through.
    fn resolve_type_at(&mut self, scope: &[(String, Ty)], ty: &TypeExpr, depth: usize) -> Ty {
        match &ty.kind {
            TypeExprKind::Infer | TypeExprKind::Refused { .. } => self.fresh(),
            TypeExprKind::Tuple(parts) => {
                Ty::Tuple(parts.iter().map(|p| self.resolve_type_at(scope, p, depth + 1)).collect())
            }
            TypeExprKind::Fun { params, ret } => {
                let params = params.iter().map(|p| self.resolve_type_at(scope, p, depth + 1)).collect();
                Ty::Fun(params, Box::new(self.resolve_type_at(scope, ret, depth + 1)))
            }
            TypeExprKind::Named { name, name_span, args } => {
                let arg_tys: Vec<Ty> = args.iter().map(|a| self.resolve_type_at(scope, a, depth + 1)).collect();
                if let Some((_, param)) = scope.iter().rev().find(|(n, _)| n == name) {
                    if args.is_empty() {
                        return param.clone();
                    }
                    self.error(*name_span, format!("type parameter `{name}` takes no type arguments"));
                    return self.fresh();
                }
                // rxC's `char` promotes to `int`, matching C.
                if self.language == Language::C && name == "char" && args.is_empty() {
                    return Ty::Int;
                }
                let found = arg_tys.len();
                let arity = if let Some(&(_, arity)) = BUILTIN_TYPES.iter().find(|(n, _)| n == name) {
                    if let Some(built) = builtin_type(name, arg_tys) {
                        return built;
                    }
                    arity
                } else if let Some(def) = self.decls.defs.get(name) {
                    if def.params.len() == found {
                        return Ty::Named(name.clone(), arg_tys);
                    }
                    def.params.len()
                } else if self.decls.enums.contains(name) {
                    if found == 0 {
                        return Ty::Int;
                    }
                    0
                } else if self.decls.aliases.contains_key(name) {
                    if found == 0 {
                        return self.alias_type(name, *name_span, depth);
                    }
                    0
                } else {
                    self.error(*name_span, format!("unknown type `{name}`"));
                    return self.fresh();
                };
                let name = if self.language == Language::Ml && name == "List" { "list" } else { name };
                let msg = if arity == 0 {
                    format!("`{name}` takes no type arguments")
                } else {
                    let s = if arity == 1 { "" } else { "s" };
                    format!("`{name}` takes {arity} type argument{s}, found {found}")
                };
                self.error(*name_span, msg);
                self.fresh()
            }
        }
    }

    /// Enter what `alias` stands for in the table, unless it is refused. Answers whether that is for its size:
    /// it is too large itself, or `names_oversized`, naming one that is and that has the error. The size and the
    /// refusal of `_` are redextape's alone: what another front-end refuses in a target reads `_`.
    fn read_alias(&mut self, (name, name_span, target): WrittenAlias<'_>, names_oversized: bool) -> bool {
        if self.language == Language::Redextape {
            if let Some(hole) = target.infer_span() {
                self.error(hole, "a type alias must be written out in full: `_` is not allowed here");
                return false;
            }
            let mut left = MAX_INSTANTIATION_WORK;
            if !self.aliases_fit(target, 0, &mut left) {
                if !names_oversized {
                    self.error(name_span, alias_limit(name));
                }
                return true;
            }
        }
        let ty = self.resolve_type(&[], target);
        // Entered, it would start a chain that names it small again, to be refused once more further on.
        if names_oversized {
            return true;
        }
        if let Some(decls) = Rc::get_mut(&mut self.decls) {
            decls.aliases.insert(name.to_string(), ty);
        }
        false
    }

    /// Whether copying every alias that `ty`, `depth` levels inside a target, names stays within `left` nodes
    /// and leaves no type deeper than a written one may be.
    fn aliases_fit(&self, ty: &TypeExpr, depth: usize, left: &mut usize) -> bool {
        match &ty.kind {
            TypeExprKind::Infer | TypeExprKind::Refused { .. } => true,
            TypeExprKind::Named { name, args, .. } => {
                self.decls.aliases.get(name).is_none_or(|target| reserve_alias(target, depth, left))
                    && args.iter().all(|a| self.aliases_fit(a, depth + 1, left))
            }
            TypeExprKind::Tuple(parts) => parts.iter().all(|p| self.aliases_fit(p, depth + 1, left)),
            TypeExprKind::Fun { params, ret } => {
                params.iter().chain([&**ret]).all(|p| self.aliases_fit(p, depth + 1, left))
            }
        }
    }

    /// The alias `name`, used at `at`, `depth` levels inside a written type: a copy of what it stands for.
    /// redextape's is priced before it is made, and rxML's parser has priced its own. An rxC typedef can only nest
    /// lists, so its depth bounds its size: a use that would nest deeper than the parser lets a type is left to
    /// inference. In a program only a chain through tags that nothing declares gets that far, and the parser has
    /// reported those.
    fn alias_type(&mut self, name: &str, at: Span, depth: usize) -> Ty {
        let decls = Rc::clone(&self.decls);
        let target = decls.aliases.get(name).unwrap_or(&REFUSED_ALIAS);
        match self.language {
            Language::Redextape => {}
            Language::C => {
                let mut unmetered = usize::MAX;
                return if reserve_alias(target, depth, &mut unmetered) { target.clone() } else { self.fresh() };
            }
            Language::Ml => return target.clone(),
        }
        let Some(work) = self.alias_type_work else { return self.fresh() };
        let cap = work.min(MAX_INSTANTIATION_WORK);
        let mut left = cap;
        let fits = reserve_alias(target, depth, &mut left);
        self.alias_type_work = Some(work - (cap - left));
        if fits {
            return self.with_fresh_vars(target);
        }
        let mut whole = MAX_INSTANTIATION_WORK;
        if reserve_alias(target, depth, &mut whole) {
            // The use is within its own limit, so what ran out is what every use shares.
            self.alias_type_work = None;
            self.error(at, "the program's uses of type aliases exceed the type expansion limit");
        } else {
            self.error(at, alias_limit(name));
        }
        self.fresh()
    }

    /// `ty` with a fresh variable in place of each one it holds. One shared by every use of an alias would
    /// join them, and a part that was already refused would then add a mismatch.
    fn with_fresh_vars(&mut self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(_) => self.fresh(),
            Ty::List(elem) => Ty::List(Box::new(self.with_fresh_vars(elem))),
            Ty::Fun(params, ret) => {
                let params = params.iter().map(|p| self.with_fresh_vars(p)).collect();
                Ty::Fun(params, Box::new(self.with_fresh_vars(ret)))
            }
            Ty::Tuple(parts) => Ty::Tuple(parts.iter().map(|p| self.with_fresh_vars(p)).collect()),
            Ty::Named(name, args) => Ty::Named(name.clone(), args.iter().map(|a| self.with_fresh_vars(a)).collect()),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => ty.clone(),
        }
    }

    /// Refuse `name`, which a literal, a pattern or a path writes and no `enum` or `struct` declares. An alias
    /// is not looked through: the literal would have to take its arguments, `O::Some(true)` through
    /// `type O = Option<Int>;` among them. One that was refused has its error already.
    #[inline(never)]
    fn no_such_type(&mut self, name: &str, at: Span) {
        let msg = match self.decls.aliases.get(name) {
            None => format!("unknown type `{name}`"),
            Some(Ty::Var(_)) => {
                self.refused_uses += 1;
                return;
            }
            Some(target) => {
                let write = if let Ty::Named(n, _) = target { format!("; write `{n}`") } else { String::new() };
                format!("`{name}` is a type alias and cannot build or match a value{write}")
            }
        };
        self.error(at, msg);
    }

    /// A declaration met as a statement. `declare` read every top-level declaration before any statement, so one
    /// there is already done; one anywhere else declares nothing and is refused at its name.
    fn declared_at_top(&mut self, name_span: Span, span: Span) {
        if !self.decls.top.contains(&span) {
            self.error(name_span, "a type declaration must be at the top level of the program");
        }
    }

    fn declared_field_type(&mut self, scope: &[(String, Ty)], ty: &TypeExpr) -> Ty {
        if let Some(hole) = ty.infer_span() {
            self.error(hole, "a declaration writes each field's type; `_` cannot stand for one");
        }
        self.resolve_type(scope, ty)
    }

    fn record_fields(&mut self, scope: &[(String, Ty)], fields: &[Param]) -> Vec<(String, Ty)> {
        let mut record = Vec::with_capacity(fields.len());
        let mut names: HashSet<&str> = HashSet::new();
        for field in fields {
            if !names.insert(&field.name) {
                self.error(field.span, format!("field `{}` is declared twice", field.name));
                continue;
            }
            let ty = field.ty.as_ref().map_or(Ty::Nat, |ty| {
                if let Some(hole) = ty.infer_span() {
                    self.error(hole, "a field's type must be written out in full: `_` is not allowed here");
                }
                self.resolve_type(scope, ty)
            });
            record.push((field.name.clone(), ty));
        }
        record
    }

    /// The type of field `name` in a value of type `recv`, recorded at `site` as `TypedSite::Field` with the
    /// record's type. The receiver's type must be known by here: a field is found by its record's name, which
    /// nothing later can supply, so an open receiver is refused rather than deferred as a tuple part is. In
    /// rxML a field name belongs to one record type, which an open receiver takes. `None` once a problem is
    /// reported at `at`.
    fn field_type(&mut self, recv: &Ty, name: &str, at: Span, site: Span) -> Option<Ty> {
        if !reserve_field_work(recv, TypeVars::Inferred(&self.subst), &mut self.field_type_work) {
            self.error(at, format!("type of field `{name}` exceeds the field type expansion limit"));
            return None;
        }
        let recv = self.resolve(recv);
        match &recv {
            quiet if self.is_quiet(quiet) => {
                self.note_missing(site, &recv);
                return Some(self.fresh_quiet());
            }
            Ty::Var(v) if !self.is_rigid(*v) && self.language == Language::Ml => {
                return self.field_owner_type(&recv, name, at, site);
            }
            Ty::Var(v) if !self.is_rigid(*v) => {
                let msg =
                    format!("the type of this value must be known here to read field `{name}`; add a type annotation");
                self.error(at, msg);
                self.note_missing(site, &recv);
                return None;
            }
            Ty::Named(n, args) => {
                if let Some(TyDef { kind: TyDefKind::Record(fields), .. }) = self.decls.defs.get(n)
                    && let Some((_, ty)) = fields.iter().find(|(f, _)| f == name)
                {
                    if !reserve_field_work(ty, TypeVars::Params(args), &mut self.field_type_work) {
                        self.error(at, format!("type of field `{name}` exceeds the field type expansion limit"));
                        return None;
                    }
                    let field = subst_params(ty, args);
                    self.node_types.insert((site, TypedSite::Field), recv);
                    return Some(field);
                }
                let shown = self.record_name(n);
                self.error(at, format!("`{shown}` has no field `{name}`"));
            }
            other => {
                let msg = format!("`{}` has no field `{name}`", self.type_text(other));
                self.error(at, msg);
            }
        }
        self.note_missing(site, &recv);
        None
    }

    /// Record `recv` as the receiver at `site` of a field or method that was not found, or that is not looked up
    /// since a refusal left `recv` open. It is resolved with the other sites once inference ends, so that a later use
    /// of the receiver still types it.
    fn note_missing(&mut self, site: Span, recv: &Ty) {
        // What the checker chose above this place for the receiver holds here, and so does a number it chose for a
        // part of it. The numbers are kept for this site alone, as at one above the choice the variable is still open.
        let recv = Self::trial_head(recv, TypeVars::Inferred(&self.subst)).clone();
        let mut numbers = HashSet::new();
        // Not `free_vars`, which reports a type too large to walk. `resolve_missing` drops one.
        if reserve_field_work(&recv, TypeVars::Inferred(&self.subst), &mut { MAX_INSTANTIATION_WORK }) {
            self.walk_free_vars(&recv, &mut |v| {
                if self.int_vars.contains(&v) {
                    numbers.insert(v);
                }
            });
        }
        self.numbers_at.insert(site, numbers);
        self.node_types.insert((site, TypedSite::Missing), recv);
    }

    /// The type of field `name` read from `recv`, an open receiver in rxML: the one record type declared
    /// before `site` with that field, at fresh arguments, which `recv` is unified with and `site` records as
    /// `field_type` does.
    fn field_owner_type(&mut self, recv: &Ty, name: &str, at: Span, site: Span) -> Option<Ty> {
        let declared_before = |owner: &str| self.decls.record_spans.get(owner).is_none_or(|d| d.end <= site.start);
        let owner = self.decls.defs.iter().find_map(|(owner, def)| match &def.kind {
            TyDefKind::Record(fields) if declared_before(owner) => {
                fields.iter().find(|(f, _)| f == name).map(|(_, ty)| (owner.clone(), def.params.len(), ty.clone()))
            }
            TyDefKind::Record(_) | TyDefKind::Sum(_) => None,
        });
        let Some((owner, arity, field)) = owner else {
            self.error(at, format!("unbound record field `{name}`"));
            self.note_missing(site, recv);
            return None;
        };
        let args: Vec<Ty> = (0..arity).map(|_| self.fresh()).collect();
        if !reserve_field_work(&field, TypeVars::Params(&args), &mut self.field_type_work) {
            self.error(at, format!("type of field `{name}` exceeds the field type expansion limit"));
            return None;
        }
        let record = Ty::Named(owner, args.clone());
        self.unify(recv, &record, site);
        self.node_types.insert((site, TypedSite::Field), record);
        Some(subst_params(&field, &args))
    }

    /// `name { fields, ..base }`: each written value is checked in order, then the base, which must have the
    /// literal's own type, then whether every field is given once. An unknown name still checks the values.
    fn infer_record_lit(
        &mut self,
        env: &TyEnv,
        name: &str,
        name_span: Span,
        fields: &'a [FieldInit],
        base: Option<&'a Expr>,
    ) -> Ty {
        let decl = match self.decls.defs.get(name).map(|d| (d.params.len(), &d.kind)) {
            Some((arity, TyDefKind::Record(body))) => {
                let body = body.clone();
                let args: Vec<Ty> = (0..arity).map(|_| self.fresh()).collect();
                let fields: Vec<_> = body.into_iter().map(|(name, ty)| (name, subst_params(&ty, &args))).collect();
                Some((args, fields))
            }
            Some((_, TyDefKind::Sum(_))) => {
                self.error(name_span, format!("`{name}` is not a record type"));
                None
            }
            None if BUILTIN_TYPES.iter().any(|(n, _)| *n == name) => {
                self.error(name_span, format!("`{name}` is not a record type"));
                None
            }
            None => {
                self.no_such_type(name, name_span);
                None
            }
        };
        let mut given: Vec<&str> = Vec::with_capacity(fields.len());
        for field in fields {
            let vt = self.infer_expr(env, &field.value);
            self.require_value(&vt, field.value.span());
            if given.contains(&field.name.as_str()) {
                self.error(field.name_span, format!("field `{}` is given twice", field.name));
                continue;
            }
            given.push(&field.name);
            if let Some((_, body)) = &decl {
                if let Some((_, ty)) = body.iter().find(|(n, _)| *n == field.name) {
                    self.unify(ty, &vt, field.value.span());
                } else {
                    let shown = self.record_name(name);
                    self.error(field.name_span, format!("`{shown}` has no field `{}`", field.name));
                }
            }
        }
        let Some((args, body)) = decl else {
            if let Some(base) = base {
                self.infer_expr(env, base);
            }
            return self.fresh();
        };
        let ty = Ty::Named(name.to_string(), args);
        if let Some(base) = base {
            let bt = self.infer_expr(env, base);
            self.record_value(base.span(), &bt);
            self.unify(&ty, &bt, base.span());
        } else {
            for (field, _) in &body {
                if !given.contains(&field.as_str()) {
                    let shown = self.record_name(name);
                    self.error(name_span, format!("missing field `{field}` in `{shown}`"));
                }
            }
        }
        ty
    }

    /// The type stored into by `target.path = …`: the root's own, then each field's in turn. `None` once a
    /// segment is refused, which `field_type` has reported.
    fn path_type(&mut self, root: Ty, path: &[Param]) -> Option<Ty> {
        let mut ty = root;
        for seg in path {
            ty = self.field_type(&ty, &seg.name, seg.span, seg.span)?;
        }
        Some(ty)
    }

    /// Check arguments in order. A closure sees the types supplied by the receiver and earlier arguments.
    /// Only successful constraints are applied early; the whole-call unification reports mismatches.
    fn infer_args(&mut self, env: &TyEnv, callee: &Ty, mut tys: Vec<Ty>, args: &'a [Expr], at: Span) -> Vec<Ty> {
        let total = tys.len() + args.len();
        let mut params = None;
        let mut checked = 0;
        for arg in args {
            if let Expr::Lambda { params: closure, .. } = arg {
                if params.is_none() {
                    params = self.call_params(callee, total).map(<[Ty]>::to_vec);
                }
                if let Some(params) = &params {
                    for (param, ty) in params[checked..tys.len()].iter().zip(&tys[checked..]) {
                        self.constrain_closure_argument(param, ty, at);
                    }
                    checked = tys.len();
                    if let Ty::Fun(expected, _) = self.resolve(&params[checked])
                        && expected.len() == closure.len()
                    {
                        self.expected_params = Some(expected);
                    }
                }
            }
            let ty = self.infer_expr(env, arg);
            self.expected_params = None;
            tys.push(ty);
        }
        tys
    }

    fn call_params<'t>(&'t self, mut callee: &'t Ty, total: usize) -> Option<&'t [Ty]> {
        while let Ty::Var(v) = callee {
            callee = self.subst.get(v)?;
        }
        let Ty::Fun(params, _) = callee else { return None };
        (params.len() == total).then_some(params)
    }

    fn constrain_closure_argument(&mut self, param: &Ty, given: &Ty, span: Span) {
        if self.expansion_limit.get().is_some() {
            return;
        }
        match self.unifiable(param, given) {
            Some(true) => self.unify(param, given, span),
            Some(false) => {}
            None => self.expansion_limit.set(Some(span)),
        }
    }

    /// Probe compatibility without changing inference. Distinct rigid variables are incompatible
    /// here, even if the real unifier could align them as recursive siblings. `None` reports a type
    /// that cannot fit the inference limit.
    fn unifiable(&self, a: &Ty, b: &Ty) -> Option<bool> {
        let mut local = HashMap::new();
        let mut work = vec![(a, b, None)];
        while let Some((a, b, checked_at)) = work.pop() {
            let checked = Some(local.len());
            let vars = TypeVars::Trial { inferred: &self.subst, provisional: &local };
            // Each operand gets the real materialization limit. A new binding can enlarge pending
            // parts, so they reuse their parent's check only while the substitution is the same.
            if checked_at != checked {
                for operand in [a, b] {
                    let mut left = MAX_INSTANTIATION_WORK;
                    reserve_type(operand, vars, MAX_TYPE_DEPTH as usize, &mut left).ok()?;
                }
            }
            let (a, b) = (Self::trial_head(a, vars), Self::trial_head(b, vars));
            match (a, b) {
                (Ty::Var(v), Ty::Var(w)) if v == w => {}
                (Ty::Var(v), Ty::Var(w)) if !self.is_rigid(*v) && !self.is_rigid(*w) => {
                    if self.int_vars.contains(v) && !self.int_vars.contains(w) {
                        local.insert(*w, a);
                    } else {
                        local.insert(*v, b);
                    }
                }
                (Ty::Var(v), Ty::Int | Ty::Nat) | (Ty::Int | Ty::Nat, Ty::Var(v)) if !self.is_rigid(*v) => {
                    let concrete = if matches!(a, Ty::Int | Ty::Nat) { a } else { b };
                    local.insert(*v, concrete);
                }
                (Ty::Var(v), other) | (other, Ty::Var(v)) if !self.is_rigid(*v) && !self.int_vars.contains(v) => {
                    // The occurs walk visits only the type already reserved for this operand.
                    if Self::trial_occurs(*v, other, vars) {
                        return Some(false);
                    }
                    local.insert(*v, other);
                }
                (Ty::Nat, Ty::Nat)
                | (Ty::Int, Ty::Int)
                | (Ty::Bool, Ty::Bool)
                | (Ty::Unit, Ty::Unit)
                | (Ty::Char, Ty::Char)
                | (Ty::String, Ty::String) => {}
                (Ty::List(x), Ty::List(y)) => work.push((x, y, checked)),
                (Ty::Fun(p1, r1), Ty::Fun(p2, r2)) if p1.len() == p2.len() => {
                    work.push((r1, r2, checked));
                    work.extend(p1.iter().zip(p2).rev().map(|(x, y)| (x, y, checked)));
                }
                (Ty::Tuple(xs), Ty::Tuple(ys)) if xs.len() == ys.len() => {
                    work.extend(xs.iter().zip(ys).rev().map(|(x, y)| (x, y, checked)));
                }
                (Ty::Named(n1, xs), Ty::Named(n2, ys)) if n1 == n2 && xs.len() == ys.len() => {
                    work.extend(xs.iter().zip(ys).rev().map(|(x, y)| (x, y, checked)));
                }
                _ => return Some(false),
            }
        }
        Some(true)
    }

    fn trial_head<'t>(mut ty: &'t Ty, vars: TypeVars<'t, '_>) -> &'t Ty {
        while let Ty::Var(v) = ty
            && let Some(next) = vars.binding(*v)
        {
            ty = next;
        }
        ty
    }

    fn trial_occurs(v: u32, ty: &Ty, vars: TypeVars<'_, '_>) -> bool {
        let mut work = vec![ty];
        while let Some(t) = work.pop() {
            match Self::trial_head(t, vars) {
                Ty::Var(w) if *w == v => return true,
                Ty::List(e) => work.push(e),
                Ty::Fun(ps, r) => {
                    work.extend(ps);
                    work.push(r);
                }
                Ty::Tuple(ps) | Ty::Named(_, ps) => work.extend(ps),
                Ty::WithDefs(_, r) => work.push(r),
                Ty::Var(_) | Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
            }
        }
        false
    }

    /// Refuse, with one error, a call `recv.name(…)` that can reach no function: `name` is a variable, `bound`,
    /// that holds none, or no `name` is in scope and it is a field of the record `recv` is.
    #[inline(never)]
    fn refuse_uncallable(&mut self, bound: Option<&Ty>, recv: &Expr, recv_ty: &Ty, name: &str, span: Span) -> bool {
        let holds_no_function = |ty| match Self::trial_head(ty, TypeVars::Inferred(&self.subst)) {
            Ty::Var(v) => self.is_rigid(*v) || self.int_vars.contains(v),
            Ty::Fun(..) | Ty::WithDefs(..) => false,
            _ => true,
        };
        if !bound.is_none_or(holds_no_function) {
            return false;
        }
        let field = self.field_called(recv, recv_ty, name);
        let Some(message) = field.or_else(|| bound.map(|_| self.variable_called(name))) else { return false };
        self.error(span, message);
        true
    }

    /// What a method call on a record with a field `name` is told: `.name(` never calls the field. `None` where
    /// some version of the method takes the record, so that call is left alone.
    fn field_called(&self, recv: &Expr, recv_ty: &Ty, name: &str) -> Option<String> {
        let inferred = TypeVars::Inferred(&self.subst);
        let record = Self::trial_head(recv_ty, inferred);
        let Ty::Named(n, args) = record else { return None };
        let TyDefKind::Record(fields) = &self.decls.defs.get(n)?.kind else { return None };
        let (_, field) = fields.iter().find(|(f, _)| f == name)?;
        let mut methods = library::of(self.language, self.curried).methods(name);
        // `holds` goes by name, and a type of the library's name with another shape is another type.
        if !self.decls.mismatched.contains(n) && methods.any(|f| f.receiver().is_some_and(|r| r.holds(record))) {
            return None;
        }
        let shown = match recv {
            Expr::Var { name, .. } => name.as_str(),
            _ => "…",
        };
        // A field typed by one of the struct's parameters has that argument's type.
        let field = match field {
            Ty::Var(i) => args.get(*i as usize).unwrap_or(field),
            _ => field,
        };
        let call = format!("to call the function in field `{name}`, write `({shown}.{name})(…)`");
        let how = match Self::trial_head(field, inferred) {
            // One of a type still open may hold a function, and a call is what was written.
            Ty::Var(v) if !self.is_rigid(*v) && !self.int_vars.contains(v) => call,
            Ty::Fun(..) => call,
            _ => format!("`{name}` is a field, so write `{shown}.{name}`"),
        };
        Some(format!("no method `{name}` on `{}`; {how}", self.type_text(&self.resolve(recv_ty))))
    }

    /// What `x.name(…)` is told when `name` is a variable that holds no function, or `nil`.
    fn variable_called(&self, name: &str) -> String {
        if library::of(self.language, self.curried).methods(name).next().is_some() {
            format!("`{name}` is a variable here, and hides the method `{name}`")
        } else {
            format!("`{name}` is a value here, not a function")
        }
    }

    /// Refuse a call `recv.name(args)` of a function that takes `takes` arguments, the receiver among them. Only
    /// the arguments' own errors are added to it: no closure among them learns what it is given.
    #[inline(never)]
    fn refuse_count(&mut self, env: &TyEnv, takes: usize, args: &'a [Expr], span: Span) -> Ty {
        self.error(span, format!("this function takes {takes} argument(s) but {} were supplied", args.len() + 1));
        self.infer_quiet_method(env, args)
    }

    /// Whether `recv_ty` is known, and is not the list, string or `Option` that `method`, of type `fun_ty`, is for,
    /// which is reported. Its arguments are then held to nothing, a closure's parameters included. A number is left
    /// to the call: one not settled yet may still become the `Int` or `Nat` it takes.
    fn refuse_receiver(&mut self, method: &library::Function, fun_ty: &Ty, recv_ty: &Ty, span: Span) -> bool {
        use library::Receiver;
        let head = Self::trial_head(recv_ty, TypeVars::Inferred(&self.subst));
        let fits = |r| match r {
            Receiver::Int | Receiver::Nat => true,
            Receiver::String | Receiver::Option => r.holds(head),
            Receiver::List | Receiver::ListInt | Receiver::ListNat | Receiver::ListChar | Receiver::ListString => {
                matches!(head, Ty::List(_))
            }
        };
        if matches!(head, Ty::Var(v) if !self.is_rigid(*v)) || method.receiver().is_none_or(fits) {
            return false;
        }
        let Ty::Fun(params, _) = fun_ty else { return false };
        let Some(takes) = params.first() else { return false };
        let before = self.reported();
        self.unify(takes, recv_ty, span);
        self.reported() > before
    }

    /// The library method `recv.name(…)` reaches when no `name` is in scope, or `None` with the error
    /// reported. A name one type's methods hold fixes the receiver through that method's signature; a
    /// name several types share (`len`) picks by the receiver's type, which must be known by the call,
    /// except that `map` on a receiver whose type is still open is the list one.
    fn library_method(&mut self, recv_ty: &Ty, name: &str, span: Span) -> Option<&'static library::Function> {
        let found = self.pick_library_method(recv_ty, name, span)?;
        if let Some(ty) = self.decls.mismatched.iter().find(|ty| mentions(&found.scheme.ty, ty)) {
            self.error(
                span,
                format!("`{name}` uses the library's `{ty}`, and this program declares a different `{ty}`"),
            );
            return None;
        }
        Some(found)
    }

    /// The library method `library_method` reaches, before the check of the types its scheme names.
    fn pick_library_method(&mut self, recv_ty: &Ty, name: &str, span: Span) -> Option<&'static library::Function> {
        let library = library::of(self.language, self.curried);
        let mut methods = library.methods(name);
        let first = methods.next();
        if first.is_some() && methods.next().is_none() {
            return first;
        }
        if first.is_none() {
            self.error(span, format!("unbound variable `{name}`"));
            self.note_missing(span, recv_ty);
            return None;
        }
        let recv_ty = self.resolve(recv_ty);
        if let Some(f) = library.methods(name).find(|f| f.receiver().is_some_and(|r| r.holds(&recv_ty))) {
            return Some(f);
        }
        // Picked at once, not deferred: a waiting call would hold its open types back from `generalize`.
        if let Ty::Var(v) = recv_ty
            && name == "map"
            && !self.is_rigid(v)
            && !self.int_vars.contains(&v)
        {
            self.defaulted.insert(v, OpenTo::Mapped);
            return library.method_of(library::Receiver::List, name);
        }
        let msg = match recv_ty {
            Ty::Var(v) if !self.is_rigid(v) && self.int_vars.contains(&v) => {
                let fits_int =
                    library.methods(name).any(|f| f.receiver().is_some_and(|r| r.holds(&Ty::Int) || r.holds(&Ty::Nat)));
                if fits_int {
                    format!("the type of this value must be known here to call `{name}`; add a type annotation")
                } else {
                    format!("no method `{name}` on `{}`", self.type_text(&recv_ty))
                }
            }
            Ty::Var(v) if !self.is_rigid(v) => {
                format!("the type of this value must be known here to call `{name}`; add a type annotation")
            }
            _ => format!("no method `{name}` on `{}`", self.type_text(&recv_ty)),
        };
        self.error(span, msg);
        None
    }

    /// `target.path = value` or `target.path op= value`: the root must be a `mut` binding, the path's fields
    /// must exist, and the value (or `old op value`) must have the type at the end of the path.
    fn infer_assign(&mut self, env: &TyEnv, stmt: &'a Stmt) {
        let Stmt::Assign { target, path, value, op, target_span, span } = stmt else { return };
        match env.lookup(target) {
            None => self.error(*span, format!("unbound variable `{target}`")),
            Some(b) => {
                if !b.mutable {
                    self.error(*span, format!("cannot assign to immutable variable `{target}`"));
                }
                let root_ty = b.scheme.ty.clone();
                let Some(target_ty) = self.path_type(root_ty, path) else {
                    self.infer_expr(env, value);
                    return;
                };
                let target_span = path.last().map_or(*target_span, |seg| target_span.merge(seg.span));
                let vt = self.infer_expr(env, value);
                self.record_value(value.span(), &vt);
                match op {
                    None => self.unify(&target_ty, &vt, *span),
                    Some(op) => {
                        let before = self.reported();
                        let result =
                            self.operator_type(*op, (&target_ty, target_span), (&vt, value.span()), *span, true);
                        // One error per mistake: an operand already refused says why the store would be.
                        if self.reported() == before {
                            self.unify(&target_ty, &result, *span);
                        }
                    }
                }
            }
        }
    }

    /// The type `ty` writes, once `value`, of type `vt`, has met it. A `Unit`, which the caller
    /// has already reported there as a statement used as a value, is not compared.
    fn meet_annotation(&mut self, env: &TyEnv, vt: &Ty, ty: &TypeExpr, value: &Expr) -> Ty {
        let declared = self.resolve_type(&env.types, ty);
        if self.resolve(vt) != Ty::Unit {
            // Asked as a call that takes the declared type is.
            let one_type = if self.one_type_lets && matches!(value, Expr::Var { .. }) {
                let call = |ty: &Ty| Ty::Fun(vec![ty.clone()], Box::new(Ty::Unit));
                self.one_type_name(env, (&call(&declared), &call(vt)), None, [value])
            } else {
                None
            };
            let reported = self.diags.len();
            self.unify(&declared, vt, value.span());
            self.say_one_type(reported, one_type);
        }
        declared
    }

    /// One arm per statement kind, each delegating where it would run long.
    #[allow(clippy::too_many_lines)]
    fn infer_stmt(&mut self, env: &mut TyEnv, stmt: &'a Stmt) {
        match stmt {
            Stmt::Let { name, name_span, mutable, value, ty, .. } => {
                let vt = self.infer_expr(env, value);
                // A `let` binding a tail-less block (`Unit`) is using a statement as a value.
                self.require_value(&vt, value.span());
                // The value is inferred unaided and then meets its annotation, so a mismatch reads
                // "expected <the annotation>, found <the value's type>" at the value.
                // A statement used as a value is reported once, above, and the annotation then stands
                // for the value.
                let vt = match ty {
                    Some(ty) => self.meet_annotation(env, &vt, ty, value),
                    None => vt,
                };
                self.record_value(value.span(), &vt);
                self.note_binding(name, &vt, *name_span);
                if *mutable {
                    env.insert(name.clone(), Scheme::mono(self.resolve(&vt)), true);
                } else {
                    let binding = self.let_binding(&env.stack, name.clone(), &vt, value, None);
                    env.stack.push(binding);
                }
            }
            // `let (a, b) = e` binds each name as `let a = e.0; let b = e.1;` would, generalised the
            // same way, and refuses a name twice in one pattern; `let P { x, y } = e` as `let x = e.x;
            // let y = e.y;` would. A part may be any pattern, so the pattern must also cover every value
            // of its type: `let (a, 0) = t;` is refused.
            Stmt::LetPat { pattern, value, .. } => {
                let vt = self.infer_expr(env, value);
                self.record_value(value.span(), &vt);
                self.require_value(&vt, value.span());
                let names = self.infer_irrefutable(pattern, &vt, value.span(), "`let`");
                for (name, ty, _) in names {
                    let binding = self.let_binding(&env.stack, name, &ty, value, None);
                    env.stack.push(binding);
                }
            }
            // As `LetPat`, for a pattern that may miss. The `else` block is checked before the names bind, and
            // its type meets nothing, since it must leave on every path.
            Stmt::LetElse { pattern, value, else_blk, else_span, ended_ifs, .. } => {
                let vt = self.infer_expr(env, value);
                self.record_value(value.span(), &vt);
                self.require_value(&vt, value.span());
                let names = self.infer_whole_pattern(pattern, &vt, value.span(), None);
                let before = self.reported();
                self.infer_block(env, else_blk);
                // A block with an error of its own may be missing its way out for that alone.
                if self.reported() == before
                    && let Some(fault) = never::fault(else_blk, ended_ifs, &self.decls.sums)
                {
                    let (at, message) = else_refusal(fault, *else_span);
                    self.error(at, message);
                }
                for (name, ty, _) in names {
                    let binding = self.let_binding(&env.stack, name, &ty, value, Some(else_blk));
                    env.stack.push(binding);
                }
            }
            // A lone `fn` is the degenerate case of a run of one; `infer_block_inner` is the
            // normal call site (it groups consecutive `Stmt::Fn`s before reaching here), but
            // routing a singleton through the same function keeps this arm correct — rather than
            // a second, driftable copy — if `infer_stmt` is ever called on a `Stmt::Fn` directly.
            Stmt::Fn { .. } => self.infer_fn_run(env, std::slice::from_ref(stmt)),
            // A compound `x op= e` is checked as `x = e` is, then as `x op e`, whose type is stored back. A
            // path `x.f.g = e` stores into the last field's type, and needs `x` itself to be mutable.
            Stmt::Assign { .. } => self.infer_assign(env, stmt),
            Stmt::While { cond, body, span, .. } => {
                let ct = self.infer_expr(env, cond);
                self.expect(&ct, &Ty::Bool, *span);
                self.infer_loop_body(env, body);
            }
            Stmt::Expr(e) => {
                let ty = self.infer_expr(env, e);
                self.record_value(e.span(), &ty);
            }
            // Nothing was parsed, so nothing is inferred and nothing is bound. A binding invented
            // here would be a name the source does not contain.
            // A declaration is `declared_at_top`'s, which the block calls before this.
            Stmt::Error { .. }
            | Stmt::SumType { .. }
            | Stmt::RecordType { .. }
            | Stmt::IntConsts { .. }
            | Stmt::TypeAlias { .. } => {}
            // Both bounds are checked in the statement's own env, before the variable exists, so a
            // range that names an outer binding of the same name sees that one. The variable is an
            // immutable number in `inner`, a clone only the body sees, so it cannot leak to the
            // statements after the loop. The body's value is discarded unchecked, as `While`'s is.
            Stmt::For { var, start, end, body, span, .. } => {
                let st = self.infer_expr(env, start);
                let et = self.infer_expr(env, end);
                let bound = self.infer_range_bound(&st, start.span(), &et, end.span(), *span);
                for b in [start, end] {
                    self.record_value(b.span(), &bound);
                }
                let mut inner = clone_env(env);
                inner.insert(var.name.clone(), Scheme::mono(bound), false);
                self.infer_loop_body(&inner, body);
            }
            // The list is checked as `For`'s bounds are, before the variables exist, and unified with
            // `List<t>` before the body is checked, so a use such as `p.0` meets a known `t`. The
            // pattern must cover every element, as a `let`'s must cover its value.
            Stmt::ForEach { pattern, list, body, .. } => {
                let lt = self.infer_expr(env, list);
                self.record_value(list.span(), &lt);
                let elem = self.fresh();
                self.unify(&Ty::List(Box::new(elem.clone())), &lt, list.span());
                let mut inner = clone_env(env);
                for (name, ty, _) in self.infer_irrefutable(pattern, &elem, list.span(), "`for`") {
                    inner.insert(name, Scheme::mono(ty), false);
                }
                self.infer_loop_body(&inner, body);
            }
            // The condition is a `Bool`, refused at its own span as an `if`'s is.
            Stmt::Assert { cond, .. } => {
                let ct = self.infer_expr(env, cond);
                self.expect(&ct, &Ty::Bool, cond.span());
            }
            // `init` binds in `inner`, a clone that the condition, the step and the body see and the
            // statements after the loop do not. The step is checked before the body, so it cannot see
            // the body's names.
            Stmt::StepLoop { init, cond, step, body, .. } => {
                self.infer_step_loop(env, (init, step.as_deref()), cond.as_ref(), body);
            }
        }
    }

    /// `init` binds on an environment of the loop's own, which the condition, the step and the body see;
    /// the step is checked before the body, so the body's names cannot reach it.
    fn infer_step_loop(
        &mut self,
        env: &TyEnv,
        (init, step): (&'a [Stmt], Option<&'a Stmt>),
        cond: Option<&'a Expr>,
        body: &'a Block,
    ) {
        let mut inner = clone_env(env);
        for init in init {
            self.infer_stmt(&mut inner, init);
        }
        if let Some(cond) = cond {
            let ct = self.infer_expr(&inner, cond);
            self.expect(&ct, &Ty::Bool, cond.span());
        }
        if let Some(step) = step {
            self.infer_stmt(&mut inner, step);
        }
        self.infer_loop_body(&inner, body);
    }

    /// The body of a `while`, `for` or step loop, which a `break` with no value leaves.
    fn infer_loop_body(&mut self, env: &TyEnv, body: &'a Block) {
        self.loops.push(LoopTarget::Statement);
        self.infer_block(env, body);
        self.loops.pop();
    }

    /// The type of `lhs op rhs` for an operator other than `==` and `!=`, once its operands are checked:
    /// `&&` and `||` take `Bool`s, every other operator here two `Int`s or two `Nat`s, but for two. `+` also
    /// joins `String`s, and an ordering also takes two `Char`s or two `String`s. Shared by `Binary` and a
    /// compound assignment, so the two accept the same operands. `site` is the operator's span, or the
    /// whole statement's for a compound one, which is where `desugar` finds the operand type.
    ///
    /// An operand already known to be a `String`, an `Int` or a `Nat` (or, for an ordering, a `Char`) picks
    /// that type and the other must match. Two operands both still open meet at one type that waits, as an
    /// `==`'s does, and defaults to `Int` where an `==`'s would; anything else is checked as `Int`.
    fn operator_type(
        &mut self,
        op: BinOp,
        (lt, lhs): (&Ty, Span),
        (rt, rhs): (&Ty, Span),
        site: Span,
        compound: bool,
    ) -> Ty {
        if op == BinOp::Concat {
            self.expect(lt, &Ty::String, lhs);
            self.expect(rt, &Ty::String, rhs);
            self.node_types.insert((site, TypedSite::Operands), Ty::String);
            return Ty::String;
        }
        if op.is_logical() {
            self.expect(lt, &Ty::Bool, lhs);
            self.expect(rt, &Ty::Bool, rhs);
            return Ty::Bool;
        }
        // rxML's `+` adds numbers only, so refuse `String` with a hint toward `^`.
        if op == BinOp::Add && self.language == Language::Ml {
            let string = [(lt, lhs), (rt, rhs)].into_iter().find(|(ty, _)| self.resolve(ty) == Ty::String);
            if let Some((_, at)) = string {
                self.error(at, "`+` adds numbers: join strings with `^`");
                self.node_types.insert((site, TypedSite::Operands), Ty::Int);
                return Ty::Int;
            }
        }
        let ordering = matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
        let (l, r) = (self.resolve(lt), self.resolve(rt));
        let either = |ty: Ty| (l == ty || r == ty).then_some(ty);
        let picked = if (op == BinOp::Add && self.language != Language::Ml) || ordering {
            either(Ty::String)
                .or_else(|| if ordering { either(Ty::Char) } else { None })
                .or_else(|| either(Ty::Int))
                .or_else(|| either(Ty::Nat))
        } else {
            either(Ty::Int).or_else(|| either(Ty::Nat))
        };
        let result = |ty: Ty| if op.is_comparison() { Ty::Bool } else { ty };
        if let Some(ty) = picked {
            self.expect(&l, &ty, lhs);
            self.expect(&r, &ty, rhs);
            self.node_types.insert((site, TypedSite::Operands), ty.clone());
            return result(ty);
        }
        let open = |ty: &Ty| matches!(ty, Ty::Var(v) if !self.is_rigid(*v));
        if open(&l) && open(&r) {
            let before = self.reported();
            self.unify(&l, &r, rhs);
            let u = self.resolve(&l);
            // Arithmetic other than `.rxt`/`.rxc` `+` accepts only `Int` or `Nat`, so promote plain flexible vars.
            let promote = !(ordering || op == BinOp::Add && self.language != Language::Ml);
            if promote
                && let Ty::Var(v) = &u
                && !self.is_rigid(*v)
            {
                self.int_vars.insert(*v);
            }
            if let Ty::Var(v) = &u {
                let to = if ordering {
                    OpenTo::Ordered
                } else if promote {
                    OpenTo::Number
                } else {
                    OpenTo::Added
                };
                self.leave_open(*v, to);
            }
            self.push_operand_site(OperandSite {
                span: site,
                op,
                ty: u.clone(),
                check: self.reported() == before,
                compound,
                free: Free::default(),
            });
            return result(u);
        }
        self.expect(&l, &Ty::Int, lhs);
        self.expect(&r, &Ty::Int, rhs);
        self.node_types.insert((site, TypedSite::Operands), Ty::Int);
        result(Ty::Int)
    }

    /// Wraps `infer_expr_inner` with the depth guard so every nesting level (mutually recursive with
    /// `infer_block`) is counted and every return path decrements `self.depth`.
    fn infer_expr(&mut self, env: &TyEnv, expr: &'a Expr) -> Ty {
        if self.expansion_limit.get().is_some() {
            return Ty::Nat;
        }
        self.depth += 1;
        if self.depth > MAX_TYPE_DEPTH {
            if self.depth == MAX_TYPE_DEPTH + 1 {
                self.error(expr.span(), "expression nested too deeply");
            }
            self.depth -= 1;
            return self.fresh();
        }
        let outer = std::mem::replace(&mut self.current_span, expr.span());
        let ty = self.infer_expr_inner(env, expr);
        if self.kept.contains(&std::ptr::from_ref(expr)) {
            self.record_value(expr.span(), &ty);
        }
        self.current_span = outer;
        self.depth -= 1;
        ty
    }

    #[allow(clippy::too_many_lines)]
    fn infer_expr_inner(&mut self, env: &TyEnv, expr: &'a Expr) -> Ty {
        match expr {
            Expr::Nat { value, span } => {
                let v = self.fresh_id();
                self.int_vars.insert(v);
                let ty = Ty::Var(v);
                self.literal_pending.push(LiteralSite { span: *span, value: *value, ty: ty.clone() });
                ty
            }
            Expr::IntConst { .. } => Ty::Int,
            Expr::Bool { .. } => Ty::Bool,
            Expr::Char { .. } => Ty::Char,
            Expr::Str { .. } => Ty::String,
            Expr::Var { name, span } => {
                if let Some(b) = env.lookup(name) {
                    self.instantiate(&b.scheme)
                } else if name.contains('.') {
                    // Only `List.map` asks: `fn_schemes` checks a library inside its own initialiser,
                    // whose files name none, and asking there would wait on that initialiser forever.
                    let library = library::of(self.language, self.curried);
                    if let Some(f) = library.named(name) {
                        // `Option.map` reads the library's `option`, not one this program reshaped.
                        if let Some(ty) = self.decls.mismatched.iter().find(|ty| mentions(&f.scheme.ty, ty)) {
                            let message = format!(
                                "`{name}` uses the library's `{ty}`, and this program declares a different `{ty}`"
                            );
                            self.error(*span, message);
                            return self.fresh_quiet();
                        }
                        return self.instantiate_library(&f.scheme);
                    }
                    let message = library.unbound_member(self.language, name);
                    self.error(*span, message.unwrap_or_else(|| format!("unbound variable `{name}`")));
                    self.fresh_quiet()
                } else if let Some(f) = library::of(self.language, self.curried).named(name) {
                    // Asked only on a miss: the library's own bodies name nothing free (`Library::build`
                    // refuses it), so checking them never re-enters the library being built.
                    self.instantiate_library(&f.scheme)
                } else if self.language == Language::Ml
                    && let Some(first) = pair_part(name)
                {
                    let (a, b) = (self.fresh(), self.fresh());
                    let part = if first { a.clone() } else { b.clone() };
                    let ty = Ty::Fun(vec![Ty::Tuple(vec![a, b])], Box::new(part));
                    self.node_types.insert((*span, TypedSite::PairPart), ty.clone());
                    ty
                } else {
                    self.error(*span, format!("unbound variable `{name}`"));
                    self.fresh_quiet()
                }
            }
            Expr::List { items, .. } => {
                let elem = self.fresh();
                for item in items {
                    let it = self.infer_expr(env, item);
                    self.unify(&elem, &it, item.span());
                }
                Ty::List(Box::new(elem))
            }
            // A bad tail is reported at the tail's span rather than at the whole `::`.
            Expr::Cons { head, tail, .. } => {
                let list = Ty::List(Box::new(self.infer_expr(env, head)));
                let tt = self.infer_expr(env, tail);
                self.unify(&list, &tt, tail.span());
                list
            }
            Expr::Tuple { items, .. } => {
                let parts = items
                    .iter()
                    .map(|item| {
                        let it = self.infer_expr(env, item);
                        self.require_value(&it, item.span());
                        it
                    })
                    .collect();
                Ty::Tuple(parts)
            }
            Expr::Project { recv, index, span, .. } => {
                let before = self.reported();
                let rt = self.infer_expr(env, recv);
                // The parse error already said what is wrong; `.k` on it adds nothing. Nor does
                // "not known yet" on a receiver whose own error left its type unknown (`nope.0`).
                if matches!(recv.as_ref(), Expr::Error { .. })
                    || (self.reported() > before && matches!(self.resolve(&rt), Ty::Var(_)))
                {
                    return if self.is_quiet(&rt) { self.fresh_quiet() } else { self.fresh() };
                }
                self.settle_projections();
                let rt = self.resolve(&rt);
                if self.is_quiet(&rt) {
                    return self.fresh_quiet();
                }
                if let Ty::Var(v) = rt
                    && !self.is_rigid(v)
                    && !self.int_vars.contains(&v)
                {
                    if self.can_defer_projection(env, v) {
                        let result = self.fresh();
                        if let Some(scope) = self.projections.last_mut() {
                            scope.pending.push(ProjectionSite {
                                recv: rt,
                                result: result.clone(),
                                index: *index,
                                span: *span,
                                body: scope.body,
                            });
                            return result;
                        }
                    }
                    self.note_active_projection_sources(v);
                }
                self.project_type(rt, *index, *span).unwrap_or_else(|| self.fresh())
            }
            // A field is read from a receiver whose type is known by here (`field_type`).
            Expr::Field { recv, name, name_span, span } => {
                let before = self.reported();
                let rt = self.infer_expr(env, recv);
                if matches!(recv.as_ref(), Expr::Error { .. })
                    || (self.reported() > before && matches!(self.resolve(&rt), Ty::Var(_)))
                {
                    return if self.is_quiet(&rt) { self.fresh_quiet() } else { self.fresh() };
                }
                self.field_type(&rt, name, *name_span, *span).unwrap_or_else(|| self.fresh())
            }
            Expr::RecordLit { name, name_span, fields, base, span, .. } => {
                // A C initializer whose type its declaration supplies has no written name: report at the whole.
                let at = if name_span.start == name_span.end { *span } else { *name_span };
                self.infer_record_lit(env, name, at, fields, base.as_deref())
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let lt = self.infer_expr(env, lhs);
                let rt = self.infer_expr(env, rhs);
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    // The operands agree with each other, at any comparable type. Whether that type is
                    // comparable is checked once it is ground (`settle_operand_site`).
                    let before = self.reported();
                    self.unify(&lt, &rt, rhs.span());
                    let check = self.reported() == before;
                    self.push_operand_site(OperandSite {
                        span: *span,
                        op: *op,
                        ty: lt,
                        check,
                        compound: false,
                        free: Free::default(),
                    });
                    Ty::Bool
                } else {
                    self.operator_type(*op, (&lt, lhs.span()), (&rt, rhs.span()), *span, false)
                }
            }
            // An `if` whose branches have no value is `Unit`, as a tail-less block is; a position that
            // needs a value says so itself. An open `if` (its chain ends without `else`) is `Unit`, and
            // each of its blocks must be: the `else` links check their own.
            Expr::If { cond, then_blk, else_blk, .. } => {
                let ct = self.infer_expr(env, cond);
                self.expect(&ct, &Ty::Bool, cond.span());
                let tt = self.infer_block(env, then_blk);
                let et = else_blk.as_ref().map(|b| self.infer_block(env, b));
                if expr.is_open_if() {
                    if let Some(tail) = then_blk.tail.as_deref()
                        && !crate::exits::block_always_exits(then_blk, &self.decls.sums)
                    {
                        self.require_unit_tail(&tt, tail.span());
                    }
                    return Ty::Unit;
                }
                if let (Some(et), Some(else_blk)) = (et, else_blk) {
                    self.unify(&tt, &et, else_blk.span);
                }
                tt
            }
            Expr::Block { block, .. } => self.infer_block(env, block),
            Expr::Match { scrutinee, form: MatchForm::Question(at), .. } => self.infer_question(env, scrutinee, *at),
            // An `if let` chain that ends without `else` is `Unit`, as an open `if` is.
            Expr::Match { scrutinee, arms, .. } if expr.is_open_if() => {
                self.infer_match(env, scrutinee, arms, true);
                Ty::Unit
            }
            Expr::Match { scrutinee, arms, .. } => self.infer_match(env, scrutinee, arms, false),
            Expr::Lambda { params, body, span } => {
                // Each parameter's type is set before the body is checked, so `|p: (Nat, Nat)| p.0`
                // knows `p` is a tuple when it projects. So is what the callee expects of a closure
                // argument (`infer_args`), where that cannot fail: an annotation that disagrees is
                // reported by the call, as it was before.
                let expected = self.expected_params.take();
                let param_tys: Vec<Ty> = params.iter().map(|p| self.annotated(&env.types, p.ty.as_ref())).collect();
                for (pt, ep) in param_tys.iter().zip(expected.iter().flatten()) {
                    self.constrain_closure_argument(pt, ep, *span);
                }
                let mut env2 = clone_env(env);
                self.refuse_repeated_parameters(params);
                for (p, pt) in params.iter().zip(&param_tys) {
                    if p.pattern.is_none() {
                        self.note_binding(&p.name, pt, p.span);
                    }
                    self.bind_param(&mut env2, p, pt);
                }
                // The result is made before the body, so a `return` in it has a type to give its value.
                let result = self.fresh();
                let was_dead = std::mem::take(&mut self.dead);
                let loops = std::mem::take(&mut self.loops);
                self.returns.push(Returns::new(result.clone(), param_tys.clone()));
                let outer_body = self.enter_body();
                let body_ty = self.infer_expr(&env2, body);
                self.body = outer_body;
                self.loops = loops;
                self.dead = was_dead;
                self.finish_return(&body_ty, body.span(), false);
                Ty::Fun(param_tys, Box::new(result))
            }
            Expr::Qualified { ty, ty_span, variant, variant_span, .. } => match self.constructor(ty, variant) {
                Ok(scheme) => self.instantiate_library(&scheme),
                Err(true) => {
                    self.no_such_type(ty, *ty_span);
                    self.fresh_quiet()
                }
                Err(false) => {
                    self.error(*variant_span, format!("`{ty}` has no variant `{variant}`"));
                    self.fresh_quiet()
                }
            },
            // A variant with no fields is a value already, not a function to call.
            Expr::Call { callee, args, span }
                if let Expr::Qualified { ty, variant, .. } = &**callee
                    && let Ok(scheme) = self.constructor(ty, variant)
                    && !matches!(scheme.ty, Ty::Fun(..)) =>
            {
                for a in args {
                    self.infer_expr(env, a);
                }
                self.error(*span, format!("variant `{variant}` has no fields and cannot be called"));
                self.instantiate_library(&scheme)
            }
            Expr::Call { callee, args, span } => {
                let ft = self.infer_expr(env, callee);
                if self.is_quiet(&ft) {
                    return self.infer_quiet_method(env, args);
                }
                let arg_tys = self.infer_args(env, &ft, Vec::new(), args, *span);
                let ret = self.fresh();
                let call = Ty::Fun(arg_tys, Box::new(ret.clone()));
                self.unify_call(env, (&ft, &call), Some(callee), args, *span);
                ret
            }
            Expr::Method { recv, name, args, span, .. } => {
                let recv_ty = self.infer_expr(env, recv);
                self.infer_method(env, recv, recv_ty, name, args, *span)
            }
            // A fresh variable unifies with anything, so an unparsed expression adds no type error
            // of its own on top of the parse error already reported. This is the same answer this
            // function already gives an unbound variable and an over-deep expression. A fault produces
            // no value, so it too takes whatever type its position asks for, as `continue` does.
            Expr::Error { .. } | Expr::Fail { .. } | Expr::Continue { .. } => self.fresh(),
            Expr::Not { operand, .. } => {
                let t = self.infer_expr(env, operand);
                self.expect(&t, &Ty::Bool, operand.span());
                Ty::Bool
            }
            Expr::Neg { operand, span } => {
                if let Expr::Nat { value, span: lit_span } = operand.as_ref() {
                    if *value > 1u64 << 63 {
                        let ty_text = self.type_text(&Ty::Int);
                        self.error(*span, format!("integer literal `-{value}` is out of range for `{ty_text}`"));
                    }
                    self.node_types.insert((*lit_span, TypedSite::Literal), Ty::Int);
                    return Ty::Int;
                }
                let t = self.infer_expr(env, operand);
                self.expect(&t, &Ty::Int, operand.span());
                Ty::Int
            }
            // As a `let`'s annotation: the operand is inferred unaided, then meets the written type.
            Expr::Annotated { operand, ty, .. } => {
                let vt = self.infer_expr(env, operand);
                self.require_value(&vt, operand.span());
                self.meet_annotation(env, &vt, ty, operand)
            }
            Expr::Cast { target, operand, span } => {
                let t = self.infer_expr(env, operand);
                let resolved = self.resolve(&t);
                let dst = match target {
                    crate::ast::CastTarget::Int => Ty::Int,
                    crate::ast::CastTarget::Nat => Ty::Nat,
                };
                match resolved {
                    Ty::Int | Ty::Nat => {
                        self.node_types.insert((*span, TypedSite::Cast), resolved);
                    }
                    Ty::Var(v) if !self.is_rigid(v) && self.int_vars.contains(&v) => {
                        self.bind(v, dst.clone());
                        self.node_types.insert((*span, TypedSite::Cast), dst.clone());
                    }
                    Ty::Var(v) if !self.is_rigid(v) => {
                        self.int_vars.insert(v);
                        self.cast_pending.push(CastSite {
                            span: *span,
                            operand_span: operand.span(),
                            ty: resolved,
                            dst: dst.clone(),
                            free: Free::default(),
                        });
                    }
                    other => {
                        self.error(
                            operand.span(),
                            format!(
                                "cannot cast value of type `{}` to `{}`",
                                self.type_text(&other),
                                self.type_text(&dst),
                            ),
                        );
                    }
                }
                dst
            }
            // `return`'s value goes to its fn or closure; outside one, `exits::check` has reported it.
            Expr::Return { value, span } => {
                let (vt, at) = match value {
                    Some(v) => (self.infer_expr(env, v), v.span()),
                    None => (Ty::Unit, *span),
                };
                if !self.dead
                    && !self.refuse_question_giving(&vt, at)
                    && let Some((ret, site)) = self.returns.last().map(|r| (r.ty.clone(), r.site))
                {
                    let site = match site {
                        ReturnSite::None if matches!(self.resolve(&ret), Ty::Var(v) if !self.is_rigid(v)) => {
                            ReturnSite::Single(at)
                        }
                        _ => ReturnSite::Ambiguous,
                    };
                    if let Some(last) = self.returns.last_mut() {
                        last.site = site;
                    }
                    self.unify(&ret, &vt, at);
                }
                self.fresh()
            }
            // A `break` gives its value, or `Unit` for a bare one, to the `loop` it leaves, which its label may
            // name; `exits::check` has reported one with a value that would leave a `while` or `for`, and a
            // label that names no loop, which gives its value to none. Like every exit, it
            // produces no value where it stands, so it fits any context. Dead code is checked with no loop
            // around it, so a `break` there finds the `loop` it leaves only when that is dead too.
            Expr::Break { label, value, span } => {
                let (vt, at) = match value {
                    Some(v) => {
                        let vt = self.infer_expr(env, v);
                        self.require_value(&vt, v.span());
                        (vt, v.span())
                    }
                    None => (Ty::Unit, *span),
                };
                if let Some(crossed) = crossed(label.as_ref())
                    && let Some(LoopTarget::Value(result)) = self.loops.iter().rev().nth(crossed as usize)
                {
                    let result = result.clone();
                    self.unify(&result, &vt, at);
                }
                self.fresh()
            }
            // The body's own value is discarded, as a `while`'s is. A `loop` no `break` leaves never
            // ends normally, so its result stays a fresh variable and fits any context.
            Expr::Loop { body, .. } => {
                let result = self.fresh();
                self.loops.push(LoopTarget::Value(result.clone()));
                self.infer_block(env, body);
                self.loops.pop();
                result
            }
            // The list of `Int`s or `Nat`s between two matching bounds, whichever end is left out.
            Expr::Range { start, end, span, .. } => {
                let st = self.infer_expr(env, start);
                let et = self.infer_expr(env, end);
                let bound = self.infer_range_bound(&st, start.span(), &et, end.span(), *span);
                Ty::List(Box::new(bound))
            }
        }
    }

    /// The type of `recv.name(args)`, which is `name(recv, args)` (UFCS). A user or builtin `name` in scope wins; only
    /// on a miss is the library asked, so a `fn len` the user wrote is the `len` a method call reaches.
    #[inline(never)]
    fn infer_method(&mut self, env: &TyEnv, recv: &Expr, recv_ty: Ty, name: &str, args: &'a [Expr], span: Span) -> Ty {
        let bound = env.lookup(name).map(|b| &b.scheme);
        if self.refuse_uncallable(bound.map(|scheme| &scheme.ty), recv, &recv_ty, name, span) {
            return self.infer_quiet_method(env, args);
        }
        let fun_ty = if let Some(scheme) = bound {
            self.instantiate(scheme)
        } else {
            if let Some(ret) = self.defer_numeric_method(&recv_ty, name, args, env, span) {
                return ret;
            }
            if self.is_quiet(&recv_ty) && library::of(self.language, self.curried).methods(name).nth(1).is_some() {
                let given = self.infer_quiet_args(env, args);
                // `a.max(b)` is right only for two of one type, so `b` is as unknown as `a`, or `a` is the `Int` or
                // `Nat` that `b` is. A `b` that is a number still open, as a literal is, is not tied to an `a` not yet
                // known to be a number: `a` would be an `Int` once its `fn` is checked, and a caller's `Nat` a second
                // mistake. The result has the type of `a` all the same, so a `Nat` wanted of it settles `a`.
                if let ("min" | "max", [b]) = (name, given.as_slice()) {
                    let (recv, b) = (self.resolve(&recv_ty), self.resolve(b));
                    let number = |ty: &Ty| matches!(ty, Ty::Var(v) if self.int_vars.contains(v));
                    if number(&b) && !number(&recv) {
                        return recv;
                    }
                    if matches!(b, Ty::Int | Ty::Nat) || matches!(b, Ty::Var(v) if !self.is_rigid(v)) {
                        self.unify(&recv, &b, span);
                        return b;
                    }
                }
                return self.fresh_quiet();
            }
            if let Some(ret) = self.defer_comparing_method(&recv_ty, name, args, env, span) {
                return ret;
            }
            let Some(f) = self.library_method(&recv_ty, name, span) else {
                return self.infer_quiet_method(env, args);
            };
            self.node_types.insert((span, TypedSite::Receiver), recv_ty.clone());
            let ty = self.instantiate_library(&f.scheme);
            if self.call_params(&ty, args.len() + 1).is_some() && self.refuse_receiver(f, &ty, &recv_ty, span) {
                return self.infer_quiet_method(env, args);
            }
            ty
        };
        if let Ty::Fun(params, _) = Self::trial_head(&fun_ty, TypeVars::Inferred(&self.subst))
            && params.len() != args.len() + 1
        {
            return self.refuse_count(env, params.len(), args, span);
        }
        let arg_tys = self.infer_args(env, &fun_ty, vec![recv_ty], args, span);
        let ret = self.fresh();
        let call = Ty::Fun(arg_tys, Box::new(ret.clone()));
        // A parameter that would have to take itself, as `max` does in `x.max(min).min(max)`.
        if matches!(Self::trial_head(&fun_ty, TypeVars::Inferred(&self.subst)), Ty::Var(_))
            && self.unifiable(&fun_ty, &call) == Some(false)
            && library::of(self.language, self.curried).methods(name).next().is_some()
        {
            self.error(span, self.variable_called(name));
            return self.fresh_quiet();
        }
        self.unify_call(env, (&fun_ty, &call), None, std::iter::once(recv).chain(args), span);
        ret
    }

    /// The result of a refused method call, or of a call of, or on, a value that is open only for a refusal: no
    /// signature can be held to it, so only the arguments are checked. As little is known of what a closure among them
    /// is given.
    #[inline(never)]
    fn infer_quiet_method(&mut self, env: &TyEnv, args: &'a [Expr]) -> Ty {
        self.infer_quiet_args(env, args);
        self.fresh_quiet()
    }

    /// The types of the arguments of such a call.
    #[inline(never)]
    fn infer_quiet_args(&mut self, env: &TyEnv, args: &'a [Expr]) -> Vec<Ty> {
        let mut types = Vec::with_capacity(args.len());
        for arg in args {
            if let Expr::Lambda { params, .. } = arg {
                self.expected_params = Some(params.iter().map(|_| self.fresh_quiet()).collect());
            }
            types.push(self.infer_expr(env, arg));
        }
        types
    }

    /// Mark `ty`, if still open after a refused call that would have settled it, as open only for that refusal, so that
    /// a later lookup adds no error on it. A number stays one: a method no number has is a mistake of its own.
    fn leave_quiet(&mut self, ty: &Ty) {
        if let Ty::Var(v) = self.resolve(ty)
            && !self.is_rigid(v)
            && !self.int_vars.contains(&v)
        {
            self.quiet.insert(v);
        }
    }

    /// Defer `to_string` on an `{integer}` receiver and `sum`/`sort` on an open list receiver so
    /// surrounding context or final defaulting chooses `Int` vs `Nat` without eager failure.
    fn defer_numeric_method(
        &mut self,
        recv_ty: &Ty,
        name: &str,
        args: &'a [Expr],
        env: &TyEnv,
        span: Span,
    ) -> Option<Ty> {
        let library = library::of(self.language, self.curried);
        if library.methods(name).count() < 2 {
            return None;
        }
        let resolved = self.resolve(recv_ty);
        let (elem_var, ret) = match (name, &resolved) {
            ("to_string", Ty::Var(v)) if !self.is_rigid(*v) && self.int_vars.contains(v) => (*v, Ty::String),
            ("sum" | "sort", Ty::Var(r)) if !self.is_rigid(*r) && !self.int_vars.contains(r) => {
                let ev = self.fresh_id();
                let elem = Ty::Var(ev);
                self.unify(recv_ty, &Ty::List(Box::new(elem.clone())), span);
                let ret = if name == "sum" { elem } else { Ty::List(Box::new(elem)) };
                (ev, ret)
            }
            ("sum" | "sort", Ty::List(inner)) => {
                let elem = self.resolve(inner);
                let Ty::Var(ev) = elem else { return None };
                if self.is_rigid(ev) {
                    return None;
                }
                let ret = if name == "sum" { elem } else { Ty::List(Box::new(elem)) };
                (ev, ret)
            }
            _ => return None,
        };
        self.node_types.insert((span, TypedSite::Receiver), recv_ty.clone());
        // A refused call does not make the items numbers: a caller's list of others is no second mistake.
        if !args.is_empty() {
            self.leave_quiet(&Ty::Var(elem_var));
            return Some(self.refuse_count(env, 1, args, span));
        }
        // `sort` takes strings too, so items open only for a refusal are not held to be numbers.
        if name != "sort" || !self.quiet.contains(&elem_var) {
            self.leave_open(elem_var, if name == "sort" { OpenTo::Added } else { OpenTo::Number });
            self.int_vars.insert(elem_var);
            self.method_pending.push(MethodSite { span, recv: recv_ty.clone(), elem_var, free: Free::default() });
        }
        Some(ret)
    }

    /// Leave the type of `min` and `max` on a number still open, and of `contains` on a list whose items are,
    /// to what follows. Each takes one argument of the open type, which is read first: `xs.contains('a')`
    /// settles `xs`, and only a type still open after it becomes `{integer}`. Items open only for a refusal
    /// stay open, since `contains` takes more than numbers. `None` for a receiver already known, which the
    /// call's own signature checks.
    fn defer_comparing_method(
        &mut self,
        recv_ty: &Ty,
        name: &str,
        args: &'a [Expr],
        env: &TyEnv,
        span: Span,
    ) -> Option<Ty> {
        let library = library::of(self.language, self.curried);
        if !matches!(name, "min" | "max" | "contains") || library.methods(name).count() < 2 {
            return None;
        }
        let open = |infer: &Self, ty: &Ty| matches!(ty, Ty::Var(v) if !infer.is_rigid(*v));
        let known = self.resolve(recv_ty);
        let operand = match (name, known) {
            ("min" | "max", ty) if open(self, &ty) => ty,
            ("contains", Ty::List(item)) if open(self, &item) => *item,
            ("contains", Ty::Var(r)) if !self.is_rigid(r) && !self.int_vars.contains(&r) => {
                let item = self.fresh();
                self.unify(recv_ty, &Ty::List(Box::new(item.clone())), span);
                item
            }
            _ => return None,
        };
        self.node_types.insert((span, TypedSite::Receiver), recv_ty.clone());
        // A refused call does not make the operand a number: a caller's value of another type is no second mistake.
        let [arg] = args else {
            self.leave_quiet(&operand);
            return Some(self.refuse_count(env, 2, args, span));
        };
        let before = self.reported();
        let arg_ty = self.infer_expr(env, arg);
        // An operand still open is not held to a type no version takes, as a caller's right value would then be a
        // second mistake. One that reading the argument settled, as in `a.max(a > 3)`, is known, and the argument
        // disagrees.
        let given = self.resolve(&arg_ty);
        if !open(self, &given)
            && matches!(self.resolve(&operand), Ty::Var(v) if !self.is_rigid(v) && !self.int_vars.contains(&v))
        {
            let takes = if name == "contains" { Ty::List(Box::new(given)) } else { given };
            // An argument with a mistake inside is not told of its type as well.
            let fits = if self.reported() > before {
                library.methods(name).any(|f| f.receiver().is_some_and(|r| r.holds(&takes)))
            } else {
                self.library_method(&takes, name, span).is_some()
            };
            if !fits {
                self.leave_quiet(&operand);
                return Some(self.fresh_quiet());
            }
        }
        self.unify(&operand, &arg_ty, span);
        if self.reported() > before {
            self.leave_quiet(&operand);
            return Some(self.fresh_quiet());
        }
        let operand = self.resolve(&operand);
        if let Ty::Var(v) = operand
            && !self.is_rigid(v)
        {
            if name == "contains" && self.quiet.contains(&v) {
                return Some(Ty::Bool);
            }
            // It takes a `Char` and a `String` as well, which a use written before this one can still make it.
            self.leave_open(v, if name == "contains" { OpenTo::Ordered } else { OpenTo::Number });
            self.int_vars.insert(v);
        } else if self.library_method(recv_ty, name, span).is_none() {
            // Reading the argument settled the receiver.
            return Some(self.fresh_quiet());
        }
        Some(if name == "contains" { Ty::Bool } else { operand })
    }

    fn infer_range_bound(&mut self, st: &Ty, s_span: Span, et: &Ty, e_span: Span, site: Span) -> Ty {
        let (s, e) = (self.resolve(st), self.resolve(et));
        let picked = if s == Ty::Int || e == Ty::Int {
            Some(Ty::Int)
        } else if s == Ty::Nat || e == Ty::Nat {
            Some(Ty::Nat)
        } else {
            None
        };
        let bound = if let Some(ty) = picked {
            self.expect(&s, &ty, s_span);
            self.expect(&e, &ty, e_span);
            ty
        } else {
            let open = |ty: &Ty| matches!(ty, Ty::Var(v) if !self.is_rigid(*v));
            if open(&s) && open(&e) {
                self.unify(&s, &e, e_span);
                let u = self.resolve(&s);
                if let Ty::Var(v) = &u
                    && !self.is_rigid(*v)
                {
                    self.leave_open(*v, OpenTo::Number);
                    self.int_vars.insert(*v);
                }
                u
            } else {
                self.expect(&s, &Ty::Int, s_span);
                self.expect(&e, &Ty::Int, e_span);
                Ty::Int
            }
        };
        self.push_range_site(RangeSite { span: site, ty: bound.clone(), free: Free::default() });
        bound
    }

    fn finish_return(&mut self, body: &Ty, at: Span, written: bool) {
        if self.refuse_question_giving(body, at) {
            self.returns.pop();
        } else if let Some(Returns { ty: result, site, .. }) = self.returns.pop() {
            // Written result types remain the authority. Otherwise a lone return that fixed the
            // result can be shown against the fall-through type.
            if let (false, ReturnSite::Single(value)) = (written, site) {
                self.unify(body, &result, value);
            } else {
                self.unify(&result, body, at);
            }
        }
    }

    /// The type of `operand?`, its `?` at `at`: the value inside the `Option` that `operand` is. The arms the
    /// parser made for it are not checked: they would report their own patterns and `return`, which nobody
    /// wrote, where this names the `?`.
    #[inline(never)]
    fn infer_question(&mut self, env: &TyEnv, operand: &'a Expr, at: Span) -> Ty {
        let before = self.reported();
        let ty = self.infer_expr(env, operand);
        self.record_value(operand.span(), &ty);
        let found = self.resolve(&ty);
        // As for a field read, an operand's own error leaves nothing to add.
        if matches!(operand, Expr::Error { .. }) || (self.reported() > before && matches!(found, Ty::Var(_))) {
            return if self.is_quiet(&found) { self.fresh_quiet() } else { self.fresh() };
        }
        if self.decls.mismatched.contains(OPTION) {
            let message =
                format!("`?` uses the library's `{OPTION}`, and this program declares a different `{OPTION}`");
            self.error(at, message);
            return self.fresh_quiet();
        }
        if !self.may_be_option(&found) {
            let found = self.known_type_text(&found);
            self.error(operand.span(), format!("`?` takes an `{OPTION}`, found `{found}`"));
            return self.fresh_quiet();
        }
        let value = self.fresh();
        self.unify(&Ty::Named(OPTION.to_string(), vec![value.clone()]), &ty, operand.span());
        self.leave_with_none(at);
        value
    }

    /// The `None` a `?` at `at` leaves its body with: the body's result, when still open, becomes an
    /// `Option`, and one known to be something else is refused. Outside a body, `exits::check` has reported
    /// the `?`.
    fn leave_with_none(&mut self, at: Span) {
        if self.dead {
            return;
        }
        let Some(body) = self.returns.last().filter(|r| !r.unknown) else { return };
        let result = self.resolve(&body.ty);
        if !self.may_be_option(&result) {
            self.refuse_question(at, &result);
        } else if let Ty::Var(open) = result {
            let some = self.fresh_id();
            self.unify(&result, &Ty::Named(OPTION.to_string(), vec![Ty::Var(some)]), at);
            if let Some(body) = self.returns.last_mut() {
                body.question = Some(at);
                body.opened = Some((open, some));
            }
        }
    }

    /// Whether `given`, a value the current body gives at `at`, disagrees with the result over a `?`, so is not to be
    /// unified with it: a `?` made the result an `Option` that `given` is not, and is refused here, or one is
    /// refused already for a result that is no `Option`, which says why an `Option` is no result either.
    fn refuse_question_giving(&mut self, given: &Ty, at: Span) -> bool {
        let Some((question, refused)) = self.returns.last().map(|r| (r.question, r.refused)) else { return false };
        if question.is_none() && !refused {
            return false;
        }
        let given = self.resolve(given);
        if refused && matches!(&given, Ty::Named(name, _) if name == OPTION) {
            return true;
        }
        let Some(question) = question.filter(|_| !self.may_be_option(&given)) else { return false };
        self.refuse_question(question, &given);
        if let Some(body) = self.returns.last_mut() {
            body.site = ReturnSite::Single(at);
        }
        true
    }

    /// Report a `?` in a body that gives `result`, once per body.
    ///
    /// Whether the `?` or the result is the mistake is not known, so a caller may use the call as either: where no
    /// result is written, callers get an open type. The rest of the body is held to `result`, and so is a parameter that
    /// the body also returns: a caller's argument would otherwise be held to nothing.
    fn refuse_question(&mut self, at: Span, result: &Ty) {
        let own = self.fresh_quiet();
        let Some(body) = self.returns.last_mut().filter(|r| !r.refused) else { return };
        body.refused = true;
        body.question = None;
        let opened = body.opened.take();
        let inferred = match body.ty {
            Ty::Var(v) if !self.rigid.contains_key(&v) => Some(v),
            _ => None,
        };
        let gives = self.known_type_text(result);
        let message = format!("`?` needs a function or closure that gives an `{OPTION}`, and this one gives `{gives}`");
        self.error(at, message);
        let Some(inferred) = inferred else { return };
        let mut result = result.clone();
        // The number the body gives stays one for the body.
        if self.int_vars.remove(&inferred) && matches!(result, Ty::Var(v) if v == inferred) {
            let number = self.fresh_id();
            self.int_vars.insert(number);
            result = Ty::Var(number);
        }
        if let Some(body) = self.returns.last_mut() {
            body.ty = result.clone();
        }
        let held = self.hold_params(inferred, opened.map(|(_, some)| some), &result);
        if let Some((v, _)) = opened {
            self.subst.insert(v, if held.contains(&v) { result } else { own.clone() });
        }
        self.subst.insert(inferred, own);
        self.bound.push(inferred);
        self.rebound = self.bound.len();
    }

    /// Put `result` where the parameters of the current body, or of one around it, hold its result: as `inferred`, the
    /// variable that stood for it, or as the `Option` of `some` that a `?` made of it, unless something has said what is
    /// inside. Gives every variable the parameters reach.
    fn hold_params(&mut self, inferred: u32, some: Option<u32>, result: &Ty) -> HashSet<u32> {
        let some = some.filter(|v| !self.subst.contains_key(v));
        let made = some.map(|v| Ty::Named(OPTION.to_string(), vec![Ty::Var(v)]));
        let mapping = HashMap::from([(inferred, result.clone())]);
        let (mut held, mut next) = (HashSet::new(), Vec::new());
        self.returns.iter().flat_map(|body| &body.params).for_each(|ty| vars_in(ty, &mut next));
        while let Some(v) = next.pop() {
            if held.insert(v)
                && let Some(ty) = self.subst.get_mut(&v)
            {
                *ty = if made.as_ref() == Some(ty) { result.clone() } else { subst_vars(ty, &mapping) };
                vars_in(ty, &mut next);
            }
        }
        held
    }

    fn fresh_quiet(&mut self) -> Ty {
        let v = self.fresh_id();
        self.quiet.insert(v);
        Ty::Var(v)
    }

    fn is_quiet(&self, ty: &Ty) -> bool {
        !self.quiet.is_empty() && matches!(self.resolve(ty), Ty::Var(v) if self.quiet.contains(&v))
    }

    /// Whether `ty`, resolved, is an `Option` or still open to being one.
    fn may_be_option(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Var(v) => !self.is_rigid(*v) && !self.int_vars.contains(v),
            Ty::Named(name, _) => name == OPTION,
            _ => false,
        }
    }

    /// `ty`, resolved, for a message that says what a value is and not what it must agree with: an
    /// `{integer}` is the `Int` it becomes when nothing else decides it, and any other open type is `_`.
    fn known_type_text(&self, ty: &Ty) -> String {
        let mut vars = Vec::new();
        self.free_vars(ty, &mut vars);
        let named = |v| {
            if self.int_vars.contains(&v) {
                Some((v, Ty::Int))
            } else {
                (!self.is_rigid(v)).then(|| (v, Ty::Named("_".to_string(), Vec::new())))
            }
        };
        self.type_text(&subst_vars(ty, &vars.into_iter().filter_map(named).collect()))
    }

    /// Only variables visible to another body can receive a delayed shape. The environment on
    /// entry includes monomorphic parameters, siblings and captures; local lets and fresh
    /// polymorphic instances cannot supply cross-body constraints by themselves.
    fn can_defer_projection(&self, env: &TyEnv, recv: u32) -> bool {
        let Some(scope) = self.projections.last() else { return false };
        if let Some(mark) = scope.early_env_mark
            && self.env_free_among(&env.stack[..mark], &[recv]).contains(&recv)
        {
            return true;
        }
        let mut results = Vec::new();
        for site in &scope.pending {
            self.free_vars(&site.result, &mut results);
        }
        results.contains(&recv)
    }

    fn note_active_projection_sources(&mut self, recv: u32) {
        for scope in &self.projections {
            self.projection_sources.extend(scope.ordinary_origins.get(&recv).into_iter().flatten());
        }
    }

    fn shared_projection_sources(&self) -> HashSet<Span> {
        // A forwarding function can carry provenance without supplying any shape, or already
        // have distinct instances. In either case it should keep generalizing on replay.
        let mut shared: HashSet<_> = self.projection_sources.intersection(&self.tuple_sources).copied().collect();
        let mut trials = HashMap::new();
        for (&prototype, instances) in &self.ordinary_instances {
            if !shared.contains(&instances.group) {
                continue;
            }
            let trial = trials.entry(instances.group).or_insert_with(|| {
                let mut trial = Self::new(self.language, self.curried, HashSet::new());
                trial.decls = Rc::clone(&self.decls);
                trial.rigid.clone_from(&self.rigid);
                trial
            });
            for &instance in &instances.vars {
                trial.unify(&Ty::Var(prototype), &self.resolve(&Ty::Var(instance)), instances.group);
                if !trial.diags.is_empty() || trial.expansion_limit.get().is_some() {
                    shared.remove(&instances.group);
                    break;
                }
            }
        }
        shared
    }

    fn settle_projections(&mut self) {
        // One projection can reveal the tuple type needed by another one.
        loop {
            let mut ready = Vec::new();
            for i in 0..self.projections.len() {
                let pending = std::mem::take(&mut self.projections[i].pending);
                for site in pending {
                    let recv = self.resolve(&site.recv);
                    if matches!(recv, Ty::Var(v) if !self.is_rigid(v)) {
                        self.projections[i].pending.push(site);
                    } else {
                        let same_body = site.body.is_some() && site.body == self.projections[i].body;
                        ready.push((recv, site, same_body));
                    }
                }
            }
            if ready.is_empty() {
                break;
            }
            for (recv, site, same_body) in ready {
                // Within one body the receiver still has to be known at the projection site.
                if same_body {
                    self.unknown_projection(site.index, site.span);
                } else if let Some(part) = self.project_type(recv, site.index, site.span) {
                    self.unify(&site.result, &part, site.span);
                }
            }
        }
    }

    fn project_type(&mut self, recv: Ty, index: u64, span: Span) -> Option<Ty> {
        match recv {
            Ty::Tuple(ps) => {
                if let Some(part) = usize::try_from(index).ok().and_then(|k| ps.get(k)) {
                    return Some(part.clone());
                }
                let ty = Ty::Tuple(ps);
                self.error(span, format!("`.{index}` is out of range: `{}` has no part {index}", self.type_text(&ty)));
            }
            Ty::Var(v) if !self.is_rigid(v) && !self.int_vars.contains(&v) => self.unknown_projection(index, span),
            other => self.error(span, format!("`.{index}` needs a tuple, found `{}`", self.type_text(&other))),
        }
        None
    }

    fn unknown_projection(&mut self, index: u64, span: Span) {
        self.error(
            span,
            format!(
                "`.{index}` needs a tuple, but this value's type is not known yet here; \
                 a type annotation where it is bound gives it one, as in `|p: (Nat, Nat)| p.{index}`, \
                 and `let (a, b) = ...` destructures one without needing it"
            ),
        );
    }

    /// Unify but phrase the failure as "expected `expected`" (used for operator operands). A rigid
    /// variable is a concrete type here, so `x + 1` with `x: T` expects `Int` and finds `T`.
    fn expect(&mut self, actual: &Ty, expected: &Ty, span: Span) {
        let a = self.resolve(actual);
        if matches!(a, Ty::Var(v) if !self.is_rigid(v)) {
            self.unify(expected, &a, span);
        } else if a != *expected {
            let (expected, found) = self.type_pair(expected, &a);
            let message = format!("expected `{expected}`, found `{found}`");
            self.error(span, message);
        }
    }

    fn report_value_tails(&mut self) {
        let mut tails = std::mem::take(&mut self.value_tails);
        tails.sort_unstable_by_key(|span| span.start);
        for span in tails {
            self.error(span, "an `if` without `else` has no value");
        }
    }

    /// Wait for inference so an open `if` reports a value at its tail rather than changing its type.
    fn require_unit_tail(&mut self, ty: &Ty, span: Span) {
        match self.resolve(ty) {
            Ty::Unit => {}
            Ty::Var(v) if !self.is_rigid(v) && !self.int_vars.contains(&v) => {
                self.unit_tails.entry(v).or_default().push(span);
            }
            _ => self.error(span, "an `if` without `else` has no value"),
        }
    }

    /// `open` for an `if let` whose chain ends without `else`: its block must be `Unit`, as an open `if`'s
    /// is, and the arms' types are not unified, since what follows the chain checks its own.
    fn infer_match(&mut self, env: &TyEnv, scrutinee: &'a Expr, arms: &'a [MatchArm], open: bool) -> Ty {
        let st = self.infer_expr(env, scrutinee);
        self.record_value(scrutinee.span(), &st);
        self.require_value(&st, scrutinee.span());
        // A C `switch` is over an `int` or `nat` (including `char` and `enum`).
        if self.language == Language::C {
            let resolved = self.resolve(&st);
            match resolved {
                Ty::Int | Ty::Nat => {}
                Ty::Var(v) if !self.is_rigid(v) => {
                    self.int_vars.insert(v);
                }
                _ => self.expect(&st, &Ty::Int, scrutinee.span()),
            }
        }
        let before = self.reported();
        let coverage = pattern::check_arms(arms, &self.decls.sums);
        let report = coverage.as_ref().ok();
        let scrutinee_slot = report.filter(|report| !report.unreachable.is_empty()).map(|_| {
            let index = self.dead_scrutinees.len();
            self.dead_scrutinees.push(st.clone());
            index
        });
        // Only live patterns constrain the scrutinee. Check all of them before any live body so
        // their combined constraints are available to guards and bodies alike.
        let live: Vec<_> = arms
            .iter()
            .enumerate()
            .filter_map(|(i, arm)| {
                if let Some(index) = scrutinee_slot
                    && report.is_some_and(|report| !report.is_reachable(i))
                {
                    let refs = crate::desugar::discarded_arm_refs(arm);
                    self.queue_dead_code(env, refs, DeadSite::Arm(arm, index));
                    return None;
                }
                let mut names = Vec::new();
                let sites = self.spelling.len();
                self.infer_pattern(&arm.pattern, &st, &mut names);
                // A binding whose type inference leaves open may still sit where a later arm, live or
                // not, names a variant: that arm says which `enum` the binding was meant to match.
                for site in &mut self.spelling[sites..] {
                    site.hint = later_variant(&arms[i + 1..], &arm.pattern, site.span, &self.decls.sums);
                }
                Some((arm, names))
            })
            .collect();
        let mut result = None;
        for (arm, names) in live {
            let mut inner = clone_env(env);
            let bt = self.infer_arm(&mut inner, arm, names);
            if open {
                if let Expr::Block { block, .. } = &arm.body
                    && let Some(tail) = block.tail.as_deref()
                    && !crate::exits::block_always_exits(block, &self.decls.sums)
                {
                    self.require_unit_tail(&bt, tail.span());
                }
            } else if let Some(rt) = &result {
                self.unify(rt, &bt, arm.body.span());
            } else {
                result = Some(bt);
            }
        }
        if self.reported() == before {
            match coverage {
                Ok(pattern::Report { missing: Some(witness), .. }) => {
                    let witness = self.language.pattern_text(&witness);
                    self.error(scrutinee.span(), format!("non-exhaustive match: `{witness}` is not covered"));
                }
                Err(limit @ pattern::Limit::TooLarge(i)) => {
                    let at = arms.get(i).map_or(scrutinee.span(), |arm| arm.pattern.span);
                    self.error(at, limit.message());
                }
                Err(limit @ pattern::Limit::TooComplex) => self.error(scrutinee.span(), limit.message()),
                _ => {}
            }
        }
        result.unwrap_or_else(|| self.fresh())
    }

    fn infer_arm(&mut self, env: &mut TyEnv, arm: &'a MatchArm, names: Vec<(String, Ty, Span)>) -> Ty {
        for (name, ty, _) in names {
            env.insert(name, Scheme::mono(ty), false);
        }
        if let Some(guard) = &arm.guard {
            let gt = self.infer_expr(env, guard);
            self.expect(&gt, &Ty::Bool, guard.span());
        }
        self.infer_expr(env, &arm.body)
    }

    /// Type `p` against `expected`, adding the names it binds to `names` with their types and spans.
    ///
    /// Recursion is per nested pattern, which the parser counts against `MAX_PARSE_DEPTH`; a list's
    /// items are iterated. Each alternative of `p | q` binds on its own, and must bind the same names
    /// as the first, at the same types.
    fn infer_pattern(&mut self, p: &Pattern, expected: &Ty, names: &mut Vec<(String, Ty, Span)>) {
        match &p.kind {
            PatternKind::Wildcard => {}
            PatternKind::Binding(name) => {
                self.bind_whole(name, expected, p.span, names);
            }
            // The pattern and the name both see the whole value.
            PatternKind::As { pattern, name, name_span } => {
                let first = Pattern::name_comes_first(*name_span, pattern);
                if first {
                    self.bind_whole(name, expected, *name_span, names);
                }
                self.infer_pattern(pattern, expected, names);
                if !first {
                    self.bind_whole(name, expected, *name_span, names);
                }
            }
            PatternKind::Variant { fields, .. } => {
                let written = fields.as_deref().unwrap_or_default();
                let field_tys = self.variant_field_types(p, expected);
                // A field the path gives no type still binds its names, so a body reads them unrefused.
                for (i, field) in written.iter().enumerate() {
                    let ty = field_tys.get(i).cloned().unwrap_or_else(|| self.fresh());
                    self.infer_pattern(field, &ty, names);
                }
            }
            PatternKind::Record { .. } => self.infer_record_pattern(p, expected, names),
            PatternKind::Nat(value) => self.infer_nat_pattern(*value, p.span, expected),
            PatternKind::Int(_) | PatternKind::IntConst { .. } => self.unify(expected, &Ty::Int, p.span),
            PatternKind::Bool(_) => self.unify(expected, &Ty::Bool, p.span),
            PatternKind::Char(_) => self.unify(expected, &Ty::Char, p.span),
            PatternKind::Str(_) => self.unify(expected, &Ty::String, p.span),
            PatternKind::Range { start, end, .. } => self.infer_range_pattern(*start, *end, expected),
            PatternKind::Tuple(parts) => {
                let tys: Vec<Ty> = parts.iter().map(|_| self.fresh()).collect();
                self.unify(expected, &Ty::Tuple(tys.clone()), p.span);
                for (part, ty) in parts.iter().zip(&tys) {
                    self.infer_pattern(part, ty, names);
                }
            }
            PatternKind::List { items, tail } => {
                let elem = self.fresh();
                let list = Ty::List(Box::new(elem.clone()));
                self.unify(expected, &list, p.span);
                for item in items {
                    self.infer_pattern(item, &elem, names);
                }
                if let Some(binding) = tail.as_ref().and_then(|t| t.binding.as_ref()) {
                    self.bind_pattern_name(&binding.name, list, binding.span, names);
                }
            }
            PatternKind::Or(alternatives) => {
                let mut first: Option<Vec<(String, Ty, Span)>> = None;
                for alt in alternatives {
                    let mut local = Vec::new();
                    self.infer_pattern(alt, expected, &mut local);
                    let Some(first) = &first else {
                        first = Some(local);
                        continue;
                    };
                    for (name, ty, span) in &local {
                        match first.iter().find(|(n, ..)| n == name) {
                            Some((_, first_ty, _)) => {
                                let first_ty = first_ty.clone();
                                self.unify(&first_ty, ty, *span);
                            }
                            None => self.error(
                                *span,
                                format!("the name `{name}` is not bound in every alternative of this pattern"),
                            ),
                        }
                    }
                    for (name, ..) in first {
                        if !local.iter().any(|(n, ..)| n == name) {
                            self.error(
                                alt.span,
                                format!("the name `{name}` is not bound in every alternative of this pattern"),
                            );
                        }
                    }
                }
                for (name, ty, span) in first.unwrap_or_default() {
                    self.bind_pattern_name(&name, ty, span, names);
                }
            }
        }
    }

    /// Defers a `Nat` literal pattern outside `infer_pattern` so recursive pattern frames stay small.
    #[inline(never)]
    fn infer_nat_pattern(&mut self, value: u64, span: Span, expected: &Ty) {
        let v = self.fresh_id();
        self.int_vars.insert(v);
        let ty = Ty::Var(v);
        self.literal_pending.push(LiteralSite { span, value, ty: ty.clone() });
        self.unify(expected, &ty, span);
    }

    /// Each end of a range pattern types as that literal's own pattern does, at its own span. Out of
    /// `infer_pattern` as `infer_nat_pattern` is.
    #[inline(never)]
    fn infer_range_pattern(&mut self, start: RangeEnd, end: RangeEnd, expected: &Ty) {
        for end in [start, end] {
            match end.value {
                RangeValue::Nat(value) => self.infer_nat_pattern(value, end.span, expected),
                RangeValue::Int(_) => self.unify(expected, &Ty::Int, end.span),
                RangeValue::Char(_) => self.unify(expected, &Ty::Char, end.span),
            }
        }
    }

    /// The field types of the variant pattern `p` names, its value unified with `expected`; none when
    /// the path names nothing. Kept out of `infer_pattern`, whose frame nested patterns stack once per
    /// level, so that frame holds none of this one's locals.
    #[inline(never)]
    fn variant_field_types(&mut self, p: &Pattern, expected: &Ty) -> Vec<Ty> {
        let PatternKind::Variant { ty, ty_span, variant, variant_span, fields } = &p.kind else {
            return Vec::new();
        };
        let written = fields.as_ref().map_or(0, Vec::len);
        match self.constructor(ty, variant) {
            Ok(scheme) => {
                let (field_tys, result) = match self.instantiate_library(&scheme) {
                    Ty::Fun(params, result) => (params, *result),
                    value => (Vec::new(), value),
                };
                self.unify(expected, &result, p.span);
                if written != field_tys.len() {
                    let count = |n: usize| if n == 1 { "1 field".to_string() } else { format!("{n} fields") };
                    let msg = format!(
                        "the variant `{ty}::{variant}` has {}, but the pattern has {}",
                        count(field_tys.len()),
                        written
                    );
                    self.error(p.span, msg);
                }
                field_tys
            }
            Err(true) => {
                self.no_such_type(ty, *ty_span);
                Vec::new()
            }
            Err(false) => {
                self.error(*variant_span, format!("`{ty}` has no variant `{variant}`"));
                Vec::new()
            }
        }
    }

    /// A struct pattern's fields, each checked against its declared type. Kept out of `infer_pattern` so
    /// that a deep chain of other patterns does not pay for this arm's locals in every frame.
    #[inline(never)]
    fn infer_record_pattern(&mut self, p: &Pattern, expected: &Ty, names: &mut Vec<(String, Ty, Span)>) {
        let PatternKind::Record { fields, .. } = &p.kind else { return };
        let field_tys = self.record_field_types(p, expected);
        let (given, repeated): (Vec<_>, Vec<_>) = (fields.iter().zip(field_tys).enumerate())
            .partition(|(i, (field, _))| fields[..*i].iter().all(|f| f.name != field.name));
        // A field the struct gives no type still binds its names, so a body reads them unrefused.
        for (_, (field, ty)) in given {
            let ty = ty.unwrap_or_else(|| self.fresh());
            self.infer_pattern(&field.pattern, &ty, names);
        }
        // A field given twice is reported at its label, and a name it shares with another field is that same
        // mistake. It comes after every other field, or the name would be reported at one written later.
        for (_, (field, _)) in repeated {
            let ty = self.fresh();
            let mut again = Vec::new();
            self.infer_pattern(&field.pattern, &ty, &mut again);
            again.retain(|(name, ..)| names.iter().all(|(n, ..)| n != name));
            names.append(&mut again);
        }
    }

    /// The type of each field the struct pattern `p` writes, in its order, its value unified with
    /// `expected`; `None` for a field the struct lacks or the pattern gives twice, and for every field
    /// when the name is no struct. Each field the struct has and the pattern leaves out without `..` is
    /// reported missing. Kept out of `infer_pattern` as `variant_field_types` is.
    #[inline(never)]
    fn record_field_types(&mut self, p: &Pattern, expected: &Ty) -> Vec<Option<Ty>> {
        let PatternKind::Record { name, name_span, fields, rest } = &p.kind else {
            return Vec::new();
        };
        let body = match self.decls.defs.get(name).map(|d| (d.params.len(), &d.kind)) {
            Some((arity, TyDefKind::Record(body))) => {
                let body = body.clone();
                let args: Vec<Ty> = (0..arity).map(|_| self.fresh()).collect();
                self.unify(expected, &Ty::Named(name.clone(), args.clone()), p.span);
                body.into_iter().map(|(name, ty)| (name, subst_params(&ty, &args))).collect::<Vec<_>>()
            }
            Some((_, TyDefKind::Sum(_))) => {
                self.error(*name_span, format!("`{name}` is not a record type"));
                return vec![None; fields.len()];
            }
            None if BUILTIN_TYPES.iter().any(|(n, _)| n == name) => {
                self.error(*name_span, format!("`{name}` is not a record type"));
                return vec![None; fields.len()];
            }
            None => {
                self.no_such_type(name, *name_span);
                return vec![None; fields.len()];
            }
        };
        let mut given: Vec<&str> = Vec::with_capacity(fields.len());
        let mut tys = Vec::with_capacity(fields.len());
        for field in fields {
            if given.contains(&field.name.as_str()) {
                self.error(field.name_span, format!("field `{}` is given twice", field.name));
                tys.push(None);
                continue;
            }
            given.push(&field.name);
            let ty = body.iter().find(|(n, _)| *n == field.name).map(|(_, ty)| ty.clone());
            if ty.is_none() {
                let shown = self.record_name(name);
                self.error(field.name_span, format!("`{shown}` has no field `{}`", field.name));
            }
            tys.push(ty);
        }
        if rest.is_none() {
            for (field, _) in &body {
                if !given.contains(&field.as_str()) {
                    let shown = self.record_name(name);
                    self.error(*name_span, format!("missing field `{field}` in `{shown}`"));
                }
            }
        }
        tys
    }

    /// Type `p`, a pattern that must match every value of `ty` (a `let`'s, a `for`'s or a parameter's),
    /// and answer the names it binds. Once it types cleanly its coverage is checked, a miss reported as
    /// refutable in `what`. A tuple pattern, under any `name @`, takes its shape at `at`, the value's
    /// span, as a tuple a `let` takes apart always has.
    fn infer_irrefutable(&mut self, p: &Pattern, ty: &Ty, at: Span, what: &str) -> Vec<(String, Ty, Span)> {
        self.infer_whole_pattern(p, ty, at, Some(what))
    }

    /// `infer_irrefutable`, or with no `what`, for a `let … else`, the same but for the miss, which the
    /// `else` block takes. A pattern too large to check is refused either way.
    fn infer_whole_pattern(&mut self, p: &Pattern, ty: &Ty, at: Span, what: Option<&str>) -> Vec<(String, Ty, Span)> {
        let before = self.reported();
        let mut names = Vec::new();
        let inner = p.under_ats();
        if let PatternKind::Tuple(parts) = &inner.kind {
            let shape = Ty::Tuple(parts.iter().map(|_| self.fresh()).collect());
            self.unify(&shape, ty, at);
            // Against its own shape, which it cannot miss, so a value of another is reported once.
            self.infer_pattern(p, &shape, &mut names);
        } else {
            self.infer_pattern(p, ty, &mut names);
        }
        if self.reported() == before {
            // A tuple's miss is reported over its parts, inside the parentheses.
            let at = match &inner.kind {
                PatternKind::Tuple(parts) => match (parts.first(), parts.last()) {
                    (Some(first), Some(last)) => first.span.merge(last.span),
                    _ => p.span,
                },
                _ => p.span,
            };
            match pattern::check_pattern(p, &self.decls.sums) {
                Ok(None) => {}
                Ok(Some(witness)) => {
                    if let Some(what) = what {
                        let witness = self.language.pattern_text(&witness);
                        self.error(at, format!("refutable pattern in {what}: `{witness}` is not covered"));
                    }
                }
                Err(limit) => self.error(at, limit.message()),
            }
        }
        names
    }

    /// Refuse, in redextape and rxC, each name that a parameter binds after an earlier parameter of its list did.
    /// One a single pattern binds twice is `bind_pattern_name`'s to refuse. rxML's `fun a a` is a function that
    /// returns one, where the inner name hides the outer. redextape takes `_` any number of times; in rxC it is a
    /// name like any other.
    #[inline(never)]
    fn refuse_repeated_parameters(&mut self, params: &[Param]) {
        if self.language == Language::Ml {
            return;
        }
        let blank = (self.language == Language::Redextape).then_some("_");
        let mut earlier: HashSet<&str> = HashSet::new();
        for p in params {
            let names =
                p.pattern.as_ref().map_or_else(|| vec![(p.name.as_str(), p.span)], |pattern| pattern.bindings());
            let mut own = HashSet::new();
            for (name, span) in names {
                if own.insert(name) && blank != Some(name) && earlier.contains(name) {
                    self.error(span, format!("the name `{name}` is bound more than once in this parameter list"));
                }
            }
            earlier.extend(own);
        }
    }

    /// Bind one `fn` or closure parameter of type `ty` in `env`: a plain name assignable, as a parameter
    /// is, and each name a patterned parameter binds not, as a `let (a, b)`'s are not.
    fn bind_param(&mut self, env: &mut TyEnv, p: &Param, ty: &Ty) {
        let Some(pattern) = &p.pattern else {
            env.insert(p.name.clone(), Scheme::mono(ty.clone()), true);
            return;
        };
        for (name, ty, _) in self.infer_irrefutable(pattern, ty, pattern.span, "parameter") {
            env.insert(name, Scheme::mono(ty), false);
        }
    }

    /// Bind `name`, written at `span`, to the whole value a pattern matches, of type `ty`.
    fn bind_whole(&mut self, name: &str, ty: &Ty, span: Span, names: &mut Vec<(String, Ty, Span)>) {
        self.note_binding(name, ty, span);
        self.bind_pattern_name(name, ty.clone(), span, names);
    }

    /// Remember that `name` binds a value of type `ty` at `span`, for `report_variant_spellings`.
    fn note_binding(&mut self, name: &str, ty: &Ty, span: Span) {
        self.spelling.push(SpellingSite { name: name.to_string(), ty: ty.clone(), span, hint: None });
    }

    /// A bare name that spells a field-less variant of the `enum` it binds binds a new name, which is
    /// rarely what its author meant: `None` on an `Option` matches everything. The type is read once
    /// the run's constraints settle; one still open takes the `enum` a later arm names there, and
    /// one with neither, a payload variant's name and another type's are left alone.
    fn report_variant_spellings(&mut self) {
        for site in std::mem::take(&mut self.spelling) {
            let ty = match self.resolve(&site.ty) {
                Ty::Named(name, _) => Some(name),
                Ty::Var(_) => site.hint,
                _ => None,
            };
            let Some(ty) = ty else { continue };
            let fieldless = self.decls.sums.get(&ty).is_some_and(|sum| sum.variants.contains(&(site.name.clone(), 0)));
            if fieldless {
                let msg = format!(
                    "`{name}` binds a new name here; to match the variant, write `{ty}::{name}`",
                    name = site.name
                );
                self.error(site.span, msg);
            }
        }
    }

    /// Add `name` to a pattern's names, refusing it if the pattern binds it already.
    fn bind_pattern_name(&mut self, name: &str, ty: Ty, span: Span, names: &mut Vec<(String, Ty, Span)>) {
        if names.iter().any(|(n, ..)| n == name) {
            self.error(span, format!("the name `{name}` is bound more than once in this pattern"));
        } else {
            names.push((name.to_string(), ty, span));
        }
    }

    /// Report if a type is `Unit` in a position that needs a real value.
    fn require_value(&mut self, ty: &Ty, span: Span) {
        if self.resolve(ty) == Ty::Unit {
            let message = format!("expected a value, found a statement (`{}`)", self.type_text(&Ty::Unit));
            self.error(span, message);
        }
    }
}

impl BinOp {
    fn is_comparison(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }

    fn is_logical(self) -> bool {
        matches!(self, BinOp::And | BinOp::Or)
    }
}

/// rxML's `fst` and `snd`, which no binding needs to answer: `Some(true)` for the first part of a pair.
#[must_use]
pub fn pair_part(name: &str) -> Option<bool> {
    match name {
        "fst" => Some(true),
        "snd" => Some(false),
        _ => None,
    }
}

/// Can `+` add values of `ty`? `Nat` and `Int` sum and a `String` joins; nothing else adds. Every arm is
/// written out, with no `_`, so a new type has to answer here. A declared type parameter cannot reach
/// a pending `+` but through a later unification, and is not addable either.
fn addable(ty: &Ty) -> bool {
    match ty {
        Ty::Nat | Ty::Int | Ty::String => true,
        Ty::Bool
        | Ty::Char
        | Ty::Unit
        | Ty::Var(_)
        | Ty::List(_)
        | Ty::Tuple(_)
        | Ty::Fun(..)
        | Ty::Named(..)
        | Ty::WithDefs(..) => false,
    }
}

/// Can `<`, `<=`, `>` and `>=` order values of `ty`? `Nat`s, `Int`s and `Char`s by number (a `Char` by its code
/// point), `String`s by their `Char`s in turn, a proper prefix first. Every arm is written out, with no
/// `_`, so a new type has to answer here.
fn orderable(ty: &Ty) -> bool {
    match ty {
        Ty::Nat | Ty::Int | Ty::Char | Ty::String => true,
        Ty::Bool
        | Ty::Unit
        | Ty::Var(_)
        | Ty::List(_)
        | Ty::Tuple(_)
        | Ty::Fun(..)
        | Ty::Named(..)
        | Ty::WithDefs(..) => false,
    }
}

/// Why `==` and `!=` cannot compare values of a type.
#[derive(Debug, PartialEq)]
enum Incomparable {
    /// A function, a `Unit` or a declared type parameter outside every declared type's fields: the operand
    /// type, which the message shows, already holds it in plain sight.
    Bare,
    /// A part of this type inside a declared type's fields, the first breadth first in declaration order.
    Holds(Ty),
    /// The declared types' fields, instantiated at their arguments, ran past `MAX_INSTANTIATION_WORK` or
    /// `MAX_TY_DEPTH`: a generic type whose fields keep growing its arguments has no end to expand.
    Limit,
    /// A C `struct`, which C compares by no operator.
    Struct,
}

/// Can `==` and `!=` compare values of `ty`? `Nat`, `Bool`, `Char`, `String`, and lists, tuples and declared
/// types built of only those, a declared type's fields read at its arguments in every variant. Every arm is
/// written out, with no `_`, so a new type has to answer here.
///
/// A queue, not recursion, since nothing bounds how deep an inferred type nests. A declared type is expanded
/// once per name and arguments (by name alone, `Nest<A>` holding a `Nest<(A, A)>` would pass unexamined), each
/// field charged with `reserve_type` against one `MAX_INSTANTIATION_WORK` per comparison before it is built.
///
/// A declared type parameter, a variable in `rigid`, is not comparable: `T` may be a function type.
/// `settle_operand_sites` binds every flexible variable left in a site, so one is never met here.
fn comparable(ty: &Ty, rigid: &HashMap<u32, String>, defs: &TyDefs, language: Language) -> Result<(), Incomparable> {
    use std::borrow::Cow;
    use std::collections::VecDeque;
    let refuse = |ty: &Ty, inside: bool| -> Result<(), Incomparable> {
        Err(if inside { Incomparable::Holds(ty.clone()) } else { Incomparable::Bare })
    };
    // Each entry is a type to check and whether it was found inside a declared type's fields. The operand
    // type is borrowed; an instantiated field type, and every part of one, is owned.
    let mut work: VecDeque<(Cow<'_, Ty>, bool)> = VecDeque::from([(Cow::Borrowed(ty), false)]);
    let mut expanded: HashSet<Ty> = HashSet::new();
    let mut left = MAX_INSTANTIATION_WORK;
    while let Some((ty, inside)) = work.pop_front() {
        match ty.as_ref() {
            Ty::Var(v) if rigid.contains_key(v) => return refuse(&ty, inside),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Char | Ty::String | Ty::Var(_) => {}
            Ty::Fun(..) | Ty::Unit | Ty::WithDefs(..) => return refuse(&ty, inside),
            Ty::Named(..) if language == Language::C => return Err(Incomparable::Struct),
            Ty::Named(name, args) => {
                // An unknown name or a wrong argument count was refused where the type was written.
                let Some(def) = defs.get(name).filter(|def| def.params.len() == args.len()) else { continue };
                if !expanded.insert(ty.as_ref().clone()) {
                    continue;
                }
                for field in def.field_types() {
                    if reserve_type(field, TypeVars::Params(args), MAX_TY_DEPTH, &mut left).is_err() {
                        return Err(Incomparable::Limit);
                    }
                    work.push_back((Cow::Owned(subst_params(field, args)), true));
                }
            }
            Ty::List(_) | Ty::Tuple(_) => match ty {
                Cow::Borrowed(Ty::List(elem)) => work.push_back((Cow::Borrowed(elem), inside)),
                Cow::Borrowed(Ty::Tuple(parts)) => work.extend(parts.iter().map(|p| (Cow::Borrowed(p), inside))),
                Cow::Owned(Ty::List(elem)) => work.push_back((Cow::Owned(*elem), inside)),
                Cow::Owned(Ty::Tuple(parts)) => work.extend(parts.into_iter().map(|p| (Cow::Owned(p), inside))),
                Cow::Borrowed(_) | Cow::Owned(_) => {}
            },
        }
    }
    Ok(())
}

fn reserve_field_work(ty: &Ty, vars: TypeVars<'_, '_>, left: &mut usize) -> bool {
    let cap = (*left).min(MAX_INSTANTIATION_WORK);
    let mut remaining = cap;
    let fits = reserve_type(ty, vars, MAX_TY_DEPTH, &mut remaining).is_ok();
    *left -= cap - remaining;
    fits
}

/// Take the nodes of `target`, an alias's type, from `left` before a use `depth` levels inside a written type
/// copies it. False when too few are left, or when the copy would nest deeper than the parser lets a type.
fn reserve_alias(target: &Ty, depth: usize, left: &mut usize) -> bool {
    let depth_left = (MAX_PARSE_DEPTH as usize).saturating_sub(depth);
    reserve_type(target, TypeVars::Params(&[]), depth_left, left).is_ok()
}

fn alias_limit(name: &str) -> String {
    format!("the type alias `{name}` exceeds the type expansion limit")
}

/// Whether `expr` is a syntactic value: a literal, a name, a closure, a variant, or a list, tuple, record,
/// field or part built from values, or a block of immutable bindings of values that ends in one. Working one
/// out calls nothing and declares no `let mut`, so it makes no mutable variable.
fn is_syntactic_value(expr: &Expr) -> bool {
    let mut work = vec![expr];
    while let Some(expr) = work.pop() {
        match expr {
            Expr::Nat { .. }
            | Expr::IntConst { .. }
            | Expr::Bool { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Var { .. }
            | Expr::Lambda { .. }
            | Expr::Qualified { .. } => {}
            Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Nat { .. }) => {}
            Expr::List { items, .. } | Expr::Tuple { items, .. } => work.extend(items),
            Expr::Cons { head, tail, .. } => work.extend([head.as_ref(), tail.as_ref()]),
            Expr::Call { callee, args, .. } if matches!(callee.as_ref(), Expr::Qualified { .. }) => work.extend(args),
            Expr::Project { recv, .. } | Expr::Field { recv, .. } => work.push(recv),
            Expr::RecordLit { fields, base, .. } => {
                work.extend(fields.iter().map(|f| &f.value));
                work.extend(base.as_deref());
            }
            Expr::Block { block, .. } => {
                let Some(tail) = block.tail.as_deref() else { return false };
                for stmt in &block.stmts {
                    match stmt {
                        Stmt::Let { mutable: false, value, .. } | Stmt::LetPat { value, .. } => work.push(value),
                        Stmt::Fn { .. } => {}
                        _ => return false,
                    }
                }
                work.push(tail);
            }
            _ => return false,
        }
    }
    true
}

fn clone_env(env: &TyEnv) -> TyEnv {
    TyEnv { stack: env.stack.clone(), types: env.types.clone() }
}

fn visible_captures<T: Clone>(bindings: &[T], mut refs: BTreeSet<&str>, name: impl Fn(&T) -> &str) -> Vec<T> {
    // Match lookup's innermost-first order and allocate only for retained bindings.
    let mut captures = Vec::new();
    for binding in bindings.iter().rev() {
        if refs.is_empty() {
            break;
        }
        if refs.remove(name(binding)) {
            captures.push(binding.clone());
        }
    }
    captures.reverse();
    captures
}

/// The variables written in `ty`, each once.
fn vars_in(ty: &Ty, out: &mut Vec<u32>) {
    match ty {
        Ty::Var(v) => {
            if !out.contains(v) {
                out.push(*v);
            }
        }
        Ty::List(t) => vars_in(t, out),
        Ty::Fun(ps, r) => {
            for p in ps {
                vars_in(p, out);
            }
            vars_in(r, out);
        }
        Ty::Tuple(ps) | Ty::Named(_, ps) => {
            for p in ps {
                vars_in(p, out);
            }
        }
        Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => {}
    }
}

fn subst_vars(ty: &Ty, mapping: &HashMap<u32, Ty>) -> Ty {
    match ty {
        Ty::Var(v) => mapping.get(v).cloned().unwrap_or(Ty::Var(*v)),
        Ty::List(t) => Ty::List(Box::new(subst_vars(t, mapping))),
        Ty::Fun(ps, r) => {
            Ty::Fun(ps.iter().map(|p| subst_vars(p, mapping)).collect(), Box::new(subst_vars(r, mapping)))
        }
        Ty::Tuple(ps) => Ty::Tuple(ps.iter().map(|p| subst_vars(p, mapping)).collect()),
        Ty::Named(name, ps) => Ty::Named(name.clone(), ps.iter().map(|p| subst_vars(p, mapping)).collect()),
        Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..) => ty.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn diags(src: &str) -> Vec<Diagnostic> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        typecheck(&prog.unwrap())
    }

    fn assert_ok(src: &str) {
        let ds = diags(src);
        assert!(ds.is_empty(), "expected well-typed, got: {ds:?}");
    }

    fn assert_err(src: &str, needle: &str) {
        let ds = diags(src);
        assert!(ds.iter().any(|d| d.message.contains(needle)), "expected an error containing {needle:?}, got: {ds:?}");
    }

    #[test]
    fn arithmetic_and_comparison_are_well_typed() {
        assert_ok("1 + 2 * 3");
        assert_ok("if 1 > 0 { 1 } else { 2 }");
    }

    #[test]
    fn adding_a_bool_to_a_number_is_an_error() {
        assert_err("1 + true", "expected `Int`");
    }

    /// The one diagnostic `src` yields, as its message and the source it points at.
    fn only_error(src: &str) -> (String, &str) {
        let ds = diags(src);
        assert_eq!(ds.len(), 1, "expected exactly one error, got: {ds:?}");
        (ds[0].message.clone(), &src[ds[0].span.start..ds[0].span.end])
    }

    #[test]
    fn a_number_left_of_a_logical_operator_is_an_error_at_that_operand() {
        assert_eq!(only_error("1 && true"), ("type mismatch: expected `Bool`, found `{integer}`".to_string(), "1"));
    }

    #[test]
    fn a_number_right_of_a_logical_operator_is_an_error_at_that_operand() {
        assert_eq!(
            only_error("true || 1 + 2"),
            ("type mismatch: expected `Bool`, found `{integer}`".to_string(), "1 + 2")
        );
    }

    #[test]
    fn a_bang_on_a_number_is_an_error_at_the_operand() {
        assert_eq!(only_error("!3"), ("type mismatch: expected `Bool`, found `{integer}`".to_string(), "3"));
    }

    #[test]
    fn the_logical_operators_take_and_answer_bool() {
        assert_ok("true && 1 > 0");
        assert_ok("if !true || false { 1 } else { 2 }");
        assert_ok("let p = |x| x > 0 && !(x == 3); p(2)");
        assert_err("(true && false) + 1", "expected `Int`, found `Bool`");
        assert_err("!true + 1", "expected `Int`, found `Bool`");
    }

    #[test]
    fn dividing_a_number_by_a_bool_is_an_error() {
        assert_err("1 / true", "expected `Int`");
        assert_ok("7 / 2 % 3");
    }

    #[test]
    fn unbound_variable_is_reported() {
        assert_err("nope + 1", "unbound variable `nope`");
    }

    /// A condition that is not a `Bool` names `Bool` as the type expected and its own as the type
    /// found, as an operand of `+` names `Int` and its own.
    #[test]
    fn a_while_condition_that_is_not_a_bool_reports_bool_as_expected() {
        let ms: Vec<String> = diags("while 1 { } 0").into_iter().map(|d| d.message).collect();
        assert_eq!(ms, vec!["type mismatch: expected `Bool`, found `{integer}`".to_string()]);
    }

    #[test]
    fn an_if_condition_that_is_not_a_bool_reports_bool_as_expected() {
        let ms: Vec<String> = diags("if 1 { 2 } else { 3 }").into_iter().map(|d| d.message).collect();
        assert_eq!(ms, vec!["type mismatch: expected `Bool`, found `{integer}`".to_string()]);
    }

    #[test]
    fn if_branches_must_agree() {
        assert_err("if true { 1 } else { false }", "type mismatch");
    }

    #[test]
    fn method_call_types_as_ufcs() {
        // `recv.m(args)` types as `m(recv, args)`.
        assert_ok("fn add(a, b) { a + b } 1.add(2)");
        // A wrong argument type through method syntax is a mismatch.
        assert_err("fn add(a, b) { a + b } 1.add(cons(1, nil))", "type mismatch");
        // An unknown method name is an unbound variable.
        assert_err("1.nope(2)", "unbound variable `nope`");
    }

    #[test]
    fn wrong_argument_count_is_an_arity_error() {
        assert_err("fn id(x) { x } id(1, 2)", "argument(s)");
    }

    #[test]
    fn self_application_fails_the_occurs_check() {
        assert_err("fn f(x) { x(x) } 0", "recursive type");
    }

    #[test]
    fn closure_applies_at_its_argument_type() {
        assert_ok("let add1 = |x| x + 1; add1(41)");
        // add1 wants an Int; handing it a List is a mismatch.
        assert_err("let add1 = |x| x + 1; add1(cons(1, nil))", "type mismatch");
    }

    #[test]
    fn fn_bindings_are_let_polymorphic() {
        // `id` is used at both Bool and Int — only sound if generalized at the `fn` binding.
        assert_ok("fn id(x) { x } if id(true) { id(1) } else { id(2) }");
    }

    /// A call or a block can declare a `let mut` that the closure it gives back keeps, so its `let` is not
    /// generalized: each open type is fixed by the first use, and a second use at another type is refused.
    #[test]
    fn only_a_let_of_a_syntactic_value_is_generalized() {
        let mk = "fn mk() { let mut cell = []; |x| { let old = cell; cell = cons(x, cell); old } }";
        let mismatch = "type mismatch: expected `List<{integer}>`, found `{integer}`";
        assert_err(&format!("{mk} let f = mk(); let a = f([1, 2, 3]); let xs: List<Int> = f(0); xs"), mismatch);
        let block = "let f = { let mut cell = []; |x| { let old = cell; cell = cons(x, cell); old } };";
        assert_err(&format!("{block} let a = f([1]); let xs: List<Int> = f(0); xs"), mismatch);
        let param = "fn mk(cell) { |x| { let old = cell; cell = cons(x, cell); old } } let f = mk([]);";
        assert_err(&format!("{param} let a = f(true); f(1)"), "type mismatch: expected `Bool`, found `{integer}`");
        let pair = "fn mk() { let mut cell = []; (|x| { cell = cons(x, cell); 0 }, || cell) } let (put, get) = mk();";
        assert_err(&format!("{pair} put(true); let xs: List<Int> = get(); xs"), "type mismatch");
        assert_eq!(shown(&format!("{mk} let f = mk(); f(true)")).as_deref(), Ok("List<Bool>"));
        // A closure, an empty list and a tuple or block of them are values, used at any type.
        assert_ok("let id = |x| x; let e = []; (id(1), id(true), cons(1, e), cons(true, e))");
        assert_ok(
            "let (id, e) = (|x| x, []); let p = (id, e); ((p.0)(1), (p.0)(true), cons(id(1), e), cons(true, p.1))",
        );
        assert_ok("let id = { let same = |x| x; same }; (id(1), id(true))");
        assert_ok("let (id, n) = (|x| x, -1); (id(n), id(true))");
        // A `fn` is a function and not what a call gave back, so its body can be anything.
        assert_ok("fn g(xs) { xs.map(|x| x) } (g([1]), g([true]))");
    }

    /// The names of one pattern can be closures over one mutable variable, so they share their open types, in a
    /// `let … else` as in a `let`.
    #[test]
    fn the_names_a_let_binds_to_a_call_share_its_open_types() {
        let mk = "fn mk() { let mut cell = []; Option::Some((|x| { cell = cons(x, cell); 0 }, || cell)) }";
        let bind = "let Option::Some((put, get)) = mk() else { panic(\"no\") };";
        assert_err(&format!("{mk} {bind} put(true); let xs: List<Int> = get(); xs"), "type mismatch");
        assert_eq!(shown(&format!("{mk} {bind} put(true); get()")).as_deref(), Ok("List<Bool>"));
        let twice = "let Option::Some(f) = Option::Some(mk()) else { panic(\"no\") }; f(1); f(true)";
        assert_err(&format!("fn mk() {{ |x| x }} {twice}"), "type mismatch: expected `{integer}`, found `Bool`");
    }

    /// Each form that gives the program one of two values, or works one out, is typed as a call is.
    #[test]
    fn a_let_of_a_form_that_picks_or_works_out_its_value_has_one_type() {
        for value in [
            "if true { |x| x } else { |x| x }",
            "match 1 { 1 => |x| x, _ => |x| x }",
            "loop { break |x| x; }",
            "{ let mut n = 0; |x| { n += 1; x } }",
            "{ let mk = || |x| x; let f = mk(); f }",
            "(mk(), 1).0",
            "Option::Some(|x| x).unwrap_or(|x| x)",
        ] {
            let src = format!("fn mk() {{ |x| x }} let f = {value}; (f(1), f(true))");
            assert_err(&src, "type mismatch: expected `{integer}`, found `Bool`");
        }
    }

    /// A method call runs a `fn` or a library function, so it can give back a closure over a `let mut` however its
    /// receiver and arguments are written. At several types, the first use would store a `Bool` that the second reads
    /// as an `Int`.
    #[test]
    fn a_let_of_a_method_call_has_one_type() {
        let cell = "{ let mut seen = []; |x| { let old = seen; seen = [x]; old } }";
        let none = "else { panic(\"none\") }";
        for bind in [
            format!("fn cell(n) {cell} let zero = 0; let put = zero.cell();"),
            format!("let put = [0].fold(|x| [], |_, _| {cell});"),
            format!("let put = Option::None.unwrap_or({cell});"),
            format!("let puts = [0].map(|_| {cell}); let [put, ..] = puts {none};"),
            format!("let Option::Some(put) = Option::Some(0).map(|_| {cell}) {none};"),
            format!("let [put, ..] = [0].flat_map(|_| [{cell}]) {none};"),
            format!("let [put, ..] = [{cell}].sort_by(|a, b| true) {none};"),
            format!("let [(_, put), ..] = [{cell}].enumerate() {none};"),
            // Inside a value.
            format!("let Option::Some(put) = Option::Some([0].fold(|x| [], |_, _| {cell})) {none};"),
            format!("let (put, n) = ([0].fold(|x| [], |_, _| {cell}), 0);"),
        ] {
            let src = format!("{bind} let first = put(true); match put(5) {{ [n, ..] => n + 1, [] => 0 }}");
            assert_err(&src, "type mismatch: expected `Bool`, found `{integer}`");
        }
        // A closure that makes the call is a value.
        assert_ok("let map = |xs, f| xs.map(f); (map([1], |x| x + 1), map([true], |x| !x))");
    }

    /// Nothing is known of what a refused method call gives, so no use of it is held to another.
    #[test]
    fn a_let_of_a_refused_method_call_has_no_type_for_its_uses_to_share() {
        for (src, message, at) in [
            ("let r = 5.nosuch(); (r.append([1]), r.append([true]))", "unbound variable `nosuch`", "5.nosuch()"),
            ("fn f(x) { x.nosuch() } let r = f(1); (r == 1, r == true)", "unbound variable `nosuch`", "x.nosuch()"),
            (
                "let (r, n) = (\"a\".len(1), 0); let a: Int = r; let b: Bool = r; n",
                "this function takes 1 argument(s) but 2 were supplied",
                "\"a\".len(1)",
            ),
        ] {
            assert_eq!(only_error(src), (message.to_string(), at), "{src}");
        }
    }

    /// Nor of what a refused call of a function gives, or an unknown name.
    #[test]
    fn what_a_refused_call_or_an_unknown_name_gives_has_no_type_to_disagree_with() {
        let count = "this function takes 1 argument(s) but 2 were supplied";
        for (src, message, at) in [
            ("let r = nope(1); (r == 1, r == true)", "unbound variable `nope`", "nope"),
            ("let r = nope(1)(2); (r == 1, r == true)", "unbound variable `nope`", "nope"),
            ("fn id(x) { x } let r = id(nope); (r == 1, r == true)", "unbound variable `nope`", "nope"),
            ("let r = nope(1); r.len()", "unbound variable `nope`", "nope"),
            ("let r = nope; r.len()", "unbound variable `nope`", "nope"),
            ("let r = nope(1); r.0", "unbound variable `nope`", "nope"),
            ("nope(|x| x.len())", "unbound variable `nope`", "nope"),
            ("fn g(x) { x } let r = g(1, 2); (r == 1, r == true)", count, "g(1, 2)"),
            ("fn g(x) { x } g(1, 2).len()", count, "g(1, 2)"),
            ("fn f(g) { let r = g.g(); (r == 1, r == true) } 0", "recursive type (occurs check failed)", "g.g()"),
            ("enum E { A } E::B(1).len()", "`E` has no variant `B`", "B"),
            ("E::B(1).len()", "unknown type `E`", "E"),
        ] {
            assert_eq!(only_error(src), (message.to_string(), at), "{src}");
        }
        assert_eq!(only_error("5(1).len()").1, "5(1)");
    }

    /// An argument of the wrong type leaves what the function gives as it was, so a lookup on that is told as it would
    /// be with the right one.
    #[test]
    fn a_call_given_the_wrong_type_still_gives_what_its_function_says() {
        let pick = "fn pick(a, b: Bool) { a }";
        let empty = "fn empty(b: Bool) { head([]) }";
        for (src, at) in [
            (format!("{pick} fn f(x) {{ pick(x, 1); x.max(2).len() }} 0"), "x.max(2).len()"),
            (format!("{pick} let e = head([]); pick(e, 1); e.len()"), "e.len()"),
            (format!("{pick} pick(head([]), 1).len()"), "pick(head([]), 1).len()"),
            (format!("{empty} empty(1).len()"), "empty(1).len()"),
            (format!("{empty} let r = empty(1); (r == 1, r == true)"), "true"),
            ("fn f(g) { let y = g(1); g(true); y.len() } 0".to_string(), "y.len()"),
        ] {
            let ds = diags(&src);
            assert_eq!(ds.len(), 2, "{src}: {ds:?}");
            assert_eq!(&src[ds[1].span.start..ds[1].span.end], at, "{src}: {ds:?}");
        }
    }

    /// The second use is where the mismatch is, and nothing there says that the `let` is why.
    #[test]
    fn a_second_type_for_a_let_of_a_call_says_why_and_the_way_round() {
        let fns = "fn id(x) { x } fn compose(f, g) { |x| g(f(x)) } fn empty() { [] } fn two(f, g) { (f(1), g(true)) }";
        let why = |name| {
            format!(
                "; the `let` of `{name}` gives it one type: to use it at several types, write `let {name} = || …;` and \
                 `{name}()` at each use, which works it out again each time"
            )
        };
        let bool_for_int = "type mismatch: expected `{integer}`, found `Bool`";
        // What the `let` gives, two uses of it, the same uses of a closure that gives it, and the error.
        for (name, value, uses, given, message) in [
            ("h", "compose(id, id)", "(h(1), h(true))", "(h()(1), h()(true))", bool_for_int),
            (
                "h",
                "id(id)",
                "([1].map(h), [true].map(h))",
                "([1].map(h()), [true].map(h()))",
                "type mismatch: expected `Bool`, found `{integer}`",
            ),
            ("h", "id(id)", "two(h, h)", "two(h(), h())", "type mismatch: expected `Bool`, found `Int`"),
            ("h", "id(id)", "h(h)(1)", "h()(h())(1)", "recursive type (occurs check failed)"),
            (
                "e",
                "empty()",
                "(cons(\"a\", e), cons(3, e))",
                "(cons(\"a\", e()), cons(3, e()))",
                "type mismatch: expected `{integer}`, found `String`",
            ),
            (
                "e",
                "empty()",
                "{ let a: List<Int> = e; let b: List<Bool> = e; b }",
                "{ let a: List<Int> = e(); let b: List<Bool> = e(); b }",
                "type mismatch: expected `Bool`, found `Int`",
            ),
            (
                "e",
                "empty()",
                "(e.append([1]), e.append([true]))",
                "(e().append([1]), e().append([true]))",
                bool_for_int,
            ),
            // A method call as the value, and as the use.
            (
                "e",
                "[].flat_map(|x| [x])",
                "(cons(\"a\", e), cons(3, e))",
                "(cons(\"a\", e()), cons(3, e()))",
                "type mismatch: expected `{integer}`, found `String`",
            ),
            (
                "o",
                "Option::None.map(|x| x)",
                "(o.unwrap_or(1), o.unwrap_or(true))",
                "(o().unwrap_or(1), o().unwrap_or(true))",
                bool_for_int,
            ),
            (
                "h",
                "id(|x| [x])",
                "([1].flat_map(h), [true].flat_map(h))",
                "([1].flat_map(h()), [true].flat_map(h()))",
                "type mismatch: expected `Bool`, found `{integer}`",
            ),
            // The value uses an outer variable of the same name, which the closure does too.
            ("id", "id(id)", "(id(1), id(true))", "(id()(1), id()(true))", bool_for_int),
        ] {
            assert_err(&format!("{fns} let {name} = {value}; {uses}"), &format!("{message}{}", why(name)));
            assert_ok(&format!("{fns} let {name} = || {value}; {given}"));
        }
        assert_ok(&format!("{fns} let h = |x| compose(id, id)(x); (h(1), h(true))"));
        let choice = "fn mk() { Option::Some(|x| x) } let Option::Some(f) = mk() else { panic(\"no\") }; f(1); f(true)";
        assert_err(choice, &format!("{bool_for_int}{}", why("f")));
        assert_ok(
            "fn mk() { Option::Some(|x| x) } let f = || { let Option::Some(f) = mk() else { panic(\"no\") }; f }; f()(1); f()(true)",
        );
        // Of two mismatches in one call, the first says it.
        let told = typecheck(&parse("fn pair() { |a, b| (a, b) } let h = pair(); h(1, 2); h(true, true)").0.unwrap());
        let says: Vec<bool> = told.iter().map(|d| d.message.contains("gives it one type")).collect();
        assert_eq!(says, [true, false], "{told:?}");
    }

    /// Advice that would not help is not given.
    #[test]
    fn a_mismatch_that_a_closure_would_not_mend_does_not_say_to_write_one() {
        // The `let` keeps these out of the run of the `fn`s below, inside whose bodies each would have one type.
        let fns = "fn id(x) { x } fn compose(f, g) { |x| g(f(x)) } fn inc(x) { x + 1 } fn some() { Option::Some(|x| x) } \
                   let apart = 0;";
        for src in [
            // The value settled the type itself.
            "let h = compose(inc, inc); h(1); h(true)",
            // The other part of the type is at fault.
            "fn at(n) { |x, k| if k == n { x } else { x } } let h = at(1); h(1, 2); h(true, true)",
            // One call that disagrees with itself.
            "fn pick(f) { |a, b| if true { a } else { b } } let h = pick(1); h(1, true)",
            "let h = id(id); h(1); h(2, 3)",
            // Not a `let` of a call.
            "let mut h = |x| x; h(1); h(true)",
            "fn f(h) { h(1); h(true) } f(id)",
            // The type is of a name around the `let`, which a closure would share.
            "fn f(x) { let h = id(x); h(1); h(true) } f(id)",
            "let mut cell = []; let e = id(cell); cons(1, e); cons(true, e)",
            // A `return` or a `?` in a closure would leave only the closure.
            "fn f(c) { let h = { if c { return 0; } id(id) }; h(1); h(true); 1 } f(true)",
            "fn f() { let h = compose(some()?, id); h(1); h(true); Option::Some(1) } f()",
            "fn f() { let Option::Some(h) = some() else { return 0; }; h(1); h(true); 1 } f()",
        ] {
            let told = typecheck(&parse(&format!("{fns} {src}")).0.unwrap());
            let expected = ["type mismatch", "this function takes 1 argument(s) but 2"];
            assert!(told.iter().any(|d| expected.iter().any(|e| d.message.starts_with(e))), "{src}: {told:?}");
            assert!(told.iter().all(|d| !d.message.contains("gives it one type")), "{src}: {told:?}");
        }
    }

    /// A call anywhere inside a value can have made the variable, so the whole value is not one.
    #[test]
    fn a_let_of_a_value_built_from_a_call_has_one_type() {
        let decls = "struct P<T> { f: T, n: Nat } fn mk() { |x| x }";
        for (value, f) in [
            ("[mk()]", "head(v)"),
            ("(1, mk())", "(v.1)"),
            ("(1, mk()).1", "v"),
            ("Option::Some(mk())", "v.unwrap_or(|x| x)"),
            ("P { f: mk(), n: 1 }", "(v.f)"),
            ("P { f: mk(), n: 1 }.f", "v"),
            ("P { n: 2, ..P { f: mk(), n: 1 } }", "(v.f)"),
            ("{ let (f, n) = (mk(), 1); f }", "v"),
        ] {
            let src = |value: &str| format!("{decls} let v = {value}; ({f}(1), {f}(true))");
            assert_err(&src(value), "type mismatch: expected `{integer}`, found `Bool`");
            assert_ok(&src(&value.replace("mk()", "|x| x")));
        }
    }

    /// Working out one value can bind a type in scope and many others after it. A closure over that name is
    /// still tied to it, so it is not generalized.
    #[test]
    fn a_type_bound_among_many_in_one_statement_is_still_in_scope() {
        let tail = "let g = || x; (head(g()) + 1, if head(g()) { 1 } else { 2 })";
        for others in [1, 40] {
            let lists = "[], ".repeat(others);
            let src = format!("fn f(x) {{ let a = 1; let y = [x, {lists}]; {tail} }} 0");
            assert_err(&src, "type mismatch: expected `Bool`, found `{integer}`");
        }
    }

    #[test]
    fn map_and_fold_written_in_language_typecheck() {
        let src = "\
            fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }
\
            fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }
\
            fn add(a, b) { a + b }
\
            fn add1(x) { x + 1 }
\
            fold(map(cons(3, cons(1, cons(2, nil))), add1), 0, add)";
        assert_ok(src);
    }

    #[test]
    fn count_down_typechecks() {
        let src = "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(3)";
        assert_ok(src);
    }

    #[test]
    fn assignment_to_immutable_is_an_error() {
        assert_err("{ let x = 1; x = 2; x }", "cannot assign to immutable");
    }

    #[test]
    fn assignment_to_undeclared_is_an_error() {
        assert_err("{ let mut x = 1; y = 2; x }", "unbound variable `y`");
    }

    #[test]
    fn value_position_block_needs_a_tail() {
        // `let z = { let a = 1; };` binds z to a tail-less block -> Unit where a value is needed.
        assert_err("{ let z = { let a = 1; }; z }", "expected a value");
    }

    #[test]
    fn closure_params_are_assignable_like_fn_params() {
        // A closure may reassign its own parameter, consistent with named `fn`.
        assert_ok("let f = |x| { x = x + 1; x }; f(1)");
    }

    #[test]
    fn mutually_recursive_fns_typecheck() {
        let src = "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
                   fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(10)";
        assert!(crate::analyze(src).diagnostics.is_empty(), "{:?}", crate::analyze(src).diagnostics);
    }

    #[test]
    fn a_forward_reference_without_a_cycle_typechecks() {
        // `a` calls `b`, defined after it, and `b` calls nothing — no cycle, but the same ordering gate.
        let src = "fn a(n){ b(n) + 1 } fn b(n){ n * 2 } a(3)";
        assert!(crate::analyze(src).diagnostics.is_empty(), "{:?}", crate::analyze(src).diagnostics);
    }

    #[test]
    fn two_fns_in_one_run_may_not_share_a_name() {
        // `fn a … fn a …` in one run is rejected: pre-binding the whole run makes it ambiguous
        // rather than redundant — see `infer_fn_run`'s doc comment.
        //
        // The unsound shape this closes: this program typechecks as `Bool` (last-wins picks the
        // second `a`) but, since `b` needs `a` bound OUTSIDE it, evaluates through the FIRST `a` to
        // `Int(3)` — a well-typed program producing a value of the wrong type. No ordering can
        // satisfy both constraints, which is why the answer is rejection and not a better ordering.
        assert_err("fn b(z){ a(z) } fn a(x){ x } fn a(y){ true } a(3)", "the name `a` is defined multiple times");
        // Without the rejection, `b(3)` is 3 if the first `a` wins and 4 if the second does. Both
        // readings are defensible, which is the point — neither is on offer.
        assert_err("fn a(x){ x } fn b(y){ a(y) } fn a(z){ z + 1 } b(3)", "the name `a` is defined multiple times");
        // Three definitions: reported once per redefinition, and the run still typechecks onward.
        assert_err("fn a(x){a(x)} fn a(x){a(x)} fn a(x){x} a(1)", "the name `a` is defined multiple times");
        assert_eq!(
            diags("fn a(x){a(x)} fn a(x){a(x)} fn a(x){x} a(1)")
                .iter()
                .filter(|d| d.message.contains("defined multiple times"))
                .count(),
            2,
            "one diagnostic per REDEFINITION, not per definition"
        );
    }

    #[test]
    fn the_same_name_in_two_different_runs_is_still_legal() {
        // Only a duplicate WITHIN one adjacent run is rejected. A non-`fn` statement ends the run, so
        // the second `fn a` is ordinary shadowing and must not be caught by the duplicate check.
        assert_ok("fn a(x){ x } let sep = 0; fn a(y){ y + 1 } a(3)");
        assert_eq!(crate::run("fn a(x){ x } let sep = 0; fn a(y){ y + 1 } a(3)").unwrap(), crate::value::Value::Int(4));
        // Same name at a different nesting level is likewise untouched.
        assert_ok("fn a(x){ x } fn outer(y){ fn a(z){ z + 1 } a(y) } outer(3)");
    }

    #[test]
    fn a_fn_separated_by_a_let_still_cannot_forward_reference() {
        // The documented bound: grouping stops at a non-`fn` statement.
        let src = "fn a(n){ b(n) } let k = 1; fn b(n){ n } a(3)";
        assert!(!crate::analyze(src).diagnostics.is_empty(), "expected an unbound-name diagnostic");
    }

    #[test]
    fn result_type_infers_top_level() {
        use crate::parser::parse;
        let ty = |src: &str| super::result_type(&parse(src).0.unwrap());
        assert_eq!(ty("1 + 2"), Ok(Ty::Int));
        assert_eq!(ty("2 > 1"), Ok(Ty::Bool));
        assert_eq!(ty("[1, 2, 3]"), Ok(Ty::List(Box::new(Ty::Int))));
        assert!(ty("head(nil)").is_ok()); // nil-typed head is polymorphic but well-typed
        assert!(ty("1 + true").is_err()); // ill-typed → diagnostics
    }

    #[test]
    fn an_error_expression_types_as_a_fresh_variable_and_adds_no_type_error() {
        use crate::ast::{BinOp, Block, Expr, Program};
        // `1 + <error>`. A fresh variable unifies with Int, so the ONLY diagnostic a user sees for
        // a broken file is the parse error — not a type error stacked on top of it. An arm answering
        // `Ty::Bool` fails this.
        let program = Program {
            block: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::Binary {
                    op: BinOp::Add,
                    lhs: Box::new(Expr::Nat { value: 1, span: Span::new(0, 1) }),
                    rhs: Box::new(Expr::Error { span: Span::new(4, 7) }),
                    span: Span::new(0, 7),
                })),
                span: Span::new(0, 7),
            },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        assert_eq!(typecheck(&program), Vec::new(), "an error node must not cascade");
    }

    #[test]
    fn an_error_expression_in_a_bool_position_also_adds_no_type_error() {
        use crate::ast::{Block, Expr, Program};
        // The sibling of the test above, in a position the `Int`-expecting one above cannot probe:
        // an `if` condition unifies against `Ty::Bool`. An arm that answered a hardcoded `Ty::Int`
        // instead of `self.fresh()` would still pass the test above (a fresh `Var` unifies with
        // `Int` too, same as it does here), while it would cascade a spurious "expected `Int`,
        // found `Bool`" type-mismatch diagnostic on this one. An arm answering `Ty::Int` fails this.
        let then_blk = Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::Nat { value: 1, span: Span::new(4, 5) })),
            span: Span::new(4, 5),
        };
        let else_blk = Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::Nat { value: 2, span: Span::new(6, 7) })),
            span: Span::new(6, 7),
        };
        let program = Program {
            block: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::If {
                    cond: Box::new(Expr::Error { span: Span::new(0, 3) }),
                    then_blk,
                    else_blk: Some(else_blk),
                    else_if: false,
                    span: Span::new(0, 7),
                })),
                span: Span::new(0, 7),
            },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        assert_eq!(typecheck(&program), Vec::new(), "an error node in a Bool-expecting position must not cascade");
    }

    /// The result type of `src`, shown, or the first error's message.
    fn shown(src: &str) -> Result<String, String> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        super::result_type(&prog.unwrap()).map(|t| crate::ty::show(&t)).map_err(|ds| ds[0].message.clone())
    }

    #[test]
    fn discarded_code_captures_only_the_visible_bindings_it_uses() {
        let src = "fn outer<T, U, V, W, Unused>() { let value = 0; \
                    fn inner<T>(x: T) { let value = true; let value = x; return 1; \
                        let _save = |p: List<T>| p; let _empty: List<U> = []; \
                        fn _result() -> List<V> { [] } fn _param(x: W) { x } value \
                    } inner(7) \
                   } outer()";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        let prog = prog.unwrap();
        let mut inf = Infer::new(prog.language, prog.curried, HashSet::new());
        let ty = inf.infer_block(&TyEnv::new(), &prog.block);
        assert_eq!(inf.dead_code.len(), 1);
        let captures = &inf.dead_code[0].env;
        assert_eq!(captures.stack.iter().map(|b| &*b.name).collect::<Vec<_>>(), ["value"]);
        assert_eq!(captures.types.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["U", "V", "W", "T"]);
        assert_eq!(captures.stack[0].scheme.ty, captures.types.last().unwrap().1);
        inf.settle_constraints();
        assert!(inf.finish(&ty).diags.is_empty());
    }

    #[test]
    fn discarded_comparisons_keep_their_operand_types() {
        let src = "fn f() { return 1; true == false } f() == 1";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        let types = node_types(&prog.unwrap());
        let dead = src.find("true == false").unwrap();
        let live = src.find("f() == 1").unwrap();
        let at = |start: usize, end: usize| types.get(&(Span::new(start, end), TypedSite::Operands));
        assert_eq!(at(dead, dead + "true == false".len()), Some(&Ty::Bool));
        assert_eq!(at(live, src.len()), Some(&Ty::Int));
    }

    #[test]
    fn a_comparison_records_its_operand_type_after_open_parts_default() {
        let src = "[] == []";
        let types = node_types(&parse(src).0.unwrap());
        assert_eq!(types.len(), 1);
        assert_eq!(types.get(&(Span::new(0, src.len()), TypedSite::Operands)), Some(&Ty::List(Box::new(Ty::Int))));
    }

    #[test]
    fn a_discarded_region_resolves_its_field_reads_in_its_own_check() {
        // `b.v` is read at `B<List<?>>`; the element is learned only later in the same discarded region.
        let src =
            "struct B<T> { v: T } fn f() -> Nat { return 1; let b = B { v: [] }; let n: List<Bool> = b.v; 0 } f()";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        let types = node_types(&prog.unwrap());
        let read = src.find("b.v").unwrap();
        let bools = Ty::Named("B".into(), vec![Ty::List(Box::new(Ty::Bool))]);
        assert_eq!(types.get(&(Span::new(read, read + "b.v".len()), TypedSite::Field)), Some(&bools));
    }

    #[test]
    fn a_return_gives_its_fn_its_type_and_a_block_that_always_exits_takes_any() {
        assert_eq!(shown("fn f(x) { if x > 0 { return 1; } return 2; } f").as_deref(), Ok("(Int) -> Int"));
        assert_eq!(shown("let f = |x| { if x { return [1]; } nil }; f").as_deref(), Ok("(Bool) -> List<Int>"));
        assert_eq!(shown("fn f() { return; } f()").as_deref(), Ok("Unit"));
        assert_eq!(shown("fn f(x) { while true { if x { break; } } 3 } f(true)").as_deref(), Ok("Int"));
        assert!(shown("fn f(x) { if x > 0 { return true; } 1 } f(1)").is_err());
        assert!(shown("fn f(x) { if x > 0 { return 1; } } f(1)").is_err(), "the fall-through gives `Unit`");
    }

    #[test]
    fn a_tuple_has_the_types_of_its_parts_and_a_projection_takes_one() {
        assert_eq!(shown("(1, true)").as_deref(), Ok("(Int, Bool)"));
        assert_eq!(shown("(1, [2], (true, [3]))").as_deref(), Ok("(Int, List<Int>, (Bool, List<Int>))"));
        assert_eq!(shown("[(1, 2), (3, 4)]").as_deref(), Ok("List<(Int, Int)>"));
        assert_eq!(shown("let t = ((1, 2), [3]); t.0.1 + head(t.1)").as_deref(), Ok("Int"));
        assert_eq!(shown("(1, true).1").as_deref(), Ok("Bool"));
        assert_eq!(shown("(|x| x + 1, 2)").as_deref(), Ok("((Int) -> Int, Int)"));
        assert_eq!(shown("let (a, b) = (1, [true]); b").as_deref(), Ok("List<Bool>"));
        assert_eq!(shown("fn head(x) { x + 1 } (1, 2).1").as_deref(), Ok("Int"));
    }

    #[test]
    fn a_destructured_function_is_generalised_at_each_name() {
        // `swap` learns its parameter is a pair from the pattern, and is used at two pair types.
        let src = "fn swap(p) { let (a, b) = p; (b, a) } (swap((1, true)), swap((false, 2)))";
        assert_eq!(shown(src).as_deref(), Ok("((Bool, Int), (Int, Bool))"));
        // Each name of a pattern is generalised by itself, as a `let` name is.
        assert_ok("let (id, n) = (|x| x, 1); (id(n), id(true))");
        assert_ok("let (_, _) = (1, 2); 0");
        assert_ok("let mut p = (0, 1); while p.0 < 5 { let (a, b) = p; p = (b, a + b); } p");
    }

    #[test]
    fn each_tuple_error_says_what_is_wrong() {
        assert_err("let (a, b) = (1, 2, 3); a", "a tuple of 3 parts where 2 were expected");
        assert_err("let t = (1, 2); let u = (1, 2, 3); if true { t } else { u }", "where 2 were expected");
        assert_err("let (a, b) = 1; a", "type mismatch");
        assert_err("let (a, a) = (1, 2); a", "the name `a` is bound more than once in this pattern");
        assert_err("(1, 2).2", "`.2` is out of range: `({integer}, {integer})` has no part 2");
        assert_err("let t = (1, 2); t.18446744073709551615", "has no part 18446744073709551615");
        assert_err("[1].0", "`.0` needs a tuple, found `List<{integer}>`");
        assert_err("1.0", "`.0` needs a tuple, found `{integer}`");
        assert_err("(1, true).1 + 1", "expected `Int`");
        // NO ROW TYPES: a projection on a value whose type is not yet known is refused, not deferred.
        assert_err("fn first(p) { p.0 } first((1, 2))", "this value's type is not known yet here");
        let map = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }";
        // A closure argument learns its parameter's type from the callee and the receiver (`infer_args`).
        assert_ok(&format!("{map} [(1, 2)].map(|p| p.0)"));
        assert_ok(&format!("{map} [(1, 2)].map(|p| {{ let (a, _) = p; a }})"));
        // A receiver with an error of its own gets that error alone, not a second about `.0`.
        let ds = diags("nope.0");
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unbound"), "{ds:?}");
    }

    #[test]
    fn a_part_must_be_a_value() {
        // As a list element must be: a statement-only block has no value to store.
        assert_err("(1, { let x = 1; })", "expected a value, found a statement (`Unit`)");
        assert_err("let (a, b) = { let x = 1; }; a", "expected a value, found a statement (`Unit`)");
    }

    #[test]
    fn bools_and_lists_compare_with_eq_and_ne() {
        assert_ok("true == false");
        assert_ok("true != false");
        assert_ok("[1, 2] == [1, 2]");
        assert_ok("[[1], []] != [[2]]");
        assert_ok("[] == []");
        assert_ok("[true] == [false]");
        // The operands must still agree with each other, and the one error is at the right operand.
        assert_eq!(only_error("1 == true"), ("type mismatch: expected `{integer}`, found `Bool`".to_string(), "true"));
    }

    #[test]
    fn ordering_operators_take_numbers_chars_and_strings_only() {
        assert_err("true < false", "expected `Int`");
        assert_err("[1] > [2]", "expected `Int`");
        assert_err("true <= false", "expected `Int`");
        assert_err("[1] >= [2]", "expected `Int`");
        assert_err("(1, 2) <= (1, 2)", "expected `Int`");
        assert_ok("'a' < 'b'");
        assert_ok("\"a\" > \"b\"");
    }

    #[test]
    fn strings_chars_and_tuples_compare_with_eq_and_ne() {
        assert_ok("\"hi\" == \"hi\"");
        assert_ok("'a' != 'b'");
        assert_ok("(1, [true]) == (1, [true])");
        assert_ok("[(1, \"a\")] != [(2, \"b\")]");
        assert_ok("((1, 'a'), [\"b\"]) == ((1, 'a'), [\"b\"])");
    }

    #[test]
    fn a_tuple_holding_a_function_cannot_be_compared() {
        assert_err("let f = |x| x; (1, f) == (1, f)", "cannot compare values of type `(Int, (Int) -> Int)` with `==`");
        assert_err("let f = |x| x; (f, 1) == (f, 1)", "cannot compare values of type `((Int) -> Int, Int)` with `==`");
        assert_err("let f = |x| x; [(1, f)] != [(1, f)]", "cannot compare");
        // Past a part that compares, in a tuple inside the tuple.
        assert_err("let f = |x| x; (1, (true, f)) == (1, (true, f))", "cannot compare");
    }

    #[test]
    fn functions_cannot_be_compared() {
        assert_err("let f = |x| x; f == f", "cannot compare values of type `(Int) -> Int` with `==`");
        assert_err("let f = |x| x; f != f", "cannot compare values of type `(Int) -> Int` with `!=`");
        assert_err("[|x| x] == [|y| y]", "cannot compare");
    }

    #[test]
    fn a_comparison_whose_operands_disagree_reports_once() {
        // The mismatch alone: whichever side is the function, it is not then called uncomparable too.
        for src in ["(|x| x) == 1", "1 == (|x| x)", "[|x| x] == [1]"] {
            let ds = diags(src);
            assert_eq!(ds.len(), 1, "{src}: {ds:?}");
            assert!(ds[0].message.contains("type mismatch"), "{src}: {ds:?}");
        }
    }

    #[test]
    fn a_function_type_that_arrives_after_the_comparison_is_refused() {
        // `x` is still a variable at `x == x`; only `x(1)` makes it a function.
        assert_err("fn g(x) { let b = x == x; x(1) } 0", "cannot compare");
    }

    #[test]
    fn a_comparison_inside_a_fn_defaults_its_operands_to_int() {
        use crate::parser::parse;
        let ty = super::result_type(&parse("fn same(x, y) { x == y } same").0.unwrap());
        assert_eq!(ty, Ok(Ty::Fun(vec![Ty::Int, Ty::Int], Box::new(Ty::Bool))));
    }

    #[test]
    fn a_comparison_over_a_variable_still_in_scope_is_not_defaulted() {
        // At `let g`, the operand type is `x`'s, which `env` still holds; `g(true)` makes it `Bool`.
        let src = "fn f(x) { let g = |y| x == y; g(true) } f(false)";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Bool(false));
    }

    #[test]
    fn annotations_agree_with_what_they_annotate() {
        assert_ok("let x: Nat = 1; x");
        assert_ok("let mut xs: List<Bool> = []; xs = [true]; xs");
        assert_ok("let f: fn(Nat, Nat) -> Bool = |a: Nat, b| a == b; f(1, 2)");
        assert_ok("let p: (Nat, (Bool, _)) = (1, (true, 'c')); p.1.1");
        assert_ok("fn id<T>(x: T) -> T { x } (id(1), id(true))");
        assert_eq!(shown("fn pair<A, B>(a: A, b: B) -> (A, B) { (a, b) } pair(1, true)"), Ok("(Int, Bool)".into()));
    }

    #[test]
    fn a_wrong_annotation_is_an_error_at_the_value() {
        assert_eq!(only_error("let x: Bool = 1; x"), ("type mismatch: expected `Bool`, found `{integer}`".into(), "1"));
    }

    /// The written result type is unified at the body's tail, so a mismatch points there.
    #[test]
    fn a_body_that_disagrees_with_its_result_type_is_an_error_at_its_tail() {
        let src = "fn f(x) -> Bool { x + 1 } f(1)";
        assert_eq!(only_error(src), ("type mismatch: expected `Bool`, found `{integer}`".into(), "x + 1"));
    }

    /// A declared parameter is rigid: the body may not pick a type for it, and it prints by its name.
    #[test]
    fn a_type_parameter_cannot_become_a_concrete_type() {
        let src = "fn f<T>(x: T) -> Nat { x } f(1)";
        assert_eq!(only_error(src), ("type mismatch: expected `Nat`, found `T`".into(), "x"));
        let src = "fn f<T>(x: T) -> Int { x + 1 } f(1)";
        assert_eq!(only_error(src), ("expected `Int`, found `T`".into(), "x"));
        let src = "fn f<T, U>(x: T, y: U) -> T { y } f(1, 2)";
        assert_eq!(only_error(src), ("type mismatch: expected `T`, found `U`".into(), "y"));
    }

    /// Inside its `fn`, a closure over `T` stays at `T`: the `let` does not generalise it.
    #[test]
    fn a_closure_over_a_type_parameter_is_not_generalised_inside_its_fn() {
        let src = "fn f<T>() -> Nat { let g = |y: T| 1; g(2) } f()";
        assert_eq!(only_error(src), ("type mismatch: expected `T`, found `{integer}`".into(), "g(2)"));
    }

    /// Equality needs a type it can compare, and a declared parameter is not one: it is not defaulted
    /// to `Int` the way an inferred operand is.
    #[test]
    fn values_of_a_type_parameter_cannot_be_compared() {
        let src = "fn eq<T>(x: T, y: T) -> Bool { x == y } eq(1, 2)";
        assert_eq!(only_error(src), ("cannot compare values of type `T` with `==`".into(), "x == y"));
    }

    /// The escape is reported once, at the parameter, and does not cascade to the uses of `inner`.
    #[test]
    fn a_type_parameter_tied_to_an_outer_binding_is_an_error_at_the_parameter() {
        let src = "fn outer(y) { fn inner<T>(x: T) -> T { y } inner(1) } outer(2)";
        let (message, at) = only_error(src);
        assert_eq!(message, "type parameter `T` of `inner` is tied to a binding outside `inner`");
        assert_eq!(at, "T");
        assert_eq!(&src[src.find("<T>").unwrap() + 1..][..1], at);
    }

    /// Recursion uses the `fn` at its declared parameters, not a fresh instance of them.
    #[test]
    fn a_generic_fn_calls_itself_at_its_own_parameters() {
        let src = "fn f<T>(x: T) -> T { f(1) } f(true)";
        assert_eq!(only_error(src), ("type mismatch: expected `T`, found `{integer}`".into(), "f(1)"));
        assert_ok("fn f<T>(x: T, n: Nat) -> T { if n == 0 { x } else { f(x, n - 1) } } f(true, 3)");
    }

    /// A nested `fn` may declare its own `T`, which hides the outer one in its own signature and body.
    #[test]
    fn a_nested_type_parameter_hides_the_outer_one() {
        assert_ok("fn outer<T>(x: T) -> T { fn inner<T>(y: T) -> T { y } inner(1); x } outer(true)");
        let src = "fn outer<T>(x: T) -> Nat { fn inner(y: T) -> T { y } inner(x); 1 } outer(true)";
        assert_ok(src);
    }

    #[test]
    fn each_bad_type_name_is_an_error_at_the_name() {
        for (src, message, at) in [
            ("let x: Foo = 1; x", "unknown type `Foo`", "Foo"),
            ("let x: Unit = 1; x", "unknown type `Unit`", "Unit"),
            ("let x: List<Nat, Nat> = []; x", "`List` takes 1 type argument, found 2", "List"),
            ("let x: List = []; x", "`List` takes 1 type argument, found 0", "List"),
            ("let x: Nat<Bool> = 1; x", "`Nat` takes no type arguments", "Nat"),
            ("fn f<T>(x: T<Nat>) -> Nat { 1 } 0", "type parameter `T` takes no type arguments", "T"),
            ("fn f<T, T>(x: T) -> T { x } 0", "type parameter `T` is declared twice", "T"),
            ("fn f<Nat>(x: Nat) -> Nat { x } 0", "`Nat` is a built-in type and cannot name a type parameter", "Nat"),
            ("fn f(x: T) -> Nat { 1 } 0", "unknown type `T`", "T"),
        ] {
            assert_eq!(only_error(src), (message.into(), at), "{src}");
        }
        // The second `T` of `<T, T>` is the one reported.
        let src = "fn f<T, T>(x: T) -> T { x } 0";
        assert_eq!(diags(src)[0].span.start, 8);
    }

    /// An unknown name stands for a fresh type, so it adds no error of its own and the rest of the
    /// annotation still checks.
    #[test]
    fn a_bad_type_name_adds_no_other_error() {
        assert_eq!(only_error("let x: List<Foo> = [1]; x").0, "unknown type `Foo`");
        let messages: Vec<String> = diags("let x: (Foo, Bool) = (1, 2); x").into_iter().map(|d| d.message).collect();
        assert_eq!(messages, ["unknown type `Foo`", "type mismatch: expected `Bool`, found `{integer}`"]);
    }

    /// A projection on a value of unknown type asks for an annotation, and one makes it typecheck.
    #[test]
    fn a_projection_on_an_unknown_type_asks_for_an_annotation() {
        let (message, at) = only_error("|p| p.0");
        assert!(message.contains("a type annotation where it is bound gives it one, as in `|p: (Nat, Nat)| p.0`"));
        assert_eq!(at, "p.0");
        assert_ok("|p: (Nat, Nat)| p.0");
    }

    /// A sibling outside the recursive component can instantiate a generic function like a later
    /// statement can.
    #[test]
    fn a_sibling_calls_a_generic_fn_at_any_type() {
        assert_ok("fn id<T>(x: T) -> T { x } fn main() -> Nat { id(1) } main()");
        assert_ok("fn id<T>(x: T) -> T { x } fn both() -> (Nat, Bool) { (id(1), id(true)) } both()");
        assert_ok("fn f<T>(x: T) -> T { x } fn g(z) { f(z) == f(z) } g(1)");
    }

    #[test]
    fn even_and_odd_can_share_one_type_parameter() {
        assert_ok(
            "fn even<T>(n: Nat, x: T) -> T { if n == 0 { x } else { odd(n - 1, x) } } \
             fn odd<T>(n: Nat, x: T) -> T { if n == 0 { x } else { even(n - 1, x) } } even(3, true)",
        );
    }

    #[test]
    fn sibling_calls_instantiate_a_generics_inferred_result_in_either_order() {
        let id = "fn id<T>(x: T) { x }";
        let both = "fn both() -> (Nat, Bool) { (id(1), id(true)) }";
        assert_ok(&format!("{id} {both} both()"));
        assert_ok(&format!("{both} {id} both()"));
    }

    #[test]
    fn recursive_siblings_cannot_change_the_type_at_each_call() {
        let f = "fn f<T>(x: T) -> Nat { g([x]) }";
        let g = "fn g<U>(x: U) -> Nat { f(x) }";
        for src in [format!("{f} {g} f(true)"), format!("{g} {f} f(true)")] {
            let (message, at) = only_error(&src);
            assert!(message.contains("type mismatch"), "{message}");
            assert_eq!(at, "g([x])");
        }
    }

    #[test]
    fn indirect_recursive_calls_through_a_sibling_value_cannot_change_types() {
        let src = "fn first<T>(x: T) -> Nat { let next = second; next([x]) } \
                   fn second<U>(x: U) -> Nat { third(x) } \
                   fn third<V>(x: V) -> Nat { first(x) } first(true)";
        let (message, at) = only_error(src);
        assert!(message.contains("type mismatch"), "{message}");
        assert_eq!(at, "next([x])");
    }

    #[test]
    fn recursion_cannot_identify_two_parameters_of_one_function() {
        let src = "fn f<T, U>(x: T, y: U) -> Nat { g(x, x) } \
                   fn g<V, W>(x: V, y: W) -> Nat { f(x, y) } f(1, true)";
        assert_err(src, "type mismatch");
    }

    #[test]
    fn type_preserving_recursive_siblings_infer_results_in_either_order() {
        let f = "fn f<T>(n: Nat, x: T) { if n == 0 { x } else { g(n - 1, x) } }";
        let g = "fn g<U>(n: Nat, x: U) { f(n, x) }";
        let calls = "fn both() -> (Bool, Nat) { (f(3, true), g(3, 7)) } both()";
        for src in [format!("{f} {g} {calls}"), format!("{g} {f} {calls}")] {
            assert_ok(&src);
        }
    }

    #[test]
    fn recursive_siblings_can_preserve_parameters_in_different_positions() {
        assert_ok(
            "fn f<A, B>(n: Nat, a: A, b: B) -> A { if n == 0 { a } else { g(n - 1, b, a) } } \
             fn g<C, D>(n: Nat, c: C, d: D) -> D { f(n, d, c) } \
             (f(3, true, 7), g(3, true, 7))",
        );
    }

    #[test]
    fn shadowing_a_sibling_name_does_not_make_a_cycle() {
        let f = "fn f<T>(x: T) -> T { let g = |y| y; g(x) }";
        let g = "fn g<U>(x: U) -> (U, Nat) { (f(x), f(1)) }";
        for src in [format!("{f} {g} g(true)"), format!("{g} {f} g(true)")] {
            assert_ok(&src);
        }
    }

    #[test]
    fn an_unrelated_generic_does_not_reorder_inference() {
        let run = "fn caller() { proj((1, true)) } fn proj(p) { p.0 }";
        for src in [format!("{run} caller()"), format!("fn id<T>(x: T) {{ x }} {run} caller()")] {
            let (prog, errors) = parse(&src);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Int), "{src}");
        }
    }

    #[test]
    fn a_generic_caller_can_supply_a_projection_helpers_tuple() {
        let caller = "fn f<T>() { proj((1, true)) }";
        let proj = "fn proj(p) { p.0 }";
        for src in [format!("{caller} {proj} f()"), format!("{proj} {caller} f()")] {
            let (prog, errors) = parse(&src);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Int), "{src}");
        }
    }

    #[test]
    fn a_sibling_can_supply_a_captured_projection_receivers_shape() {
        let f = "fn f<T>() { xs = [(1, true)]; proj() }";
        for run in [
            format!("{f} fn proj() {{ xs.head().0 }}"),
            format!("fn proj() {{ xs.head().0 }} {f}"),
            format!("fn get() {{ xs.head() }} fn proj() {{ let read = get; read().0 }} {f}"),
        ] {
            let src = format!("let mut xs = []; {run} f()");
            let (prog, errors) = parse(&src);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Int), "{src}");
        }
    }

    #[test]
    fn an_ordinary_siblings_result_can_supply_a_projection_receivers_shape() {
        let src = "fn f<T>() { let pair: (Nat, Bool) = make(); proj() } \
                   fn proj() { let read = make; read().0 } fn make() { [].head() } f()";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Nat), "{src}");
    }

    #[test]
    fn projection_shape_sources_survive_sibling_and_local_wrappers() {
        let f = "fn f<T>() { let items: List<(Nat, Bool)> = make(); \
                 let _ = (id(1), id(true), id((2, false))); proj() }";
        let proj = "fn proj() { let read = || relay(); id(read()).head().0 }";
        let helpers = "fn make() { [].head() } fn relay() { make() } fn id(x) { x }";
        for src in [format!("{f} {proj} {helpers} f()"), format!("{helpers} {proj} {f} f()")] {
            let (prog, errors) = parse(&src);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Nat), "{src}");
        }
    }

    #[test]
    fn one_projected_result_can_supply_another_siblings_tuple() {
        let src = "fn root<T>() { let _: ((Nat, Bool), Bool) = outer(); \
                   let projected = cut_outer(); let _ = if true { inner() } else { projected }; \
                   cut_inner() } fn cut_outer() { outer().0 } fn cut_inner() { inner().0 } \
                   fn outer() { [].head() } fn inner() { [].head() } root()";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Nat));
    }

    #[test]
    fn independent_result_instantiations_do_not_share_projection_shapes() {
        let src = "fn f<T>() { let pair: (Nat, Bool) = make(); proj() } \
                   fn proj() { let read = make; read().0 } fn make<U>() -> U { [].head() } f()";
        assert_eq!(only_error(src).1, "read().0");
        let src = "fn f<T>() { let make = || [].head(); let pair: (Nat, Bool) = make(); make().0 } f()";
        assert_eq!(only_error(src).1, "make().0");
    }

    #[test]
    fn a_projection_retry_cannot_discard_constraints_or_relax_its_own_body() {
        let src = "fn f<T>() { let pair: (Nat, Bool) = make(); proj() } \
                   fn proj() { make().0 } fn make() { [].head() } \
                   fn g<U>() -> Bool { make() } (f(), g())";
        assert_eq!(only_error(src).1, "make().0");
        let src = "fn f<T>() { let first = make().0; let pair: (Nat, Bool) = make(); first } \
                   fn make() { [].head() } f()";
        assert_eq!(only_error(src).1, "make().0");
        assert_ok(
            "fn f<T>() { let n: Nat = make(); let b: Bool = make(); (n, b) } \
             fn make() { [].head() } f()",
        );
    }

    #[test]
    fn several_callers_can_supply_a_transitive_projection_helpers_tuple() {
        let first = "fn f<T>() { relay((1, true)) }";
        let second = "fn g<U>() { relay((2, false)) }";
        let relay = "fn relay(p) { proj(p) }";
        let proj = "fn proj(p) { p.0 }";
        for run in [
            format!("{first} {second} {relay} {proj}"),
            format!("{proj} {relay} {second} {first}"),
            format!("{relay} {first} {proj} {second}"),
        ] {
            let src = format!("{run} (f(), g())");
            let (prog, errors) = parse(&src);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Tuple(vec![Ty::Int, Ty::Int])), "{src}");
        }
    }

    #[test]
    fn a_sibling_supplies_both_shapes_for_a_nested_projection() {
        let src = "fn f<T>(x: T) { proj(((x, true), 1)) } \
                   fn proj(p) { p.0.0 } \
                   fn both() { (f(1), f(false)) } both()";
        let (prog, errors) = parse(src);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(result_type(&prog.unwrap()), Ok(Ty::Tuple(vec![Ty::Int, Ty::Bool])));
    }

    #[test]
    fn a_deferred_projection_checks_its_shape_and_preserves_its_result_constraint() {
        let proj = "fn proj(p) { let part = p.1; !part }";
        assert_err(&format!("fn f<T>() {{ proj((1, 2)) }} {proj} f()"), "type mismatch");
        assert_err(&format!("fn f<T>() {{ proj(true) }} {proj} f()"), "needs a tuple, found `Bool`");
        assert_err("fn f<T>() { proj((1, true)) } fn proj(p) { p.2 } f()", "is out of range");
    }

    #[test]
    fn a_projection_in_a_generic_run_still_needs_a_tuple_shape() {
        let src = "fn f<T>(p) { p.0 } f((1, true))";
        assert_eq!(only_error(src).1, "p.0");
        let src = "fn f<T>(p) { let part = p.0; p = (1, true); part } f((1, true))";
        assert_eq!(only_error(src).1, "p.0");
    }

    #[test]
    fn generic_siblings_use_independent_instances_of_an_acyclic_helper() {
        let f = "fn f<T>(x: T) -> Nat { keep(x) }";
        let keep = "fn keep(y) { 0 }";
        let g = "fn g<U>(x: U) -> Nat { keep(x) }";
        assert_ok(&format!("{f} {keep} {g} (f(1), g(true))"));
        assert_ok(&format!("{g} {f} {keep} (f(1), g(true))"));
        assert_ok(
            "fn f<T>(x: T) -> T { proj((x, true)) } fn proj(p: (_, Bool)) { p.0 } \
             fn g<U>(x: U) -> U { proj((x, false)) } (f(1), g(true))",
        );
    }

    #[test]
    fn an_equality_helper_can_get_its_operand_type_from_a_generic_caller() {
        let eq = "fn eq(x) { x == x }";
        let f = "fn f<T>(x: T) -> Bool { eq(true) }";
        assert_ok(&format!("{f} {eq} f(1)"));
        assert_ok(&format!("{eq} {f} f(1)"));
        assert_err(
            &format!("{eq} fn f<T>(x: T) -> Bool {{ eq(x) }} f(1)"),
            "cannot compare values of type `T` with `==`",
        );
    }

    #[test]
    fn an_unannotated_helper_cannot_change_a_generic_type_in_a_cycle() {
        let src = "fn f<T>(x: T) -> Nat { keep([x]) } fn keep(y) { f(y) } f(true)";
        let (message, at) = only_error(src);
        assert!(message.contains("type mismatch"), "{message}");
        assert_eq!(at, "f(y)");
    }

    #[test]
    fn a_mismatch_distinguishes_same_spelled_type_parameters() {
        let src = "fn outer<T>(x: T) { fn inner<T>(y: T) -> T { x } inner(true) } outer(1)";
        let (message, at) = only_error(src);
        assert!(message.contains("distinct type parameters"), "{message}");
        assert_eq!(at, "x");
    }

    #[test]
    fn a_projection_on_a_type_parameter_names_it() {
        assert_eq!(only_error("fn f<T>(x: T) -> Nat { x.0 } 1"), ("`.0` needs a tuple, found `T`".into(), "x.0"));
    }

    /// After the escape is reported, the `fn` is still generic, so calls at two types add nothing.
    #[test]
    fn an_escaped_type_parameter_adds_no_error_at_its_calls() {
        let src = "fn outer(y) { fn inner<T>(x: T) -> T { y } (inner(1), inner(true)) } outer(2)";
        assert_eq!(only_error(src).0, "type parameter `T` of `inner` is tied to a binding outside `inner`");
    }

    #[test]
    fn an_escaped_type_parameter_adds_no_error_at_outer_assignments() {
        let src = "let mut keep = []; fn put<T>(x: T) -> Nat { keep = [x]; 0 } keep = [true]; put(1)";
        assert_eq!(only_error(src).0, "type parameter `T` of `put` is tied to a binding outside `put`");
    }

    /// A statement used as an annotated value is reported once, and the name then has the annotation's type.
    #[test]
    fn an_annotated_statement_value_is_reported_once() {
        let src = "let x: Nat = { 1; }; x + 1";
        assert_eq!(only_error(src), ("expected a value, found a statement (`Unit`)".into(), "{ 1; }"));
    }

    // --- `match` ---

    #[test]
    fn a_match_has_the_type_of_its_arms() {
        assert_eq!(
            shown("fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1])").as_deref(),
            Ok("Int")
        );
        assert_eq!(shown("match (1, [true]) { (_, [b, ..]) => b, _ => false }").as_deref(), Ok("Bool"));
        assert_eq!(shown("match \"ab\" { \"ab\" => 'x', _ => 'y' }").as_deref(), Ok("Char"));
        assert_eq!(
            shown(
                "fn f(p) { match p { (true, true) => 1, (true, false) | (false, true) => 2, (false, false) => 3 } } f"
            )
            .as_deref(),
            Ok("((Bool, Bool)) -> Int")
        );
        // A rest binding has the list's type, not the element's.
        assert_eq!(shown("match [1, 2] { [_, r @ ..] => r, [] => [] }").as_deref(), Ok("List<Int>"));
    }

    #[test]
    fn a_match_refuses_what_it_cannot_type() {
        assert_eq!(
            only_error("match 1 { true => 0, _ => 1 }"),
            ("type mismatch: expected `{integer}`, found `Bool`".to_string(), "true")
        );
        assert_eq!(
            only_error("match 1 { 0 => 1, _ => true }"),
            ("type mismatch: expected `{integer}`, found `Bool`".to_string(), "true")
        );
        assert_eq!(
            only_error("match 1 { x if x => 1, _ => 2 }").0,
            "type mismatch: expected `Bool`, found `{integer}`"
        );
        assert_eq!(
            only_error("match (1, 2) { (x, x) => x }"),
            ("the name `x` is bound more than once in this pattern".to_string(), "x")
        );
        assert_eq!(
            only_error("match (1, 2) { (x, 0) | (0, _) => 1, _ => 2 }"),
            ("the name `x` is not bound in every alternative of this pattern".to_string(), "(0, _)")
        );
        // The second `x` is a Bool where the first is an `{integer}`.
        let src = "match (1, true) { (x, _) | (_, x) => 0 }";
        let ds = diags(src);
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].message, "type mismatch: expected `{integer}`, found `Bool`");
        assert_eq!(ds[0].span.start, src.rfind('x').unwrap());
        // The first arm's type is only known to be `()` once the second arm unified with it.
        let value = "match 1 { 0 => h(), _ => { 1; } }";
        assert_eq!(
            only_error(&format!("fn f(h) {{ let x = {value}; x }}")),
            ("expected a value, found a statement (`Unit`)".to_string(), value)
        );
    }

    #[test]
    fn a_match_that_misses_a_value_names_it_at_the_scrutinee() {
        for (src, witness, at) in [
            ("match [1] { [] => 0, [x] => x }", "[_, _, ..]", "[1]"),
            ("match 3 { 0 => 1, 1 => 2 }", "2", "3"),
            ("match (true, [1]) { (true, _) => 1, (false, []) => 2 }", "(false, [_, ..])", "(true, [1])"),
            ("match true { true if 1 > 0 => 1, false => 2 }", "true", "true"),
            ("match 'a' { 'a' => 1 }", "_", "'a'"),
        ] {
            assert_eq!(only_error(src), (format!("non-exhaustive match: `{witness}` is not covered"), at), "{src}");
        }
        assert_eq!(
            only_error("let (a, 0) = (1, 2); a"),
            ("refutable pattern in `let`: `(_, 1)` is not covered".to_string(), "a, 0")
        );
    }
}

#[cfg(test)]
mod enum_tests {
    use super::*;
    use crate::parser::parse;

    const OPTION: &str = "enum Option<T> { None, Some(T) } ";

    /// Every diagnostic `src` type checks to, as its message and the source under its span.
    fn errors(src: &str) -> Vec<(String, String)> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        typecheck(&prog.expect("parses"))
            .into_iter()
            .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
            .collect()
    }

    /// The one error `src` has, as its message and the source under its span.
    fn only(src: &str) -> (String, String) {
        let mut es = errors(src);
        assert_eq!(es.len(), 1, "{src}: {es:?}");
        es.remove(0)
    }

    fn pair(message: &str, at: &str) -> (String, String) {
        (message.to_string(), at.to_string())
    }

    /// The program's result type as source writes it, without its declarations.
    fn result(src: &str) -> String {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let ty = result_type(&prog.expect("parses")).unwrap_or_else(|ds| panic!("{src}: {ds:?}"));
        Language::Redextape.type_text(crate::ty::peel(&ty).0)
    }

    #[test]
    fn a_constructor_is_generic_in_its_type_s_parameters() {
        assert_eq!(result(&format!("{OPTION}[Option::None, Option::Some(1)]")), "List<Option<Int>>");
        assert_eq!(
            result("enum Either<A, B> { Left(A), Right(B) } [Either::Left(1), Either::Right(true)]"),
            "List<Either<Int, Bool>>"
        );
        assert_eq!(
            result(
                "enum Forest { Empty, Grove(Rose, Forest) } enum Rose { Rose(Nat, Forest) } Rose::Rose(1, Forest::Empty)"
            ),
            "Rose"
        );
        // A path not called is the constructor itself.
        assert_eq!(result(&format!("{OPTION}let f: fn(Nat) -> Option<Nat> = Option::Some; f(1)")), "Option<Nat>");
        // An annotation fixes what a field-less variant leaves open.
        assert_eq!(result(&format!("{OPTION}let x: Option<Nat> = Option::None; x")), "Option<Nat>");
        // A use above its declaration, and inside a function, both see it.
        assert_eq!(
            result(&format!("fn wrap(n: Nat) -> Option<Nat> {{ Option::Some(n) }} {OPTION}wrap(2)")),
            "Option<Nat>"
        );
        // A variant may hold a function, which unification types through the constructor.
        assert_eq!(result("enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Inc(|x| x + 1)"), "Op");
    }

    #[test]
    fn a_variant_s_arguments_must_agree_across_uses() {
        // The arguments are where the two disagree, as for `[[1], [true]]`.
        assert_eq!(
            only(&format!("{OPTION}[Option::Some(1), Option::Some(true)]")),
            pair("type mismatch: expected `{integer}`, found `Bool`", "Option::Some(true)")
        );
        assert_eq!(
            only("enum Either<A, B> { Left(A), Right(B) } let x: Either<Nat, Bool> = Either::Right(1); x"),
            pair("type mismatch: expected `Bool`, found `{integer}`", "Either::Right(1)")
        );
    }

    #[test]
    fn a_variant_is_reached_only_through_its_type() {
        assert_eq!(only(&format!("{OPTION}Some(1)")), pair("unbound variable `Some`", "Some"));
        assert_eq!(only(&format!("{OPTION}None")), pair("unbound variable `None`", "None"));
    }

    #[test]
    fn each_bad_declaration_is_refused_at_its_name() {
        assert_eq!(only("enum Tree { Leaf } enum Tree { Node } 0"), pair("the type `Tree` is declared twice", "Tree"));
        assert_eq!(only("enum List { Nil } 0"), pair("`List` is a built-in type and cannot be declared", "List"));
        assert_eq!(only("enum Void {} 0"), pair("`Void` declares no variants", "Void"));
        assert_eq!(only("enum _ { A } 0"), pair("`_` cannot name an enum", "_"));
        assert_eq!(only("enum _ {} 0"), pair("`_` cannot name an enum", "_"));
        assert_eq!(only("struct _ { x: Int } 0"), pair("`_` cannot name a struct", "_"));
        assert_eq!(only("enum Tree { Leaf, Leaf } 0"), pair("`Leaf` is declared twice in `Tree`", "Leaf"));
        assert_eq!(
            only("fn f() { enum E { A } 0 } f()"),
            pair("a type declaration must be at the top level of the program", "E")
        );
        assert_eq!(
            only("enum Box { B(_) } 0"),
            pair("a declaration writes each field's type; `_` cannot stand for one", "_")
        );
        assert_eq!(only("enum E<T, T> { A(T) } 0"), pair("type parameter `T` is declared twice", "T"));
        assert_eq!(
            only("enum E<Nat> { A } 0"),
            pair("`Nat` is a built-in type and cannot name a type parameter", "Nat")
        );
    }

    /// A compiled header writes `Unit` by name, so a source type of that name could not be read back.
    #[test]
    fn a_name_compiled_headers_reserve_is_refused() {
        assert_eq!(only("enum Unit { A } 0"), pair("`Unit` is reserved by compiled headers", "Unit"));
        assert_eq!(only("enum E<Unit> { A } 0"), pair("`Unit` is reserved by compiled headers", "Unit"));
    }

    #[test]
    fn each_bad_use_is_refused_where_it_is_written() {
        assert_eq!(only("Foo::A"), pair("unknown type `Foo`", "Foo"));
        assert_eq!(only("let x: Foo = 1; x"), pair("unknown type `Foo`", "Foo"));
        assert_eq!(only(&format!("{OPTION}Option::Nope")), pair("`Option` has no variant `Nope`", "Nope"));
        assert_eq!(
            only(&format!("{OPTION}Option::None(1)")),
            pair("variant `None` has no fields and cannot be called", "Option::None(1)")
        );
        assert_eq!(only("enum Tree { Leaf, Node(Tree<Nat>) } 0"), pair("`Tree` takes no type arguments", "Tree"));
        assert_eq!(
            only(&format!("{OPTION}let x: Option = Option::None; x")),
            pair("`Option` takes 1 type argument, found 0", "Option")
        );
        let arity = only(&format!("{OPTION}Option::Some(1, 2)"));
        assert!(arity.0.contains("argument"), "{arity:?}");
        // A declared type compares when what its fields hold does.
        assert_eq!(errors(&format!("{OPTION}Option::Some(1) == Option::Some(1)")), vec![]);
    }

    /// A comparison of declared types is refused for the first part no `==` compares, breadth first in
    /// declaration order, at the operator, and the part is named after a colon only when a declared type's
    /// fields hold it. Type checking alone: with declared types remembered by name, not arguments, `Nest`
    /// would pass the check and reach the lowering.
    #[test]
    fn a_declared_type_is_compared_by_what_its_fields_hold() {
        let option = |rest: &str| format!("{OPTION}{rest}");
        let refused = [
            (
                "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Const(1) == Op::Const(1)".to_string(),
                "cannot compare values of type `Op` with `==`: it holds a value of type `(Nat) -> Nat`",
                "Op::Const(1) == Op::Const(1)",
            ),
            (
                "enum Op { Inc(fn(Nat) -> Nat) } Op::Inc(|x| x) != Op::Inc(|x| x)".to_string(),
                "cannot compare values of type `Op` with `!=`: it holds a value of type `(Nat) -> Nat`",
                "Op::Inc(|x| x) != Op::Inc(|x| x)",
            ),
            (
                option("Option::Some({ let x = 1; }) == Option::None"),
                "cannot compare values of type `Option<Unit>` with `==`: it holds a value of type `Unit`",
                "Option::Some({ let x = 1; }) == Option::None",
            ),
            (
                option("fn f<T>(a: Option<T>, b: Option<T>) -> Bool { a == b } 0"),
                "cannot compare values of type `Option<T>` with `==`: it holds a value of type `T`",
                "a == b",
            ),
            // Breadth first: `Out`'s own function field before the one inside its `In`.
            (
                "struct In { f: fn(Nat) -> Nat } struct Out { i: In, g: fn(Bool) -> Bool } \
                 let o = Out { i: In { f: |x| x }, g: |b| b }; o == o"
                    .to_string(),
                "cannot compare values of type `Out` with `==`: it holds a value of type `(Bool) -> Bool`",
                "o == o",
            ),
            (
                "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } [[Op::Const(1)]] == []".to_string(),
                "cannot compare values of type `List<List<Op>>` with `==`: it holds a value of type `(Nat) -> Nat`",
                "[[Op::Const(1)]] == []",
            ),
            // Its arguments keep growing, so its fields never end.
            (
                "enum Nest<A> { End, More(A, Nest<(A, A)>) } Nest::More(1, Nest::End) == Nest::End".to_string(),
                "cannot compare values of type `Nest<Int>` with `==`: its fields exceed the type expansion limit",
                "Nest::More(1, Nest::End) == Nest::End",
            ),
            // Outside a declared type's fields the message stays as it was.
            (
                "fn f<T>(a: T, b: T) -> Bool { a == b } 0".to_string(),
                "cannot compare values of type `T` with `==`",
                "a == b",
            ),
            (
                "[|x: Nat| x] == []".to_string(),
                "cannot compare values of type `List<(Nat) -> Nat>` with `==`",
                "[|x: Nat| x] == []",
            ),
            // An operand type still open is an `Int`.
            (
                "enum E { A } fn same(a, b) { a == b } same(E::A, E::A)".to_string(),
                "type mismatch: expected `Int`, found `E`",
                "same(E::A, E::A)",
            ),
            // Ordering and joining stay refused.
            ("enum E { A } E::A < E::A".to_string(), "expected `Int`, found `E`", "E::A"),
            ("enum E { A } E::A + E::A".to_string(), "expected `Int`, found `E`", "E::A"),
            (
                "enum E { A } (|a, b| a < b)(E::A, E::A)".to_string(),
                "cannot order values of type `E` with `<`",
                "a < b",
            ),
        ];
        for (src, message, at) in &refused {
            assert_eq!(errors(src).first(), Some(&pair(message, at)), "{src}");
        }
        for src in [
            // No field holds a `T`, so a function type for it is no matter.
            "enum Tagged<T> { A, B(Nat) } let a: Tagged<fn(Nat) -> Nat> = Tagged::A; a == Tagged::B(1)".to_string(),
            "enum Tagged<T> { A, B(Nat) } fn same<T>(a: Tagged<T>, b: Tagged<T>) { a == b } same(Tagged::B(1), Tagged::B(2))"
                .to_string(),
            option("let o = Option::Some(Option::Some([1])); o == o"),
            "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [] }; t != t".to_string(),
            "enum Even { Z, S(Odd) } enum Odd { S(Even) } Even::Z == Even::Z".to_string(),
            option("match Option::Some(2) { o if o == Option::Some(2) => 1, _ => 0 }"),
        ] {
            assert_eq!(errors(&src), vec![], "{src}");
        }
    }

    // --- `String` joining and ordering, and methods shared by name ---

    /// The result type of `src`, shown, or the first error's message.
    fn typed(src: &str) -> Result<String, String> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        result_type(&prog.unwrap()).map(|t| crate::ty::show(&t)).map_err(|ds| ds[0].message.clone())
    }

    #[test]
    fn joining_and_ordering_type_by_the_known_operand() {
        assert_eq!(typed("\"a\" + \"b\""), Ok("String".into()));
        assert_eq!(typed("\"a\" < \"b\""), Ok("Bool".into()));
        assert_eq!(typed("'a' >= 'b'"), Ok("Bool".into()));
        assert_eq!(typed("|s| s + \"!\""), Ok("(String) -> String".into()));
        assert_eq!(typed("|c| 'a' <= c"), Ok("(Char) -> Bool".into()));
        assert_eq!(typed("let mut s = \"\"; s += \"a\"; s"), Ok("String".into()));
    }

    #[test]
    fn joining_or_ordering_mismatched_operands_names_the_known_type() {
        assert_eq!(typed("\"a\" + 'b'"), Err("expected `String`, found `Char`".into()));
        assert_eq!(typed("1 < \"b\""), Err("type mismatch: expected `String`, found `{integer}`".into()));
        assert_eq!(typed("'a' < 1"), Err("type mismatch: expected `Char`, found `{integer}`".into()));
        assert_eq!(typed("'a' + 'b'"), Err("expected `Int`, found `Char`".into()));
        assert_eq!(
            typed("let mut s = \"\"; s += 1; s"),
            Err("type mismatch: expected `String`, found `{integer}`".into())
        );
    }

    /// `fold`'s scheme already knows the accumulator is a `String` when the closure is checked.
    #[test]
    fn a_fold_joins_strings() {
        assert_eq!(typed("[\"1\", \"2\"].fold(\"\", |acc, s| acc + s)"), Ok("String".into()));
    }

    /// Two open operands defer to the end of checking, where nothing else has fixed them, so they
    /// default to `Int` as equality's do.
    #[test]
    fn an_unconstrained_addition_stays_on_ints() {
        assert_eq!(typed("fn add(a, b) { a + b } add"), Ok("(Int, Int) -> Int".into()));
        assert_eq!(typed("fn less(a, b) { a < b } less"), Ok("(Int, Int) -> Bool".into()));
    }

    #[test]
    fn a_deferred_operand_of_another_type_cannot_be_ordered_or_added() {
        assert_eq!(typed("(|a, b| a < b)([1], [2])"), Err("cannot order values of type `List<Int>` with `<`".into()));
        assert_eq!(typed("(|a, b| a + b)([1], [2])"), Err("cannot add values of type `List<Int>` with `+`".into()));
        assert_eq!(
            typed("(|a, b| { let mut x = a; x += b; x })(true, false)"),
            Err("cannot add values of type `Bool` with `+=`".into())
        );
        assert_eq!(typed("(|a, b| a < b)(\"1\", \"2\")"), Ok("Bool".into()));
    }

    #[test]
    fn a_string_operator_records_its_operand_type() {
        let src = "let mut s = \"a\" + \"b\"; s += \"c\"; s < \"d\"";
        let types = node_types(&parse(src).0.unwrap());
        let at = |part: &str| {
            let start = src.find(part).unwrap();
            types.get(&(Span::new(start, start + part.len()), TypedSite::Operands)).cloned()
        };
        assert_eq!(at("\"a\" + \"b\""), Some(Ty::String));
        assert_eq!(at("s += \"c\";"), Some(Ty::String));
        assert_eq!(at("s < \"d\""), Some(Ty::String));
        let ops: Vec<_> = node_types(&parse("1 + 2 < 3").0.unwrap())
            .into_iter()
            .filter(|((_, site), _)| *site == TypedSite::Operands)
            .map(|(_, ty)| ty)
            .collect();
        assert_eq!(ops, [Ty::Int, Ty::Int]);
    }

    #[test]
    fn a_shared_method_records_its_receiver() {
        let src = "([1].len(), \"ab\".len(), 3.to_string())";
        let types = node_types(&parse(src).0.unwrap());
        let receiver = |call: &str| {
            let start = src.find(call).unwrap();
            types.get(&(Span::new(start, start + call.len()), TypedSite::Receiver)).map(crate::ty::show)
        };
        assert_eq!(receiver("\"ab\".len()"), Some("String".into()));
        assert_eq!(receiver("[1].len()"), Some("List<Int>".into()));
        assert_eq!(receiver("3.to_string()"), Some("Int".into()));
        assert_eq!(typed(src), Ok("(Nat, Nat, String)".into()));
    }

    #[test]
    fn a_shared_method_needs_its_receiver_known() {
        assert_eq!(
            typed("let f = |s| s.len(); 1"),
            Err("the type of this value must be known here to call `len`; add a type annotation".into())
        );
        assert_eq!(typed("3.len()"), Err("no method `len` on `{integer}`".into()));
        assert_eq!(typed("let f = |s: String| s.len(); f"), Ok("(String) -> Nat".into()));
        assert_eq!(typed("fn len(s) { 7 } \"12\".len()"), Ok("Int".into()));
    }

    /// Each part a `return` may leave unread has its type recorded, and a tuple around one does not: a
    /// tuple's type holds every type under it, so recording one for each level would double the total
    /// four times over where the program doubles.
    #[test]
    fn nested_parts_before_an_exit_record_types_in_proportion_to_the_program() {
        fn nodes(ty: &Ty) -> usize {
            1 + match ty {
                Ty::List(t) => nodes(t),
                Ty::Tuple(ps) | Ty::Named(_, ps) => ps.iter().map(nodes).sum(),
                _ => 0,
            }
        }
        let recorded = |levels: usize| {
            let nested = (0..levels).fold("(return 7)".to_string(), |inner, _| format!("(id(1), {inner})"));
            let src = format!("fn id(a) {{ a }} fn f() -> Nat {{ let t = {nested}; 0 }} f()");
            let types = node_types(&parse(&src).0.unwrap());
            let values = types.iter().filter(|((_, site), _)| *site == TypedSite::Value);
            (values.clone().count(), values.map(|(_, ty)| nodes(ty)).sum::<usize>())
        };
        let (few, small) = recorded(40);
        let (many, large) = recorded(80);
        assert!(few > 40, "each `id(1)` has its type recorded, not {few} in all");
        assert!(many <= 2 * few && large <= 2 * small, "{few} types of {small} nodes, then {many} of {large}");
    }

    thread_local! {
        /// How many type nodes `Infer::clone_resolved` has copied and `Infer::walk_free_vars` read on this thread.
        pub(super) static RESOLVED_NODES: Cell<usize> = const { Cell::new(0) };
    }

    /// Parts nested in parts, a `return` at every level, each recorded with the type of all the parts under it:
    /// the types grow with the square of the depth, and resolving them should cost no more. Resolving a type
    /// again at each of its levels, as `free_vars` would if it resolved as it went, costs the cube.
    #[test]
    fn resolving_the_recorded_types_costs_what_their_size_does() {
        let work = |levels: usize| {
            let nested = (0..levels).fold("(return 7)".to_string(), |inner, _| format!("({inner}, return 7)"));
            let src = format!("fn f() -> Nat {{ let t = {nested}; 0 }} f()");
            let program = parse(&src).0.unwrap();
            RESOLVED_NODES.with(|n| n.set(0));
            let _ = node_types(&program);
            RESOLVED_NODES.with(Cell::get)
        };
        let (small, large) = (work(40), work(80));
        assert!(large <= 5 * small, "{small} type nodes resolved at 40 levels, {large} at 80");
    }

    /// Generalizing a `let` reads the types in scope where they stand, and only those a binding has
    /// reached since they were last read. Copying each to find its variables would cost a program of `n`
    /// bindings `n` copies at every one of them, of types as deep as they have grown.
    #[test]
    fn a_let_reads_no_type_in_scope_but_its_own_again() {
        let work = |src: &str| {
            let program = parse(src).0.unwrap();
            RESOLVED_NODES.with(|n| n.set(0));
            assert_eq!(typecheck(&program), Vec::new());
            RESOLVED_NODES.with(Cell::get)
        };
        let flat = |n: usize| work(&(0..n).map(|i| format!("let _x{i} = {i}; ")).collect::<String>());
        let (small, large) = (flat(200), flat(400));
        assert!(large <= 2 * small + 16, "{small} type nodes read for 200 bindings, {large} for 400");
        let nested = |n: usize| {
            work(&(1..n).fold("let _a0 = 1; ".to_string(), |src, i| format!("{src}let _a{i} = [_a{}]; ", i - 1)))
        };
        let (small, large) = (nested(40), nested(80));
        assert!(large <= 4 * small + 64, "{small} type nodes resolved at 40 levels, {large} at 80");
    }

    #[test]
    fn integer_literal_inference_and_defaulting() {
        assert_eq!(typed("let x = 5; x"), Ok("Int".into()));
        assert_eq!(typed("let x: Nat = 5; x"), Ok("Nat".into()));
        assert_eq!(typed("let xs = [1]; let mut i = 0; while i < xs.len() { i += 1; } i"), Ok("Nat".into()));
        assert!(typed("let x = 5; let a: Nat = x; let b: Int = x; (a, b)").is_err());
        let b_err = typed("let b: Bool = 5; b").unwrap_err();
        assert!(b_err.contains("found `{integer}`"), "got: {b_err}");
        let id_err = typed("fn id<T>(x: T) -> T { 1 } 0").unwrap_err();
        assert!(id_err.contains("found `{integer}`"), "got: {id_err}");
        let oor_err = typed("let x = 9223372036854775808; x").unwrap_err();
        assert!(oor_err.contains("out of range"), "got: {oor_err}");
        assert_eq!(typed("let x: Nat = 9223372036854775808; x"), Ok("Nat".into()));
        assert_eq!(typed("let x = -9223372036854775808; x"), Ok("Int".into()));
    }

    #[test]
    fn a_literal_out_of_range_names_the_type_as_its_language_does() {
        let cases = [
            (Language::Redextape, "9223372036854775808", "9223372036854775808", "Int"),
            (Language::C, "int main() { return 9223372036854775808; }", "9223372036854775808", "int"),
            (Language::C, "int main() { return -9223372036854775809; }", "-9223372036854775809", "int"),
            (
                Language::C,
                "int main() { switch (1) { case 9223372036854775808: return 0; default: return 1; } }",
                "9223372036854775808",
                "int",
            ),
            (Language::Ml, "let main = 9223372036854775808", "9223372036854775808", "int"),
            (Language::Ml, "let main = -9223372036854775809", "-9223372036854775809", "int"),
            (Language::Ml, "let main = match 1 with 9223372036854775808 -> 0 | _ -> 1", "9223372036854775808", "int"),
        ];
        let want = cases.map(|(_, _, n, ty)| vec![format!("integer literal `{n}` is out of range for `{ty}`")]);
        let got = cases.map(|(language, src, ..)| {
            let (prog, ds) = language.parse(src, crate::language::ParseFor::Run);
            assert!(ds.is_empty(), "{src}: {ds:?}");
            typecheck(&prog.expect("parses")).into_iter().map(|d| d.message).collect::<Vec<_>>()
        });
        assert_eq!(got, want);
    }

    #[test]
    fn deferred_methods_and_ranges() {
        assert_eq!(typed("let n: Nat = [1, 2, 3].sum(); n"), Ok("Nat".into()));
        assert_eq!(typed("fn f(xs) { xs.sum() } f"), Ok("(List<Int>) -> Int".into()));
        assert_eq!(
            typed("fn total(xss) { xss.map(|xs| xs.sum()).sum() } total"),
            Ok("(List<List<Int>>) -> Int".into())
        );
        assert_eq!(typed("let xs = [1]; xs.len() + (0..(match 0 { _ => 2 })).sum()"), Ok("Nat".into()));
        assert_eq!(typed("-3..=3"), Ok("List<Int>".into()));
        assert_eq!(typed("let xs = [1]; 0..xs.len()"), Ok("List<Nat>".into()));
    }

    #[test]
    fn ml_integer_mismatch_does_not_quote_integer() {
        let (prog, ds) =
            Language::Ml.parse("let f (x : bool) = x = 1\nlet main = f true\n", crate::language::ParseFor::Run);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let err = result_type(&prog.unwrap()).unwrap_err();
        let msg = &err[0].message;
        assert!(msg.contains("{integer}"), "got: {msg}");
        assert!(!msg.contains("'{integer}"), "got: {msg}");
    }
}
