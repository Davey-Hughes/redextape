//! A foreign reader for the symbolic `.tm` form: a parser, a simulator and a decoder that share no code
//! with the ones in this crate.
//!
//! A symbolic `.tm` file claims that any simulator can run it and read its answer, knowing nothing of
//! this project but the format. The crate's own parser and simulator cannot show that: they hold every
//! assumption the printer holds, so an assumption the documentation leaves out goes unnoticed. A reader
//! built from the documentation alone stops where the documentation does.
//!
//! What it was written from: the text of the module doc that describes the symbolic form. Its author read
//! nothing else about the format, and was not allowed to see the code that prints, parses, runs or explains
//! such a file, the other tests of the form, the grammars, the rest of the documentation, or the history of
//! any of them. Keep to that when changing this file: a rule copied from the implementation makes the test
//! agree with the code, and no longer says whether the documentation is enough. Where the documentation
//! leaves this reader without an answer, mend the documentation first.
//!
//! `emitted` is the one place that uses the crate, to get the text of a file. Everything after it works on
//! that text. The decoder covers `Nat`, `Int`, `Bool` and `List`, and the reader refuses a file whose result
//! has any other type.

// Test target: a fixture that fails to build is the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

mod common;

use std::collections::{HashMap, HashSet};

use redextape_core::language::Language;
use redextape_core::tm::symbolic::{RegTapes, lower_for, print_symbolic};
use redextape_core::tm::{OptConfig, OptLevel, lower_program_with};

fn emitted(src: &str, tapes: RegTapes) -> String {
    let (core, ty) = common::core_and_ty_in(Language::Redextape, src);
    let config = OptConfig::for_level(OptLevel::O0);
    let prog = lower_program_with(&core, config).expect("lowers");
    let lowering = lower_for(&prog, config, tapes).expect("a count in range").expect("fits");
    print_symbolic(&lowering.machine, &ty)
}

/// A program that faults never halts, so a run needs an end of its own.
const STEP_CAP: usize = 1_000_000;

const MAX_TAPES: usize = 64;
const MAX_STATES: usize = 1_000_000;
const MAX_NESTING: usize = 64;

/// The one text an `arithmetic` line may hold. It stands for the rules `operator` implements.
const ARITHMETIC: &str = "nat 64-bit saturating, int 64-bit checked, division by 0 checked";

// ---- What a file says ----

struct Machine {
    tapes: Vec<Tape>,
    result: Type,
    start: usize,
    states: Vec<State>,
}

struct Tape {
    /// What a rule calls it.
    name: String,
    /// The registers it holds, one a cell from cell 0. Empty for a tape that holds none.
    registers: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum Type {
    Nat,
    Int,
    Bool,
    List(Box<Type>),
}

struct State {
    name: String,
    accept: bool,
    rules: Vec<Rule>,
}

#[derive(Default)]
struct Rule {
    tests: Vec<(usize, Test)>,
    guard: Option<Expr>,
    /// `None` writes a blank.
    writes: Vec<(usize, Option<Expr>)>,
    /// How far each head goes: -1 is left, 1 is right.
    moves: Vec<(usize, i64)>,
    next: usize,
}

enum Test {
    Blank,
    Mark,
    Number,
}

enum Expr {
    Tape(usize),
    Number(u64),
    Binary(Operator, Box<Expr>, Box<Expr>),
    /// `n2i` and `i2n` alike. Each keeps the word, and each refuses the words from 2^63 up: those are the
    /// naturals over 2^63-1, and they are the negative signed numbers.
    Convert(Box<Expr>),
}

/// What an operator makes of two words, or `None` where the expression has no value.
type Operator = fn(u64, u64) -> Option<u64>;

fn operator(word: &str) -> Option<Operator> {
    fn signed(a: u64, b: u64, op: fn(i64, i64) -> Option<i64>) -> Option<u64> {
        op(a.cast_signed(), b.cast_signed()).map(i64::cast_unsigned)
    }
    fn truth(holds: bool) -> Option<u64> {
        Some(u64::from(holds))
    }
    let operator: Operator = match word {
        "+" => |a, b| Some(a.saturating_add(b)),
        "-" => |a, b| Some(a.saturating_sub(b)),
        "*" => |a, b| Some(a.saturating_mul(b)),
        "/" => |a, b| a.checked_div(b),
        "%" => |a, b| a.checked_rem(b),
        "<" => |a, b| truth(a < b),
        "<=" => |a, b| truth(a <= b),
        ">" => |a, b| truth(a > b),
        ">=" => |a, b| truth(a >= b),
        "==" => |a, b| truth(a == b),
        "!=" => |a, b| truth(a != b),
        "+i" => |a, b| signed(a, b, i64::checked_add),
        "-i" => |a, b| signed(a, b, i64::checked_sub),
        "*i" => |a, b| signed(a, b, i64::checked_mul),
        "/i" => |a, b| signed(a, b, i64::checked_div),
        "%i" => |a, b| signed(a, b, i64::checked_rem),
        "<i" => |a, b| truth(a.cast_signed() < b.cast_signed()),
        "<=i" => |a, b| truth(a.cast_signed() <= b.cast_signed()),
        ">i" => |a, b| truth(a.cast_signed() > b.cast_signed()),
        ">=i" => |a, b| truth(a.cast_signed() >= b.cast_signed()),
        _ => return None,
    };
    Some(operator)
}

// ---- Reading the text ----

/// The words of a line. `(`, `)` and `,` are each a word wherever they stand. The text not yet read stays
/// whole, because a state's name is not made of words: it is all that is left of the line.
#[derive(Clone)]
struct Words<'a>(&'a str);

impl<'a> Iterator for Words<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let alone = |c: char| matches!(c, '(' | ')' | ',');
        let text = self.0.trim_start();
        let end = if text.starts_with(alone) {
            1
        } else {
            text.find(|c: char| c.is_whitespace() || alone(c)).unwrap_or(text.len())
        };
        let (word, rest) = text.split_at(end);
        self.0 = rest;
        (!word.is_empty()).then_some(word)
    }
}

impl Words<'_> {
    fn peek(&self) -> Option<&str> {
        self.clone().next()
    }

    fn expect(&mut self, want: &str) -> Result<(), String> {
        match self.next() {
            Some(word) if word == want => Ok(()),
            got => Err(format!("expected `{want}`, got {got:?}")),
        }
    }
}

fn parse(text: &str) -> Result<Machine, String> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.split(';').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty())
        .collect();
    let is_state = |line: &str| Words(line).next() == Some("state");
    let body = lines.iter().position(|line| is_state(line)).unwrap_or(lines.len());
    let (result, tapes, start) = parse_header(&lines[..body])?;

    // Every state is named before any rule is read, since a `goto` can lead to a later one.
    let mut blocks: Vec<(State, Vec<&str>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for &line in &lines[body..] {
        if is_state(line) {
            let (name, accept) = parse_state(line)?;
            if places.insert(name, blocks.len()).is_some() {
                return Err(format!("two states are named `{name}`"));
            }
            blocks.push((State { name: name.to_string(), accept, rules: Vec::new() }, Vec::new()));
        } else if let Some((_, rules)) = blocks.last_mut() {
            rules.push(line);
        }
    }
    if blocks.len() > MAX_STATES {
        return Err(format!("{} states, over the limit of {MAX_STATES}", blocks.len()));
    }

    let mut states = Vec::new();
    for (mut state, rules) in blocks {
        if state.accept && !rules.is_empty() {
            return Err(format!("the accept state `{}` has rules", state.name));
        }
        for line in rules {
            state.rules.push(parse_rule(line, &tapes, &places).map_err(|why| format!("{why}, in `{line}`"))?);
        }
        states.push(state);
    }
    let start = *places.get(start).ok_or_else(|| format!("no state is named `{start}`"))?;
    Ok(Machine { tapes, result, start, states })
}

fn parse_header<'a>(lines: &[&'a str]) -> Result<(Type, Vec<Tape>, &'a str), String> {
    const KEYS: [&str; 7] = ["version", "encoding", "reg-tapes", "arithmetic", "result", "tapes", "start"];
    let mut found: HashMap<&str, &'a str> = HashMap::new();
    for &line in lines {
        let mut words = Words(line);
        let key = words.next().unwrap_or_default();
        // An `enum` or `struct` line belongs only in a file whose result reaches a declared type, and this
        // reader decodes no such result.
        if !KEYS.contains(&key) {
            return Err(format!("`{line}` has no place in the header"));
        }
        if found.insert(key, words.0.trim()).is_some() {
            return Err(format!("two `{key}` lines"));
        }
    }
    let line = |key: &str| found.get(key).copied().ok_or_else(|| format!("no `{key}` line"));

    for (key, only) in [("version", "3"), ("encoding", "symbolic"), ("arithmetic", ARITHMETIC)] {
        let value = line(key)?;
        if value != only {
            return Err(format!("`{key} {value}` is not `{key} {only}`"));
        }
    }
    let tapes = parse_tapes(line("tapes")?)?;
    let reg_tapes = tapes.iter().filter(|tape| !tape.registers.is_empty()).count();
    let said = line("reg-tapes")?;
    if number(said) != Some(reg_tapes as u64) {
        return Err(format!("`reg-tapes {said}`, but {reg_tapes} of the tapes hold registers"));
    }
    Ok((parse_type(line("result")?, 0)?, tapes, state_name(line("start")?)?))
}

/// The type `text` spells, inside `around` others.
fn parse_type(text: &str, around: usize) -> Result<Type, String> {
    // Fewer than part the words of a line: these are all the format lets stand inside a type.
    let blank = |c: char| matches!(c, ' ' | '\t' | '\u{c}' | '\r');
    let text = text.trim_matches(blank);
    let element = || {
        let rest = text.strip_prefix("List")?.trim_start_matches(blank);
        rest.strip_prefix('<')?.strip_suffix('>')
    };
    match text {
        "Nat" => Ok(Type::Nat),
        "Int" => Ok(Type::Int),
        "Bool" => Ok(Type::Bool),
        _ => match element() {
            Some(_) if around == MAX_NESTING => Err(format!("types nest more than {MAX_NESTING} deep")),
            Some(element) => Ok(Type::List(Box::new(parse_type(element, around + 1)?))),
            None => Err(format!("`{text}` is no type this reader decodes")),
        },
    }
}

/// `rr`, or `r` or `a` and a number.
fn is_register(word: &str) -> bool {
    let place = word.strip_prefix(['r', 'a']).unwrap_or_default();
    let digits = place.bytes().all(|b| b.is_ascii_digit());
    let zeros = place.len() > 1 && place.starts_with('0');
    word == "rr" || (digits && !zeros && place.parse::<u32>().is_ok())
}

fn parse_tapes(text: &str) -> Result<Vec<Tape>, String> {
    let mut words = Words(text);
    let mut tapes: Vec<Tape> = Vec::new();
    while let Some(name) = words.next() {
        let mut registers = Vec::new();
        match name {
            "shared" => {
                words.expect("(")?;
                loop {
                    match words.next() {
                        Some(")") if !registers.is_empty() => break,
                        Some(word) if is_register(word) => registers.push(word.to_string()),
                        got => return Err(format!("expected a register of `shared`, got {got:?}")),
                    }
                }
            }
            "pairs" | "boxes" | "work" | "stack" | "heap" | "box" => {}
            _ if is_register(name) => registers.push(name.to_string()),
            _ => return Err(format!("`{name}` is no tape")),
        }
        if tapes.iter().any(|tape| tape.name == name) {
            return Err(format!("the tape `{name}` is listed twice"));
        }
        tapes.push(Tape { name: name.to_string(), registers });
    }
    if tapes.len() > MAX_TAPES {
        return Err(format!("{} tapes, over the limit of {MAX_TAPES}", tapes.len()));
    }
    let mut seen = HashSet::new();
    for register in tapes.iter().flat_map(|tape| &tape.registers) {
        if !seen.insert(register.as_str()) {
            return Err(format!("the register `{register}` has two cells"));
        }
    }
    if !seen.contains("rr") {
        return Err("no tape holds `rr`".to_string());
    }
    Ok(tapes)
}

/// The name of a `state` line, and whether the state accepts.
fn parse_state(line: &str) -> Result<(&str, bool), String> {
    let mut words = Words(line);
    words.expect("state")?;
    let (name, after) = words.0.split_once(':').ok_or_else(|| format!("no `:` ends the name in `{line}`"))?;
    let accept = match after.trim() {
        "" => false,
        "accept" => true,
        after => return Err(format!("`{after}` follows the name in `{line}`")),
    };
    Ok((state_name(name.trim())?, accept))
}

fn state_name(text: &str) -> Result<&str, String> {
    let barred = |c: char| c.is_whitespace() || matches!(c, ';' | '*' | ':' | '[' | ']');
    if text.is_empty() || text.contains(barred) { Err(format!("`{text}` is no state's name")) } else { Ok(text) }
}

fn parse_rule(line: &str, tapes: &[Tape], places: &HashMap<&str, usize>) -> Result<Rule, String> {
    let mut words = Words(line);
    let mut rule = Rule::default();
    if words.peek() == Some("if") {
        words.next();
        loop {
            parse_cond(&mut words, tapes, &mut rule)?;
            match words.next() {
                Some("and") => {}
                Some("->") => break,
                got => return Err(format!("expected `and` or `->`, got {got:?}")),
            }
        }
    } else {
        words.expect("->")?;
    }
    loop {
        match words.next() {
            Some("goto") => {
                let name = state_name(words.0.trim())?;
                rule.next = *places.get(name).ok_or_else(|| format!("no state is named `{name}`"))?;
                return Ok(rule);
            }
            Some("move") => {
                let tape = find_tape(words.next(), tapes)?;
                let name = &tapes[tape].name;
                if !matches!(name.as_str(), "shared" | "stack" | "heap" | "box") {
                    return Err(format!("the head of `{name}` never moves"));
                }
                let by = match words.next() {
                    Some("L") => -1,
                    Some("R") => 1,
                    got => return Err(format!("expected `L` or `R`, got {got:?}")),
                };
                if rule.moves.iter().any(|(moved, _)| *moved == tape) {
                    return Err(format!("the rule moves `{name}` twice"));
                }
                rule.moves.push((tape, by));
            }
            word => {
                let tape = find_tape(word, tapes)?;
                words.expect(":=")?;
                let value = if words.peek() == Some("_") {
                    words.next();
                    None
                } else {
                    Some(parse_expr(&mut words, tapes, 0)?.0)
                };
                if rule.writes.iter().any(|(written, _)| *written == tape) {
                    return Err(format!("the rule writes `{}` twice", tapes[tape].name));
                }
                rule.writes.push((tape, value));
            }
        }
        words.expect(",")?;
    }
}

fn parse_cond(words: &mut Words, tapes: &[Tape], rule: &mut Rule) -> Result<(), String> {
    // A test and a guard can both begin `TAPE ==`, so the third word is what tells them apart.
    let mut ahead = words.clone();
    let (tape, relation, what) = (ahead.next(), ahead.next(), ahead.next());
    let test = match (relation, what) {
        (Some("=="), Some("_")) => Test::Blank,
        (Some("=="), Some("#")) => Test::Mark,
        (Some("is"), Some("number")) => Test::Number,
        _ => {
            if rule.guard.replace(parse_expr(words, tapes, 0)?.0).is_some() {
                return Err("the rule has two guards".to_string());
            }
            return Ok(());
        }
    };
    rule.tests.push((find_tape(tape, tapes)?, test));
    *words = ahead;
    Ok(())
}

fn find_tape(word: Option<&str>, tapes: &[Tape]) -> Result<usize, String> {
    let word = word.ok_or("the line ends where a tape belongs")?;
    tapes.iter().position(|tape| tape.name == word).ok_or_else(|| format!("`{word}` names no tape a rule can use"))
}

/// An expression, and how deep operations and conversions nest in it. `parens` is how many parentheses
/// are open around it.
fn parse_expr(words: &mut Words, tapes: &[Tape], parens: usize) -> Result<(Expr, usize), String> {
    let (left, left_depth) = parse_operand(words, tapes, parens)?;
    let Some(operator) = words.peek().and_then(operator) else {
        return Ok((left, left_depth));
    };
    words.next();
    let (right, right_depth) = parse_operand(words, tapes, parens)?;
    let depth = one_deeper(left_depth.max(right_depth))?;
    Ok((Expr::Binary(operator, Box::new(left), Box::new(right)), depth))
}

fn parse_operand(words: &mut Words, tapes: &[Tape], parens: usize) -> Result<(Expr, usize), String> {
    let word = words.next().ok_or("the line ends where an operand belongs")?;
    let converts = matches!(word, "n2i" | "i2n");
    if converts {
        words.expect("(")?;
    }
    if converts || word == "(" {
        if parens == MAX_NESTING {
            return Err(format!("parentheses nest more than {MAX_NESTING} deep"));
        }
        let (inner, depth) = parse_expr(words, tapes, parens + 1)?;
        words.expect(")")?;
        return if converts { Ok((Expr::Convert(Box::new(inner)), one_deeper(depth)?)) } else { Ok((inner, depth)) };
    }
    match number(word) {
        Some(value) => Ok((Expr::Number(value), 0)),
        None => Ok((Expr::Tape(find_tape(Some(word), tapes)?), 0)),
    }
}

fn one_deeper(depth: usize) -> Result<usize, String> {
    if depth == MAX_NESTING {
        return Err(format!("operations and conversions nest more than {MAX_NESTING} deep"));
    }
    Ok(depth + 1)
}

/// The word a number stands for: a natural's own, or a negative number's in two's complement.
fn number(word: &str) -> Option<u64> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if word.starts_with('-') {
        word.parse::<i64>().ok().filter(|value| *value < 0).map(i64::cast_unsigned)
    } else {
        word.parse().ok()
    }
}

// ---- Running ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    Blank,
    Mark,
    Number(u64),
}

/// One tape as a run has it. A cell not in the map is blank, which is what gives the tape no end on
/// either side.
struct Strip {
    cells: HashMap<i64, Cell>,
    head: i64,
}

impl Strip {
    fn at_start(tape: &Tape) -> Strip {
        let cells = match tape.name.as_str() {
            "stack" | "heap" => Vec::new(),
            "box" => vec![Cell::Mark],
            "pairs" | "boxes" | "work" => vec![Cell::Number(0)],
            _ => vec![Cell::Number(0); tape.registers.len()],
        };
        Strip { cells: (0..).zip(cells).collect(), head: 0 }
    }

    fn at(&self, cell: i64) -> Cell {
        self.cells.get(&cell).copied().unwrap_or(Cell::Blank)
    }

    fn read(&self) -> Cell {
        self.at(self.head)
    }

    fn write(&mut self, cell: Cell) {
        self.cells.insert(self.head, cell);
    }
}

/// The word an expression gives, or `None` when any part of it has no value.
fn eval(expr: &Expr, strips: &[Strip]) -> Option<u64> {
    match expr {
        Expr::Tape(tape) => match strips[*tape].read() {
            Cell::Number(word) => Some(word),
            Cell::Blank | Cell::Mark => None,
        },
        Expr::Number(word) => Some(*word),
        Expr::Binary(operator, left, right) => operator(eval(left, strips)?, eval(right, strips)?),
        Expr::Convert(inner) => eval(inner, strips).filter(|word| i64::try_from(*word).is_ok()),
    }
}

/// Take the first rule that fires and give the state it leads to, or `None` when no rule does.
///
/// Every value a rule writes is worked out before any is written: all of a rule's reads see the cells as
/// they stood when the step began. A write with no value passes the rule over with nothing changed.
fn step(machine: &Machine, state: usize, strips: &mut [Strip]) -> Option<usize> {
    'rules: for rule in &machine.states[state].rules {
        let holds = rule.tests.iter().all(|(tape, test)| match test {
            Test::Blank => strips[*tape].read() == Cell::Blank,
            Test::Mark => strips[*tape].read() == Cell::Mark,
            Test::Number => matches!(strips[*tape].read(), Cell::Number(_)),
        });
        let guarded = rule.guard.as_ref().is_none_or(|guard| eval(guard, strips).is_some_and(|value| value != 0));
        if !holds || !guarded {
            continue;
        }
        let mut written = Vec::new();
        for (tape, value) in &rule.writes {
            let cell = match value {
                None => Cell::Blank,
                Some(expr) => match eval(expr, strips) {
                    Some(word) => Cell::Number(word),
                    None => continue 'rules,
                },
            };
            written.push((*tape, cell));
        }
        for (tape, cell) in written {
            strips[tape].write(cell);
        }
        for (tape, by) in &rule.moves {
            strips[*tape].head += by;
        }
        return Some(rule.next);
    }
    None
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Answer(Value),
    /// Halted in a state named `overflow` that does not accept.
    Overflow,
    /// Halted with no number in `rr`'s cell, or a word there that does not fit the result's type.
    NoAnswer,
    StepCap,
}

#[derive(Debug, PartialEq)]
enum Value {
    Nat(u64),
    Int(i64),
    Bool(bool),
    List(Vec<Value>),
}

fn run(machine: &Machine) -> Outcome {
    let mut strips: Vec<Strip> = machine.tapes.iter().map(Strip::at_start).collect();
    let mut state = machine.start;
    for _ in 0..STEP_CAP {
        // An accept state has no rules, so it halts here with the states none of whose rules fires.
        match step(machine, state, &mut strips) {
            Some(next) => state = next,
            None => return answer(machine, &machine.states[state], &strips),
        }
    }
    Outcome::StepCap
}

// ---- Reading the answer ----

fn answer(machine: &Machine, halted: &State, strips: &[Strip]) -> Outcome {
    if halted.name == "overflow" && !halted.accept {
        return Outcome::Overflow;
    }
    // A tape of one register is the case of `shared` where the register's place is 0. The cell is found
    // by its place and not by the head, which can end anywhere on `shared`.
    let rr = machine.tapes.iter().zip(strips).find_map(|(tape, strip)| {
        let place = tape.registers.iter().position(|register| register == "rr")?;
        Some(strip.at(i64::try_from(place).ok()?))
    });
    let heap = machine.tapes.iter().position(|tape| tape.name == "heap").map(|heap| &strips[heap]);
    let value = match rr {
        Some(Cell::Number(word)) => decode(&machine.result, word, heap),
        _ => None,
    };
    value.map_or(Outcome::NoAnswer, Outcome::Answer)
}

/// What `word` is as a `ty`, or `None` when it does not fit.
fn decode(ty: &Type, word: u64, heap: Option<&Strip>) -> Option<Value> {
    match ty {
        Type::Nat => Some(Value::Nat(word)),
        Type::Int => Some(Value::Int(word.cast_signed())),
        Type::Bool => match word {
            0 => Some(Value::Bool(false)),
            1 => Some(Value::Bool(true)),
            _ => None,
        },
        Type::List(element) => {
            let mut elements = Vec::new();
            let mut pair = word;
            while pair != 0 {
                let heap = heap?;
                // A list with an element for every cell of `heap` has come back to a pair it passed, since
                // a pair takes two cells, so it never ends.
                if elements.len() == heap.cells.len() {
                    return None;
                }
                let (head, tail) = read_pair(heap, pair)?;
                elements.push(decode(element, head, Some(heap))?);
                pair = tail;
            }
            Some(Value::List(elements))
        }
    }
}

/// The two numbers of a pair. A pair too far along for an `i64` is past every cell a run can reach, so its
/// cells are blank.
fn read_pair(heap: &Strip, pair: u64) -> Option<(u64, u64)> {
    let head = i64::try_from(pair - 1).ok()?.checked_mul(2)?;
    match (heap.at(head), heap.at(head + 1)) {
        (Cell::Number(head), Cell::Number(tail)) => Some((head, tail)),
        _ => None,
    }
}

/// What the file `text` answers, or why this reader refuses it.
fn read(text: &str) -> Result<Outcome, String> {
    Ok(run(&parse(text)?))
}

// ---- Files this crate prints ----

/// Read the file `src` compiles to with a tape for every register, and the one with two register tapes.
#[track_caller]
fn check(src: &str, expected: &Outcome) {
    let auto = emitted(src, RegTapes::Auto);
    assert_eq!(read(&auto).as_ref(), Ok(expected), "{src}, at Auto:\n{auto}");

    // Two tapes are too few for the registers of any program here, so the second file is another machine
    // and not the first one again.
    let two = emitted(src, RegTapes::Count(2));
    let machine = parse(&two).expect("the reader takes the file");
    let shared = machine.tapes.iter().find(|tape| tape.name == "shared").map_or(0, |tape| tape.registers.len());
    assert!(shared >= 2, "{src} has no register to share a tape, at Count(2):\n{two}");
    assert_eq!(&run(&machine), expected, "{src}, at Count(2):\n{two}");
}

fn ints(values: &[i64]) -> Outcome {
    Outcome::Answer(Value::List(values.iter().copied().map(Value::Int).collect()))
}

fn int(value: i64) -> Outcome {
    Outcome::Answer(Value::Int(value))
}

#[test]
fn adds() {
    check("1 + 2", &int(3));
}

#[test]
fn subtracts_below_zero() {
    check("3 - 5", &int(-2));
}

#[test]
fn compares() {
    check("2 < 3", &Outcome::Answer(Value::Bool(true)));
}

#[test]
fn a_natural_stops_at_the_largest() {
    check("let a: Nat = 18446744073709551615; a + 1", &Outcome::Answer(Value::Nat(u64::MAX)));
}

#[test]
fn maps_a_named_function_over_a_list() {
    check("fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)", &ints(&[4, 2, 3, 6, 5]));
}

#[test]
fn maps_to_negative_elements() {
    check("[1, 2].map(|x| x - 3)", &ints(&[-2, -1]));
}

#[test]
fn recurses() {
    check("fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)", &int(55));
}

#[test]
fn a_signed_overflow_has_no_answer() {
    check("9223372036854775807 + 1", &Outcome::Overflow);
}

#[test]
fn a_division_by_zero_reaches_the_step_cap() {
    check("10 / 0", &Outcome::StepCap);
}

// ---- Files written by hand, for what those programs do not reach ----

/// A file with these tapes and states, whose result is a `Nat` and whose first state is `go`.
fn by_hand(reg_tapes: usize, tapes: &str, states: &str) -> String {
    format!(
        "version 3\nencoding symbolic\nreg-tapes {reg_tapes}\narithmetic {ARITHMETIC}\nresult Nat\n\
         tapes {tapes}\nstart go\n{states}"
    )
}

fn nat(value: u64) -> Result<Outcome, String> {
    Ok(Outcome::Answer(Value::Nat(value)))
}

/// What `expr` gives where `heap`'s head is on a blank and `box`'s on the mark. A rule whose write has no
/// value is passed over, so the second rule is the one that shows it.
fn value_of(expr: &str) -> Option<u64> {
    let states = format!("state go:\n -> rr := {expr}, goto end\n -> rr := _, goto end\nstate end: accept");
    match read(&by_hand(1, "rr heap box", &states)).expect("the reader takes the file") {
        Outcome::Answer(Value::Nat(word)) => Some(word),
        Outcome::NoAnswer => None,
        other => panic!("{expr} ended in {other:?}"),
    }
}

#[test]
fn every_operator_reads_its_words_as_documented() {
    let natural = [
        ("2 + 3", 5),
        ("18446744073709551615 + 1", u64::MAX),
        ("9 - 5", 4),
        ("3 - 5", 0),
        ("6 * 7", 42),
        ("9223372036854775808 * 2", u64::MAX),
        ("7 / 2", 3),
        ("-1 / 2", 9_223_372_036_854_775_807),
        ("7 % 4", 3),
        ("n2i(5)", 5),
        ("i2n(9223372036854775807)", 9_223_372_036_854_775_807),
        ("(1 + 2) * (7 - 3)", 12),
    ];
    for (expr, value) in natural {
        assert_eq!(value_of(expr), Some(value), "{expr}");
    }
    let signed = [
        ("2 +i -3", -1),
        ("3 -i 5", -2),
        ("-3 *i 2", -6),
        ("-7 /i 2", -3),
        ("-7 %i 2", -1),
        ("7 %i -2", 1),
        ("-9223372036854775808 +i 0", i64::MIN),
    ];
    for (expr, value) in signed {
        assert_eq!(value_of(expr).map(u64::cast_signed), Some(value), "{expr}");
    }
    // `-1` is the largest natural, so each pair of readings answers differently.
    let comparisons = [
        ("-1 < 1", 0),
        ("-1 <i 1", 1),
        ("-1 <= 1", 0),
        ("-1 <=i 1", 1),
        ("-1 > 1", 1),
        ("-1 >i 1", 0),
        ("-1 >= 1", 1),
        ("-1 >=i 1", 0),
        ("2 < 2", 0),
        ("2 <= 2", 1),
        ("2 > 2", 0),
        ("2 >= 2", 1),
        ("2 <i 2", 0),
        ("2 <=i 2", 1),
        ("2 >i 2", 0),
        ("2 >=i 2", 1),
        ("-3 == 18446744073709551613", 1),
        ("-3 != 18446744073709551613", 0),
        ("1 == 2", 0),
        ("1 != 2", 1),
    ];
    for (expr, value) in comparisons {
        assert_eq!(value_of(expr), Some(value), "{expr}");
    }
}

#[test]
fn an_expression_has_no_value_where_documented() {
    let none = [
        "heap",
        "box",
        "heap == 0",
        "1 + (box * 0)",
        "1 / 0",
        "1 % 0",
        "1 /i 0",
        "1 %i 0",
        "9223372036854775807 +i 1",
        "-9223372036854775808 -i 1",
        "4611686018427387904 *i 2",
        "-9223372036854775808 /i -1",
        "-9223372036854775808 %i -1",
        "n2i(9223372036854775808)",
        "i2n(-1)",
    ];
    for expr in none {
        assert_eq!(value_of(expr), None, "{expr}");
    }
}

#[test]
fn a_rule_reads_the_cells_as_the_step_found_them() {
    let states = "state go:
          -> rr := 2, r0 := 1, goto swap
        state swap:
          -> rr := r0, r0 := rr, goto show
        state show:
          -> rr := (rr * 10) + r0, goto end
        state end: accept";
    assert_eq!(read(&by_hand(2, "rr r0", states)), nat(12));
}

#[test]
fn a_test_tells_a_blank_the_mark_and_a_number_apart() {
    let states = "state go:
          if rr == _ -> rr := 1, goto end
          if rr == # -> rr := 2, goto end
          if heap == # -> rr := 3, goto end
          if heap is number -> rr := 4, goto end
          if box == _ -> rr := 5, goto end
          if box is number -> rr := 6, goto end
          if rr is number and heap == _ and box == # and rr -> rr := 7, goto end
          if rr == 0 and rr is number and heap == _ and box == # -> rr := 8, goto end
        state end: accept";
    assert_eq!(read(&by_hand(1, "rr heap box", states)), nat(8));
}

#[test]
fn the_answer_is_found_by_its_cell_and_not_by_the_head() {
    // The write lands before the move, and the head ends two cells past `rr`'s.
    let states = "state go:
          -> move shared R, goto write
        state write:
          -> move shared R, shared := 9, goto on
        state on:
          -> move shared R, goto end
        state end: accept";
    assert_eq!(read(&by_hand(1, "shared(r0 rr)", states)), nat(9));
}

#[test]
fn a_tape_goes_on_to_the_left_of_cell_0() {
    let states = "state go:
          -> move box L, goto left
        state left:
          if box == _ -> box := 6, move box R, goto back
        state back:
          if box == # -> move box L, goto show
        state show:
          -> rr := box, goto end
        state end: accept";
    assert_eq!(read(&by_hand(1, "rr box", states)), nat(6));
}

#[test]
fn only_an_overflow_state_that_does_not_accept_has_no_answer() {
    let halts_in = |last: &str| read(&by_hand(1, "rr", &format!("state go:\n -> rr := 5, goto overflow\n{last}")));
    assert_eq!(halts_in("state overflow:"), Ok(Outcome::Overflow));
    assert_eq!(halts_in("state overflow: accept"), nat(5));
}

#[test]
fn a_state_name_can_hold_what_parts_a_word() {
    let states = "state go: ; a comment, goto nowhere
          -> rr := 3, goto f(x,y)->goto
        state f(x,y)->goto:
          -> rr := rr + 1, goto(x)
        state(x): accept";
    assert_eq!(read(&by_hand(1, "rr", states)), nat(4));
}

/// What a file answers whose pair 1 has these two cells and whose `rr` holds `word`.
fn answer_from(result: &str, pair: [&str; 2], word: &str) -> Result<Outcome, String> {
    let [head, tail] = pair;
    let states = format!(
        "state go:\n -> heap := {head}, move heap R, goto on\n\
         state on:\n -> heap := {tail}, rr := {word}, goto end\nstate end: accept"
    );
    read(&by_hand(1, "rr heap", &states).replace("result Nat", &format!("result {result}")))
}

#[test]
fn a_type_can_hold_some_whitespace_around_its_signs_and_nest_64_deep() {
    let five = || Ok(Outcome::Answer(Value::List(vec![Value::Nat(5)])));
    assert_eq!(answer_from("List<Nat>", ["5", "0"], "1"), five());
    for blank in [" ", "\t", "\u{c}", "\r"] {
        let spaced = ["List", "<", "Nat", ">"].join(blank);
        assert_eq!(answer_from(&spaced, ["5", "0"], "1"), five(), "{spaced:?}");
    }
    assert_eq!(
        answer_from("List<List<Nat>>", ["0", "0"], "1"),
        Ok(Outcome::Answer(Value::List(vec![Value::List(Vec::new())])))
    );
    assert_eq!(answer_from(&lists(64), ["5", "0"], "0"), Ok(Outcome::Answer(Value::List(Vec::new()))));
}

#[test]
fn a_word_that_does_not_fit_the_type_is_no_answer() {
    let misfits = [
        ("Bool", ["5", "0"], "2"),
        ("List<Bool>", ["2", "0"], "1"),
        ("List<Nat>", ["_", "0"], "1"),
        ("List<Nat>", ["5", "_"], "1"),
        ("List<Nat>", ["5", "2"], "1"),
        // Twice this pair's place is 2^64, which wraps round to cell 0.
        ("List<Nat>", ["5", "0"], "9223372036854775809"),
        ("List<Nat>", ["5", "0"], "18446744073709551615"),
        ("List<Nat>", ["5", "1"], "1"),
    ];
    for (result, pair, word) in misfits {
        assert_eq!(answer_from(result, pair, word), Ok(Outcome::NoAnswer), "{word} as {result}, pair 1 being {pair:?}");
    }
    let no_heap = by_hand(1, "rr", "state go:\n -> rr := 1, goto end\nstate end: accept");
    assert_eq!(read(&no_heap.replace("result Nat", "result List<Nat>")), Ok(Outcome::NoAnswer));
}

/// A small file that reads as 7. The tests of the parser each change one place in it.
fn seven() -> String {
    by_hand(
        2,
        "rr shared(r0 r1) heap",
        "state go:\n  if rr == 0 -> rr := 7, move heap R, goto end\nstate end: accept\n",
    )
}

/// `seven` with one place changed.
fn changed(from: &str, to: &str) -> String {
    let good = seven();
    assert_eq!(good.matches(from).count(), 1, "{from:?} must stand once in the file it is changed in");
    good.replace(from, to)
}

/// `Nat` in this many `List`s.
fn lists(deep: usize) -> String {
    format!("{}Nat{}", "List<".repeat(deep), ">".repeat(deep))
}

/// 7 in this many parentheses.
fn nested(deep: usize) -> String {
    format!("rr := {}7{}", "(".repeat(deep), ")".repeat(deep))
}

/// 7 in this many additions, each in the next one's parentheses.
fn sums(deep: usize) -> String {
    format!("rr := {}7{} + 0", "(".repeat(deep - 1), " + 0)".repeat(deep - 1))
}

/// 7 in this many additions, each in a conversion: twice as deep as its parentheses are.
fn converted_sums(deep: usize) -> String {
    format!("rr := {}7{}", "n2i(".repeat(deep), " + 0)".repeat(deep))
}

#[test]
fn the_parser_takes_what_the_format_allows() {
    assert_eq!(read(&seven()), nat(7));
    let cases = [
        ("version 3\nencoding symbolic\n", "encoding symbolic\nversion 3\n"),
        ("version 3", "version\u{a0}\t3\u{2028}"),
        ("reg-tapes 2", "reg-tapes 02"),
        ("rr shared(r0 r1) heap", "heap shared ( r1 r0 ) rr"),
        ("(r0 r1)", "(r0 r4294967295)"),
        ("state go:", "\u{3000}state\u{2003}go\u{a0}:"),
        ("state end: accept", "state end : accept"),
        ("state end: accept", "state end:accept"),
        ("goto end\n", "goto end; not [this]: or *that*\n\n"),
        ("rr := 7", "rr := 007"),
        ("rr := 7", "rr := -07 +i 014"),
        ("rr := 7", &nested(64)),
        ("rr := 7", &sums(64)),
        ("rr := 7", &converted_sums(32)),
    ];
    let mut wrong = Vec::new();
    for (from, to) in cases {
        let got = read(&changed(from, to));
        if got != nat(7) {
            wrong.push(format!("{to:?} gave {got:?}"));
        }
    }
    let crlf = read(&seven().replace('\n', "\r\n"));
    if crlf != nat(7) {
        wrong.push(format!("CRLF gave {crlf:?}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_parser_refuses_what_the_format_does_not_allow() {
    let cases = [
        ("version 3\n", "", "no `version` line"),
        ("version 3", "version 2", "is not `version 3`"),
        ("version 3", "version 03", "is not `version 3`"),
        ("encoding symbolic", "encoding unary", "is not `encoding symbolic`"),
        ("int 64-bit checked", "int 64-bit wrapping", "is not `arithmetic"),
        ("nat 64-bit", "nat  64-bit", "is not `arithmetic"),
        ("start go", "start go\nstart go", "two `start` lines"),
        ("start go", "start go\ncolour red", "has no place in the header"),
        ("start go", "start go\nenum Side { Left, Right }", "has no place in the header"),
        ("start go", "start go\n-> goto end", "has no place in the header"),
        ("start go", "start gone", "no state is named `gone`"),
        ("reg-tapes 2", "reg-tapes 3", "2 of the tapes hold registers"),
        ("result Nat", "result List<Nat", "`List<Nat` is no type"),
        ("result Nat", "result Li st<Nat>", "`Li st<Nat>` is no type"),
        ("result Nat", "result List\u{a0}<Nat>", "is no type"),
        ("result Nat", "result List\u{b}<Nat>", "is no type"),
        ("result Nat", &format!("result {}", lists(65)), "types nest more than 64 deep"),
        ("tapes rr", "tapes rr heap", "`heap` is listed twice"),
        ("tapes rr", "tapes r2", "no tape holds `rr`"),
        ("(r0 r1)", "(r0 rr)", "`rr` has two cells"),
        ("(r0 r1)", "(r0 heap)", "expected a register of `shared`"),
        ("(r0 r1)", " r0 r1", "expected `(`"),
        ("(r0 r1)", "()", "expected a register of `shared`"),
        ("(r0 r1)", "(r0 r+1)", "expected a register of `shared`"),
        ("(r0 r1)", "(r0 r01)", "expected a register of `shared`"),
        ("(r0 r1)", "(r0 r4294967296)", "expected a register of `shared`"),
        (" heap\n", " cellar\n", "`cellar` is no tape"),
        ("state end: accept", "state go: accept", "two states are named `go`"),
        ("state end: accept", "state end: accept\n -> goto go", "the accept state `end` has rules"),
        ("state end: accept", "state end: reject", "`reject` follows the name"),
        ("state end: accept", "state end accept", "no `:` ends the name"),
        ("state end: accept", "state : accept", "`` is no state's name"),
        ("goto end", "goto ending", "no state is named `ending`"),
        ("goto end", "goto end now", "`end now` is no state's name"),
        ("goto end", "goto e*d", "`e*d` is no state's name"),
        ("goto end", "goto [end", "`[end` is no state's name"),
        ("goto end", "goto end]", "`end]` is no state's name"),
        ("goto end", "goto end:", "`end:` is no state's name"),
        ("if rr == 0", "rr == 0", "expected `->`"),
        ("rr == 0", "r0 == 0", "`r0` names no tape a rule can use"),
        ("rr == 0", "rr==0", "`rr==0` names no tape a rule can use"),
        ("rr == 0", "rr == 0 and rr < 1", "two guards"),
        ("rr == 0", "rr == 0 or rr == 1", "expected `and` or `->`"),
        ("rr := 7", "rr := 7, rr := 8", "writes `rr` twice"),
        ("rr := 7", "rr = 7", "expected `:=`"),
        ("rr := 7", "rr := (7", "expected `)`"),
        ("rr := 7", "rr := n2i 7", "expected `(`"),
        ("rr := 7", "rr := #", "`#` names no tape"),
        ("rr := 7", "rr := +7", "`+7` names no tape"),
        ("rr := 7", "rr := 1 + 2 * 3", "expected `,`"),
        ("rr := 7", "rr := 18446744073709551616", "`18446744073709551616` names no tape"),
        ("rr := 7", "rr := -9223372036854775809", "`-9223372036854775809` names no tape"),
        ("rr := 7", "rr := -0", "`-0` names no tape"),
        ("move heap R", "move heap R, move heap L", "moves `heap` twice"),
        ("move heap R", "move heap S", "expected `L` or `R`"),
        ("move heap R", "move rr R", "the head of `rr` never moves"),
        ("rr := 7", &nested(65), "parentheses nest more than 64 deep"),
        ("rr := 7", &sums(65), "operations and conversions nest more than 64 deep"),
        ("rr := 7", &converted_sums(33), "operations and conversions nest more than 64 deep"),
    ];
    let mut wrong = Vec::new();
    for (from, to, why) in cases {
        match parse(&changed(from, to)) {
            Err(refused) if refused.contains(why) => {}
            Err(refused) => wrong.push(format!("{to:?} was refused for another reason: {refused}")),
            Ok(_) => wrong.push(format!("{to:?} was taken")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_file_has_at_most_64_tapes_and_a_million_states() {
    let answers = "state go:\n -> rr := 7, goto end\nstate end: accept\n";
    let tapes = |count: usize| {
        let others: String = (1..count).map(|place| format!(" r{place}")).collect();
        read(&by_hand(count, &format!("rr{others}"), answers))
    };
    assert_eq!(tapes(64), nat(7));
    assert_eq!(tapes(65), Err("65 tapes, over the limit of 64".to_string()));

    let states = |count: usize| {
        let others: String = (2..count).map(|place| format!("state s{place}:\n")).collect();
        read(&by_hand(1, "rr", &format!("{answers}{others}")))
    };
    assert_eq!(states(1_000_000), nat(7));
    assert_eq!(states(1_000_001), Err("1000001 states, over the limit of 1000000".to_string()));
}
