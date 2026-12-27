//! The standard library: functions written in a front-end's own language, in `library/*.rxt`,
//! `library/*.rxc` and `library/*.rxml`, that a program reaches without defining them. redextape's files
//! are each a type's methods (`library/list.rxt`, called as `xs.map(f)`; `library/string.rxt` and
//! `library/nat.rxt` likewise) or functions only `desugar` calls (`library/range.rxt`, which `a..b` and
//! `a..=b` lower to). Two types' files may spell a method alike (`List::len`, `String::len`): typeck
//! picks one by the receiver's type, and `desugar` reads its pick. rxC's one file (`library/list.rxc`)
//! holds plain functions a free name calls: `length(xs)`. rxML's three files are each a module
//! (`library/list.rxml`, called as `List.map f xs`; `library/option.rxml` and `library/string.rxml`
//! likewise), built once per currying mode, as its functions' shapes follow the mode. Two modules may
//! spell a function alike (`List.map`, `Option.map`), as source always names the module.
//!
//! A file may also declare a type, as `library/option.rxt` declares `Option` and
//! `library/option.rxml` declares `option`: `types` reads it apart
//! from the functions, and typeck and coverage add it to a program that does not declare that name at
//! its top level, so it behaves as the program's own declaration would.
//!
//! A library function is compiled in only when a program uses it: `desugar` lowers the functions a
//! program names, and what they reach, as one `fn` run wrapped around the program, and a program
//! using none keeps the Core it had before the library existed. Core binds each under a `$` name
//! (`alias` below), and library code calls builtins only through their `$` aliases, so no user name
//! captures library code and a library name never shadows a user's. Library nodes carry no source
//! span, as `defunc`'s minted ones do not.
//!
//! **TYPE BEFORE NAME.** A method is reached only by `recv.m(args)` when no `m` is in scope
//! (`typeck`'s `Expr::Method` arm), so a user `fn len` always wins over `List::len`, and a method is
//! never callable bare: `map([1], |x| x)` stays "unbound variable `map`". A module's function is
//! reached by its module and name, `List.map`, which no binding can spell (`Library::named`). An rxC
//! plain function (`Kind::Functions`) is reached by its bare name, and only when no binding of that name
//! is in scope (`typeck`'s `Expr::Var` arm), so a program's own `length`, or a local `sum`, wins.
//!
//! `Library::build` refuses a file it cannot honour all of that for, and `std_library` answers an
//! empty library rather than panic when the shipped files are refused; the tests pin that they are
//! not.

use crate::ast::{BinOp, Block, Expr, Param, Pattern, PatternKind, Program, Stmt, fn_run_at};
use crate::diagnostic::Severity;
use crate::language::{Currying, Language, Options};
use crate::parser::parse_full;
use crate::prelude::{ALIASED_BUILTINS, BUILTIN_NAMES};
use crate::span::Span;
use crate::ty::{Scheme, Ty};
use crate::typeck::{NodeTypes, TypedSite, fn_schemes};
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

/// The `List` methods: `xs.len()`, `xs.map(f)` and the rest.
const LIST_SRC: &str = include_str!("library/list.rxt");
/// The two functions a range lowers to: `range` for `a..b`, `range_inclusive` for `a..=b`.
const RANGE_SRC: &str = include_str!("library/range.rxt");
/// The `String` methods: `s.len()`, `s.parse_nat()`, `s.parse_int()`, `s.split(c)`, `s.starts_with(t)`,
/// `s.trim_ascii()`.
const STRING_SRC: &str = include_str!("library/string.rxt");
/// The `Nat` methods: `n.to_string()`, `n.to_int()`, `n.min(m)`, `n.max(m)`.
const NAT_SRC: &str = include_str!("library/nat.rxt");
/// The `Int` methods: `n.to_string()`, `n.to_nat()`, `n.try_to_nat()`, `n.abs()`, `n.unsigned_abs()`,
/// `n.min(m)`, `n.max(m)`.
const INT_SRC: &str = include_str!("library/int.rxt");
/// The `List<Int>` methods: `xs.sum()`, `xs.sort()`, `xs.contains(x)`.
const LIST_INT_SRC: &str = include_str!("library/list_int.rxt");
/// The `List<Nat>` methods: `xs.sum()`, `xs.sort()`, `xs.contains(x)`.
const LIST_NAT_SRC: &str = include_str!("library/list_nat.rxt");
/// The `List<Char>` method: `xs.contains(x)`.
const LIST_CHAR_SRC: &str = include_str!("library/list_char.rxt");
/// The `List<String>` methods: `xs.contains(x)`, `parts.join(sep)`, `xs.sort()`.
const LIST_STRING_SRC: &str = include_str!("library/list_string.rxt");
/// `enum Option` and its methods: `o.unwrap_or(d)` and the rest.
const OPTION_SRC: &str = include_str!("library/option.rxt");
/// The `enum` `OPTION_SRC` declares, which `?` takes a value of and gives.
pub(crate) const OPTION: &str = "Option";
/// rxML's `List` module: `List.map f xs` and the rest.
const ML_LIST_SRC: &str = include_str!("library/list.rxml");
/// rxML's `type 'a option` and its `Option` module: `Option.map f o` and the rest.
const ML_OPTION_SRC: &str = include_str!("library/option.rxml");
/// rxML's `String` module: `String.length s` and the rest.
const ML_STRING_SRC: &str = include_str!("library/string.rxml");
/// rxML's library files and their modules, in the order `ml_library` loads them.
const ML_FILES: [(&str, Kind); 3] = [
    (ML_LIST_SRC, Kind::Module("List")),
    (ML_OPTION_SRC, Kind::Module("Option")),
    (ML_STRING_SRC, Kind::Module("String")),
];
/// rxC's list functions: `length(xs)`, `strlen(s)` and the rest.
const C_LIST_SRC: &str = include_str!("library/list.rxc");

/// The texts of the shipped library files, in the order `std_library` loads them.
#[must_use]
pub fn sources() -> [&'static str; 10] {
    [
        LIST_SRC,
        RANGE_SRC,
        STRING_SRC,
        NAT_SRC,
        OPTION_SRC,
        INT_SRC,
        LIST_INT_SRC,
        LIST_NAT_SRC,
        LIST_CHAR_SRC,
        LIST_STRING_SRC,
    ]
}

/// A type the library declares.
#[derive(Debug)]
pub struct Type {
    /// Its declaration as its file spells it, so its spans are offsets into that file, not a program.
    pub stmt: Stmt,
    /// The doc line above the declaration.
    pub doc: String,
    /// The declaration's text, which `File::read` matches to split it from a file's functions.
    pub text: &'static str,
}

impl Type {
    /// The declared name: `Option`.
    #[must_use]
    pub fn name(&self) -> &str {
        match &self.stmt {
            Stmt::SumType { name, .. } | Stmt::RecordType { name, .. } => name,
            _ => "",
        }
    }
}

/// The types the library of `language` declares, each with its doc line: redextape's `Option`, rxML's
/// `option`, and none for rxC. Read apart from `std_library` and `of`, whose builds check function
/// bodies against these, so it must not wait on those initialisers.
#[must_use]
pub fn types(language: Language) -> &'static [Type] {
    static REDEXTAPE: OnceLock<Vec<Type>> = OnceLock::new();
    static ML: OnceLock<Vec<Type>> = OnceLock::new();
    match language {
        Language::Redextape => REDEXTAPE.get_or_init(|| read_types(OPTION_SRC)),
        Language::Ml => ML.get_or_init(|| read_ml_types(ML_OPTION_SRC)),
        Language::C => &[],
    }
}

/// Every `type` statement of the rxML file `src`, with its doc line; none when `src` does not parse.
/// The parse asks no library: the rxML parser seeds `option` itself, and only an all-at-once parse
/// asks the library, for a module's function.
fn read_ml_types(src: &'static str) -> Vec<Type> {
    let (parsed, _) = crate::frontend::ml::parser::parse_library(src, Currying::Curried);
    let Some(program) = parsed else { return Vec::new() };
    let (_, comments, _) = crate::frontend::ml::lexer::lex(src);
    let docs = ml_doc_lines(src, &program, &comments);
    program
        .block
        .stmts
        .into_iter()
        .zip(docs)
        .filter_map(|(stmt, doc)| {
            let Stmt::SumType { span, .. } = &stmt else { return None };
            let text = src.get(span.start..span.end)?;
            Some(Type { stmt, doc: doc.unwrap_or_default(), text })
        })
        .collect()
}

/// Every `enum` statement of `src`, with its doc line; none when `src` does not parse.
fn read_types(src: &'static str) -> Vec<Type> {
    let Some((program, docs)) = parse_with_docs(src) else { return Vec::new() };
    program
        .block
        .stmts
        .into_iter()
        .zip(docs)
        .filter_map(|(stmt, doc)| {
            let Stmt::SumType { span, .. } = &stmt else { return None };
            let text = src.get(span.start..span.end)?;
            Some(Type { stmt, doc: doc.unwrap_or_default(), text })
        })
        .collect()
}

/// The library types a program reaches: each of `types(program.language)` whose name the program does
/// not declare at its top level, where its own declaration wins. A declaration nested deeper is
/// refused and declares nothing, so the library's stands beside it.
pub fn types_for(program: &Program) -> impl Iterator<Item = &'static Type> + '_ {
    types(program.language).iter().filter(|t| !declares_at_top(program, t.name()))
}

/// Whether `program` declares a type named `name` at its top level: an `enum`, a `struct`, a tagged
/// rxC `enum` or an alias, accepted or not.
#[must_use]
pub fn declares_at_top(program: &Program, name: &str) -> bool {
    program.block.stmts.iter().any(|stmt| match stmt {
        Stmt::SumType { name: own, .. }
        | Stmt::RecordType { name: own, .. }
        | Stmt::IntConsts { name: Some((own, _)), .. }
        | Stmt::TypeAlias { name: own, .. } => own == name,
        _ => false,
    })
}

/// The texts of the library files a program in `language` reaches, in the order `of` loads them.
#[must_use]
pub fn sources_of(language: Language) -> Vec<&'static str> {
    match language {
        Language::Redextape => sources().to_vec(),
        Language::Ml => ML_FILES.iter().map(|(src, _)| *src).collect(),
        Language::C => c_sources().to_vec(),
    }
}

/// The texts of rxC's library files, in the order `of(Language::C)` loads them.
#[must_use]
pub fn c_sources() -> [&'static str; 1] {
    [C_LIST_SRC]
}

/// A built-in type a library file gives methods to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    List,
    ListInt,
    ListNat,
    String,
    Nat,
    Int,
    /// The library's own `Option`, or a program's declaration of the same shape, which is the same type.
    Option,
    ListChar,
    ListString,
}

impl Receiver {
    /// The type's name as hover writes it: `List::map`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Receiver::List => "List",
            Receiver::ListInt => "List<Int>",
            Receiver::ListNat => "List<Nat>",
            Receiver::String => "String",
            Receiver::Nat => "Nat",
            Receiver::Int => "Int",
            Receiver::Option => "Option",
            Receiver::ListChar => "List<Char>",
            Receiver::ListString => "List<String>",
        }
    }

    /// The word in a method's Core name: `$list_map`.
    fn prefix(self) -> &'static str {
        match self {
            Receiver::List => "list",
            Receiver::ListInt => "list_int",
            Receiver::ListNat => "list_nat",
            Receiver::String => "string",
            Receiver::Nat => "nat",
            Receiver::Int => "int",
            Receiver::Option => "option",
            Receiver::ListChar => "list_char",
            Receiver::ListString => "list_string",
        }
    }

    /// Whether `ty` is this type, whatever its parts.
    #[must_use]
    pub fn holds(self, ty: &Ty) -> bool {
        match self {
            Receiver::List => matches!(ty, Ty::List(_)),
            Receiver::ListInt => matches!(ty, Ty::List(e) if **e == Ty::Int),
            Receiver::ListNat => matches!(ty, Ty::List(e) if **e == Ty::Nat),
            Receiver::String => matches!(ty, Ty::String),
            Receiver::Nat => matches!(ty, Ty::Nat),
            Receiver::Int => matches!(ty, Ty::Int),
            Receiver::Option => matches!(ty, Ty::Named(name, _) if name == "Option"),
            Receiver::ListChar => matches!(ty, Ty::List(e) if **e == Ty::Char),
            Receiver::ListString => matches!(ty, Ty::List(e) if **e == Ty::String),
        }
    }
}

/// What a library file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Methods of one type, each taking that type first.
    Methods(Receiver),
    /// Functions only `desugar` calls, never reachable from source by name.
    DesugarOnly,
    /// The functions of the module it names, each reached as `Module.name` (`Library::named`), with no
    /// rule on its parameters.
    Module(&'static str),
    /// rxC functions a free name in source calls, with no rule on their parameters.
    Functions,
}

impl Kind {
    /// Whether two functions of these kinds may share a name: methods of two different types, which a
    /// call tells apart by its receiver, or functions of two different modules, which source names with
    /// their module.
    fn may_share_a_name(self, other: Kind) -> bool {
        match (self, other) {
            (Kind::Methods(a), Kind::Methods(b)) => a != b,
            (Kind::Module(a), Kind::Module(b)) => a != b,
            _ => false,
        }
    }

    fn alias(self, name: &str) -> String {
        match self {
            Kind::Methods(receiver) => format!("${}_{name}", receiver.prefix()),
            // Range syntax calls these directly. Other library helpers must not alias
            // compiler-generated names such as `$eq0`.
            Kind::DesugarOnly if matches!(name, "range" | "range_inclusive" | "range_int" | "range_inclusive_int") => {
                format!("${name}")
            }
            Kind::DesugarOnly => format!("$stdlib_{name}"),
            Kind::Module(module) => format!("${}_{name}", module.to_ascii_lowercase()),
            Kind::Functions => format!("$c_{name}"),
        }
    }

    /// The name source writes for the function `name` of this kind, if source may name it at all.
    fn source_name(self, name: &str) -> Option<String> {
        match self {
            Kind::Module(module) => Some(format!("{module}.{name}")),
            Kind::Functions => Some(name.to_string()),
            Kind::Methods(_) | Kind::DesugarOnly => None,
        }
    }
}

/// One refusal per `+`, `+=` or ordering of `String`s in `stmts`, naming the function it is in. `==` is
/// refused elsewhere, so a `String` operand type in `types` is one of these, which `desugar` lowers to a
/// helper call it finds by a span library code does not keep. Discarded code's sites are typed too.
fn string_operator_errors(stmts: &[Stmt], types: &NodeTypes) -> Vec<String> {
    let mut strings: Vec<Span> = types
        .iter()
        .filter(|((_, site), ty)| *site == TypedSite::Operands && **ty == Ty::String)
        .map(|((span, _), _)| *span)
        .collect();
    strings.sort_unstable_by_key(|span| (span.start, span.end));
    strings
        .into_iter()
        .map(|at| {
            let owner = stmts.iter().find_map(|stmt| match stmt {
                Stmt::Fn { name, span, .. } if span.start <= at.start && at.end <= span.end => Some(name.as_str()),
                _ => None,
            });
            format!("`{}` joins or orders `String`s, which library code may not", owner.unwrap_or("a library function"))
        })
        .collect()
}

/// One library file, read and not yet checked.
#[derive(Debug)]
pub struct File {
    pub program: Program,
    /// The doc line above each statement, or `None` where it has none: index `i` for statement `i`.
    pub docs: Vec<Option<String>>,
    pub kind: Kind,
}

impl File {
    /// Parse `src` as a library file of `kind`. Each statement's doc line is the last own-line `//`
    /// comment between it and the statement before it, its `//` and surrounding blanks dropped. A
    /// declaration spelled exactly as one of `types` is that type's, read there: it is left out of
    /// `program`, and its doc line with it. Any other stays, for `Library::build` to refuse.
    ///
    /// # Errors
    ///
    /// The first diagnostic, when `src` does not parse.
    pub fn read(src: &str, kind: Kind) -> Result<File, String> {
        let (parsed, diags) = parse_full(src);
        let Some(parsed) = parsed else {
            return Err(diags.first().map_or_else(|| "the file does not parse".to_string(), |d| d.message.clone()));
        };
        let docs = doc_lines(src, &parsed.program, &parsed.comments);
        let mut program = parsed.program;
        let library_types = types(Language::Redextape);
        let mut kept_docs = Vec::with_capacity(docs.len());
        let mut stmts = Vec::with_capacity(program.block.stmts.len());
        for (stmt, doc) in std::mem::take(&mut program.block.stmts).into_iter().zip(docs) {
            let span = stmt.span();
            let declared = matches!(stmt, Stmt::SumType { .. })
                && src.get(span.start..span.end).is_some_and(|text| library_types.iter().any(|t| t.text == text));
            if !declared {
                stmts.push(stmt);
                kept_docs.push(doc);
            }
        }
        program.block.stmts = stmts;
        Ok(File { program, docs: kept_docs, kind })
    }

    /// Parse `src` as a library file of `kind` written in `language`, read with `options`. A redextape
    /// file is read as `read` reads it, and an rxC file as `read_c` does. An rxML file holds `let rec`s
    /// with no `let main`, each with its doc line in the last own-line `(* … *)` comment between it and
    /// the statement before it, its delimiters and surrounding blanks dropped; it may not name a library
    /// function itself (`List.rev`), which is refused before the parse, as its own parse would otherwise
    /// ask the library being read, nor read a field (`p.x`), the same `.` to the lexer. A `type`
    /// spelled exactly as one of `types(Language::Ml)` is that type's, left out as `read` leaves one out.
    ///
    /// # Errors
    ///
    /// The first diagnostic, when `src` does not parse, and the refusal of a library name.
    pub fn read_in(src: &str, language: Language, options: Options, kind: Kind) -> Result<File, String> {
        match language {
            Language::Redextape => File::read(src, kind),
            Language::Ml => File::read_ml(src, options.currying, kind),
            Language::C => File::read_c(src, kind),
        }
    }

    fn read_ml(src: &str, currying: Currying, kind: Kind) -> Result<File, String> {
        use crate::frontend::ml::lexer::{TokenKind, lex};
        let (tokens, comments, _) = lex(src);
        if let Some(dot) = tokens.iter().position(|t| t.kind == TokenKind::Dot) {
            let name = |i: usize| tokens.get(i).and_then(|t| src.get(t.span.start..t.span.end)).unwrap_or_default();
            let written = format!("{}.{}", name(dot.wrapping_sub(1)), name(dot + 1));
            // After a constructor `.` names a module's function; anywhere else it reads a record's field.
            let after_ctor = dot.checked_sub(1).and_then(|i| tokens.get(i)).is_some_and(|t| t.kind == TokenKind::Ctor);
            let what = if after_ctor { "name a library function" } else { "read a field" };
            return Err(format!("library code may not {what}, as `{written}` does"));
        }
        let (parsed, diags) = crate::frontend::ml::parser::parse_library(src, currying);
        let Some(mut program) = parsed else {
            return Err(diags.first().map_or_else(|| "the file does not parse".to_string(), |d| d.message.clone()));
        };
        let docs = ml_doc_lines(src, &program, &comments);
        let library_types = types(Language::Ml);
        let mut kept_docs = Vec::with_capacity(docs.len());
        let mut stmts = Vec::with_capacity(program.block.stmts.len());
        for (stmt, doc) in std::mem::take(&mut program.block.stmts).into_iter().zip(docs) {
            let span = stmt.span();
            let declared = matches!(stmt, Stmt::SumType { .. })
                && src.get(span.start..span.end).is_some_and(|text| library_types.iter().any(|t| t.text == text));
            if !declared {
                stmts.push(stmt);
                kept_docs.push(doc);
            }
        }
        program.block.stmts = stmts;
        Ok(File { program, docs: kept_docs, kind })
    }

    /// An rxC library file: read by its library entry (no `main`, and `T` a type), its doc lines as
    /// `read` takes them.
    fn read_c(src: &str, kind: Kind) -> Result<File, String> {
        let (program, diags, comments) = crate::frontend::c::parse_library(src);
        let Some(program) = program else {
            return Err(diags.first().map_or_else(|| "the file does not parse".to_string(), |d| d.message.clone()));
        };
        let own_line = |at: usize| {
            src.get(..at).is_some_and(|before| before.rsplit('\n').next().is_some_and(|line| line.trim().is_empty()))
        };
        let mut docs = Vec::with_capacity(program.block.stmts.len());
        let mut after = 0;
        for stmt in &program.block.stmts {
            let span = stmt.span();
            let doc = comments
                .iter()
                .rfind(|c| own_line(c.start) && c.start >= after && c.end <= span.start)
                .and_then(|c| src.get(c.start..c.end))
                .filter(|text| text.starts_with("//"))
                .map(|text| text.trim_start_matches('/').trim().to_string());
            docs.push(doc);
            after = span.end;
        }
        Ok(File { program, docs, kind })
    }
}

/// The doc line above each of an rxML `program`'s statements, as `File::read_in` describes it, from
/// the spans of `src`'s comments.
fn ml_doc_lines(src: &str, program: &Program, comments: &[Span]) -> Vec<Option<String>> {
    let own_line = |at: Span| {
        src.get(..at.start).and_then(|before| before.rsplit('\n').next()).is_some_and(|prefix| prefix.trim().is_empty())
    };
    let mut docs = Vec::with_capacity(program.block.stmts.len());
    let mut after = 0;
    for stmt in &program.block.stmts {
        let span = stmt.span();
        let doc = comments
            .iter()
            .rfind(|c| own_line(**c) && c.start >= after && c.end <= span.start)
            .and_then(|c| src.get(c.start..c.end))
            .map(|text| text.trim_start_matches("(*").trim_end_matches("*)").trim().to_string());
        docs.push(doc);
        after = span.end;
    }
    docs
}

/// `src` parsed, with each statement's doc line as `File::read` describes it; `None` when it does not
/// parse.
fn parse_with_docs(src: &str) -> Option<(Program, Vec<Option<String>>)> {
    let parsed = parse_full(src).0?;
    let docs = doc_lines(src, &parsed.program, &parsed.comments);
    Some((parsed.program, docs))
}

/// The doc line above each of `program`'s statements, as `File::read` describes it.
fn doc_lines(src: &str, program: &Program, comments: &[crate::token::Comment]) -> Vec<Option<String>> {
    let mut docs = Vec::with_capacity(program.block.stmts.len());
    let mut after = 0;
    for stmt in &program.block.stmts {
        let span = stmt.span();
        let doc = comments
            .iter()
            .rfind(|c| c.own_line && c.span.start >= after && c.span.end <= span.start)
            .and_then(|c| src.get(c.span.start..c.span.end))
            .map(|text| text.trim_start_matches('/').trim().to_string());
        docs.push(doc);
        after = span.end;
    }
    docs
}

/// One checked library function.
#[derive(Debug)]
pub struct Function {
    /// The name the file gives it: `map`.
    pub name: String,
    /// The name Core binds it under: `$list_map`, `$range`.
    pub alias: String,
    pub kind: Kind,
    /// Its `Stmt::Fn`, as the file spells it: bare names throughout, which `desugar` renames.
    pub stmt: Stmt,
    /// Its scheme against the builtins alone, variables numbered from 0 by first appearance.
    pub scheme: Scheme,
    pub doc: String,
    /// The library functions its live body refers to, as indices into `Library::functions`, itself left out.
    pub deps: Vec<usize>,
    /// Which file it is in, counted in `Library::build`'s order. Its bare names mean that file's
    /// functions, as a library body may call no other file's.
    pub file: usize,
}

impl Function {
    /// The type whose method it is, or `None` for a function only `desugar` calls.
    #[must_use]
    pub fn receiver(&self) -> Option<Receiver> {
        match self.kind {
            Kind::Methods(receiver) => Some(receiver),
            Kind::DesugarOnly | Kind::Module(_) | Kind::Functions => None,
        }
    }
}

/// A checked set of library files.
#[derive(Debug, Default)]
pub struct Library {
    functions: Vec<Function>,
    /// Each name with every function spelled so, in library order: more than one only for methods of
    /// different types.
    by_name: HashMap<String, Vec<usize>>,
    by_alias: HashMap<String, usize>,
    /// Each function source names, by the name it writes: `List.map`.
    by_source: HashMap<String, usize>,
    /// Each library file's resolved type table, indexed by `Function::file`, for lowering its literals and signed ops.
    file_types: Vec<NodeTypes>,
}

impl Library {
    /// Check `files` and keep each function, its scheme, doc line and dependencies.
    ///
    /// # Errors
    ///
    /// The reasons the build can fail. A file is refused for a
    /// non-`fn` statement or a tail; a function for a duplicate source name (but for methods of two
    /// different types) or Core name, a builtin name, a missing doc line, a parameter or local named
    /// like a builtin or library function, a free name other than a same-file function or one of
    /// `prelude::ALIASED_BUILTINS`' bare names, an `==` or `!=` (which `desugar` lowers by type, and
    /// library code has no single one), a `+`, `+=` or ordering of `String`s (which `desugar` finds by
    /// a span library code does not keep), even in code lowering discards, a range (which would call
    /// back into the library), a path into a type `types` does not declare, a type error, in a file of
    /// methods a first parameter not of the file's type, and a type of `types` its body names or a
    /// function it reaches mentions that its own type does not (`typeck` refuses a method by its type
    /// when a program declares that name differently).
    pub fn build(files: Vec<File>) -> Result<Library, Vec<String>> {
        let mut errors = Vec::new();
        let mut seen: HashMap<String, Vec<Kind>> = HashMap::new();
        // Per function, in library order: its file and the file's kind, its statement, scheme, doc and
        // dependencies.
        let mut kept: Vec<(usize, Kind, Stmt, Scheme, String, Vec<usize>)> = Vec::new();
        // Beside each of `kept`: the library types its body names by a path.
        let mut named: Vec<BTreeSet<String>> = Vec::new();
        let mut file_types: Vec<NodeTypes> = Vec::with_capacity(files.len());
        let every_fn = fn_names(&files);
        for (file_index, file) in files.into_iter().enumerate() {
            file_types.push(NodeTypes::new());
            let File { program, docs, kind } = file;
            let before = errors.len();
            if program.block.tail.is_some() {
                errors.push("a library file holds only `fn`s, and this one ends in an expression".to_string());
            }
            let same_file: BTreeSet<&str> = program
                .block
                .stmts
                .iter()
                .filter_map(|s| match s {
                    Stmt::Fn { name, .. } => Some(name.as_str()),
                    _ => None,
                })
                .collect();
            let mut file_fns = Vec::new();
            for (i, stmt) in program.block.stmts.iter().enumerate() {
                let Stmt::Fn { name, params, body, .. } = stmt else {
                    errors.push("a library file holds only `fn`s, and this one has another statement".to_string());
                    continue;
                };
                if BUILTIN_NAMES.contains(&name.as_str()) {
                    errors.push(format!("`{name}` is named like a builtin"));
                }
                let kinds = seen.entry(name.clone()).or_default();
                if kinds.iter().any(|&other| !kind.may_share_a_name(other)) {
                    errors.push(format!("`{name}` is defined twice in the library"));
                }
                kinds.push(kind);
                let doc = docs.get(i).cloned().flatten().filter(|d| !d.is_empty());
                let Some(doc) = doc else {
                    errors.push(format!("`{name}` has no doc line"));
                    continue;
                };
                let (refusals, paths) = check_body(program.language, &same_file, &every_fn, name, params, body);
                errors.extend(refusals);
                file_fns.push((stmt, doc, paths));
            }
            if errors.len() > before {
                continue;
            }
            // Safe inside `std_library`'s initialiser only because `check_body` has already refused
            // every free name, so typeck's `Expr::Method` arm never asks the library being built; the
            // types `fn_schemes` declares come from `types`, which has a lock of its own.
            let (schemes, diags, types) = fn_schemes(&program);
            let type_errors: Vec<String> = diags
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| format!("type error: {}", d.message))
                .collect();
            if !type_errors.is_empty() {
                errors.extend(type_errors);
                continue;
            }
            errors.extend(string_operator_errors(&program.block.stmts, &types));
            if errors.len() > before {
                continue;
            }
            if let Some(slot) = file_types.get_mut(file_index) {
                *slot = types;
            }
            // Validation checks even discarded syntax; inclusion follows the edges used in lowering.
            let deps = crate::desugar::fn_run_dependencies(&program.block.stmts, &crate::pattern::Sums::of(&program));
            let file_offset = kept.len();
            for (((stmt, doc, paths), (name, scheme)), deps) in file_fns.into_iter().zip(schemes).zip(deps) {
                let scheme = canonical(&scheme);
                if let Kind::Methods(receiver) = kind {
                    let first = match &scheme.ty {
                        Ty::Fun(params, _) => params.first(),
                        _ => None,
                    };
                    if !first.is_some_and(|ty| receiver.holds(ty)) {
                        errors.push(format!(
                            "`{name}` is a `{}` method, so its first parameter must be a `{}`",
                            receiver.name(),
                            receiver.name()
                        ));
                        continue;
                    }
                }
                kept.push((
                    file_index,
                    kind,
                    stmt.clone(),
                    scheme,
                    doc,
                    deps.into_iter().map(|i| file_offset + i).collect(),
                ));
                named.push(paths);
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let library = Library::assemble(kept, file_types)?;
        let hidden = library.hidden_types(&named);
        if hidden.is_empty() { Ok(library) } else { Err(hidden) }
    }

    /// One refusal for each library type a function uses, by a path in its body (`named`, beside
    /// `functions`) or through a function it reaches, that its own type does not mention.
    fn hidden_types(&self, named: &[BTreeSet<String>]) -> Vec<String> {
        let mut errors = Vec::new();
        for (f, paths) in self.functions.iter().zip(named) {
            let shown = type_names(&f.scheme.ty);
            let mut used = paths.clone();
            for g in self.reach(&f.deps).iter().filter_map(|&i| self.functions.get(i)) {
                used.extend(type_names(&g.scheme.ty));
            }
            for ty in used.difference(&shown) {
                errors.push(format!("`{}` uses the library's `{ty}`, so its type must show it", f.name));
            }
        }
        errors
    }

    /// The library of `kept`'s functions, checked, under their Core names.
    fn assemble(
        kept: Vec<(usize, Kind, Stmt, Scheme, String, Vec<usize>)>,
        file_types: Vec<NodeTypes>,
    ) -> Result<Library, Vec<String>> {
        let mut library = Library { file_types, ..Library::default() };
        for (file, kind, stmt, scheme, doc, deps) in kept {
            let Stmt::Fn { name, .. } = &stmt else { continue };
            let alias = kind.alias(name);
            if library.by_alias.contains_key(&alias) {
                return Err(vec![format!("more than one library function has the Core name `{alias}`")]);
            }
            let index = library.functions.len();
            library.by_name.entry(name.clone()).or_default().push(index);
            library.by_alias.insert(alias.clone(), index);
            if let Some(written) = kind.source_name(name) {
                library.by_source.insert(written, index);
            }
            library.functions.push(Function { name: name.clone(), alias, kind, stmt, scheme, doc, deps, file });
        }
        Ok(library)
    }

    /// Every function, in file order and then source order.
    #[must_use]
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The methods a `recv.name(args)` may reach when no `name` is in scope, in library order: one, or
    /// one for each type that has a method `name`, of which the receiver's type picks.
    pub fn methods<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a Function> + 'a {
        let indices: &[usize] = self.by_name.get(name).map_or(&[], Vec::as_slice);
        indices.iter().filter_map(|&i| self.functions.get(i)).filter(|f| matches!(f.kind, Kind::Methods(_)))
    }

    /// The method `recv.name(args)` reaches for a receiver of type `receiver`.
    #[must_use]
    pub fn method_of(&self, receiver: Receiver, name: &str) -> Option<&Function> {
        self.methods(name).find(|f| f.receiver() == Some(receiver))
    }

    /// The function a free name in source means: `List.map` for rxML's `List` module, `length` for one
    /// of rxC's plain functions. A method is reached only as a method, so for redextape's library this
    /// answers nothing, and a bare `map` stays unbound.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Function> {
        self.by_source.get(name).and_then(|&i| self.functions.get(i))
    }

    /// Why `name`, a module's function as source writes it (`List.mem`) that `named` does not answer,
    /// is unbound, in a program written in `language`: its module's functions, read from the library,
    /// or the modules there are. `None` for a name with no `.`.
    #[must_use]
    pub fn unbound_member(&self, language: Language, name: &str) -> Option<String> {
        let (module, _) = name.split_once('.')?;
        let label = language.label();
        let modules: BTreeSet<&str> = self
            .functions
            .iter()
            .filter_map(|f| match f.kind {
                Kind::Module(m) => Some(m),
                Kind::Methods(_) | Kind::DesugarOnly | Kind::Functions => None,
            })
            .collect();
        if modules.contains(module) {
            let members: BTreeSet<&str> = self
                .functions
                .iter()
                .filter(|f| matches!(f.kind, Kind::Module(m) if m == module))
                .map(|f| f.name.as_str())
                .collect();
            let members = members.into_iter().collect::<Vec<_>>().join(", ");
            return Some(format!("unbound variable `{name}`: {label}'s `{module}` has {members}"));
        }
        let listed = modules.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", ");
        let has = match modules.len() {
            0 => "no library modules".to_string(),
            1 => format!("one library module, {listed}"),
            n => format!("{n} library modules, {listed}"),
        };
        Some(format!("unbound module `{module}`: {label} has {has}"))
    }

    /// The index of the function Core binds as `alias`.
    #[must_use]
    pub fn index_of_alias(&self, alias: &str) -> Option<usize> {
        self.by_alias.get(alias).copied()
    }

    /// The index of the first function, in library order, the library files name `name`.
    #[must_use]
    pub fn index_of_name(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).and_then(|indices| indices.first().copied())
    }

    /// `roots` and every function they reach through `deps`, in library order.
    #[must_use]
    pub fn reach(&self, roots: &[usize]) -> Vec<usize> {
        let mut found: BTreeSet<usize> = BTreeSet::new();
        let mut work: Vec<usize> = roots.to_vec();
        while let Some(i) = work.pop() {
            if let Some(f) = self.functions.get(i)
                && found.insert(i)
            {
                work.extend(f.deps.iter().copied());
            }
        }
        found.into_iter().collect()
    }

    /// Every name the code of file `file` may call bare, beside its Core name: each of that file's
    /// functions', and each aliased builtin's. `desugar` renames that file's included code by it. Per
    /// file, as two files may spell a function alike (`len`).
    #[must_use]
    pub fn renames_in(&self, file: usize) -> HashMap<&str, &str> {
        let mut out: HashMap<&str, &str> = ALIASED_BUILTINS.iter().copied().collect();
        for f in self.functions.iter().filter(|f| f.file == file) {
            out.insert(f.name.as_str(), f.alias.as_str());
        }
        out
    }

    /// The resolved type table produced when checking library file `file`.
    #[must_use]
    pub(crate) fn types_in(&self, file: usize) -> Option<&NodeTypes> {
        self.file_types.get(file)
    }
}

/// The shipped redextape library, loaded once. Empty when a shipped file is refused, since no library path
/// may panic; `std_library_builds_clean` pins that none is.
pub fn std_library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let files = [
            (LIST_SRC, Kind::Methods(Receiver::List)),
            (RANGE_SRC, Kind::DesugarOnly),
            (STRING_SRC, Kind::Methods(Receiver::String)),
            (NAT_SRC, Kind::Methods(Receiver::Nat)),
            (OPTION_SRC, Kind::Methods(Receiver::Option)),
            (INT_SRC, Kind::Methods(Receiver::Int)),
            (LIST_INT_SRC, Kind::Methods(Receiver::ListInt)),
            (LIST_NAT_SRC, Kind::Methods(Receiver::ListNat)),
            (LIST_CHAR_SRC, Kind::Methods(Receiver::ListChar)),
            (LIST_STRING_SRC, Kind::Methods(Receiver::ListString)),
        ]
        .into_iter()
        .map(|(src, kind)| File::read(src, kind))
        .collect::<Result<Vec<_>, _>>();
        files.ok().and_then(|files| Library::build(files).ok()).unwrap_or_default()
    })
}

/// The shipped rxC library, loaded once. Empty when a shipped file is refused, as `std_library` is;
/// `c_library_builds_clean` pins that none is.
pub fn c_library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        File::read_in(C_LIST_SRC, Language::C, Options::default(), Kind::Functions)
            .ok()
            .and_then(|file| Library::build(vec![file]).ok())
            .unwrap_or_default()
    })
}

/// rxML's library built in `currying`'s mode, as `std_library` builds redextape's: empty when a file
/// is refused, which `ml_library_builds_clean_in_both_modes` pins none is.
fn ml_library(currying: Currying) -> Library {
    let files = ML_FILES
        .into_iter()
        .map(|(src, kind)| File::read_in(src, Language::Ml, Options { currying }, kind))
        .collect::<Result<Vec<_>, _>>();
    files.ok().and_then(|files| Library::build(files).ok()).unwrap_or_default()
}

/// The library a program in `language` reaches; `curried` is its `Program.curried`. Each front-end
/// ships its own. rxML's follows the program's currying mode, so `List.map` takes its arguments as the
/// program's own functions do: one per call curried, all at once otherwise. A program naming a library
/// function has `curried` set exactly when it was parsed curried; for any other program the pick is
/// never read. rxC's is its plain functions (`c_library`).
#[must_use]
pub fn of(language: Language, curried: bool) -> &'static Library {
    static ML_CURRIED: OnceLock<Library> = OnceLock::new();
    static ML_ALL_AT_ONCE: OnceLock<Library> = OnceLock::new();
    match language {
        Language::Redextape => std_library(),
        Language::Ml if curried => ML_CURRIED.get_or_init(|| ml_library(Currying::Curried)),
        Language::Ml => ML_ALL_AT_ONCE.get_or_init(|| ml_library(Currying::AllAtOnce)),
        Language::C => c_library(),
    }
}

/// `scheme` with its quantified variables renumbered `0, 1, …` in the order they first appear as
/// `ty::show` writes it, left to right, so a pinned scheme does not depend on how many variables
/// inference happened to mint first.
fn canonical(scheme: &Scheme) -> Scheme {
    let mut order: Vec<u32> = Vec::new();
    let mut work: Vec<&Ty> = vec![&scheme.ty];
    while let Some(ty) = work.pop() {
        match ty {
            Ty::Var(v) => {
                if !order.contains(v) {
                    order.push(*v);
                }
            }
            Ty::List(e) => work.push(e),
            // Pushed last part first, so the first parameter is visited first and the result last.
            Ty::Fun(ps, r) => {
                work.push(r);
                work.extend(ps.iter().rev());
            }
            Ty::Tuple(ps) | Ty::Named(_, ps) => work.extend(ps.iter().rev()),
            Ty::WithDefs(_, root) => work.push(root),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
        }
    }
    let renumber: HashMap<u32, u32> =
        order.iter().filter(|v| scheme.vars.contains(v)).zip(0u32..).map(|(&v, n)| (v, n)).collect();
    let mut ty = scheme.ty.clone();
    let mut work: Vec<&mut Ty> = vec![&mut ty];
    while let Some(ty) = work.pop() {
        match ty {
            Ty::Var(v) => {
                if let Some(&n) = renumber.get(v) {
                    *v = n;
                }
            }
            Ty::List(e) => work.push(e),
            Ty::Fun(ps, r) => {
                work.push(r);
                work.extend(ps.iter_mut());
            }
            Ty::Tuple(ps) | Ty::Named(_, ps) => work.extend(ps.iter_mut()),
            Ty::WithDefs(_, root) => work.push(root),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
        }
    }
    let mut vars: Vec<u32> = renumber.values().copied().collect();
    vars.sort_unstable();
    Scheme { vars, ty }
}

/// The name of every declared type `ty` mentions.
fn type_names(ty: &Ty) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut work = vec![ty];
    while let Some(ty) = work.pop() {
        match ty {
            Ty::Named(name, args) => {
                out.insert(name.clone());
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
    out
}

/// No enclosing local: the root of every scope chain.
const NO_SCOPE: usize = usize::MAX;

/// What is left to check in a body, with the scope it is checked in: an index into `Body::chain`.
enum Work<'a> {
    E(&'a Expr, usize),
    B(&'a Block, usize),
}

/// The scope state of `check_body`: every local bound so far, each beside the scope it extends.
struct Body<'a> {
    /// The language of the file, whose library types a path may name.
    language: Language,
    same_file: &'a BTreeSet<&'a str>,
    every_fn: &'a BTreeSet<String>,
    /// `(name, parent)`: a scope is an index into this, read back through the parents.
    chain: Vec<(&'a str, usize)>,
    refusals: Vec<String>,
    /// The function being checked, which each refusal names.
    owner: &'a str,
    /// Each library type a path in the body names.
    paths: BTreeSet<String>,
}

impl<'a> Body<'a> {
    /// Bind the local `name` in `scope`, refusing one named like a builtin or any library function:
    /// `desugar` renames those names wherever they stand in included code, so a local of one would be
    /// renamed with them.
    fn bind(&mut self, scope: usize, name: &'a str) -> usize {
        if BUILTIN_NAMES.contains(&name) || self.every_fn.contains(name) {
            self.refusals.push(format!(
                "`{}` has a parameter or local named `{name}`, like a builtin or library function",
                self.owner
            ));
        }
        self.chain.push((name, scope));
        self.chain.len() - 1
    }

    fn bind_params(&mut self, scope: usize, params: &'a [Param]) -> usize {
        params.iter().fold(scope, |s, p| {
            let s = self.bind(s, p.name.as_str());
            match &p.pattern {
                Some(pattern) => self.bind_pattern(s, pattern),
                None => s,
            }
        })
    }

    fn bind_pattern(&mut self, scope: usize, pattern: &'a Pattern) -> usize {
        let mut work = vec![pattern];
        while let Some(p) = work.pop() {
            match &p.kind {
                PatternKind::Variant { ty, fields, .. } => {
                    self.path(ty);
                    work.extend(fields.iter().flatten());
                }
                PatternKind::Tuple(parts) | PatternKind::Or(parts) => work.extend(parts),
                // Library code declares no struct, so it has none to take apart.
                PatternKind::Record { fields, .. } => {
                    self.refuse("a struct pattern");
                    work.extend(fields.iter().map(|f| &f.pattern));
                }
                PatternKind::List { items, .. } => work.extend(items),
                PatternKind::As { pattern, .. } => work.push(pattern),
                PatternKind::Wildcard
                | PatternKind::Binding(_)
                | PatternKind::Nat(_)
                | PatternKind::Int(_)
                | PatternKind::Bool(_)
                | PatternKind::Char(_)
                | PatternKind::Str(_)
                | PatternKind::Range { .. }
                | PatternKind::IntConst { .. } => {}
            }
        }
        pattern.bindings().into_iter().fold(scope, |scope, (name, _)| self.bind(scope, name))
    }

    /// Check a reference to `name` in `scope`: a same-file function, an aliased
    /// builtin, or a local. Anything else is a free name library code may not have.
    fn refer(&mut self, scope: usize, name: &str) {
        if self.same_file.contains(name) || ALIASED_BUILTINS.iter().any(|(bare, _)| *bare == name) {
            return;
        }
        let mut at = scope;
        while let Some((bound, parent)) = self.chain.get(at) {
            if *bound == name {
                return;
            }
            at = *parent;
        }
        self.refusals.push(format!(
            "`{}` refers to `{name}`, which is neither a local, a same-file function nor an aliased builtin",
            self.owner
        ));
    }

    /// A path into the type `ty`, which must be one the library declares: a program's own types are
    /// not in scope here, and `desugar` finds a variant's tag in the program's table.
    fn path(&mut self, ty: &str) {
        if types(self.language).iter().any(|t| t.name() == ty) {
            self.paths.insert(ty.to_string());
        } else {
            self.refuse("a path to an enum variant of a type the library does not declare");
        }
    }

    fn refuse(&mut self, what: &str) {
        self.refusals.push(format!("`{}` has {what}, which library code may not", self.owner));
    }

    fn expr(&mut self, expr: &'a Expr, scope: usize, work: &mut Vec<Work<'a>>) {
        match expr {
            Expr::Nat { .. }
            | Expr::Bool { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Fail { .. }
            | Expr::Continue { .. } => {}
            Expr::Error { .. } => self.refuse("an unparsed expression"),
            Expr::Qualified { ty, .. } => self.path(ty),
            Expr::IntConst { .. } => self.refuse("an enumerator"),
            Expr::Var { name, .. } => self.refer(scope, name),
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                work.extend(items.iter().map(|e| Work::E(e, scope)));
            }
            Expr::Project { recv, .. }
            | Expr::Field { recv, .. }
            | Expr::Not { operand: recv, .. }
            | Expr::Neg { operand: recv, .. }
            | Expr::Cast { operand: recv, .. }
            | Expr::Annotated { operand: recv, .. } => {
                work.push(Work::E(recv, scope));
            }
            Expr::RecordLit { .. } => self.refuse("a struct literal"),
            Expr::Binary { op, lhs, rhs, .. } => {
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    self.refuse("an `==` or `!=`");
                }
                work.push(Work::E(lhs, scope));
                work.push(Work::E(rhs, scope));
            }
            Expr::Cons { head, tail, .. } => {
                work.push(Work::E(head, scope));
                work.push(Work::E(tail, scope));
            }
            Expr::If { cond, then_blk, else_blk, .. } => {
                work.push(Work::E(cond, scope));
                work.push(Work::B(then_blk, scope));
                work.extend(else_blk.iter().map(|block| Work::B(block, scope)));
            }
            Expr::Block { block, .. } => work.push(Work::B(block, scope)),
            Expr::Lambda { params, body, .. } => {
                let inner = self.bind_params(scope, params);
                work.push(Work::E(body, inner));
            }
            Expr::Call { callee, args, .. } => {
                work.push(Work::E(callee, scope));
                work.extend(args.iter().map(|e| Work::E(e, scope)));
            }
            Expr::Method { recv, name, args, .. } => {
                self.refer(scope, name);
                work.push(Work::E(recv, scope));
                work.extend(args.iter().map(|e| Work::E(e, scope)));
            }
            Expr::Range { .. } => self.refuse("a range"),
            Expr::Return { value, .. } | Expr::Break { value, .. } => {
                work.extend(value.as_deref().map(|v| Work::E(v, scope)));
            }
            Expr::Loop { body, .. } => work.push(Work::B(body, scope)),
            Expr::Match { scrutinee, arms, .. } => {
                work.push(Work::E(scrutinee, scope));
                for arm in arms {
                    let inner = self.bind_pattern(scope, &arm.pattern);
                    work.extend(arm.guard.as_ref().map(|guard| Work::E(guard, inner)));
                    work.push(Work::E(&arm.body, inner));
                }
            }
        }
    }
}

/// Every function name in `files`: `desugar` renames each wherever it stands in included code,
/// whichever file it is in, so no library local may share one.
fn fn_names(files: &[File]) -> BTreeSet<String> {
    files
        .iter()
        .flat_map(|f| &f.program.block.stmts)
        .filter_map(|s| match s {
            Stmt::Fn { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Check every part of a library function's body, even syntax that lowering discards: its refusals,
/// and each library type a path in it names.
fn check_body<'a>(
    language: Language,
    same_file: &'a BTreeSet<&'a str>,
    every_fn: &'a BTreeSet<String>,
    owner: &'a str,
    params: &'a [Param],
    body: &'a Block,
) -> (Vec<String>, BTreeSet<String>) {
    let mut b =
        Body { language, same_file, every_fn, chain: Vec::new(), refusals: Vec::new(), owner, paths: BTreeSet::new() };
    let scope = b.bind_params(NO_SCOPE, params);
    let mut work = vec![Work::B(body, scope)];
    while let Some(item) = work.pop() {
        match item {
            Work::E(expr, scope) => b.expr(expr, scope, &mut work),
            Work::B(block, scope) => {
                let mut cur = scope;
                let mut i = 0;
                while let Some(stmt) = block.stmts.get(i) {
                    match stmt {
                        Stmt::Fn { .. } => {
                            // A nested run's names cover every body in the run and the rest of the
                            // block, as `typeck::infer_fn_run` binds them.
                            let run = fn_run_at(&block.stmts, i);
                            let members = block.stmts.get(run.clone()).unwrap_or_default();
                            for member in members {
                                if let Stmt::Fn { name, .. } = member {
                                    cur = b.bind(cur, name.as_str());
                                }
                            }
                            for member in members {
                                if let Stmt::Fn { params, body, .. } = member {
                                    let inner = b.bind_params(cur, params);
                                    work.push(Work::B(body, inner));
                                }
                            }
                            i = run.end;
                            continue;
                        }
                        Stmt::Let { name, value, .. } => {
                            work.push(Work::E(value, cur));
                            cur = b.bind(cur, name.as_str());
                        }
                        Stmt::LetPat { pattern, value, .. } => {
                            work.push(Work::E(value, cur));
                            cur = b.bind_pattern(cur, pattern);
                        }
                        Stmt::LetElse { pattern, value, else_blk, .. } => {
                            work.push(Work::E(value, cur));
                            work.push(Work::B(else_blk, cur));
                            cur = b.bind_pattern(cur, pattern);
                        }
                        Stmt::Assign { target, value, .. } => {
                            b.refer(cur, target);
                            work.push(Work::E(value, cur));
                        }
                        Stmt::While { cond, body, .. } => {
                            work.push(Work::E(cond, cur));
                            work.push(Work::B(body, cur));
                        }
                        Stmt::Expr(e) | Stmt::Assert { cond: e, .. } => work.push(Work::E(e, cur)),
                        Stmt::For { var, start, end, body, .. } => {
                            work.push(Work::E(start, cur));
                            work.push(Work::E(end, cur));
                            let inner = b.bind(cur, var.name.as_str());
                            work.push(Work::B(body, inner));
                        }
                        Stmt::ForEach { pattern, list, body, .. } => {
                            work.push(Work::E(list, cur));
                            let inner = b.bind_pattern(cur, pattern);
                            work.push(Work::B(body, inner));
                        }
                        Stmt::Error { .. } => b.refuse("an unparsed statement"),
                        Stmt::SumType { .. } => b.refuse("an enum declaration"),
                        Stmt::RecordType { .. } => b.refuse("a struct declaration"),
                        Stmt::IntConsts { .. } => b.refuse("an rxC `enum` declaration"),
                        Stmt::TypeAlias { .. } => b.refuse("a type alias"),
                        // Library code loops with `while`, the one loop these checks were written for.
                        Stmt::StepLoop { body_first: false, .. } => b.refuse("an rxC `for` loop"),
                        Stmt::StepLoop { body_first: true, .. } => b.refuse("an rxC `do` loop"),
                    }
                    i += 1;
                }
                if let Some(tail) = &block.tail {
                    work.push(Work::E(tail, cur));
                }
            }
        }
    }
    (b.refusals, b.paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_libraries_build_clean() {
        let rxt_files = [
            (LIST_SRC, Kind::Methods(Receiver::List)),
            (RANGE_SRC, Kind::DesugarOnly),
            (STRING_SRC, Kind::Methods(Receiver::String)),
            (NAT_SRC, Kind::Methods(Receiver::Nat)),
            (OPTION_SRC, Kind::Methods(Receiver::Option)),
            (INT_SRC, Kind::Methods(Receiver::Int)),
            (LIST_INT_SRC, Kind::Methods(Receiver::ListInt)),
            (LIST_NAT_SRC, Kind::Methods(Receiver::ListNat)),
            (LIST_CHAR_SRC, Kind::Methods(Receiver::ListChar)),
            (LIST_STRING_SRC, Kind::Methods(Receiver::ListString)),
        ]
        .into_iter()
        .map(|(src, kind)| File::read(src, kind).unwrap_or_else(|e| panic!("rxt read failed: {e}")))
        .collect::<Vec<_>>();
        assert_eq!(Library::build(rxt_files).err(), None);

        let c_file = File::read_in(C_LIST_SRC, Language::C, Options::default(), Kind::Functions)
            .unwrap_or_else(|e| panic!("rxc read failed: {e}"));
        assert_eq!(Library::build(vec![c_file]).err(), None);

        for currying in [Currying::Curried, Currying::AllAtOnce] {
            let ml_files = ML_FILES
                .into_iter()
                .map(|(src, kind)| {
                    File::read_in(src, Language::Ml, Options { currying }, kind)
                        .unwrap_or_else(|e| panic!("rxml read failed: {e}"))
                })
                .collect::<Vec<_>>();
            assert_eq!(Library::build(ml_files).err(), None);
        }
    }

    #[test]
    fn stdlib_signed_behavior() {
        use crate::value::Value;
        assert_eq!(crate::run("\"-9223372036854775808\".parse_int()").unwrap(), Value::Int(i64::MIN));
        assert_eq!(crate::run("\"9223372036854775807\".parse_int()").unwrap(), Value::Int(i64::MAX));
        for bad in ["\"9223372036854775808\"", "\"-9223372036854775809\"", "\"\"", "\"-\"", "\"12a\""] {
            assert!(crate::run(&format!("{bad}.parse_int()")).is_err(), "{bad} should fault");
        }
        assert_eq!(
            crate::run("(-9223372036854775808).to_string() == \"-9223372036854775808\"").unwrap(),
            Value::Bool(true)
        );
        assert_eq!(crate::run("(-9223372036854775808).unsigned_abs()").unwrap(), Value::Nat(1u64 << 63));
        assert!(crate::run("(-9223372036854775808).abs()").is_err());
        assert_eq!(crate::run("(-1).try_to_nat() == Option::None").unwrap(), Value::Bool(true));
        assert_eq!(crate::run("(5).try_to_nat() == Option::Some(5)").unwrap(), Value::Bool(true));
        assert!(crate::run("(-3).to_nat()").is_err());

        assert!(crate::run_in(Language::C, "int main() { return nth({1, 2}, -1); }").is_err());
        assert_eq!(
            crate::run_in(Language::C, "int main() { return strcmp(\"ab\", \"ac\"); }").unwrap(),
            Value::Int(-1)
        );
        assert_eq!(crate::run_in(Language::C, "int main() { return strcmp(\"ab\", \"ab\"); }").unwrap(), Value::Int(0));
        assert_eq!(crate::run_in(Language::C, "int main() { return strcmp(\"b\", \"a\"); }").unwrap(), Value::Int(1));

        assert!(crate::run_in(Language::Ml, "let main = List.nth [1; 2] (-1)").is_err());
        assert_eq!(
            crate::run_in(Language::Ml, "let main = List.nth_opt [1; 2] (-1) = None").unwrap(),
            Value::Bool(true)
        );
        assert!(crate::run_in(Language::Ml, "let main = String.make (-1) 'a'").is_err());
    }
}
