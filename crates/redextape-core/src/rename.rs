//! Renaming a name everywhere it is written in one document, for each text form that has a name index.
//!
//! **A RENAME NEVER CHANGES WHAT THE FILE MEANS.** Whether a new name is free is not a question the index
//! answers alone: a method call reaches a library function nothing in the file defines, and one capture
//! changes a use while every name stays bound. So `Form::rename` makes its edits on a copy, reads the
//! copy back, and answers only if each name there refers to what it did and no error is new.
//!
//! **AN ERROR HIDES WHAT THE CHECKER WOULD SAY NEXT.** It asks nothing of a type that a mistake left unknown, and
//! reads no more of some code once it refuses it, so in a file with an error the copy shows only part of what a rename
//! breaks. With a parse error nothing is renamed. With any other, a name is renamed only when each place that writes it
//! is one of its known uses, and only to a name the file does not write. The renamed file is then the old one with
//! another word for that name. The mistakes that can make one name of two have no end, so no place is left out for its
//! kind: `let x = p.x` waits as well (`Form::hidden_uses`).
//!
//! **A RECORD FIELD WRITTEN AS ITS NAME ALONE IS TWO NAMES AT ONE SPAN**, a label and a variable, and the
//! index holds the variable. Every such field spelled like the old name is written out first, `x` as
//! `x: x`, so that each of the two has a span of its own to replace and to compare.
//!
//! The words are core's, as hover's are: a refusal is the message an editor shows, and `redextape-lsp`
//! decides nothing about it.

use std::collections::HashSet;

use crate::analysis::{self, TokenClass};
use crate::ast::{Stmt, Variant};
use crate::binder::{self, Reading};
use crate::diagnostic::{Diagnostic, Severity};
use crate::hover;
use crate::language::{Currying, Language, Options, ParseFor};
use crate::library;
use crate::nav::{DefKind, NameIndex, Occurrence};
use crate::span::Span;
use crate::tm;
use crate::tm::build::OVERFLOW_STATE;
use crate::ty::HEADER_TYPE_NAMES;

/// A text form whose names can be renamed. `.rxlambda` is none: its index does not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Source in one of the languages. The options are the ones the caller's diagnostics are read with, so
    /// that the errors a rename may not add are the errors its reader sees.
    Source(Language, Options),
    /// A char machine's file or a symbolic one's, whose only names are its states'.
    Tm,
    Rxm,
}

/// One replacement: `text` for what stands at `span`. `Form::rename`'s are in source order and apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

impl Form {
    /// The span of the name at `offset`, when it can be renamed. `None` when no name is there.
    ///
    /// `nav` is the caller's index of `src`, as `hover`'s is.
    ///
    /// # Errors
    ///
    /// Why this name cannot be renamed, whatever the new one is.
    pub fn prepare(self, src: &str, nav: &NameIndex, offset: usize) -> Result<Option<Span>, String> {
        let Some(at) = self.settled(src, nav, offset)? else { return Ok(None) };
        // What refuses a name used nowhere refuses every name, as the program's need of a `main` does. It keeps the
        // old one's start, since a `goto(a` can take no name without the `(`.
        let old = text(src, at);
        let unused = (0..=src.len()).map(|n| format!("{old}_{n}")).find(|name| !src.contains(name.as_str()));
        if let Some(unused) = unused {
            // A message with the stand-in would show a name nobody wrote.
            self.checked(src, at, &unused).map_err(|refusal| {
                if refusal.contains(&unused) {
                    format!("any new name for `{old}` would break the file")
                } else {
                    refusal
                }
            })?;
        }
        Ok(Some(at))
    }

    /// The edits that rename the name at `offset` to `new`, none of them when it has that name already.
    /// `None` when no name is there.
    ///
    /// # Errors
    ///
    /// Why the rename is refused: `prepare`'s reasons, or what `new` would break.
    pub fn rename(self, src: &str, nav: &NameIndex, offset: usize, new: &str) -> Result<Option<Vec<Edit>>, String> {
        let Some(at) = self.settled(src, nav, offset)? else { return Ok(None) };
        let old = text(src, at);
        if new == old {
            return Ok(Some(Vec::new()));
        }
        if new.is_empty() {
            return Err("a name cannot be empty".to_string());
        }
        self.keeps_overflow(new)?;
        let checked = if self.can_write(old, new) {
            self.checked(src, at, new)
        } else {
            Err(format!("`{new}` cannot be used as a name here"))
        };
        checked.map_err(|reason| {
            let shown = shown(new);
            if shown == new { reason } else { reason.replace(new, &shown) }
        })
    }

    /// The span of the name at `offset`, once everything that does not depend on the new name lets it be renamed.
    fn settled(self, src: &str, nav: &NameIndex, offset: usize) -> Result<Option<Span>, String> {
        let Some((at, occurrence)) = nav.at(offset) else { return self.unindexed(src, offset) };
        let span = occurrence.span;
        let name = text(src, span);
        let Some(definition) = nav.definition_of(at) else {
            if self.has(src, occurrence) {
                return Err(format!("`{name}` is not defined in this file"));
            }
            return Err(self.undefined(src, span));
        };
        if let Some(first) = self.parse_errors(src).first() {
            return Err(format!("fix this error before renaming: {}", first.message));
        }
        if !self.errors(src).is_empty() {
            self.hidden_uses(src, nav, definition)?;
        }
        self.keeps_overflow(name)?;
        Ok(Some(span))
    }

    /// Why a name at `offset` that the index leaves out cannot be renamed: an unknown type's or field's, or a refused
    /// declaration's. `None` when no name is there.
    fn unindexed(self, src: &str, offset: usize) -> Result<Option<Span>, String> {
        let Reading { unknown, refused, .. } = self.read(src).unwrap_or_default();
        let on = |spans: &[Span]| spans.iter().copied().find(|s| s.start <= offset && offset <= s.end);
        if let Some(span) = on(&unknown) {
            return Err(self.undefined(src, span));
        }
        let errors = self.parse_errors(src);
        // What the parser drops with its own error is not in the tree, as a repeated rxML constructor is not.
        let dropped = errors.iter().map(|error| error.span).filter(|span| self.is_name(text(src, *span)));
        let Some(span) = on(&refused).or(on(&dropped.collect::<Vec<_>>())) else { return Ok(None) };
        if let Some(first) = errors.first() {
            return Err(format!("fix this error before renaming: {}", first.message));
        }
        let name = text(src, span);
        Err(format!("fix this file's errors before renaming `{name}`: this declaration of it is refused"))
    }

    /// Why the name at `span`, which nothing in the file or the language defines, cannot be renamed. A mistake can be
    /// all that keeps its definition from being one.
    fn undefined(self, src: &str, span: Span) -> String {
        let name = text(src, span);
        if let Some(first) = self.parse_errors(src).first() {
            return format!("fix this error before renaming: {}", first.message);
        }
        if !self.errors(src).is_empty() {
            let Reading { index, refused, .. } = self.read(src).unwrap_or_default();
            let declared = index.definitions().map(|o| o.span).chain(refused).filter(|s| text(src, *s) == name);
            if let Some(other) = declared.min_by_key(|s| s.start) {
                return not_known(src, name, other);
            }
        }
        format!("`{name}` is not defined in this file")
    }

    /// The edits that rename the name at `at` to `new`, if the file then means what it did.
    fn checked(self, src: &str, at: Span, new: &str) -> Result<Option<Vec<Edit>>, String> {
        let old = text(src, at);
        // The shorthands, written out. The variable is the later half of the long form, so the name under the
        // cursor ends where whatever now stands there does.
        let written_out: Vec<Edit> = self
            .read(src)
            .unwrap_or_default()
            .shorthands
            .into_iter()
            .filter(|s| text(src, *s) == old)
            .map(|span| Edit { span, text: format!("{old}{}{old}", self.label_separator()) })
            .collect();
        let long = Shift::new(&written_out);
        let before = apply(src, &written_out);
        let Some(Reading { index: was, .. }) = self.read(&before) else { return Err(self.unread(&before)) };
        let cursor = long.offset(at.end) - old.len();
        let Some(definition) = was.at(cursor).and_then(|(i, _)| was.definition_of(i)) else { return Ok(None) };

        let uses = was.references_to(definition).map(|o| o.span);
        let mut spans: Vec<Span> = was.get(definition).map(|o| o.span).into_iter().chain(uses).collect();
        spans.sort_by_key(|s| s.start);
        let swaps: Vec<Edit> = spans.into_iter().map(|span| Edit { span, text: new.to_string() }).collect();
        let shift = Shift::new(&swaps);
        let after = apply(&before, &swaps);
        let Some(Reading { index: is, .. }) = self.read(&after) else { return Err(self.unread(&after)) };

        if let Some(span) = first_parting(&was, &is, &shift) {
            // A symbolic rule's `goto(a` without its `(` is no `goto`, so the parting is at a later name and only
            // the parser's reason is the true one.
            if self == Form::Tm
                && let Some(error) = self.parse_errors(&after).first()
            {
                return Err(would_add(&error.message));
            }
            return Err(format!(
                "`{}` on line {} would refer to something else",
                text(&after, span),
                line(&after, span)
            ));
        }
        // The file had no parse error, so any is new, also where a type error stood.
        if let Some(error) = self.parse_errors(&after).first() {
            return Err(would_add(&error.message));
        }
        let errors = self.errors(&before);
        if let Some(error) = first_new_error(&errors, self.errors(&after), &shift) {
            return Err(would_add(&error.message));
        }
        if !errors.is_empty()
            && let Some(other) = self.clash(&before, was.get(definition).and_then(Occurrence::def_kind), new)
        {
            return Err(format!(
                "fix this file's errors before renaming `{old}` to `{new}`: they can hide a clash with {other}"
            ));
        }
        Ok(Some(on_the_original(&written_out, &long, &swaps, &shift, &after)))
    }

    /// Refuse to rename `definition` in a file with an error while anything but its known uses has its name.
    ///
    /// **NO PLACE IS EXCUSED FOR WHAT IT IS.** A label, a field read, another function's parameter: some mistake makes
    /// each of them a use, as a parameter written on the wrong one of two functions does.
    fn hidden_uses(self, src: &str, nav: &NameIndex, definition: usize) -> Result<(), String> {
        let Some(defined) = nav.get(definition) else { return Ok(()) };
        let name = text(src, defined.span);
        let known: HashSet<Span> = nav.references_to(definition).chain([defined]).map(|o| o.span).collect();
        // One written as its name alone is a field's label too, and the rename leaves that label as it was.
        let labels: HashSet<Span> = self.read(src).unwrap_or_default().shorthands.into_iter().collect();
        let other = |span: &Span| !known.contains(span) || labels.contains(span);
        if let Some(other) = self.written(src, name).into_iter().find(other) {
            if known.contains(&other) {
                return Err(format!(
                    "fix this file's errors before renaming `{name}`: the `{name}` on line {} is a field's name too",
                    line(src, other)
                ));
            }
            return Err(not_known(src, name, other));
        }
        // The library writes these in no line of the file: `?` and methods use its `Option` without naming it, one the
        // file declares alike is the same type, and a pattern's `None` binds a name only until it is mended.
        let own = |t: &&library::Type| t.name() == name || variants(t).iter().any(|v| v.name == name);
        if let Some(ty) = self.library_types().iter().find(own).map(library::Type::name) {
            return Err(format!(
                "fix this file's errors before renaming `{name}`: they can hide a use of the library's `{ty}`"
            ));
        }
        Ok(())
    }

    /// Every place of `src` that writes `name` as a word, so in no comment or literal, in source order. In a machine's
    /// file only its states or labels are names, and an instruction spelled as one is none.
    fn written(self, src: &str, name: &str) -> Vec<Span> {
        let words: Vec<Span> = match self {
            Form::Source(language, _) => analysis::classify(language, src).into_iter().map(|(span, _)| span).collect(),
            Form::Tm | Form::Rxm => {
                let index = self.read(src).unwrap_or_default().index;
                (0..).map_while(|i| index.get(i)).map(|o| o.span).collect()
            }
        };
        words.into_iter().filter(|span| text(src, *span) == name).collect()
    }

    /// What a `definition` renamed to `new` may clash with once the errors of `src` are fixed: any name the file
    /// writes, or one of the language's that means something where such a definition stands.
    fn clash(self, src: &str, definition: Option<DefKind>, new: &str) -> Option<String> {
        if let Some(other) = self.written(src, new).first() {
            return Some(format!("the `{new}` on line {}", line(src, *other)));
        }
        let own = match definition {
            Some(
                DefKind::SumType | DefKind::RecordType | DefKind::IntConsts | DefKind::TypeAlias | DefKind::TypeParam,
            ) => HEADER_TYPE_NAMES.contains(&new) || self.library_types().iter().any(|t| t.name() == new),
            // A name bound to a value of an `enum` may not be one of its variants without fields.
            Some(DefKind::Let | DefKind::Param | DefKind::Pattern) => {
                self.library_types().iter().flat_map(variants).any(|v| v.name == new && v.fields.is_empty())
            }
            _ => false,
        };
        own.then(|| format!("the language's own `{new}`"))
    }

    /// Whether the language itself has what `mention`, which nothing in the file defines, names: a builtin, a library
    /// function, a method after a `.`, or a library type or its variant.
    fn has(self, src: &str, mention: &Occurrence) -> bool {
        let Form::Source(language, options) = self else { return false };
        let name = mention.name.as_str();
        let before = src.get(..mention.span.start).unwrap_or_default().trim_end();
        let is_variant_of = |t: &library::Type| variants(t).iter().any(|v| v.name == name);
        if let Some(path) = before.strip_suffix("::") {
            let ty = path.trim_end().rsplit(|c: char| !c.is_alphanumeric() && c != '_').next();
            return self.library_types().iter().any(|t| ty == Some(t.name()) && is_variant_of(t));
        }
        let library = library::of(language, options.currying == Currying::Curried);
        let method = before.ends_with('.') && !before.ends_with("..");
        hover::builtin(language, name).is_some()
            || if method { library.methods(name).next().is_some() } else { library.named(name).is_some() }
            || self.library_types().iter().any(|t| t.name() == name || language == Language::Ml && is_variant_of(t))
            || language == Language::Ml && ["fst", "snd"].contains(&name)
    }

    fn language(self) -> Option<Language> {
        match self {
            Form::Source(language, _) => Some(language),
            Form::Tm | Form::Rxm => None,
        }
    }

    fn library_types(self) -> &'static [library::Type] {
        match self {
            Form::Source(language, _) => library::types(language),
            Form::Tm | Form::Rxm => &[],
        }
    }

    /// `overflow` is the one state name a reader acts on: `is_overflow_guard` knows a char machine's overflow halt
    /// by it, and `is_overflow` a symbolic one's.
    fn keeps_overflow(self, name: &str) -> Result<(), String> {
        if self == Form::Tm && name == OVERFLOW_STATE {
            return Err(format!("the state name `{OVERFLOW_STATE}` tells the tools the machine overflowed"));
        }
        Ok(())
    }

    /// Whether `new` can stand where `old` does: one token of the same class in a source language, and in a
    /// listing a name its printer can write back.
    ///
    /// **`_` IS REFUSED BY NAME.** redextape and rxC read it as an identifier, and `let _ = 1; _ + 1` runs.
    ///
    /// rxML tells a variable, a constructor and a type variable apart by how each starts, and gives all
    /// three one class.
    fn can_write(self, old: &str, new: &str) -> bool {
        match self {
            Form::Tm => tm::machine::name_representable(new),
            Form::Rxm => tm::rxm::label_name_representable(new),
            Form::Source(language, _) => {
                let class = only_class(language, new);
                let start = |name: &str| (name.starts_with('\''), name.starts_with(|c: char| c.is_ascii_uppercase()));
                new != "_"
                    && class.is_some()
                    && class == only_class(language, old)
                    && (language != Language::Ml || start(new) == start(old))
            }
        }
    }

    /// Whether a source language reads `text` as one name.
    fn is_name(self, text: &str) -> bool {
        self.language().is_some_and(|language| only_class(language, text) == Some(TokenClass::Ident))
    }

    /// What stands between a record field's label and its value.
    fn label_separator(self) -> &'static str {
        match self {
            Form::Source(Language::Ml, _) => " = ",
            _ => ": ",
        }
    }

    /// The names of `src`. A machine's file has them all in its index.
    fn read(self, src: &str) -> Option<Reading> {
        match self {
            Form::Source(language, _) => binder::read(language, src),
            Form::Tm => Some(Reading { index: tm::parse_tm_file_nav(src).1, ..Reading::default() }),
            Form::Rxm => Some(Reading { index: tm::parse_rxm_nav(src).1, ..Reading::default() }),
        }
    }

    /// The errors that keep `src` from being read whole.
    fn parse_errors(self, src: &str) -> Vec<Diagnostic> {
        errors_of(match self {
            Form::Source(language, options) => language.parse_with(src, ParseFor::Run, options).1,
            Form::Tm => tm::parse_tm_file(src).diagnostics().to_vec(),
            Form::Rxm => tm::parse_rxm_full(src).diagnostics,
        })
    }

    /// Every error an editor shows on `src`: what `redextape-lsp`'s `Language::diagnostics_with` reports, less
    /// the warnings.
    fn errors(self, src: &str) -> Vec<Diagnostic> {
        errors_of(match self {
            Form::Source(language, options) => crate::diagnostics_with(language, options, src),
            Form::Tm => tm::parse_tm_file(src).diagnostics().to_vec(),
            Form::Rxm => {
                let (document, nav) = tm::parse_rxm_nav(src);
                let mut all = document.diagnostics;
                all.extend(tm::rxm_label_diagnostics(&nav));
                all
            }
        })
    }

    /// The refusal for a text the parser gave no tree for, as it does past its token cap: writing shorthands
    /// out adds tokens.
    fn unread(self, src: &str) -> String {
        would_add(self.errors(src).first().map_or("the file could not be read", |e| e.message.as_str()))
    }
}

fn would_add(message: &str) -> String {
    format!("this would add an error: {message}")
}

/// The refusal of a name while the file has an error and the one at `other`, spelled as it is, is no known use of it.
fn not_known(src: &str, name: &str, other: Span) -> String {
    let line = line(src, other);
    format!(
        "fix this file's errors before renaming `{name}`: the `{name}` on line {line} is not known to be the same one"
    )
}

/// `new` as a message writes it: it is whatever a client sent, of any length and with any character.
fn shown(new: &str) -> String {
    const LONGEST: usize = 60;
    let mut shown: String = new.chars().take(LONGEST).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if new.chars().nth(LONGEST).is_some() {
        shown.push('…');
    }
    shown
}

/// The variants of a library type.
fn variants(ty: &library::Type) -> &[Variant] {
    match &ty.stmt {
        Stmt::SumType { variants, .. } => variants,
        _ => &[],
    }
}

/// The line `span` starts on, from 1.
fn line(src: &str, span: Span) -> usize {
    src.get(..span.start).unwrap_or(src).matches('\n').count() + 1
}

fn errors_of(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect()
}

/// The text at `span`. Not `Occurrence::name`, which is core's spelling: `A` for rxML's `'a`.
fn text(src: &str, span: Span) -> &str {
    src.get(span.start..span.end).unwrap_or_default()
}

/// The class of `name`, when `language` reads all of it as one token.
fn only_class(language: Language, name: &str) -> Option<TokenClass> {
    match analysis::classify(language, name).as_slice() {
        &[(span, class)] if span == Span::new(0, name.len()) => Some(class),
        _ => None,
    }
}

/// `src` with `edits` made, which are in source order and apart.
fn apply(src: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(src.len());
    let mut done = 0;
    for edit in edits {
        out.push_str(src.get(done..edit.span.start).unwrap_or_default());
        out.push_str(&edit.text);
        done = edit.span.end;
    }
    out.push_str(src.get(done..).unwrap_or_default());
    out
}

/// Where a place in a text stands once edits are made to it.
///
/// It holds each edit's end beside what all the edits so far replace and write, so a lookup is a binary
/// search: a machine's `halt` can have an edit and an occurrence on every line.
struct Shift(Vec<(usize, usize, usize)>);

impl Shift {
    fn new(edits: &[Edit]) -> Self {
        let (mut replaced, mut written) = (0, 0);
        Shift(
            edits
                .iter()
                .map(|e| {
                    replaced += e.span.end - e.span.start;
                    written += e.text.len();
                    (e.span.end, replaced, written)
                })
                .collect(),
        )
    }

    /// An edit's start stays its start, and its end becomes the end of what it writes.
    fn offset(&self, offset: usize) -> usize {
        match self.0.partition_point(|&(end, ..)| end <= offset).checked_sub(1).and_then(|i| self.0.get(i)) {
            Some(&(_, replaced, written)) => offset - replaced + written,
            None => offset,
        }
    }

    fn span(&self, span: Span) -> Span {
        Span::new(self.offset(span.start), self.offset(span.end))
    }
}

/// Where the names of a renamed text first differ from what they were: a name at another place or of another
/// length, one that defines where it mentioned, or one that refers to another definition. The two indexes
/// are in source order, so where one holds a name the other lacks, it is the earlier of the pair. The
/// answer is a span of the renamed text.
///
/// **THE KIND OF A DEFINITION IS NOT COMPARED.** rxML's parser gives a parameter another once a pattern before it no
/// longer binds its name, and it is the same parameter.
fn first_parting(was: &NameIndex, is: &NameIndex, shift: &Shift) -> Option<Span> {
    let mut i = 0;
    loop {
        let (old, new) = match (was.get(i), is.get(i)) {
            (None, None) => return None,
            (Some(old), Some(new)) => (shift.span(old.span), new.span),
            (Some(old), None) => return Some(shift.span(old.span)),
            (None, Some(new)) => return Some(new.span),
        };
        if old != new || was.definition_of(i) != is.definition_of(i) {
            return Some(if new.start < old.start { new } else { old });
        }
        i += 1;
    }
}

/// The first of `after`'s errors that stands where none of `before`'s did. The words are not compared, since a
/// message can hold the name; `Form::clash` refuses the names that could put a new error in an old one's place.
fn first_new_error(before: &[Diagnostic], after: Vec<Diagnostic>, shift: &Shift) -> Option<Diagnostic> {
    let known: HashSet<Span> = before.iter().map(|error| shift.span(error.span)).collect();
    after.into_iter().find(|error| !known.contains(&error.span))
}

/// `swaps`, which are of the text with its shorthands written out, as edits of the text the editor has. A
/// swap inside a long form becomes the whole of it; a shorthand no swap touches stays one.
fn on_the_original(written_out: &[Edit], long: &Shift, swaps: &[Edit], shift: &Shift, after: &str) -> Vec<Edit> {
    let forms: Vec<Span> = written_out.iter().map(|e| long.span(e.span)).collect();
    // Every long form is longer than its shorthand by the same length.
    let growth = written_out.first().map_or(0, |e| e.text.len() - (e.span.end - e.span.start));
    swaps
        .iter()
        .map(|swap| {
            let k = forms.partition_point(|form| form.end <= swap.span.start);
            match (forms.get(k), written_out.get(k)) {
                (Some(form), Some(shorthand)) if form.start <= swap.span.start => {
                    Edit { span: shorthand.span, text: text(after, shift.span(*form)).to_string() }
                }
                _ => {
                    let back = k * growth;
                    Edit { span: Span::new(swap.span.start - back, swap.span.end - back), text: swap.text.clone() }
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::RxmForm;
    use crate::tm::symbolic::{self, every_form, print_symbolic};
    use crate::tm::test_fixtures::symbolic_text;
    use crate::ty::Ty;
    use std::collections::BTreeSet;

    impl Form {
        fn nav(self, src: &str) -> Option<NameIndex> {
            self.read(src).map(|reading| reading.index)
        }
    }

    const RXT: Form = Form::Source(Language::Redextape, Options { currying: Currying::Curried });
    const RXC: Form = Form::Source(Language::C, Options { currying: Currying::Curried });
    const RXML: Form = Form::Source(Language::Ml, Options { currying: Currying::Curried });

    const CAPTURE: &str = "\
let a = 1;
let b = 2;
fn f(c: Int) -> Int { let d = c; a + b + d }
f(10)
";
    const JUMP: &str = "\
f:
    jmp\tg
g:
    halt
h:
    halt
";
    const LOOP: &str = "\
tapes 1
start scan

state scan:
  [1] -> write [*], move [R], goto scan
  [*] -> write [1], move [S], goto overflow
state overflow:
  [1] -> write [1], move [S], goto halt
state halt: accept
";
    const METHOD: &str = "\
fn double(n: Int) -> Int { n * 2 }
fn f(xs: List<Int>) -> Int { xs.sum() + 3.double() }
f([1, 2])
";
    const OPEN_FIELD: &str = "\
struct Point { x: Int, y: Int }
fn g(p) { p.x }
let q = Point { x: 1, y: 2 };
q.x
";
    const OR_PATTERN: &str = "\
enum Shape { Sq(Int), Rect(Int, Int), Dot }
fn width(s: Shape) -> Int {
  match s {
    Shape::Sq(w) | Shape::Rect(w, _) => w,
    Shape::Dot => 0,
  }
}
width(Shape::Sq(3)) + width(Shape::Rect(4, 5)) + width(Shape::Dot)
";
    const PIPE: &str = "\
let double n = n * 2
let total xs = xs |> List.map double |> List.fold_left (fun a b -> a + b) 0
let main = total [1; 2; 3]
";
    const SHORTHAND_ML: &str = "\
type point = { x : int; y : int }
let norm p = p.x * p.x + p.y * p.y
let make x y = { x; y }
let main = norm (make 3 4)
";
    const SHORTHAND: &str = "\
struct Point { x: Int, y: Int }
fn norm(Point { x, y }: Point) -> Int { x * x + y * y }
fn shift(p: Point, x: Int) -> Point { Point { x, ..p } }
let q = shift(Point { x: 1, y: 2 }, 3);
norm(q) + q.x
";
    const TYPE_VARIABLE: &str = "\
type 'a opt = Nope | Yep of 'a
let get d o = match o with Nope -> d | Yep v -> v
let main = get 0 (Yep 3)
";
    const TYPEDEF_OTHER: &str = "\
struct point { int x; int y; };
typedef struct point point_t;
int area(point_t p) { return p.x * p.y; }
int main() { struct point q = {.x = 3, .y = 4}; return area(q); }
";
    const TYPEDEF_TAG: &str = "\
typedef struct point { int x; int y; } point;
enum shape { SQUARE, CIRCLE };
int area(point p) { return p.x * p.y; }
int main() { point q = {.x = 3, .y = 4}; struct point r = q; if (SQUARE == 0) return area(r); return 0; }
";

    /// What binds a name in redextape, but a `struct` or `enum`: an alias, `name @` over a tuple and a range, a
    /// label, a `let … else`, a parameter and a loop. `?` and methods several types share stand between them.
    const EVERY_BINDER: &str = "\
type Pair = (Int, Int);
type Rows = List<Pair>;
fn head_sum(rows: Rows) -> Option<Int> {
  let whole @ (a, _) = rows.first()?;
  Option::Some(a + whole.1)
}
fn size(n: Int) -> Int {
  match n { small @ 1..=9 => small, other => other.min(20) }
}
fn count(rows: Rows) -> Int {
  let mut n = 0;
  'rows: for (x, y) in rows {
    for z in [x, y] {
      if z == 4 { continue 'rows; }
      if z > 8 { break 'rows; }
      n += z;
    }
  }
  n
}
fn or(o: Option<Int>, d: Int) -> Int {
  let Option::Some(v) = o else { return d; };
  v
}
let rows = [(1, 2), (3, 4), (9, 1)];
(or(head_sum(rows), 7), count(rows), size(30), rows.map(|r| r.0).contains(9), \"1,2\".split(',').join(\"-\"))
";
    /// The same for rxML, with record patterns, an abbreviation and annotated expressions.
    const EVERY_BINDER_ML: &str = "\
type point = { x : int; y : int }
type pair = int * int
let norm { x; y } = x * x + y * y
let left { x = a; _ } = (a : int)
let swap (p : pair) = let (a, b) = p in (b, a)
let main = let (a, b) = swap (3, 1) in norm { x = a; y = b } + left { x = 4; y = 0 }
";

    /// The demos that have no error.
    const CLEAN: [(&str, Form, &str); 13] = [
        ("capture.rxt", RXT, CAPTURE),
        ("method.rxt", RXT, METHOD),
        ("or-pattern.rxt", RXT, OR_PATTERN),
        ("shorthand.rxt", RXT, SHORTHAND),
        ("typedef-other.rxc", RXC, TYPEDEF_OTHER),
        ("typedef-tag.rxc", RXC, TYPEDEF_TAG),
        ("pipe.rxml", RXML, PIPE),
        ("shorthand.rxml", RXML, SHORTHAND_ML),
        ("type-variable.rxml", RXML, TYPE_VARIABLE),
        ("every-binder.rxt", RXT, EVERY_BINDER),
        ("every-binder.rxml", RXML, EVERY_BINDER_ML),
        ("loop.tm", Form::Tm, LOOP),
        ("jump.rxm", Form::Rxm, JUMP),
    ];

    /// Where the `n`th `needle` of `src` starts, counting from 0.
    fn at(src: &str, needle: &str, n: usize) -> usize {
        src.match_indices(needle).nth(n).unwrap_or_else(|| panic!("{needle:?} number {n} in\n{src}")).0
    }

    fn edits_at(form: Form, src: &str, offset: usize, new: &str) -> Result<Option<Vec<Edit>>, String> {
        form.rename(src, &form.nav(src).expect("the file is indexed"), offset, new)
    }

    /// `src` after the name at `offset` is renamed to `new`, or the refusal.
    fn renamed(form: Form, src: &str, offset: usize, new: &str) -> Result<String, String> {
        Ok(apply(src, &edits_at(form, src, offset, new)?.expect("a name is there")))
    }

    /// The value a source program prints or a symbolic machine's file leaves, or `None` where the run stops and for
    /// any other form.
    fn value(form: Form, src: &str) -> Option<String> {
        match form {
            Form::Source(language, options) => crate::run_with(language, options, src).ok().map(|v| format!("{v:?}")),
            Form::Tm => {
                let tm::TmFile::Symbolic(file) = tm::parse_tm_file(src) else { return None };
                let machine = file.machine?;
                let end = symbolic::simulate(&machine, tm::TM_DEFAULT_CAPS, &mut |_| {});
                symbolic::value_of_run(&machine, &file.result?, &end).ok().map(|v| format!("{v:?}"))
            }
            Form::Rxm => None,
        }
    }

    /// `sum(3)`'s symbolic file, optimized: it has calls, an `overflow` and states that several rules name.
    fn symbolic_sum() -> String {
        symbolic_text("fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(3)", RxmForm::Optimized)
    }

    fn symbolic_machine(src: &str) -> symbolic::Machine {
        let tm::TmFile::Symbolic(file) = tm::parse_tm_file(src) else { panic!("a char machine's file:\n{src}") };
        file.machine.unwrap_or_else(|| panic!("{:?} in\n{src}", file.diagnostics))
    }

    fn differs(name: &str, line: usize) -> Result<String, String> {
        Err(format!("`{name}` on line {line} would refer to something else"))
    }

    /// The refusal of `name` while the file has an error and writes it on `line` too.
    fn waits(name: &str, line: usize) -> Result<String, String> {
        Err(format!(
            "fix this file's errors before renaming `{name}`: the `{name}` on line {line} is not known to be the same one"
        ))
    }

    /// The refusal of a `name` that is also the library's `ty` or a variant of it, while the file has an error.
    fn may_be_the_librarys(name: &str, ty: &str) -> Result<String, String> {
        Err(format!("fix this file's errors before renaming `{name}`: they can hide a use of the library's `{ty}`"))
    }

    #[test]
    fn a_shorthand_is_written_out() {
        // A field's rename writes the label, a variable's the value, in a literal and in a pattern alike.
        let src = SHORTHAND;
        let shift = "Point { x, ..p }";
        let (field, bound, param) = (at(src, "x: Int", 0), at(src, "{ x, y }", 0) + 2, at(src, "x: Int", 1));
        // The parameter takes the name of the other field, and still sets its own.
        let got = renamed(RXT, src, param, "y").unwrap();
        assert_eq!(value(RXT, &got).as_deref(), Some("Int(16)"), "{got}");
        assert!(got.contains("Point { x: y, ..p }"), "{got}");
        let got = renamed(RXT, src, param, "w").unwrap();
        assert_eq!(got, src.replace("x: Int) -> Point { Point { x,", "w: Int) -> Point { Point { x: w,"));
        let got = renamed(RXT, src, bound, "w").unwrap();
        assert_eq!(got, src.replace("norm(Point { x, y }", "norm(Point { x: w, y }").replace("x * x", "w * w"));
        let got = renamed(RXT, src, field, "w").unwrap();
        let want = src
            .replace("struct Point { x:", "struct Point { w:")
            .replace("Point { x, y }: ", "Point { w: x, y }: ")
            .replace(shift, "Point { w: x, ..p }")
            .replace("Point { x: 1", "Point { w: 1")
            .replace("q.x", "q.w");
        assert_eq!(got, want);
        // From the shorthand itself it is the variable, and each shorthand is one edit.
        let edits = edits_at(RXT, src, at(src, shift, 0) + 8, "w").unwrap().unwrap();
        let spelled: Vec<_> = edits.iter().map(|e| (&src[e.span.start..e.span.end], e.text.as_str())).collect();
        assert_eq!(spelled, [("x", "w"), ("x", "x: w")]);

        // rxML's long form takes `=`.
        let src = SHORTHAND_ML;
        let make = "let make x y = { x; y }";
        let got = renamed(RXML, src, at(src, "make x", 0) + 5, "w").unwrap();
        assert_eq!(got, src.replace(make, "let make w y = { x = w; y }"));
        let got = renamed(RXML, src, at(src, "x : int", 0), "w").unwrap();
        let want =
            src.replace("{ x : int", "{ w : int").replace("p.x", "p.w").replace(make, "let make x y = { w = x; y }");
        assert_eq!(got, want);

        for (form, src, want) in [(RXT, SHORTHAND, "Int(16)"), (RXML, SHORTHAND_ML, "Int(25)")] {
            assert_eq!(value(form, src).as_deref(), Some(want));
            for (n, _) in src.match_indices('x').filter(|(n, _)| form.nav(src).unwrap().at(*n).is_some()) {
                let got = renamed(form, src, n, "w").unwrap_or_else(|e| panic!("{e} at {n}"));
                assert_eq!(value(form, &got).as_deref(), Some(want), "{got}");
            }
        }
    }

    #[test]
    fn a_rename_that_changes_a_meaning_is_refused() {
        assert_eq!(renamed(RXT, CAPTURE, at(CAPTURE, "b =", 0), "a"), differs("a", 3));
        assert_eq!(renamed(RXT, METHOD, at(METHOD, "f(", 0), "sum"), differs("sum", 2));
        // The function a method call reaches cannot take a library name the file calls, and can take another.
        assert_eq!(renamed(RXT, METHOD, at(METHOD, "double", 1), "sum"), differs("sum", 2));
        let got = renamed(RXT, METHOD, at(METHOD, "double", 1), "len").unwrap();
        assert_eq!(got, METHOD.replace("double", "len"));
        assert_eq!(value(RXT, &got), value(RXT, METHOD));
        // Inward capture: the renamed use is the one that would move.
        assert_eq!(renamed(RXT, CAPTURE, at(CAPTURE, "a =", 0), "d"), differs("d", 3));
    }

    /// A loop's label is renamed with its quote, at the loop and at each exit that names it, and one an exit
    /// would then reach past is refused. A name from another namespace has another shape.
    #[test]
    fn a_loops_label_is_renamed_with_its_exits() {
        let src = "let mut n = 0;\n'a: loop { 'b: loop { n += 1; if n > 4 { break 'a; } continue 'b; } }\nn";
        for (use_, n) in [("'a", 0), ("'a", 1)] {
            assert_eq!(renamed(RXT, src, at(src, use_, n), "'out"), Ok(src.replace("'a", "'out")));
        }
        assert_eq!(renamed(RXT, src, at(src, "'b", 1), "'in_"), Ok(src.replace("'b", "'in_")));
        assert_eq!(renamed(RXT, src, at(src, "'a", 0), "'b"), differs("'b", 2));
        for new in ["a", "'a'", "'", "'a b", "loop"] {
            let no = Err(format!("`{new}` cannot be used as a name here"));
            assert_eq!(renamed(RXT, src, at(src, "'b", 0), new), no);
        }
        assert_eq!(renamed(RXT, src, at(src, "n =", 0), "'n"), Err("`'n` cannot be used as a name here".to_string()));
    }

    /// An rxML function whose every type is written has its parameters' types at the parameters and in its own
    /// type too, and each written name is still one place to rename.
    #[test]
    fn a_type_in_a_whole_written_signature_is_renamed_once_a_mention() {
        let src = "type point = { x : int }\ntype pair = int * int\n\
                   let right (q : point) (n : int) : point = { q with x = q.x + n }\n\
                   let swap ((a, b) : pair) : pair = (b, a)\nlet main = (swap (3, 4), right { x = 5 } 1)\n";
        for (old, new) in [("point", "place"), ("pair", "two")] {
            assert_eq!(renamed(RXML, src, at(src, old, 0), new), Ok(src.replace(old, new)));
            let nav = RXML.nav(src).unwrap();
            let (definition, _) = nav.at(at(src, old, 0)).unwrap();
            assert_eq!(nav.references_to(definition).count(), 2, "{old}");
        }
    }

    /// A name each form binds, with the text its rename gives.
    #[test]
    fn a_name_each_form_binds_is_renamed_where_it_is_written() {
        let (rxt, ml) = (EVERY_BINDER, EVERY_BINDER_ML);
        let ok = |form, src: &str, old: &str, new, pairs: &[(&str, &str)]| {
            let want = pairs.iter().fold(src.to_string(), |s, (a, b)| {
                assert!(s.contains(a), "{a}");
                s.replace(a, b)
            });
            let got = renamed(form, src, at(src, old, 0), new);
            assert_eq!(got, Ok(want), "{old} to {new}");
            assert_eq!(form.errors(&got.unwrap()), []);
        };
        ok(RXT, rxt, "Pair", "Two", &[("Pair", "Two")]);
        ok(RXT, rxt, "whole", "both", &[("whole", "both")]);
        ok(RXT, rxt, "small", "low", &[("small", "low")]);
        ok(RXT, rxt, "v) = o else", "w", &[("Some(v)", "Some(w)"), ("  v\n", "  w\n")]);
        // `type` is a keyword only where an alias starts.
        ok(RXT, rxt, "small", "type", &[("small", "type")]);
        ok(RXML, ml, "pair", "two", &[("pair", "two")]);
        ok(RXML, ml, "point", "place", &[("point", "place")]);
        // A record pattern's shorthand is written out as a literal's is, from the field and from the variable.
        ok(RXML, ml, "x : int", "w", &[("{ x : int", "{ w : int"), ("{ x; y }", "{ w = x; y }"), ("{ x = ", "{ w = ")]);
        ok(RXML, ml, "x; y }", "w", &[("{ x; y } = x * x", "{ x = w; y } = w * w")]);
    }

    /// Each new name would take over a use, or be taken over by a name of its own spelling.
    #[test]
    fn a_rename_that_a_binding_would_capture_is_refused() {
        let src = EVERY_BINDER;
        // The `else` block's `d` stays the parameter, and the names after it do not.
        let last = "fn f(o: Option<Int>, d: Int) -> Int { let Option::Some(x) = o else { return d; }; x + d }\nf(Option::None, 1)";
        assert_eq!(renamed(RXT, last, at(last, "x)", 0), "d"), differs("d", 1));
        // A method nothing in the file defines: the library's, by one name for several types or one.
        for (name, line) in [("min", 8), ("contains", 26), ("split", 26), ("map", 26), ("first", 4)] {
            assert_eq!(renamed(RXT, src, at(src, "head_sum", 0), name), differs(name, line));
        }
        assert!(renamed(RXT, src, at(src, "head_sum", 0), "flat_map").is_ok(), "nothing here calls it");
        assert_eq!(renamed(RXT, src, at(src, "Pair", 0), "Rows"), differs("Rows", 2));
    }

    #[test]
    fn a_rename_that_adds_an_error_is_refused() {
        let main = at(TYPEDEF_TAG, "main", 0);
        assert_eq!(
            renamed(RXC, TYPEDEF_TAG, main, "start"),
            Err("this would add an error: the program has no `main` function".to_string())
        );
        assert_eq!(
            renamed(Form::Rxm, JUMP, at(JUMP, "h:", 0), "f"),
            Err("this would add an error: label `f` is already defined, and every jump to it reaches the first"
                .to_string())
        );
        let spare = format!("{LOOP}state spare: accept\n");
        assert_eq!(
            renamed(Form::Tm, &spare, at(&spare, "spare", 0), "halt"),
            Err("this would add an error: duplicate state name `halt`".to_string())
        );
        // Which of two labels of one name each jump means is what the error leaves open.
        let doubled = JUMP.replace("h:", "g:");
        assert_eq!(Form::Rxm.errors(&doubled).len(), 1);
        assert_eq!(renamed(Form::Rxm, &doubled, at(&doubled, "g:", 0), "k"), waits("g", 5));
        assert_eq!(renamed(Form::Rxm, &doubled, at(&doubled, "g:", 1), "k"), waits("g", 2));
        assert_eq!(renamed(Form::Rxm, &doubled, at(&doubled, "f:", 0), "k"), Ok(doubled.replace('f', "k")));
    }

    /// A field whose type an error leaves unknown at one read waits, and one read nowhere else does not.
    #[test]
    fn a_type_error_blocks_a_field_only_where_a_read_of_it_is_unknown() {
        assert_eq!(RXT.errors(OPEN_FIELD).len(), 1);
        assert_eq!(renamed(RXT, OPEN_FIELD, at(OPEN_FIELD, "x:", 0), "w"), waits("x", 2));
        let known = OPEN_FIELD.replace("q.x", "q.y");
        let got = renamed(RXT, &known, at(&known, "y:", 0), "w").unwrap();
        assert_eq!(got, known.replace("y: Int", "w: Int").replace("y: 2", "w: 2").replace("q.y", "q.w"));
        let got = renamed(RXT, OPEN_FIELD, at(OPEN_FIELD, "p)", 0), "point").unwrap();
        assert_eq!(got, OPEN_FIELD.replace("g(p) { p.x }", "g(point) { point.x }"));
        // `w` stands at one place for a label and for a variable, and `..w` would have no label.
        let short = "struct P { x: Int }\nlet w = 3;\nP { w }.x";
        let label = "fix this file's errors before renaming `w`: the `w` on line 3 is a field's name too";
        assert_eq!(renamed(RXT, short, at(short, "w =", 0), "k"), Err(label.to_string()));
        // The word in the way is the one under the cursor, and its other use is known.
        let bound = "let p = nope;\nmatch p { Point { x: 0, y } => y, _ => 0 }";
        let label = "fix this file's errors before renaming `y`: the `y` on line 2 is a field's name too";
        assert_eq!(renamed(RXT, bound, at(bound, "y }", 0), "k"), Err(label.to_string()));
        let short = "struct P { x: Int }\nlet x = 3;\nP { x }.x + true";
        assert_eq!(renamed(RXT, short, at(short, "x =", 0), "k"), waits("x", 1));
        assert_eq!(renamed(RXT, short, at(short, "x:", 0), "k"), waits("x", 2));
    }

    /// While a file has an error a name is renamed only to one the file does not write and the language does not
    /// use. Each pair here breaks something that the error hides: without the mistake the checker says what.
    #[test]
    fn an_error_can_hide_a_clash_with_another_name() {
        let pick = "enum Pick { A, B }\nlet p = nope(Pick::A);\np";
        let first = "fn f(xs: List<Option<Int>>) -> Int { match nope(xs) { [o, ..] => 1, _ => 0 } }\nf([])";
        let params = "let mut n = |a, b| 1;\nm = |c, d| 2;\nn(1, 2)";
        let functions = "let mut n = 1;\nm = { fn g() { 1 } fn h() { 2 } 3 };\nn";
        let header = "struct S<T> { x: T }\nstruct S<U> { y: U }\n1";
        let own = "enum Pick { A, B }\nlet q = nope(1);\nq.map(|x| x)";
        let alias = "type Pick = Int;\nlet q = nope(1);\nq.map(|x| x)";
        let param = "fn f(xs: List<(Option<Int>, Int)>) -> List<Int> { nope(xs).map(|(o, b)| 1) }\nf([])";
        for (src, mistake, right, old, new, other, error) in [
            (pick, "nope(Pick::A)", "Pick::A", "p =", "A", "the `A` on line 1", "`A` binds a new name here"),
            (pick, "nope(Pick::A)", "Pick::A", "B }", "p", "the `p` on line 2", "`p` binds a new name here"),
            (first, "nope(xs)", "xs", "o, ..", "None", "the language's own `None`", "`None` binds a new name here"),
            (params, "m =", "n =", "d|", "c", "the `c` on line 2", "the name `c` is bound more than once"),
            (functions, "m =", "n =", "h()", "g", "the `g` on line 2", "the name `g` is defined multiple times"),
            (
                header,
                "S<U>",
                "R<U>",
                "U>",
                "Unit",
                "the language's own `Unit`",
                "`Unit` is reserved by compiled headers",
            ),
            (own, "nope(1)", "[1].first()", "Pick", "Option", "the language's own `Option`", "`first` uses the"),
            (alias, "nope(1)", "[1].first()", "Pick", "Option", "the language's own `Option`", "`first` uses the"),
            (param, "nope(xs)", "xs", "o,", "None", "the language's own `None`", "`None` binds a new name here"),
        ] {
            let name = old.trim_end_matches(|c: char| !c.is_alphanumeric());
            let name = name.split(',').next().unwrap();
            assert!(!RXT.errors(src).is_empty(), "{src}");
            assert_eq!(
                renamed(RXT, src, at(src, old, 0), new),
                Err(format!(
                    "fix this file's errors before renaming `{name}` to `{new}`: they can hide a clash with {other}"
                ))
            );
            assert!(
                renamed(RXT, src, at(src, old, 0), if new == "Option" { "Fresh" } else { "fresh" }).is_ok(),
                "{src}"
            );
            let mended = src.replace(mistake, right);
            assert_eq!(RXT.errors(&mended), [], "{mended}");
            let refusal = renamed(RXT, &mended, at(&mended, old, 0), new).unwrap_err();
            assert!(refusal.starts_with(&format!("this would add an error: {error}")), "{refusal}");
        }
        // A variant with fields is no value, so a name may be spelled as one.
        assert!(renamed(RXT, params, at(params, "a,", 0), "Some").is_ok());
    }

    /// A mention that nothing defines may be of the name under the cursor once the mistake is gone, and a rename of
    /// either alone would part them.
    #[test]
    fn an_error_can_hide_a_use_of_the_name() {
        let fact = "let fact n = if n = 0 then 1 else\n  n * fact (n - 1)\nlet main = fact 4\n";
        assert_eq!(renamed(RXML, fact, at(fact, "fact", 0), "f"), waits("fact", 2));
        assert_eq!(renamed(RXML, fact, at(fact, "fact", 1), "f"), waits("fact", 1));
        let mended = fact.replace("let fact", "let rec fact");
        assert_eq!(renamed(RXML, &mended, at(&mended, "fact", 0), "f"), Ok(mended.replace("fact", "f")));

        let path = "enum Shape { Dot, Line }\nlet s = Shap::Dot;\n1";
        assert_eq!(renamed(RXT, path, at(path, "Dot", 0), "Point"), waits("Dot", 2));
        assert_eq!(renamed(RXT, path, at(path, "Line", 0), "Edge"), Ok(path.replace("Line", "Edge")));
        // A declaration refused for its place, or for a name already taken, and its variants.
        let nested = "enum E { A }\nfn f() -> Int { enum E { A } 1 }\nenum G { B }\nf()";
        for name in ["E", "A"] {
            assert_eq!(renamed(RXT, nested, at(nested, name, 0), "Z"), waits(name, 2), "{name}");
        }
        assert_eq!(renamed(RXT, nested, at(nested, "B", 0), "Z"), Ok(nested.replace('B', "Z")));
    }

    /// Each file has one mistake that keeps a use of the name from being one. The rename waits, and once the mistake is
    /// mended it changes one place more.
    #[test]
    fn a_place_that_mending_makes_a_use_holds_the_name() {
        let pick = "enum Pick { A, B }\nfn f(p: Pick) -> Nat {\n  match p { A => 1, _ => 2 }\n}\nf(Pick::B)";
        let after = "enum Pick { A, B }\nfn f(p: Pick) -> Nat {\n  match p { Pick::B => 1, A => 2 }\n}\nf(Pick::B)";
        let down = "enum Dir { Up, Down }\nlet d = Dir::Up;\nif let Down = d { 1 } else { 2 }";
        let area = "struct S { w: Nat }\nfn area(s: S) -> Nat { s.w * 2 }\nlet s = S { w: 3 };\ns.area + 1";
        let field = "struct S { area: Bool }\nfn area(s: S) -> Int { 1 }\nS { area: true }\n.area + 1";
        let dot = "enum Shape { Dot, Line }\nlet s = Shape.Dot;\n1";
        let two = "enum E { A }\nenum G { A }\nfn f(g: G) -> Int { 1 }\nf(E::A)";
        let block = "int f() {\n  { int k = 1; }\n  return k;\n}\nint main() { return f(); }";
        let hidden = "let fact = \"a\"\nlet fact n = if n = 0 then 1 else\n  n * fact (n - 1)\nlet main = fact 4";
        let own = "enum My { Some }\nfn f(m: My) -> Int { 1 }\nf(Option::Some)";
        // Without `rec` the second line's `fst` is the library's, which takes a pair.
        let down_by_one = "let fst n = if n = 0 then 0 else\n  fst (n - 1)\nlet main = fst 3";
        // The author moves `sq` out to where both calls see it.
        let nested = "fn area(w: Int) -> Int {\n  fn sq(n: Int) -> Int { n * n }\n  sq(w)\n}\nsq(2) + area(3)";
        let outer = "fn sq(n: Int) -> Int { n * n }\nfn area(w: Int) -> Int {\n";
        let early = "let g = |n| n * 2;\n  - n;\ng(4)";
        // A closure cannot call itself, and a `fn` can.
        let tail = "let tail = |xs, n: Nat| if n == 0 { xs } else { tail(xs.skip(1), n - 1) };\ntail([1, 2, 3], 2)";
        let recc = "let recc fact n = if n = 0 then 1 else n * fact (n - 1)\nlet main = fact 4";
        let comma = "int add(int a, int b) { return a + b; }\nint main() { int x = 1; int y = 2; return add(x. y); }";
        let member = "struct s { int w; };\nint area(struct s a) { return a.w * 2; }\n\
                      int main() { struct s a = {.w = 3}; return a.area; }";
        let member_ml = "type s = { w : int }\nlet area a = a.w * 2\nlet main = let a = { w = 3 } in a.area";
        let constant = "enum shape { DOT, LINE };\nint main() { enum shape s = shape.DOT; return s; }";
        let label = "struct P { x: Int }\nfn f(w: Int) -> P { P { w: x } }\nf(1).x";
        let label_c =
            "struct p { int x; };\nstruct p f(int w) { return (struct p){.w = x}; }\nint main() { return f(1).x; }";
        let lone = "type shape = { w : int }\nlet area (shape) = s.w * 2\nlet main = area { w = 3 }";
        for (form, src, old, line, mistake, right) in [
            (RXT, nested, "sq(n", 5, "fn area(w: Int) -> Int {\n  fn sq(n: Int) -> Int { n * n }\n", outer),
            (RXT, early, "n|", 2, ";\n  -", "\n  -"),
            (
                RXT,
                tail,
                "tail",
                1,
                tail,
                "fn tail(xs, n: Nat) { if n == 0 { xs } else { tail(xs.skip(1), n - 1) } }\ntail([1, 2, 3], 2)",
            ),
            (RXML, recc, "fact n", 2, "recc", "rec"),
            (RXC, comma, "y =", 2, "x. y", "x, y"),
            (RXML, "let main = let x = 1 in\n  let y = 2 in\n  (x. y)", "y =", 3, "x. y", "x, y"),
            (RXC, member, "area(", 3, "a.area", "area(a)"),
            (RXML, member_ml, "area a", 3, "a.area", "area a"),
            (RXC, constant, "DOT", 2, "shape.DOT", "DOT"),
            (RXT, label, "w: Int", 2, "w: x", "x: w"),
            (RXC, label_c, "w)", 2, ".w = x", ".x = w"),
            (RXML, lone, "shape =", 2, "(shape)", "(s : shape)"),
            (RXT, pick, "A,", 3, "{ A =>", "{ Pick::A =>"),
            (RXT, pick, "A =>", 1, "{ A =>", "{ Pick::A =>"),
            (RXT, after, "A,", 3, "A =>", "Pick::A =>"),
            (RXT, down, "Down }", 3, "let Down", "let Dir::Down"),
            (RXT, area, "area(", 4, "s.area", "s.area()"),
            (RXT, "fn len(s) { 7 }\n\"12\".len + true", "len(", 2, "len + true", "len()"),
            (RXT, "let hd = |xs| 1;\n[1].hd", "hd =", 2, "].hd", "].hd()"),
            (RXT, "fn g(h: fn(Int) -> Int) -> Int {\n  1.h\n}\ng(|x| x)", "h:", 2, "1.h", "1.h()"),
            (RXT, field, "area(", 1, ".area +", ".area() +"),
            (RXT, dot, "Dot", 2, "Shape.", "Shape::"),
            (RXT, dot, "Shape", 2, "Shape.", "Shape::"),
            (RXT, two, "A }\nfn", 1, "E::A", "G::A"),
            (RXT, own, "Some", 3, "Option::", "My::"),
            (RXC, block, "k =", 3, "{ int k = 1; }", "int k = 1;"),
            (RXML, hidden, "fact n", 1, "let fact n", "let rec fact n"),
            (RXML, down_by_one, "fst n", 2, "let fst n", "let rec fst n"),
            (RXML, "let f x = x + 1\nlet main = List.f [1]", "f x", 2, "List.f", "List.map f"),
        ] {
            assert!(form.parse_errors(src).is_empty() && !form.errors(src).is_empty(), "{src}");
            let name = old.split(|c: char| !c.is_alphanumeric()).next().unwrap();
            let fresh = if name.starts_with(|c: char| c.is_ascii_uppercase()) { "Fresh" } else { "fresh" };
            assert_eq!(renamed(form, src, at(src, old, 0), fresh), waits(name, line), "{src}");
            let nav = form.nav(src).unwrap();
            let definition = nav.at(at(src, old, 0)).and_then(|(i, _)| nav.definition_of(i)).unwrap();
            let mended = src.replace(mistake, right);
            assert_eq!(form.errors(&mended), [], "{mended}");
            let edits = edits_at(form, &mended, at(&mended, old, 0), fresh).unwrap().unwrap();
            assert!(edits.len() > nav.references_to(definition).count() + 1, "{mended}");
        }
        // The end of a range is no method, and the library's `len` is one.
        let range = "{\n  let len = 3;\n  len\n};\nlet mut s = 0;\nfor i in 0..len { s = i; }\ns";
        assert_eq!(renamed(RXT, range, at(range, "len", 0), "n"), waits("len", 6));
        assert_eq!(edits_at(RXT, range, at(range, "len", 2), "n").map(|_| String::new()), waits("len", 2));
        // Where another error hides the message for the pattern, too.
        let nope = pick.replace("match p", "match nope(p)");
        assert_eq!(renamed(RXT, &nope, at(&nope, "A,", 0), "First"), waits("A", 3));
        // The library's variant is written in no line of the file.
        let none = "fn f(o: Option<Int>) -> Int { match o { None => 1, _ => 2 } }\nf(Option::Some(1))";
        assert_eq!(renamed(RXT, none, at(none, "None", 0), "x"), may_be_the_librarys("None", "Option"));
        let own = "enum Colour { None, Red }\nlet c = Colour::None;\n1 + true";
        assert_eq!(renamed(RXT, own, at(own, "None", 0), "Clear"), may_be_the_librarys("None", "Option"));
    }

    /// Text moved from one function to another carries a use or a binding with it, and neither name was in scope at the
    /// other before. The first of these would change the answer in silence.
    #[test]
    fn a_name_waits_for_another_functions_name_of_its_spelling() {
        // The parameter is written on the wrong one of the two functions, and `g`'s `x` is the `let`'s until it moves.
        let param = "fn f(x: Int) -> Int { 1 }\nlet x = 2;\nfn g() -> Int { x }\nf() + g(3)";
        assert_eq!(renamed(RXT, param, at(param, "x:", 0), "k"), waits("x", 2));
        let moved =
            |name: &str| format!("fn f() -> Int {{ 1 }}\nlet x = 2;\nfn g({name}: Int) -> Int {{ x }}\nf() + g(3)");
        assert_eq!(value(RXT, &moved("x")).as_deref(), Some("Int(4)"));
        assert_eq!(value(RXT, &moved("k")).as_deref(), Some("Int(3)"));
        // A line of `area` is written in `edge`.
        let line = "fn area(w: Int, h: Int) -> Int {\n}\nfn edge(w: Int, h: Int) -> Int {\n  w * h;\n  2 * (w + h)\n}\narea(2, 3) + edge(2, 3)";
        assert_eq!(renamed(RXT, line, at(line, "w:", 0), "k"), waits("w", 3));
        let mended = line.replace("  w * h;\n", "").replace("Int {\n}", "Int {\n  w * h\n}");
        assert_eq!(value(RXT, &mended).as_deref(), Some("Int(16)"));
    }

    /// No kind of place is left out, though here no mistake is known that makes the two one name.
    #[test]
    fn a_name_waits_for_every_other_place_that_writes_it() {
        let arms = "fn f(o: Option<Int>, p: Option<Int>) -> Int {\n  let a = match o { Option::Some(x) => x, _ => 0 };\n  \
                    a + match p { Option::Some(x) => x, _ => true }\n}\n1";
        let read = "struct P { x: Int }\nfn f(p: P) -> Int {\n  let y = p.x;\n  y\n}\nlet x = 1;\nx + true";
        let own = "fn f(xs: List<Int>) -> Nat {\n  let len = xs.len();\n  len + true\n}\n1";
        for (form, src, old, line) in [
            (RXT, "struct P { y: Int }\nfn f(p: P) -> Int {\n  let y = p.y;\n  y\n}\n1 + true", "y = p", 1),
            (RXT, read, "x = 1", 1),
            (RXT, "struct Point { x: Int }\nfn f(point: point) -> Int { point.x }\n1", "point:", 2),
            (RXT, "fn f(n: Nat) -> Nat { n }\nfn g(m: Nat) -> Nat { n + m }\n1", "n:", 2),
            (RXT, "fn f<T>(x: T) -> T { x }\nfn g(y: T) -> Int { 1 }\n1", "T>", 2),
            (RXT, "enum E<T> { A(T) }\nfn f(y: T) -> Int { 1 }\n1", "T>", 2),
            (RXT, "struct P { z: Int }\nfn f(z: Int) -> Int { z }\nfn g(p: P) -> Int { p.z }\n1 + true", "z: Int)", 1),
            (RXT, arms, "x)", 3),
            (RXT, own, "len =", 2),
            (RXT, "fn f() {\n  'a: loop { break 'a; }\n}\nfn g() { loop { break 'a; } }\n1", "'a:", 4),
            (RXC, "int f(int n) { return n; }\nint g(int m) { return n + m; }\nint main() { return 1; }", "n)", 2),
            (
                RXC,
                "struct point { int x; };\nint f(struct point point) { return point.x + q; }\nint main() { return 1; }",
                "point)",
                1,
            ),
            (RXML, "let map x = x + 1\nlet main = List.map (nope 1) [map 1]", "map x", 2),
            // Inside its own function: a nested one, after its block, and a name that hides it.
            (RXT, "fn f() -> Int {\n  fn g() -> Int { q }\n  let q = 1;\n  q\n}\n1", "q =", 2),
            (RXT, "fn f() -> Int {\n  let h = |x| x + q;\n  { let q = 1; h(q) }\n}\n1", "q =", 2),
            (RXT, "fn f(n: Int) -> Int {\n  { let n = \"a\"; n + 1 };\n  n\n}\n1", "n =", 1),
            (RXT, "let xs = [true];\nfn f(xs: List<Int>) -> Int { xs.sum() }\nf(xs)", "xs =", 2),
        ] {
            assert!(form.parse_errors(src).is_empty() && !form.errors(src).is_empty(), "{src}");
            let name = old.split([' ', ':', ')', '>']).next().unwrap();
            let fresh = if name == "'a" { "'k" } else { "k" };
            let fresh = if name.starts_with(|c: char| c.is_ascii_uppercase()) { "K" } else { fresh };
            assert_eq!(renamed(form, src, at(src, old, 0), fresh), waits(name, line), "{src}");
        }
        // Written nowhere else, in a comment and a string alone, or free of the error, each is renamed.
        let src = "fn f(n: Int) -> Int { n } // n\nlet s = \"n\";\n1 + true";
        let want = src.replace("(n: Int) -> Int { n }", "(k: Int) -> Int { k }");
        assert_eq!(renamed(RXT, src, at(src, "n:", 0), "k"), Ok(want));
        let mended = read.replace("true", "1");
        assert_eq!(
            renamed(RXT, &mended, at(&mended, "x = 1", 0), "k"),
            Ok(mended.replace("let x = 1;\nx", "let k = 1;\nk"))
        );
    }

    /// A file with no error is never told to fix one.
    #[test]
    fn a_library_name_the_file_defines_further_down_is_not_defined_yet() {
        let src = "let a = fst (1, 2)\nlet rec fst x = x + 10\nlet main = fst a";
        assert_eq!(RXML.errors(src), []);
        let undefined = Err("`fst` is not defined in this file".to_string());
        assert_eq!(edits_at(RXML, src, at(src, "fst", 0), "g"), undefined);
        let own = src.replacen("fst x", "g x", 1).replace("fst a", "g a");
        assert_eq!(renamed(RXML, src, at(src, "fst", 1), "g"), Ok(own));
        let wrong = src.replace("fst a", "fst true");
        assert_eq!(edits_at(RXML, &wrong, at(&wrong, "fst", 0), "g"), undefined);
        assert_eq!(renamed(RXML, &wrong, at(&wrong, "fst", 1), "g"), waits("fst", 1));
    }

    /// A name no definition answers has a reason, whatever kind of place it stands in.
    #[test]
    fn a_name_the_index_leaves_out_is_refused_with_a_reason() {
        let refused = |name: &str| {
            Err(format!("fix this file's errors before renaming `{name}`: this declaration of it is refused"))
        };
        let undefined = |name: &str| Err(format!("`{name}` is not defined in this file"));
        let same = |name: &str, line| waits(name, line).map(|_| None);
        for (form, src, name, n, want) in [
            (RXT, "struct P { x: Int }\nstruct P { y: Int }\n1", "P", 1, refused("P")),
            (RXT, "enum E { A }\nfn f() -> Int { enum E { A } 1 }\n1", "E", 1, refused("E")),
            (RXT, "enum E { A }\nenum E { C }\n1", "C", 0, refused("C")),
            (RXT, "let p = 1;\np.foo", "foo", 0, undefined("foo")),
            (RXT, "struct P { foo: Int }\nlet p = 1;\np.foo", "foo", 1, same("foo", 1)),
            // The first of two that declare it.
            (RXT, "struct P { foo: Int }\nstruct Q { foo: Int }\nlet p = 1;\np.foo", "foo", 2, same("foo", 1)),
            (RXT, "fn foo(n: Nat) -> Nat { n }\nlet p = 1;\np.foo", "foo", 1, same("foo", 1)),
            (RXT, "struct P { x: Int }\nP { z: 1 }", "z", 0, undefined("z")),
            (RXT, "struct P { foo: Int }\nfoo", "foo", 1, same("foo", 1)),
            (RXT, "fn f() -> Int { enum E { A } 1 }\nE::A", "E", 1, same("E", 1)),
            (RXT, "enum E { A, A }\n1", "A", 1, refused("A")),
            (RXT, "struct P { x: Int, x: Int }\n1", "x", 1, refused("x")),
            (
                RXC,
                "struct p { int x; };\nint main() { struct p s = {.x = 1}; return s.area; }",
                "area",
                0,
                undefined("area"),
            ),
            // No declaration is refused here: a typedef has the name its `struct` has.
            (RXC, "typedef struct point { int x; } point;\nint main() { return q; }", "point", 1, Ok(None)),
        ] {
            assert!(!form.errors(src).is_empty(), "{src}");
            assert_eq!(edits_at(form, src, at(src, name, n), "Q"), want, "{src}");
            assert_eq!(form.prepare(src, &form.nav(src).unwrap(), at(src, name, n)).map(|_| None), want, "{src}");
        }
        // What the parser refuses is in no tree, and its error is the reason.
        for (form, src, offset) in [
            (RXML, "type a = A | A\nlet main = 1", 13),
            (RXML, "let f (x : foo) = x\nlet main = f 1", 11),
            (RXC, "foo f(int x) { return 1; }\nint main() { return 1; }", 0),
        ] {
            let reason = format!("fix this error before renaming: {}", form.parse_errors(src)[0].message);
            assert_eq!(edits_at(form, src, offset, "Q"), Err(reason), "{src}");
        }
    }

    /// An error in the copy stands where one of the file's did, and the parser's is new all the same.
    #[test]
    fn a_parse_error_is_new_where_a_type_error_stood() {
        let src = "let main = match [1] with (1 :: _ as a) | (2 :: _ as b) -> 0 | _ -> 1";
        assert_eq!(RXML.errors(src).len(), 2);
        assert_eq!(
            renamed(RXML, src, at(src, "b)", 0), "x'"),
            Err("this would add an error: `x'` has a prime: names in rxML cannot contain `'`".to_string())
        );
    }

    /// rxML's parser makes a parameter a `let` when a pattern before it binds its name, so a rename of that name
    /// changes the parameter's kind and nothing else.
    #[test]
    fn a_pattern_s_name_that_a_later_parameter_repeats_is_renamed() {
        let tuple = "let main = (fun (a, b) a -> a + b) (1, 2) 5";
        let got = renamed(RXML, tuple, at(tuple, "a, b", 0), "zz").unwrap();
        assert_eq!(got, tuple.replace("(a, b)", "(zz, b)"));
        assert_eq!(value(RXML, &got), value(RXML, tuple));
        let record = "type p = { x : int; y : int }\nlet f { x; y } x = x + y\nlet main = f { x = 1; y = 2 } 3\n";
        let got = renamed(RXML, record, at(record, "x; y", 0), "zz").unwrap();
        assert_eq!(got, record.replace("{ x; y }", "{ x = zz; y }"));
        assert_eq!(value(RXML, &got), value(RXML, record));
    }

    /// The parser's error comes before "not defined", since it can be all that hides the definition.
    #[test]
    fn a_name_whose_definition_a_parse_error_hides_is_not_called_undefined() {
        let c = "int f(int x { return x; }\nint main() { return f(1); }";
        let rxt = "fn f( { 1 }\nf(1)";
        let tm = LOOP.replace("state halt: accept", "stat halt: accept");
        for (form, src, offset) in
            [(RXC, c, at(c, "f(1", 0)), (RXT, rxt, at(rxt, "f(1", 0)), (Form::Tm, tm.as_str(), at(&tm, "halt", 0))]
        {
            let nav = form.nav(src).unwrap();
            let refusal = form.prepare(src, &nav, offset).unwrap_err();
            let first = &form.parse_errors(src)[0].message;
            assert_eq!(refusal, format!("fix this error before renaming: {first}"), "{src}");
        }
        // A library function is the library's with or without the error.
        let src = "[1].len();\nlet = 1;";
        assert_eq!(edits_at(RXT, src, at(src, "len", 0), "k"), Err("`len` is not defined in this file".to_string()));
    }

    /// Two shorthands of one name in one expression, which the walk meets in another order than they are written.
    #[test]
    fn two_shorthands_in_one_expression_are_both_written_out() {
        let src = "\
struct P { x: Int, y: Int }
enum E { L(P), R(P) }
fn g(e: E) -> Int { match e { E::L(P { x, .. }) | E::R(P { y: x, .. }) => x } }
let x = 5;
let y = 6;
g(E::L(P { x, y })) * 10 + g(E::R(P { x, y }))
";
        let got = renamed(RXT, src, at(src, "x = 5", 0), "w").unwrap();
        assert_eq!(got, src.replace("x = 5", "w = 5").replace("P { x, y }))", "P { x: w, y }))"));
        assert_eq!(value(RXT, &got).as_deref(), Some("Int(56)"));
    }

    /// What refuses every new name is said before one is asked for.
    #[test]
    fn prepare_refuses_what_every_name_would_be_refused_for() {
        for name in ["main", "point"] {
            let offset = at(TYPEDEF_TAG, name, 0);
            let refusal = RXC.prepare(TYPEDEF_TAG, &RXC.nav(TYPEDEF_TAG).unwrap(), offset).unwrap_err();
            let with_a_name = renamed(RXC, TYPEDEF_TAG, offset, "Fresh").unwrap_err();
            assert_eq!(with_a_name.replace("Fresh", "new name"), refusal);
        }
        // A message that prints the name inside a type is not shown with the stand-in for a name.
        let own = "enum Option<T> { None, Some(T) }\nfn f(o: Option<Int>) -> Int { 1 }\nf([1].first())";
        let asked = "enum Option<T> { None, Some(T) }\n\
                     fn f(xs: List<Int>) -> Option<Int> { let v = xs.first()?; Option::Some(v) }\nf([1])";
        for src in [own, asked] {
            let refusal = RXT.prepare(src, &RXT.nav(src).unwrap(), at(src, "Option", 0));
            assert_eq!(refusal, Err("any new name for `Option` would break the file".to_string()));
            let with_a_name = renamed(RXT, src, at(src, "Option", 0), "Fresh").unwrap_err();
            assert!(with_a_name.starts_with("this would add an error: "), "{with_a_name}");
        }
        for (_, form, src) in CLEAN {
            let nav = form.nav(src).unwrap();
            for definition in nav.definitions().filter(|o| !["main", "point", "overflow"].contains(&o.name.as_str())) {
                assert_eq!(form.prepare(src, &nav, definition.span.start), Ok(Some(definition.span)), "{src}");
            }
        }
    }

    /// The new name is whatever a client sends, and the message is one a person reads.
    #[test]
    fn an_empty_name_and_a_very_long_one_are_refused_in_few_words() {
        for (form, src) in [(RXT, CAPTURE), (Form::Tm, LOOP), (Form::Rxm, JUMP)] {
            let offset = form.nav(src).unwrap().definitions().next().unwrap().span.start;
            assert_eq!(renamed(form, src, offset, ""), Err("a name cannot be empty".to_string()));
        }
        let a = at(CAPTURE, "a =", 0);
        let no = |shown: &str| Err(format!("`{shown}` cannot be used as a name here"));
        assert_eq!(renamed(RXT, CAPTURE, a, "x\ny"), no("x y"));
        assert_eq!(renamed(RXT, CAPTURE, a, &"1".repeat(1_000_000)), no(&format!("{}…", "1".repeat(60))));
        // A name that could stand there, refused for what it would do.
        let long = "x".repeat(1_000);
        let src = CAPTURE.replace("let b", &format!("let {long}")).replace("a + b", &format!("a + {long}"));
        assert_eq!(renamed(RXT, &src, a, &long), differs(&format!("{}…", "x".repeat(60)), 3));
    }

    #[test]
    fn a_type_nothing_defines_is_refused_with_a_reason_and_a_built_in_one_is_no_name() {
        for src in ["let a: Foo = 1;", "Foo { x: 1 }", "match 1 { Foo { x } => 1, _ => 2 }", "Foo::A"] {
            let refusal = Err("`Foo` is not defined in this file".to_string());
            for offset in [at(src, "Foo", 0), at(src, "Foo", 0) + 3] {
                assert_eq!(edits_at(RXT, src, offset, "Bar"), refusal, "{src}");
                assert_eq!(RXT.prepare(src, &RXT.nav(src).unwrap(), offset).map(|_| None), refusal, "{src}");
            }
        }
        let c = "char f(nat n, list<bool> l) { return 'a'; }\nint main() { return f(1, {}); }";
        let ml = "let f (n : nat) (l : (int * bool) list) (s : string) (c : char) = n\nlet main = 1";
        for (form, src, types) in [
            (
                RXT,
                "let a: List<(Int, Nat)> = [];\nlet b: (Bool, Char, String) = (true, 'a', \"\");",
                "List Int Nat Bool Char String",
            ),
            (RXC, c, "char nat list bool int"),
            (RXML, ml, "nat int bool list string char"),
        ] {
            for ty in types.split(' ') {
                assert_eq!(edits_at(form, src, at(src, ty, 0), "Bar"), Ok(None), "{ty} in {src}");
            }
        }
    }

    /// The checker asks nothing of a value that a mistake left unknown, so none of its errors tells that `q.map(…)`
    /// or `?` would then use an `Option` the file declares otherwise.
    #[test]
    fn a_library_type_is_not_redeclared_where_an_error_can_hide_its_use() {
        let same = "enum Option<T> { None, Some(T) }\n";
        let mapped = format!("{same}let q = nope(1);\nq.map(|v| v + 1)");
        let asked = format!("{same}fn f(x) -> Option<Int> {{ let v = nope(x)?; Option::Some(v) }}\nf(1)");
        for src in [&mapped, &asked] {
            assert_eq!(RXT.errors(src).len(), 1, "{src}");
            assert_eq!(renamed(RXT, src, at(src, "Some", 0), "Just"), may_be_the_librarys("Some", "Option"));
        }
        let other = "enum Pick { A, B }\nlet n = 1 + true;\nn";
        let ml = "type 'a option = None | Some of 'a\nlet main = 1 + nope";
        assert_eq!(renamed(RXML, ml, at(ml, "None", 0), "Nada"), may_be_the_librarys("None", "option"));
        // The type itself, under another name, is no longer the library's: a value of the one is none of the other.
        let shared = format!(
            "{same}fn f(o: Option<Int>) -> Int {{ match o {{ Option::Some(x) => x, Option::None => 0 }} }}\n\
             let q = [1, 2];\nnope(f)(q.first())"
        );
        let shared_ml = "type 'a option = None | Some of 'a\n\
                         let f (o : int option) = match o with Some x -> x | None -> 0\n\
                         let main = f (nope (List.find_opt (fun x -> x = 1) [1; 2]))";
        for (form, src, ty, new, mistake, right) in [
            (RXT, shared.as_str(), "Option", "Maybe", "nope(f)", "f"),
            (RXML, shared_ml, "option", "maybe", "nope (", "("),
        ] {
            assert_eq!(renamed(form, src, at(src, ty, 0), new), may_be_the_librarys(ty, ty));
            let mended = src.replace(mistake, right);
            assert_eq!(form.errors(&mended), []);
            let refusal = renamed(form, &mended, at(&mended, ty, 0), new).unwrap_err();
            assert!(refusal.starts_with("this would add an error: type mismatch"), "{refusal}");
        }
        // Any other name of such a file is renamed, and without the mistake the checker tells what would break.
        assert_eq!(renamed(RXT, &mapped, at(&mapped, "q =", 0), "r"), Ok(mapped.replace("q", "r")));
        assert!(renamed(RXT, other, at(other, "Pick", 0), "Choice").is_ok());
        let mended = mapped.replace("nope(1)", "[1].first()");
        assert_eq!(RXT.errors(&mended), []);
        assert_eq!(
            renamed(RXT, &mended, at(&mended, "Some", 0), "Just"),
            Err("this would add an error: `first` uses the library's `Option`, and this program declares a different `Option`"
                .to_string())
        );
    }

    /// Names only an error tells apart: a pair in one parameter list, which redextape and rxC refuse, and a label
    /// Rust keeps for itself.
    #[test]
    fn a_repeated_parameter_and_a_reserved_label_are_refused() {
        let pair =
            Err("this would add an error: the name `a` is bound more than once in this parameter list".to_string());
        for src in ["fn f(a, b) { 1 }\nf(1, 2)", "let f = |a, b| 1;\nf(1, 2)", "fn f(a, (b, c)) { 1 }\nf(1, (2, 3))"] {
            assert_eq!(renamed(RXT, src, at(src, "b", 0), "a"), pair, "{src}");
        }
        let c = "int f(int a, int b) { return 1; }\nint main() { return f(1, 2); }";
        assert_eq!(renamed(RXC, c, at(c, "b", 0), "a"), pair);
        // Read all at once, for a list that holds both.
        let ml = "let f a b = 1\nlet main = f 1 2";
        let form = Form::Source(Language::Ml, Options { currying: Currying::AllAtOnce });
        assert_eq!(renamed(form, ml, at(ml, "b", 0), "a"), Ok(ml.replace("b", "a")));
        let src = "'a: loop { break 'a; }\n1";
        for label in ["'static", "'_", "'loop", "'type"] {
            let no = Err(format!("this would add an error: `{label}` cannot be a label: use another name"));
            assert_eq!(renamed(RXT, src, 0, label), no);
        }
    }

    /// An alias is renamed where another alias and a signature write it, and takes neither its target's name nor
    /// a builtin type's. A method of a number is the file's function or the library's, whichever is called there.
    #[test]
    fn an_alias_and_a_method_of_a_number_are_renamed_or_refused() {
        let src =
            "struct P { x: Int }\ntype Q = P;\ntype R = Q;\nfn f(q: Q, r: R) -> Q { q }\nf(P { x: 1 }, P { x: 2 }).x";
        assert_eq!(renamed(RXT, src, at(src, "Q", 0), "S"), Ok(src.replace("Q", "S")));
        assert_eq!(renamed(RXT, src, at(src, "P {", 0), "S"), Ok(src.replace("P", "S")));
        assert_eq!(renamed(RXT, src, at(src, "Q", 0), "P"), differs("P", 2));
        assert_eq!(renamed(RXT, src, at(src, "Q", 0), "Int"), differs("Int", 2));
        let src = "fn d(n: Int, m: Int) -> Int { n * m }\n3.d(4) + 5.min(2)";
        assert_eq!(renamed(RXT, src, at(src, "d(4", 0), "min"), differs("min", 2));
        assert_eq!(renamed(RXT, src, at(src, "d(4", 0), "max"), Ok(src.replace("d(", "max(")));
        let undefined = Err("`min` is not defined in this file".to_string());
        assert_eq!(edits_at(RXT, src, at(src, "min", 0), "k"), undefined);
    }

    #[test]
    fn a_name_that_stays_has_no_edits_and_a_place_without_one_no_answer() {
        assert_eq!(edits_at(RXT, CAPTURE, at(CAPTURE, "b =", 0), "b"), Ok(Some(Vec::new())));
        assert_eq!(edits_at(RXML, TYPE_VARIABLE, at(TYPE_VARIABLE, "'a", 1), "'a"), Ok(Some(Vec::new())));
        // A keyword, and a type no file declares.
        assert_eq!(edits_at(RXT, CAPTURE, 0, "w"), Ok(None));
        assert_eq!(edits_at(RXT, CAPTURE, at(CAPTURE, "Int", 0), "w"), Ok(None));
    }

    #[test]
    fn an_rxml_type_variable_is_named_with_its_quote() {
        let src = TYPE_VARIABLE;
        let quoted = at(src, "'a", 1);
        let nav = RXML.nav(src).unwrap();
        assert_eq!(RXML.prepare(src, &nav, quoted), Ok(Some(Span::new(quoted, quoted + 2))));
        assert_eq!(renamed(RXML, src, quoted, "'t"), Ok(src.replace("'a", "'t")));
    }

    #[test]
    fn names_a_form_cannot_write_are_refused() {
        let no = |name: &str| Err(format!("`{name}` cannot be used as a name here"));
        let (rxt, rxc, rxml) = (at(CAPTURE, "b =", 0), at(TYPEDEF_TAG, "q =", 0), at(PIPE, "xs", 0));
        for (form, src, offset, keyword) in
            [(RXT, CAPTURE, rxt, "match"), (RXC, TYPEDEF_TAG, rxc, "while"), (RXML, PIPE, rxml, "match")]
        {
            for new in [keyword, "_", "1x", "x y", " x", "x ", "true", "$x", "x.y", "x/*y*/"] {
                assert_eq!(renamed(form, src, offset, new), no(new), "{form:?} {new:?}");
            }
            assert!(renamed(form, src, offset, "_x").is_ok(), "{form:?}");
        }
        let (ctor, quoted) = (at(TYPE_VARIABLE, "Nope", 0), at(TYPE_VARIABLE, "'a", 0));
        for (offset, new) in [(ctor, "nope"), (ctor, "'n"), (quoted, "a"), (quoted, "A"), (quoted, "'a'")] {
            assert_eq!(renamed(RXML, TYPE_VARIABLE, offset, new), no(new));
        }
        for new in ["Xs", "'xs"] {
            assert_eq!(renamed(RXML, PIPE, rxml, new), no(new));
        }
        let (state, label) = (at(LOOP, "scan", 0), at(JUMP, "g:", 0));
        for new in ["a b", "a:", "a;", "[a]", "*"] {
            assert_eq!(renamed(Form::Tm, LOOP, state, new), no(new), "{new:?}");
        }
        for new in ["a b", "a:", "a;", "a,b"] {
            assert_eq!(renamed(Form::Rxm, JUMP, label, new), no(new), "{new:?}");
        }
        let overflow = Err("the state name `overflow` tells the tools the machine overflowed".to_string());
        assert_eq!(renamed(Form::Tm, LOOP, state, "overflow"), overflow);
        assert_eq!(renamed(Form::Tm, LOOP, at(LOOP, "overflow", 0), "full"), overflow);
        assert!(renamed(Form::Rxm, JUMP, label, "overflow").is_ok(), "the name says nothing of a label");
    }

    /// Every state of a symbolic machine, renamed to names that are words of its form or hold them: the file is then
    /// what the printer writes for the machine with that one name changed. Only `overflow` keeps its name.
    #[test]
    fn a_symbolic_machines_states_are_renamed() {
        let sum = symbolic_sum();
        assert_eq!(value(Form::Tm, &sum).as_deref(), Some("Int(6)"));
        for (src, ty) in [(&sum, Ty::Int), (&print_symbolic(&every_form(), &Ty::Nat), Ty::Nat)] {
            let machine = symbolic_machine(src);
            assert_eq!(&print_symbolic(&machine, &ty), src, "the printer's own spelling");
            let nav = Form::Tm.nav(src).unwrap();
            assert_eq!(nav.definitions().count(), machine.states.len());
            for (i, definition) in nav.definitions().enumerate() {
                let old = machine.states[i].name.as_str();
                for new in ["fresh", "r0", "stack", "if", "goto", "->", "accept", "state", "(a", "a,b)", "λ", "0"] {
                    let got = renamed(Form::Tm, src, definition.span.start, new);
                    if old == OVERFLOW_STATE {
                        let kept = "the state name `overflow` tells the tools the machine overflowed";
                        assert_eq!(got, Err(kept.to_string()));
                        continue;
                    }
                    let mut want = machine.clone();
                    want.states[i].name = new.to_string();
                    assert_eq!(got, Ok(print_symbolic(&want, &ty)), "`{old}` to `{new}`");
                }
            }
        }
    }

    /// What a symbolic file refuses, and where it holds no name to rename: a tape's, an operator's or a directive's.
    #[test]
    fn a_symbolic_files_refusals_are_those_of_its_own_form() {
        let sum = symbolic_sum();
        let state = at(&sum, "state pc4:", 0) + "state ".len();
        for new in ["a b", "a:", "a;", "[a]", "*", "a\u{a0}b"] {
            assert_eq!(renamed(Form::Tm, &sum, state, new), Err(format!("`{new}` cannot be used as a name here")));
        }
        let overflow = Err("the state name `overflow` tells the tools the machine overflowed".to_string());
        assert_eq!(renamed(Form::Tm, &sum, state, "overflow"), overflow);
        assert_eq!(renamed(Form::Tm, &sum, at(&sum, "goto overflow", 0) + "goto ".len(), "full"), overflow);
        assert_eq!(
            renamed(Form::Tm, &sum, state, "halt"),
            Err("this would add an error: duplicate state name `halt`".to_string())
        );
        for (needle, off) in
            [("tapes rr", 6), ("if r1 == 0", 3), ("move stack", 5), ("encoding symbolic", 9), ("->", 0)]
        {
            assert_eq!(edits_at(Form::Tm, &sum, at(&sum, needle, 0) + off, "w"), Ok(None), "{needle}");
        }
        // The file is read as the form its `encoding` line names, and its first error is that form's.
        let line = "  if r1 == 0 -> goto pc7";
        let broken = sum.replace(line, "  if r1 = 0 -> goto pc7");
        let reason = "fix this error before renaming: expected `->`";
        assert_eq!(renamed(Form::Tm, &broken, state, "w"), Err(reason.to_string()));
        let unfinished = sum.replace("encoding symbolic", "encoding symb");
        let refusal = renamed(Form::Tm, &unfinished, at(&unfinished, "pc4:", 0), "w").unwrap_err();
        assert!(refusal.starts_with("fix this error before renaming: "), "{refusal}");
    }

    /// A file someone wrote: comments, CRLF, a target set against its `goto`. Renaming edits the names alone, and a name
    /// that needs the space the file does not have is refused.
    #[test]
    fn a_symbolic_file_keeps_its_own_spelling() {
        let src = symbolic_sum().replace("goto pc7", "goto(pc7").replace("state pc7:", "state(pc7: ; pc7 ends it");
        let src = src.replace('\n', "\r\n");
        assert!(Form::Tm.errors(&src).is_empty(), "{:?}", Form::Tm.errors(&src));
        let at_state = at(&src, "(pc7:", 0);
        assert_eq!(renamed(Form::Tm, &src, at_state, "(end"), Ok(src.replace("(pc7", "(end")));
        assert_eq!(src.matches("(pc7").count(), 2, "the state and its one use");
        assert_eq!(
            renamed(Form::Tm, &src, at_state, "end"),
            Err("this would add an error: unknown tape `gotoend`".to_string())
        );
    }

    #[test]
    fn a_tag_its_typedef_repeats_is_refused() {
        // No use names the typedef, so nothing but the comparison tells.
        let src = "typedef struct point { int x; } point;\nint main() { struct point q = {.x = 3}; return q.x; }\n";
        assert_eq!(value(RXC, src).as_deref(), Some("Int(3)"));
        for n in [0, 2] {
            assert_eq!(renamed(RXC, src, at(src, "point", n), "p2"), differs("point", 1));
        }
        assert_eq!(edits_at(RXC, src, at(src, "point", 1), "p2"), Ok(None));

        let src = TYPEDEF_TAG;
        let own = at(src, "} point;", 0) + 2;
        let uses: Vec<usize> = src.match_indices("point").map(|(n, _)| n).filter(|n| *n != own).collect();
        assert_eq!(uses.len(), 4, "the tag and its three uses");
        for offset in uses {
            assert_eq!(renamed(RXC, src, offset, "p2"), differs("point", 1), "at {offset}");
        }
        assert_eq!(edits_at(RXC, src, own, "p2"), Ok(None));
        assert_eq!(RXC.prepare(src, &RXC.nav(src).unwrap(), own), Ok(None));

        // An `enum`'s tag is a tag too.
        let src = "typedef enum shape { SQUARE, CIRCLE } shape;\nint main() { enum shape s = CIRCLE; return s; }\n";
        assert_eq!(value(RXC, src).as_deref(), Some("Int(1)"));
        assert_eq!(renamed(RXC, src, at(src, "shape", 2), "s2"), differs("shape", 1));
        assert_eq!(edits_at(RXC, src, at(src, "shape", 1), "s2"), Ok(None));
        // A typedef of another name renames, and so does its tag.
        let src = TYPEDEF_OTHER;
        assert_eq!(renamed(RXC, src, at(src, "point_t", 0), "p2"), Ok(src.replace("point_t", "p2")));
        let got = renamed(RXC, src, at(src, "point", 0), "p2").unwrap();
        assert_eq!(got, src.replace("struct point", "struct p2"));
    }

    /// A file at the parser's token cap has no room for a shorthand's long form, and is refused with the words
    /// the parser would use on it.
    #[test]
    fn a_long_form_past_the_token_cap_is_refused() {
        let head = "struct P { x: Int }\nlet x = 1;\nlet p = P { x };\n[";
        // `n` items take `2n` tokens with the closing bracket, and the parser counts one for the end.
        let taken = analysis::classify(Language::Redextape, head).len() + 1;
        let src = format!("{head}{}]\n", vec!["1"; (crate::parser::MAX_TOKENS - taken) / 2].join(","));
        assert!(RXT.errors(&src).is_empty(), "the file itself fits");
        let refusal = renamed(RXT, &src, at(&src, "x =", 0), "w").unwrap_err();
        assert!(refusal.starts_with("this would add an error: program too large"), "{refusal}");
        assert!(renamed(RXT, &src, at(&src, "p =", 0), "w").is_ok(), "no shorthand is spelled `p`");
    }

    /// A machine whose every rule names one state is renamed without a scan of the edits for each name.
    #[test]
    fn a_state_every_rule_names_is_renamed_in_every_rule() {
        const RULES: usize = 20_000;
        let mut src = String::from("tapes 1\nstart scan\n");
        for i in 0..RULES {
            src.push_str(&format!("state s{i}:\n  [1] -> write [1], move [S], goto halt\n"));
        }
        src.push_str("state scan: accept\nstate halt: accept\n");
        let got = renamed(Form::Tm, &src, at(&src, "halt", 0), "stop").unwrap();
        assert_eq!(got, src.replace("halt", "stop"));
    }

    /// Every definition of every demo and web example, renamed to a name the file does not use and to each
    /// other name it holds. Whatever is accepted has no error its file had not and, where the value does not
    /// spell the name, the same value.
    #[test]
    fn every_rename_of_every_example_keeps_its_meaning() {
        let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
        let mut files: Vec<(String, Form, String)> =
            CLEAN.iter().map(|(name, form, src)| (name.to_string(), *form, src.to_string())).collect();
        for entry in std::fs::read_dir(examples).unwrap_or_else(|e| panic!("{examples}: {e}")) {
            let path = entry.unwrap().path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
            let Some(language) = Language::from_extension(ext) else { continue };
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            files.push((name, Form::Source(language, Options::default()), std::fs::read_to_string(&path).unwrap()));
        }
        assert!(files.len() > CLEAN.len(), "the web examples are read");
        files.push(("symbolic.tm".to_string(), Form::Tm, symbolic_text("1 + 2", RxmForm::AsBuilt)));
        files.sort_by(|a, b| a.0.cmp(&b.0));

        let (mut accepted, mut refused, mut wrong) = (0, 0, Vec::new());
        for (file, form, src) in &files {
            assert!(form.errors(src).is_empty(), "{file}");
            let nav = form.nav(src).unwrap();
            let names: BTreeSet<&str> = (0..).map_while(|i| nav.get(i)).map(|o| text(src, o.span)).collect();
            let was = value(*form, src);
            for definition in nav.definitions() {
                let old = text(src, definition.span);
                // A fresh name that starts as the old one does.
                let fresh = match old.chars().next() {
                    Some('\'') => "'fresh",
                    Some(c) if c.is_ascii_uppercase() => "Fresh",
                    _ => "fresh",
                };
                assert!(!names.contains(fresh), "{file}");
                let printed = matches!(
                    definition.def_kind(),
                    Some(
                        DefKind::SumType
                            | DefKind::Variant
                            | DefKind::RecordType
                            | DefKind::Field
                            | DefKind::IntConsts
                            | DefKind::TypeAlias
                    )
                );
                let kept = matches!(
                    (file.as_str(), old),
                    ("loop.tm" | "symbolic.tm", "overflow") | ("typedef-tag.rxc", "point")
                ) || (*form == RXC && old == "main");
                for new in std::iter::once(fresh).chain(names.iter().copied().filter(|n| *n != old)) {
                    let case = format!("{file}: `{old}` at {} to `{new}`", definition.span.start);
                    match form.rename(src, &nav, definition.span.start, new) {
                        Ok(edits) => {
                            accepted += 1;
                            let after = apply(src, &edits.expect("a definition is a name"));
                            if !form.errors(&after).is_empty() {
                                wrong.push(format!("{case}: {}", form.errors(&after)[0].message));
                            } else if !printed && value(*form, &after) != was {
                                wrong.push(format!("{case}: {:?}, not {was:?}", value(*form, &after)));
                            }
                        }
                        Err(reason) => {
                            refused += 1;
                            if new == fresh && !kept {
                                wrong.push(format!("{case}: {reason}"));
                            }
                        }
                    }
                }
            }
        }
        println!("{} files: {accepted} accepted, {refused} refused, {} wrong", files.len(), wrong.len());
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
        assert!(accepted > 0 && refused > 0);
    }
}
