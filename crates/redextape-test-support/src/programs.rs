//! Random redextape programs that type-check, for comparing the backends on them.
//!
//! `program` is a plain function of a list of choices. A choice of 0, or none left, takes the simplest
//! option, so any shorter or smaller list still gives a program that type-checks: that is what lets
//! proptest shrink the list with no rules of its own. It writes text and does not depend on the compiler.
//!
//! Every loop ends, and nothing but the one fault a program may be given can fault. λ and the Turing
//! machines show a fault only as a cap, as they show a slow program, so a faulting program comes with twins
//! that hold a harmless value where the fault was.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Every construct `program` can write and every kind of fault, as `Generated::constructs` names it. `Sweep::run` gives
/// each its turn.
pub const CONSTRUCTS: [&str; 77] = [
    "Int operator",
    "Nat operator",
    "/",
    "%",
    "Bool operator",
    "Int <",
    "Int >",
    "Int <=",
    "Int >=",
    "Nat <",
    "Nat >",
    "Nat <=",
    "Nat >=",
    "==",
    "!=",
    "tuple",
    "list",
    "Option",
    "enum",
    "struct",
    "struct update",
    "map",
    "filter",
    "take",
    "skip",
    "sort",
    "fold",
    "find",
    "any",
    "all",
    "and_then",
    "append",
    "reverse",
    "first",
    "last",
    "sum",
    "len",
    "is_empty",
    "is_some",
    "unwrap_or",
    "to_int",
    "closure over two Ints",
    "let mut",
    "assignment",
    "for over a range",
    "for over a list",
    "while",
    "value loop",
    "match",
    "nested pattern",
    "guard",
    "break",
    "continue",
    "return",
    "break inside a value",
    "continue inside a value",
    "return inside a value",
    "exit inside a guard",
    "bare for list",
    "bare struct base",
    "idle loop",
    "unread match",
    "unread let",
    "range bound with a choice",
    "let pattern",
    "fn",
    "recursive fn",
    "swapped arguments",
    "if statement",
    "fault: head",
    "fault: Int / 0",
    "fault: Int % 0",
    "fault: assert",
    "fault: panic",
    "fault: Nat / 0",
    "fault: Nat % 0",
    "fault: to_nat",
];

/// A place where λ may skip a fault: a part of the list under "λ" in `docs/language.md`.
///
/// λ works out each statement's value before it goes on, so a gap hides a fault only from inside the fault's innermost
/// statement, or from around a block that nothing reads. What stands in a `fn`'s body is also in every gap that a call
/// of the `fn` sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    /// An argument the function never reads. A method's receiver is its first argument, and what a closure
    /// gives is an argument of whatever its method does with it.
    Argument,
    /// A part of a calculation the result does not depend on: what a `.0` or a field is read from, an operand of `==`,
    /// or one of `Nat` `*` or `-`.
    Part,
    /// A statement that can `return`, `break` or `continue`. A loop is none for an exit that leaves only it.
    Exit,
}

/// The fault a program holds.
#[derive(Clone, Debug)]
pub struct Fault {
    /// The program with a harmless value where the fault was.
    pub twin: String,
    /// The first gap around the fault, from the inside.
    pub gap: Option<Gap>,
    /// For a fault in a gap, the twin with another value in the fault's place, and then with two others for the block
    /// that holds the fault's statement, wherever that block reaches the fault. λ had to meet the fault where any of
    /// them changes a variable of the root: the variable read the fault, or read the block and so ran its statements.
    ///
    /// Where only a call of the fault's `fn` sits in a gap and none of them tells, λ is excused although it may have had to
    /// run that call all the same, as in `({ let t: List<Int> = [f(1)]; t }).len()`, or another call that is in no gap. Too
    /// few programs are like that for a program of their own to be worth it.
    pub others: Vec<String>,
}

/// One program, and what a comparison needs to know of it.
#[derive(Clone, Debug)]
pub struct Generated {
    pub source: String,
    pub fault: Option<Fault>,
    /// Every variable the root declares, whether or not the answer reads it.
    pub roots: Vec<String>,
    /// Those of `CONSTRUCTS` it holds. It may never reach its fault.
    pub constructs: BTreeSet<&'static str>,
}

/// The program, its fault's gap, and the programs that judge it.
impl fmt::Display for Generated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.source)?;
        let Some(Fault { twin, gap, others }) = &self.fault else { return Ok(()) };
        write!(f, "// The fault's gap is {gap:?}. Each program below goes in a file of its own.\n// its twin\n{twin}")?;
        for other in others {
            write!(f, "// the twin with another value\n{other}")?;
        }
        Ok(())
    }
}

/// `source`, whose last line is its answer, answering every one of `names` instead.
#[must_use]
pub fn answering(source: &str, names: &[String]) -> String {
    let body = source.trim_end().rsplit_once('\n').map_or("", |(body, _)| body);
    format!("{body}\n{}\n", answer(names))
}

/// A tuple of `names`. A tuple has two parts or more, so a single name is given a `1` beside it.
fn answer(names: &[String]) -> String {
    match names {
        [one] => format!("({one}, 1)"),
        _ => format!("({})", names.join(", ")),
    }
}

/// How much a program holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Full,
    /// A few constructs, each kind about as often, in few enough instructions for the unary and binary machines to
    /// finish most programs as built.
    Small,
}

impl Size {
    /// What a message puts before "program".
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Size::Full => "",
            Size::Small => "small ",
        }
    }
}

/// The program of this `size` that `choices` picks.
#[must_use]
pub fn program(choices: &[u32], size: Size) -> Generated {
    Draft::new(choices, size).generated()
}

/// A program before the others that judge its fault are written, which takes most of the work.
struct Draft<'a> {
    choices: Choices<'a>,
    size: Size,
    /// The fault's leaf and form.
    fault: Option<(usize, usize)>,
    source: Written,
}

impl<'a> Draft<'a> {
    fn new(choices: &'a [u32], size: Size) -> Self {
        let mut choices = Choices { rest: choices };
        let faulty = choices.draw(3) == 2;
        let (pick, form) = (choices.draw(usize::MAX), choices.draw(FAULT_FORMS));
        // This run finds the leaves that can hold the fault.
        let source = Gen { size, ..Gen::new(choices, faulty, None) }.program();
        let fault = source.leaf(pick).filter(|_| faulty).map(|leaf| (leaf, form));
        let mut draft = Draft { choices, size, fault, source };
        draft.source = draft.with(Placed::Fault).unwrap_or(draft.source);
        draft
    }

    /// The program with `text` in the fault's place.
    fn with(&self, text: Placed) -> Option<Written> {
        let (leaf, form) = self.fault?;
        Some(Gen { size: self.size, ..Gen::new(self.choices, true, Some(Place { leaf, form, text })) }.program())
    }

    fn generated(self) -> Generated {
        let Tag { gap, block } = self.source.tag;
        let with = |text| self.with(text).map(|written| written.source());
        let fault = with(Placed::Twin).map(|twin| {
            let blocks = [false, true].into_iter().filter_map(|second| Some(Placed::Block { block: block?, second }));
            let others = [Placed::Other].into_iter().chain(blocks).filter(|_| gap.is_some());
            Fault { twin, gap, others: others.filter_map(with).collect() }
        });
        Generated { source: self.source.source(), fault, roots: self.source.roots, constructs: self.source.constructs }
    }
}

/// Why a leg gave no answer to compare, where that may be a limit of the leg's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Short {
    /// It reached a step, cell or depth cap.
    Cap,
    /// A number outgrew its field.
    Overflow,
    /// λ has no term for one of the program's uses of a `let mut`.
    LetMut,
    /// λ answered past a fault that sits in a `Gap`, and nothing shows that it had to meet it.
    Skipped,
}

/// How one leg ended on a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<V> {
    Value(V),
    /// The fault's text, from a leg that can tell one.
    Fault(String),
    /// It answered, and the answer does not read at the program's type.
    Unreadable(String),
    Short(Short),
    /// It refused the program for a reason `Short` does not name.
    Refused(String),
}

impl<V: PartialEq + fmt::Debug> Answer<V> {
    /// `None` where this answer says what the reference's `want` does, and the reason where the leg stopped short
    /// for one of `allowed`.
    ///
    /// # Errors
    ///
    /// Both outcomes otherwise. A leg that stops short for any other reason is as wrong as one that gives another
    /// value: read as a limit, a panic or a spin on a whole operator would pass.
    pub fn agrees(&self, want: &Result<V, String>, allowed: &[Short]) -> Result<Option<Short>, String> {
        match (self, want) {
            (Answer::Short(why), _) if allowed.contains(why) => Ok(Some(*why)),
            (Answer::Value(got), Ok(value)) if got == value => Ok(None),
            (Answer::Fault(got), Err(message)) if got == message => Ok(None),
            _ => Err(format!("the reference gives {want:?} and this leg {self:?}")),
        }
    }
}

/// What `run` gives, with a panic in it as its failure.
///
/// # Errors
///
/// `run`'s own, and a panic's text.
pub fn caught<T>(run: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| Err(format!("it panicked: {}", panic_text(&*panic))))
}

fn panic_text(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("with no text")
}

/// Which random programs a test runs.
#[cfg(feature = "proptest")]
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    pub programs: u32,
    pub seed: u64,
    pub size: Size,
    /// Whether the test is one that only `--ignored` runs.
    pub slow: bool,
}

/// How many programs `Sweep::run` draws in search of one it can use: far more than the rarest construct needs.
#[cfg(feature = "proptest")]
const DRAWS: usize = 20_000;

#[cfg(feature = "proptest")]
impl Sweep {
    pub const SEED: u64 = 20_261_222;

    /// The first `programs` programs at `SEED`, or at `PROPTEST_RNG_SEED` where that is set. proptest's own default draws a
    /// seed, and then no run would be like another.
    ///
    /// # Errors
    ///
    /// A variable that holds no number: a run at `SEED` would not be the one asked for.
    pub fn new(programs: u32, size: Size, slow: bool) -> Result<Sweep, String> {
        const NAME: &str = "PROPTEST_RNG_SEED";
        let seed = match std::env::var(NAME) {
            Ok(text) => text.parse().map_err(|e| format!("{NAME}={text}: {e}"))?,
            Err(std::env::VarError::NotPresent) => Self::SEED,
            Err(e) => return Err(format!("{NAME}: {e}")),
        };
        Ok(Sweep { programs, seed, size, slow })
    }

    /// The command that runs `package`'s test of this sweep again, in the build this one is.
    fn command(self, package: &str) -> String {
        let release = if cfg!(debug_assertions) { "" } else { " --release" };
        let ignored = if self.slow { " --ignored" } else { "" };
        let seed = self.seed;
        format!(
            "PROPTEST_RNG_SEED={seed} cargo test{release} -p {package} --test generated_programs --{ignored} --nocapture"
        )
    }

    /// Runs `check` on each program, handing it the program's place in the run, from 1.
    ///
    /// `CONSTRUCTS` take turns, and a program that does not hold the one whose turn it is, or that `takes` refuses when
    /// handed the program and that construct, is drawn again. So each is in its share of the programs at any seed.
    ///
    /// # Errors
    ///
    /// The first failure, or panic in `check` or `takes`: the program's place and seed, the message, how to run it again,
    /// and the program with its twins, shrunk and as drawn. Or the construct that no program could be found for.
    pub fn run(
        self,
        package: &str,
        takes: impl Fn(&Generated, &str) -> bool,
        check: impl Fn(u32, &Generated) -> Result<(), String>,
    ) -> Result<(), String> {
        use proptest::strategy::{Strategy as _, ValueTree as _};
        use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestCaseError, TestError, TestRunner};
        let mut runner = TestRunner::new(Config {
            // The default reads both from the environment, and either changes the programs.
            rng_algorithm: RngAlgorithm::ChaCha,
            rng_seed: RngSeed::Fixed(self.seed),
            failure_persistence: None,
            // Each step of a shrink runs every leg again.
            max_shrink_iters: 400,
            max_shrink_time: 60_000,
            ..Config::default()
        });
        // The length starts at 0 because proptest never shrinks a list below its range's start.
        let lists = proptest::collection::vec(0u32..5040, 0..400);
        let (seed, small) = (self.seed, self.size.name());
        for (place, wanted) in (1..=self.programs).zip(CONSTRUCTS.iter().cycle()) {
            let drawn = (0..DRAWS).find_map(|_| {
                let tree = lists.new_tree(&mut runner).ok()?;
                let choices = tree.current();
                let draft = Some(Draft::new(&choices, self.size)).filter(|d| d.source.constructs.contains(wanted))?;
                let drawn = draft.generated();
                let usable = caught(|| Ok(takes(&drawn, wanted)));
                (usable != Ok(false)).then_some((tree, drawn, usable.is_err()))
            });
            let Some((tree, drawn, panicked)) = drawn else {
                return Err(format!("seed {seed}: none of {DRAWS} {small}programs has {wanted:?} and can be used"));
            };
            let run = runner.run_one(tree, |choices| {
                let generated = program(&choices, self.size);
                caught(|| {
                    // Again, so that its panic is this program's failure and shrinks with it: `check` may not panic there.
                    if panicked {
                        takes(&generated, wanted);
                    }
                    check(place, &generated)
                })
                .map_err(TestCaseError::fail)
            });
            match run {
                Ok(_) => {}
                Err(TestError::Abort(why)) => return Err(format!("seed {seed}: {why}")),
                Err(TestError::Fail(why, choices)) => {
                    let shrunk = program(&choices, self.size);
                    let command = self.command(package);
                    return Err(format!(
                        "{small}program {place} of seed {seed}: {why}\n\n{command}\n\n\
                         // shrunk\n{shrunk}\n// as drawn\n{drawn}"
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The choices not yet used.
#[derive(Clone, Copy)]
struct Choices<'a> {
    rest: &'a [u32],
}

impl Choices<'_> {
    /// A number below `n`: 0 when no choice is left.
    fn draw(&mut self, n: usize) -> usize {
        let Some((&choice, rest)) = self.rest.split_first() else { return 0 };
        self.rest = rest;
        usize::try_from(choice).unwrap_or(0) % n.max(1)
    }
}

/// The types a program's values have.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ty {
    Int,
    Nat,
    Bool,
    Tuple(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
    Option(Box<Ty>),
    Shape,
    Pt,
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int => write!(f, "Int"),
            Ty::Nat => write!(f, "Nat"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Tuple(a, b) => write!(f, "({a}, {b})"),
            Ty::List(t) => write!(f, "List<{t}>"),
            Ty::Option(t) => write!(f, "Option<{t}>"),
            Ty::Shape => write!(f, "Shape"),
            Ty::Pt => write!(f, "Pt"),
        }
    }
}

const DECLARATIONS: [(&str, &str); 2] =
    [("Pt", "struct Pt { x: Int, on: Bool }\n"), ("Shape", "enum Shape { Dot, Line(Int), Box(Nat, Bool) }\n")];

/// The leaf that holds the fault, counted from the program's first, and what this run writes there.
#[derive(Clone, Copy)]
struct Place {
    leaf: usize,
    /// Which of the `FAULT_FORMS` it is.
    form: usize,
    text: Placed,
}

/// How many draws `Gen::fault` tells apart.
const FAULT_FORMS: usize = 8;

#[derive(Clone, Copy)]
enum Placed {
    Fault,
    Twin,
    /// Another value than the twin's.
    Other,
    /// The twin's value, and one of two others for this block once it has reached the leaf.
    Block {
        block: usize,
        second: bool,
    },
}

/// A value written out.
#[derive(Clone)]
enum Literal {
    Int(i64),
    Nat(u64),
    Bool(bool),
    Tuple(Box<Literal>, Box<Literal>),
    List(Vec<Literal>),
    Option(Option<Box<Literal>>),
    Dot,
    Line(i64),
    Box(u64, bool),
    Pt(i64, bool),
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let int = |n: &i64| if *n < 0 { format!("({n})") } else { n.to_string() };
        match self {
            Literal::Int(n) => write!(f, "{}", int(n)),
            Literal::Nat(n) => write!(f, "{n}"),
            Literal::Bool(b) => write!(f, "{b}"),
            Literal::Tuple(a, b) => write!(f, "({a}, {b})"),
            Literal::List(items) => {
                write!(f, "[{}]", items.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))
            }
            Literal::Option(None) => write!(f, "Option::None"),
            Literal::Option(Some(v)) => write!(f, "Option::Some({v})"),
            Literal::Dot => write!(f, "Shape::Dot"),
            Literal::Line(n) => write!(f, "Shape::Line({})", int(n)),
            Literal::Box(n, b) => write!(f, "Shape::Box({n}, {b})"),
            Literal::Pt(x, on) => write!(f, "(Pt {{ x: {}, on: {on} }})", int(x)),
        }
    }
}

impl Literal {
    fn simplest(ty: &Ty) -> Literal {
        match ty {
            Ty::Int => Literal::Int(0),
            Ty::Nat => Literal::Nat(0),
            Ty::Bool => Literal::Bool(false),
            Ty::Tuple(a, b) => Literal::Tuple(Box::new(Self::simplest(a)), Box::new(Self::simplest(b))),
            Ty::List(_) => Literal::List(Vec::new()),
            Ty::Option(_) => Literal::Option(None),
            Ty::Shape => Literal::Dot,
            Ty::Pt => Literal::Pt(0, false),
        }
    }

    /// Another value of the type `ty`, different in every part. A program can read both and answer alike: `t < 5` is
    /// `true` of 0 and of 3.
    fn other(&self, ty: &Ty) -> Literal {
        let int = |n: i64| if n > 0 { -2 } else { 3 };
        let nat = |n: u64| if n > 0 { 0 } else { 3 };
        match (self, ty) {
            (Literal::Int(n), _) => Literal::Int(int(*n)),
            (Literal::Nat(n), _) => Literal::Nat(nat(*n)),
            (Literal::Bool(b), _) => Literal::Bool(!b),
            (Literal::Tuple(a, b), Ty::Tuple(s, t)) => Literal::Tuple(Box::new(a.other(s)), Box::new(b.other(t))),
            (Literal::List(items), Ty::List(t)) if items.is_empty() => Literal::List(vec![Self::simplest(t).other(t)]),
            (Literal::Option(None), Ty::Option(t)) => Literal::Option(Some(Box::new(Self::simplest(t).other(t)))),
            (Literal::Option(Some(_)), _) => Literal::Option(None),
            (Literal::Dot, _) => Literal::Line(3),
            (Literal::Line(_), _) => Literal::Box(2, true),
            (Literal::Box(..), _) => Literal::Dot,
            (Literal::Pt(x, on), _) => Literal::Pt(int(*x), !on),
            (Literal::List(_) | Literal::Tuple(..) | Literal::Option(None), _) => Self::simplest(ty),
        }
    }
}

#[derive(Clone)]
struct Var {
    name: String,
    ty: Ty,
    /// Declared with `let mut`.
    mutable: bool,
    /// A loop's counter is `mutable` and no statement but the loop's own may write it.
    assignable: bool,
    /// How many value blocks and closures stand around its declaration.
    level: usize,
}

/// A `fn` the code below it can call.
#[derive(Clone)]
struct Fun {
    name: String,
    /// The parameters after the counter `n`, which a recursive one takes first.
    params: Vec<Ty>,
    result: Ty,
    recursive: bool,
}

/// A call of a `fn`, but for a recursive one's of itself.
struct Call {
    callee: String,
    site: Site,
}

/// A step out from a point of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Around {
    /// An argument or a part.
    Gap(Gap),
    /// A statement, or what λ works out as it does one: a `match`'s scrutinee and a struct update's base. The number
    /// is its place in `exits`.
    Statement(usize),
    /// An expression that holds statements, or a `fn`'s body, by its number.
    Block(usize),
}

/// What stands around the fault or a call.
struct Site {
    /// The `fn` whose body holds it: `None` at the root.
    within: Option<String>,
    /// From the outside in, as far as the `fn` or the root.
    around: Vec<Around>,
    barred: bool,
}

/// A leaf, as a place for the fault.
struct Leaf {
    within: Option<String>,
    barred: bool,
    walk: Option<Walk>,
}

/// Why λ has to work out a leaf that the program may never read. Each is a rule of its own in λ's lowering, so each gets
/// its share of the faults. The rarer ones come last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Walk {
    /// It is in a statement of a block that stands in a gap.
    Block,
    /// Its `let` ends a block that is read in part.
    Part,
    /// It is a field of a variant.
    Field,
    Scrutinee,
    /// It is in a statement of a closure's body.
    Closure,
    Pattern,
    List,
    /// A bound of the range of a loop that changes nothing the program reads, or the test of one.
    LoopBound,
    LoopTest,
    Base,
    /// The scrutinee of a `match` with an exit in a guard, which has a lowering of its own.
    GuardedScrutinee,
}

/// How to judge the fault: see `Fault`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tag {
    gap: Option<Gap>,
    /// The block to put other values in the place of.
    block: Option<usize>,
}

/// The loop an exit would leave.
#[derive(Clone, PartialEq, Eq)]
enum Loop {
    Plain,
    /// A `loop` whose `break` gives a value of this type.
    Value(Ty),
}

/// How an expression is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Leaf,
    Built,
    If,
    Match,
    Block,
    ValueLoop,
    Exit,
    Call,
    Fold,
    UnwrapOr,
    Project,
    Arithmetic,
    Negate,
    Sum,
    ToInt,
    Field,
    Len,
    Less,
    Equal,
    Join,
    Not,
    Any,
    All,
    IsSome,
    IsEmpty,
    Map,
    Filter,
    Reorder,
    Append,
    Find,
    AndThen,
    Pick,
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Statement {
    Let,
    LetMut,
    LetPattern,
    Assign,
    If,
    ForRange,
    ForList,
    While,
    Exit,
}

struct Gen<'a> {
    size: Size,
    choices: Choices<'a>,
    faulty: bool,
    place: Option<Place>,
    leaves: Vec<Leaf>,
    constructs: BTreeSet<&'static str>,
    roots: Vec<String>,
    scope: Vec<Var>,
    funs: Vec<Fun>,
    calls: Vec<Call>,
    /// The `fn` whose body is being written.
    within: Option<String>,
    /// Numbers the names a program must not reuse: a `let mut` never shares its name, since λ refuses an
    /// immutable `let` that shadows one.
    names: BTreeMap<&'static str, usize>,
    level: usize,
    /// Whether a nested value block or a closure may read a `let mut` around it. λ refuses the closures.
    reads_outer_mut: bool,
    /// Under a `*`, or in what a loop adds to a `let mut`: another `let mut` read there would grow with each turn
    /// until it overflowed, or λ took minutes to add it up.
    scaled: usize,
    in_loop: Option<Loop>,
    /// How much of `around` stands around the innermost loop: its `break` and `continue` leave the rest.
    around_loop: usize,
    returns: Option<Ty>,
    /// Above 0 where no fault may be placed.
    barred: usize,
    /// Above 0 in a side of a comparison of `Nat`s, as far as the next statement, which λ works out whole.
    compared: usize,
    walk: Option<Walk>,
    around: Vec<Around>,
    /// For each statement so far, whether an exit can leave it.
    exits: Vec<bool>,
    blocks: usize,
    fault: Option<Site>,
}

/// What one run of `Gen` wrote.
struct Written {
    /// Its `fn`s and statements.
    body: String,
    answer: String,
    roots: Vec<String>,
    constructs: BTreeSet<&'static str>,
    /// The leaves that can hold a fault, and those of them with a `Walk`.
    open: Vec<usize>,
    walked: BTreeMap<Walk, Vec<usize>>,
    tag: Tag,
}

impl Written {
    /// The program, with the declarations it uses.
    fn source(&self) -> String {
        let Written { body, answer, .. } = self;
        let declarations = DECLARATIONS.iter().filter(|(name, _)| body.contains(name));
        let declarations: String = declarations.map(|(_, text)| *text).collect();
        format!("{declarations}{body}{answer}\n")
    }

    /// The leaf `site` picks for the fault: a quarter of the time any, half the time one with a `Walk`, each kind as
    /// often, and a quarter one with the rarest `Walk` there is. Only a fault in one of those shows that λ works a
    /// statement's value out, and few leaves have one.
    fn leaf(&self, site: usize) -> Option<usize> {
        let (at, kinds) = (site / 4, self.walked.len());
        let (from, at) = match site % 4 {
            1 | 2 if kinds > 0 => (self.walked.values().nth(at % kinds)?, at / kinds),
            3 if kinds > 0 => (self.walked.values().next_back()?, at),
            _ => (&self.open, at),
        };
        from.get(at % from.len().max(1)).copied()
    }
}

/// How deep the expression of a root statement nests.
const DEPTH: usize = 3;

impl<'a> Gen<'a> {
    fn new(choices: Choices<'a>, faulty: bool, place: Option<Place>) -> Self {
        Gen {
            size: Size::Full,
            choices,
            faulty,
            place,
            leaves: Vec::new(),
            constructs: BTreeSet::new(),
            roots: Vec::new(),
            scope: Vec::new(),
            funs: Vec::new(),
            calls: Vec::new(),
            within: None,
            names: BTreeMap::new(),
            level: 0,
            reads_outer_mut: false,
            scaled: 0,
            in_loop: None,
            around_loop: 0,
            returns: None,
            barred: 0,
            compared: 0,
            walk: None,
            around: Vec::new(),
            exits: Vec::new(),
            blocks: 0,
            fault: None,
        }
    }

    // --- Choices ---

    /// One draw in `n` is true, and never the draw 0.
    fn one_in(&mut self, n: usize) -> bool {
        self.choices.draw(n) == n - 1
    }

    fn below(&mut self, n: usize) -> usize {
        self.choices.draw(n)
    }

    /// One of `options` by weight, the first on a draw of 0. `simplest` answers for an empty list.
    fn weighted<T: Copy>(&mut self, simplest: T, options: &[(usize, T)]) -> T {
        let mut at = self.choices.draw(options.iter().map(|o| o.0).sum());
        for &(weight, option) in options {
            if at < weight {
                return option;
            }
            at -= weight;
        }
        simplest
    }

    fn sized<T>(&self, full: T, small: T) -> T {
        match self.size {
            Size::Full => full,
            Size::Small => small,
        }
    }

    fn uses(&mut self, construct: &'static str) {
        self.constructs.insert(construct);
    }

    // --- Names ---

    /// A name no other variable of the program has.
    fn unique(&mut self, stem: &'static str) -> String {
        let n = self.names.entry(stem).or_insert(0);
        *n += 1;
        format!("{stem}{}", *n - 1)
    }

    /// A name for an immutable variable, which may shadow another immutable one but none of `taken`.
    fn shadowing(&mut self, taken: &[(String, Ty)]) -> String {
        let letter = ["a", "b", "c", "d", "e"][self.below(5)];
        // A second declaration of a root variable would hide the first from the answer.
        let at_root = self.at_root();
        let used = |name: &str| {
            taken.iter().any(|(t, _)| t == name) || (at_root && self.roots.iter().any(|root| root == name))
        };
        let mut name = letter.to_owned();
        let mut n = 0;
        while used(&name) {
            n += 1;
            name = format!("{letter}{n}");
        }
        name
    }

    fn bind(&mut self, name: &str, ty: &Ty, mutable: bool) {
        let var = Var { name: name.to_owned(), ty: ty.clone(), mutable, assignable: mutable, level: self.level };
        self.scope.push(var);
    }

    /// The variables an expression here can read, innermost first and without the shadowed ones.
    fn visible(&self) -> Vec<&Var> {
        let mut seen = BTreeSet::new();
        self.scope
            .iter()
            .rev()
            .filter(|v| seen.insert(v.name.as_str()))
            .filter(|v| {
                let here = v.level == self.level || self.reads_outer_mut;
                !v.mutable || (here && self.scaled == 0)
            })
            .collect()
    }

    /// A variable of type `ty`, if one is in reach.
    fn variable(&mut self, ty: &Ty) -> Option<String> {
        let names: Vec<String> = self.visible().into_iter().filter(|v| v.ty == *ty).map(|v| v.name.clone()).collect();
        let at = if names.len() > 1 { self.below(names.len()) } else { 0 };
        names.into_iter().nth(at)
    }

    /// Two immutable `Int`s around a closure, whose order its body can depend on.
    fn two_ints(&self) -> Option<(String, String)> {
        let mut ints = self.visible().into_iter().rev().filter(|v| !v.mutable && v.ty == Ty::Int);
        Some((ints.next()?.name.clone(), ints.next()?.name.clone()))
    }

    // --- Contexts ---

    fn here(&self) -> Site {
        Site { within: self.within.clone(), around: self.around.clone(), barred: self.barred > 0 }
    }

    /// What `write` writes inside `step`, where no `Walk` from outside it holds.
    fn inside<T>(&mut self, step: Around, write: impl FnOnce(&mut Self) -> T) -> T {
        let walk = self.walk.take();
        self.around.push(step);
        let out = write(self);
        self.around.pop();
        self.walk = walk;
        out
    }

    fn argument<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.inside(Around::Gap(Gap::Argument), write)
    }

    fn part<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.inside(Around::Gap(Gap::Part), write)
    }

    /// What `write` writes as a statement, or as something λ works out as it does one.
    fn stated<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.exits.push(false);
        let compared = std::mem::take(&mut self.compared);
        let out = self.inside(Around::Statement(self.exits.len() - 1), write);
        self.compared = compared;
        out
    }

    /// What `write` writes: the inside of a block or `fn` of type `ty`, whose statements λ runs when something reads it.
    fn holding(&mut self, ty: &Ty, write: impl FnOnce(&mut Self) -> String) -> String {
        let number = self.blocks;
        self.blocks += 1;
        let text = self.inside(Around::Block(number), write);
        match self.place.map(|place| place.text) {
            Some(Placed::Block { block, second }) if block == number => {
                let first = Literal::simplest(ty).other(ty);
                let value = if second { first.other(ty) } else { first };
                // The text may be the inside of a block, and stands as one either way.
                format!(
                    "let mut hit: Bool = false; let got: {ty} = ({{ {text} }}); (if hit {{ {value} }} else {{ got }})"
                )
            }
            _ => text,
        }
    }

    /// An expression of type `ty` that λ works out a part of as it does a statement.
    fn holding_value(&mut self, ty: &Ty, write: impl FnOnce(&mut Self) -> String) -> String {
        let number = self.blocks;
        let text = self.holding(ty, write);
        let judged = matches!(self.place, Some(Place { text: Placed::Block { block, .. }, .. }) if block == number);
        if judged { format!("({{ {text} }})") } else { text }
    }

    fn walked<T>(&mut self, walk: Walk, write: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.walk.replace(walk);
        let out = write(self);
        self.walk = outer;
        out
    }

    /// What `write` writes, with no fault in it when `barred`.
    fn faultless<T>(&mut self, barred: bool, write: impl FnOnce(&mut Self) -> T) -> T {
        self.barred += usize::from(barred);
        let out = write(self);
        self.barred -= usize::from(barred);
        out
    }

    /// What `write` writes in a scope of its own, as a value block or a closure has.
    fn nested<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let bound = self.scope.len();
        self.level += 1;
        let out = write(self);
        self.level -= 1;
        self.scope.truncate(bound);
        out
    }

    /// `({ let t: of = V; rest })`, a value block of type `ty` whose `rest` reads `t`.
    fn with_t(&mut self, of: &Ty, value: impl FnOnce(&mut Self) -> String, ty: &Ty, rest: &str) -> String {
        let text = self.holding_block(ty, |g| {
            let value = g.stated(value);
            format!("let t: {of} = {value}; {rest}")
        });
        format!("({{ {text} }})")
    }

    /// `|params| body`, whose body no exit can leave.
    fn closure(&mut self, params: &[Ty], result: &Ty, depth: usize) -> String {
        let ints = if self.one_in(2) { self.two_ints() } else { None };
        self.argument(|g| {
            g.nested(|g| {
                // A parameter must not shadow either `Int` the body is to compare.
                let outer = ints.iter().flat_map(|(p, q)| [(p.clone(), Ty::Int), (q.clone(), Ty::Int)]);
                let mut taken: Vec<(String, Ty)> = outer.collect();
                let outer = taken.len();
                for ty in params {
                    let name = g.shadowing(&taken);
                    taken.push((name, ty.clone()));
                }
                let taken = &taken[outer..];
                for (name, ty) in taken {
                    g.bind(name, ty, false);
                }
                let head: Vec<String> = taken.iter().map(|(name, ty)| format!("{name}: {ty}")).collect();
                let body = match ints {
                    Some((p, q)) => {
                        g.uses("closure over two Ints");
                        let (then, other) = (g.closure_value(result, depth), g.literal(result));
                        format!("(if {p} < {q} {{ {then} }} else {{ {other} }})")
                    }
                    None => g.closure_value(result, depth),
                };
                format!("|{}| {body}", head.join(", "))
            })
        })
    }

    fn closure_value(&mut self, ty: &Ty, depth: usize) -> String {
        self.without_exits(|g| if g.one_in(3) { g.after_unread_let(ty, depth) } else { g.expr(ty, depth) })
    }

    /// The value of a closure's body, after a `let` that nothing reads.
    fn after_unread_let(&mut self, ty: &Ty, depth: usize) -> String {
        let text = self.holding_block(ty, |g| {
            let first = g.stated(|g| g.unread_let(Walk::Closure, depth));
            format!("{first} {}", g.expr(ty, depth))
        });
        format!("({{ {text} }})")
    }

    fn without_exits<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let (in_loop, returns) = (self.in_loop.take(), self.returns.take());
        let out = write(self);
        self.in_loop = in_loop;
        self.returns = returns;
        out
    }

    // --- Types and values ---

    fn ty(&mut self, depth: usize) -> Ty {
        let nested = usize::from(depth > 0);
        let kind = self
            .weighted(0, &[(6, 0), (3, 1), (3, 2), (2, 3), (2, 4), (2 * nested, 5), (4 * nested, 6), (3 * nested, 7)]);
        let below = depth.saturating_sub(1);
        match kind {
            1 => Ty::Nat,
            2 => Ty::Bool,
            3 => Ty::Shape,
            4 => Ty::Pt,
            5 => Ty::Tuple(Box::new(self.ty(below)), Box::new(self.ty(below))),
            6 => Ty::List(Box::new(self.ty(below))),
            7 => Ty::Option(Box::new(self.ty(below))),
            _ => Ty::Int,
        }
    }

    /// `ty` itself half the time: a closure or `fn` that takes what it gives can answer with its argument, and an
    /// argument nothing reads hides its fault from λ.
    fn ty_like(&mut self, ty: &Ty, depth: usize) -> Ty {
        let other = self.ty(depth);
        if self.one_in(2) { ty.clone() } else { other }
    }

    fn int(&mut self) -> i64 {
        [0, 1, -1, 2, -2, 3, -3, 4, -4, 5][self.below(10)]
    }

    fn nat(&mut self) -> u64 {
        [0, 1, 2, 3, 4, 5][self.below(6)]
    }

    fn literal(&mut self, ty: &Ty) -> Literal {
        match ty {
            Ty::Int => Literal::Int(self.int()),
            Ty::Nat => Literal::Nat(self.nat()),
            Ty::Bool => Literal::Bool(self.one_in(2)),
            Ty::Tuple(a, b) => Literal::Tuple(Box::new(self.literal(a)), Box::new(self.literal(b))),
            Ty::List(t) => {
                let items = self.below(3);
                Literal::List((0..items).map(|_| self.literal(t)).collect())
            }
            Ty::Option(t) => Literal::Option(if self.one_in(2) { Some(Box::new(self.literal(t))) } else { None }),
            Ty::Shape => match self.below(3) {
                1 => Literal::Line(self.int()),
                2 => Literal::Box(self.nat(), self.one_in(2)),
                _ => Literal::Dot,
            },
            Ty::Pt => Literal::Pt(self.int(), self.one_in(2)),
        }
    }

    /// A value with nothing left to choose inside it, or the fault in its place.
    fn leaf(&mut self, ty: &Ty) -> String {
        // Every run takes the same choices here, whatever it writes.
        let variable = if self.below(4) > 0 { self.variable(ty) } else { None };
        let literal = self.literal(ty);
        self.leaf_of(ty, &literal, variable)
    }

    /// `variable`, or `literal` where there is none, as a place for the fault.
    fn leaf_of(&mut self, ty: &Ty, literal: &Literal, variable: Option<String>) -> String {
        let at = self.leaves.len();
        let in_a_block = matches!(self.gap_in(&self.around), (Some(_), Some(_)));
        let walk = self.walk.or(in_a_block.then_some(Walk::Block));
        self.leaves.push(Leaf { within: self.within.clone(), barred: self.barred > 0, walk });
        let Some(place) = self.place.filter(|place| place.leaf == at) else {
            return variable.unwrap_or_else(|| literal.to_string());
        };
        self.fault = Some(self.here());
        match place.text {
            Placed::Fault => {
                // A second statement that can fault would have λ run the whole block, loop and all.
                let alone = matches!(self.walk, Some(Walk::LoopTest | Walk::LoopBound));
                let (kind, text) = Self::fault(if alone { 0 } else { place.form }, ty, literal);
                self.uses(kind);
                text
            }
            Placed::Twin => literal.to_string(),
            Placed::Other => literal.other(ty).to_string(),
            Placed::Block { .. } => format!("({{ hit = true; {literal} }})"),
        }
    }

    /// The kind of a fault, and an expression of type `ty` that always has it. Form 0 holds no statement that could fault.
    fn fault(form: usize, ty: &Ty, literal: &Literal) -> (&'static str, String) {
        let after = |stops: &str| format!("({{ let t: {ty} = {literal}; {stops} t }})");
        let nat = *ty == Ty::Nat;
        match form {
            1 => ("fault: Int / 0", after("let _ = 1 / 0;")),
            2 => ("fault: Int % 0", after("let _ = 1 % 0;")),
            3 => ("fault: assert", after("assert(false);")),
            4 => ("fault: panic", format!("(if 0 < 1 {{ panic(\"p\") }} else {{ {literal} }})")),
            5 if nat => ("fault: Nat / 0", format!("({{ let z: Nat = {literal}; (z / 0) }})")),
            5 => ("fault: Nat / 0", after("let z: Nat = 1; let _ = z / 0;")),
            6 if nat => ("fault: Nat % 0", format!("({{ let z: Nat = {literal}; (z % 0) }})")),
            6 => ("fault: Nat % 0", after("let z: Nat = 1; let _ = z % 0;")),
            7 if nat => ("fault: to_nat", "({ let z: Int = (-1); z.to_nat() })".to_owned()),
            7 => ("fault: to_nat", after("let z: Int = (-1); let _ = z.to_nat();")),
            _ => ("fault: head", format!("head(({{ let t: List<{ty}> = []; t }}))")),
        }
    }

    // --- Expressions ---

    /// The ways to write a value of type `ty`, the simplest first.
    fn forms(&self, ty: &Ty) -> Vec<(usize, Form)> {
        let mut forms = vec![(4, Form::Leaf)];
        forms.extend_from_slice(match ty {
            Ty::Int => &[(6, Form::Arithmetic), (1, Form::Negate), (2, Form::Sum), (1, Form::ToInt), (2, Form::Field)],
            Ty::Nat => &[(6, Form::Arithmetic), (2, Form::Len), (1, Form::Sum)],
            Ty::Bool => &[
                (4, Form::Less),
                (3, Form::Equal),
                (2, Form::Join),
                (1, Form::Not),
                (2, Form::Any),
                (2, Form::All),
                (1, Form::IsSome),
                (1, Form::IsEmpty),
                (1, Form::Field),
            ],
            Ty::List(_) => {
                &[(5, Form::Built), (4, Form::Map), (3, Form::Filter), (4, Form::Reorder), (1, Form::Append)]
            }
            Ty::Option(_) => &[(3, Form::Built), (3, Form::Find), (4, Form::AndThen), (1, Form::Pick)],
            Ty::Tuple(..) | Ty::Shape => &[(6, Form::Built)],
            Ty::Pt => &[(3, Form::Built), (6, Form::Update)],
        });
        forms.extend([
            (2, Form::If),
            (2, Form::Match),
            (1, Form::Block),
            (2, Form::ValueLoop),
            (2, Form::Fold),
            (1, Form::UnwrapOr),
            (1, Form::Project),
        ]);
        if self.funs.iter().any(|f| f.result == *ty) {
            forms.push((3, Form::Call));
        }
        if self.in_loop.is_some() || self.returns.is_some() {
            forms.push((6, Form::Exit));
        }
        forms
    }

    /// An expression of type `ty`. Its text needs no parentheses around it.
    fn expr(&mut self, ty: &Ty, depth: usize) -> String {
        let form = match ty {
            // Most conditions stand at the bottom, where a comparison of two leaves says more than `true`.
            Ty::Bool if depth == 0 && self.one_in(2) => Form::Less,
            _ if depth == 0 => Form::Leaf,
            _ => self.weighted(Form::Leaf, &self.forms(ty)),
        };
        self.expr_of(form, ty, depth.saturating_sub(1))
    }

    /// An expression of type `ty` and this form, whose parts nest `depth` deep.
    fn expr_of(&mut self, form: Form, ty: &Ty, depth: usize) -> String {
        match form {
            Form::Leaf => self.leaf(ty),
            Form::Built => self.built(ty, depth),
            Form::If => {
                let (c, a, b) = (self.expr(&Ty::Bool, depth), self.expr(ty, depth), self.expr(ty, depth));
                format!("(if {c} {{ {a} }} else {{ {b} }})")
            }
            Form::Match => self.matched(ty, depth),
            Form::Block => self.block(ty, depth),
            Form::ValueLoop => self.value_loop(ty, depth),
            Form::Exit => {
                let c = self.expr(&Ty::Bool, depth);
                let exit = self.exit(true, depth);
                let other = self.expr(ty, depth);
                format!("(if {c} {{ {exit} }} else {{ {other} }})")
            }
            Form::Call => self.call(ty, depth),
            Form::Fold => {
                let item = self.ty(1);
                self.uses("fold");
                let items = self.receiver(&Ty::List(Box::new(item.clone())), depth);
                let start = self.argument(|g| g.expr(ty, depth));
                let step = self.closure(&[ty.clone(), item], ty, depth);
                format!("{items}.fold({start}, {step})")
            }
            Form::UnwrapOr => {
                self.uses("unwrap_or");
                let option = self.receiver(&Ty::Option(Box::new(ty.clone())), depth);
                let other = self.argument(|g| g.expr(ty, depth));
                format!("{option}.unwrap_or({other})")
            }
            Form::Project => {
                let other = Box::new(self.ty(0));
                if self.one_in(2) {
                    let pair = Ty::Tuple(other, Box::new(ty.clone()));
                    format!("{}.1", self.part(|g| g.partly_read(&pair, depth)))
                } else {
                    let pair = Ty::Tuple(Box::new(ty.clone()), other);
                    format!("{}.0", self.part(|g| g.partly_read(&pair, depth)))
                }
            }
            Form::Arithmetic => self.arithmetic(ty, depth),
            Form::Negate => {
                self.uses("Int operator");
                format!("(-{})", self.expr(ty, depth))
            }
            Form::Sum => {
                self.uses("sum");
                let items = self.receiver(&Ty::List(Box::new(ty.clone())), depth);
                format!("{items}.sum()")
            }
            Form::ToInt => {
                self.uses("to_int");
                format!("{}.to_int()", self.receiver(&Ty::Nat, depth))
            }
            Form::Field => {
                let field = if *ty == Ty::Int { "x" } else { "on" };
                format!("{}.{field}", self.part(|g| g.partly_read(&Ty::Pt, depth)))
            }
            Form::Len => {
                self.uses("len");
                let item = self.ty(0);
                format!("{}.len()", self.argument(|g| g.partly_read(&Ty::List(Box::new(item)), depth)))
            }
            Form::Less | Form::Equal | Form::Join | Form::Not => self.boolean(form, depth),
            Form::Any | Form::All => {
                let item = self.ty(0);
                let name = if form == Form::Any { "any" } else { "all" };
                self.uses(name);
                let items = self.receiver(&Ty::List(Box::new(item.clone())), depth);
                format!("{items}.{name}({})", self.closure(&[item], &Ty::Bool, depth))
            }
            Form::IsSome => {
                self.uses("is_some");
                let item = self.ty(0);
                format!("{}.is_some()", self.argument(|g| g.partly_read(&Ty::Option(Box::new(item)), depth)))
            }
            Form::IsEmpty => {
                self.uses("is_empty");
                let item = self.ty(0);
                format!("is_empty({})", self.argument(|g| g.partly_read(&Ty::List(Box::new(item)), depth)))
            }
            Form::Map | Form::Filter | Form::Reorder | Form::Append => self.list(form, ty, depth),
            Form::Find | Form::AndThen | Form::Pick => self.option(form, ty, depth),
            Form::Update => {
                self.uses("struct update");
                self.holding_value(ty, |g| {
                    let field = if g.one_in(2) { "on" } else { "x" };
                    let base = g.stated(|g| g.base(field, depth));
                    let value = g.expr(if field == "on" { &Ty::Bool } else { &Ty::Int }, depth);
                    format!("(Pt {{ {field}: {value}, ..{base} }})")
                })
            }
        }
    }

    /// The base of a struct update that writes `field`. A base in a `let` of its own is worked out for that `let`,
    /// whatever the update reads of it.
    fn base(&mut self, field: &str, depth: usize) -> String {
        if self.one_in(3) {
            return self.bound(&Ty::Pt, depth);
        }
        self.uses("bare struct base");
        let mut part = |name: &str, ty: &Ty| {
            if name == field { self.walked(Walk::Base, |g| g.expr(ty, depth)) } else { self.expr(ty, depth) }
        };
        format!("(Pt {{ x: {}, on: {} }})", part("x", &Ty::Int), part("on", &Ty::Bool))
    }

    /// A value of type `ty` whose type its own text gives: a method's receiver must have a known type.
    fn bound(&mut self, ty: &Ty, depth: usize) -> String {
        if self.one_in(3)
            && let Some(name) = self.variable(ty)
        {
            return name;
        }
        self.with_t(ty, |g| g.expr(ty, depth), ty, "t")
    }

    /// The same, with no `let` around it half the time, where any text of type `ty` gives the type.
    fn bound_or_bare(&mut self, ty: &Ty, depth: usize) -> String {
        if names_itself(ty) && self.one_in(2) { self.expr(ty, depth) } else { self.bound(ty, depth) }
    }

    /// The same for something that reads only a part of the value. Half the time that is written out part by part, so
    /// that one the program never reads can hold the fault.
    fn partly_read(&mut self, ty: &Ty, depth: usize) -> String {
        if self.one_in(2) {
            return self.with_t(ty, |g| g.walked(Walk::Part, |g| g.built(ty, depth)), ty, "t");
        }
        self.bound_or_bare(ty, depth)
    }

    fn receiver(&mut self, ty: &Ty, depth: usize) -> String {
        self.argument(|g| g.bound(ty, depth))
    }

    /// `ty`'s own constructor, with an expression for each part.
    fn built(&mut self, ty: &Ty, depth: usize) -> String {
        match ty {
            Ty::Tuple(a, b) => {
                self.uses("tuple");
                format!("({}, {})", self.expr(a, depth), self.expr(b, depth))
            }
            Ty::List(item) => {
                let items = self.below(4);
                let items: Vec<String> = (0..items).map(|_| self.expr(item, depth)).collect();
                format!("[{}]", items.join(", "))
            }
            Ty::Option(item) => {
                if self.one_in(4) {
                    "Option::None".to_owned()
                } else {
                    format!("Option::Some({})", self.expr(item, depth))
                }
            }
            Ty::Shape => {
                if self.one_in(2) {
                    format!("Shape::Box({}, {})", self.expr(&Ty::Nat, depth), self.expr(&Ty::Bool, depth))
                } else {
                    format!("Shape::Line({})", self.expr(&Ty::Int, depth))
                }
            }
            Ty::Pt => {
                format!("(Pt {{ x: {}, on: {} }})", self.expr(&Ty::Int, depth), self.expr(&Ty::Bool, depth))
            }
            Ty::Int | Ty::Nat | Ty::Bool => self.leaf(ty),
        }
    }

    fn arithmetic(&mut self, ty: &Ty, depth: usize) -> String {
        let nat = *ty == Ty::Nat;
        self.uses(if nat { "Nat operator" } else { "Int operator" });
        // Each operator is a rule of its own on a machine, and division has the longest.
        let [often, times, divides] = self.sized([4, 2, 1], [1, 1, 2]);
        let ops = [(often, "+"), (often, "-"), (times, "*"), (divides, "/"), (divides, "%")];
        let op = self.weighted("+", &ops);
        match op {
            "*" => {
                self.scaled += 1;
                let value = self.operand(ty, op, depth);
                self.scaled -= 1;
                let by = self.literal(ty);
                if self.one_in(2) { format!("({by} * {value})") } else { format!("({value} * {by})") }
            }
            "/" | "%" => {
                let value = self.expr(ty, depth);
                self.uses(op);
                let by = ["2", "3", "(-2)"][self.below(if nat { 2 } else { 3 })];
                format!("({value} {op} {by})")
            }
            // Only a smaller first side shows that a `Nat` stops at 0.
            "-" if nat && self.one_in(2) => format!("({} - {})", self.below(2), self.operand(ty, op, depth)),
            _ => {
                let first = self.operand(ty, op, depth);
                // λ gives the first side of a `Nat` `+` before it works out the second, and a comparison may read no
                // more: it skips the fault in `2 >= 5 + head([])`. A `fn` may be called in a comparison further down.
                let bars = nat && op == "+" && (self.compared > 0 || self.within.is_some());
                let second = self.faultless(bars, |g| g.operand(ty, op, depth));
                format!("({first} {op} {second})")
            }
        }
    }

    /// An operand of `op` on two `ty`s: a 0 on the other side of a `Nat` `*` or `-` can settle the result.
    fn operand(&mut self, ty: &Ty, op: &str, depth: usize) -> String {
        let settled = *ty == Ty::Nat && matches!(op, "*" | "-" | "-=");
        if settled { self.part(|g| g.expr(ty, depth)) } else { self.expr(ty, depth) }
    }

    fn boolean(&mut self, form: Form, depth: usize) -> String {
        match form {
            Form::Less => {
                let nat = self.one_in(self.sized(3, 2));
                let ty = if nat { Ty::Nat } else { Ty::Int };
                let [int_name, nat_name, op] = [
                    ["Int <", "Nat <", "<"],
                    ["Int >", "Nat >", ">"],
                    ["Int <=", "Nat <=", "<="],
                    ["Int >=", "Nat >=", ">="],
                ][self.below(4)];
                self.uses(if nat { nat_name } else { int_name });
                if self.one_in(2) {
                    // Only equal sides tell `<=` from `<`, and two operands of their own seldom are.
                    let other = ["t", "(t + 1)", "t", "(t - 1)"][self.below(4)];
                    self.with_t(&ty, |g| g.expr(&ty, depth), &Ty::Bool, &format!("(t {op} {other})"))
                } else if nat {
                    // λ skips a fault on the lesser side of a strict comparison with a `Nat` of 0, so none goes there.
                    // Two literals alone would be `Int`s, so the first operand names its type.
                    self.compared += 1;
                    let first = self.faultless(op == "<", |g| g.bound(&Ty::Nat, depth));
                    let second = self.faultless(op == ">", |g| g.expr(&Ty::Nat, depth));
                    self.compared -= 1;
                    format!("({first} {op} {second})")
                } else {
                    format!("({} {op} {})", self.expr(&Ty::Int, depth), self.expr(&Ty::Int, depth))
                }
            }
            Form::Equal => {
                let ty = self.ty(2);
                let op = if self.one_in(self.sized(3, 2)) { "!=" } else { "==" };
                self.uses(op);
                if self.one_in(3) {
                    return self.with_t(&ty, |g| g.expr(&ty, depth), &Ty::Bool, &format!("(t {op} t)"));
                }
                self.part(|g| format!("({} {op} {})", g.bound(&ty, depth), g.expr(&ty, depth)))
            }
            Form::Join => {
                self.uses("Bool operator");
                let op = if self.one_in(2) { "||" } else { "&&" };
                format!("({} {op} {})", self.expr(&Ty::Bool, depth), self.expr(&Ty::Bool, depth))
            }
            _ => {
                self.uses("Bool operator");
                format!("(!{})", self.expr(&Ty::Bool, depth))
            }
        }
    }

    fn list(&mut self, form: Form, ty: &Ty, depth: usize) -> String {
        let Ty::List(item) = ty else { return self.leaf(ty) };
        match form {
            Form::Map => {
                self.uses("map");
                let from = self.ty_like(item, 0);
                let items = self.receiver(&Ty::List(Box::new(from.clone())), depth);
                format!("{items}.map({})", self.closure(&[from], item, depth))
            }
            Form::Filter => {
                self.uses("filter");
                let items = self.receiver(ty, depth);
                format!("{items}.filter({})", self.closure(&[(**item).clone()], &Ty::Bool, depth))
            }
            Form::Append => {
                self.uses("append");
                let items = self.receiver(ty, depth);
                format!("{items}.append({})", self.argument(|g| g.expr(ty, depth)))
            }
            _ => {
                let items = self.argument(|g| g.partly_read(ty, depth));
                let sorts = usize::from(matches!(**item, Ty::Int | Ty::Nat));
                let [reverse, sort] = self.sized([1, 5], [2, 2]);
                let names = [(reverse, "reverse"), (2, "take"), (2, "skip"), (sort * sorts, "sort")];
                let name = self.weighted("reverse", &names);
                self.uses(name);
                match name {
                    "take" | "skip" => format!("{items}.{name}({})", self.nat()),
                    _ => format!("{items}.{name}()"),
                }
            }
        }
    }

    fn option(&mut self, form: Form, ty: &Ty, depth: usize) -> String {
        let Ty::Option(item) = ty else { return self.leaf(ty) };
        let items = Ty::List(item.clone());
        match form {
            Form::Find => {
                self.uses("find");
                let items = self.receiver(&items, depth);
                format!("{items}.find({})", self.closure(&[(**item).clone()], &Ty::Bool, depth))
            }
            Form::AndThen => {
                self.uses("and_then");
                let from = self.ty_like(item, 0);
                let option = self.receiver(&Ty::Option(Box::new(from.clone())), depth);
                format!("{option}.and_then({})", self.closure(&[from], ty, depth))
            }
            _ => {
                let end = if self.one_in(2) { "last" } else { "first" };
                self.uses(end);
                format!("{}.{end}()", self.argument(|g| g.partly_read(&items, depth)))
            }
        }
    }

    /// A call of a `fn` that gives a `ty`.
    fn call(&mut self, ty: &Ty, depth: usize) -> String {
        let funs: Vec<Fun> = self.funs.iter().filter(|f| f.result == *ty).cloned().collect();
        let at = self.below(funs.len());
        match funs.get(at) {
            Some(fun) => self.call_of(fun, depth),
            None => self.leaf(ty),
        }
    }

    fn call_of(&mut self, fun: &Fun, depth: usize) -> String {
        self.calls.push(Call { callee: fun.name.clone(), site: self.here() });
        let mut args = Vec::new();
        if fun.recursive {
            args.push((1 + self.below(3)).to_string());
        }
        self.argument(|g| args.extend(fun.params.iter().map(|ty| g.expr(ty, depth))));
        format!("{}({})", fun.name, args.join(", "))
    }

    /// A block that ends in a value and may loop on the way to it.
    fn block(&mut self, ty: &Ty, depth: usize) -> String {
        if self.one_in(self.sized(4, 2)) {
            return self.idle_loop(ty);
        }
        let text = self.holding_block(ty, |g| {
            let first = if g.one_in(2) { Statement::ForRange } else { Statement::Let };
            let mut body = g.statement_of(first, depth);
            if g.one_in(3) {
                body += &g.statement_of(Statement::LetMut, depth);
                body += &g.statement_of(Statement::Assign, depth);
            }
            body + &g.expr(ty, depth)
        });
        format!("({{ {text} }})")
    }

    /// A block with a loop that changes nothing the program reads, so only a fault in its test or range shows that λ runs
    /// it. Nothing else in the block can fault: that alone would have λ run every statement of the block.
    fn idle_loop(&mut self, ty: &Ty) -> String {
        self.uses("idle loop");
        let text = self.holding_block(ty, |g| {
            let counter = g.counter();
            let head = g.stated(|g| {
                if g.one_in(2) {
                    let start = g.walked(Walk::LoopBound, |g| g.leaf_of(&Ty::Nat, &Literal::Nat(1), None));
                    let end = g.walked(Walk::LoopBound, |g| g.leaf_of(&Ty::Nat, &Literal::Nat(2), None));
                    format!("for a in {start}..{end} {{ {counter} += a; }}")
                } else {
                    let test = g.walked(Walk::LoopTest, |g| g.expr(&Ty::Bool, 0));
                    format!("while {counter} < 1 && {test} {{ {counter} += 1; }}")
                }
            });
            format!("let mut {counter}: Nat = 0; {head} {}", g.leaf(ty))
        });
        format!("({{ {text} }})")
    }

    /// The inside of a value block of type `ty`.
    fn holding_block(&mut self, ty: &Ty, write: impl FnOnce(&mut Self) -> String) -> String {
        self.holding(ty, |g| g.nested(write))
    }

    fn value_loop(&mut self, ty: &Ty, depth: usize) -> String {
        self.uses("value loop");
        self.uses("break");
        let text = self.holding_block(ty, |g| {
            let counter = g.counter();
            let turns = g.below(3);
            let carried = if g.one_in(3) { g.statement_of(Statement::LetMut, depth) } else { String::new() };
            let looped = |g: &mut Self| {
                g.looped(Loop::Value(ty.clone()), |g| {
                    // The test comes first, so a `continue` below it cannot skip it for ever.
                    let value = g.without_exits(|g| g.expr(ty, depth));
                    let more = if turns > 0 && g.one_in(2) { g.body(depth) } else { String::new() };
                    format!("if {counter} > {turns} {{ break {value}; }} {more}")
                })
            };
            let typed = matches!(ty, Ty::Tuple(..) | Ty::Pt);
            let body = if typed { g.stated(looped) } else { looped(g) };
            let turning = format!("loop {{ {counter} += 1; {body}}}");
            // The checker does not learn a loop's type from a `break` in code nothing reaches, such as an arm after a
            // `_`, and refuses a `.1` or a field of it there.
            let turning = if typed { format!("let t: {ty} = {turning}; t") } else { turning };
            format!("let mut {counter}: Nat = 0; {carried}{turning}")
        });
        format!("({{ {text} }})")
    }

    /// The counter of a loop, declared by the text around it.
    fn counter(&mut self) -> String {
        let name = self.unique("i");
        self.bind(&name, &Ty::Nat, true);
        if let Some(var) = self.scope.last_mut() {
            var.assignable = false;
        }
        name
    }

    // --- Patterns ---

    /// A pattern for `ty`, whether some value does not fit it, and the names it binds in `binds`.
    fn pattern(&mut self, ty: &Ty, depth: usize, nested: bool, binds: &mut Vec<(String, Ty)>) -> (String, bool) {
        if depth == 0 || self.one_in(3) {
            if self.one_in(4) {
                return ("_".to_owned(), false);
            }
            let name = self.shadowing(binds);
            binds.push((name.clone(), ty.clone()));
            return (name, false);
        }
        if nested {
            self.uses("nested pattern");
        }
        let mut sub = |g: &mut Self, ty: &Ty| g.pattern(ty, depth - 1, true, binds);
        match ty {
            Ty::Int => (self.int().to_string(), true),
            Ty::Nat => (self.nat().to_string(), true),
            Ty::Bool => (self.one_in(2).to_string(), true),
            Ty::Tuple(a, b) => {
                let ((a, some), (b, more)) = (sub(self, a), sub(self, b));
                (format!("({a}, {b})"), some || more)
            }
            Ty::List(item) => match self.below(3) {
                1 => (format!("[{}]", sub(self, item).0), true),
                2 => {
                    let first = sub(self, item).0;
                    let rest = self.shadowing(binds);
                    binds.push((rest.clone(), ty.clone()));
                    (format!("[{first}, {rest} @ ..]"), true)
                }
                _ => ("[]".to_owned(), true),
            },
            Ty::Option(item) => {
                if self.one_in(3) {
                    ("Option::None".to_owned(), true)
                } else {
                    (format!("Option::Some({})", sub(self, item).0), true)
                }
            }
            Ty::Shape => match self.below(3) {
                1 => (format!("Shape::Line({})", sub(self, &Ty::Int).0), true),
                2 => (format!("Shape::Box({}, {})", sub(self, &Ty::Nat).0, sub(self, &Ty::Bool).0), true),
                _ => ("Shape::Dot".to_owned(), true),
            },
            Ty::Pt => {
                let ((x, some), (on, more)) = (sub(self, &Ty::Int), sub(self, &Ty::Bool));
                (format!("Pt {{ x: {x}, on: {on} }}"), some || more)
            }
        }
    }

    fn matched(&mut self, ty: &Ty, depth: usize) -> String {
        self.uses("match");
        if self.one_in(self.sized(2, 4)) {
            return self.holding_value(ty, |g| g.unread_match(ty, depth));
        }
        self.holding_value(ty, |g| g.read_match(ty, depth))
    }

    /// A `match` whose arms read no more of its scrutinee than which variant it is.
    fn unread_match(&mut self, ty: &Ty, depth: usize) -> String {
        self.uses("match");
        self.uses("unread match");
        let on = match self.below(5) {
            0 => Ty::Pt,
            1 => Ty::Shape,
            2 => Ty::Int,
            _ => Ty::Tuple(Box::new(self.ty(0)), Box::new(Ty::Bool)),
        };
        let exits = (self.in_loop.is_some() || self.returns.is_some()) && self.below(4) > 0;
        let walk = if exits { Walk::GuardedScrutinee } else { Walk::Scrutinee };
        let value = self.stated(|g| {
            // A `let` of its own would have λ work the value out whatever the `match` does.
            if names_itself(&on) { g.walked(walk, |g| g.built(&on, depth)) } else { g.bound(&on, depth) }
        });
        // This name is in no scope, so nothing written below reads it.
        let name = self.unique("u");
        let pattern = match &on {
            Ty::Tuple(..) => format!("(_, {name})"),
            Ty::Pt => format!("Pt {{ x: {name}, on: _ }}"),
            Ty::Shape => format!("Shape::Line({name})"),
            _ => name,
        };
        let guard = if exits {
            self.uses("exit inside a guard");
            let (c, exit) = (self.expr(&Ty::Bool, 0), self.exit(true, depth));
            format!(" if (if {c} {{ {exit} }} else {{ {} }})", self.one_in(2))
        } else {
            String::new()
        };
        let first = self.expr(ty, depth);
        if guard.is_empty() && on != Ty::Shape {
            return format!("(match {value} {{ {pattern} => {first} }})");
        }
        format!("(match {value} {{ {pattern}{guard} => {first}, _ => {} }})", self.expr(ty, depth))
    }

    fn read_match(&mut self, ty: &Ty, depth: usize) -> String {
        let on = self.ty(1);
        let value = self.stated(|g| g.bound_or_bare(&on, depth));
        let mut arms = Vec::new();
        for _ in 0..=self.below(2) {
            let mut binds = Vec::new();
            let (pattern, refutable) = self.pattern(&on, 2, false, &mut binds);
            // A pattern that fits every value needs a guard, or no later arm could run.
            let guarded = !refutable || self.one_in(3);
            arms.push(self.arm(&pattern, &binds, guarded, ty, depth));
        }
        // The last arms take whatever is left.
        match &on {
            Ty::Option(item) if self.one_in(2) => {
                arms.push(self.arm("Option::None", &[], false, ty, depth));
                let name = self.shadowing(&[]);
                let binds = [(name.clone(), (**item).clone())];
                arms.push(self.arm(&format!("Option::Some({name})"), &binds, false, ty, depth));
            }
            _ => {
                let name = self.shadowing(&[]);
                arms.push(self.arm(&name, &[(name.clone(), on.clone())], false, ty, depth));
            }
        }
        format!("(match {value} {{ {} }})", arms.join(", "))
    }

    fn arm(&mut self, pattern: &str, binds: &[(String, Ty)], guarded: bool, ty: &Ty, depth: usize) -> String {
        let bound = self.scope.len();
        for (name, ty) in binds {
            self.bind(name, ty, false);
        }
        let guard = if guarded {
            self.uses("guard");
            format!(" if {}", self.expr(&Ty::Bool, depth))
        } else {
            String::new()
        };
        let value = self.expr(ty, depth);
        self.scope.truncate(bound);
        format!("{pattern}{guard} => {value}")
    }

    // --- Statements ---

    /// Statements in a scope of their own, each with a space after it.
    fn body(&mut self, depth: usize) -> String {
        let bound = self.scope.len();
        let count = 1 + self.below(2);
        let text = (0..count).map(|_| self.statement(depth)).collect();
        self.scope.truncate(bound);
        text
    }

    fn statement(&mut self, depth: usize) -> String {
        let nested = usize::from(depth > 0);
        let exits = usize::from(self.in_loop.is_some() || self.returns.is_some());
        let kind = self.weighted(
            Statement::Assign,
            &[
                (5, Statement::Assign),
                (3, Statement::Let),
                (1, Statement::LetMut),
                (2, Statement::LetPattern),
                (2 * nested, Statement::If),
                (2 * nested, Statement::ForRange),
                (2 * nested, Statement::ForList),
                (2 * nested, Statement::While),
                (4 * exits, Statement::Exit),
            ],
        );
        self.statement_of(kind, depth)
    }

    fn statement_of(&mut self, kind: Statement, depth: usize) -> String {
        self.stated(|g| g.written(kind, depth)) + " "
    }

    fn written(&mut self, kind: Statement, depth: usize) -> String {
        let below = depth.saturating_sub(1);
        match kind {
            Statement::Let if self.one_in(3) => self.unread_let(Walk::Field, depth),
            Statement::Let => {
                let ty = self.ty(2);
                let value = self.expr(&ty, depth);
                let name = self.shadowing(&[]);
                self.declare(&name, &ty, false);
                format!("let {name}: {ty} = {value};")
            }
            Statement::LetMut => {
                self.uses("let mut");
                let ty = self.ty(2);
                let value = self.expr(&ty, depth);
                let name = self.unique("k");
                self.declare(&name, &ty, true);
                format!("let mut {name}: {ty} = {value};")
            }
            Statement::LetPattern => {
                self.uses("let pattern");
                self.uses("tuple");
                if self.one_in(3) {
                    let (a, b) = self.walked(Walk::Pattern, |g| (g.expr(&Ty::Int, below), g.expr(&Ty::Bool, below)));
                    let (first, second) = (self.unique("u"), self.unique("u"));
                    self.root(&first);
                    self.root(&second);
                    return format!("let ({first}, {second}) = ({a}, {b});");
                }
                let (a, b) = (self.ty(1), self.ty(1));
                let value = self.bound(&Ty::Tuple(Box::new(a.clone()), Box::new(b.clone())), depth);
                let first = self.shadowing(&[]);
                let second = self.shadowing(&[(first.clone(), a.clone())]);
                self.declare(&first, &a, false);
                self.declare(&second, &b, false);
                format!("let ({first}, {second}) = {value};")
            }
            Statement::Assign => self.assignment(depth),
            Statement::If => {
                self.uses("if statement");
                let (c, then) = (self.expr(&Ty::Bool, below), self.body(below));
                // The `;` keeps a `(` after the `else` block from calling it.
                let other = if self.one_in(3) { format!(" else {{ {}}};", self.body(below)) } else { String::new() };
                format!("if {c} {{ {then}}}{other}")
            }
            Statement::ForRange => self.for_range(below),
            Statement::ForList => {
                self.uses("for over a list");
                let item = self.ty(1);
                // A name in no scope leaves the items unread.
                let read = self.one_in(2);
                let items = match () {
                    () if self.one_in(3) => self.bound(&Ty::List(Box::new(item.clone())), below),
                    () if read => self.bare_list(&item, below),
                    () => self.walked(Walk::List, |g| g.bare_list(&item, below)),
                };
                let name = if read { self.shadowing(&[]) } else { self.unique("u") };
                let body = self.turn(|g| {
                    if read {
                        g.bind(&name, &item, false);
                    }
                    g.body(below)
                });
                format!("for {name} in {items} {{ {body}}}")
            }
            Statement::While => {
                self.uses("while");
                let counter = self.counter();
                self.root(&counter);
                let turns = 1 + self.below(2);
                let more = if self.one_in(2) { format!(" && {}", self.expr(&Ty::Bool, below)) } else { String::new() };
                let body = self.turn(|g| g.body(below));
                format!("let mut {counter}: Nat = 0; while {counter} < {turns}{more} {{ {counter} += 1; {body}}}")
            }
            Statement::Exit => {
                let c = self.expr(&Ty::Bool, below);
                let exit = self.exit(false, below);
                format!("if {c} {{ {exit}; }}")
            }
        }
    }

    /// A `let` whose variable nothing reads, the answer included. Most often it holds a variant with a field.
    fn unread_let(&mut self, walk: Walk, depth: usize) -> String {
        self.uses("unread let");
        let ty = match self.below(4) {
            0 => self.ty(2),
            1 => Ty::Option(Box::new(self.ty(0))),
            _ => Ty::Shape,
        };
        let value = self.walked(walk, |g| g.built(&ty, depth));
        let name = self.unique("u");
        self.root(&name);
        format!("let {name}: {ty} = {value};")
    }

    /// A statement in one of the shapes that the rest of a program seldom gives a `Walk`. Nothing reads what it works out.
    fn rarely_written(&mut self) -> String {
        let ints = Ty::List(Box::new(Ty::Int));
        let name = self.unique("u");
        let shape = self.below(8);
        if shape == 1 {
            let items = self.walked(Walk::List, |g| g.bare_list(&Ty::Int, 1));
            return format!("for {name} in {items} {{ m += 1; }}");
        }
        self.root(&name);
        match shape {
            2 | 3 => format!("let {name}: Pt = {};", self.expr_of(Form::Update, &Ty::Pt, 0)),
            4 | 5 => format!("let {name}: Int = {};", self.idle_loop(&Ty::Int)),
            6 => {
                let (total, item) = (self.unique("u"), self.unique("u"));
                let value = self.argument(|g| g.after_unread_let(&Ty::Int, 1));
                let items = "({ let t: List<Int> = [1, 2]; t })";
                format!("let {name}: Int = {items}.fold(0, |{total}: Int, {item}: Int| {value});")
            }
            _ => {
                let item = |g: &mut Self| format!("[{}]", g.walked(Walk::Part, |g| g.expr(&Ty::Int, 1)));
                let items = self.argument(|g| g.with_t(&ints, item, &ints, "t"));
                format!("let {name}: Nat = {items}.len();")
            }
        }
    }

    /// Binds a variable a statement declares.
    fn declare(&mut self, name: &str, ty: &Ty, mutable: bool) {
        self.bind(name, ty, mutable);
        self.root(name);
    }

    /// Whether what a statement here declares is a variable of the root.
    fn at_root(&self) -> bool {
        matches!(self.around[..], [Around::Statement(_)])
    }

    /// Records `name` as a root variable when the statement declaring it is one of the root's own.
    fn root(&mut self, name: &str) {
        if self.at_root() {
            self.roots.push(name.to_owned());
        }
    }

    /// The body `write` gives of a `for` or `while`, whose names end with it.
    fn turn(&mut self, write: impl FnOnce(&mut Self) -> String) -> String {
        let bound = self.scope.len();
        let text = self.looped(Loop::Plain, write);
        self.scope.truncate(bound);
        text
    }

    /// What `write` writes with `kind` as the innermost loop.
    fn looped(&mut self, kind: Loop, write: impl FnOnce(&mut Self) -> String) -> String {
        let outer = self.in_loop.replace(kind);
        let around = std::mem::replace(&mut self.around_loop, self.around.len());
        let text = write(self);
        self.in_loop = outer;
        self.around_loop = around;
        text
    }

    /// A loop over a range that adds to a `let mut` around it on each turn, and never adds 0, so a turn too many or
    /// too few changes the total.
    fn for_range(&mut self, depth: usize) -> String {
        self.uses("for over a range");
        let int = !self.one_in(4);
        let ty = if int { Ty::Int } else { Ty::Nat };
        let (declared, total) = if let Some(name) = self.assignable(&ty) {
            (String::new(), name)
        } else {
            self.uses("let mut");
            let name = self.unique("s");
            self.declare(&name, &ty, true);
            (format!("let mut {name}: {ty} = 0; "), name)
        };
        let turns = 1 + self.below(3);
        let inclusive = self.one_in(4);
        // Most start below zero, and some end there: a machine compares two negative `Int`s by a rule of its own.
        let start = if int { [0, -4, -3, -2, -1][self.below(5)] } else { [0, 1, 2][self.below(3)] };
        let end = start + i64::try_from(turns).unwrap_or(1) - i64::from(inclusive);
        // A `Nat` below 0 is none, so a range that ends there never turns, whatever its start.
        let end = if !int && self.one_in(4) { 0 } else { end };
        let ends_at_0 = !int && !inclusive && end == 0;
        let in_start = self.leaves.len();
        let start = self.range_bound(start, &ty, depth);
        let in_end = self.leaves.len();
        let end = self.range_bound(end, &ty, depth);
        // λ skips a fault at the end of a block that starts such a range where the end holds a `loop` or an exit: then it
        // works the start out only for the test, which reads nothing of it beside a 0. So no fault goes in that start.
        if ends_at_0 && ["loop {", "break", "continue", "return"].iter().any(|exit| end.contains(exit)) {
            self.leaves[in_start..in_end].iter_mut().for_each(|leaf| leaf.barred = true);
        }
        let name = self.shadowing(&[]);
        let more = self.one_in(2);
        let body = self.turn(|g| {
            g.bind(&name, &ty, false);
            if more { g.body(depth) } else { String::new() }
        });
        let step = if int { format!("{name} + {name} + 1") } else { format!("{name} + 1") };
        let dots = if inclusive { "..=" } else { ".." };
        format!("{declared}for {name} in {start}{dots}{end} {{ {total} += {step}; {body}}}")
    }

    /// A bound of a range at `n` or just above it, which keeps the loop short.
    fn range_bound(&mut self, n: i64, ty: &Ty, depth: usize) -> String {
        let at = |n: i64| if *ty == Ty::Nat { Literal::Nat(n.unsigned_abs()) } else { Literal::Int(n) };
        if self.one_in(self.sized(4, 2)) {
            self.uses("range bound with a choice");
            let c = self.expr(&Ty::Bool, depth);
            return format!("(if {c} {{ {} }} else {{ {} }})", at(n), at(n + 1));
        }
        self.leaf_of(ty, &at(n), None)
    }

    /// A list with no `let` around it, whose first item gives its type.
    fn bare_list(&mut self, item: &Ty, depth: usize) -> String {
        self.uses("bare for list");
        let first = self.literal(item);
        let first = if names_itself(item) { first.to_string() } else { format!("({{ let t: {item} = {first}; t }})") };
        let rest: Vec<String> = (0..=self.below(2)).map(|_| self.expr(item, depth)).collect();
        format!("[{first}, {}]", rest.join(", "))
    }

    /// A `let mut` of type `ty` this statement may write.
    fn assignable(&mut self, ty: &Ty) -> Option<String> {
        let names: Vec<String> = self.writable().into_iter().filter(|v| v.ty == *ty).map(|v| v.name).collect();
        let at = if names.len() > 1 { self.below(names.len()) } else { 0 };
        names.into_iter().nth(at)
    }

    /// The variables a statement here may write: a value block writes none outside it.
    fn writable(&self) -> Vec<Var> {
        self.scope.iter().filter(|v| v.assignable && v.level == self.level).cloned().collect()
    }

    fn assignment(&mut self, depth: usize) -> String {
        let vars = self.writable();
        let at = self.below(vars.len());
        let Some(var) = vars.into_iter().nth(at) else { return self.written(Statement::LetMut, depth) };
        self.uses("assignment");
        let number = matches!(var.ty, Ty::Int | Ty::Nat);
        let op = if number { self.weighted("+=", &[(4, "+="), (2, "-="), (1, "=")]) } else { "=" };
        let grows = usize::from(op == "+=" && self.in_loop.is_some());
        self.scaled += grows;
        let value = self.operand(&var.ty, op, depth);
        self.scaled -= grows;
        format!("{} {op} {value};", var.name)
    }

    /// `return`, `break` or `continue`, whichever may stand here.
    fn exit(&mut self, inside_a_value: bool, depth: usize) -> String {
        let (loops, returns) = (usize::from(self.in_loop.is_some()), usize::from(self.returns.is_some()));
        let often = self.sized(2, 1);
        let words = [(often * loops, "break"), (loops, "continue"), (often * returns, "return")];
        let word = self.weighted("break", &words);
        let from = if word == "return" { 0 } else { self.around_loop };
        for step in &self.around[from..] {
            if let Around::Statement(statement) = *step {
                self.exits[statement] = true;
            }
        }
        let value = match (word, &self.in_loop, &self.returns) {
            ("break", Some(Loop::Value(ty)), _) | ("return", _, Some(ty)) => Some(ty.clone()),
            _ => None,
        };
        self.uses(match (word, inside_a_value) {
            ("return", false) => "return",
            ("return", true) => "return inside a value",
            ("continue", false) => "continue",
            ("continue", true) => "continue inside a value",
            (_, false) => "break",
            (_, true) => "break inside a value",
        });
        match value {
            Some(ty) => format!("{word} {}", self.without_exits(|g| g.expr(&ty, depth))),
            None => word.to_owned(),
        }
    }

    // --- Declarations and the root ---

    /// A `fn`, left where the code below it can call it.
    fn function(&mut self) -> String {
        self.uses("fn");
        let name = self.unique("f");
        let recursive = self.one_in(2);
        let swaps = recursive && self.one_in(2);
        let result = self.ty(2);
        let first = self.ty_like(&result, 1);
        let second = if swaps { first.clone() } else { self.ty_like(&result, 1) };
        let result = if swaps { Ty::Tuple(Box::new(first.clone()), Box::new(first.clone())) } else { result };
        let fun = Fun { name: name.clone(), params: vec![first.clone(), second.clone()], result, recursive };
        let scope = std::mem::take(&mut self.scope);
        self.bind("p0", &first, false);
        self.bind("p1", &second, false);
        self.returns = Some(fun.result.clone());
        self.within = Some(name.clone());
        let body = self.holding(&fun.result, |g| {
            let small = g.size == Size::Small;
            let (most, statements, value) = g.sized((3, DEPTH - 1, DEPTH - 1), (2, 0, 1));
            let before = if small && g.one_in(3) {
                g.statement_of(Statement::Exit, 0)
            } else {
                (0..g.below(most)).map(|_| g.statement(statements)).collect()
            };
            let value = match () {
                () if swaps => "(p0, p1)".to_owned(),
                () if g.one_in(3) => g.holding_value(&fun.result, |g| g.unread_match(&fun.result, value - 1)),
                () if small && g.one_in(3) => g.expr_of(Form::Exit, &fun.result, 0),
                () => g.expr(&fun.result, value),
            };
            if !recursive {
                return before + &value;
            }
            g.uses("recursive fn");
            let args = if swaps {
                g.uses("swapped arguments");
                "p1, p0".to_owned()
            } else {
                g.argument(|g| format!("{}, {}", g.expr(&first, 1), g.expr(&second, 1)))
            };
            let again = format!("{name}((n - 1), {args})");
            let step = match fun.result {
                Ty::Int if g.one_in(2) => format!("({again} - {})", g.leaf(&Ty::Int)),
                _ => again,
            };
            format!("{before}if n == 0 {{ {value} }} else {{ {step} }}")
        });
        self.within = None;
        self.returns = None;
        self.scope = scope;
        let counter = if recursive { "n: Nat, " } else { "" };
        let text = format!("fn {name}({counter}p0: {first}, p1: {second}) -> {} {{ {body} }}\n", fun.result);
        self.funs.push(fun);
        text
    }

    /// A form of expression and a type that has it. The forms that pick among several constructs, and those whose programs
    /// are often too long, come up more often than the rest.
    fn shape(&mut self) -> (Form, Ty) {
        let list = |item| Ty::List(Box::new(item));
        let option = || Ty::Option(Box::new(Ty::Int));
        let shapes = [
            (2, Form::Arithmetic, Ty::Int),
            (7, Form::Arithmetic, Ty::Nat),
            (3, Form::Less, Ty::Bool),
            (6, Form::Equal, Ty::Bool),
            (3, Form::Join, Ty::Bool),
            (5, Form::Any, Ty::Bool),
            (3, Form::All, Ty::Bool),
            (3, Form::Map, list(Ty::Int)),
            (3, Form::Filter, list(Ty::Int)),
            (12, Form::Reorder, list(Ty::Int)),
            (3, Form::Append, list(Ty::Nat)),
            (5, Form::Find, option()),
            (3, Form::AndThen, option()),
            (6, Form::Pick, option()),
            (3, Form::Update, Ty::Pt),
            (3, Form::Fold, Ty::Int),
            (3, Form::ValueLoop, Ty::Int),
            (7, Form::Match, Ty::Int),
            (2, Form::Len, Ty::Nat),
            (2, Form::Sum, Ty::Int),
            (2, Form::ToInt, Ty::Int),
            (3, Form::IsSome, Ty::Bool),
            (3, Form::IsEmpty, Ty::Bool),
            (2, Form::UnwrapOr, Ty::Int),
            (4, Form::Block, Ty::Int),
        ];
        let at = self.weighted(0, &shapes.iter().enumerate().map(|(at, shape)| (shape.0, at)).collect::<Vec<_>>());
        let (_, form, ty) = &shapes[at];
        (*form, ty.clone())
    }

    /// A statement of the root of a small program.
    fn shown(&mut self) -> String {
        match self.below(6) {
            0 | 5 => self.stated(Self::left_early),
            1 | 2 => {
                let kinds = [
                    (1, Statement::LetMut),
                    (3, Statement::LetPattern),
                    (4, Statement::If),
                    (3, Statement::ForRange),
                    (5, Statement::ForList),
                    (3, Statement::While),
                ];
                let kind = self.weighted(Statement::LetMut, &kinds);
                self.statement_of(kind, 1)
            }
            _ => self.stated(|g| {
                let (form, ty) = g.shape();
                let value = g.expr_of(form, &ty, 0);
                let name = g.shadowing(&[]);
                g.declare(&name, &ty, false);
                format!("let {name}: {ty} = {value};")
            }),
        }
    }

    /// A loop with an exit in its body.
    fn left_early(&mut self) -> String {
        self.uses("for over a range");
        let body = self.turn(|g| {
            let at = g.below(6);
            if at < 2 {
                return g.statement_of(Statement::Exit, 0);
            }
            g.stated(|g| {
                let value = if at > 3 { g.unread_match(&Ty::Int, 0) } else { g.expr_of(Form::Exit, &Ty::Int, 0) };
                format!("m += {value}; ")
            })
        });
        format!("for {} in 0..2 {{ {body}m += 1; }}", self.unique("u"))
    }

    fn program(mut self) -> Written {
        self.reads_outer_mut = self.one_in(8);
        let (mut functions, mut body) = (String::new(), String::new());
        let small = self.size == Size::Small;
        for _ in 0..self.weighted(0, self.sized(&[(3, 0), (3, 1), (1, 2)], &[(2, 0), (1, 1)])) {
            functions += &self.function();
        }
        self.uses("let mut");
        let _ = writeln!(body, "let mut m: Int = {};", Literal::Int(self.int()));
        self.bind("m", &Ty::Int, true);
        self.roots.push("m".to_owned());
        if self.below(4) > 0 {
            let (p, q) = (self.int(), self.int());
            let q = Literal::Int(if p == q { p - 1 } else { q });
            let _ = writeln!(body, "let p: Int = {}; let q: Int = {q};", Literal::Int(p));
            for name in ["p", "q"] {
                self.bind(name, &Ty::Int, false);
                self.roots.push(name.to_owned());
            }
        }
        for _ in 0..self.below(self.sized(5, 2)) {
            body += if small { self.shown() } else { self.statement(DEPTH) }.trim_end();
            body += "\n";
        }
        // λ alone tells these shapes apart, and it does not run the small programs.
        if self.faulty && !small {
            let _ = writeln!(body, "{}", self.stated(Self::rarely_written));
        }
        let mut kept = Vec::new();
        for (i, fun) in self.funs.clone().iter().enumerate() {
            let name = format!("r{i}");
            let _ = writeln!(body, "let {name}: {} = {};", fun.result, self.call_of(fun, 1));
            self.bind(&name, &fun.result, false);
            kept.push(name);
        }
        let (ty, out) = if small {
            let (form, ty) = self.shape();
            let value = self.expr_of(form, &ty, 0);
            (ty, value)
        } else {
            let ty = self.ty(2);
            let value = self.expr(&ty, DEPTH);
            (ty, value)
        };
        let _ = writeln!(body, "let out: {ty} = {out};");

        let mut names = vec!["out".to_owned()];
        for name in self.roots.clone() {
            let dropped = if self.faulty { self.below(3) > 0 } else { self.one_in(5) };
            // `unread_let` names its variables so.
            if !dropped && !name.starts_with('u') {
                names.push(name);
            }
        }
        names.extend(kept.iter().cloned());
        for (name, construct) in [("Pt", "struct"), ("Shape", "enum"), ("Option", "Option"), ("[", "list")] {
            if functions.contains(name) || body.contains(name) {
                self.uses(construct);
            }
        }
        let mut roots = vec!["out".to_owned()];
        roots.append(&mut self.roots);
        roots.extend(kept);
        let open: Vec<usize> = (0..self.leaves.len())
            .filter(|&at| !self.is_barred(self.leaves[at].within.as_deref(), self.leaves[at].barred))
            .collect();
        let mut walked: BTreeMap<Walk, Vec<usize>> = BTreeMap::new();
        for &at in &open {
            if let Some(walk) = self.leaves[at].walk {
                walked.entry(walk).or_default().push(at);
            }
        }
        Written {
            tag: self.tag(),
            body: functions + &body,
            answer: answer(&names),
            roots,
            constructs: self.constructs,
            walked,
            open,
        }
    }

    // --- The fault's tag ---

    /// The calls of the `fn` `name`. Following them from a `fn` to what calls it ends, because a `fn` calls only those
    /// written before it.
    fn calls_of<'c>(&'c self, name: Option<&'c str>) -> impl Iterator<Item = &'c Site> {
        self.calls.iter().filter(move |call| Some(call.callee.as_str()) == name).map(|call| &call.site)
    }

    /// Whether no fault may stand here: `barred`, or in the body of a `fn` that a barred place calls.
    fn is_barred(&self, within: Option<&str>, barred: bool) -> bool {
        barred || self.calls_of(within).any(|site| self.is_barred(site.within.as_deref(), site.barred))
    }

    /// The first gap out from a point, and the outermost block that λ runs if it runs what is inside the gap.
    ///
    /// λ works out each statement of a block it runs. So from a point in a statement, with no gap between them, the
    /// question moves on to the block that holds the statement: λ meets a fault at the point if it runs that block.
    fn gap_in(&self, around: &[Around]) -> (Option<Gap>, Option<usize>) {
        let (mut judged, mut in_statement) = (None, false);
        for step in around.iter().rev() {
            match *step {
                Around::Gap(gap) => return (Some(gap), judged),
                Around::Statement(statement) if self.exits[statement] => return (Some(Gap::Exit), judged),
                Around::Statement(_) => in_statement = true,
                Around::Block(block) if in_statement => (judged, in_statement) = (Some(block), false),
                Around::Block(_) => {}
            }
        }
        (None, judged)
    }

    /// The first gap around `site`, or around a call that leads to it.
    fn gap_at(&self, site: &Site) -> Option<Gap> {
        self.gap_in(&site.around).0.or_else(|| self.calls_of(site.within.as_deref()).find_map(|call| self.gap_at(call)))
    }

    fn tag(&self) -> Tag {
        let Some(site) = &self.fault else { return Tag::default() };
        let (gap, block) = self.gap_in(&site.around);
        Tag { gap: gap.or_else(|| self.gap_at(site)), block }
    }
}

/// Whether any expression of type `ty` gives its type away. A number alone is an `Int`, and `[]` and `Option::None` do
/// not say of what.
fn names_itself(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Bool | Ty::Shape | Ty::Pt => true,
        Ty::Tuple(a, b) => names_itself(a) && names_itself(b),
        Ty::Nat | Ty::List(_) | Ty::Option(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Sweep::run` finds a program for each of `CONSTRUCTS`, so this holds the list to being all of them.
    #[cfg(feature = "proptest")]
    #[test]
    fn a_sweep_gives_each_construct_its_turn() {
        for size in [Size::Full, Size::Small] {
            let seen = std::cell::RefCell::new(BTreeSet::new());
            let programs = u32::try_from(2 * CONSTRUCTS.len()).unwrap();
            let run = Sweep { programs, seed: Sweep::SEED, size, slow: false }.run(
                "",
                |_, _| true,
                |place, generated| {
                    let wanted = CONSTRUCTS[(place as usize - 1) % CONSTRUCTS.len()];
                    assert!(generated.constructs.contains(wanted), "program {place} has no {wanted:?}");
                    seen.borrow_mut().extend(&generated.constructs);
                    Ok(())
                },
            );
            assert_eq!(run, Ok(()));
            assert_eq!(seen.into_inner(), BTreeSet::from(CONSTRUCTS));
        }
    }

    const FIRST_LEAF: Place = Place { leaf: 0, form: 0, text: Placed::Fault };

    /// The tag of a fault in the body of `f0`, once `calls` has called `f0` and the `fn` written after it.
    fn tag(calls: impl Fn(&mut Gen, &Fun, &Fun)) -> Tag {
        let mut g = Gen::new(Choices { rest: &[] }, true, Some(FIRST_LEAF));
        assert!(g.function().contains("head("), "the first leaf is `f0`'s value");
        let _ = g.function();
        let [f0, f1] = g.funs.clone().try_into().ok().unwrap();
        calls(&mut g, &f0, &f1);
        g.tag()
    }

    /// Holds the tag to `gap` where a call that `in_gap` writes leads to the fault, and to none where no such call does.
    fn only_where_a_call_is(gap: Gap, in_gap: impl Fn(&mut Gen, &Fun)) {
        let call = |g: &mut Gen, fun: &Fun| drop(g.call_of(fun, 0));
        let in_f1 = |g: &mut Gen, write: &dyn Fn(&mut Gen)| {
            g.within = Some("f1".to_owned());
            write(g);
            g.within = None;
        };
        let gapped = Tag { gap: Some(gap), block: None };
        assert_eq!(tag(|g, f0, _| in_gap(g, f0)), gapped);
        assert_eq!(tag(|g, _, f1| in_gap(g, f1)), Tag::default(), "`f1` does not call `f0`");
        let f1_in_gap = tag(|g, f0, f1| {
            in_f1(g, &|g| call(g, f0));
            in_gap(g, f1);
        });
        assert_eq!(f1_in_gap, gapped);
        let f0_in_gap = tag(|g, f0, f1| {
            in_f1(g, &|g| in_gap(g, f0));
            call(g, f1);
        });
        assert_eq!(f0_in_gap, gapped);
        let at_the_root = tag(|g, f0, f1| {
            in_f1(g, &|g| call(g, f0));
            call(g, f0);
            call(g, f1);
        });
        assert_eq!(at_the_root, Tag::default());
    }

    #[test]
    fn a_fault_in_a_fn_is_in_an_argument_only_where_a_call_is() {
        only_where_a_call_is(Gap::Argument, |g, fun| drop(g.argument(|g| g.call_of(fun, 0))));
    }

    #[test]
    fn a_fault_in_a_fn_is_in_a_part_only_where_a_call_is() {
        only_where_a_call_is(Gap::Part, |g, fun| drop(g.part(|g| g.call_of(fun, 0))));
    }

    #[test]
    fn a_fault_in_a_fn_is_in_an_exit_only_where_a_call_is() {
        // The `return` comes after the call, and the statement beside it holds none.
        let statement = |g: &mut Gen, fun: &Fun, returns: bool| {
            g.stated(|g| {
                let _ = g.call_of(fun, 0);
                if returns {
                    g.returns = Some(Ty::Int);
                    let _ = g.exit(false, 0);
                    g.returns = None;
                }
            });
        };
        only_where_a_call_is(Gap::Exit, |g, fun| statement(g, fun, true));
        let beside = tag(|g, f0, f1| {
            statement(g, f1, true);
            statement(g, f0, false);
        });
        assert_eq!(beside, Tag::default());
    }

    /// The tag of each leaf `write` writes, in order: `.` for none, or the first letter of its gap, and a capital where a
    /// block is judged in the leaf's stead.
    fn tags(choices: &[u32], write: impl Fn(&mut Gen) -> String) -> String {
        let run = |place| {
            let mut g = Gen::new(Choices { rest: choices }, true, place);
            let _ = write(&mut g);
            g
        };
        let letter = |leaf| {
            let Tag { gap, block, .. } = run(Some(Place { leaf, ..FIRST_LEAF })).tag();
            let letter = match gap {
                None => return '.',
                Some(Gap::Argument) => 'a',
                Some(Gap::Part) => 'p',
                Some(Gap::Exit) => 'e',
            };
            if block.is_some() { letter.to_ascii_uppercase() } else { letter }
        };
        (0..run(None).leaves.len()).map(letter).collect()
    }

    /// Each form with the choices that write it, and the tag of each leaf in it where nothing stands around it.
    #[test]
    fn each_form_tags_only_what_lambda_may_skip() {
        let list = Ty::List(Box::new(Ty::Int));
        let option = Ty::Option(Box::new(Ty::Int));
        let pair = Ty::Tuple(Box::new(Ty::Int), Box::new(Ty::Bool));
        let rows: [(Form, &Ty, &[u32], &str); 52] = [
            (Form::Leaf, &Ty::Int, &[], "."),
            (Form::Built, &pair, &[], ".."),
            (Form::Built, &list, &[2], ".."),
            (Form::Built, &option, &[], "."),
            (Form::Built, &Ty::Shape, &[], "."),
            (Form::Built, &Ty::Pt, &[], ".."),
            (Form::If, &Ty::Int, &[], "..."),
            (Form::Match, &Ty::Int, &[], "..."),
            (Form::Match, &Ty::Int, &[1], "..."),
            (Form::Block, &Ty::Int, &[], ".."),
            (Form::Block, &Ty::Int, &[3], ".."),
            (Form::ValueLoop, &Ty::Int, &[], "."),
            (Form::Exit, &Ty::Int, &[], "..."),
            (Form::Call, &Ty::Int, &[], "aa"),
            (Form::Fold, &Ty::Int, &[], "Aaa"),
            (Form::UnwrapOr, &Ty::Int, &[], "Aa"),
            (Form::Project, &Ty::Int, &[], "P"),
            (Form::Project, &Ty::Int, &[0, 0, 1], "PP"),
            (Form::Project, &Ty::Int, &[0, 0, 0, 1], "p"),
            (Form::Arithmetic, &Ty::Int, &[], ".."),
            (Form::Arithmetic, &Ty::Int, &[4], ".."),
            (Form::Arithmetic, &Ty::Int, &[8], "."),
            (Form::Arithmetic, &Ty::Nat, &[], ".."),
            (Form::Arithmetic, &Ty::Nat, &[4], "pp"),
            (Form::Arithmetic, &Ty::Nat, &[4, 1], "p"),
            (Form::Arithmetic, &Ty::Nat, &[8], "p"),
            (Form::Arithmetic, &Ty::Nat, &[10], "."),
            (Form::Negate, &Ty::Int, &[], "."),
            (Form::Sum, &Ty::Int, &[], "A"),
            (Form::ToInt, &Ty::Int, &[], "A"),
            (Form::Field, &Ty::Int, &[], "P"),
            (Form::Field, &Ty::Int, &[1], "PP"),
            (Form::Field, &Ty::Int, &[0, 1], "p"),
            (Form::Len, &Ty::Nat, &[], "A"),
            (Form::Less, &Ty::Bool, &[], ".."),
            (Form::Less, &Ty::Bool, &[0, 0, 1], "."),
            (Form::Less, &Ty::Bool, &[2], ".."),
            (Form::Equal, &Ty::Bool, &[], "Pp"),
            (Form::Equal, &Ty::Bool, &[0, 0, 2], "."),
            (Form::Join, &Ty::Bool, &[], ".."),
            (Form::Not, &Ty::Bool, &[], "."),
            (Form::Any, &Ty::Bool, &[], "Aa"),
            (Form::All, &Ty::Bool, &[], "Aa"),
            (Form::IsSome, &Ty::Bool, &[], "A"),
            (Form::IsEmpty, &Ty::Bool, &[], "A"),
            (Form::Map, &list, &[], "Aa"),
            (Form::Filter, &list, &[], "Aa"),
            (Form::Reorder, &list, &[], "A"),
            (Form::Append, &list, &[], "Aa"),
            (Form::Find, &option, &[], "Aa"),
            (Form::AndThen, &option, &[], "Aa"),
            (Form::Update, &Ty::Pt, &[], "..."),
        ];
        for (form, ty, choices, want) in rows {
            let write = |g: &mut Gen| {
                g.returns = Some(Ty::Int);
                g.funs.push(Fun { name: "f".to_owned(), params: vec![Ty::Int; 2], result: Ty::Int, recursive: false });
                g.expr_of(form, ty, 0)
            };
            assert_eq!(tags(choices, write), want, "{form:?} {ty} {choices:?}");
            let inside = tags(choices, |g| g.argument(write));
            assert_eq!(inside.len(), want.len(), "{form:?} {ty} {choices:?}");
            assert!(!inside.contains('.'), "{form:?} {ty} {choices:?}, in an argument: {inside}");
        }
    }

    #[test]
    fn each_statement_tags_only_what_lambda_may_skip() {
        for (kind, choices, want) in [
            (Statement::Let, &[][..], "."),
            (Statement::LetMut, &[], "."),
            (Statement::LetPattern, &[], "."),
            (Statement::Assign, &[], "."),
            (Statement::If, &[], ".."),
            (Statement::ForRange, &[], ".."),
            (Statement::ForList, &[], ".."),
            (Statement::While, &[], "."),
            (Statement::While, &[0, 1], ".."),
        ] {
            assert_eq!(tags(choices, |g| g.statement_of(kind, 1)), want, "{kind:?} {choices:?}");
        }
        let fault_in_all = |g: &mut Gen| {
            g.returns = Some(Ty::Int);
            g.statement_of(Statement::Exit, 0)
        };
        assert_eq!(tags(&[], fault_in_all), "ee", "the test and the value of a `return`");
    }

    /// The leaves are the loop's head, the test and value of an exit in its body, and a `let` beside that.
    #[test]
    fn an_exit_tags_only_the_statements_it_leaves() {
        let looping = |g: &mut Gen| {
            g.stated(|g| {
                let head = g.leaf(&Ty::Int);
                head + &g
                    .looped(Loop::Plain, |g| g.statement_of(Statement::Exit, 0) + &g.statement_of(Statement::Let, 0))
            })
        };
        assert_eq!(tags(&[], looping), ".e.", "a `break` leaves no more than the loop");
        let returning = |g: &mut Gen| {
            g.returns = Some(Ty::Int);
            looping(g)
        };
        assert_eq!(tags(&[0, 0, 0, 0, 0, 3], returning), "eeee", "a `return` leaves the loop's statement too");
    }

    /// The fault's statement stands in a block that a second block's `let` holds, so λ runs both or neither.
    #[test]
    fn a_fault_is_judged_by_the_outermost_block_lambda_runs_it_for() {
        let mut g = Gen::new(Choices { rest: &[] }, true, Some(FIRST_LEAF));
        let _ = g.argument(|g| {
            g.holding_block(&Ty::Int, |g| {
                g.stated(|g| g.with_t(&Ty::Int, |g| g.leaf(&Ty::Int), &Ty::Int, "t")) + &g.leaf(&Ty::Int)
            })
        });
        assert_eq!(g.tag(), Tag { gap: Some(Gap::Argument), block: Some(0) });
    }

    #[test]
    fn a_barred_call_bars_the_body_of_its_fn() {
        let mut g = Gen::new(Choices { rest: &[] }, true, None);
        let _ = (g.function(), g.function());
        let [f0, f1] = g.funs.clone().try_into().ok().unwrap();
        g.within = Some(f1.name.clone());
        let _ = g.call_of(&f0, 0);
        g.within = None;
        let barred = |g: &Gen| [&f0, &f1].map(|fun| g.is_barred(Some(&fun.name), false));
        let _ = g.call_of(&f1, 0);
        assert_eq!(barred(&g), [false, false]);
        let _ = g.faultless(true, |g| g.call_of(&f1, 0));
        assert_eq!(barred(&g), [true, true], "`f1` calls `f0`");
    }
}
