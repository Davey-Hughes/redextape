//! Exhaustiveness and reachability for `match` arms and `let` patterns, by Maranget's usefulness
//! ("Warnings for pattern matching", 2007), with one witness for a miss.
//!
//! The checker reads no types. A constructor names its own signature: `true` and `false` make up
//! `Bool`, a tuple of `n` parts is the only constructor of its type, `[]` and a cons make up a list,
//! and an `enum`'s variants, in declaration order, make up that `enum`; a `struct` is the only
//! constructor of its type, with its fields in declaration order. Integer, Char and String literals
//! have infinite signatures, so a column of them is complete only with a `_`, or, for numbers, with
//! ranges that hold every `Int` or every `Nat` between them.
//!
//! A range pattern stands for each number or character from its first to its last. Asked about one, or
//! about a complete column of them, the checker cuts the column where an interval starts and one past
//! where it ends: the values of a piece all match the same rows, so each piece is asked about as one
//! constructor. Without types, numbers are complete at `[i64::MIN, i64::MAX]` or `[0, u64::MAX]`: an
//! `Int` column that types cleanly has no end above `i64::MAX`, and a `Nat` one no negative end. Ranges
//! never complete `Char`, since `char(n)` makes one of any number.
//!
//! Typeck reports what `check` found only once a `match`'s arms typed cleanly, so a reported column
//! holds constructors of one type; before then a column may mix types, and the result is dropped.
//!
//! What a variant or struct pattern names comes from `Sums`, the program's accepted declarations,
//! which every caller builds the same way. An arm whose path names no declared variant, or gives it the
//! wrong number of fields, or a struct pattern that names no declared struct or misnames its fields, is
//! typeck's to refuse: until it is fixed the arm covers nothing and is never
//! reported unreachable, wherever coverage is asked, on an editor's half-written buffer too.
//!
//! Recursion here is per pattern node, so `check` and `check_pattern` refuse a pattern of more than
//! `MAX_PATTERN_NODES` nodes, and usefulness stops past `MAX_USEFULNESS_DEPTH` levels, since arms nesting deep in
//! different parts add up, and after `MAX_USEFULNESS_STEPS` steps: 64 parts of `true | false` would
//! otherwise be 2^64 rows. `lower` and `nodes` recurse into a `name @` too, which is no node: the parser
//! counts each against its depth limit.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::ast::{MatchArm, Pattern, PatternKind, Program, RangeEnd, RangeValue, Stmt};
use crate::language::Language;

/// The most checker nodes one arm may lower to. Each literal, range, binding, `_`, tuple, list item, list
/// end, variant, struct and alternative group is a node; a list item and a variant's or struct's field are
/// two each (the cell that holds it and itself), so each level of nesting costs at least two. A field a
/// struct pattern's `..` leaves out lowers to a `_` in its cell, two more. A name for the whole of a
/// pattern costs none.
pub const MAX_PATTERN_NODES: usize = 256;

/// A variant and its fields must fit even when every field is a single wildcard.
pub(crate) const MAX_VARIANT_PATTERN_FIELDS: usize = (MAX_PATTERN_NODES - 1) / 2;

/// The most steps one `match`'s check may cost: a usefulness call is one step and one per row it
/// copies, and an or-pattern expansion is one per alternative.
pub const MAX_USEFULNESS_STEPS: usize = 100_000;

/// The deepest usefulness may recurse. One arm's nodes bound the depth its own check reaches, but
/// arms that nest deep in different parts add up to a deeper check than any one arm, so the depth has
/// a cap of its own: a little over one arm's worth, which a 512 KiB stack holds in a debug build.
pub const MAX_USEFULNESS_DEPTH: usize = MAX_PATTERN_NODES + 32;

/// A declared `enum` as the checker sees it: its name and each variant's name and field count, in
/// declaration order, which is the order a witness tries them and the variant's tag in Core.
#[derive(Debug)]
pub struct SumSig {
    pub name: String,
    pub variants: Vec<(String, usize)>,
}

/// One program declares one type of a name, so the name is the type's identity.
impl PartialEq for SumSig {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for SumSig {}

impl std::hash::Hash for SumSig {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

/// A declared `struct` as the checker sees it: its name and its fields' names, in declaration order,
/// which is the order a witness writes them and each field's slot in Core.
#[derive(Debug)]
pub struct RecordSig {
    pub name: String,
    pub fields: Vec<String>,
}

/// One program declares one type of a name, so the name is the type's identity.
impl PartialEq for RecordSig {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for RecordSig {}

impl std::hash::Hash for RecordSig {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

/// The `enum`s and `struct`s a program declares, by name: what a variant pattern's path and a struct
/// pattern's name refer to, for every coverage question and for desugar's tags and slots, so they all
/// agree on one table.
#[derive(Clone, Debug, Default)]
pub struct Sums {
    sums: HashMap<String, Arc<SumSig>>,
    records: HashMap<String, Arc<RecordSig>>,
}

impl Sums {
    /// The program's top-level `enum`s and `struct`s, as `typeck::declare` accepts them: not a built-in
    /// or header type's name, not a name declared before, an `enum` with at least one variant, and each
    /// variant or field at its first declaration. A refused declaration declares nothing here either, and a
    /// type alias takes its name from a later one though it declares neither, unless it is redextape's `_`,
    /// which is refused.
    /// The library's types the program does not declare at its top level come first, as in `declare`.
    #[must_use]
    pub fn of(program: &Program) -> Sums {
        let mut sums = HashMap::new();
        let mut records = HashMap::new();
        let mut declared: HashSet<&str> = HashSet::new();
        let library = crate::library::types_for(program).map(|t| &t.stmt);
        for stmt in library.chain(&program.block.stmts) {
            let (name, variants, fields) = match stmt {
                Stmt::SumType { name, variants, .. } => (name, Some(variants), None),
                Stmt::RecordType { name, fields, .. } => (name, None, Some(fields)),
                Stmt::TypeAlias { name, .. } if program.language != Language::Redextape || name != "_" => {
                    (name, None, None)
                }
                _ => continue,
            };
            let refused = crate::prelude::BUILTIN_TYPES.iter().any(|(b, _)| b == name)
                || crate::ty::HEADER_TYPE_NAMES.contains(&name.as_str())
                || declared.contains(name.as_str())
                || variants.is_some_and(Vec::is_empty);
            if refused {
                continue;
            }
            declared.insert(name);
            if let Some(fields) = fields {
                let mut sig = RecordSig { name: name.clone(), fields: Vec::new() };
                let mut names: HashSet<&str> = HashSet::new();
                for f in fields {
                    if names.insert(&f.name) {
                        sig.fields.push(f.name.clone());
                    }
                }
                records.insert(name.clone(), Arc::new(sig));
            }
            let Some(variants) = variants else { continue };
            let mut sig = SumSig { name: name.clone(), variants: Vec::new() };
            let mut names: HashSet<&str> = HashSet::new();
            for v in variants {
                if names.insert(&v.name) {
                    sig.variants.push((v.name.clone(), v.fields.len()));
                }
            }
            sums.insert(name.clone(), Arc::new(sig));
        }
        Sums { sums, records }
    }

    /// The declared `enum` named `ty`.
    #[must_use]
    pub fn get(&self, ty: &str) -> Option<&Arc<SumSig>> {
        self.sums.get(ty)
    }

    /// The declared `struct` named `ty`.
    #[must_use]
    pub fn record(&self, ty: &str) -> Option<&Arc<RecordSig>> {
        self.records.get(ty)
    }

    /// `ty::variant` as a constructor, with its field count, or `None` when no declaration answers it.
    #[must_use]
    pub fn variant(&self, ty: &str, variant: &str) -> Option<(Ctor, usize)> {
        let sum = self.sums.get(ty)?;
        let index = sum.variants.iter().position(|(n, _)| n == variant)?;
        Some((Ctor::Variant(Arc::clone(sum), index), sum.variants[index].1))
    }
}

/// A constructor of a checked type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ctor {
    Bool(bool),
    Num(i128),
    Char(char),
    /// Any one number or character of a range pattern, or of a piece of a column of them. Boxed, since
    /// `lower` and usefulness hold several `Pat`s in each frame of a deep recursion.
    Range(Box<Interval>),
    Str(String),
    /// A tuple of this many parts.
    Tuple(usize),
    /// `[]`.
    Nil,
    /// A list's first item and its rest.
    Cons,
    /// The variant at this index of a declared `enum`.
    Variant(Arc<SumSig>, usize),
    /// A value of a declared `struct`, its fields in declaration order.
    Record(Arc<RecordSig>),
}

/// Every number from `lo` to `hi`, or every character with a code point there; `lo <= hi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interval {
    pub chars: bool,
    pub lo: i128,
    pub hi: i128,
}

/// Every `Int`.
static INTS: Interval = Interval { chars: false, lo: i64::MIN as i128, hi: i64::MAX as i128 };

/// Every `Nat`.
static NATS: Interval = Interval { chars: false, lo: 0, hi: u64::MAX as i128 };

impl Interval {
    fn holds(self, other: Interval) -> bool {
        self.chars == other.chars && self.lo <= other.lo && other.hi <= self.hi
    }

    /// One value of the interval, as a witness spells it: a number, the nearest to 0, or `_` for a
    /// character.
    fn witness(self) -> Pat {
        if self.chars { Pat::Wild } else { Pat::Ctor(Ctor::Num(0.clamp(self.lo, self.hi)), Vec::new()) }
    }
}

impl Ctor {
    /// The values of a number, a character or a range of either; `None` for any other constructor.
    fn interval(&self) -> Option<Interval> {
        match self {
            Ctor::Num(n) => Some(Interval { chars: false, lo: *n, hi: *n }),
            Ctor::Char(c) => {
                let code = i128::from(u32::from(*c));
                Some(Interval { chars: true, lo: code, hi: code })
            }
            Ctor::Range(i) => Some(**i),
            _ => None,
        }
    }

    /// Whether a pattern headed by this constructor can match a value `other` makes. `other` is one
    /// constructor or one piece of a cut column, so an interval holds all of it or none.
    fn matches(&self, other: &Ctor) -> bool {
        match (self.interval(), other.interval()) {
            (Some(own), Some(asked)) => own.holds(asked),
            _ => self == other,
        }
    }

    /// How many fields the constructor has.
    #[must_use]
    pub fn arity(&self) -> usize {
        match self {
            Ctor::Bool(_) | Ctor::Num(_) | Ctor::Char(_) | Ctor::Range(_) | Ctor::Str(_) | Ctor::Nil => 0,
            Ctor::Tuple(n) => *n,
            Ctor::Cons => 2,
            Ctor::Variant(sum, i) => sum.variants[*i].1,
            Ctor::Record(rec) => rec.fields.len(),
        }
    }

    /// Every constructor of this one's type, in the order a witness tries them; `None` when the type
    /// has infinitely many.
    #[must_use]
    pub fn signature(&self) -> Option<Vec<Ctor>> {
        match self {
            Ctor::Bool(_) => Some(vec![Ctor::Bool(false), Ctor::Bool(true)]),
            Ctor::Tuple(n) => Some(vec![Ctor::Tuple(*n)]),
            Ctor::Nil | Ctor::Cons => Some(vec![Ctor::Nil, Ctor::Cons]),
            Ctor::Variant(sum, _) => Some((0..sum.variants.len()).map(|i| Ctor::Variant(Arc::clone(sum), i)).collect()),
            Ctor::Record(rec) => Some(vec![Ctor::Record(Arc::clone(rec))]),
            Ctor::Num(_) | Ctor::Char(_) | Ctor::Range(_) | Ctor::Str(_) => None,
        }
    }
}

/// A pattern as the checker sees it: names are wildcards, and a list is a chain of cons cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pat {
    /// `_`, a name, or a list's `..` rest.
    Wild,
    Ctor(Ctor, Vec<Pat>),
    /// Alternatives, two or more.
    Or(Vec<Pat>),
}

/// Why a check gave up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// The arm at this index lowers to more than `MAX_PATTERN_NODES` nodes.
    TooLarge(usize),
    /// Usefulness exceeded its step or depth budget, or the witness exceeds `MAX_PATTERN_NODES`.
    TooComplex,
}

impl Limit {
    /// The message a diagnostic carries.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Limit::TooLarge(_) => "pattern too large to check",
            Limit::TooComplex => "this `match` is too complex to check",
        }
    }
}

/// What `check` found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The first value no unguarded arm covers, as a pattern each language spells its own way, when
    /// the arms miss one.
    pub missing: Option<Pat>,
    /// The indices of arms no earlier unguarded arm leaves anything for.
    pub unreachable: Vec<usize>,
}

impl Report {
    pub(crate) fn is_reachable(&self, index: usize) -> bool {
        self.unreachable.binary_search(&index).is_err()
    }

    pub(crate) fn reachable_arms<'a>(&self, arms: &'a [MatchArm]) -> impl Iterator<Item = &'a MatchArm> {
        arms.iter().enumerate().filter(|(i, _)| self.is_reachable(*i)).map(|(_, arm)| arm)
    }
}

pub(crate) fn check_arms(arms: &[MatchArm], sums: &Sums) -> Result<Report, Limit> {
    let patterns: Vec<_> = arms.iter().map(|arm| (&arm.pattern, arm.guard.is_some())).collect();
    check(&patterns, sums)
}

/// How many checker nodes `p` lowers to, saturating. Recursion is bounded by the parser's depth limit,
/// which counts each nested pattern; a list's items are iterated. Only `sums` knows how many fields a
/// struct pattern's `..` leaves out.
fn nodes(p: &Pattern, sums: &Sums) -> usize {
    match &p.kind {
        PatternKind::Wildcard
        | PatternKind::Binding(_)
        | PatternKind::Nat(_)
        | PatternKind::Int(_)
        | PatternKind::IntConst { .. }
        | PatternKind::Bool(_)
        | PatternKind::Char(_)
        | PatternKind::Str(_)
        | PatternKind::Range { .. }
        | PatternKind::Variant { fields: None, .. } => 1,
        PatternKind::Tuple(parts) => parts.iter().fold(1usize, |n, q| n.saturating_add(nodes(q, sums))),
        PatternKind::List { items, .. } | PatternKind::Variant { fields: Some(items), .. } => {
            items.iter().fold(1usize, |n, q| n.saturating_add(1).saturating_add(nodes(q, sums)))
        }
        PatternKind::Or(alternatives) => alternatives.iter().fold(1usize, |n, q| n.saturating_add(nodes(q, sums))),
        PatternKind::Record { name, fields, rest, .. } => {
            let left_out = match (rest, sums.record(name)) {
                (Some(_), Some(rec)) => rec.fields.len().saturating_sub(fields.len()),
                _ => 0,
            };
            let start = left_out.saturating_mul(2).saturating_add(1);
            fields.iter().fold(start, |n, f| n.saturating_add(1).saturating_add(nodes(&f.pattern, sums)))
        }
        PatternKind::As { pattern, .. } => nodes(pattern, sums),
    }
}

/// `p` as the checker's `Pat`. A list `[a, b]` is `Cons(a, Cons(b, Nil))`, and `[a, ..]` ends in `Wild`.
/// A struct pattern takes its fields in declaration order, a `_` for each one a `..` leaves out.
/// `None` when a variant path in it names nothing `sums` declares or gives the wrong number of fields,
/// or a struct pattern names no declared struct, names a field it lacks or twice, or leaves one out
/// without `..`, or a range is empty.
#[must_use]
pub fn lower(p: &Pattern, sums: &Sums) -> Option<Pat> {
    // A loop, not `collect`: its adapters cost a debug build a dozen frames for each level a pattern
    // nests, which `a_deep_256_node_arm_compiles_on_a_small_stack` holds to a small stack.
    let all = |ps: &[Pattern]| {
        let mut out = Vec::with_capacity(ps.len());
        for q in ps {
            out.push(lower(q, sums)?);
        }
        Some(out)
    };
    Some(match &p.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => Pat::Wild,
        PatternKind::Nat(n) => Pat::Ctor(Ctor::Num(i128::from(*n)), Vec::new()),
        PatternKind::Int(n) | PatternKind::IntConst { value: n, .. } => {
            Pat::Ctor(Ctor::Num(i128::from(*n)), Vec::new())
        }
        PatternKind::Bool(b) => Pat::Ctor(Ctor::Bool(*b), Vec::new()),
        PatternKind::Char(c) => Pat::Ctor(Ctor::Char(*c), Vec::new()),
        PatternKind::Str(chars) => Pat::Ctor(Ctor::Str(chars.iter().map(|(c, _)| *c).collect()), Vec::new()),
        PatternKind::Range { start, end, inclusive } => lower_range(*start, *end, *inclusive)?,
        PatternKind::Tuple(parts) => Pat::Ctor(Ctor::Tuple(parts.len()), all(parts)?),
        PatternKind::List { items, tail } => {
            let end = if tail.is_some() { Pat::Wild } else { Pat::Ctor(Ctor::Nil, Vec::new()) };
            let items = all(items)?;
            items.into_iter().rev().fold(end, |rest, item| Pat::Ctor(Ctor::Cons, vec![item, rest]))
        }
        PatternKind::Or(alternatives) => Pat::Or(all(alternatives)?),
        // The name binds the whole value, which matches as the pattern does.
        PatternKind::As { pattern, .. } => lower(pattern, sums)?,
        PatternKind::Variant { ty, variant, fields, .. } => {
            let (ctor, arity) = sums.variant(ty, variant)?;
            let fields = all(fields.as_deref().unwrap_or_default())?;
            if fields.len() != arity {
                return None;
            }
            Pat::Ctor(ctor, fields)
        }
        PatternKind::Record { name, fields, rest, .. } => {
            let rec = sums.record(name)?;
            let mut ordered: Vec<Option<Pat>> = vec![None; rec.fields.len()];
            for f in fields {
                let slot = ordered.get_mut(rec.fields.iter().position(|n| *n == f.name)?)?;
                if slot.is_some() {
                    return None;
                }
                *slot = Some(lower(&f.pattern, sums)?);
            }
            let ordered = ordered
                .into_iter()
                .map(|f| f.or_else(|| rest.is_some().then_some(Pat::Wild)))
                .collect::<Option<Vec<_>>>()?;
            Pat::Ctor(Ctor::Record(Arc::clone(rec)), ordered)
        }
    })
}

/// A range pattern as the checker's `Pat`, or `None` for an empty one, which the parser refuses. Out of
/// `lower`'s frame, which nested patterns stack once per level.
#[inline(never)]
fn lower_range(start: RangeEnd, end: RangeEnd, inclusive: bool) -> Option<Pat> {
    let chars = matches!(start.value, RangeValue::Char(_));
    let (lo, hi) = (start.position(), end.position() - i128::from(!inclusive));
    (lo <= hi).then(|| Pat::Ctor(Ctor::Range(Box::new(Interval { chars, lo, hi })), Vec::new()))
}

/// Check a `match`'s arms, each with whether it has a guard. A guarded arm covers nothing, but is
/// itself unreachable when earlier unguarded arms leave nothing for it. An arm `lower` refuses covers
/// nothing and is not reported.
///
/// # Errors
///
/// `Limit::TooLarge` with the arm's index when an arm's pattern has more than `MAX_PATTERN_NODES`
/// nodes, and `Limit::TooComplex` when the check or its witness exceeds a budget.
pub fn check(arms: &[(&Pattern, bool)], sums: &Sums) -> Result<Report, Limit> {
    let mut lowered = Vec::with_capacity(arms.len());
    for (i, (p, guarded)) in arms.iter().enumerate() {
        if nodes(p, sums) > MAX_PATTERN_NODES {
            return Err(Limit::TooLarge(i));
        }
        lowered.push((lower(p, sums), *guarded));
    }
    let mut checker = Checker { steps: 0, depth: 0, witness: false };
    let mut report = Report::default();
    let mut rows: Vec<Vec<&Pat>> = Vec::new();
    let mut heads = Heads::default();
    for (i, (p, guarded)) in lowered.iter().enumerate() {
        let Some(p) = p else { continue };
        if !checker.reachable(&rows, &heads, p)? {
            report.unreachable.push(i);
        } else if !guarded {
            // Split here, once: `useful` would split a row again for each alternative of a later arm.
            let mut pending = vec![p];
            while let Some(p) = pending.pop() {
                if let Pat::Or(alternatives) = p {
                    pending.extend(alternatives.iter().rev());
                } else {
                    rows.push(vec![p]);
                    heads.push(p);
                }
            }
        }
    }
    report.missing = checker.missing_pattern(&rows)?;
    Ok(report)
}

/// Check one pattern that must match every value, a `let`'s, a `for`'s or a parameter's: the first
/// value it misses, as a pattern its language spells, if any.
///
/// # Errors
///
/// `Limit::TooLarge(0)` when the pattern has more than `MAX_PATTERN_NODES` nodes, and
/// `Limit::TooComplex` when the check or its witness exceeds a budget.
pub fn check_pattern(p: &Pattern, sums: &Sums) -> Result<Option<Pat>, Limit> {
    if nodes(p, sums) > MAX_PATTERN_NODES {
        return Err(Limit::TooLarge(0));
    }
    // A pattern `lower` refuses is typeck's to report; there is no other miss to name.
    let Some(p) = lower(p, sums) else { return Ok(None) };
    let mut checker = Checker { steps: 0, depth: 0, witness: false };
    checker.missing_pattern(&[vec![&p]])
}

/// Count the whole assembled witness by the same rules as a written pattern. The list's extra
/// nodes are already represented by cons cells; variant field cells are implicit.
fn check_witness_size(witness: &Pat) -> Result<(), Limit> {
    let mut remaining = MAX_PATTERN_NODES;
    let mut pending = vec![witness];
    while let Some(pat) = pending.pop() {
        let (parts, cells): (&[Pat], usize) = match pat {
            Pat::Ctor(Ctor::Variant(..) | Ctor::Record(_), fields) => (fields, fields.len()),
            Pat::Ctor(_, fields) | Pat::Or(fields) => (fields, 0),
            Pat::Wild => (&[], 0),
        };
        remaining = remaining.checked_sub(1 + cells).ok_or(Limit::TooComplex)?;
        pending.extend(parts);
    }
    Ok(())
}

static WILD: Pat = Pat::Wild;

/// The rows of a one-column matrix, their alternatives split, by what heads each and numbered in that
/// order: the rows a constructor heading a new arm can share a value with, found without reading the
/// others.
#[derive(Default)]
struct Heads<'p> {
    len: usize,
    /// All but the ranges, each of which can match more than the one constructor it is.
    ctors: HashMap<&'p Ctor, Vec<(usize, &'p [Pat])>>,
    ranges: Vec<Interval>,
    wild: Vec<usize>,
}

impl<'p> Heads<'p> {
    fn push(&mut self, p: &'p Pat) {
        match p {
            Pat::Ctor(Ctor::Range(range), _) => self.ranges.push(**range),
            Pat::Ctor(c, fields) => self.ctors.entry(c).or_default().push((self.len, fields)),
            Pat::Wild => self.wild.push(self.len),
            Pat::Or(_) => {}
        }
        self.len += 1;
    }

    /// What `specialize` makes of the rows for `c`, which is no range: in their order, but for the ranges that hold
    /// a number or a character, whose rows have no column left to tell them apart.
    fn specialize(&self, c: &Ctor) -> Vec<Vec<&'p Pat>> {
        let same = self.ctors.get(c).map_or(&[][..], Vec::as_slice);
        let mut wild = self.wild.iter().peekable();
        let mut out: Vec<Vec<&Pat>> = Vec::with_capacity(same.len() + self.wild.len());
        for (at, fields) in same {
            while wild.next_if(|w| *w < at).is_some() {
                out.push(vec![&WILD; c.arity()]);
            }
            out.push(fields.iter().collect());
        }
        out.extend(wild.map(|_| vec![&WILD; c.arity()]));
        if let Some(own) = c.interval() {
            out.extend(self.ranges.iter().filter(|range| range.holds(own)).map(|_| Vec::new()));
        }
        out
    }
}

struct Checker {
    steps: usize,
    depth: usize,
    /// Arm reachability needs only existence; only the final exhaustiveness query prints a witness.
    witness: bool,
}

impl Checker {
    fn missing_pattern(&mut self, rows: &[Vec<&Pat>]) -> Result<Option<Pat>, Limit> {
        self.witness = true;
        let missing = self.useful(rows, &[&WILD])?.and_then(|w| w.into_iter().next());
        if let Some(witness) = &missing {
            check_witness_size(witness)?;
        }
        Ok(missing)
    }

    fn step(&mut self, n: usize) -> Result<(), Limit> {
        self.steps = self.steps.saturating_add(n);
        if self.steps > MAX_USEFULNESS_STEPS { Err(Limit::TooComplex) } else { Ok(()) }
    }

    /// Whether `p`, a new arm, matches a value that no row of `rows` does: `useful` of the one column,
    /// with a constructor asking `heads`, which are `rows`', for the rows it specializes to. It then
    /// costs a step, those rows and, for a number or a character, one for each range, not every row, so a
    /// long `match` of literals stays within the budget.
    fn reachable(&mut self, rows: &[Vec<&Pat>], heads: &Heads<'_>, p: &Pat) -> Result<bool, Limit> {
        match p {
            Pat::Wild | Pat::Ctor(Ctor::Range(_), _) => Ok(self.useful(rows, &[p])?.is_some()),
            _ if rows.is_empty() => Ok(self.useful(rows, &[p])?.is_some()),
            Pat::Ctor(c, fields) => {
                self.enter()?;
                if c.interval().is_some() {
                    self.step(heads.ranges.len())?;
                }
                let q: Vec<&Pat> = fields.iter().collect();
                let found = self.useful(&heads.specialize(c), &q);
                self.depth -= 1;
                Ok(found?.is_some())
            }
            Pat::Or(alternatives) => {
                self.enter()?;
                let mut found = Ok(false);
                for alt in alternatives {
                    found = self.reachable(rows, heads, alt);
                    if !matches!(found, Ok(false)) {
                        break;
                    }
                }
                self.depth -= 1;
                found
            }
        }
    }

    /// One step and one level, as a call of `useful` takes before it reads its rows.
    fn enter(&mut self) -> Result<(), Limit> {
        self.step(1)?;
        if self.depth == MAX_USEFULNESS_DEPTH {
            return Err(Limit::TooComplex);
        }
        self.depth += 1;
        Ok(())
    }

    /// Is there a value `q` matches that no row does? Returns one such value, a pattern per column.
    ///
    /// Recursion here is one level per pattern node, so each case is a function of its own: a level's
    /// frame holds only the case it took, which is what lets `MAX_PATTERN_NODES` levels fit a small stack.
    fn useful(&mut self, rows: &[Vec<&Pat>], q: &[&Pat]) -> Result<Option<Vec<Pat>>, Limit> {
        // A call copies every row, so it costs one step and one per row.
        self.step(1 + rows.len())?;
        if rows.is_empty() {
            // Nothing covers anything: `q` itself is the witness, taking each alternative's first.
            return Ok(Some(q.iter().map(|p| instance(p)).collect()));
        }
        let Some((&head, rest)) = q.split_first() else { return Ok(None) };
        if self.depth == MAX_USEFULNESS_DEPTH {
            return Err(Limit::TooComplex);
        }
        self.depth += 1;
        let rows = self.expand(rows)?;
        let found = match head {
            Pat::Or(alternatives) => self.useful_or(&rows, alternatives, rest),
            Pat::Ctor(Ctor::Range(range), _) => self.useful_pieces(&rows, range, rest),
            Pat::Ctor(c, fields) => self.useful_ctor(&rows, c, fields, rest),
            Pat::Wild => self.useful_wild(&rows, rest),
        };
        self.depth -= 1;
        found
    }

    /// The rows with alternatives in their first column split into a row each, here and nowhere earlier.
    fn expand<'p>(&mut self, rows: &[Vec<&'p Pat>]) -> Result<Vec<Vec<&'p Pat>>, Limit> {
        let mut expanded: Vec<Vec<&Pat>> = Vec::with_capacity(rows.len());
        for row in rows {
            let mut pending = vec![row.clone()];
            while let Some(r) = pending.pop() {
                if let Some(Pat::Or(alternatives)) = r.first() {
                    self.step(alternatives.len())?;
                    for alt in alternatives.iter().rev() {
                        let mut split = r.clone();
                        split[0] = alt;
                        pending.push(split);
                    }
                } else {
                    expanded.push(r);
                }
            }
        }
        Ok(expanded)
    }

    fn useful_or(
        &mut self,
        rows: &[Vec<&Pat>],
        alternatives: &[Pat],
        rest: &[&Pat],
    ) -> Result<Option<Vec<Pat>>, Limit> {
        for alt in alternatives {
            let mut q = Vec::with_capacity(rest.len() + 1);
            q.push(alt);
            q.extend_from_slice(rest);
            if let Some(w) = self.useful(rows, &q)? {
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    fn useful_ctor(
        &mut self,
        rows: &[Vec<&Pat>],
        c: &Ctor,
        fields: &[Pat],
        rest: &[&Pat],
    ) -> Result<Option<Vec<Pat>>, Limit> {
        let mut q: Vec<&Pat> = fields.iter().collect();
        q.extend_from_slice(rest);
        let w = self.useful(&specialize(rows, c), &q)?;
        Ok(w.map(|w| rebuild(c, w)))
    }

    /// Is there a value in `within`, followed by one `rest` matches, that no row matches? Each of its
    /// `pieces` is asked about in turn.
    fn useful_pieces(
        &mut self,
        rows: &[Vec<&Pat>],
        within: &Interval,
        rest: &[&Pat],
    ) -> Result<Option<Vec<Pat>>, Limit> {
        for piece in pieces(rows, *within) {
            if let Some(mut w) = self.useful(&specialize(rows, &Ctor::Range(Box::new(piece))), rest)? {
                w.insert(0, piece.witness());
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    fn useful_wild(&mut self, rows: &[Vec<&Pat>], rest: &[&Pat]) -> Result<Option<Vec<Pat>>, Limit> {
        let first = rows.iter().find_map(|row| match row[0] {
            Pat::Ctor(ctor, _) => Some(ctor),
            _ => None,
        });
        if let Some(Ctor::Variant(sum, _)) = first {
            return self.useful_enum(rows, rest, sum);
        }
        let heads = heads(rows);
        if let Some(numbers) = complete_numbers(&heads) {
            return self.useful_pieces(rows, numbers, rest);
        }
        if let Some(sig) = complete(&heads) {
            for c in &sig {
                if let Some(w) = self.useful_wild_ctor(rows, rest, c)? {
                    return Ok(Some(w));
                }
            }
            return Ok(None);
        }
        let Some(mut w) = self.useful_default(rows, rest)? else { return Ok(None) };
        w.insert(0, missed(&heads));
        Ok(Some(w))
    }

    /// An earlier constructor can miss a payload even when a later constructor is wholly absent.
    /// An absent constructor has only default rows; do not expand its (possibly recursive) fields.
    fn useful_enum(&mut self, rows: &[Vec<&Pat>], rest: &[&Pat], sum: &Arc<SumSig>) -> Result<Option<Vec<Pat>>, Limit> {
        let present: HashSet<_> = rows
            .iter()
            .filter_map(|row| match row[0] {
                Pat::Ctor(Ctor::Variant(found, i), _) if found == sum => Some(*i),
                _ => None,
            })
            .collect();
        if !self.witness && present.len() < sum.variants.len() {
            return Ok(self.useful_default(rows, rest)?.map(|mut w| {
                w.insert(0, Pat::Wild);
                w
            }));
        }
        for (i, (_, arity)) in sum.variants.iter().enumerate() {
            let ctor = Ctor::Variant(Arc::clone(sum), i);
            if !present.contains(&i) {
                // If wildcard rows cover the remaining columns, they cover every constructor here.
                let Some(mut w) = self.useful_default(rows, rest)? else { return Ok(None) };
                if *arity > MAX_VARIANT_PATTERN_FIELDS {
                    return Err(Limit::TooComplex);
                }
                self.step(1 + arity)?;
                w.insert(0, Pat::Ctor(ctor, vec![Pat::Wild; *arity]));
                return Ok(Some(w));
            }
            if let Some(w) = self.useful_wild_ctor(rows, rest, &ctor)? {
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    fn useful_wild_ctor(&mut self, rows: &[Vec<&Pat>], rest: &[&Pat], c: &Ctor) -> Result<Option<Vec<Pat>>, Limit> {
        let mut q = vec![&WILD; c.arity()];
        q.extend_from_slice(rest);
        Ok(self.useful(&specialize(rows, c), &q)?.map(|w| rebuild(c, w)))
    }

    fn useful_default(&mut self, rows: &[Vec<&Pat>], rest: &[&Pat]) -> Result<Option<Vec<Pat>>, Limit> {
        let default: Vec<Vec<&Pat>> =
            rows.iter().filter(|r| matches!(r[0], Pat::Wild)).map(|r| r[1..].to_vec()).collect();
        self.useful(&default, rest)
    }
}

/// `within` cut where an interval heading `rows` starts and one past where one ends, so that every row
/// matches all of a piece or none of it. The pieces come in the order a witness tries them: from 0 up, then
/// from -1 down.
fn pieces(rows: &[Vec<&Pat>], within: Interval) -> Vec<Interval> {
    let mut starts = vec![within.lo];
    let mut cut = |at: i128| {
        if within.lo < at && at <= within.hi {
            starts.push(at);
        }
    };
    cut(0);
    for row in rows {
        if let Pat::Ctor(c, _) = row[0]
            && let Some(i) = c.interval()
        {
            cut(i.lo);
            cut(i.hi + 1);
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let next = starts.iter().skip(1).copied().chain([within.hi + 1]);
    let mut pieces: Vec<_> =
        starts.iter().zip(next).map(|(&lo, next)| Interval { lo, hi: next - 1, ..within }).collect();
    pieces.sort_unstable_by_key(|i| (i.lo < 0, i.lo.abs()));
    pieces
}

/// The number type whose every value some constructor in `heads` makes, if there is one.
fn complete_numbers(heads: &[&Ctor]) -> Option<&'static Interval> {
    [&NATS, &INTS].into_iter().find(|all| next_uncovered(heads, all.lo) > all.hi)
}

/// The smallest number from `from` up that no constructor in `heads` makes.
fn next_uncovered(heads: &[&Ctor], from: i128) -> i128 {
    let mut covered: Vec<Interval> = heads.iter().filter_map(|c| c.interval()).filter(|i| !i.chars).collect();
    covered.sort_unstable_by_key(|i| i.lo);
    let mut n = from;
    for i in covered {
        if i.lo > n {
            break;
        }
        n = n.max(i.hi + 1);
    }
    n
}

/// The largest number from `from` down that no constructor in `heads` makes.
fn last_uncovered(heads: &[&Ctor], from: i128) -> i128 {
    let mut covered: Vec<Interval> = heads.iter().filter_map(|c| c.interval()).filter(|i| !i.chars).collect();
    covered.sort_unstable_by_key(|i| std::cmp::Reverse(i.hi));
    let mut n = from;
    for i in covered {
        if i.hi < n {
            break;
        }
        n = n.min(i.lo - 1);
    }
    n
}

/// The distinct constructors heading `rows`, in the order they first appear.
fn heads<'p>(rows: &[Vec<&'p Pat>]) -> Vec<&'p Ctor> {
    let mut seen: HashSet<&Ctor> = HashSet::new();
    let mut heads: Vec<&Ctor> = Vec::new();
    for row in rows {
        if let Pat::Ctor(c, _) = row[0]
            && seen.insert(c)
        {
            heads.push(c);
        }
    }
    heads
}

/// The signature `heads` spell out in full, or `None` when one of its constructors is missing or the
/// signature is infinite.
fn complete(heads: &[&Ctor]) -> Option<Vec<Ctor>> {
    let sig = heads.first()?.signature()?;
    sig.iter().all(|c| heads.contains(&c)).then_some(sig)
}

/// A value of the column's type that no constructor in `heads` makes: the first missing one of a finite
/// signature, `missed_number`'s, or `_` for a column with no constructor or another infinite type.
fn missed(heads: &[&Ctor]) -> Pat {
    let Some(first) = heads.first() else { return Pat::Wild };
    match first.signature() {
        Some(sig) => match sig.into_iter().find(|c| !heads.contains(&c)) {
            Some(c) => {
                let fields = vec![Pat::Wild; c.arity()];
                Pat::Ctor(c, fields)
            }
            None => Pat::Wild,
        },
        None => match first.interval() {
            Some(i) if !i.chars => missed_number(heads).map_or(Pat::Wild, |n| Pat::Ctor(Ctor::Num(n), Vec::new())),
            _ => Pat::Wild,
        },
    }
}

/// The smallest number from 0 up that no constructor in `heads` makes. Once every number an `Int` and a
/// `Nat` share is taken, the ends say which type the column has: a negative one an `Int`, whose missing
/// value nearest 0 is then below it, one above `i64::MAX` a `Nat`. With neither, no one number is a value
/// of either type, and there is no answer.
fn missed_number(heads: &[&Ctor]) -> Option<i128> {
    let up = next_uncovered(heads, 0);
    if up <= INTS.hi {
        return Some(up);
    }
    let some_end = |test: fn(Interval) -> bool| heads.iter().filter_map(|c| c.interval()).any(test);
    if some_end(|i| i.lo < 0) {
        return Some(last_uncovered(heads, -1)).filter(|n| *n >= INTS.lo);
    }
    (some_end(|i| i.hi > INTS.hi) && up <= NATS.hi).then_some(up)
}

/// A value `p` matches: `p` with each set of alternatives replaced by its first.
fn instance(p: &Pat) -> Pat {
    match p {
        Pat::Wild => Pat::Wild,
        Pat::Ctor(c, fields) => Pat::Ctor(c.clone(), fields.iter().map(instance).collect()),
        Pat::Or(alternatives) => alternatives.first().map_or(Pat::Wild, instance),
    }
}

/// The rows that can match constructor `c` in the first column, with that column replaced by `c`'s
/// fields: a `_` stands for as many `_`s.
fn specialize<'p>(rows: &[Vec<&'p Pat>], c: &Ctor) -> Vec<Vec<&'p Pat>> {
    let mut out = Vec::new();
    for row in rows {
        match row[0] {
            Pat::Ctor(d, fields) if d.matches(c) => {
                let mut r: Vec<&Pat> = fields.iter().collect();
                r.extend_from_slice(&row[1..]);
                out.push(r);
            }
            Pat::Wild => {
                let mut r = vec![&WILD; c.arity()];
                r.extend_from_slice(&row[1..]);
                out.push(r);
            }
            // `useful` expands alternatives before specialising, so none is met here.
            Pat::Ctor(..) | Pat::Or(_) => {}
        }
    }
    out
}

/// A witness for `c`'s fields followed by the rest, folded back into one for `c` and the rest.
fn rebuild(c: &Ctor, mut w: Vec<Pat>) -> Vec<Pat> {
    let rest = w.split_off(c.arity());
    let mut out = vec![Pat::Ctor(c.clone(), w)];
    out.extend(rest);
    out
}

/// A witness in redextape's spelling: `[a, b]` for a list that ends, `[a, ..]` for one that goes on.
#[must_use]
pub fn show(p: &Pat) -> String {
    let mut out = String::new();
    write(&mut out, p);
    out
}

fn write(out: &mut String, p: &Pat) {
    match p {
        Pat::Wild => out.push('_'),
        Pat::Or(alternatives) => {
            for (i, alt) in alternatives.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                write(out, alt);
            }
        }
        Pat::Ctor(c, fields) => match c {
            Ctor::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Ctor::Num(n) => out.push_str(&n.to_string()),
            Ctor::Char(ch) => {
                out.push('\'');
                crate::escape::write_code(out, u64::from(*ch), '\'');
                out.push('\'');
            }
            // Never a witness: `Interval::witness` picks one value.
            Ctor::Range(_) => out.push('_'),
            Ctor::Str(s) => {
                out.push('"');
                for ch in s.chars() {
                    crate::escape::write_code(out, u64::from(ch), '"');
                }
                out.push('"');
            }
            Ctor::Tuple(_) => write_fields(out, fields),
            Ctor::Variant(sum, i) => {
                out.push_str(&sum.name);
                out.push_str("::");
                out.push_str(&sum.variants[*i].0);
                if !fields.is_empty() {
                    write_fields(out, fields);
                }
            }
            Ctor::Record(rec) => {
                out.push_str(&rec.name);
                if fields.is_empty() {
                    out.push_str(" {}");
                    return;
                }
                out.push_str(" { ");
                for (i, (name, f)) in rec.fields.iter().zip(fields).enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(name);
                    out.push_str(": ");
                    write(out, f);
                }
                out.push_str(" }");
            }
            Ctor::Nil | Ctor::Cons => {
                out.push('[');
                let mut cur = p;
                let mut first = true;
                loop {
                    match cur {
                        Pat::Ctor(Ctor::Cons, cell) if cell.len() == 2 => {
                            if !first {
                                out.push_str(", ");
                            }
                            first = false;
                            write(out, &cell[0]);
                            cur = &cell[1];
                        }
                        Pat::Ctor(Ctor::Nil, _) => break,
                        _ => {
                            if !first {
                                out.push_str(", ");
                            }
                            out.push_str("..");
                            break;
                        }
                    }
                }
                out.push(']');
            }
        },
    }
}

/// `(a, b, …)`.
fn write_fields(out: &mut String, fields: &[Pat]) {
    out.push('(');
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write(out, f);
    }
    out.push(')');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Expr, Stmt};

    /// The arms of the `match` that is `src`'s tail, each with whether it has a guard.
    fn arms_of(src: &str) -> Vec<(Pattern, bool)> {
        let (program, ds) = crate::parser::parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let program = program.expect("parses");
        let Some(Expr::Match { arms, .. }) = program.block.tail.as_deref() else { panic!("no match tail") };
        arms.iter().map(|a| (a.pattern.clone(), a.guard.is_some())).collect()
    }

    fn report(src: &str) -> Result<Report, Limit> {
        let arms = arms_of(src);
        let refs: Vec<(&Pattern, bool)> = arms.iter().map(|(p, g)| (p, *g)).collect();
        check(&refs, &Sums::default())
    }

    fn missing(src: &str) -> Option<String> {
        report(src).expect("checks").missing.map(|p| show(&p))
    }

    #[test]
    fn witnesses_try_constructors_in_signature_order() {
        assert_eq!(missing("match [1] { [] => 0, [x] => x }").as_deref(), Some("[_, _, ..]"));
        assert_eq!(missing("match 3 { 0 => 1, 1 => 2 }").as_deref(), Some("2"));
        assert_eq!(
            missing("match (true, [1]) { (true, _) => 1, (false, []) => 2 }").as_deref(),
            Some("(false, [_, ..])")
        );
        assert_eq!(missing("match true { true if 1 > 0 => 1, false => 2 }").as_deref(), Some("true"));
        assert_eq!(missing("match 'a' { 'a' => 1 }").as_deref(), Some("_"));
        assert_eq!(missing("match \"\" { \"\" => 1 }").as_deref(), Some("_"));
        assert_eq!(missing("match [] { [_, ..] => 1 }").as_deref(), Some("[]"));
        assert_eq!(missing("match (1, 2) { (1, _) => 1 }").as_deref(), Some("(0, _)"));
    }

    #[test]
    fn complete_matches_have_no_witness() {
        for src in [
            "match [1] { [] => 0, [h, t @ ..] => h }",
            "match (true, false) { (true, true) => 1, (true, false) | (false, true) => 2, (false, false) => 3 }",
            "match 1 { 0 | 1 => 10, x if x > 10 => 20, _ => 30 }",
            "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }",
            "match [3] { [a, ..] if a > 5 => 1, [a, b] => a * b, _ => 0 }",
        ] {
            assert_eq!(report(src), Ok(Report::default()), "{src}");
        }
    }

    #[test]
    fn unreachable_arms_are_reported_by_index() {
        assert_eq!(report("match [1] { _ => 0, [] => 1 }").unwrap().unreachable, vec![1]);
        assert_eq!(report("match 1 { 0 => 1, 0 => 2, _ => 3 }").unwrap().unreachable, vec![1]);
        assert_eq!(report("match true { true => 0, false => 1, _ => 2 }").unwrap().unreachable, vec![2]);
        assert_eq!(report("match 1 { x if x > 0 => 1, _ => 2 }").unwrap().unreachable, Vec::<usize>::new());
        // A guarded arm after a covering one is unreachable too.
        assert_eq!(report("match 1 { _ => 1, x if x > 0 => 2 }").unwrap().unreachable, vec![1]);
    }

    #[test]
    fn a_let_reports_the_tuple_it_misses() {
        let (program, ds) = crate::parser::parse("let (a, 0) = (1, 2); a");
        assert!(ds.is_empty());
        let program = program.expect("parses");
        let Stmt::LetPat { pattern, .. } = &program.block.stmts[0] else { panic!() };
        assert_eq!(
            check_pattern(pattern, &Sums::default()).map(|w| w.as_ref().map(show)),
            Ok(Some("(_, 1)".to_string()))
        );
        let program = crate::parser::parse("let (a, (b, c)) = t; a").0.expect("parses");
        let Stmt::LetPat { pattern, .. } = &program.block.stmts[0] else { panic!() };
        assert_eq!(check_pattern(pattern, &Sums::default()), Ok(None));
    }

    /// An arm headed by a literal meets only the rows that literal or a `_` heads, so a long flat `match`
    /// costs steps in proportion to its arms, and its verdicts are a short one's.
    #[test]
    fn a_long_match_of_literals_stays_within_the_budget() {
        let arms: String = (0..5000).map(|n| format!("{n} => 0, ")).collect();
        assert_eq!(report(&format!("match 0 {{ {arms}_ => 1 }}")), Ok(Report::default()));
        let repeats = report(&format!("match 0 {{ {arms}7 => 2, 5000 | 8 => 3, 9 | 10 => 4, _ => 1, 11 => 5 }}"));
        assert_eq!(repeats.expect("checks").unreachable, vec![5000, 5002, 5004]);
        assert_eq!(missing(&format!("match 0 {{ {arms} }}")).as_deref(), Some("5000"));
        let chars: String =
            (0..600u32).filter_map(|n| char::from_u32(0x4e00 + n)).map(|c| format!("'{c}' => 0, ")).collect();
        assert_eq!(report(&format!("match 'a' {{ {chars}_ => 1 }}")), Ok(Report::default()));
    }

    /// A range or a `_` asks every earlier arm. Their alternatives are split once and not again for each one a later
    /// arm has, so this match, which reads each of them many times, stays within the budget.
    #[test]
    fn alternatives_before_an_arm_of_many_ranges_are_split_once() {
        let range = |n: usize| format!("{}..={}", 3 * n, 3 * n + 1);
        let pairs: String = (0..60).map(|i| format!("{} | {} => 0, ", range(2 * i), range(2 * i + 1))).collect();
        let many = |i: usize| (0..39).map(|j| range((7 * j + i) % 120)).collect::<Vec<_>>().join(" | ");
        let later: String = (0..8).map(|i| format!("{} | {} => 1, ", many(i), range(120 + i))).collect();
        assert_eq!(report(&format!("match 0 {{ {pairs}{later}_ => 2 }}")), Ok(Report::default()));
    }

    /// A literal after a range is unreachable when the range holds it, though no earlier arm is that literal.
    #[test]
    fn a_literal_meets_the_ranges_before_it() {
        let arms: String = (0..600).map(|n| format!("{n} => 0, ")).collect();
        let ranges = "600..=699 => 1, 650 => 2, 699 | 700 => 3, 700 => 4, 5..=9 => 5, _ => 6";
        assert_eq!(report(&format!("match 0 {{ {arms}{ranges} }}")).expect("checks").unreachable, vec![601, 603, 604]);
        let chars = "match 'a' { 'b'..='d' => 0, 'c' => 1, 'a' | 'b' => 2, 'e' => 3, 'a' => 4, _ => 5 }";
        assert_eq!(report(chars).expect("checks").unreachable, vec![1, 4]);
        assert_eq!(report("match 0 { 3 if true => 0, 1..=5 if true => 1, 3 => 2, _ => 3 }"), Ok(Report::default()));
    }

    /// Each literal is compared with every range before it, so many of both is past the budget.
    #[test]
    fn a_literal_is_charged_for_each_range_before_it() {
        let ranges: String = (0..300).map(|n| format!("{}..={} => 0, ", 1000 + 3 * n, 1001 + 3 * n)).collect();
        let literals = |n: usize| (0..n).map(|n| format!("{n} => 1, ")).collect::<String>();
        assert_eq!(report(&format!("match 0 {{ {ranges}{}_ => 2 }}", literals(10))), Ok(Report::default()));
        assert_eq!(report(&format!("match 0 {{ {ranges}{}_ => 2 }}", literals(400))), Err(Limit::TooComplex));
    }

    #[test]
    fn unreachable_arms_do_not_use_up_the_match_budget() {
        let mut src = "match 0 { _ => 1, ".to_string();
        for n in 0..500 {
            std::fmt::Write::write_fmt(&mut src, format_args!("{n} => 0, ")).unwrap();
        }
        src.push('}');
        let report = report(&src).expect("the first arm already covers every input");
        assert_eq!(report.missing, None);
        assert_eq!(report.unreachable, (1..=500).collect::<Vec<_>>());
    }

    /// The indices of `src`'s arms reported unreachable.
    fn dead(src: &str) -> Vec<usize> {
        report(src).expect("checks").unreachable
    }

    /// A range is asked about a piece at a time, with the rest of its row: one no single arm holds is
    /// unreachable once the arms before it hold it between them, and is not while they leave some of the
    /// row open.
    #[test]
    fn ranges_split_where_they_overlap() {
        assert_eq!(dead("match 1 { 0..=4 => 1, 5..=9 => 2, 0..=9 => 3, _ => 4 }"), [2]);
        let row = "match (1, true) { (0..=9, true) => 1, (5..=20, false) => 2, (0..=20, _) => 3, _ => 4 }";
        assert_eq!(dead(row), Vec::<usize>::new());
        let row = "match (1, true) { (0..=9, _) => 1, (5..=20, _) => 2, (0..=20, true) => 3, _ => 4 }";
        assert_eq!(dead(row), [2]);
        // A literal and a range that ends beside it, or takes one value, meet as any two ranges do.
        assert_eq!(dead("match 1 { 0..5 => 1, 5 => 2, 5..=5 => 3, 0..=5 => 4, 4..7 => 5, _ => 6 }"), [2, 3]);
        assert_eq!(dead("match 'a' { 'a'..='m' => 1, 'n'..='z' => 2, 'c'..='q' => 3, _ => 4 }"), [2]);
        assert_eq!(dead("match 1 { 0..=9 | 20 => 1, 3 | 20..21 => 2, _ => 3 }"), [1]);
        assert_eq!(dead("match 1 { x if x > 0 => 1, 0..=9 if true => 2, 0..=9 => 3, 1 => 4, _ => 5 }"), [3]);
    }

    /// Numbers are complete at every `Nat` or every `Int`, and one short of either is not. Every code point
    /// leaves `Char` open, since `char(n)` makes a character of any number.
    #[test]
    fn ranges_cover_int_and_nat_and_never_char() {
        const NAT: &str = "18446744073709551615";
        const MAX: &str = "9223372036854775807";
        const MIN: &str = "-9223372036854775808";
        let miss = |arms: &[&str]| missing(&format!("match x {{ {} => 1 }}", arms.join(" => 1, ")));
        assert_eq!(miss(&[&format!("0..={NAT}")]), None);
        assert_eq!(miss(&[&format!("10..={NAT}"), "0..=9"]), None);
        assert_eq!(miss(&[&format!("{MIN}..={MAX}")]), None);
        assert_eq!(miss(&[&format!("1..={MAX}"), "0", &format!("{MIN}..0")]), None);
        // A range inside another leaves the search where the outer one ends.
        assert_eq!(miss(&["2..=3", &format!("0..={NAT}")]), None);
        assert_eq!(miss(&[&format!("0..={MAX}"), "-4..=-3", "-9..=-1"]).as_deref(), Some("-10"));
        // A miss next to each limit.
        assert_eq!(miss(&[&format!("1..={NAT}")]).as_deref(), Some("0"));
        assert_eq!(miss(&[&format!("0..{NAT}")]).as_deref(), Some(NAT));
        assert_eq!(miss(&[&format!("{MIN}..{MAX}")]).as_deref(), Some(MAX));
        assert_eq!(miss(&[&format!("-9223372036854775807..={MAX}")]).as_deref(), Some(MIN));
        // Every number `Int` and `Nat` share, and nothing that tells them apart.
        assert_eq!(miss(&[&format!("0..={MAX}")]).as_deref(), Some("_"));
        assert_eq!(miss(&[&format!("0..={MAX}"), "-1"]).as_deref(), Some("-2"));
        assert_eq!(miss(&[&format!("0..={MAX}"), "9223372036854775809"]).as_deref(), Some("9223372036854775808"));
        assert_eq!(miss(&["'\\0'..='\\u{10FFFF}'"]).as_deref(), Some("_"));
        // A `_` after every number is unreachable, as one after every `Bool` is.
        assert_eq!(dead(&format!("match x {{ 0..={NAT} => 1, _ => 2 }}")), [1]);
        assert_eq!(dead("match x { '\\0'..='\\u{10FFFF}' => 1, _ => 2 }"), Vec::<usize>::new());
    }

    /// A complete column is asked a piece at a time, from 0 up and then from -1 down, and a piece's witness
    /// is its number nearest 0.
    #[test]
    fn a_complete_columns_witness_is_the_number_nearest_zero() {
        let nats = "match x { (0..=9, true) => 1, (10..=18446744073709551615, _) => 2 }";
        assert_eq!(missing(nats).as_deref(), Some("(0, false)"));
        let ints = "match x { (-9..=9223372036854775807, _) => 1, (-9223372036854775808..0, true) => 2 }";
        assert_eq!(missing(ints).as_deref(), Some("(-10, false)"));
        let both = "match x { (0..=9, _) => 1, (10..=9223372036854775807, true) => 2, \
                    (-9223372036854775808..0, true) => 3 }";
        assert_eq!(missing(both).as_deref(), Some("(10, false)"));
        // A piece ends where the first arm's range does, and at 0, though no other range starts there.
        let gap = "match x { (0..=9, true) => 1, (20..=18446744073709551615, true) => 2, \
                   (0..=18446744073709551615, false) => 3 }";
        assert_eq!(missing(gap).as_deref(), Some("(10, true)"));
        let across = "match x { (-9223372036854775808..=-11, _) => 1, (-10..=5, true) => 2, \
                      (6..=9223372036854775807, true) => 3 }";
        assert_eq!(missing(across).as_deref(), Some("(0, false)"));
    }

    #[test]
    fn a_wide_range_names_its_witness_at_once() {
        let missed = missing("match x { 0..=4000000000000000000 => 1 }");
        assert_eq!(missed.as_deref(), Some("4000000000000000001"));
        let missed = missing("match x { 0..=9223372036854775807 => 1, -4000000000000000000..0 => 2 }");
        assert_eq!(missed.as_deref(), Some("-4000000000000000001"));
    }

    /// A range is one node, so an arm of them at the cap checks and compiles on a small stack.
    #[test]
    fn a_256_node_arm_of_ranges_compiles_on_a_small_stack() {
        let nest = (0..126).fold("0..=9".to_string(), |s, _| format!("({s}, 1..5)"));
        let items = format!("([{}], _, _)", vec!["0..=9"; 126].join(", "));
        for pattern in [nest, items] {
            let src = format!("fn f(t) {{ match t {{ {pattern} => 1, {pattern} => 2, _ => 0 }} }} 0");
            let ds = std::thread::Builder::new()
                .stack_size(512 * 1024)
                .spawn(move || crate::analyze(&src).diagnostics)
                .expect("spawn")
                .join()
                .expect("no stack overflow");
            assert_eq!(ds.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["unreachable pattern"]);
        }
    }

    /// A list pattern of `n` names: `[_x0, _x1, …]`, `2n + 1` nodes. The `_` keeps them from warning unused.
    fn list_of(n: usize) -> String {
        let names: Vec<String> = (0..n).map(|i| format!("_x{i}")).collect();
        format!("[{}]", names.join(", "))
    }

    #[test]
    fn a_256_node_arm_checks_on_a_small_stack_and_257_is_refused() {
        // 126 items are 253 nodes, and a tuple with two `_`s beside them makes 256; 127 items are 255,
        // and a tuple with one `_` beside them makes 257. The arm comes twice, so the second one's
        // reachability follows the first all the way down, the deepest the checker goes.
        let (p, value) = (list_of(126), format!("[{}]", vec!["1"; 126].join(", ")));
        let at_cap = format!("match ({value}, 1, 1) {{ ({p}, _, _) => 1, ({p}, _, _) => 2, _ => 3 }}");
        let over = format!("match ({}, 1) {{ ({}, _) => 1 }}", list_of(127), list_of(127));
        let at_cap_arms = arms_of(&at_cap);
        let over_arms = arms_of(&over);
        assert_eq!(nodes(&at_cap_arms[0].0, &Sums::default()), MAX_PATTERN_NODES);
        assert_eq!(nodes(&over_arms[0].0, &Sums::default()), MAX_PATTERN_NODES + 1);
        let worker = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                let refs: Vec<(&Pattern, bool)> = at_cap_arms.iter().map(|(p, g)| (p, *g)).collect();
                let at = check(&refs, &Sums::default());
                let past = check(&[(&over_arms[0].0, false)], &Sums::default());
                // The whole front end and the desugar, as an editor runs them, on the same stack.
                let analysis = crate::analyze(&at_cap);
                (at, past, analysis.diagnostics, analysis.core.is_some())
            })
            .expect("spawn");
        let (at, past, diagnostics, lowered) = worker.join().expect("no stack overflow at the cap");
        assert_eq!(at, Ok(Report { missing: None, unreachable: vec![1] }));
        assert_eq!(past, Err(Limit::TooLarge(0)));
        assert_eq!(diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["unreachable pattern"]);
        assert!(lowered);
    }

    #[test]
    fn a_deep_256_node_arm_compiles_on_a_small_stack() {
        let nested_list = format!("{}{}", "[".repeat(127), "]".repeat(127));
        let left = format!("{}(0, _, _){}", "(".repeat(126), ", _)".repeat(126));
        let right = format!("{}(0, _, _){}", "(_, ".repeat(126), ")".repeat(126));
        let middle = format!("{}(0, _, _){}", "(_, ".repeat(84), ", _)".repeat(84));
        let mixed = (0..125).fold("(0 | 1, _)".to_string(), |part, level| match level % 3 {
            0 => format!("[({part}),]"),
            1 => format!("({part}, _,)"),
            _ => format!("(_, {part})"),
        });
        let variants = format!("{}0{}", "Option::Some(".repeat(127), ")".repeat(127));
        for pattern in [format!("({nested_list}, _, _)"), left, right, middle, mixed, variants] {
            let src = format!("enum Option<T> {{ None, Some(T) }} fn f(t) {{ match t {{ {pattern} => 1, _ => 0 }} }}");
            let analysis = std::thread::Builder::new()
                .stack_size(512 * 1024)
                .spawn(move || {
                    let formatted = crate::format(&src).expect("format a valid pattern");
                    assert_eq!(crate::format(&formatted).expect("reformat a valid pattern"), formatted);
                    crate::analyze(&src)
                })
                .expect("spawn")
                .join()
                .expect("no stack overflow");
            assert!(analysis.diagnostics.is_empty(), "{:?}", analysis.diagnostics);
            assert!(analysis.core.is_some());
        }
    }

    /// A function matching `k` arms over a `k`-tuple, arm `i` nesting `d` deep in part `i` and `_`
    /// elsewhere. The scrutinee is a parameter, since a deep tuple expression costs the parser far more
    /// stack per level than a pattern does.
    fn deep_in_different_parts(k: usize, d: usize) -> String {
        let nest = (0..d).fold("0".to_string(), |s, _| format!("(_, {s})"));
        let arms: Vec<String> = (0..k)
            .map(|i| {
                let parts: Vec<String> = (0..k).map(|j| if i == j { nest.clone() } else { "_".into() }).collect();
                format!("({}) => {i}", parts.join(", "))
            })
            .collect();
        format!("fn f(x) {{ match x {{ {}, _ => {k} }} }}", arms.join(", "))
    }

    #[test]
    fn arms_deep_in_different_parts_are_too_complex_not_a_stack_overflow() {
        // Each arm is under the node cap, but checking them together recurses about four levels per
        // nesting per arm: 2 arms 71 deep stay under the depth cap, 4 arms 60 deep go past it.
        let under = deep_in_different_parts(2, 71);
        let past = deep_in_different_parts(4, 60);
        let wide = deep_in_different_parts(16, 15);
        let worker = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || [&under, &past, &wide].map(|src| crate::analyze(src).diagnostics))
            .expect("spawn");
        let [under, past, wide] = worker.join().expect("no stack overflow");
        let messages = |ds: &[crate::Diagnostic]| ds.iter().map(|d| d.message.clone()).collect::<Vec<_>>();
        assert_eq!(messages(&under), Vec::<String>::new());
        assert_eq!(messages(&past), [Limit::TooComplex.message()]);
        assert_eq!(messages(&wide), [Limit::TooComplex.message()]);
    }

    #[test]
    fn twenty_parts_of_alternatives_are_too_complex() {
        let parts = vec!["true | false"; 20].join(", ");
        let values = vec!["true"; 20].join(", ");
        let src = format!("match ({values}) {{ ({parts}) => 1, _ => 2 }}");
        assert_eq!(report(&src), Err(Limit::TooComplex));
        let parts = ["true | false"; 4].join(", ");
        let values = ["true"; 4].join(", ");
        let src = format!("match ({values}) {{ ({parts}) => 1, _ => 2 }}");
        assert_eq!(report(&src).unwrap().unreachable, vec![1]);
    }

    #[test]
    fn zero_and_negative_zero_patterns_collide() {
        let s = crate::span::Span::new(0, 1);
        let p_nat_zero = Pattern { kind: PatternKind::Nat(0), span: s };
        let p_int_zero = Pattern { kind: PatternKind::Int(0), span: s };
        let p_wild = Pattern { kind: PatternKind::Wildcard, span: s };
        let report =
            check(&[(&p_nat_zero, false), (&p_int_zero, false), (&p_wild, false)], &Sums::default()).expect("checks");
        assert_eq!(report.unreachable, vec![1]);
        assert_eq!(report.missing, None);

        let p_min = Pattern { kind: PatternKind::Int(i64::MIN), span: s };
        let p_max = Pattern { kind: PatternKind::Nat(u64::MAX), span: s };
        assert_eq!(lower(&p_min, &Sums::default()), Some(Pat::Ctor(Ctor::Num(i128::from(i64::MIN)), Vec::new())));
        assert_eq!(lower(&p_max, &Sums::default()), Some(Pat::Ctor(Ctor::Num(i128::from(u64::MAX)), Vec::new())));
        let distinct = check(&[(&p_min, false), (&p_max, false), (&p_wild, false)], &Sums::default()).expect("checks");
        assert!(distinct.unreachable.is_empty());
        assert_eq!(distinct.missing, None);

        let p_const_neg_one = Pattern { kind: PatternKind::IntConst { name: "NEG".into(), value: -1 }, span: s };
        let p_int_neg_one = Pattern { kind: PatternKind::Int(-1), span: s };
        assert_eq!(lower(&p_const_neg_one, &Sums::default()), Some(Pat::Ctor(Ctor::Num(-1), Vec::new())));
        let collides = check(&[(&p_int_neg_one, false), (&p_const_neg_one, false), (&p_wild, false)], &Sums::default())
            .expect("checks");
        assert_eq!(collides.unreachable, vec![1]);
        assert_eq!(collides.missing, None);
        let vs_max =
            check(&[(&p_max, false), (&p_const_neg_one, false), (&p_wild, false)], &Sums::default()).expect("checks");
        assert!(vs_max.unreachable.is_empty());
        assert_eq!(vs_max.missing, None);
    }
}
