//! The human-readable, runnable lambda text form: `var`, `λx. e`, application by juxtaposition
//! (left-assoc), parens. Parsing resolves names to de Bruijn indices; printing regenerates readable
//! names from binder hints. Printer and parser round-trip (§7.2).
//!
//! BINDER SPELLING IS ASYMMETRIC ON PURPOSE. The parser accepts `\` and `λ` interchangeably; the
//! printer emits only `λ`. So `λ` is the canonical form — what a golden file, a demo, or a CLI dump
//! shows — while `\` stays a permanent input alias, because it is what a keyboard types. This costs
//! nothing to keep: `\` is one more arm on the same match, and the round-trip property is unaffected
//! either way (printed output uses `λ`, which the parser reads back identically).
//!
//! IDENTIFIERS. An identifier starts with an ASCII letter, `_`, or `$`, and continues with those plus
//! ASCII digits. `$` is there because the lowering names its store-passing binder `$store`
//! (`lower.rs`); it is the project's marker for a compiler-generated name the surface syntax cannot
//! forge, so a printed lowering never collides with a source identifier. Whitespace separates
//! identifiers; `\`, `λ`, `.`, `(` and `)` terminate one.
//!
//! NAMES AND SCOPE — the rule that makes printed output unambiguous, stated because a reader that did
//! not write the printer needs it. `print_lambda` guarantees **no binder shares a name with any binder
//! enclosing it**: `fresh_by` takes the binder's hint — or `v`, if the hint is empty — and, if that name is
//! already in scope, appends the least `k >= 0` such that the hint with `k`'s digits directly appended
//! is unused (hint `x` collides, so `x0`, then `x1`, …; no separator). So an occurrence resolves to the
//! NEAREST enclosing binder with that name, and the parser's rightmost-in-scope match is exact rather
//! than a convention. A name MAY be reused in a disjoint scope (`(\x. x) (\x. x)`), which is why the
//! rule is about enclosing binders and not about the term as a whole.
//!
//! A FREE variable has no name to print and comes out as `?<index>`, which is not a valid identifier —
//! deliberately, so an open term fails to reparse loudly rather than silently rebinding. Everything the
//! backend produces is closed.
//!
//! THIS TEXT FORM CARRIES NO RESULT TYPE, and one is required to interpret what it denotes: the value
//! encodings collide, so `\a.\b. b` is `false` and `church(0)` at once, and `\a.\b. a` is `true` and
//! `nil` at once. Parsing and printing are unaffected — the terms round-trip exactly — but a reader
//! that intends to DECODE a term to a value needs the type from its caller. See `encode.rs`'s module
//! doc for the full statement.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::analysis::push_span;
use crate::core::NodeId;
use crate::diagnostic::Diagnostic;
use crate::lambda::reduce::MAX_TERM_DEPTH;
use crate::lambda::term::{Dir, LambdaTerm, Node, Path, abs, app, var};
use crate::span::Span;

/// The most levels of text that may be open at once: one for the whole text, one per parenthesis pair, one
/// per abstraction body. The parser keeps them in a `Vec`, so this bounds no native recursion. A node of a
/// printed term opens at most two levels, its parentheses and its body, and the leaf that ends a path none,
/// so this admits every term `print_lambda` writes whole.
///
/// The term itself may nest `MAX_TERM_DEPTH` deep, juxtaposition counted, which is as deep as the printer
/// writes: a deeper one would print cut short, and read back as some other term.
pub const MAX_PARSE_DEPTH: u32 = 2 * MAX_TERM_DEPTH + 1;

#[must_use]
pub fn parse_lambda(src: &str) -> (Option<LambdaTerm>, Vec<Diagnostic>) {
    let mut p = Parser { src, chars: src.char_indices().collect(), pos: 0 };
    match p.parse_term() {
        Ok(t) => {
            p.skip_ws();
            if p.pos < p.chars.len() {
                let span = Span::new(p.byte_pos(), src.len());
                (None, vec![Diagnostic::error(span, "unexpected trailing input")])
            } else {
                (Some(t), Vec::new())
            }
        }
        Err(d) => (None, vec![d]),
    }
}

struct Parser<'a> {
    src: &'a str,
    chars: Vec<(usize, char)>,
    pos: usize,
}

/// What opened a level of `Parser::parse_term`'s stack, and so what closes it.
enum Opener {
    /// The whole text: closed by whatever ends the term, which `parse_lambda` then requires to be the end.
    Start,
    Paren,
    /// An abstraction's body, under the name it binds.
    Binder(String),
}

/// One unfinished term: the application of the atoms read so far, `None` before the first.
struct Level {
    opener: Opener,
    term: Option<LambdaTerm>,
}

/// Add `atom` to the innermost open term, as its first atom or as one more argument. `false` when that
/// makes a term nested past `MAX_TERM_DEPTH`.
fn apply(open: &mut [Level], atom: LambdaTerm) -> bool {
    let Some(level) = open.last_mut() else { return true };
    let term = match level.term.take() {
        Some(f) => app(f, atom),
        None => atom,
    };
    let fits = term.depth() <= MAX_TERM_DEPTH;
    level.term = Some(term);
    fits
}

type PResult<T> = Result<T, Diagnostic>;

impl Parser<'_> {
    fn byte_pos(&self) -> usize {
        self.chars.get(self.pos).map_or(self.src.len(), |(b, _)| *b)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).map(|(_, c)| *c)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn err(&self, msg: &str) -> Diagnostic {
        Diagnostic::error(Span::new(self.byte_pos(), self.byte_pos()), msg)
    }

    /// term := atom+ (application, left-associative); atom := name | `(` term `)` | (`\` | `λ`) name `.` term
    ///
    /// **A LOOP OVER AN EXPLICIT STACK, NOT A DESCENT.** `open` holds one level per unfinished term, so
    /// text nested as deep as `MAX_PARSE_DEPTH` costs heap, and deeper text, or a deeper term, is a
    /// diagnostic. An abstraction's body runs to the `)` or the end of input that closes the level around
    /// it, so closing a level closes every abstraction opened inside it.
    fn parse_term(&mut self) -> PResult<LambdaTerm> {
        let mut scope: Vec<String> = Vec::new();
        let mut open: Vec<Level> = vec![Level { opener: Opener::Start, term: None }];
        loop {
            self.skip_ws();
            let fits = match self.peek() {
                Some('\\' | 'λ') => {
                    let name = self.parse_binder()?;
                    scope.push(name.clone());
                    open.len() < MAX_PARSE_DEPTH as usize && {
                        open.push(Level { opener: Opener::Binder(name), term: None });
                        true
                    }
                }
                Some('(') => {
                    self.bump();
                    open.len() < MAX_PARSE_DEPTH as usize && {
                        open.push(Level { opener: Opener::Paren, term: None });
                        true
                    }
                }
                Some(c) if is_ident_start(c) => {
                    let start = self.byte_pos();
                    let name = self.parse_ident();
                    let Some(pos) = scope.iter().rposition(|n| *n == name) else {
                        return Err(Diagnostic::error(
                            Span::new(start, self.byte_pos()),
                            format!("unbound variable `{name}`"),
                        ));
                    };
                    // `scope` holds one name per open `Binder` level, so `MAX_PARSE_DEPTH` bounds it.
                    #[allow(clippy::cast_possible_truncation)]
                    apply(&mut open, var((scope.len() - 1 - pos) as u32))
                }
                // Anything else ends the innermost term, and each abstraction body it was the end of.
                _ => {
                    let mut done = open.pop().ok_or_else(|| self.err("expected a term"))?;
                    loop {
                        let term = done.term.ok_or_else(|| self.err("expected a term"))?;
                        let term = match done.opener {
                            Opener::Start => return Ok(term),
                            Opener::Paren => {
                                if self.bump() != Some(')') {
                                    return Err(self.err("expected `)`"));
                                }
                                break apply(&mut open, term);
                            }
                            Opener::Binder(name) => {
                                scope.pop();
                                abs(name, term)
                            }
                        };
                        // The abstraction is the last atom of the level it sits in, which ends here too.
                        if !apply(&mut open, term) {
                            break false;
                        }
                        done = open.pop().ok_or_else(|| self.err("expected a term"))?;
                    }
                }
            };
            if !fits {
                return Err(self.err("expression nested too deeply"));
            }
        }
    }

    /// `\name.` or `λname.`, up to and including the dot.
    fn parse_binder(&mut self) -> PResult<String> {
        self.bump(); // \ or λ
        self.skip_ws();
        if !matches!(self.peek(), Some(c) if is_ident_start(c)) {
            return Err(self.err("expected a parameter name"));
        }
        let name = self.parse_ident();
        self.skip_ws();
        if self.bump() != Some('.') {
            return Err(self.err("expected `.`"));
        }
        Ok(name)
    }

    fn parse_ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek().filter(|c| is_ident_continue(*c)) {
            self.bump();
            s.push(c);
        }
        s
    }
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_ascii_alphabetic()
}

fn is_ident_continue(c: char) -> bool {
    c == '_' || c == '$' || c.is_ascii_alphanumeric()
}

/// Print a term with readable names, freshening on shadow collision, minimal parens. Binders print as
/// `λ`, never `\` — see the module doc on why input accepts both and output picks one.
///
/// A term nested past `MAX_TERM_DEPTH` comes out cut short, and nothing here says so: a caller that keeps
/// the text, or parses it again, calls `print_lambda_capped` and reads its `Cut`.
#[must_use]
pub fn print_lambda(t: &LambdaTerm) -> String {
    print_lambda_mapped(t).0
}

/// `print_lambda_mapped`, bounded. Returns the text, its spans, and which limit cut the walk, if any.
///
/// THE BUDGET IS ENFORCED DURING THE WALK, WHICH IS THE ENTIRE POINT. Truncating the string this
/// function returns would be useless: the walk covers the term's LOGICAL size, and the
/// in-memory term is a shared DAG, so a caller that lets the walk finish has already paid the
/// exponential allocation the budget exists to prevent.
///
/// THE OVERSHOOT IS BOUNDED BY AT MOST ONE BINDER PREFIX, not one token. An abstraction writes `λ`, the
/// binder's name, `.`, and its trailing space as a group behind a single check — splitting it with a
/// check between each write would leave a dangling `λ` on truncation, which is worse than the whole
/// prefix. Its size is `2 + |name| + 2` bytes (`λ` is two bytes in UTF-8), and `|name|` is a source
/// identifier with no length cap, so a long variable name makes the overshoot on any one print
/// arbitrarily large.
///
/// WHAT STILL HOLDS, and is the guarantee a caller budgeting memory actually needs: overshoot is a
/// per-print constant. It does not grow with term size, nesting depth, or argument count, because the
/// only two writes made after a child is finished — an application's separator and a closing paren —
/// are both guarded by a re-check.
///
/// THE BUDGET ALONE DOES NOT BOUND THE WALK, WHICH IS WHY A DEPTH COUNTER RIDES ALONGSIDE IT. A
/// left-nested spine, the shape the `Core::Apply` arm in `lower.rs` builds, writes ZERO bytes while
/// descending: each application enters its function before it writes anything of its own, so
/// `out.len() >= budget` cannot fire during that descent however small `byte_budget` is. A `depth` that
/// counts `Abs`/`App` levels, checked beside the budget as each node is entered, catches this
/// independently: past the caller's `depth_cap` the walk stops and records `Cut::Depth` the same way the
/// budget records `Cut::Bytes`. See [`Cut`]'s doc for why a caller needs to tell the two apart, and can.
///
/// NEITHER LIMIT GUARDS A NATIVE STACK. The walk keeps its open nodes in a `Vec` (`Printer::work`), so a
/// term of any depth prints in a browser worker, whose call stack no module can size.
///
/// The cut is not byte-exact for the same reason: the check happens between pushes (or, for the binder
/// prefix, between push-groups), so whatever was in progress finishes. Cutting mid-token would split a
/// `λ` — two bytes in UTF-8 — and produce a `String` that is not valid UTF-8 at all.
///
/// TRUNCATED OUTPUT IS NOT SAFE TO REPARSE, AND THE TWO PRODUCERS FAIL DIFFERENTLY. Only the BUDGET
/// re-check gates a closing paren (`out.len() >= budget`, above); the DEPTH check has no matching
/// re-check there, so on a depth bail every paren pair still open closes normally as the walk
/// climbs back out. A budget-truncated string is therefore reliably
/// malformed — an unclosed paren — and fails to reparse loudly. A DEPTH-truncated string can come out
/// well-formed: syntactically valid λ text that reparses successfully into a DIFFERENT, shorter term
/// than the one this call actually printed, silently. That is more dangerous than the budget case, not
/// less, so the advice does not soften for it: do not pass output from a call where `cut` came back
/// `Some`, for either reason, to `parse_lambda`.
#[must_use]
pub fn print_lambda_capped(
    t: &LambdaTerm,
    byte_budget: usize,
    depth_cap: u32,
) -> (String, crate::analysis::Classified, Option<Cut>) {
    let want: BTreeMap<NodeId, Path> = BTreeMap::new();
    let (text, spans, cut, _) = print_lambda_linked(t, byte_budget, depth_cap, &want);
    (text, spans, cut)
}

/// `print_lambda`, plus a class per span. Spans are pushed as text is appended, so offsets are exact by
/// construction; `λ` is multi-byte, so nothing here may assume one byte per character.
///
/// One walker, not two: this is `print_lambda_capped` at a budget no real term reaches, so there is
/// nothing here that can drift from the capped path — the property `an_unreachable_budget_is_identical
/// _to_the_uncapped_printer` pins.
#[must_use]
pub fn print_lambda_mapped(t: &LambdaTerm) -> (String, crate::analysis::Classified) {
    let (text, spans, _) = print_lambda_capped(t, usize::MAX, MAX_TERM_DEPTH);
    (text, spans)
}

/// `print_lambda_capped`, plus the byte span of every subterm the caller named by path.
///
/// WHAT THIS IS FOR. `SourceMap::node_to_lambda` locates a Core node's subterm as a `Path`, and
/// highlighting it in printed text needs a byte `Span`, which this function supplies.
///
/// `want` IS KEYED BY `NodeId` AND INVERTED HERE, rather than taken pre-inverted, so a caller cannot
/// get the inversion wrong. Two nodes may name the same path — a transparent wrapper lowers to the
/// subterm it wraps — and the inversion keeps the FIRST by node id, which is the same rule
/// `sourcemap::lambda_half` applies when two paths name one node.
///
/// **A NODE PAST THE TRUNCATION CUT RECORDS NOTHING**, rather than a span clamped to where the walk
/// stopped. A clamped span would say "this subterm ends here", which is false; absence says "this
/// subterm is not shown", which is true. The same rule holds for a node whose walk was interrupted by
/// the DEPTH bail partway through a descendant: its own span would be incomplete, so it is not
/// recorded either.
///
/// **A RECORDED SPAN INCLUDES THE NODE'S OWN PARENTHESES.** The entry mark is taken before `(` is
/// written. Lighting `f x` but not the parens around it names a different
/// subterm than the one at that path.
///
/// Cost is one walk, the walk that was already happening.
#[must_use]
pub fn print_lambda_linked(
    t: &LambdaTerm,
    byte_budget: usize,
    depth_cap: u32,
    want: &BTreeMap<NodeId, Path>,
) -> (String, crate::analysis::Classified, Option<Cut>, Vec<(Span, NodeId)>) {
    let mut by_path: BTreeMap<&Path, NodeId> = BTreeMap::new();
    for (id, path) in want {
        by_path.entry(path).or_insert(*id);
    }
    let mut p = Printer {
        scope: Scope::default(),
        work: Vec::new(),
        out: String::new(),
        spans: Vec::new(),
        budget: byte_budget,
        depth_cap,
        cut: None,
        path: Path::new(),
        want: &by_path,
        nodes: Vec::new(),
    };
    p.walk(t);
    (p.out, p.spans, p.cut, p.nodes)
}

/// Where a node sits in its parent, which is what decides whether it needs parentheses.
#[derive(Clone, Copy)]
enum Role {
    /// The root, an `Abs` body, or the inside of a paren pair: never parenthesized by its position.
    Term,
    /// The function position of an application: an abstraction there needs parens.
    AppFn,
    /// An argument: abstractions and applications need parens.
    Atom,
}

impl Role {
    /// The role of the node one step along `dir` from its parent, or of the root for `None`.
    fn of(dir: Option<Dir>) -> Role {
        match dir {
            None | Some(Dir::AbsBody) => Role::Term,
            Some(Dir::AppL) => Role::AppFn,
            Some(Dir::AppR) => Role::Atom,
        }
    }

    /// Whether `t` is written in parentheses here.
    fn parenthesizes(self, t: &LambdaTerm) -> bool {
        match self {
            Role::Term => false,
            Role::AppFn => matches!(t.node(), Node::Abs(..)),
            Role::Atom => !matches!(t.node(), Node::Var(_)),
        }
    }
}

/// Why a bounded print stopped early. `None` means it ran to completion.
///
/// **THE TWO ARE NOT INTERCHANGEABLE, WHICH IS WHY THIS IS NOT A BOOL.** Only the byte re-check gates
/// a closing paren, so a `Bytes` cut is reliably malformed — an unclosed paren — and fails to reparse
/// loudly. On a `Depth` cut every enclosing paren pair closes as the walk climbs back out, so the text
/// can come out WELL-FORMED: valid λ text that reparses into a different, shorter term than the one
/// printed. That is the more dangerous of the two, and a caller that cannot tell them apart cannot defend
/// against it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum Cut {
    Bytes,
    Depth,
}

/// How many of a scope's names, from the outermost in, are looked up by comparing with each. The rest are
/// looked up in a set: comparing with a few names costs less than hashing one, and comparing with
/// thousands for each of thousands of binders does not.
const SCANNED: usize = 32;

/// The binders around the node being written, each under the name it prints with.
#[derive(Default)]
struct Scope<'a> {
    /// Innermost last. No two are the same.
    names: Vec<Cow<'a, str>>,
    /// The names past the first `SCANNED`.
    taken: HashSet<Cow<'a, str>>,
    /// For a hint that a binder past the first `SCANNED` renamed: an index every lower one of which is in
    /// scope, where the search for its next name starts. Without it, binder `n` of a nest sharing one hint
    /// tries `n` names.
    next_index: HashMap<&'a str, usize>,
    /// Beside each name past the first `SCANNED`, the entry of `next_index` its binder raised and what it
    /// held before. Scope is a stack, so putting that back on the way out leaves the map as it stood when the
    /// scope was last this one, and what it claimed then holds again.
    restore: Vec<Option<(&'a str, usize)>>,
}

impl<'a> Scope<'a> {
    /// The name de Bruijn index `i` refers to, `None` for a free one.
    fn name(&self, i: u32) -> Option<&str> {
        let k = self.names.len().checked_sub(1 + i as usize)?;
        self.names.get(k).map(AsRef::as_ref)
    }

    fn holds(&self, name: &str) -> bool {
        self.names.iter().take(SCANNED).any(|n| n == name) || (self.names.len() > SCANNED && self.taken.contains(name))
    }

    /// `fresh_from` in this scope, which `taken` answers for.
    fn fresh(&self, hint: &'a str, taken: impl Fn(&str) -> bool) -> (Cow<'a, str>, Option<usize>) {
        let start = || self.next_index.get(base_name(hint)).copied().unwrap_or(0);
        fresh_from(hint, start, self.names.len(), taken)
    }

    /// Bring a binder hinted `hint` into scope under the name `fresh_by` gives it, which this answers.
    fn bind(&mut self, hint: &'a str) -> &str {
        let (name, index) = self.fresh(hint, |cand| self.holds(cand));
        if self.names.len() >= SCANNED {
            let base = base_name(hint);
            self.restore.push(index.map(|k| (base, self.next_index.insert(base, k + 1).unwrap_or(0))));
            self.taken.insert(name.clone());
        }
        self.names.push(name);
        self.name(0).unwrap_or_default()
    }

    /// Take the innermost binder out of scope.
    fn unbind(&mut self) {
        let Some(name) = self.names.pop() else { return };
        if self.names.len() >= SCANNED {
            self.taken.remove(&name);
            if let Some(Some((base, start))) = self.restore.pop() {
                self.next_index.insert(base, start);
            }
        }
    }
}

/// One thing left for `Printer::walk` to do. `depth` counts `Abs`/`App` levels from the root (0 there),
/// the unit `LambdaTerm::depth` counts, so it is also the length of the node's path.
enum Work<'a> {
    /// Write `t`, which is one step along `dir` from its parent, or is the root.
    Enter { t: &'a LambdaTerm, depth: u32, dir: Option<Dir> },
    /// An application's function is written: write the separator, then its argument, at `depth`.
    Argument { t: &'a LambdaTerm, depth: u32 },
    /// Everything inside a node is written: close what it opened. `start` is where its text begins.
    Leave { start: usize, depth: u32, parens: bool, binds: bool },
}

/// The printer's state.
struct Printer<'a> {
    scope: Scope<'a>,
    /// What is left to do, next last.
    ///
    /// **A LIST AND NOT A DESCENT.** A browser engine's call stack is smaller than the terms
    /// `parse_lambda` reads, no module can size it, and running out of it leaves the wasm module unusable.
    work: Vec<Work<'a>>,
    out: String,
    spans: crate::analysis::Classified,
    budget: usize,
    /// The deepest `Abs`/`App` level this walk may reach. **The caller's number, not `MAX_TERM_DEPTH`**: a
    /// pane may show less of a term than the reducer steps. See `redextape_wasm::session::MAX_PRINT_DEPTH`.
    depth_cap: u32,
    cut: Option<Cut>,
    /// The path from the root to the node being written.
    path: Path,
    want: &'a BTreeMap<&'a Path, NodeId>,
    nodes: Vec<(Span, NodeId)>,
}

impl<'a> Printer<'a> {
    /// FIRST CAUSE WINS — see `when_both_limits_fire_the_byte_cause_is_the_one_reported`.
    fn set_cut(&mut self, c: Cut) {
        if self.cut.is_none() {
            self.cut = Some(c);
        }
    }

    /// Whether the budget is spent, recording the cut if so.
    fn out_of_bytes(&mut self) -> bool {
        let spent = self.out.len() >= self.budget;
        if spent {
            self.set_cut(Cut::Bytes);
        }
        spent
    }

    /// Whether to skip a node at `depth`. Bytes is tested first, which is what makes `Bytes` the answer
    /// when both would fire.
    fn bail(&mut self, depth: u32) -> bool {
        if self.out_of_bytes() {
            return true;
        }
        if depth > self.depth_cap {
            self.set_cut(Cut::Depth);
            return true;
        }
        false
    }

    fn push(&mut self, text: &str, class: crate::analysis::TokenClass) {
        push_span(&mut self.out, &mut self.spans, text, class);
    }

    fn walk(&mut self, root: &'a LambdaTerm) {
        use crate::analysis::TokenClass as C;
        self.work.push(Work::Enter { t: root, depth: 0, dir: None });
        while let Some(item) = self.work.pop() {
            match item {
                Work::Enter { t, depth, dir } => self.enter(t, depth, dir),
                Work::Argument { t, depth } => {
                    // Re-checked, not assumed, for the same reason `Leave` re-checks before its closing
                    // paren, and this is the LEFT-nested mirror of that case. The `Core::Apply` arm in
                    // `lower.rs` builds `term = app(term, la)` in a loop, so `f(a, b, c)` is
                    // `App(App(App(f,a),b),c)`; without this check every enclosing application pushes its
                    // separator on the way out, and the overshoot the doc comment bounds at one binder prefix
                    // becomes one space PER ARGUMENT. Depth is deliberately NOT re-checked here: the function
                    // and the argument sit at one depth, so a bail exactly there fires identically for both,
                    // and the effect is one stray space at the frontier bail site rather than a correctness
                    // gap — `cut` is already set by whichever bailed.
                    if self.out_of_bytes() {
                        continue;
                    }
                    self.out.push(' ');
                    self.enter(t, depth, Some(Dir::AppR));
                }
                Work::Leave { start, depth, parens, binds } => {
                    if binds {
                        self.scope.unbind();
                    }
                    if parens {
                        // Re-checked, not assumed: without this, a budget that fired inside the parentheses
                        // would still be followed by an unconditional `)`, and so would every enclosing pair —
                        // turning "one binder prefix of overshoot" into one closing paren PER NESTING LEVEL
                        // for a right-nested term (exactly the application chains a Church numeral or a cons
                        // chain builds). This is what keeps the bound the doc comment states actually true.
                        if self.out_of_bytes() {
                            continue;
                        }
                        self.push(")", C::Punct);
                    }
                    self.path.truncate(depth as usize);
                    self.record(start);
                }
            }
        }
    }

    /// Write `t` up to its first child, and leave the rest of it in `work`.
    fn enter(&mut self, t: &'a LambdaTerm, depth: u32, dir: Option<Dir>) {
        use crate::analysis::TokenClass as C;
        if self.bail(depth) {
            return;
        }
        if let Some(dir) = dir {
            self.path.truncate(depth as usize - 1);
            self.path.push(dir);
        }
        let start = self.out.len();
        let parens = Role::of(dir).parenthesizes(t);
        if parens {
            self.push("(", C::Punct);
            if self.out_of_bytes() {
                return;
            }
        }
        match t.node() {
            Node::Var(i) => {
                let name = self.scope.name(*i).map_or_else(|| Cow::Owned(format!("?{i}")), Cow::Borrowed);
                push_span(&mut self.out, &mut self.spans, &name, C::Ident);
                self.record(start);
            }
            Node::Abs(hint, body) => {
                let name = self.scope.bind(hint);
                push_span(&mut self.out, &mut self.spans, "\u{3bb}", C::Binder);
                push_span(&mut self.out, &mut self.spans, name, C::Binder);
                // The binder's `.` is punctuation, classified like `(` and `)` and like the TM printer's
                // `:`/`,`/`->`. The space after it is whitespace and stays outside the span: §6 asks for
                // coverage of everything EXCEPT whitespace.
                self.push(".", C::Punct);
                self.out.push(' ');
                self.work.push(Work::Leave { start, depth, parens, binds: true });
                self.work.push(Work::Enter { t: body, depth: depth + 1, dir: Some(Dir::AbsBody) });
            }
            Node::App(f, a, _) => {
                self.work.push(Work::Leave { start, depth, parens, binds: false });
                self.work.push(Work::Argument { t: a, depth: depth + 1 });
                self.work.push(Work::Enter { t: f, depth: depth + 1, dir: Some(Dir::AppL) });
            }
        }
    }

    /// Record the span of the node at `path`, whose text runs from `start` to here, if the caller asked for
    /// it and nothing has been cut.
    ///
    /// Every node that is written whole gets here once, after its closing paren, so the span covers
    /// everything written for that subterm.
    fn record(&mut self, start: usize) {
        if self.cut.is_none()
            && let Some(&id) = self.want.get(&self.path)
        {
            self.nodes.push((Span::new(start, self.out.len()), id));
        }
    }
}

/// The name a hint asks for: itself, or `v` for an empty one.
fn base_name(hint: &str) -> &str {
    if hint.is_empty() { "v" } else { hint }
}

/// The name a binder hinted `hint` is printed with: the hint itself (`v` for an empty one) when no binder
/// in scope has it, else the first of `hint0`, `hint1`, … that none has. THE ONE PLACE THE RULE LIVES, for
/// the printer and for `viewmodel::tree`, whose names must be the printer's (spec §4.3). The scope is
/// asked through `taken`, and `bound` is how many names are in it, counting any repeat.
///
/// **THE TREE CANNOT AFFORD A SCAN.** It builds a whole term at once, and a list literal's term nests
/// thousands of binders; scanning the scope for every candidate name would make the build grow with
/// roughly the cube of that depth. It keeps a count per name instead, so `taken` is a lookup.
pub(crate) fn fresh_by(hint: &str, bound: usize, taken: impl Fn(&str) -> bool) -> String {
    fresh_from(hint, || 0, bound, taken).0.into_owned()
}

/// `fresh_by` for a caller that knows `hint0` to `hint{start() - 1}` are all taken, so the search starts at
/// `hint{start()}`, asked only once the bare name is found taken. Also answers the index it chose, `None` for
/// the bare name.
fn fresh_from(
    hint: &str,
    start: impl FnOnce() -> usize,
    bound: usize,
    taken: impl Fn(&str) -> bool,
) -> (Cow<'_, str>, Option<usize>) {
    let base = base_name(hint);
    if !taken(base) {
        return (Cow::Borrowed(base), None);
    }
    // PIGEONHOLE, which is what lets this be a bounded loop rather than `0..` with an `unreachable!()`
    // tail: at most `bound` distinct names are taken, so among the `bound + 1` candidates
    // `base0 ..= base{bound}` at least one is unused. The search cannot fall through.
    //
    // The fallthrough therefore returns a value instead of panicking. It is unreachable by the argument
    // above, and a panic here would be a library-path abort in a printer — the one place a caller has
    // no way to recover — for a case that cannot arise.
    for k in start()..=bound {
        let cand = format!("{base}{k}");
        if !taken(&cand) {
            return (Cow::Owned(cand), Some(k));
        }
    }
    (Cow::Borrowed(base), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(src: &str) -> LambdaTerm {
        let (t, ds) = parse_lambda(src);
        assert!(ds.is_empty(), "diagnostics: {ds:?}");
        t.expect("expected a term")
    }

    /// Parse, desugar and lower `src`, which must be clean.
    fn lowered(src: &str) -> LambdaTerm {
        let (program, ds) = crate::parser::parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        crate::lambda::lower::lower(&crate::desugar::desugar(&program.expect("parsed"))).expect("lowers")
    }

    #[test]
    fn parses_identity_and_application() {
        assert_eq!(parse_ok("\\x. x"), abs("x", var(0)));
        // application is left-associative: a b c == (a b) c, with a,b,c bound
        assert_eq!(parse_ok("\\a.\\b.\\c. a b c"), abs("a", abs("b", abs("c", app(app(var(2), var(1)), var(0))))));
    }

    #[test]
    fn accepts_unicode_lambda() {
        assert_eq!(parse_ok("λx. x"), abs("x", var(0)));
    }

    /// The printer emits `λ` and the parser accepts both spellings. This is the ONLY test that pins
    /// either half: every other printing test is a round-trip or idempotency property, and those hold
    /// just as well if the printer emits `\` — so a printer emitting `\`, or a parser that dropped the
    /// ASCII alias, would leave the whole suite green without this.
    #[test]
    fn prints_lambda_but_accepts_both_binder_spellings() {
        let printed = print_lambda(&abs("x", var(0)));
        assert_eq!(printed, "λx. x");
        assert!(!printed.contains('\\'), "the printer must not emit a backslash binder: {printed:?}");
        // `\` stays a permanent input alias and denotes exactly the same term.
        assert_eq!(parse_ok("\\x. x"), parse_ok("λx. x"));
        // Mixed spellings in one term are fine — the two chars are interchangeable on input.
        assert_eq!(parse_ok("\\a. λb. a b"), parse_ok("λa. λb. a b"));
    }

    #[test]
    fn free_variable_is_a_diagnostic() {
        let (t, ds) = parse_lambda("\\x. y");
        assert!(t.is_none());
        assert!(ds.iter().any(|d| d.message.contains("unbound")), "diags: {ds:?}");
    }

    #[test]
    fn print_then_parse_round_trips() {
        let terms = [
            abs("x", var(0)),
            abs("f", abs("x", app(var(1), app(var(1), var(0))))), // church 2
            app(abs("x", var(0)), abs("y", var(0))),
        ];
        for t in terms {
            let printed = print_lambda(&t);
            let (reparsed, ds) = parse_lambda(&printed);
            assert!(ds.is_empty(), "printed {printed:?} -> diags {ds:?}");
            assert_eq!(reparsed.unwrap(), t, "round-trip failed for {printed:?}");
        }
    }

    #[test]
    fn print_is_idempotent() {
        let t = abs("f", abs("x", app(var(1), app(var(1), var(0)))));
        let once = print_lambda(&t);
        let (t2, _) = parse_lambda(&once);
        assert_eq!(print_lambda(&t2.unwrap()), once);
    }

    /// The text form must be able to express what this backend's own lowering emits: `lower.rs` binds
    /// store-passing state under `$store`, so every program with mutable state prints a `$` identifier
    /// `parse_lambda` must read back.
    #[test]
    fn printed_lowering_of_every_demo_reparses() {
        use crate::desugar::desugar;
        use crate::lambda::lower::lower;
        use crate::parser::parse;

        let demos = [
            "1 + 2 * 3",
            "let x = 1; let y = x + x; y * 3",
            "let mut x = 1; x = x + 10; x = x * 2; x",
            "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
            "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)",
            "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
            "[1, 2, 3]",
        ];
        for src in demos {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors for {src}: {ds:?}");
            let term = lower(&desugar(&prog.unwrap())).expect("every demo lowers");
            let printed = print_lambda(&term);
            let (reparsed, ds) = parse_lambda(&printed);
            assert!(ds.is_empty(), "printed lowering of {src:?} does not reparse: {ds:?}\n{printed}");
            assert_eq!(reparsed.unwrap(), term, "round-trip changed the term for {src:?}");
        }
    }

    #[test]
    fn unbound_variable_span_covers_the_identifier() {
        let src = "\\x. foo";
        let (t, ds) = parse_lambda(src);
        assert!(t.is_none());
        assert_eq!(ds.len(), 1);
        assert_eq!(&src[ds[0].span.start..ds[0].span.end], "foo", "span: {:?}", ds[0].span);
    }

    #[test]
    fn malformed_input_never_panics() {
        // Reaching the end without a panic is the assertion; each must yield diagnostics.
        for src in ["(x", "\\", "\\x", "\\x.", "", ")", "\\. x", "x y z ("] {
            let (_t, ds) = parse_lambda(src);
            let _ = ds;
        }
        assert!(!parse_lambda("(x").1.is_empty(), "unclosed paren should diagnose");
    }

    /// Past `MAX_PARSE_DEPTH` the answer is a diagnostic, however far past: the open levels are a `Vec`,
    /// so a hundred thousand of them, parentheses or binders, reach no native recursion.
    #[test]
    fn deeply_nested_input_is_a_diagnostic_not_a_stack_overflow() {
        let n = 100_000usize;
        for src in [format!("{}x{}", "(".repeat(n), ")".repeat(n)), format!("{}x", "\\x. ".repeat(n))] {
            let (t, ds) = parse_lambda(&src);
            assert!(t.is_none());
            assert!(ds.iter().any(|d| d.message.contains("too deeply")), "diags: {ds:?}");
        }
    }

    /// Both limits are exact. Text may open `MAX_PARSE_DEPTH` levels, the whole text and an abstraction's
    /// body among them, and a term may nest `MAX_TERM_DEPTH` deep, a juxtaposed argument a level like any
    /// other.
    #[test]
    fn the_nesting_limits_are_exact() {
        let too_deep = |src: &str, at: usize| {
            let (t, ds) = parse_lambda(src);
            assert!(t.is_none());
            assert_eq!(ds.len(), 1);
            assert_eq!(ds[0].message, "expression nested too deeply");
            assert_eq!(ds[0].span, Span::new(at, at), "the diagnostic sits where the limit was passed");
        };
        let parens = |n: usize| format!("\\x. {}x{}", "(".repeat(n), ")".repeat(n));
        let most = MAX_PARSE_DEPTH as usize - 2;
        assert_eq!(parse_lambda(&parens(most)), (Some(abs("x", var(0))), Vec::new()));
        too_deep(&parens(most + 1), "\\x. ".len() + most + 1);

        let spine = |n: usize| format!("\\a. {}", vec!["a"; n].join(" "));
        let (at_bound, ds) = parse_lambda(&spine(MAX_TERM_DEPTH as usize));
        assert!(ds.is_empty(), "{ds:?}");
        assert_eq!(at_bound.map(|t| t.depth()), Some(MAX_TERM_DEPTH));
        let past = spine(MAX_TERM_DEPTH as usize + 1);
        too_deep(&past, past.len());
    }

    /// **WHAT THE PRINTER WRITES WHOLE, THE PARSER READS**, up to the deepest term either accepts: the
    /// largest literal the lowering takes, whose numeral is `MAX_TERM_DEPTH` deep, and the three shapes that
    /// nest text fastest, each built to that depth.
    #[test]
    fn a_term_as_deep_as_the_printer_writes_round_trips() {
        let depth = MAX_TERM_DEPTH as usize;
        let mut terms = vec![crate::lambda::encode::church(crate::lambda::lower::MAX_LAMBDA_LITERAL)];
        // `f (f (… x))`, `λa. λa. … a`, and `(λa. (λa. … a) a) a`, a redex per two levels.
        let mut args = var(0);
        for _ in 0..depth - 2 {
            args = app(var(1), args);
        }
        terms.push(abs("f", abs("x", args)));
        let mut binders = var(0);
        for _ in 0..depth {
            binders = abs("a", binders);
        }
        terms.push(binders);
        let mut redexes = app(var(0), var(0));
        for _ in 0..(depth - 2) / 2 {
            redexes = app(abs("a", redexes), var(0));
        }
        terms.push(abs("a", redexes));
        for t in terms {
            assert_eq!(t.depth(), MAX_TERM_DEPTH, "the fixture must sit at the bound");
            let (printed, _, cut) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
            assert_eq!(cut, None, "a term at the bound prints whole");
            let (reparsed, ds) = parse_lambda(&printed);
            assert!(ds.is_empty(), "a {}-byte printing does not reparse: {ds:?}", printed.len());
            assert_eq!(reparsed, Some(t));
        }
    }

    use proptest::prelude::*;

    /// Binder hints the generator draws from. A single fixed hint can produce
    /// neither a `$`-prefixed lowering name nor a shadow collision, so it could not catch a lexer
    /// that rejects `$` or a freshening bug. Drawing independently at each binder means nested
    /// repeats — and therefore `fresh`'s rename path — occur naturally.
    const HINTS: [&str; 4] = ["v", "x", "$store", "_a1"];

    /// Generate closed de Bruijn terms of bounded depth.
    fn closed_term() -> impl Strategy<Value = LambdaTerm> {
        fn go(depth: u32, binders: u32) -> BoxedStrategy<LambdaTerm> {
            if depth == 0 {
                // Base case: a bound variable if any binder is in scope, else a trivial closed term.
                return if binders == 0 { Just(abs("x", var(0))).boxed() } else { (0..binders).prop_map(var).boxed() };
            }
            let abs_strat = (go(depth - 1, binders + 1), 0..HINTS.len()).prop_map(|(b, i)| abs(HINTS[i], b)).boxed();
            if binders == 0 {
                // No variable is in scope yet, so a closed term MUST introduce a binder here.
                return abs_strat;
            }
            let var_strat = (0..binders).prop_map(var).boxed();
            let app_strat = (go(depth - 1, binders), go(depth - 1, binders)).prop_map(|(f, a)| app(f, a)).boxed();
            prop_oneof![var_strat, abs_strat, app_strat].boxed()
        }
        go(4, 0)
    }

    /// The printer's rule as a scan of the scope: what a binder's name must be, whatever the printer keeps
    /// beside the scope to find it faster.
    fn fresh_by_scanning(hint: &str, names: &[String]) -> String {
        fresh_by(hint, names.len(), |cand| names.iter().any(|n| n == cand))
    }

    /// Every binder's name in the order the printer writes them, each chosen by `fresh_by_scanning`.
    fn names_by_scanning(t: &LambdaTerm, scope: &mut Vec<String>, out: &mut Vec<String>) {
        match t.node() {
            Node::Var(_) => {}
            Node::Abs(hint, body) => {
                let name = fresh_by_scanning(hint, scope);
                out.push(name.clone());
                scope.push(name);
                names_by_scanning(body, scope, out);
                scope.pop();
            }
            Node::App(f, a, _) => {
                names_by_scanning(f, scope, out);
                names_by_scanning(a, scope, out);
            }
        }
    }

    /// The binder names in `t`'s printing, in order: the `Binder` spans that are not the `λ` itself.
    fn printed_binder_names(t: &LambdaTerm) -> Vec<String> {
        let (text, spans) = print_lambda_mapped(t);
        spans
            .iter()
            .filter(|(_, class)| *class == crate::analysis::TokenClass::Binder)
            .map(|(s, _)| text[s.start..s.end].to_string())
            .filter(|name| name != "\u{3bb}")
            .collect()
    }

    /// Hints that collide with each other's renamings: `x0` is both a hint and what a second `x` becomes,
    /// and an empty hint prints as `v`.
    const CLASHING_HINTS: [&str; 6] = ["x", "x0", "x1", "", "v", "v0"];

    /// Terms that are mostly binders, nested and side by side, over `CLASHING_HINTS`. Up to twice `SCANNED`
    /// binders surround each, so scopes come in on both sides of the depth where the set takes over.
    fn clashing_binders() -> impl Strategy<Value = LambdaTerm> {
        let hint = || (0..CLASHING_HINTS.len()).prop_map(|i| CLASHING_HINTS[i]);
        let leaf = Just(abs("x", var(0))).boxed();
        let inside = leaf.prop_recursive(24, 96, 2, move |inner| {
            prop_oneof![
                3 => (inner.clone(), hint()).prop_map(|(b, h)| abs(h, b)),
                1 => (inner.clone(), inner).prop_map(|(f, a)| app(f, a)),
            ]
        });
        let around = proptest::collection::vec(hint(), 0..=2 * SCANNED);
        (inside, around).prop_map(|(t, around)| around.into_iter().fold(t, |t, h| abs(h, t)))
    }

    /// Past the scanned names a renamed binder asks about two: the bare hint, and the first number no
    /// binder of its hint has taken. A search that started from `a0` each time would find the same name
    /// after asking about every binder around it.
    #[test]
    fn the_search_for_a_name_starts_where_the_last_one_ended() {
        let mut scope = Scope::default();
        for _ in 0..=SCANNED {
            scope.bind("a");
        }
        for k in SCANNED..300 {
            let asked = std::cell::Cell::new(0);
            let (name, _) = scope.fresh("a", |cand| {
                asked.set(asked.get() + 1);
                scope.holds(cand)
            });
            assert_eq!((name.as_ref(), asked.get()), (format!("a{k}").as_str(), 2), "under {} binders", k + 1);
            assert_eq!(scope.bind("a"), format!("a{k}"));
        }
        // Out of scope again, each binder leaves the search where it found it.
        for k in (SCANNED..300).rev() {
            scope.unbind();
            let asked = std::cell::Cell::new(0);
            let (name, _) = scope.fresh("a", |cand| {
                asked.set(asked.get() + 1);
                scope.holds(cand)
            });
            assert_eq!((name.as_ref(), asked.get()), (format!("a{k}").as_str(), 2), "back under {} binders", k + 1);
        }
    }

    /// The first name that is looked up in the set and not compared is in scope like the others.
    #[test]
    fn the_first_name_past_the_scanned_ones_is_taken() {
        let mut t = abs("q", abs("q", var(0)));
        for k in 0..SCANNED {
            t = abs(format!("b{k}"), t);
        }
        assert_eq!(printed_binder_names(&t)[SCANNED..], ["q", "q0"]);
    }

    /// The names are `a`, `a0`, `a1`, … in order.
    #[test]
    fn a_nest_of_one_hint_is_numbered_in_order() {
        let mut t = var(0);
        for _ in 0..300 {
            t = abs("a", t);
        }
        let mut want = vec!["a".to_string()];
        want.extend((0..299).map(|k| format!("a{k}")));
        assert_eq!(printed_binder_names(&t), want);
    }

    proptest! {
        #[test]
        fn binder_names_are_the_ones_a_scan_of_the_scope_chooses(t in clashing_binders()) {
            let mut want = Vec::new();
            names_by_scanning(&t, &mut Vec::new(), &mut want);
            prop_assert_eq!(printed_binder_names(&t), want);
        }

        #[test]
        fn parse_print_round_trips(t in closed_term()) {
            let printed = print_lambda(&t);
            let (reparsed, ds) = parse_lambda(&printed);
            prop_assert!(ds.is_empty(), "printed {printed:?} -> {ds:?}");
            prop_assert_eq!(reparsed.unwrap(), t);
        }

        #[test]
        fn print_is_idempotent_prop(t in closed_term()) {
            let once = print_lambda(&t);
            let (t2, _) = parse_lambda(&once);
            prop_assert_eq!(print_lambda(&t2.unwrap()), once);
        }
    }

    #[test]
    fn print_lambda_mapped_agrees_and_classifies_binders_and_variables() {
        use crate::analysis::TokenClass;
        let t = abs("f", abs("x", app(var(1), var(0))));
        let (text, spans) = print_lambda_mapped(&t);
        assert_eq!(text, print_lambda(&t), "the wrapper must return the mapped form's text verbatim");
        assert_eq!(text, "λf. λx. f x");
        for w in spans.windows(2) {
            assert!(w[0].0.end <= w[1].0.start, "spans overlap or are unordered: {:?} then {:?}", w[0], w[1]);
        }
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        // Assert the whole sequence, not "some span has this class": `f` occurs twice — once as a binder,
        // once as a variable — so any per-text assertion is satisfied by the wrong occurrence. Only the
        // full ordered sequence pins which is which.
        assert_eq!(
            named,
            vec![
                ("λ", TokenClass::Binder),
                ("f", TokenClass::Binder),
                (".", TokenClass::Punct),
                ("λ", TokenClass::Binder),
                ("x", TokenClass::Binder),
                (".", TokenClass::Punct),
                ("f", TokenClass::Ident),
                ("x", TokenClass::Ident),
            ]
        );
    }

    /// The term above needs no parentheses, so nothing there pins that `(` and `)` are classified at
    /// all: deleting their spans entirely leaves the printed text unchanged and every other assertion
    /// satisfied. This term forces parens in BOTH positions the printer inserts them — an abstraction
    /// in function position and one in argument position — and asserts the whole sequence, so a
    /// dropped or misplaced paren span fails here.
    #[test]
    fn print_lambda_mapped_classifies_the_parentheses_it_inserts() {
        use crate::analysis::TokenClass;
        let t = app(abs("x", var(0)), abs("y", var(0)));
        let (text, spans) = print_lambda_mapped(&t);
        assert_eq!(text, print_lambda(&t), "the wrapper must return the mapped form's text verbatim");
        assert_eq!(text, "(λx. x) (λy. y)");
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        assert_eq!(
            named,
            vec![
                ("(", TokenClass::Punct),
                ("λ", TokenClass::Binder),
                ("x", TokenClass::Binder),
                (".", TokenClass::Punct),
                ("x", TokenClass::Ident),
                (")", TokenClass::Punct),
                ("(", TokenClass::Punct),
                ("λ", TokenClass::Binder),
                ("y", TokenClass::Binder),
                (".", TokenClass::Punct),
                ("y", TokenClass::Ident),
                (")", TokenClass::Punct),
            ]
        );
    }

    #[test]
    fn print_lambda_mapped_spans_stay_in_bounds_on_every_demo() {
        for src in ["1 + 2 * 3", "3 - 5", "let x = 1; let y = x + x; y * 3", "[1, 2, 3]"] {
            let (prog, ds) = crate::parser::parse(src);
            assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
            let term = crate::lambda::lower(&crate::desugar::desugar(&prog.unwrap())).expect("lowers");
            let (text, spans) = print_lambda_mapped(&term);
            assert_eq!(text, print_lambda(&term), "text differs for {src:?}");
            for (s, _) in &spans {
                assert!(s.end <= text.len() && s.start < s.end, "{src:?}: bad span {s:?}");
                assert!(text.is_char_boundary(s.start) && text.is_char_boundary(s.end), "{src:?}: {s:?} splits a char");
            }
        }
    }

    /// The depth bound is the CALLER'S, not `MAX_TERM_DEPTH`. Driving it at 3 rather than at 3,000 is
    /// the whole reason it is a parameter: the branch is reachable without building a term deep
    /// enough to be a hazard in its own right.
    #[test]
    fn the_depth_cap_is_the_callers_number() {
        let t = lowered("let x: Nat = 10; x");

        let (_, _, uncapped) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
        assert!(uncapped.is_none(), "an unreachable budget and an unreachable depth must not report truncation");

        let (shallow, _, capped) = print_lambda_capped(&t, usize::MAX, 3);
        assert_eq!(capped, Some(Cut::Depth), "a depth cap of 3 must fire on a term deeper than 3");
        assert!(!shallow.is_empty(), "the walk still writes what it reached before bailing");
    }

    #[test]
    fn capped_printing_stops_at_the_budget_and_says_so() {
        // A flat 200-element list, then `head` of it — a sizeable first-order term with no recursion —
        // built the way `printed_lowering_of_every_demo_reparses` builds every other term here:
        // `parse` -> `desugar` -> `lower`.
        let items = (0..200).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        let src = format!("let xs = [{items}]; head(xs)");
        let t = lowered(&src);

        let (full, _, full_truncated) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
        assert!(full_truncated.is_none(), "an unreachable budget must not report truncation");

        let (short, spans, truncated) = print_lambda_capped(&t, 64, MAX_TERM_DEPTH);
        assert_eq!(truncated, Some(Cut::Bytes), "a 64-byte budget on a term printing {} bytes must fire", full.len());
        assert!(short.len() < full.len(), "the capped output must be shorter than the full one");
        assert!(spans.iter().all(|(s, _)| s.end <= short.len()), "spans must stay inside the text");
    }

    /// The whole point: the budget bounds what is BUILT, not what is returned. A capped print of a term
    /// whose full printing is enormous must not first build the enormous string.
    #[test]
    fn the_budget_bounds_the_allocation_not_just_the_result() {
        // A single large Church numeral, built directly because the lowering declines a literal this
        // big: the byte budget is the printer's own bound, whatever term it is handed. A half-million-node
        // application chain (`encode::church` loops, it does not recurse) whose full printing would be
        // megabytes; this test never builds it, only the 128-byte-capped walk runs.
        let t = crate::lambda::encode::church(500_000);

        let (short, _, truncated) = print_lambda_capped(&t, 128, MAX_TERM_DEPTH);
        assert_eq!(truncated, Some(Cut::Bytes));
        // Overshoot is bounded by one binder prefix, not by the term's size — and in this region every
        // write is one byte behind its own check, so the output lands at or very near exactly 128 bytes.
        // A wider tolerance here would let the re-check before a closing paren regress unnoticed.
        assert!(
            short.len() <= 128 + 6,
            "expected at most one binder prefix of overshoot, got {} bytes at a 128-byte budget \
             (on this term, more is `)` written after the budget fired, one per enclosing pair)",
            short.len()
        );
    }

    /// Exact fit is NOT truncation, and length alone cannot tell the difference. A term whose complete
    /// printing is exactly `byte_budget` bytes finishes its walk with nothing cut; inferring truncation
    /// from `out.len() >= byte_budget` would report that as truncated, and inferring it from `>` would
    /// report a genuinely cut walk as complete. Only the walk knows, so the walk reports it.
    #[test]
    fn a_term_printing_to_exactly_the_budget_is_not_truncated() {
        // A small first-order term, built the same way the neighbouring tests build one: parse ->
        // desugar -> lower. Small enough that `exact - 1` is a meaningful, distinct budget.
        let t = lowered("[1, 2, 3]");

        let (full, _, full_truncated) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
        assert!(full_truncated.is_none(), "an unreachable budget must not report truncation");
        let exact = full.len();

        let (at_budget, _, truncated) = print_lambda_capped(&t, exact, MAX_TERM_DEPTH);
        assert!(truncated.is_none(), "a complete {exact}-byte printing at a {exact}-byte budget is not truncated");
        assert_eq!(at_budget, full, "and it must be the whole output");

        let (_under, _, truncated_under) = print_lambda_capped(&t, exact - 1, MAX_TERM_DEPTH);
        assert_eq!(truncated_under, Some(Cut::Bytes), "one byte less must truncate");
    }

    /// No printed byte moves. At a budget larger than the term, capped printing is byte-identical to
    /// `print_lambda_mapped` — text AND spans.
    #[test]
    fn an_unreachable_budget_is_identical_to_the_uncapped_printer() {
        use crate::desugar::desugar;
        use crate::lambda::lower::lower;
        use crate::parser::parse;

        let demos = ["1 + 2 * 3", "let x = 1; let y = x + x; y * 3", "if 2 > 1 { 10 } else { 20 }", "[1, 2, 3]"];
        for src in demos {
            let (program, _) = parse(src);
            let Some(program) = program else { continue };
            let Ok(t) = lower(&desugar(&program)) else { continue };
            let (want_text, want_spans) = print_lambda_mapped(&t);
            let (got_text, got_spans, truncated) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
            assert!(truncated.is_none(), "{src:?}");
            assert_eq!(got_text, want_text, "{src:?}: text moved");
            assert_eq!(got_spans, want_spans, "{src:?}: spans moved");
        }
    }

    /// Left-nested application chains are the case the closing paren's re-check does NOT cover, and they
    /// are the common one: the `Core::Apply` arm in `lower.rs` builds `term = app(term, la)` per argument, so
    /// every multi-argument call is left-nested. Without a budget re-check before the separator, each
    /// application pushes another space on the way out and overshoot grows with the argument count.
    #[test]
    fn a_left_nested_application_chain_overshoots_by_at_most_one_token() {
        // A user `fn` with eight parameters called with eight arguments, built the way the neighbouring
        // tests build one: parse -> desugar -> lower. `Core::Apply` lowers the call to a chain
        // App(App(App(...App(Var f, 1)...), 8) eight levels deep — the natural shape for "several
        // arguments", not a contrived one.
        let src = "fn f(a, b, c, d, e, g, h, i) { a } f(1, 2, 3, 4, 5, 6, 7, 8)";
        let t = lowered(src);

        // 8 bytes lands the walk exactly at the end of "(λf. f " — the chain's innermost spine leaf plus
        // its trailing separator — so the budget fires right as the walk starts back out through all
        // eight applications, and none writes past the point the budget fired.
        let (short, _, truncated) = print_lambda_capped(&t, 8, MAX_TERM_DEPTH);
        assert_eq!(truncated, Some(Cut::Bytes));
        // Pins the exact landing point, not just its length: a change to the lowering that moved where
        // the walk bails would pass the two bound checks below vacuously without this.
        assert_eq!(short, "(λf. f ", "the fixture's exact truncated output moved: {short:?}");
        // Every token in this fixture (identifiers, `.`, `(`, `)`, and the 2-byte `λ`) is short, so one
        // token of legitimate overshoot is bounded well under this; an overshoot that grows with the
        // argument count is not.
        assert!(short.len() <= 8 + 4, "overshoot grew with the chain: {} bytes at an 8-byte budget", short.len());
        assert!(!short.ends_with("  "), "consecutive separators mean a write after the budget fired: {short:?}");
    }

    /// Going down a left-nested spine's function positions writes ZERO bytes, so `out.len() >= budget` never
    /// gets a chance to fire during that descent, and at `usize::MAX` it never can: only the depth guard
    /// stops the walk.
    /// Built with `app`/`var` directly, not the parser, because the term is OPEN: `var(0)` here names no
    /// enclosing binder, and `parse_term` only ever produces a `Var` by resolving a name
    /// against `scope` — a free index is not something source text can spell, so this exact term
    /// is not parser-reachable.
    ///
    /// The parser refuses a term this deep, as it would the open one, so text is not how it gets here. A
    /// reduct is: `LambdaState::render` prints a cursor's term whatever depth reduction left it at.
    #[test]
    fn a_left_nested_spine_far_past_max_term_depth_is_cut_at_the_depth_cap() {
        let mut t = var(0);
        for _ in 0..(MAX_TERM_DEPTH as usize * 10) {
            t = app(t, var(0));
        }
        let (_, _, truncated) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
        assert_eq!(truncated, Some(Cut::Depth), "a spine far past MAX_TERM_DEPTH must report a depth cut");
    }

    /// **THE PRINTER TAKES NO NATIVE STACK PER LEVEL**, which is what lets the language server print in a
    /// browser worker any term it parsed. Each shape is deeper than the suite's 32 MiB threads could hold a
    /// call per level of, so a walk that recursed would abort here.
    #[test]
    fn a_term_of_any_depth_prints_without_recursing() {
        let depth = 200_000usize;
        let (mut args, mut spine, mut binders) = (var(0), var(0), var(0));
        for i in 0..depth {
            args = app(var(0), args);
            spine = app(spine, var(0));
            binders = abs(format!("b{i}"), binders);
        }
        // A free variable prints as `?0`. Every argument of the first but the last is in parentheses.
        let shapes = [(args, 5 * depth), (spine, 3 * depth + 2)];
        for (t, bytes) in shapes {
            let (text, _, cut) = print_lambda_capped(&t, usize::MAX, u32::MAX);
            assert_eq!((text.len(), cut), (bytes, None));
        }
        let (text, _, cut) = print_lambda_capped(&binders, usize::MAX, u32::MAX);
        assert_eq!((text.matches('\u{3bb}').count(), cut), (depth, None));
    }

    use std::collections::BTreeMap;

    use crate::lambda::term::{Dir, Path};

    /// Every path in `t`, paired with a synthetic `NodeId`, so a test can ask for the whole tree at
    /// once. Ids are assigned in walk order and mean nothing beyond being distinct.
    fn all_paths(t: &LambdaTerm) -> BTreeMap<u32, Path> {
        fn walk(t: &LambdaTerm, at: &mut Path, out: &mut Vec<Path>) {
            out.push(at.clone());
            match t.node() {
                Node::Var(_) => {}
                Node::Abs(_, body) => {
                    at.push(Dir::AbsBody);
                    walk(body, at, out);
                    at.pop();
                }
                Node::App(f, a, _) => {
                    at.push(Dir::AppL);
                    walk(f, at, out);
                    at.pop();
                    at.push(Dir::AppR);
                    walk(a, at, out);
                    at.pop();
                }
            }
        }
        let mut paths = Vec::new();
        walk(t, &mut Path::new(), &mut paths);
        paths.into_iter().enumerate().map(|(i, p)| (i as u32, p)).collect()
    }

    /// The subterm at `path`, or `None` if the path leaves the term.
    fn at_path<'a>(t: &'a LambdaTerm, path: &[Dir]) -> Option<&'a LambdaTerm> {
        let mut cur = t;
        for d in path {
            cur = match (d, cur.node()) {
                (Dir::AbsBody, Node::Abs(_, body)) => body,
                (Dir::AppL, Node::App(f, _, _)) => f,
                (Dir::AppR, Node::App(_, a, _)) => a,
                _ => return None,
            };
        }
        Some(cur)
    }

    #[test]
    fn an_empty_want_is_byte_identical_to_the_capped_printer() {
        // ONE WALKER, NOT TWO — the same property `an_unreachable_budget_is_identical_to_the_uncapped
        // _printer` pins one layer out. `print_lambda_capped` delegates here, so a divergence
        // would mean the recording path had quietly become a second printer.
        for src in ["\\x. x", "\\z. (\\f. \\x. f (f x)) (\\y. y) z", "\\a. \\b. a b (a b)"] {
            let t = parse_ok(src);
            let want: BTreeMap<u32, Path> = BTreeMap::new();
            for budget in [4, 16, 64, usize::MAX] {
                let (a, sa, ha) = print_lambda_capped(&t, budget, MAX_TERM_DEPTH);
                let (b, sb, hb, nodes) = print_lambda_linked(&t, budget, MAX_TERM_DEPTH, &want);
                assert_eq!(a, b, "{src:?} at budget {budget}");
                assert_eq!(sa, sb, "{src:?} spans at budget {budget}");
                assert_eq!(ha, hb, "{src:?} truncated at budget {budget}");
                assert!(nodes.is_empty(), "an empty want records nothing");
            }
        }
    }

    #[test]
    fn a_closed_subterms_recorded_span_is_exactly_its_own_printing() {
        // THE REPRINT ORACLE, AND WHY IT IS RESTRICTED TO CLOSED SUBTERMS. `Var(i)` is a de Bruijn
        // index resolved against the binders ambient where it is PRINTED, so re-rooting a subterm that
        // references an outer binder changes what it means: the body of `\x. x` prints `x` in context
        // and `?0` standalone, `?0` being this printer's deliberate marker for an index with no binder.
        // Comparing those would be testing de Bruijn semantics, not span recording. `maxfree() == 0` is
        // exactly the condition under which extraction is meaning-preserving.
        //
        // THE FIXTURES ARE CHOSEN SO THE RESTRICTION IS NOT A GUTTING. An application of closed terms
        // has closed subterms at the root, at both `App` arms, and at their arms in turn — which is
        // precisely the structure a swapped `AppL`/`AppR` push would corrupt. `checked` pins the count
        // so a future fixture edit cannot quietly reduce this to the trivial root case.
        let mut checked = 0;
        for (src, expect_closed) in
            [("\\x. x", 1), ("(\\x. x) (\\y. y y)", 3), ("(\\f. \\x. f (f x)) (\\y. y) (\\z. z)", 5)]
        {
            let t = parse_ok(src);
            let want = all_paths(&t);
            let (text, _, truncated, nodes) = print_lambda_linked(&t, usize::MAX, MAX_TERM_DEPTH, &want);
            assert!(truncated.is_none(), "{src:?} must print whole at an unreachable budget");
            assert_eq!(nodes.len(), want.len(), "{src:?}: every path recorded when nothing truncates");

            let mut closed_here = 0;
            for (span, id) in &nodes {
                let path = want.get(id).expect("recorded id must be one we asked for");
                let sub = at_path(&t, path).expect("recorded path must resolve");
                if sub.maxfree() != 0 {
                    continue;
                }
                // CLOSED IS NECESSARY, NOT SUFFICIENT, and the second reason is nothing to do with de
                // Bruijn. A subterm's ROLE in its parent decides its parentheses — `AppFn` wraps an
                // `Abs`, `Atom` wraps anything but a `Var`, `Term` (the root, and every `AbsBody`
                // slot) wraps nothing — and `print_lambda_mapped` always prints at `Term`, so it never
                // adds positional parens. That is the same "a recorded span includes the node's own
                // parentheses" contract `a_recorded_span_includes_the_nodes_own_parentheses` pins.
                //
                // THE ROLE IS PREDICTED, NOT TOLERATED. Accepting "the reprint, or the reprint in
                // parens" would pass a node that should be wrapped and is not, and one that should not
                // be and is — the exact `Role` dispatch this oracle exists to cover. The last step of
                // the path and the subterm's own kind determine the answer, so this stays an equality.
                let (base, _) = print_lambda_mapped(sub);
                let wrapped = match path.last() {
                    None | Some(Dir::AbsBody) => false,
                    Some(Dir::AppL) => matches!(sub.node(), Node::Abs(..)),
                    Some(Dir::AppR) => !matches!(sub.node(), Node::Var(_)),
                };
                let expected = if wrapped { format!("({base})") } else { base };
                assert_eq!(&text[span.start..span.end], expected, "{src:?}: path {path:?}");
                closed_here += 1;
            }
            assert_eq!(closed_here, expect_closed, "{src:?}: closed-subterm count changed");
            checked += closed_here;
        }
        assert_eq!(checked, 9, "the oracle must not go vacuous");
    }

    #[test]
    fn an_applications_arms_are_recorded_in_the_order_they_print() {
        // THE ORACLE FOR EVERY OTHER SUBTERM, and the one that actually catches a swapped arm. It needs
        // no reprinting, so it is unaffected by de Bruijn context: the function position is written
        // before the argument, so `AppL`'s span must end at or before `AppR`'s begins, and both must
        // sit strictly inside the parent's. Pushing `AppR` where `AppL` belongs makes the left child's
        // span come back under the right child's path, and this inverts.
        let mut arms = 0;
        for src in ["\\z. (\\f. \\x. f (f x)) (\\y. y) z", "\\a. \\b. a b (a b)", "\\f. \\g. \\h. f (g h) (\\q. q q)"] {
            let t = parse_ok(src);
            let want = all_paths(&t);
            let (_, _, _, nodes) = print_lambda_linked(&t, usize::MAX, MAX_TERM_DEPTH, &want);
            let by_path: BTreeMap<&Path, Span> =
                nodes.iter().map(|(s, id)| (want.get(id).expect("known id"), *s)).collect();
            for (path, parent) in &by_path {
                let mut l = (*path).clone();
                l.push(Dir::AppL);
                let mut r = (*path).clone();
                r.push(Dir::AppR);
                let (Some(ls), Some(rs)) = (by_path.get(&l), by_path.get(&r)) else { continue };
                assert!(ls.end <= rs.start, "{src:?}: {path:?} arms out of order — {ls:?} then {rs:?}");
                assert!(parent.start <= ls.start && rs.end <= parent.end, "{src:?}: {path:?} arms escape parent");
                arms += 1;
            }
        }
        assert!(arms >= 6, "only {arms} applications checked — the fixtures stopped exercising this");
    }

    #[test]
    fn an_ancestors_span_contains_its_descendants() {
        let t = parse_ok("\\z. (\\f. \\x. f (f x)) (\\y. y) z");
        let want = all_paths(&t);
        let (_, _, _, nodes) = print_lambda_linked(&t, usize::MAX, MAX_TERM_DEPTH, &want);
        let by_id: BTreeMap<u32, Span> = nodes.iter().map(|(s, id)| (*id, *s)).collect();
        for (outer, outer_path) in &want {
            for (inner, inner_path) in &want {
                if outer == inner || !inner_path.starts_with(outer_path) {
                    continue;
                }
                let (o, i) = match (by_id.get(outer), by_id.get(inner)) {
                    (Some(o), Some(i)) => (o, i),
                    _ => continue,
                };
                assert!(
                    o.start <= i.start && i.end <= o.end,
                    "path {outer_path:?} {o:?} must contain {inner_path:?} {i:?}"
                );
            }
        }
    }

    #[test]
    fn a_recorded_span_includes_the_nodes_own_parentheses() {
        // `\y. y` in argument position prints as `(λy. y)`, and the highlight must cover the parens:
        // lighting `λy. y` alone names a subterm that is not the one at that path.
        let t = parse_ok("\\f. f (\\y. y)");
        let mut want: BTreeMap<u32, Path> = BTreeMap::new();
        want.insert(7, vec![Dir::AbsBody, Dir::AppR]);
        let (text, _, _, nodes) = print_lambda_linked(&t, usize::MAX, MAX_TERM_DEPTH, &want);
        assert_eq!(text, "\u{3bb}f. f (\u{3bb}y. y)");
        let (span, id) = nodes.first().copied().expect("the argument must be recorded");
        assert_eq!(id, 7);
        assert_eq!(&text[span.start..span.end], "(\u{3bb}y. y)");
    }

    #[test]
    fn a_node_past_the_cut_records_nothing_rather_than_a_clamped_span() {
        // Pins an exact, named shape, not a count inequality. `nodes.len() < want.len()` is also satisfied by
        // a "records nothing, ever" implementation (`nodes: Vec::new()` unconditionally), since `0 <
        // want.len()` is vacuously true for any non-trivial term. A per-node loop checking only `span.end <=
        // text.len()` cannot tell "never recorded" from "recorded but clamped to the cut": a clamped span
        // satisfies that bound BY CONSTRUCTION, since clamping means "trim the end to fit inside the text".
        // Both bugs this doc paragraph rules out would pass it.
        //
        // This form instead picks a budget where the walk gets partway, and pins both halves by
        // identity: the completed subterm is recorded with its EXACT span and text, and the cut
        // subterm is ABSENT from `nodes` — not present with an end pinned to where the walk stopped.
        // Budget 10 on `\f. f (\y. y)` produces exactly `"λf. f (λy. "` (13 bytes) and stops inside the inner
        // `Abs`'s body write, so `Var f` at `[AbsBody, AppL]` finishes and is recorded, while `(\y. y)` at
        // `[AbsBody, AppR]` — whose opening paren is written but whose own recording site never runs because
        // `cut` is already set when the walk leaves it — is cut and must not appear at all. A clamping
        // implementation would instead record it as `(7, 13)`, i.e. `"(λy. "`.
        let t = parse_ok("\\f. f (\\y. y)");
        let want = all_paths(&t);
        let (text, _, truncated, nodes) = print_lambda_linked(&t, 10, MAX_TERM_DEPTH, &want);
        assert_eq!(truncated, Some(Cut::Bytes), "budget 10 must truncate this term");
        assert_eq!(text, "\u{3bb}f. f (\u{3bb}y. ", "budget 10's exact truncated text changed");
        assert!(!nodes.is_empty(), "a walk that gets partway must record the part it completed");

        let path_id =
            |path: &Path| want.iter().find(|(_, p)| *p == path).map(|(id, _)| *id).expect("path must be in `want`");

        let f_id = path_id(&vec![Dir::AbsBody, Dir::AppL]);
        let (span, id) = nodes[0];
        assert_eq!(id, f_id, "the one recorded node must be `f`, not some other path");
        assert_eq!(span, Span::new(5, 6), "`f`'s span must be exactly where it was printed");
        assert_eq!(&text[span.start..span.end], "f", "the recorded span must slice back to \"f\" itself");

        // Checked BEFORE the exact-count assertion below: a clamping implementation still records
        // `f` correctly (it is never cut) but ALSO records the cut `(\y. y)`, so the count check alone
        // would catch that bug too — this assertion is what proves it is caught for the right reason,
        // by naming the exact path that must be missing rather than just noticing the total is off.
        let cut_id = path_id(&vec![Dir::AbsBody, Dir::AppR]);
        assert!(
            nodes.iter().all(|(_, id)| *id != cut_id),
            "`(\\y. y)` was cut by the budget and must be ABSENT, not recorded with a span clamped to the cut"
        );

        assert_eq!(nodes.len(), 1, "exactly one path completes before budget 10 cuts this term");
    }

    /// The two producers of a cut are different kinds of object, so a caller must be able to tell them
    /// apart. Only the BYTE cut is reliably malformed (the walk re-checks bytes before a closing paren
    /// and does not re-check depth); a DEPTH cut can come out well-formed and reparse into a different,
    /// shorter term. `trace.rs`'s `depth_capped` draws exactly this distinction for `HitCap`.
    #[test]
    fn a_cut_names_the_limit_that_fired() {
        let t = lowered("let x: Nat = 10; x");

        let (_, _, none) = print_lambda_capped(&t, usize::MAX, MAX_TERM_DEPTH);
        assert_eq!(none, None, "a walk that ran to completion was not cut");

        let (_, _, by_depth) = print_lambda_capped(&t, usize::MAX, 3);
        assert_eq!(by_depth, Some(Cut::Depth), "an unreachable byte budget leaves depth as the only cause");

        let (_, _, by_bytes) = print_lambda_capped(&t, 8, MAX_TERM_DEPTH);
        assert_eq!(by_bytes, Some(Cut::Bytes), "an unreachable depth cap leaves bytes as the only cause");
    }

    /// FIRST CAUSE WINS, which is only observable when both limits fire at the SAME `bail()` call —
    /// not merely reachable somewhere in the same print. The walk continues at siblings after a bail,
    /// so without the rule the reported cause would be whichever subtree bailed LAST; that is a
    /// different property from precedence at one site, and does not pin the order `bail` checks in.
    ///
    /// The numbers are chosen so both conditions are true at the one deciding call. `church(10)`'s two
    /// `Abs` prefixes write `"λf. λx. "` — 10 bytes — before the walk reaches the application chain, so
    /// the `bail(depth)` call guarding that chain's root sees `depth == 2` and `out.len() == 10`. Budget
    /// 8 makes `out.len() >= budget` true there (`10 >= 8`), and depth cap 1 makes `depth > depth_cap`
    /// true there too (`2 > 1`) — both at that identical call, not one at an earlier bail and the other
    /// at a later one. (Depth cap 3 would make only the byte condition true at that call —
    /// the test would pass but not exercise precedence, only walk order.) `bail` tests bytes before
    /// depth, so bytes is the answer.
    #[test]
    fn when_both_limits_fire_the_byte_cause_is_the_one_reported() {
        let t = crate::lambda::lower::lower(&crate::core::Core::Nat(0, 10)).expect("lowers");

        // Both true at the same bail() call: see the doc comment above for the byte/depth trace.
        let (_, _, both) = print_lambda_capped(&t, 8, 1);
        assert_eq!(both, Some(Cut::Bytes), "bytes is tested before depth at the same bail site");
    }
}
