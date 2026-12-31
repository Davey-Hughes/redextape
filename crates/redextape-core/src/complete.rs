//! What can be written at a cursor, for each source language: the names in scope, a type's variants, a
//! library module's functions, or a value's fields and methods.
//!
//! **THE TREE OF THE TEXT AS IT STANDS IS NO USE.** After `xs.` the parser drops the receiver, and an
//! unfinished rxML body takes its whole item with it. So the text is completed instead: the word at the
//! cursor gives way to a name the file does not hold, with a short ending after it where the parser needs one
//! (`unfinished`), and `binder::cursor` finds that name in the tree with the scope it stands in. After `value.`
//! in redextape the value is then typed in a text that calls the name, `value.name()`.
//!
//! **`None` IS THE ANSWER FOR A POSITION THIS MODULE CANNOT PLACE**, not a list of keywords, so that an
//! editor's own word completion can step in: a comment, a literal, a type, a pattern's start, a name being
//! declared.
//!
//! What an item says of its name is what `hover` says of it, through the same helpers.

use crate::analysis::{Classified, TokenClass, classify};
use crate::ast::{Param, Program, Stmt, TypeExpr, TypeExprKind, Variant};
use crate::binder::{Bound, Place};
use crate::hover::{self, Walked};
use crate::language::{Language, ParseFor};
use crate::library::{self, Function, Kind, Library};
use crate::nav::DefKind;
use crate::prelude::is_blank_type_name;
use crate::span::Span;
use crate::ty::Ty;
use crate::typeck::{self, NodeTypes, TypedSite};
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

mod unfinished;

/// What an item names, for an editor to mark it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Function,
    /// A library function reached as `value.name(…)`.
    Method,
    /// A struct's field, or an rxC member.
    Field,
    /// A parameter, a `let`, a loop's or a pattern's name, or the builtin value `nil`.
    Variable,
    /// A variant, an rxML constructor or an rxC enumerator.
    EnumMember,
    Enum,
    /// A `struct`, or an rxC `typedef`'s name whatever it stands for.
    Struct,
    /// An rxML library module.
    Module,
    Keyword,
}

/// One name that can be written at the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub kind: ItemKind,
    /// The title `hover` gives the name; `None` where it has none, as for a parameter or a `let`.
    pub detail: Option<String>,
    /// The library's doc line, or a builtin's description.
    pub doc: Option<String>,
}

/// What can be written at byte `offset` of `src`, best first and each label once, or `None` where nothing is
/// offered. The word the cursor is in or at an end of is ignored: `xs.ma` asks what `xs.` asks, and the
/// caller filters by it.
#[must_use]
pub fn source(language: Language, src: &str, offset: usize) -> Option<Vec<Item>> {
    let word = word_at(language, src, offset)?;
    let (before, after) = (src.get(..word.start)?, src.get(word.end..)?);
    let placeholder = placeholder(src);
    let at = Span::new(word.start, word.start + placeholder.len());
    let tokens = classify(language, &format!("{before}{placeholder}{after}"));
    if !stands_alone(before, &tokens, at) {
        return None;
    }
    for ending in unfinished::endings(language, before, &tokens) {
        let text = format!("{before}{placeholder}{ending}{after}");
        let (program, diags) = language.parse(&text, ParseFor::Nav);
        // An error at the placeholder says no name can stand there, but recovery may read on from it as a
        // statement of its own: `f(x) name`. rxML's drops the item instead, and what it reports at a name it
        // kept is that it knows no field spelled so.
        if language != Language::Ml && diags.iter().any(|d| d.span.start == at.start) {
            continue;
        }
        let program = program?;
        if let Some((place, values)) = crate::binder::cursor(&program, &placeholder) {
            // A `(` right after a method's name calls it, and in redextape a call reaches no field.
            let called = language == Language::Redextape && after.starts_with('(');
            let items = if language == Language::Redextape && !called && matches!(place, Place::Member { .. }) {
                // The checker leaves the result of a refused call open. It would guess at a refused field's, and a guess
                // can reach the receiver, as in `f(o.‸.map(g))` inside `f(o)`.
                let text = format!("{before}{placeholder}(){ending}{after}");
                let program = language.parse(&text, ParseFor::Nav).0?;
                let (place, values) = crate::binder::cursor(&program, &placeholder)?;
                Items::at(&program, at, &place, &values, called)
            } else {
                Items::at(&program, at, &place, &values, called)
            };
            return (!items.is_empty()).then_some(items);
        }
    }
    None
}

/// The word `offset` is in or at an end of, empty where there is none. `None` where that word is a number,
/// at whose end a placeholder would be read as a name of its own.
fn word_at(language: Language, src: &str, offset: usize) -> Option<Span> {
    let part = |b: &u8| *b == b'_' || b.is_ascii_alphanumeric() || (language == Language::Ml && *b == b'\'');
    let bytes = src.as_bytes();
    let offset = offset.min(bytes.len());
    let start = offset - bytes.get(..offset)?.iter().rev().take_while(|b| part(b)).count();
    // A prime may stand in an rxML name but not start one.
    let start = start + bytes.get(start..offset)?.iter().take_while(|b| **b == b'\'').count();
    let end = offset + bytes.get(offset..)?.iter().take_while(|b| part(b)).count();
    (!src.get(start..end)?.starts_with(|c: char| c.is_ascii_digit())).then_some(Span::new(start, end))
}

/// A name `src` does not hold in any word: one `z` more than its longest run of them. No keyword, builtin or
/// library name is spelled so, and every language reads it as a plain name.
fn placeholder(src: &str) -> String {
    let longest = src.split(|c| c != 'z').map(str::len).max().unwrap_or(0);
    "z".repeat(longest + 1)
}

/// Whether the placeholder at `at` is a name of its own among `tokens`: not inside a comment, a string or a
/// character, and not run on to a literal, a name or a character no token holds.
fn stands_alone(before: &str, tokens: &Classified, at: Span) -> bool {
    let Some(i) = tokens.iter().position(|(span, class)| *span == at && *class == TokenClass::Ident) else {
        return false;
    };
    if before.chars().next_back().is_none_or(|c| c.is_ascii_whitespace()) {
        return true;
    }
    i.checked_sub(1).and_then(|p| tokens.get(p)).is_some_and(|(span, class)| {
        span.end == at.start && matches!(class, TokenClass::Punct | TokenClass::Operator | TokenClass::Comment)
    })
}

/// The items gathered so far, a label's first item standing for it.
struct Items<'a> {
    program: &'a Program,
    language: Language,
    library: &'static Library,
    walked: Walked,
    /// The library types the program declares otherwise: a library function whose type mentions one is refused.
    reshaped: OnceCell<BTreeSet<String>>,
    found: Vec<Item>,
    seen: HashSet<String>,
}

impl<'a> Items<'a> {
    /// What can be written at `place`, where the placeholder stands at `at` with `values` in scope.
    /// `called` is whether it is called as a method.
    fn at(program: &'a Program, at: Span, place: &Place, values: &[Bound], called: bool) -> Vec<Item> {
        let language = program.language;
        let mut out = Items {
            program,
            language,
            // The default mode, as hover parses. `Program::curried` says nothing of it here: only a program
            // that names a library function has it set.
            library: library::of(language, true),
            // No literal is at the end of all offsets: only the declarations are read.
            walked: hover::walk(program, usize::MAX),
            reshaped: OnceCell::new(),
            found: Vec::new(),
            seen: HashSet::new(),
        };
        match place {
            Place::Name => out.names(at, values),
            Place::Path => out.paths(),
            Place::Variant { ty } => out.variants(ty),
            Place::Module(module) => out.module(module),
            Place::Member { site } => out.members(at, *site, values, called),
            Place::Stored { site } => {
                let types = typeck::node_types(program);
                out.fields(at, receiver(&types, *site));
            }
            Place::Other => {}
        }
        out.found
    }

    fn push(&mut self, label: &str, kind: ItemKind, detail: Option<String>, doc: Option<String>) {
        if self.seen.insert(label.to_string()) {
            self.found.push(Item { label: label.to_string(), kind, detail, doc });
        }
    }

    /// The name declared at `span`, titled as hover titles it.
    fn push_declared(&mut self, label: &str, kind: ItemKind, span: Span) {
        let detail = self.walked.declared(span).map(|(title, _)| title.to_string());
        self.push(label, kind, detail, None);
    }

    fn push_value(&mut self, value: &Bound) {
        let function = value.kind == DefKind::Fn || self.walked.is_fn(value.span);
        let kind = if function { ItemKind::Function } else { ItemKind::Variable };
        self.push_declared(&value.name, kind, value.span);
    }

    /// Where an expression can start: what is in scope, then what the file and the library declare, the
    /// builtins and the keywords. A name in scope hides a later one of its spelling, as it does in the program.
    fn names(&mut self, at: Span, values: &[Bound]) {
        for value in values {
            self.push_value(value);
        }
        self.declarations(at);
        for f in self.library.functions() {
            if let Kind::Functions = f.kind {
                self.push_function(f, &f.name);
            }
        }
        if self.language == Language::Ml {
            for name in ["fst", "snd"] {
                if let Some(answer) = hover::pair_part(self.language, name, at) {
                    self.push(name, ItemKind::Function, Some(answer.title), answer.lines.into_iter().next());
                }
            }
        }
        self.builtins(|_| true);
        for word in keywords(self.language) {
            self.push(word, ItemKind::Keyword, None, None);
        }
    }

    /// The names the file's and the library's types give an expression: redextape's types, rxML's constructors
    /// and modules, rxC's enumerators and typedefs.
    fn declarations(&mut self, at: Span) {
        let program = self.program;
        let own = program.block.stmts.iter().filter(|s| declared_by(program.language, s, at));
        for stmt in own {
            match stmt {
                Stmt::SumType { name, .. } | Stmt::RecordType { name, .. }
                    if is_blank_type_name(self.language, name) => {}
                Stmt::SumType { variants, .. } if self.language == Language::Ml => self.push_variants(variants),
                Stmt::SumType { name, name_span, .. } => self.push_declared(name, ItemKind::Enum, *name_span),
                Stmt::RecordType { name, name_span, .. } if self.is_written_alone(stmt) => {
                    self.push_declared(name, ItemKind::Struct, *name_span);
                }
                Stmt::TypeAlias { name, name_span, .. } if self.language == Language::C => {
                    self.push_declared(name, ItemKind::Struct, *name_span);
                }
                Stmt::IntConsts { name, items, .. } => {
                    for item in items {
                        self.push_declared(&item.name, ItemKind::EnumMember, item.name_span);
                    }
                    if let Some((name, name_span)) = name
                        && self.is_written_alone(stmt)
                    {
                        self.push_declared(name, ItemKind::Struct, *name_span);
                    }
                }
                _ => {}
            }
        }
        for t in library::types_for(program) {
            if self.language == Language::Ml {
                self.push_library_variants(t);
            } else {
                self.push_library_enum(t);
            }
        }
        for f in self.library.functions() {
            if let Kind::Module(module) = f.kind {
                self.push(module, ItemKind::Module, None, None);
            }
        }
    }

    /// What a path starts with, the type before its `::`: an `enum`, whatever else has its name.
    fn paths(&mut self) {
        for stmt in &self.program.block.stmts {
            if let Stmt::SumType { name, name_span, .. } = stmt
                && !is_blank_type_name(self.language, name)
            {
                self.push_declared(name, ItemKind::Enum, *name_span);
            }
        }
        for t in library::types_for(self.program) {
            self.push_library_enum(t);
        }
    }

    fn push_library_enum(&mut self, t: &library::Type) {
        if let Some((head, _)) = hover::library_type_head(self.language, t) {
            self.push(t.name(), ItemKind::Enum, Some(head), Some(t.doc.clone()));
        }
    }

    /// Whether the `struct` or `enum` in `stmt` is named without its keyword: always in redextape, for one a
    /// `typedef` names in rxC, and never in rxML, whose expressions name no record type.
    fn is_written_alone(&self, stmt: &Stmt) -> bool {
        match self.language {
            Language::Redextape => true,
            Language::C => crate::frontend::c::untagged(stmt),
            Language::Ml => false,
        }
    }

    fn push_variants(&mut self, variants: &[Variant]) {
        for v in variants {
            self.push_declared(&v.name, ItemKind::EnumMember, v.span);
        }
    }

    fn push_library_variants(&mut self, t: &library::Type) {
        let Stmt::SumType { variants, .. } = &t.stmt else { return };
        for v in variants {
            let detail = hover::library_variant(self.language, t, &v.name).map(|(signature, _)| signature);
            self.push(&v.name, ItemKind::EnumMember, detail, None);
        }
    }

    /// The variants of the `enum` named `ty`: the file's own before the library's, which it replaces.
    fn variants(&mut self, ty: &str) {
        let own = self.program.block.stmts.iter().find_map(|stmt| match stmt {
            Stmt::SumType { name, variants, .. } if name == ty && !is_blank_type_name(self.language, ty) => {
                Some(variants)
            }
            _ => None,
        });
        if let Some(variants) = own {
            self.push_variants(variants);
        } else if let Some(t) = library::types_for(self.program).find(|t| t.name() == ty) {
            self.push_library_variants(t);
        }
    }

    /// The functions of the rxML library module `name`, by their names within it.
    fn module(&mut self, name: &str) {
        for f in self.library.functions() {
            if matches!(f.kind, Kind::Module(module) if module == name) {
                self.push_function(f, &format!("{name}.{}", f.name));
            }
        }
    }

    /// The library function `f`, which source writes as `written` and hover titles so.
    fn push_function(&mut self, f: &Function, written: &str) {
        if self.is_usable(f) {
            let detail = hover::signature(self.language, written, &f.scheme.ty);
            self.push(&f.name, ItemKind::Function, Some(detail), Some(f.doc.clone()));
        }
    }

    fn is_usable(&self, f: &Function) -> bool {
        let reshaped = self.reshaped.get_or_init(|| typeck::reshaped_library_types(self.program));
        !reshaped.iter().any(|ty| typeck::mentions(&f.scheme.ty, ty))
    }

    /// After `value.`: the fields its type has, unless it is `called`, then, in redextape, the library's methods
    /// and the builtins that take it, and the functions in scope, which `x.f(y)` calls with `x` first, but those
    /// whose first parameter is written with a type the value cannot have.
    fn members(&mut self, at: Span, site: Span, values: &[Bound], called: bool) {
        let types = typeck::node_types(self.program);
        let receiver = receiver(&types, site);
        if !called {
            self.fields(at, receiver);
        }
        if self.language != Language::Redextape {
            return;
        }
        // A receiver the checker only guesses at can still be one of these, and calling a method of one makes it so.
        let others = match types.get(&(site, TypedSite::Others)) {
            Some(Ty::Tuple(others)) => others.as_slice(),
            _ => &[],
        };
        let in_scope: HashSet<&str> = values.iter().map(|v| v.name.as_str()).collect();
        for f in self.library.functions() {
            if in_scope.contains(f.name.as_str()) {
                continue;
            }
            let of = |ty: Option<&Ty>| -> Vec<&Function> {
                let methods = self.library.methods(&f.name).filter(|m| self.is_usable(m));
                methods.filter(|m| ty.is_none_or(|ty| takes(&m.scheme.ty, ty))).collect()
            };
            let mut reached = of(receiver);
            for ty in others {
                if reached.is_empty() {
                    reached = of(Some(ty));
                }
            }
            if let Some((title, docs)) = hover::methods_text(self.language, &f.name, &reached) {
                self.push(&f.name, ItemKind::Method, Some(title), Some(docs.join("\n")));
            }
        }
        let arities = self.arities();
        let given: Vec<Ty> = receiver.into_iter().chain(others).map(|ty| numbers_alike(ty, false)).collect();
        for value in values {
            let first = self.walked.first_type(value.span).filter(|_| receiver.is_some());
            let first = first.map(|ty| numbers_alike(&self.written(ty, &arities), false));
            let fits = first.is_none_or(|first| given.iter().any(|ty| may_be(&first, ty)));
            if self.walked.takes_a_parameter(value.span) && fits {
                self.push_value(value);
            }
        }
        // A name in scope hides the builtin spelled so, also one no call can reach.
        self.seen.extend(in_scope.into_iter().map(str::to_string));
        self.builtins(|f| match receiver {
            Some(ty) => takes(f, ty) || others.iter().any(|ty| takes(f, ty)),
            None => matches!(f, Ty::Fun(..)),
        });
    }

    /// How many type arguments each type takes that the file or the library declares.
    fn arities(&self) -> HashMap<&'a str, usize> {
        let program = self.program;
        let declared = program.block.stmts.iter().chain(library::types_for(program).map(|t| &t.stmt));
        let mut arities = HashMap::new();
        for stmt in declared {
            if let Stmt::SumType { name, type_params, .. } | Stmt::RecordType { name, type_params, .. } = stmt {
                arities.entry(name.as_str()).or_insert(type_params.len());
            }
        }
        arities
    }

    /// The type `ty` writes, open wherever the program decides what it stands for: at an alias, a type parameter or
    /// `_`, and where the checker refuses it.
    fn written(&self, ty: &TypeExpr, arities: &HashMap<&str, usize>) -> Ty {
        let each = |parts: &[TypeExpr]| parts.iter().map(|part| self.written(part, arities)).collect::<Vec<_>>();
        match &ty.kind {
            TypeExprKind::Tuple(parts) => Ty::Tuple(each(parts)),
            TypeExprKind::Fun { params, ret } => Ty::Fun(each(params), Box::new(self.written(ret, arities))),
            TypeExprKind::Named { name, args, .. } if !self.walked.is_type_param(name) => {
                if arities.get(name.as_str()) == Some(&args.len()) {
                    Ty::Named(name.clone(), each(args))
                } else {
                    crate::prelude::builtin_type(name, each(args)).unwrap_or(Ty::Var(0))
                }
            }
            _ => Ty::Var(0),
        }
    }

    /// The fields of the declared type `receiver` is. Where it is not known, every field an rxML program has
    /// declared by here, since there a field's name decides its record.
    fn fields(&mut self, at: Span, receiver: Option<&Ty>) {
        let program = self.program;
        for stmt in &program.block.stmts {
            let Stmt::RecordType { name, fields, .. } = stmt else { continue };
            let has = match receiver {
                Some(Ty::Named(record, _)) => record == name,
                Some(_) => false,
                None => self.language == Language::Ml && declared_by(self.language, stmt, at),
            };
            if has {
                for Param { name, span, .. } in fields {
                    self.push_declared(name, ItemKind::Field, *span);
                }
            }
        }
    }

    /// The builtins the language can use whose type `fits`.
    fn builtins(&mut self, fits: impl Fn(&Ty) -> bool) {
        for (name, scheme) in crate::prelude::type_env() {
            let function = matches!(scheme.ty, Ty::Fun(..));
            if !can_use_builtin(self.language, &name) || !fits(&scheme.ty) {
                continue;
            }
            if let Some((title, description)) = hover::builtin(self.language, &name) {
                let kind = if function { ItemKind::Function } else { ItemKind::Variable };
                self.push(&name, kind, Some(title), Some(description.to_string()));
            }
        }
    }
}

/// The type `typeck` gives the receiver at `site`. One it did not reach, or whose own error left it open, is as
/// unknown as one nothing settles.
fn receiver(types: &NodeTypes, site: Span) -> Option<&Ty> {
    types.get(&(site, TypedSite::Missing)).filter(|ty| !matches!(ty, Ty::Var(_)))
}

/// Whether a library method or builtin of type `f` takes a receiver of type `ty`.
fn takes(f: &Ty, ty: &Ty) -> bool {
    matches!(f, Ty::Fun(params, _) if params.first().is_some_and(|param| may_be(param, ty)))
}

/// Whether `ty` may be the type a parameter written `param` takes. What is open in either may be anything: a
/// list whose items nothing has settled may be a list of numbers, which calling its `sum` makes it.
fn may_be(param: &Ty, ty: &Ty) -> bool {
    match (param, ty) {
        // A function's own types can be open in more ways than are worth telling apart here.
        (Ty::Var(_), _) | (_, Ty::Var(_)) | (Ty::Fun(..), Ty::Fun(..)) => true,
        (Ty::List(a), Ty::List(b)) => may_be(a, b),
        (Ty::Named(a, xs), Ty::Named(b, ys)) => a == b && all_may_be(xs, ys),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => all_may_be(xs, ys),
        _ => param == ty,
    }
}

/// `ty` with each `Nat` `inside` it an `Int`: a list of numbers that nothing settles reads `List<Int>`, and a call can
/// still make it a `List<Nat>`.
fn numbers_alike(ty: &Ty, inside: bool) -> Ty {
    let each = |tys: &[Ty]| tys.iter().map(|ty| numbers_alike(ty, true)).collect();
    match ty {
        Ty::Nat if inside => Ty::Int,
        Ty::List(item) => Ty::List(Box::new(numbers_alike(item, true))),
        Ty::Tuple(parts) => Ty::Tuple(each(parts)),
        Ty::Named(name, args) => Ty::Named(name.clone(), each(args)),
        _ => ty.clone(),
    }
}

fn all_may_be(params: &[Ty], tys: &[Ty]) -> bool {
    params.len() == tys.len() && params.iter().zip(tys).all(|(param, ty)| may_be(param, ty))
}

/// Whether the type `stmt` declares is known at `at`: rxML reads a program from the top, so a type below
/// the cursor is not, where the others read every declaration first.
fn declared_by(language: Language, stmt: &Stmt, at: Span) -> bool {
    language != Language::Ml || stmt.span().end <= at.start
}

/// Whether `language` has a use for the builtin `name`. rxC spells four of them as types or has no value they
/// take, and rxML's calls pass one argument at a time, so they never reach `cons`, which `::` replaces.
fn can_use_builtin(language: Language, name: &str) -> bool {
    match language {
        Language::Redextape => true,
        Language::C => ["nil", "cons", "head", "tail", "is_empty"].contains(&name),
        Language::Ml => name != "cons",
    }
}

fn keywords(language: Language) -> &'static [&'static str] {
    match language {
        Language::Redextape => crate::lexer::KEYWORDS,
        Language::C => Language::C_KEYWORDS,
        Language::Ml => crate::frontend::ml::lexer::KEYWORDS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::Role;

    /// `source` at the `‸` in `text`, which is not part of the program.
    fn ask(language: Language, text: &str) -> Option<Vec<Item>> {
        let at = text.find('‸').expect("a cursor");
        source(language, &text.replace('‸', ""), at)
    }

    fn labels(language: Language, text: &str) -> Vec<String> {
        ask(language, text).unwrap_or_default().into_iter().map(|item| item.label).collect()
    }

    /// Asserts that `text`'s cursor offers every one of `has` and none of `lacks`.
    fn offers(language: Language, text: &str, has: &[&str], lacks: &[&str]) {
        let got = labels(language, text);
        for name in has {
            assert!(got.iter().any(|l| l == name), "`{name}` is not offered in {text:?}: {got:?}");
        }
        for name in lacks {
            assert!(!got.iter().any(|l| l == name), "`{name}` is offered in {text:?}: {got:?}");
        }
    }

    fn item(language: Language, text: &str, label: &str) -> Item {
        let items = ask(language, text).unwrap_or_default();
        items.into_iter().find(|item| item.label == label).unwrap_or_else(|| panic!("no `{label}` in {text:?}"))
    }

    /// A half-written program, a cursor in it as a line and a character from 0, the labels that must be offered
    /// there, or `None` where nothing may be, and labels that must not.
    type Demo = (&'static str, &'static str, (usize, usize), Option<&'static [&'static str]>, &'static [&'static str]);

    /// redextape refuses a type named `_`, so neither it nor its variants are offered. rxC takes the name.
    #[test]
    fn a_type_named_with_an_underscore_is_offered_in_rxc_alone() {
        let own = "enum _ { Al(Int) } struct _ { x: Int } type _ = Int; enum E { Be } ";
        offers(Language::Redextape, &format!("{own}let q = ‸;"), &["E"], &["_"]);
        offers(Language::Redextape, &format!("{own}let q = ‸::Be;"), &["E"], &["_"]);
        offers(Language::Redextape, &format!("{own}let q = E::‸;"), &["Be"], &[]);
        assert_eq!(labels(Language::Redextape, &format!("{own}let q = _::‸;")), [""; 0]);
        offers(Language::C, "typedef struct { int x; } _; int main() { ‸ }", &["_"], &[]);
    }

    /// Most of them are half-written, as a program is where completion is asked for.
    const DEMOS: &[Demo] = &[
        (
            "field.rxt",
            "struct Point { x: Int, y: Int }\nfn f(p: Point, n: Int) -> Int {\n  let k = p.\n  k + n\n}\nf(Point { x: 1, y: 2 }, 3)\n",
            (2, 12),
            Some(&["x", "y", "f"]),
            &["k", "map"],
        ),
        ("method.rxt", "let xs = [1, 2, 3];\nxs.\n", (1, 3), Some(&["map", "sum"]), &["xs", "if", "unwrap_or"]),
        (
            "method-prefix.rxt",
            "let xs = [1, 2, 3];\nxs.ma\n",
            (1, 5),
            Some(&["map", "sum"]),
            &["xs", "if", "unwrap_or"],
        ),
        (
            "method-open.rxt",
            "fn total(xs) {\n  xs.\n}\ntotal([1, 2])\n",
            (1, 5),
            Some(&["map", "unwrap_or", "abs", "total"]),
            &["xs"],
        ),
        (
            "path-library.rxt",
            "fn f(n: Int) -> Option<Int> {\n  if n > 0 { Option:: } else { Option::None }\n}\nf(1)\n",
            (1, 21),
            Some(&["Some", "None"]),
            &["n", "if"],
        ),
        ("path-own.rxt", "enum Shape { Sq(Int), Dot }\nlet s = Shape::\ns\n", (1, 15), Some(&["Sq", "Dot"]), &["Some"]),
        (
            "argument.rxt",
            "fn area(w: Int, h: Int) -> Int { w * h }\nfn f(total: Int) -> Int {\n  let part = total / 2;\n  area(total, \n}\nf(10)\n",
            (3, 14),
            Some(&["total", "part", "area"]),
            &["w"],
        ),
        (
            "let-value.rxt",
            "fn f(total: Int) -> Int {\n  let part = \n  part + 1\n}\nf(10)\n",
            (1, 13),
            Some(&["total", "f"]),
            &["part"],
        ),
        ("let-name.rxt", "fn f(total: Int) -> Int {\n  let \n  total + 1\n}\nf(10)\n", (1, 6), None, &[]),
        (
            "if-head.rxt",
            "fn f(total: Int) -> Int {\n  let done = total > 3;\n  if \n  total\n}\nf(10)\n",
            (2, 5),
            Some(&["total", "done"]),
            &[],
        ),
        (
            "shadow.rxt",
            "fn len(n: Int) -> Int { n }\nfn f(total: Int) -> Int {\n  { let inner = 1; inner };\n  \n}\nlet after = 1;\nf(after)\n",
            (3, 2),
            Some(&["total", "len"]),
            &["inner", "after"],
        ),
        ("comment.rxt", "let total = 1; // to\ntotal\n", (0, 20), None, &[]),
        ("type.rxt", "fn f(xs: List<>) -> Int { 1 }\nf([1])\n", (0, 14), None, &[]),
        (
            "module.rxml",
            "let double n = n * 2\nlet main = List.\n",
            (1, 16),
            Some(&["map", "length"]),
            &["double", "if"],
        ),
        (
            "body.rxml",
            "let f total =\n  let part = total * 2 in\n  \nlet main = f 3\n",
            (2, 2),
            Some(&["total", "part"]),
            &["f"],
        ),
        ("let-value.rxml", "let f total =\n  let part = \nlet main = f 3\n", (1, 13), Some(&["total"]), &["part"]),
        (
            "field.rxml",
            "type point = { x : int; y : int }\nlet f (p : point) = p.\nlet main = f { x = 1; y = 2 }\n",
            (1, 22),
            Some(&["x", "y"]),
            &["p"],
        ),
        (
            "statement.rxc",
            "int half(int n) { return n / 2; }\nint f(int total) {\n    int part = half(total);\n    \n    return part;\n}\nint main() { return f(10); }\n",
            (3, 4),
            Some(&["total", "part", "half", "length"]),
            &["n", "chars"],
        ),
        (
            "member.rxc",
            "struct point { int x; int y; };\nint f(struct point p) {\n    int k = p.\n    return k;\n}\nint main() { struct point q = {.x = 1, .y = 2}; return f(q); }\n",
            (2, 14),
            Some(&["x", "y"]),
            &["k", "f"],
        ),
        ("number.rxt", "let a = 12;\na\n", (0, 10), None, &[]),
    ];

    #[test]
    fn every_cursor_in_the_demos_answers() {
        let mut silent = Vec::new();
        for (file, src, (line, character), must, must_not) in DEMOS {
            let language = Language::from_extension(file.rsplit('.').next().unwrap()).unwrap();
            let offset = src.split_inclusive('\n').take(*line).map(str::len).sum::<usize>() + character;
            let got = source(language, src, offset);
            let Some(must) = must else {
                assert_eq!(got, None, "{file}");
                continue;
            };
            let Some(got) = got else {
                silent.push(*file);
                continue;
            };
            let got: Vec<String> = got.into_iter().map(|item| item.label).collect();
            for name in *must {
                assert!(got.iter().any(|l| l == name), "{file} does not offer `{name}`: {got:?}");
            }
            for name in *must_not {
                assert!(!got.iter().any(|l| l == name), "{file} offers `{name}`: {got:?}");
            }
            assert_eq!(got.iter().collect::<HashSet<_>>().len(), got.len(), "{file} offers a label twice: {got:?}");
        }
        assert_eq!(silent, [""; 0], "these answer nothing");
    }

    /// Every web example's language, file name and text.
    fn examples() -> Vec<(Language, String, String)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).expect("the examples must be readable") {
            let path = entry.expect("an example").path();
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
            if let Some(language) = Language::from_extension(extension) {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                out.push((language, name, std::fs::read_to_string(&path).expect("an example's text")));
            }
        }
        out.sort_by(|a, b| a.1.cmp(&b.1));
        out
    }

    /// How much of what follows a name in an example is written yet.
    #[derive(Clone, Copy, Debug)]
    enum Rest {
        Whole,
        LaterLines,
        Nothing,
    }

    /// `src` without the name at `start..end` and without what `rest` says is not written yet.
    fn cut(src: &str, start: usize, end: usize, rest: Rest) -> String {
        let after = &src[end..];
        let after = match rest {
            Rest::Whole => after,
            Rest::LaterLines => &after[after.find('\n').unwrap_or(after.len())..],
            Rest::Nothing => "",
        };
        format!("{}{after}", &src[..start])
    }

    /// The name at each use in the web examples, cut out and asked for again, with the rest of the file there, with
    /// the rest of the line gone, and with all of it gone, as when the program is typed from its start. What is
    /// missed is a position left out by name, such as a written type or a struct literal's label, or needs what is
    /// gone, such as a function declared further down. An item says of its name what hover says of it.
    #[test]
    fn every_name_in_every_example_is_offered_where_it_is_used() {
        let mut rows = Vec::new();
        for (rest, least) in
            [(Rest::Whole, [148, 109, 104]), (Rest::LaterLines, [148, 109, 104]), (Rest::Nothing, [147, 109, 103])]
        {
            let mut counts = [(0, 0); 3];
            for (language, file, src) in examples() {
                let nav = crate::binder::nav(language, &src).unwrap();
                let (offered, uses) = &mut counts[Language::ALL.iter().position(|l| *l == language).unwrap()];
                for o in (0..).map_while(|i| nav.get(i)).filter(|o| matches!(o.role, Role::Reference { .. })) {
                    // `List.map` is one name, of which the word after the `.` is cut.
                    let name = o.name.rsplit('.').next().unwrap();
                    let start = o.span.end - name.len();
                    *uses += 1;
                    let items = source(language, &cut(&src, start, o.span.end, rest), start);
                    let Some(item) = items.iter().flatten().find(|item| item.label == name) else { continue };
                    *offered += 1;
                    let title = hover::source(language, &src, start, Some(&nav)).map(|answer| answer.title);
                    assert_eq!(item.detail, title, "`{name}` at byte {start} of {file}");
                }
            }
            println!("{rest:?} kept: (offered, uses) by language: {counts:?}");
            rows.extend(Language::ALL.iter().zip(counts).zip(least).map(|(count, least)| (count, least, rest)));
        }
        for ((language, (offered, uses)), least, rest) in rows {
            assert!(offered >= least, "{language:?}: {offered} of {uses}, with {rest:?} kept");
        }
    }

    /// Where the examples declare a name, nothing is offered: the name is the author's to choose.
    #[test]
    fn nothing_is_offered_where_a_name_is_declared() {
        let mut declared = 0;
        for (language, file, src) in examples() {
            let nav = crate::binder::nav(language, &src).unwrap();
            for o in (0..).map_while(|i| nav.get(i)).filter(|o| matches!(o.role, Role::Definition { .. })) {
                declared += 1;
                let got = source(language, &cut(&src, o.span.start, o.span.end, Rest::Whole), o.span.start);
                assert_eq!(got, None, "`{}` at byte {} of {file}", o.name, o.span.start);
            }
        }
        assert!(declared > 100, "only {declared} declarations were asked at");
    }

    #[test]
    fn scope_ends_where_the_binder_says() {
        let rxt = Language::Redextape;
        let shadow = "fn len(n: Int) -> Int { n }\nfn f(total: Int) -> Int {\n  { let inner = 1; inner };\n  ‸\n}\n\
                      let after = 1;\nf(after)\n";
        offers(rxt, shadow, &["total", "len", "f"], &["inner", "after", "n"]);
        offers(rxt, "fn f(total: Int) -> Int {\n  let part = ‸\n  part + 1\n}\nf(10)\n", &["total"], &["part"]);
        // The nearest of two bindings of one name is the one offered, and the nearest name comes first.
        let hidden = "fn g() -> Int { 1 }\nfn f(g: Int, h: Int) -> Int { let k = 1; ‸ }\nf(1, 2)";
        assert_eq!(item(rxt, hidden, "g").kind, ItemKind::Variable);
        assert_eq!(labels(rxt, hidden)[..4], ["k", "h", "g", "f"]);
        // Functions that call each other are in scope in each other's bodies, before their own `fn` or not.
        let mutual = "fn ev(n: Int) -> Bool { ‸ }\nfn od(n: Int) -> Bool { ev(n) }\nev(2)";
        offers(rxt, mutual, &["ev", "od"], &[]);
        offers(Language::Ml, "let rec ev n = ‸\nand od n = ev n\nlet main = ev 2", &["ev", "od", "n"], &["main"]);
        offers(
            Language::C,
            "int main() { for (int i = 0; i < 3; i++) { } return ‸; }\nint late() { return 1; }",
            &["late"],
            &["i"],
        );
        offers(Language::C, "int main() { int s = 0; for (int i = 0; ‸", &["i", "s"], &[]);
        // The word at the cursor is no part of the question, whole or not, nor is a keyword it may grow from.
        for text in
            ["fn f(inner: Int) -> Int { in‸ }", "fn f(inner: Int) -> Int { ‸in }", "fn f(inner: Int) -> Int { i‸n }"]
        {
            offers(rxt, text, &["inner", "in"], &[]);
        }
    }

    #[test]
    fn a_receiver_is_typed_from_later_uses() {
        let rxt = Language::Redextape;
        offers(rxt, "fn f(xs) { let n = xs.‸; xs.sum() }\nf([1])", &["map", "sum"], &["unwrap_or", "abs"]);
        // As a method, which is how `p.` reads when the next line starts with `(`.
        offers(rxt, "fn f(xs) { let n = xs.‸\n(1, 2); xs.sum() }\nf([1])", &["map", "sum"], &["unwrap_or", "abs"]);
        offers(Language::Ml, TWO_RECORDS, &["b"], &["a"]);
        // Nothing settles this one, so it may be of any type.
        offers(rxt, "fn f(xs) { xs.‸ }", &["map", "unwrap_or", "abs", "parse_nat"], &["xs"]);
        // A declared type parameter is no list, option or number, whatever it is given.
        offers(rxt, "fn f<T>(x: T) -> T { x.‸ }", &["f"], &["map", "unwrap_or", "abs", "x"]);
        offers(rxt, "fn f<T>(xs: List<T>) -> Nat { xs.‸ }", &["map", "len"], &["unwrap_or", "sum"]);
    }

    /// A value that a refusal left open is asked for no field or method, and a later use still says what it is.
    #[test]
    fn a_receiver_a_mistake_left_open_is_typed_from_later_uses() {
        let rxt = Language::Redextape;
        offers(rxt, "fn f(a) { a.max(); a.‸; a + 1 }", &["abs", "max"], &["map", "unwrap_or"]);
        let p = "struct P { x: Int }\nfn g(p: P) -> Int { 1 }\n";
        offers(rxt, &format!("{p}fn h() {{ let mut q = nope(1); q.‸ = 1; g(q) }}\n1"), &["x"], &["map"]);
        // Nothing settles this one.
        offers(rxt, "let q = nope(1);\nq.‸", &["map", "unwrap_or", "abs"], &["q"]);
    }

    /// `sort` and `contains` are methods of some lists alone. A list of anything may be one of them, and a list of
    /// a type parameter is none.
    #[test]
    fn a_list_of_unknown_items_offers_the_methods_of_every_list() {
        let rxt = Language::Redextape;
        for text in ["let xs = [];\nxs.‸", "fn f(xs) { let n = xs.len(); let m = xs.map(|x| x); xs.‸ }"] {
            offers(rxt, text, &["map", "sum", "sort", "contains", "join"], &["unwrap_or", "abs", "split"]);
        }
        offers(rxt, "fn f<T>(xs: List<T>) -> Nat { xs.‸ }", &["map", "sort_by"], &["sum", "sort", "contains", "join"]);
    }

    /// `p`'s type is settled by a read after the cursor's.
    const TWO_RECORDS: &str =
        "type left = { a : int }\ntype right = { b : int }\nlet f p = let x = p.‸ in p.b\nlet main = 1\n";

    #[test]
    fn a_value_offers_the_fields_of_its_type() {
        let (rxt, c, ml) = (Language::Redextape, Language::C, Language::Ml);
        let p = "struct P { x: Int, len: Int }\nstruct Q { y: Int }\n";
        let text = format!("{p}fn f(p: P) -> Int {{ p.‸ }}\nf(P {{ x: 1, len: 2 }})");
        offers(rxt, &text, &["x", "len", "f"], &["y", "map", "p", "P", "if"]);
        let x = Item { label: "x".into(), kind: ItemKind::Field, detail: Some("x: Int".into()), doc: None };
        assert_eq!(item(rxt, &text, "x"), x);
        assert_eq!(item(rxt, &text, "len").kind, ItemKind::Field, "a field comes before a method of its name");
        // An assignment stores into a field, and no method can stand there.
        let stored = format!("{p}let mut p = P {{ x: 1, len: 2 }};\np.‸ = 3;\np");
        assert_eq!(labels(rxt, &stored), ["x", "len"]);
        // An rxC member has a written type, reached through a typedef or another member too.
        let nested = "struct in { int v; }; typedef struct { struct in i; int w; } out;\n\
                      int f(out o) { return o.i.‸; }\nint main() { return 1; }";
        assert_eq!(labels(c, nested), ["v"]);
        assert_eq!(ask(c, "int main() { int n = 1; return n.‸; }"), None, "an `int` has no members");
        // Nothing says what `p` is in rxML, so a field of any record declared by then can decide it.
        let unknown = "type a = { x : int }\ntype b = { y : int; z : int }\nlet f p = p.‸\n\
                       type late = { w : int }\nlet main = 1\n";
        assert_eq!(labels(ml, unknown), ["x", "y", "z"]);
        assert_eq!(ask(ml, "type a = { x : int }\nlet f (n : int) = n.‸\nlet main = 1\n"), None);
    }

    /// What follows `value.` in redextape beside the fields, in the order it is offered.
    #[test]
    fn a_method_call_reaches_the_library_and_the_functions_in_scope() {
        let rxt = Language::Redextape;
        let src = "fn double(n: Int) -> Int { n * 2 }\nfn one() -> Int { 1 }\nlet half = |n| n / 2;\nlet k = 3;\nk.‸";
        offers(rxt, src, &["abs", "to_nat", "half", "double", "int"], &["one", "k", "map", "nil"]);
        let got = labels(rxt, src);
        let at = |name: &str| got.iter().position(|l| l == name).unwrap();
        assert!(at("abs") < at("half") && at("half") < at("double") && at("double") < at("int"), "{got:?}");
        assert_eq!(
            item(rxt, "[1].‸", "map"),
            Item {
                label: "map".into(),
                kind: ItemKind::Method,
                detail: Some("List::map : (List<t0>, (t0) -> t1) -> List<t1>".into()),
                doc: Some("The list of `f` applied to each item.".into()),
            }
        );
        // A name in scope answers before the library, also one that is no function.
        assert_eq!(item(rxt, "fn len(xs: List<Int>) -> Int { 1 }\n[1].‸", "len").kind, ItemKind::Function);
        offers(rxt, "fn len(n: Int) -> Int { n }\n[1].‸", &["map"], &["len"]);
        offers(rxt, "fn f(map: Int, xs: List<Int>) -> Int { xs.‸ }", &["len"], &["map"]);
        // A name several types share is one item, a row a type, until the receiver's type picks one.
        let shared = item(rxt, "fn f(x) { x.‸ }", "to_string");
        let detail = shared.detail.unwrap();
        assert_eq!(
            detail.lines().collect::<Vec<_>>(),
            ["Nat::to_string : (Nat) -> String", "Int::to_string : (Int) -> String"]
        );
        assert_eq!(item(rxt, "1.‸", "to_string").detail.as_deref(), Some("Int::to_string : (Int) -> String"));
        // One in scope hides the library's and the builtin of its name, and an outer function, though none can be
        // called there.
        offers(rxt, "let head = 2;\n[1].‸", &["tail"], &["head"]);
        offers(rxt, "fn f(a) { a }\nfn h() { let f = 1; 2.‸ }", &["abs"], &["f"]);
    }

    /// A method is offered only on a receiver its first parameter takes, and a field only where it is read.
    #[test]
    fn no_method_or_field_is_offered_that_its_receiver_refuses() {
        let rxt = Language::Redextape;
        // `concat` takes a list of lists.
        offers(rxt, "[1].‸", &["map"], &["concat"]);
        offers(rxt, "[[1]].‸", &["map", "concat"], &["sum"]);
        offers(rxt, "let xs = [];\nxs.‸", &["concat"], &[]);
        offers(rxt, "fn f<T>(xs: List<T>) -> Nat { xs.‸ }", &["map"], &["concat"]);
        // Nor does a builtin take a value of another type.
        offers(rxt, "\"a\".‸", &["chars", "cons"], &["char", "code", "head", "int", "is_empty", "string"]);
        offers(rxt, "[1].‸", &["head", "tail", "is_empty"], &["chars", "string", "nat"]);
        offers(rxt, "['a'].‸", &["string", "head"], &["code"]);
        offers(rxt, "fn f(xs) { xs.‸ }", &["chars", "head", "int"], &["nil"]);
        offers(rxt, "1.‸", &["char", "int", "nat"], &["head", "chars"]);
        // A number nothing settles is a `Nat` once a `Nat`'s method is called on it.
        offers(rxt, "let k = 1;\nk.‸", &["to_int", "abs"], &[]);
        offers(rxt, "fn g(n: Int) -> Int { n }\nlet k = 1;\ng(k);\nk.‸", &["abs"], &["to_int"]);
        offers(rxt, "fn f(k: Int) { k.‸ }", &["abs"], &["to_int"]);
        offers(rxt, "fn f(k: Nat) { k.‸ }", &["to_int"], &["abs"]);
        // A call reaches the method of a name and never the field.
        let p = "struct P { x: Int }\nfn g(p: P) -> Int { 1 }\nfn f(p: P) -> Int { p.";
        offers(rxt, &format!("{p}‸(1) }}"), &["g", "f"], &["x"]);
        offers(rxt, &format!("{p}‸\n(1) }}"), &["x", "g"], &[]);
        let ml = "type p = { x : int -> int }\nlet f (a : p) = a.‸(1)\nlet main = 1\n";
        assert_eq!(labels(Language::Ml, ml), ["x"]);
    }

    /// A function in scope is offered unless the type written for its first parameter cannot be the value's.
    #[test]
    fn a_function_whose_written_type_cannot_take_the_value_is_not_offered() {
        let own = "struct P { x: Int }\nstruct Box<T> { v: T }\nenum E { A }\ntype Row = List<Int>;\n\
                   fn int(n: Int) -> Int { n }\nfn nat(n: Nat) -> Nat { n }\nfn text(s: String) -> Int { 1 }\n\
                   fn ints(xs: List<Int>) -> Int { 1 }\nfn nats(xs: List<Nat>) -> Int { 1 }\n\
                   fn texts(xs: List<String>) -> Int { 1 }\nfn pair(p: (Int, Bool)) -> Int { 1 }\n\
                   fn point(p: P) -> Int { 1 }\nfn boxed(b: Box<Int>) -> Int { 1 }\nfn option(o: Option<Int>) -> Int { 1 }\n\
                   fn call(f: fn(Int) -> Int) -> Int { 1 }\nfn nat_pair(p: (Nat, Bool)) -> Int { 1 }\n\
                   fn nat_box(b: Box<Nat>) -> Int { 1 }\nfn row(r: Row) -> Int { 1 }\nfn any<T>(t: T) -> Int { 1 }\n\
                   fn open(x) { x }\nfn list<T>(xs: List<T>) -> Int { 1 }\nlet half = |n: Int| n / 2;\n\
                   let held: fn(String) -> Int = text;\n";
        let always = ["row", "any", "open"];
        let functions = [
            "int", "nat", "text", "ints", "nats", "texts", "pair", "nat_pair", "point", "boxed", "nat_box", "option",
            "call", "list", "half", "held",
        ];
        for (value, takes) in [
            ("let k = 3;\nk", &["int", "nat", "half"][..]),
            ("fn g(k: Int) -> Int { k", &["int", "half"]),
            ("fn g(k: Nat) -> Int { k", &["nat"]),
            ("\"a\"", &["text", "held"]),
            // The items are numbers of either kind until a call settles them.
            ("[1, 2]", &["ints", "nats", "list"]),
            ("[]", &["ints", "nats", "texts", "list"]),
            ("(1, true)", &["pair", "nat_pair"]),
            ("P { x: 1 }", &["point"]),
            ("Box { v: 1 }", &["boxed", "nat_box"]),
            ("Box { v: true }", &[]),
            ("E::A", &[]),
            ("[1].first()", &["option"]),
            ("(|x: Int| x)", &["call"]),
            ("(|x| x)", &["call"]),
            ("nope(1)", &functions),
        ] {
            let text = format!("{own}{value}.‸");
            let mut has = always.to_vec();
            has.extend(takes);
            let lacks: Vec<&str> = functions.into_iter().filter(|name| !takes.contains(name)).collect();
            offers(Language::Redextape, &text, &has, &lacks);
        }
        // A type parameter hides a declared type of its name.
        let nested = "struct P { x: Int }\nfn f<P>(p: P) { fn g(q: P) { 1 }\n1.‸ }";
        offers(Language::Redextape, nested, &["g", "f"], &[]);
        // Nor does a type the checker refuses say what the function takes.
        let refused = "struct Box<T> { v: T }\nfn bare(b: Box) -> Int { 1 }\n1.‸";
        offers(Language::Redextape, refused, &["bare"], &[]);
    }

    /// The checker makes an untyped parameter a number where arithmetic or a comparison leaves it open, and a list where
    /// `map` is called on it, both after the call being written: until then it can be anything its other uses take. That
    /// is any type for `==`, a number or a `String` for `+` and `sort`, and a `Char` as well for `<` and `contains`.
    #[test]
    fn a_parameter_the_checker_only_guesses_offers_the_functions_of_all_it_can_be() {
        let rxt = Language::Redextape;
        let own = "fn half(n: Nat) -> Nat { n / 2 }\nfn shout(s: String) -> String { s + \"!\" }\n\
                   fn code(c: Char) -> Nat { 1 }\nfn words(xs: List<String>) -> Nat { xs.len() }\n\
                   fn or_zero(o: Option<Int>) -> Int { o.unwrap_or(0) }\n\
                   fn same(o: Option<Int>) -> Option<Int> { o }\nfn named(o: Option<String>) -> Nat { 1 }\n";
        for (text, name, has, lacks) in [
            (
                "fn all(xs) { xs.map(|x| if x == 0 { 0 } else { x.‸ }) }\nall([4, 0])",
                "half",
                &["to_int"][..],
                &["shout"][..],
            ),
            ("fn fact(n) { if n < 2 { 1 } else { n * fact(n.‸) } }\nfact(4)", "half", &["to_int", "abs"], &["shout"]),
            ("fn f(n) { let m = n * n; m.‸ }\nf(1)", "half", &["to_int"], &["shout"]),
            ("fn pick(a, b) { if a == b { a } else { b.‸ } }\npick(\"a\", \"b\")", "shout", &["half", "chars"], &[]),
            ("fn last(a, xs) { if [a] == xs { 0 } else { xs.‸ } }\nlast(\"a\", [])", "words", &["sum"], &["shout"]),
            // A closure's is guessed at the end of the program, and not of a `fn`.
            ("let pick = |a, b| if a == b { a } else { b.‸ };\n1", "shout", &["half", "chars"], &[]),
            (
                "fn least(a, b) { if a < b { a } else { b.‸ } }\nleast(\"a\", \"b\")",
                "shout",
                &["half", "code", "to_int", "chars"],
                &["words", "or_zero", "map", "unwrap_or"],
            ),
            (
                "fn both(a, b) { let c = a + b; a.‸ }\nboth(\"a\", \"b\")",
                "shout",
                &["half", "to_int", "chars"],
                &["code", "words", "map"],
            ),
            (
                "fn known(xs, w) { if w.‸ == \"a!\" { false } else { xs.contains(w) } }\nknown([\"a\"], \"a\")",
                "shout",
                &["half", "code", "abs"],
                &["words", "map"],
            ),
            (
                "fn known(xs, w) { if w.‸ == 0 { false } else { xs.contains(w) } }\nknown(['a'], 'a')",
                "code",
                &["half", "shout"],
                &["words"],
            ),
            (
                "fn known(xs, w) { if xs.‸ == 0 { false } else { xs.contains(w) } }\nknown([\"a\"], \"a\")",
                "words",
                &["sum", "join"],
                &["shout"],
            ),
            (
                "fn alone(a) { let b = a.‸; [a].sort() }\nalone(\"a\")",
                "shout",
                &["half", "abs"],
                &["code", "words", "map"],
            ),
            (
                "fn next(o) { if o.‸ == 0 { Option::None } else { o.map(|n| n + 1) } }\nnext(Option::Some(1))",
                "or_zero",
                &["unwrap_or", "sum", "len"],
                &["half", "shout", "words", "chars"],
            ),
            (
                "fn f(o, n) { if n == 0 { o } else { f(o.‸.map(|p| p + 1), n - 1) } }\nf(Option::Some(1), 2)",
                "same",
                &["or_zero", "unwrap_or", "len"],
                &[],
            ),
            ("fn least(a, b) { let c = a.‸; a.min(b) }\nleast(1, 2)", "half", &["abs"], &["shout", "code"]),
            ("fn total(xs) { let n = xs.‸; xs.sum() }\ntotal([1])", "sum", &["len"], &["words", "shout"]),
            (
                "fn sizes(o) { let n = o.‸; o.map(|s: String| s.len()) }\nsizes(Option::Some(\"a\"))",
                "named",
                &["words", "unwrap_or"],
                &["or_zero", "shout"],
            ),
        ] {
            let text = format!("{own}{text}");
            offers(rxt, &text, &[&[name], has].concat(), lacks);
            let called = text.replace('‸', &format!("{name}()"));
            let errors =
                crate::analyze(&called).diagnostics.into_iter().filter(|d| d.severity == crate::Severity::Error);
            assert_eq!(errors.collect::<Vec<_>>(), [], "{called}");
        }
        // Code after a `return` is checked last, and finds the default back in its place.
        let dead = crate::analyze("fn f(n) { let m = n + 1; m.nope(); return m; m && true }\nf(1)").diagnostics;
        let said: Vec<&str> = dead.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(said, ["unbound variable `nope`", "expected `Bool`, found `Int`"]);
        // Nor does noting a receiver report its type as too large.
        let pairs: String = (0..12).map(|i| format!("let v{} = (v{i}, v{i}); ", i + 1)).collect();
        let large = format!("fn f(v0) {{ {pairs}((v12, v12), (v12, v12)).nope(); 1 }}\n1");
        let said: Vec<String> = crate::analyze(&large).diagnostics.into_iter().map(|d| d.message).collect();
        assert_eq!(said, ["unbound variable `nope`"]);
        // Nothing is open that the program settles, that another use holds to less, or that is guessed above the cursor.
        for (text, has, lacks) in [
            (
                "fn g(n: Int) -> Int { n }\nfn f(n) { g(n); if n < 2 { 1 } else { n.‸ } }\nf(1)",
                &["abs", "g"][..],
                &["half", "shout", "to_int"][..],
            ),
            ("fn f(a, b) { let c = a < b; a.‸; a * b }\nf(1, 2)", &["abs", "half"], &["shout", "code"]),
            ("fn f(a, b) { let c = a < b; a.‸; for i in a..b { i; } }\nf(1, 2)", &["abs", "half"], &["shout", "code"]),
            // What `<` leaves `b` it leaves `a` too, which stands for both from `==` on.
            ("fn f(a, b, c) { let d = b < c; let e = a == b; a.‸ }\nf(1, 2, 3)", &["abs", "shout"], &["words"]),
            ("fn f(xs, w) { if xs.contains(w) { w.‸ } else { w } }\nf([1], 1)", &["abs", "half"], &["shout", "code"]),
            ("fn f(o) { let p = o.map(|n| n + 1); o.‸ }\nf([1])", &["sum", "len"], &["or_zero", "unwrap_or"]),
            // Items guessed above are settled as well.
            (
                "fn top(xs) { let ys = xs.sort(); ys.‸ }\ntop([3, 1])",
                &["sum", "len"],
                &["words", "join", "concat", "string"],
            ),
            // A number settled above stays one when a line below makes its variable the same as another.
            (
                "fn f(z, w) { [w].sort(); [w].‸; [z].sort(); z == w; 1 }\n1",
                &["sum", "len"],
                &["words", "join", "concat", "string"],
            ),
            // Items guessed below are still open, even if a call below them is refused.
            (
                "fn f(xs) { let a = xs.‸; let b = xs.sort(); b.nope(); 1 }\n1",
                &["words", "join", "concat", "string"],
                &["shout"],
            ),
            ("fn f(xs, w) { let a = w.‸; xs.contains(w); w.nope(); 1 }\n1", &["shout", "code"], &["words"]),
        ] {
            offers(rxt, &format!("{own}{text}"), has, lacks);
        }
    }

    /// What is put after the name leaves the lines below it in their place, so that a use there still types a receiver.
    #[test]
    fn an_unfinished_arm_is_ended_where_it_stands() {
        let arm = "fn g(n: Int) -> Int { n }\nfn f(x) { match 0 { 0 => x.‸\n_ => 2 };\ng(x) }\nf(1)";
        offers(Language::Redextape, arm, &["abs"], &["chars"]);
    }

    /// What an earlier construct left open, or closed once too often, is not taken for the cursor's.
    #[test]
    fn a_construct_before_the_cursor_hides_no_name() {
        let (rxt, c) = (Language::Redextape, Language::C);
        for (language, text, has) in [
            (c, "int f(int a) { if (a) return 1; else { return ‸", &["a"][..]),
            // A `?` with no `:`, and a `)` that closes nothing.
            (c, "int f(int a) { int b = a ? 1; if (b) { b = 2; } ‸", &["a"]),
            (c, "int f(int a) { a = (1)); ‸", &["a"]),
            // A `?` ends the value matched on, so the `{` opens the arms.
            (rxt, "fn f(o: Option<Int>, k: Int) -> Option<Int> { match o? { n if ‸", &["n", "k"]),
        ] {
            offers(language, text, has, &[]);
        }
    }

    /// A parameter or `let` whose written type is a function's is one a method call reaches.
    #[test]
    fn a_name_typed_as_a_function_is_offered_after_a_value() {
        let rxt = Language::Redextape;
        let text = "fn f(g: fn(Int) -> Int, k: Int, h: fn() -> Int) -> Int { k.‸ }";
        offers(rxt, text, &["g"], &["k", "h", "f"]);
        assert_eq!(item(rxt, text, "g").kind, ItemKind::Variable);
        offers(rxt, "let f = |g: fn(Int) -> Int, k: Int| k.‸;", &["g"], &["k"]);
        offers(rxt, "fn h(n: Int) -> Int { n }\nlet g: fn(Int) -> Int = h;\n1.‸", &["g", "h"], &[]);
    }

    #[test]
    fn an_own_option_replaces_the_librarys() {
        let rxt = Language::Redextape;
        let own = "enum Option { Nothing }\n";
        assert_eq!(labels(rxt, &format!("{own}let o = Option::‸;")), ["Nothing"]);
        assert_eq!(labels(rxt, "let o = Option::‸;"), ["None", "Some"]);
        assert_eq!(
            item(rxt, "‸", "Option").doc.as_deref(),
            Some("A value that may be missing: `None`, or `Some` of it.")
        );
        assert_eq!(item(rxt, &format!("{own}‸"), "Option").doc, None);
        // Nor is a method offered whose type mentions the library's, as a call of one is refused.
        offers(rxt, &format!("{own}[1].‸"), &["len", "map"], &["first", "find"]);
        offers(rxt, &format!("{own}let o = Option::Nothing;\no.‸"), &["cons"], &["unwrap_or", "is_some"]);
        let ml = "type option = Nothing\nlet main = ";
        offers(Language::Ml, &format!("{ml}‸"), &["Nothing"], &["Some", "None"]);
        offers(Language::Ml, &format!("{ml}List.‸"), &["map"], &["find_opt"]);
    }

    /// Paths, and the variants of a type in a pattern, whose start is left out.
    #[test]
    fn a_path_offers_its_types_variants() {
        let rxt = Language::Redextape;
        let shape = "enum Shape { Sq(Int), Dot }\nstruct P { x: Int }\nfn area(s: Shape) -> Int { ";
        let sq = item(rxt, &format!("{shape}Shape::‸ }}"), "Sq");
        assert_eq!((sq.kind, sq.detail.as_deref()), (ItemKind::EnumMember, Some("Shape::Sq : (Int) -> Shape")));
        assert_eq!(labels(rxt, &format!("{shape}match s {{ Shape::‸ => 1, _ => 2 }} }}")), ["Sq", "Dot"]);
        assert_eq!(labels(rxt, &format!("{shape}match s {{ Shape::‸\n}}")), ["Sq", "Dot"]);
        assert_eq!(ask(rxt, &format!("{shape}match s {{ ‸::Sq(n) => n, _ => 2 }} }}")), None);
        assert_eq!(ask(rxt, &format!("{shape}P::‸ }}")), None);
        assert_eq!(ask(rxt, &format!("{shape}Nope::‸ }}")), None);
        // Before the `::` only an `enum` can stand, whatever else has its name.
        assert_eq!(labels(rxt, &format!("{shape}‸::Sq(1) }}")), ["Shape", "Option"]);
        let hidden = item(rxt, "enum Rose { Red }\nfn f(Rose: Int) { ‸::Red }", "Rose");
        assert_eq!((hidden.kind, hidden.detail.as_deref()), (ItemKind::Enum, Some("enum Rose")));
        assert_eq!(item(rxt, &format!("{shape}‸ }}"), "Shape").kind, ItemKind::Enum);
        assert_eq!(item(rxt, &format!("{shape}‸ }}"), "P").kind, ItemKind::Struct);
    }

    /// Each language lists what it can use and nothing it would refuse.
    #[test]
    fn each_language_offers_what_it_can_use() {
        let c = "enum kind { ROUND, FLAT }; typedef enum { ON } state; struct tag { int v; };\n\
                 typedef struct { int w; } box; typedef nat count;\nint main() { return ‸; }";
        offers(
            Language::C,
            c,
            &[
                "ROUND", "FLAT", "ON", "state", "box", "count", "main", "length", "nil", "cons", "head", "tail",
                "is_empty",
            ],
            &["kind", "tag", "chars", "string", "code", "sizeof", "void", "w", "fst", "Option"],
        );
        let kind_of = |name| item(Language::C, c, name).kind;
        assert_eq!(
            ["ROUND", "state", "box", "count"].map(kind_of),
            [ItemKind::EnumMember, ItemKind::Struct, ItemKind::Struct, ItemKind::Struct]
        );
        // Each builtin type word is a keyword there, and only that.
        assert_eq!(["char", "int", "nat"].map(kind_of), [ItemKind::Keyword; 3]);
        assert_eq!(item(Language::C, c, "length").detail.as_deref(), Some("int length(list<t0>)"));

        let ml = "type shape = Sq of int | Dot\ntype point = { x : int }\nlet main = ‸\n";
        let modules = ["List", "Option", "String"];
        offers(Language::Ml, ml, &modules, &["cons", "assert", "shape", "point", "x", "map", "main"]);
        offers(Language::Ml, ml, &["Sq", "Dot", "Some", "None", "fst", "snd", "head", "chars"], &[]);
        assert_eq!(item(Language::Ml, ml, "Sq").detail.as_deref(), Some("Sq of int"));
        // A `let` with parameters is a function, as hover titles it.
        let sugar = item(Language::Ml, "let f x = x\nlet main = ‸\n", "f");
        assert_eq!((sugar.kind, sugar.detail.as_deref()), (ItemKind::Function, Some("let f")));
        assert_eq!(modules.map(|m| item(Language::Ml, ml, m).kind), [ItemKind::Module; 3]);
        // A constructor declared below is not known yet.
        offers(Language::Ml, "let f x = ‸\ntype late = Late\nlet main = 1\n", &["x"], &["Late"]);
        let map = item(Language::Ml, "let main = List.‸", "map");
        assert_eq!(map.detail.as_deref(), Some("List.map : ('a -> 'b) -> 'a list -> 'b list"));
        assert_eq!(map.doc.as_deref(), Some("The list of the function applied to each item."));
        assert_eq!(ask(Language::Ml, "type m = Mod\nlet main = Mod.‸"), None, "no library module has this name");

        let head = item(Language::Redextape, "‸", "head");
        assert_eq!(head.detail.as_deref(), Some("head : (List<t0>) -> t0"));
        assert_eq!(head.doc.as_deref(), Some("The first element. Faults on an empty list."));
        assert_eq!(item(Language::Redextape, "‸", "nil").kind, ItemKind::Variable);
    }

    /// The words in a lexer's keyword match, read from its text: each quoted word before a `=>` from `head`
    /// to the first arm that names none.
    fn words_in(lexer: &'static str, head: &str) -> Vec<&'static str> {
        let table = lexer.split_once(head).expect("the lexer's table").1.split_once("\n        _ ").expect("its end").0;
        let arms = table.lines().filter_map(|line| line.split_once("=>"));
        arms.flat_map(|(words, _)| words.split('"').skip(1).step_by(2)).collect()
    }

    #[test]
    fn keyword_lists_match_the_lexers() {
        let rxt = words_in(include_str!("lexer.rs"), "\npub(crate) fn keyword_kind(");
        assert_eq!(keywords(Language::Redextape), rxt);
        let mut c = words_in(include_str!("frontend/c/lexer.rs"), "\nfn word(");
        c.retain(|word| *word != "void");
        assert_eq!(keywords(Language::C), c);
        assert_eq!(keywords(Language::Ml), words_in(include_str!("frontend/ml/lexer.rs"), "\nfn keyword("));
        assert!(rxt.contains(&"struct") && rxt.contains(&"fn"), "the first and the last arm are read: {rxt:?}");
    }

    #[test]
    fn no_items_in_comments_strings_and_numbers() {
        let (rxt, c, ml) = (Language::Redextape, Language::C, Language::Ml);
        for (language, text) in [
            (rxt, "let a = 1; // a‸\na"),
            (rxt, "// ‸"),
            (rxt, "let a = \"a‸\";\na"),
            (rxt, "let a = \"a‸"),
            (rxt, "let a = 'a‸';\na"),
            (rxt, "let a = 12‸;\na"),
            (rxt, "let a = 1‸2;\na"),
            (rxt, "let a = 12a‸;\na"),
            (rxt, "let a = (1, 2);\na.0‸"),
            (rxt, "let a = \"b\"‸;\na"),
            (rxt, "let a = $‸;\na"),
            (c, "int main() { return 1; /* m‸ */ }"),
            (c, "int main() { return 1; /* m‸"),
            (c, "#include m‸\nint main() { return 1; }"),
            (c, "int main() { return 12‸; }"),
            (c, "int main() { return 1.‸; }"),
            (c, "int main() { return length(\"m‸\"); }"),
            (ml, "let main = 1 (* m‸ *)"),
            (ml, "let main = 1 (* m‸"),
            (ml, "let main = 1‸"),
            (ml, "let main = 1.‸"),
            (ml, "let main = \"m‸\""),
            (ml, "let main = 'm‸'"),
        ] {
            assert_eq!(ask(language, text), None, "{text:?}");
        }
        // Right after a comment, and at a name that holds digits, a name can stand.
        offers(rxt, "let a = 1;\n// a\n‸", &["a"], &[]);
        offers(c, "int main() { return /* m */‸; }", &["main"], &[]);
        offers(rxt, "let a1 = 1;\na1‸", &["a1"], &[]);
        // An rxML name may hold a prime, which also starts a character.
        for text in ["let f x' = x'‸", "let f x' = x‸'", "let f x' = x'‸ + 1"] {
            offers(ml, text, &["x'"], &["f"]);
        }
    }

    /// Positions left out by name, and those where the parser reads on from an error as if a name could stand.
    #[test]
    fn no_items_where_nothing_can_be_placed() {
        let (rxt, c, ml) = (Language::Redextape, Language::C, Language::Ml);
        for (language, text) in [
            // Written types.
            (rxt, "fn f(x: ‸) -> Int { 1 }"),
            (rxt, "fn f(x: Int) -> ‸ { 1 }"),
            (rxt, "let x: ‸ = 1;"),
            (c, "int main() { list<‸> a = {}; return 1; }"),
            (c, "struct ‸ p; int main() { return 1; }"),
            (ml, "let f (x : ‸) = x\nlet main = 1"),
            (ml, "type t = A of ‸\nlet main = 1"),
            // A label is a field's name, though the parser reads a lone one as the variable of that name too.
            (rxt, "struct P { x: Int }\nlet x = 1;\nP { ‸ }"),
            (rxt, "struct P { x: Int }\nlet x = 1;\nP { x: 1, ‸"),
            (rxt, "struct P { x: Int }\nlet P { ‸ } = P { x: 1 };\n1"),
            (ml, "type p = { x : int; y : int }\nlet main = { x = 0; ‸ }"),
            (ml, "type p = { x : int; y : int }\nlet main = { x = 0; ‸"),
            (c, "struct p { int x; }; int main() { struct p a = {.‸ = 1}; return 1; }"),
            // The start of a pattern, and an enumerator after `case`.
            (rxt, "match 1 { ‸ => 1, _ => 2 }"),
            (ml, "let main = match 1 with ‸ -> 1"),
            (c, "enum e { A }; int main() { switch (A) { case ‸: return 1; default: return 2; } }"),
            // Names being declared.
            (rxt, "let ‸"),
            (rxt, "fn ‸"),
            (rxt, "let f = |‸| 1;"),
            (rxt, "for ‸ in 0..3 { }"),
            (c, "int ‸"),
            (ml, "let ‸"),
            // After a whole expression no other can start.
            (rxt, "fn f(x: Int) -> Int { f(x) ‸ }"),
            (rxt, "let a = 1 ‸;"),
            (c, "int main() { return 1 ‸; }"),
            // The top level of rxC and rxML holds declarations alone.
            (c, "‸"),
            (ml, "‸"),
        ] {
            assert_eq!(ask(language, text), None, "{text:?}");
        }
        // The record of `{ r with … }` starts where a label does, so the names it may be are offered there.
        offers(ml, "type p = { x : int }\nlet f r = { ‸\nlet main = 1", &["r"], &[]);
    }

    /// A loop's label is the author's to choose and an exit's names no value, so neither is offered, nor is
    /// anything offered in its place; what an exit carries is an expression.
    #[test]
    fn a_loops_label_is_no_name_of_a_value() {
        let rxt = Language::Redextape;
        for text in [
            "'‸: loop { break 1; }",
            "'ou‸: loop { break 1; }",
            "'out: loop { break 'ou‸; }",
            "'out: loop { continue '‸; }",
        ] {
            assert_eq!(ask(rxt, text), None, "{text:?}");
        }
        let text = "let mut n = 0;\nlet r = 'out: loop { n += 1; loop { break 'out ‸; } };\nr";
        offers(rxt, text, &["n"], &["out", "'out", "r"]);
        offers(rxt, "let n = 3;\n'out: for i in 0..n { for j in 0..‸", &["i", "n"], &["j", "out"]);
    }

    /// An alias names a type, which no expression starts with, and a value of one is a value of its target.
    #[test]
    fn an_alias_is_offered_as_no_value_and_its_values_as_their_targets() {
        let rxt = Language::Redextape;
        let own = "struct P { x: Int }\ntype Q = P;\ntype Nums = List<Int>;\n";
        offers(rxt, &format!("{own}fn f(xs: Nums) {{ xs.‸ }}"), &["map", "sum", "contains"], &["unwrap_or", "join"]);
        offers(rxt, &format!("{own}fn f(q: Q) -> Int {{ q.‸ }}"), &["x"], &["map", "y"]);
        offers(rxt, &format!("{own}‸"), &["P"], &["Q", "Nums"]);
        for text in ["type ‸ = Int;", "type ‸", "type T = ‸;", "type T = List<‸>;\n1"] {
            assert_eq!(ask(rxt, text), None, "{text:?}");
        }
        // `type` reads as a name where no alias starts.
        offers(rxt, "let type = 1;\n‸", &["type"], &[]);
        let ml = "type p = { x : int }\ntype q = p\n";
        assert_eq!(labels(Language::Ml, &format!("{ml}let f (a : q) = a.‸\nlet main = 1\n")), ["x"]);
        offers(Language::Ml, &format!("{ml}let main = ‸\n"), &["List"], &["p", "q"]);
    }

    /// The names `@`, `let … else` and rxML's record patterns bind are in scope after them, and in no other
    /// place: an `else` block runs where the pattern bound nothing.
    #[test]
    fn a_patterns_names_are_offered_where_it_has_matched() {
        let (rxt, ml) = (Language::Redextape, Language::Ml);
        offers(rxt, "fn f(n: Int) -> Int { match n { m @ 1..=9 => ‸, k => k } }", &["m", "n"], &["k"]);
        offers(rxt, "let w @ (a, b) = (1, 2);\n‸", &["w", "a", "b"], &[]);
        let f = "fn f(o: Option<Int>, d: Int) -> Int {\n  let Option::Some(x) = ";
        offers(rxt, &format!("{f}‸ else {{ return d; }};\n  x\n}}"), &["o", "d"], &["x"]);
        offers(rxt, &format!("{f}‸\n"), &["o", "d"], &["x"]);
        offers(rxt, &format!("{f}o else {{ return ‸; }};\n  x\n}}"), &["o", "d"], &["x"]);
        offers(rxt, &format!("{f}o else {{ ‸"), &["o", "d", "return"], &["x"]);
        offers(rxt, &format!("{f}o else {{ return d; }};\n  ‸\n}}"), &["x", "o", "d"], &[]);
        assert_eq!(labels(rxt, "let Option::‸(x) = [1].first() else { panic(\"\") };\nx"), ["None", "Some"]);
        let p = "type p = { x : int; y : int }\n";
        offers(ml, &format!("{p}let f {{ x; y = b }} = ‸\nlet main = 1\n"), &["x", "b"], &["y"]);
        for (language, text) in [
            (rxt, "let ‸ @ (a, b) = (1, 2);\na".to_string()),
            (rxt, "let w @ ‸ = (1, 2);\nw".to_string()),
            (rxt, "match 1 { m @ ‸ => 1, _ => 2 }".to_string()),
            (rxt, "match 1 { 1..=‸ => 1, _ => 2 }".to_string()),
            (rxt, "match 1 { 1..=9‸ => 1, _ => 2 }".to_string()),
            (ml, format!("{p}let f {{ ‸ }} = 1\nlet main = 1\n")),
            (ml, format!("{p}let f {{ x = ‸ }} = 1\nlet main = 1\n")),
            (ml, format!("{p}let f {{ x; ‸ }} = 1\nlet main = 1\n")),
        ] {
            assert_eq!(ask(language, &text), None, "{text:?}");
        }
    }

    /// A `?` gives its receiver the type inside the `Option`, and an rxML annotation the type it writes.
    #[test]
    fn a_question_mark_and_an_annotation_type_a_receiver() {
        let (rxt, ml) = (Language::Redextape, Language::Ml);
        let f = "fn f(xs: List<Int>) -> Option<Int> { ";
        offers(rxt, &format!("{f}let n = xs.first()?.‸; Option::Some(1) }}"), &["abs", "max"], &["unwrap_or", "len"]);
        offers(rxt, &format!("{f}let n = xs.first().‸?; Option::Some(1) }}"), &["map", "and_then"], &["abs", "len"]);
        offers(rxt, &format!("{f}let n = ‸?; Option::Some(n) }}"), &["xs", "f"], &["n"]);
        let p = "type p = { x : int; y : int }\ntype q = { z : int }\n";
        assert_eq!(labels(ml, &format!("{p}let f a = (a : p).‸\nlet main = 1\n")), ["x", "y"]);
        offers(ml, &format!("{p}let f a = (‸ : p)\nlet main = 1\n"), &["a"], &["x"]);
        assert_eq!(ask(ml, &format!("{p}let f a = (a : ‸)\nlet main = 1\n")), None);
    }

    /// Which methods are offered follows the receiver's type, one item a name.
    #[test]
    fn methods_are_offered_by_the_receivers_type() {
        let rxt = Language::Redextape;
        offers(rxt, "[1].‸", &["flat_map", "enumerate", "sort_by", "contains", "sort"], &["join", "min", "split"]);
        offers(rxt, "[\"a\"].‸", &["join", "sort", "contains"], &["sum", "split"]);
        offers(rxt, "['a'].‸", &["contains", "sort_by"], &["sort", "sum", "join"]);
        offers(rxt, "[true].‸", &["sort_by"], &["sort", "contains"]);
        offers(rxt, "1.‸", &["min", "max"], &["contains", "sort_by"]);
        offers(rxt, "\"a\".‸", &["split", "starts_with", "trim_ascii"], &["contains", "join", "sort"]);
        let own = "enum Option { Nothing }\n";
        offers(rxt, &format!("{own}[1].‸"), &["map", "contains"], &["first"]);
        let detail = |text: &str, name| item(rxt, text, name).detail.unwrap();
        assert_eq!(detail("[1].‸", "map"), "List::map : (List<t0>, (t0) -> t1) -> List<t1>");
        assert_eq!(detail("[1].first().‸", "map"), "Option::map : (Option<t0>, (t0) -> t1) -> Option<t1>");
        assert_eq!(detail("[\"a\"].‸", "contains"), "List<String>::contains : (List<String>, String) -> Bool");
        assert_eq!(detail("fn f(xs) { xs.‸ }", "contains").lines().count(), 4);
        // A list `contains` settles is one of strings before the cursor as after it.
        offers(rxt, "fn f(xs) { let n = xs.‸; xs.contains(\"a\") }", &["join"], &["sum"]);
    }

    /// What is half written is closed for the parser, whatever it is and however deep: at the end of a file, and
    /// with another item below it where the next one is found without the rest of this one.
    #[test]
    fn a_half_written_construct_offers_its_names() {
        let (rxt, c, ml) = (Language::Redextape, Language::C, Language::Ml);
        let own = |language| match language {
            Language::Redextape => {
                ("struct P { x: Int }\nfn f(n: Int, p: P) -> Int {\n  ", "\nfn after() -> Int { 1 }\n")
            }
            Language::C => ("struct p { int x; };\nint f(int n, struct p p) {\n  ", ""),
            Language::Ml => ("type p = { x : int }\nlet f n (p : p) =\n  ", "\nlet after = 1\n"),
        };
        for (language, texts) in [
            (
                rxt,
                &[
                    "match ‸",
                    "match n { 1 => ‸",
                    "match n { 1 => 2, k if ‸",
                    "match n { 1 => { ‸",
                    "match n { 1 => 2, _ => match ‸",
                    "P { x: ‸",
                    "let q = P { x: ‸",
                    "f(1, P { x: if ‸",
                    "[1].map(|a| {\n    ‸",
                    "[1].map(|a| if ‸",
                    "[1].map(|a| match ‸",
                    "({ ‸",
                    "f(if ‸",
                    "[if n > ‸",
                    "[if n > 1 { ‸",
                    "[if n > 1 { 1 } else { ‸",
                    "[if n > 1 { 1 } else if ‸",
                    "let k = (if ‸",
                    "for P { x } in [‸",
                    "while let P { x } = ‸",
                    "for i in 0..3 { if i == ‸",
                    "f(f(f(f(f(f(f(f(f(f(f(f(‸",
                ][..],
            ),
            (
                c,
                &[
                    "‸",
                    "int k = ‸",
                    "do {\n    n = ‸",
                    "do ‸",
                    "do { n--; } while (‸",
                    "list<int> xs = {‸",
                    "struct p r = {.x = ‸",
                    "list<struct p> ps = {{.x = 1}, {.x = ‸",
                    "for (int i = ‸",
                    "for (int i = 0; ‸",
                    "for (int i = 0; i < 3; ‸",
                    "return n > 1 ? ‸",
                    "return n > 1 ? 1 : ‸",
                    "return f(n > 1 ? ‸",
                    "return n > 1 ? n > 2 ? ‸",
                    "if (‸",
                    "if (n) ‸",
                    "if (n) return ‸",
                    "if (n) { n--; } else ‸",
                    "switch (‸",
                    "switch (n) { case 1: return ‸",
                    "switch (n) { case 1: n--; ‸",
                    "while (n) { while (n) { f(1, ‸",
                ][..],
            ),
            (
                ml,
                &[
                    "(if ‸",
                    "(if n > 1 then ‸",
                    "(if n > 1 then (if ‸",
                    "(if n > 1 then 1 else ‸",
                    "(let k = ‸",
                    "(let k = 1 in ‸",
                    "(let rec g a = 1 and h b = ‸",
                    "(match ‸",
                    "(match n with 1 -> ‸",
                    "(match n with k when ‸",
                    "(match n with 1 -> 2 | k when ‸",
                    "(match n with 1 -> 2 | _ -> match ‸",
                    "[if ‸",
                    "[1; if n > 1 then ‸",
                    "{ x = ‸",
                    "{ p with x = ‸",
                    "List.map (fun x -> ‸",
                    "List.map (fun x -> if x > ‸",
                    "List.map (fun x -> let y = ‸",
                    "List.map (function 1 -> ‸",
                    "let g = fun x -> (x, ‸",
                ][..],
            ),
        ] {
            let (head, after) = own(language);
            for text in texts {
                let text = format!("{head}{text}");
                offers(language, &text, &["n", "p"], &["after"]);
                offers(language, &format!("{text}{after}"), &["n", "p"], &[]);
                // And the same after a value, whose type the ending may not change.
                offers(language, &text.replace('‸', "p.‸"), &["x"], &["n"]);
            }
        }
    }

    /// An item right after the cursor, with nothing to part the two yet, does not hide what is declared further down.
    #[test]
    fn an_item_after_the_cursor_hides_no_later_function() {
        for body in ["‸\n  { let a = n; a }", "n + ‸\n  { n }", "f(‸ f(2))", "[‸\n  f(2)]"] {
            let text = format!("fn f(n: Int) -> Int {{ {body} }}\nfn late() -> Int {{ 1 }}");
            offers(Language::Redextape, &text, &["n", "late"], &[]);
        }
    }

    const TYPED_RXT: &str = "\
struct⟦ P { x: Int ⟧}
enum⟦ E { A(Int), B ⟧}
fn⟦ f(p: P, e: E) -> Int ⟧{
    let⟦ mut n ⟧= match e⟦ { E:⟧:A⟦(k) if⟧ k⟦ ⟧> ⟦1 =⟧> k⟦, E:⟧:B⟦ =⟧> p.x⟦ }⟧;
    for⟦ i in⟧ [⟦1⟧, n⟦] ⟧{
        if i⟦ =⟧= n⟦ ⟧{ n⟦ ⟧+= f(P⟦ { x⟧: i⟦ }⟧, e⟦)⟧; } else⟦ ⟧{ return n; }
    }
    [⟦1⟧, ⟦2]⟧.map(⟦|a⟧| a⟦ ⟧+ n⟦)⟧.sum(⟦) ⟧/⟦/ done
⟧}
f(P⟦ { x⟧: ⟦1 }⟧, E⟦:⟧:B⟦)
⟧";

    const TYPED_RXC: &str = "\
⟦struct p { int x; };
enum e { A, B };
int f(struct p a, int n) ⟧{
    list⟦<int> xs ⟧= {⟦1⟧, n⟦}⟧;
    struct⟦ p b ⟧= ⟦{.x ⟧= a.x⟦}⟧;
    for⟦ ⟧(int⟦ i ⟧= ⟦0⟧; i⟦ ⟧< n; i+⟦+⟧) { n⟦ ⟧+= head(xs⟦)⟧; }
    do { n-⟦-⟧; ⟦} while ⟧(n⟦ ⟧> ⟦9)⟧;
    if⟦ ⟧(n⟦ =⟧= A) return b.x; else n⟦ ⟧= ⟦2⟧;
    switch⟦ ⟧(n⟦) { case A⟧: return ⟦1⟧; default: return n⟦ ⟧? ⟦'b' ⟧: ⟦3⟧; }
⟦}
int main() ⟧{ return f((struct⟦ p){.x ⟧= ⟦1}⟧, ⟦2)⟧; ⟦}
⟧";

    const TYPED_RXML: &str = "\
⟦type p = { x : int }
type t = A of int | B
let rec f (r : p) t ⟧=
  let⟦ n ⟧= (match t with⟦ A k when⟧ k > ⟦1⟧ -> k ⟦| _ -⟧> r.x) in
  if n > ⟦9⟧ then List.length [n; ⟦1⟧] else (fun⟦ a -⟧> a + n) ⟦2⟧
let⟦ main ⟧= f { x⟦ ⟧= ⟦1⟧ } (A ⟦2⟧) (⟦* done *⟧)
";

    /// A program of each language as it is typed: the stretches in brackets `⟦⟧` are those after whose
    /// characters nothing is offered. They are names being declared, written types, patterns, labels, literals,
    /// comments, operators half written, and what stands after a whole expression.
    #[test]
    fn nothing_is_offered_only_in_these_stretches_of_a_program_being_typed() {
        let mut wrong = Vec::new();
        for (language, shown) in
            [(Language::Redextape, TYPED_RXT), (Language::C, TYPED_RXC), (Language::Ml, TYPED_RXML)]
        {
            let src = shown.replace(['⟦', '⟧'], "");
            let mut got = String::new();
            let mut silent = false;
            for (i, ch) in src.char_indices() {
                let end = i + ch.len_utf8();
                let is_silent = source(language, &src[..end], end).is_none();
                if is_silent != silent {
                    got.push(if is_silent { '⟦' } else { '⟧' });
                    silent = is_silent;
                }
                got.push(ch);
            }
            got.push_str(if silent { "⟧" } else { "" });
            if got != shown {
                wrong.push(got);
            }
        }
        assert!(wrong.is_empty(), "these stretches differ:\n{}", wrong.join("\n"));
    }

    /// An editor may ask anywhere, and at any stage of typing: no offset of a program, whole or cut short
    /// there, may panic, and no answer is empty or holds a label twice or a name source cannot write.
    #[test]
    fn every_offset_of_a_program_answers() {
        let programs = [
            (
                Language::Redextape,
                "type T = List<Int>;\nfn f(xs: T, o) -> Option<Int> {\n  let w @ [a, ..] = xs else { return Option::None; };\n  'l: loop { for n in w { if n > a { break 'l; } } }\n  match a { n @ 1..=9 => Option::Some(o?.max(n)), _ => o }\n}\n",
            ),
            (
                Language::Ml,
                "type p = { x : int; y : int }\ntype q = p * int\nlet f { x; y = b } = (x + b : int)\nlet g (r, { x; _ } : q) = r.x\nlet main = 1\n",
            ),
            (
                Language::Redextape,
                "struct P { x: Int }\nenum E { A(Int), B }\nfn f(p: P, s) { // é\n  let mut t = (p.x, \"é\");\n  for i in 0..3 { t.0 += i; }\n  match s { E::A(n) if n > 1 => [n], _ => [1, 2] }.map(|x| x.max(1))\n}\n",
            ),
            (
                Language::C,
                "typedef struct { int x; } p; enum e { A, B };\nint f(p a, list<int> xs) {\n  /* é */ int k = a.x;\n  for (int i = 0; i < 3; i++) { k += xs == {} ? 1 : f(a, {1, k}); }\n  switch (k) { case A: return 1; default: return 'b'; }\n}\nint main() { return 0; }\n",
            ),
            (
                Language::Ml,
                "type p = { x : int }\ntype 'a t = L | N of 'a\nlet rec f r = function\n  | L -> [r.x] (* é *)\n  | N y -> let z = { r with x = 1 } in List.map (fun a -> a + z.x) (f z y)\nlet main = f { x = 1 } L |> List.length\n",
            ),
        ];
        for (language, src) in programs {
            for offset in 0..=src.len() + 1 {
                let whole = source(language, src, offset);
                let short = src.get(..offset).and_then(|short| source(language, short, offset));
                for items in [whole, short].into_iter().flatten() {
                    let labels: HashSet<&str> = items.iter().map(|item| item.label.as_str()).collect();
                    assert_eq!(labels.len(), items.len(), "{language:?} at {offset}");
                    let word = |l: &str| l.chars().all(|c| c == '_' || c.is_ascii_alphanumeric());
                    assert!(
                        !labels.is_empty() && labels.iter().all(|l| word(l)),
                        "{language:?} at {offset}: {labels:?}"
                    );
                }
            }
        }
    }
}
