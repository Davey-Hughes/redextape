//! Which stores of a region that cannot fault `lower.rs` works out to their slots, and which it hands on for
//! the reads to run. Two analyses over Core alone: what an expression is certain to read, and which of a
//! loop's tests read something an earlier turn set.
//!
//! The reducer shares nothing, so a store handed on unworked runs the statements that built it again at each
//! read. Working it out runs them once, but it runs them whether or not anything reads the store, and λ
//! answers a program whose endless loop nothing reads. So a store is worked out only where a read of it is
//! certain: any read of a slot already runs the whole `if` or loop that built the store, so nothing new runs,
//! whether or not the loop ends. Where nothing would read the store twice, working it out only costs steps
//! and nests the term deeper, and a long plain loop would stop at `MAX_TERM_DEPTH`. So a turn is worked out
//! only for a test that would otherwise run the turns before it again.
//!
//! In a turn that is worked out, so is the store that each `let mut` and assignment changes and that each
//! statement leaves, where a read of it is certain: left to the end of the turn, every statement would put each
//! slot one projection deeper, and the more a turn does the fewer turns would fit in `MAX_TERM_DEPTH`. Only the
//! store is worked out: the value a slot gets is handed on as it stands, since it may be that nothing reads it.
//!
//! Every walk here recurses on Core that `too_deep_node` has bounded.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::lower::{a_prelude_name, first_free_mention};
use crate::core::{BinOp, Core, NodeId};

/// The variables an expression is certain to read whenever its value is needed, by name.
type Reads<'a> = BTreeSet<&'a str>;

/// What `Calls` knows of a call's callee.
enum Callee {
    /// The prelude function of this name, without its `$`: the call builds or takes apart a value, and runs
    /// no code of the program's.
    Prelude(String),
    /// A `fn`, and which of its parameters its body is certain to read.
    Function(Rc<[bool]>),
}

/// Every call whose callee is a prelude function or a `fn` with a body read before the call, found through
/// scope: a closure, a parameter or a `fn` of the program's own may have either's name. A call of itself or
/// of a later member of its group is left out, as is one of anything else, and is not certain to read.
#[derive(Default)]
pub(super) struct Calls(HashMap<NodeId, Callee>);

impl Calls {
    pub(super) fn of(core: &Core) -> Calls {
        let mut calls = Calls::default();
        calls.resolve(core, &mut Vec::new());
        calls
    }

    /// `scope` holds each name bound here, innermost last, with its parameters' reads if it is a `fn` whose
    /// body has been read.
    fn resolve<'a>(&mut self, node: &'a Core, scope: &mut Vec<(&'a str, Option<Rc<[bool]>>)>) {
        let outer = scope.len();
        match node {
            Core::Apply(id, callee, _) => {
                if let Core::Var(_, name) = callee.as_ref() {
                    match scope.iter().rev().find(|(bound, _)| bound == name) {
                        Some((_, Some(reads))) => {
                            self.0.insert(*id, Callee::Function(Rc::clone(reads)));
                        }
                        None if a_prelude_name(name) => {
                            self.0.insert(*id, Callee::Prelude(name.trim_start_matches('$').to_string()));
                        }
                        _ => {}
                    }
                }
                node.for_each_child(&mut |c| self.resolve(c, scope));
            }
            Core::Let { name, value, body, .. } => {
                self.resolve(value, scope);
                scope.push((name, None));
                self.resolve(body, scope);
            }
            Core::Lambda(_, params, body) => {
                scope.extend(params.iter().map(|p| (p.as_str(), None)));
                self.resolve(body, scope);
            }
            Core::LetRec { name, value, body, .. } => {
                scope.push((name, None));
                self.resolve(value, scope);
                scope[outer].1 = self.parameters_read(value);
                self.resolve(body, scope);
            }
            Core::LetRecGroup(_, bindings, body) => {
                scope.extend(bindings.iter().map(|(name, _)| (name.as_str(), None)));
                for (i, (_, value)) in bindings.iter().enumerate() {
                    self.resolve(value, scope);
                    scope[outer + i].1 = self.parameters_read(value);
                }
                self.resolve(body, scope);
            }
            _ => node.for_each_child(&mut |c| self.resolve(c, scope)),
        }
        scope.truncate(outer);
    }

    /// The prelude function the call `id` calls, if it calls one.
    fn prelude(&self, id: NodeId) -> Option<&str> {
        match self.0.get(&id) {
            Some(Callee::Prelude(name)) => Some(name),
            _ => None,
        }
    }

    fn parameters_read(&self, function: &Core) -> Option<Rc<[bool]>> {
        let Core::Lambda(_, params, body) = function else { return None };
        let reads = self.reads(body);
        // Of parameters that share a name, the body's reads are of the last: λ drops the arguments for the others.
        let read = |(i, p): (usize, &String)| reads.contains(p.as_str()) && !params[i + 1..].contains(p);
        Some(params.iter().enumerate().map(read).collect())
    }

    /// What `node`, whose value is needed, is certain to read. Anything not listed reads nothing for certain:
    /// a literal, a closure, a pair or a `cons` is a value as it stands, and a fault reads nothing.
    fn reads<'a>(&self, node: &'a Core) -> Reads<'a> {
        match node {
            Core::Var(_, name) => Reads::from([name.as_str()]),
            Core::BinOp(_, op, a, b) => match op {
                // `encode.rs` applies one numeral to the other. `m + n` and `m * n` apply `m`, which at 0
                // never reaches `n`; `m < n` applies `n`, `m > n` applies `m` and `/` and `%` test the
                // divisor first, and what the applied one stands beside is read only where it is not 0.
                BinOp::Add | BinOp::Mul => self.reads(a),
                BinOp::Gt if !above_zero(a) => self.reads(a),
                BinOp::Lt if !above_zero(b) => self.reads(b),
                BinOp::Div | BinOp::Mod => self.reads(b),
                _ => union(self.reads(a), self.reads(b)),
            },
            Core::If(_, test, then, other) => union(self.reads(test), both(&self.reads(then), &self.reads(other))),
            Core::Apply(id, _, args) => match self.0.get(id) {
                Some(Callee::Prelude(name)) if matches!(name.as_str(), "is_empty" | "head" | "tail") => {
                    args.iter().fold(Reads::new(), |r, a| union(r, self.reads(a)))
                }
                Some(Callee::Function(params)) if params.len() == args.len() => args
                    .iter()
                    .zip(params.iter())
                    .filter(|&(_, read)| *read)
                    .fold(Reads::new(), |r, (a, _)| union(r, self.reads(a))),
                _ => Reads::new(),
            },
            Core::Let { mutable: false, name, value, body, .. } => self.before_set(self.reads(body), name, value),
            Core::LetRec { name, body, .. } => {
                let mut reads = self.reads(body);
                reads.remove(name.as_str());
                reads
            }
            Core::LetRecGroup(_, bindings, body) => {
                let mut reads = self.reads(body);
                reads.retain(|name| !bindings.iter().any(|(bound, _)| bound == name));
                reads
            }
            Core::Demand(_, _, inner) => self.reads(inner),
            Core::Let { mutable: true, .. } | Core::Assign(..) | Core::While(..) | Core::Seq(..) => {
                Region::new(node, self, false).value(node)
            }
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Lambda(..) | Core::Fail(..) => {
                Reads::new()
            }
        }
    }

    /// `after` as it stands before `name = value`: a read of `name` is a read of what `value` reads.
    fn before_set<'a>(&self, mut after: Reads<'a>, name: &str, value: &'a Core) -> Reads<'a> {
        if after.remove(name) {
            after.append(&mut self.reads(value));
        }
        after
    }
}

/// The nodes of the region at `region` that work a store out: a `While` the one each turn leaves, a `Seq` the
/// one its first statement leaves, and a `let mut` or an assignment the one it changes.
pub(super) fn worked_out(region: &Core, calls: &Calls) -> HashSet<NodeId> {
    let mut walk = Region::new(region, calls, true);
    walk.value(region);
    walk.worked
}

fn above_zero(n: &Core) -> bool {
    matches!(n, Core::Nat(_, n) if *n > 0)
}

fn union<'a>(mut a: Reads<'a>, mut b: Reads<'a>) -> Reads<'a> {
    a.append(&mut b);
    a
}

fn both<'a>(a: &Reads<'a>, b: &Reads<'a>) -> Reads<'a> {
    a.intersection(b).copied().collect()
}

/// What follows a statement.
struct After<'a> {
    /// What it is certain to read.
    reads: Reads<'a>,
    /// Whether it is the region's value and nothing else, reading the store at most once and calling no `fn`
    /// or closure. Such a value would run the statement once anyway.
    read_once: bool,
}

/// Where a statement stands.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// In no loop of the region: an `if` or a loop here may have its store worked out.
    OutsideLoops,
    /// In a turn that is worked out: so may every statement.
    WorkedTurn,
    /// In a turn left alone, which is left whole: working out one store inside it still runs the turns before
    /// it at each read, over a term that nests deeper.
    PlainTurn,
}

/// One region, walked from its end: each statement is met with what follows it.
struct Region<'a, 'c> {
    /// The store's slots. Anything else bound in the region is a value, whatever statements stand between.
    slots: HashSet<&'a str>,
    calls: &'c Calls,
    /// Whether to find the stores to work out, or only what the region's value is certain to read.
    choosing: bool,
    place: Place,
    worked: HashSet<NodeId>,
    /// Where `choosing`, a number for every name bound or assigned in the region, the slots' first.
    numbers: HashMap<&'a str, usize>,
    /// What `run_turns` has gathered of each inner loop's body, kept because every loop around it asks again.
    set_from: HashMap<NodeId, SetFrom>,
}

impl<'a, 'c> Region<'a, 'c> {
    fn new(region: &'a Core, calls: &'c Calls, choosing: bool) -> Region<'a, 'c> {
        let slots = slots(region);
        let numbers = if choosing { numbers(region, &slots) } else { HashMap::new() };
        let (worked, set_from) = (HashSet::new(), HashMap::new());
        Region { slots, calls, choosing, place: Place::OutsideLoops, worked, numbers, set_from }
    }

    fn reads_a_slot(&self, reads: &Reads<'_>) -> bool {
        reads.iter().any(|name| self.slots.contains(name))
    }

    fn mentions_a_slot(&self, node: &Core) -> bool {
        mentions(node, &|name| self.slots.contains(name))
    }

    /// `node` where it gives the region's value, as `lower_region_body` lowers it in `Pos::Value`.
    fn value(&mut self, node: &'a Core) -> Reads<'a> {
        match node {
            Core::Let { name, value, body, .. } => {
                let after = self.value(body);
                self.calls.before_set(after, name, value)
            }
            Core::Seq(id, first, then) => {
                let after = After { reads: self.value(then), read_once: self.reads_once(then) };
                self.statement(*id, first, after).0.reads
            }
            Core::If(_, test, then, other) => {
                let (then, other) = (self.value(then), self.value(other));
                union(self.calls.reads(test), both(&then, &other))
            }
            Core::Demand(_, _, inner) => self.value(inner),
            // The value of either is unit, and the store it leaves is dropped.
            Core::Assign(..) | Core::While(..) => Reads::new(),
            _ => self.calls.reads(node),
        }
    }

    /// `first` of the `Seq` `id`, ahead of `after`: what it and `after` read, and whether it holds a test.
    fn statement(&mut self, id: NodeId, first: &'a Core, after: After<'a>) -> (After<'a>, bool) {
        let shared = !after.read_once && self.reads_a_slot(&after.reads);
        let (before, tests) = self.store(first, after);
        let helps = match self.place {
            Place::OutsideLoops => tests,
            Place::WorkedTurn => true,
            Place::PlainTurn => false,
        };
        if helps && shared {
            self.worked.insert(id);
        }
        (before, tests)
    }

    /// The `let mut` or assignment `id`, `reads` being what it and all after it are certain to read. Where that
    /// holds a slot, the store it changes is read whether or not it is worked out here.
    fn changes_the_store(&mut self, id: NodeId, reads: &Reads<'_>) {
        if self.place == Place::WorkedTurn && self.reads_a_slot(reads) {
            self.worked.insert(id);
        }
    }

    /// `node` where it leaves a store, as in `Pos::Store`, ahead of `after`: what the two are certain to read,
    /// and whether `node` is or holds an `If` or a `While`.
    fn store(&mut self, node: &'a Core, mut after: After<'a>) -> (After<'a>, bool) {
        match node {
            Core::Let { mutable, id, name, value, body, .. } => {
                // An immutable name may stand for another binding after the block it is in.
                let outer = !mutable && after.reads.remove(name.as_str());
                let (after, tests) = self.store(body, after);
                let mut reads = self.calls.before_set(after.reads, name, value);
                if *mutable {
                    self.changes_the_store(*id, &reads);
                }
                if outer {
                    reads.insert(name);
                }
                (After { reads, read_once: false }, tests)
            }
            Core::Seq(id, first, then) => {
                let (after, then_tests) = self.store(then, after);
                let (before, tests) = self.statement(*id, first, after);
                (before, tests || then_tests)
            }
            Core::Assign(id, name, value) => {
                let reads = self.calls.before_set(after.reads, name, value);
                self.changes_the_store(*id, &reads);
                (After { reads, read_once: false }, false)
            }
            Core::If(_, test, then, other) => {
                let read = self.reads_a_slot(&after.reads);
                let branch = |after: &After<'a>| After { reads: after.reads.clone(), read_once: after.read_once };
                let then = self.store(then, branch(&after)).0.reads;
                let other = self.store(other, branch(&after)).0.reads;
                if read {
                    after.reads = union(self.calls.reads(test), both(&then, &other));
                }
                (After { reads: after.reads, read_once: false }, true)
            }
            Core::While(id, test, body) => {
                if self.choosing {
                    self.turn(*id, test, body);
                }
                if self.reads_a_slot(&after.reads) {
                    after.reads.retain(|name| !self.slots.contains(name));
                    after.reads.append(&mut self.calls.reads(test));
                }
                (After { reads: after.reads, read_once: false }, true)
            }
            Core::Demand(_, _, inner) => self.store(inner, after),
            Core::Fail(..) => (After { reads: Reads::new(), read_once: false }, false),
            // Anything else leaves the store as it was.
            _ => (after, false),
        }
    }

    /// The loop at `id`: whether the store a turn leaves is worked out, and those of its body's statements.
    fn turn(&mut self, id: NodeId, test: &'a Core, body: &'a Core) {
        let reads = self.next_test_reads(test);
        let worked = self.reads_a_slot(&reads) && self.a_test_reads_an_earlier_turn(body);
        if worked {
            self.worked.insert(id);
        }
        let place = if worked { Place::WorkedTurn } else { Place::PlainTurn };
        let outer = std::mem::replace(&mut self.place, place);
        self.store(body, After { reads, read_once: false });
        self.place = outer;
    }

    /// What a loop's test is certain to read after a turn, which it has just let run. So where `n` has not
    /// changed since, `i < n` read both; and `a && b` read `a`, which may have turned false.
    fn next_test_reads(&self, test: &'a Core) -> Reads<'a> {
        match test {
            Core::If(_, a, _, other) if matches!(other.as_ref(), Core::Bool(_, false)) => self.next_test_reads(a),
            Core::BinOp(_, BinOp::Lt, a, b) if !self.mentions_a_slot(b) => {
                union(self.calls.reads(a), self.calls.reads(b))
            }
            Core::BinOp(_, BinOp::Gt, a, b) if !self.mentions_a_slot(a) => {
                union(self.calls.reads(a), self.calls.reads(b))
            }
            _ => self.calls.reads(test),
        }
    }

    /// Whether `value`, the region's, reads the store at most once and calls no `fn` or closure. A `let` in it
    /// may read what it binds more than once.
    fn reads_once(&self, value: &Core) -> bool {
        let (mut stack, mut reads) = (vec![value], 0);
        while let Some(node) = stack.pop() {
            match node {
                Core::Var(_, name) => reads += usize::from(self.slots.contains(name.as_str())),
                Core::Apply(id, _, args) if self.calls.prelude(*id).is_some() => {
                    stack.extend(args);
                }
                Core::BinOp(..) | Core::If(..) | Core::Demand(..) => node.for_each_child(&mut |c| stack.push(c)),
                Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
                _ => return false,
            }
        }
        reads <= 1
    }

    /// Whether a test that every turn of the loop with this body reaches reads a variable the loop carries from
    /// turn to turn, itself or through what the turn set from it. A variable that every turn sets afresh is
    /// not carried.
    fn a_test_reads_an_earlier_turn(&mut self, body: &'a Core) -> bool {
        let slots = Part::BOTH.len() * self.slots.len();
        let mut old: Vec<bool> = (0..Part::BOTH.len() * self.numbers.len()).map(|at| at < slots).collect();
        self.run(body, &mut old);
        self.run(body, &mut old)
    }

    /// Run `node`'s statements over `old`, the variables whose value may come from an earlier turn. Whether a
    /// test that `node` always reaches reads one.
    ///
    /// What an `If` or a `While` sets may be left as it was, so it adds to `old` and takes nothing from it, save
    /// where the part of its test that always runs reads nothing older than the turn. That part comes out the
    /// same on every turn, as a `for j in 0..2`'s does, so where it settles the test, a variable set afresh
    /// under it is set afresh by every turn, or else by none.
    fn run(&mut self, node: &'a Core, old: &mut Old) -> bool {
        match node {
            Core::Let { mutable, name, value, body, .. } => {
                let outer = Part::BOTH.map(|part| self.is_old(name, part, old));
                self.set(name, value, old);
                let read = self.run(body, old);
                if !mutable {
                    self.put(name, outer, old);
                }
                read
            }
            Core::Seq(_, first, then) => {
                let read = self.run(first, old);
                self.run(then, old) || read
            }
            Core::Assign(_, name, value) => {
                self.set(name, value, old);
                false
            }
            Core::If(_, test, then, other) => {
                let read = self.test_reads(test, old);
                let (mut a, mut b) = (old.to_vec(), old.to_vec());
                self.run(then, &mut a);
                self.run(other, &mut b);
                for (old, (a, b)) in old.iter_mut().zip(a.into_iter().zip(b)) {
                    *old = if *old { read || (a && b) } else { a || b };
                }
                read
            }
            Core::While(id, test, body) => {
                let read = self.test_reads(test, old);
                let before = old.to_vec();
                self.run_turns(*id, body, old);
                if !read {
                    let mut end = old.to_vec();
                    self.run(body, &mut end);
                    // A variable may be fresh in `before` only because the first pass took this loop to set it.
                    // A loop that no turn enters leaves it carried, so one it sets from an old variable stays old.
                    for (old, (before, end)) in old.iter_mut().zip(before.into_iter().zip(end)) {
                        *old &= !before || end;
                    }
                }
                read
            }
            Core::Demand(_, _, inner) => self.run(inner, old),
            _ => false,
        }
    }

    fn is_old(&self, name: &str, part: Part, old: &Old) -> bool {
        self.numbers.get(name).is_some_and(|&number| old[part.of(number)])
    }

    fn put(&self, name: &str, parts: [bool; 2], old: &mut Old) {
        if let Some(&number) = self.numbers.get(name) {
            for (part, is_old) in Part::BOTH.into_iter().zip(parts) {
                old[part.of(number)] = is_old;
            }
        }
    }

    fn set(&self, name: &str, value: &Core, old: &mut Old) {
        self.put(name, [self.holds_old(value, old), self.cell_is_old(value, old)], old);
    }

    /// Any number of turns of the inner loop `id`, over `old`: a slot set anywhere in its `body` from an old
    /// variable is old, and so is one set from that.
    fn run_turns(&mut self, id: NodeId, body: &'a Core, old: &mut Old) {
        let numbers = &self.numbers;
        let set_from = self.set_from.entry(id).or_insert_with(|| set_from(body, numbers));
        let is_old = |&&(from, _): &&(usize, usize)| old[Part::Whole.of(from)];
        let mut next: Vec<usize> = set_from.iter().filter(is_old).map(|&(_, to)| to).collect();
        let mut reached = vec![false; numbers.len()];
        while let Some(name) = next.pop() {
            if !std::mem::replace(&mut reached[name], true) {
                let first = set_from.partition_point(|&(from, _)| from < name);
                next.extend(set_from[first..].iter().take_while(|&&(from, _)| from == name).map(|&(_, to)| to));
            }
        }
        for slot in (0..self.slots.len()).filter(|&slot| reached[slot]) {
            for part in Part::BOTH {
                old[part.of(slot)] = true;
            }
        }
    }

    /// Whether `test` reads one of `old` in the part of it that always runs: of `a && b` and `a || b`, `a`.
    fn test_reads(&self, test: &Core, old: &Old) -> bool {
        let mut stack = vec![test];
        while let Some(node) = stack.pop() {
            match node {
                Core::Var(_, name) if self.is_old(name, Part::Whole, old) => return true,
                Core::If(_, test, ..) => stack.push(test),
                Core::Lambda(..) => {}
                Core::Apply(id, _, args) if self.calls.prelude(*id) == Some("is_empty") => {
                    if args.iter().any(|list| self.cell_is_old(list, old)) {
                        return true;
                    }
                }
                _ => node.for_each_child(&mut |c| stack.push(c)),
            }
        }
        false
    }

    /// Whether `list`'s outer cell may come from an earlier turn: that of a `cons` does not, whatever it holds.
    fn cell_is_old(&self, list: &Core, old: &Old) -> bool {
        match list {
            Core::Var(_, name) => self.is_old(name, Part::Cell, old),
            Core::Apply(id, ..) if self.calls.prelude(*id) == Some("cons") => false,
            _ => self.holds_old(list, old),
        }
    }

    fn holds_old(&self, value: &Core, old: &Old) -> bool {
        mentions(value, &|name| self.is_old(name, Part::Whole, old))
    }
}

/// A part of a variable's value: all of it, or, of a list, only whether its outer cell is a `cons` or `nil`,
/// which is all `is_empty` reads. A `for x in [a, b]` builds its list anew each turn from items that may be
/// old, and its first test reads no item.
#[derive(Clone, Copy)]
enum Part {
    Whole,
    Cell,
}

impl Part {
    const BOTH: [Part; 2] = [Part::Whole, Part::Cell];

    /// Where an `Old` holds this part of the variable with this number.
    fn of(self, number: usize) -> usize {
        Part::BOTH.len() * number + self as usize
    }
}

/// Whether each part of each variable (`Part::of`) may come from an earlier turn of a loop. A nest of loops
/// copies one at every loop for every loop around it, so it holds numbers and no names.
type Old = [bool];

/// The assignments and `let`s of a loop's body: the number of each variable a value mentions, with that of
/// the variable it is given to, in order.
type SetFrom = Vec<(usize, usize)>;

fn set_from(body: &Core, numbers: &HashMap<&str, usize>) -> SetFrom {
    let (mut stack, mut set_from) = (vec![body], Vec::new());
    while let Some(node) = stack.pop() {
        if let Core::Assign(_, name, value) | Core::Let { name, value, .. } = node
            && let Some(&to) = numbers.get(name.as_str())
        {
            let mut parts = vec![value.as_ref()];
            while let Some(part) = parts.pop() {
                if let Core::Var(_, from) = part
                    && let Some(&from) = numbers.get(from.as_str())
                {
                    set_from.push((from, to));
                }
                part.for_each_child(&mut |c| parts.push(c));
            }
        }
        node.for_each_child(&mut |c| stack.push(c));
    }
    set_from.sort_unstable();
    set_from.dedup();
    set_from
}

/// A number for each name bound or assigned anywhere in `region`, those of `slots` first.
fn numbers<'a>(region: &'a Core, slots: &HashSet<&'a str>) -> HashMap<&'a str, usize> {
    let mut numbers: HashMap<&str, usize> = slots.iter().enumerate().map(|(number, &name)| (name, number)).collect();
    let mut stack = vec![region];
    while let Some(node) = stack.pop() {
        if let Core::Assign(_, name, _) | Core::Let { name, .. } = node {
            let next = numbers.len();
            numbers.entry(name).or_insert(next);
        }
        node.for_each_child(&mut |c| stack.push(c));
    }
    numbers
}

/// The names `lower.rs`'s `collect_region_vars` gives `region`'s store.
fn slots(region: &Core) -> HashSet<&str> {
    let (mut stack, mut slots) = (vec![region], HashSet::new());
    while let Some(node) = stack.pop() {
        match node {
            Core::Lambda(..) => continue,
            Core::Assign(_, name, _) | Core::Let { mutable: true, name, .. } => {
                slots.insert(name.as_str());
            }
            _ => {}
        }
        node.for_each_child(&mut |c| stack.push(c));
    }
    slots
}

fn mentions(node: &Core, target: &dyn Fn(&str) -> bool) -> bool {
    first_free_mention(node, &mut Vec::new(), target).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::language::{Language, ParseFor};

    fn core(language: Language, src: &str) -> Core {
        let (program, ds) = language.parse(src, ParseFor::Run);
        assert!(ds.is_empty(), "{src}: {ds:?}");
        desugar(&program.unwrap())
    }

    /// `x`, `y` and `z` of type `Nat`, `xs` a list, and `b` a flag, then `value`: what `value` is certain to
    /// read of them.
    fn reads(fns: &str, value: &str) -> Vec<String> {
        let src = format!(
            "{fns} let mut x: Nat = 1; let mut y: Nat = 2; let mut z: Nat = 3; let mut xs: List<Nat> = [1]; \
             let mut b = true; {value}"
        );
        let core = core(Language::Redextape, &src);
        let calls = Calls::of(&core);
        let mut value = &core;
        while let Core::LetRec { body, .. } | Core::LetRecGroup(_, _, body) | Core::Let { mutable: true, body, .. } =
            value
        {
            value = body;
        }
        calls.reads(value).into_iter().map(str::to_string).collect()
    }

    fn assert_reads(cases: &[(&str, &str, &[&str])]) {
        for (fns, value, want) in cases {
            assert_eq!(reads(fns, value), *want, "{fns} {value}");
        }
    }

    #[test]
    fn a_variable_reads_itself_and_a_value_as_it_stands_nothing() {
        assert_reads(&[
            ("", "x", &["x"]),
            ("", "3", &[]),
            ("", "(x, y)", &[]),
            ("", "[x, y]", &[]),
            ("", "cons(x, xs)", &[]),
            ("", "if b { panic(\"no\") } else { panic(\"nor\") }", &["b"]),
        ]);
    }

    #[test]
    fn an_operator_reads_the_side_it_applies() {
        assert_reads(&[
            ("", "x + y", &["x"]),
            ("", "x * y", &["x"]),
            ("", "x > y", &["x"]),
            ("", "x < y", &["y"]),
            ("", "x / y", &["y"]),
            ("", "x % y", &["y"]),
            ("", "x - y", &["x", "y"]),
            ("", "x == y", &["x", "y"]),
            ("", "x != y", &["x", "y"]),
            ("", "x <= y", &["x", "y"]),
            ("", "x >= y", &["x", "y"]),
            ("", "x < 0", &[]),
            ("", "x < 1", &["x"]),
            ("", "0 > x", &[]),
            ("", "1 > x", &["x"]),
        ]);
        let (a, b) = (|| Box::new(Core::Var(1, "a".into())), || Box::new(Core::Var(2, "b".into())));
        let calls = Calls::default();
        for op in [
            BinOp::IAdd,
            BinOp::ISub,
            BinOp::IMul,
            BinOp::IDiv,
            BinOp::IMod,
            BinOp::IEq,
            BinOp::INe,
            BinOp::ILt,
            BinOp::ILe,
            BinOp::IGt,
            BinOp::IGe,
        ] {
            assert_eq!(calls.reads(&Core::BinOp(3, op, a(), b())), Reads::from(["a", "b"]), "{op:?}");
        }
    }

    #[test]
    fn an_if_reads_its_test_and_what_both_branches_read() {
        assert_reads(&[
            ("", "if b { x - y } else { x - z }", &["b", "x"]),
            ("", "b && x == 1", &["b"]),
            ("", "is_empty(xs)", &["xs"]),
            ("", "head(xs) + x", &["xs"]),
            ("", "x + head(xs)", &["x"]),
            ("", "is_empty(tail(xs))", &["xs"]),
        ]);
    }

    /// `odd` comes before `even` in their group, so what it reads is known where `even` calls it, and what
    /// `even` reads is not known where `odd` does.
    #[test]
    fn a_call_reads_the_arguments_its_function_reads() {
        let group = "fn odd(n: Nat, a: Nat) -> Bool { if n == 0 { a == 0 } else { even(a, n - 1) } } \
                     fn even(a: Nat, n: Nat) -> Bool { odd(a, n) }";
        assert_reads(&[
            ("fn f(p: Nat, q: Nat) -> Nat { q + p }", "f(x, y)", &["y"]),
            ("fn f(p: Nat) -> Nat { 3 }", "f(x)", &[]),
            ("fn f(_: Nat, _: Nat) -> Nat { _ }", "f(x, y)", &["y"]),
            ("fn f(f: Nat) -> Nat { f }", "f(x)", &["x"]),
            ("fn f(p: Nat) -> fn(Nat) -> Nat { fn p(k: Nat) -> Nat { k } p }", "f(x)", &[]),
            (
                "fn f(p: Nat) -> fn(Nat) -> Nat { fn p(k: Nat) -> Nat { q(k) } fn q(k: Nat) -> Nat { p(k) } p }",
                "f(x)",
                &[],
            ),
            ("fn g(p: Nat) -> Nat { p } fn f(p: Nat, q: Nat) -> Nat { g(q) }", "f(x, y)", &["y"]),
            ("fn f(p: Nat, q: Nat) -> Nat { if p == 0 { q } else { f(p - 1, q) } }", "f(x, y)", &["x"]),
            (group, "even(x, y)", &["x"]),
            (group, "odd(x, y)", &["x"]),
            ("fn is_empty(p: List<Nat>) -> Bool { true }", "is_empty(xs)", &[]),
            ("fn f(p: Nat) -> Nat { let mut s: Nat = p; while s > 9 { s = 1; } s }", "f(x)", &["x"]),
            ("fn f(p: Nat) -> Nat { let mut s: Nat = p; while s > 9 { s = 1; } 3 }", "f(x)", &[]),
        ]);
        let by_name = "let mut x: Nat = 1; let f = |p: Nat| 3; f(x)";
        let core = core(Language::Redextape, &format!("fn f(p: Nat) -> Nat {{ p }} {by_name}"));
        assert!(Calls::of(&core).0.is_empty(), "the closure takes the `fn`'s name");
        let calls = Calls(HashMap::from([(1, Callee::Function([true, true].into()))]));
        let call = Core::Apply(1, Box::new(Core::Var(2, "f".into())), vec![Core::Var(3, "a".into())]);
        assert!(calls.reads(&call).is_empty(), "a call short of an argument is a closure");
    }

    /// The nodes of `src`'s root region worked out: for each loop in source order whether its turns are, and
    /// how many of its statements.
    fn worked(language: Language, src: &str) -> (Vec<bool>, usize) {
        let core = core(language, src);
        let calls = Calls::of(&core);
        let mut region = &core;
        while let Core::LetRec { value, body, .. } = region {
            region = if let (Language::C, Core::Lambda(_, _, main)) = (language, value.as_ref()) { main } else { body };
        }
        let worked = worked_out(region, &calls);
        let (mut loops, mut stack) = (Vec::new(), vec![region]);
        while let Some(node) = stack.pop() {
            if let Core::While(id, ..) = node {
                loops.push(worked.contains(id));
            }
            let first = stack.len();
            node.for_each_child(&mut |c| stack.push(c));
            stack[first..].reverse();
        }
        let turns = loops.iter().filter(|&&turn| turn).count();
        (loops, worked.len() - turns)
    }

    /// A turn is worked out where the loop's next test is certain to read a slot. Each of these tests, in its
    /// body, a slot the loop carries.
    #[test]
    fn a_loops_next_test_reads_what_it_read_to_run_the_turn() {
        let turn = |test: &str| {
            let src = format!(
                "let mut i: Nat = 0; let mut n: Nat = 3; let m: Nat = 3; let mut b = true; \
                 while {test} {{ while i > 7 {{ i = 1; }} i = i + 1; }} i"
            );
            worked(Language::Redextape, &src).0[0]
        };
        for (test, want) in [
            ("i < m", true),
            ("m > i", true),
            ("i < n", true),
            ("i + 0 < m", true),
            ("m < 9", false),
            ("true", false),
            ("b && i < m", true),
            ("m < 9 && i < m", false),
            ("b || i < m", true),
            ("i < 0", true),
        ] {
            assert_eq!(turn(test), want, "while {test}");
        }
    }

    /// The store the first loop leaves is worked out where the rest is certain to read it: walked back over
    /// each statement, an assignment and a `let` read what their value does if it is read itself, an `if` its
    /// test and what both branches read, and a loop its test.
    #[test]
    fn what_follows_is_walked_back_over_its_statements() {
        let first = |rest: &str| {
            let src = format!(
                "nat main() {{ nat x = 0; nat y = 0; while (x > 7) {{ x = 1; y = 1; }} {rest} return x + x; }}"
            );
            worked(Language::C, &src).1 > 0
        };
        for (rest, want) in [
            ("", true),
            ("x = 3;", false),
            ("x = y;", true),
            ("nat k = 3; x = k;", false),
            ("nat k = y; x = k;", true),
            ("{ nat k = 3; x = k; }", false),
        ] {
            assert_eq!(first(rest), want, "{rest}");
        }
    }

    /// Which tests make a loop's turn worth working out, in a loop whose next test reads `i`.
    #[test]
    fn a_test_counts_where_every_turn_reaches_it_and_it_reads_an_earlier_turn() {
        let turn = |body: &str| {
            let src = format!(
                "nat main() {{ nat f = 0; nat i = 0; nat s = 0; while (i < 9) {{ {body} i += 1; }} return s; }}"
            );
            worked(Language::C, &src).0[0]
        };
        for (body, want) in [
            ("s += 1;", false),
            ("while (s > 3) s = 0;", true),
            ("nat k = i; while (k > 3) k = 0;", true),
            ("nat k = i; nat l = k; while (l > 3) l = 0;", true),
            ("nat k = 0; while (k > 3) k = 0;", false),
            ("for (nat j = 0; j < 2; j++) s += 1;", false),
            ("while (f > 0) f = 0; f = 1;", false),
            ("while (f > 0) f = 0; f = i;", true),
            ("while (f > 0) f = 0;", true),
            ("while (f > 0) f = 0; nat k = 2; f = k;", false),
            ("while (f > 0 && s > 3) s = 0; f = 0;", false),
            ("while (s > 3 && f > 0) s = 0; f = 0;", true),
            ("while (f > 0 || s > 3) s = 0; f = 0;", false),
            ("while (f > 0) { while (s > 3) s = 0; f = 0; } f = 0;", false),
            ("nat k = 0; nat l = 0; while (l < 2) { k = f; f = i; l += 1; } while (k > 3) k = 0; f = 0;", true),
            ("list<nat> l = {i, s}; while (!is_empty(l)) l = tail(l);", false),
            ("list<nat> l = {i, s}; list<nat> m = l; while (!is_empty(m)) m = tail(m);", false),
            ("list<nat> l = {i, s}; l = tail(l); while (!is_empty(l)) l = tail(l);", true),
            ("list<nat> l = {i, s}; while (head(l) > 3) l = {0};", true),
            ("while (f > 0) f = 0; for (nat j = 0; j < 2; j++) f = 1;", false),
            ("while (f > 0) f = 0; for (nat j = 0; j < 2; j++) f = i;", true),
            ("while (f > 0) f = 0; for (nat j = 0; j < i; j++) f = 1;", true),
            ("nat k = 0; while (k > 3) { f = i; f = 4; } while (f > 900) f = 0;", true),
            (
                "for (nat j = 0; j < 2; j++) s += 1; for (nat j = 0; j < 2; j++) f = i; while (f > 3) f = 0; f = 0;",
                true,
            ),
            ("list<nat> l = {i, s}; for (nat j = 0; j < 2; j++) f = head(l); while (f > 3) f = 0; f = 0;", true),
            ("while (f > 0) f = 0; nat k = 0; if (k == 1) { i += 1; continue; } f = 1;", false),
            ("while (f > 0) f = 0; nat k = 0; if (k == 1) { i += 1; continue; } f = i;", true),
            ("while (f > 0) f = 0; f = 0; nat k = 0; if (k == 1) { f = i; i += 1; continue; }", true),
            ("while (f > 0) f = 0; nat k = 0; if (k == 1 && s > 3) { i += 1; continue; } f = 1;", false),
        ] {
            assert_eq!(turn(body), want, "{body}");
        }
        let block = "let mut i: Nat = 0; let mut s: Nat = 0; while i < 9 { let k: Nat = 0; { let k: Nat = i; s = s + k; }; \
                     let mut l: Nat = k; while l > 3 { l = 0; } i = i + 1; } s";
        assert!(!worked(Language::Redextape, block).0[0], "`k` after the block is not the block's");
        let outside = "let m: Nat = 3; let mut i: Nat = 0; let mut s: Nat = 0; \
                       while i < 9 { while m > 7 { s = 0; } s = s + 1; i = i + 1; } s";
        assert!(!worked(Language::Redextape, outside).0[0], "no turn sets `m`");
    }

    /// A statement in a turn that is left alone keeps its store unworked. So does one ahead of a value that
    /// reads the store once and calls nothing of the program's, since sharing cannot help it.
    #[test]
    fn a_statements_store_is_worked_out_where_sharing_helps() {
        let statements = |language, src: &str| worked(language, src).1;
        let c = |body: &str, end: &str| {
            let src = format!(
                "nat main() {{ nat i = 0; nat s = 0; while (i < 9) {{ {body} i += 1; s += 1; }} return {end}; }}"
            );
            statements(Language::C, &src)
        };
        assert_eq!(c("", "s"), 0);
        assert_eq!(c("", "s + 1"), 0);
        assert_eq!(c("", "s + s"), 1);
        assert_eq!(c("for (nat j = 0; j < 2; j++) s += 1;", "s"), 0, "a turn left alone is left whole");
        assert!(c("while (s > 3) s = 0;", "s") > 0, "a turn worked out");
        let unread_if = "nat main() { nat p = 0; nat s = 0; nat q = 0; nat x = 0; for (; x < 3; x = 3) { \
                         while (s > 5) s = 0; s += 1; while (true) { p = 1; } if (p == 1) continue; q = 1; } return x; }";
        assert_eq!(
            statements(Language::C, unread_if),
            1,
            "`x = 3`, which the next test reads: nothing reads what the `if` leaves, so nor is its test read"
        );
        let rxt = |end: &str| {
            let src = format!("fn f(p: Nat) -> Nat {{ p }} let mut s: Nat = 0; while s < 9 {{ s = s + 1; }} {end}");
            statements(Language::Redextape, &src)
        };
        assert_eq!(rxt("s"), 0);
        assert_eq!(rxt("f(s)"), 1);
        assert_eq!(rxt("let k: Nat = s; k + k"), 1);
        assert_eq!(rxt("is_empty([s])"), 0, "nothing reads the store");
    }

    /// In a turn that is worked out, each `let mut` and assignment works out the store it changes where a read of
    /// that store is certain: not `i = 3`, after which nothing is sure to read what came before it. In a turn left
    /// alone, an inner loop's included, none does.
    #[test]
    fn a_worked_turns_statements_work_out_the_store_they_change() {
        let set = |body: &str| {
            let src = format!(
                "nat main() {{ nat f = 0; nat i = 0; nat s = 0; nat k = 0; while (i < 9) {{ {body} }} return s; }}"
            );
            let core = core(Language::C, &src);
            let calls = Calls::of(&core);
            let Core::LetRec { value, .. } = &core else { panic!("{src}") };
            let Core::Lambda(_, _, main) = value.as_ref() else { panic!("{src}") };
            let worked = worked_out(main, &calls);
            let (mut names, mut stack) = (Vec::new(), vec![main.as_ref()]);
            while let Some(node) = stack.pop() {
                if let Core::Let { name, .. } | Core::Assign(_, name, _) = node
                    && worked.contains(&node.id())
                {
                    names.push(name.clone());
                }
                let first = stack.len();
                node.for_each_child(&mut |c| stack.push(c));
                stack[first..].reverse();
            }
            names
        };
        for (body, want) in [
            ("while (s > 3) s = 0; nat d = i; d += 1; s += d; i += 1;", &["d", "d", "s", "i"][..]),
            ("nat d = i; d += 1; s += d; i += 1;", &[]),
            ("while (s > 3) s = 0; nat d = i; d += 1; i = 3;", &[]),
            ("while (s > 3) s = 0; i += 1; k = 1;", &["i", "k"]),
            ("while (s > 3) s = 0; for (nat j = 0; j < 2; j++) k = 1; i += 1;", &["i"]),
            ("while (s > 3) s = 0; while (k < 2) { while (s > 2) s = 0; k += 1; } i += 1;", &["k", "i"]),
            ("while (s > 3) s = 0; if (s > 1) { k = 1; i += 1; continue; } i += 2;", &["k", "i", "i"]),
        ] {
            assert_eq!(set(body), want, "{body}");
        }
    }

    /// `j` after the block is the one before it, which reads no slot.
    #[test]
    fn a_name_a_block_binds_again_is_another_variable() {
        let src = "let mut x: Nat = 0; let j: Nat = 3; let mut s: Nat = 0; while s < 9 { s = s + 1; } \
                   { let j: Nat = s; x = j; }; x = j; x + x";
        assert_eq!(worked(Language::Redextape, src).1, 0, "`j` after the block is not the block's");
    }
}
