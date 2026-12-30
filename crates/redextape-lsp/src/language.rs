//! Which of the text forms a document is, and the one call into `redextape-core` that each
//! form's answer is.
//!
//! **THE `languageId` IS THE FILETYPE, AND THE FILETYPE IS ALREADY THIS REPOSITORY'S.**
//! `plugin/redextape.lua` attaches the server to exactly `redextape`, `redextape_c`, `redextape_ml`,
//! `redextape_rxm`, `redextape_lambda` and `redextape_tm`, and Neovim sends the buffer's filetype as
//! `languageId`. So dispatch is a match on strings this repository already owns: no extension sniffing here, and no
//! second place where "which language is this" gets decided. The sniffing that IS needed — `.tm`
//! is a contested extension — happens once, in that Lua file, before the server hears about the
//! buffer at all.

use gen_lsp_types::SymbolKind;
use redextape_core::Diagnostic;
use redextape_core::language::Language as Source;
use redextape_core::nav::{DefKind, NameIndex};

/// One of the text forms this repository defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// Source in one of core's languages (`.rxt`, `.rxc`, `.rxml`), served by core's language-taking
    /// forms so that each answers in the syntax it was written in.
    Source(Source),
    /// `.rxlambda`
    Lambda,
    /// `.tm`
    Tm,
    /// `.rxm`
    Rxm,
}

impl Language {
    /// `None` for a `languageId` this server does not serve.
    ///
    /// An unrecognised id is answered rather than assumed: the caller still tracks the document,
    /// and every language-specific request returns empty. Guessing a front end for an unknown
    /// buffer would answer it with diagnostics from a language it is not written in.
    #[must_use]
    pub fn from_language_id(id: &str) -> Option<Self> {
        match id {
            "redextape" => Some(Language::Source(Source::Redextape)),
            "redextape_c" => Some(Language::Source(Source::C)),
            "redextape_ml" => Some(Language::Source(Source::Ml)),
            "redextape_lambda" => Some(Language::Lambda),
            "redextape_tm" => Some(Language::Tm),
            "redextape_rxm" => Some(Language::Rxm),
            _ => None,
        }
    }

    /// Every static diagnostic this form's front end reports over `src`.
    ///
    /// This adds no analysis of its own. All four of these are already written, already tested, and
    /// already consumed by the web UI. The CLI consumes the `.rxt` and `.tm` ones and the `.rxm` parse's;
    /// it reads no λ text, and it reaches `.rxm`'s label checks through `Program::validate` instead
    /// (below). Each returns the same spanned `Diagnostic`.
    ///
    /// **`.rxm` ADDS ITS LABEL MARKS TO THE PARSE'S DIAGNOSTICS**: a jump to a label nothing
    /// defines, a label defined twice, a label name the printer cannot write. The parser accepts
    /// all three and `Program::validate` refuses all three, so `redextape run` refuses the file;
    /// `rxm_label_diagnostics` is the same check with spans, and the index it reads outlives a parse
    /// that fails, so both kinds show together.
    #[must_use]
    pub fn diagnostics(self, src: &str) -> Vec<Diagnostic> {
        self.diagnostics_with(src, redextape_core::language::Options::default())
    }

    /// `diagnostics`, with a source form parsed under `options`. Only the rxML front end reads them.
    #[must_use]
    pub fn diagnostics_with(self, src: &str, options: redextape_core::language::Options) -> Vec<Diagnostic> {
        match self {
            Language::Source(l) => redextape_core::diagnostics_with(l, options, src),
            Language::Lambda => redextape_core::lambda::parse_lambda(src).1,
            Language::Tm => redextape_core::tm::parse_tm_file(src).diagnostics().to_vec(),
            Language::Rxm => {
                let (doc, nav) = redextape_core::tm::parse_rxm_nav(src);
                let mut all = doc.diagnostics;
                all.extend(redextape_core::tm::rxm_label_diagnostics(&nav));
                all
            }
        }
    }

    /// The formatted form of `src`, or `None` when it does not parse or its language has no printer.
    ///
    /// **`None` IS NOT AN ERROR PATH, IT IS THE ANSWER.** The formatter is `print ∘ parse` for every
    /// form that has a printer, so a file that does not parse has nothing to print from. Returning the input
    /// unchanged would be indistinguishable to the editor from a file already formatted, and
    /// returning a partial print would hand the editor a truncated buffer. `Server::formatting` answers
    /// `null` for it, which is what LSP says "no edits" is.
    ///
    /// For `.tm` and `.rxm` the comments survive formatting, which is the reason formatting
    /// these two forms is offered at all.
    #[must_use]
    pub fn format(self, src: &str) -> Option<String> {
        match self {
            Language::Source(l) => redextape_core::format_in(l, src, redextape_core::printer::MAX_WIDTH)?.ok(),
            Language::Lambda => {
                let mut text =
                    redextape_core::lambda::print_lambda(redextape_core::lambda::parse_lambda(src).0.as_ref()?);
                // This printer writes a term and not a file, while a file usually ends with a newline, which each
                // format would take off. The other forms answer what their printer wrote, since `redextape fmt`
                // writes exactly that; it formats no λ term.
                if src.ends_with('\n') {
                    text.push_str(if src.ends_with("\r\n") { "\r\n" } else { "\n" });
                }
                Some(text)
            }
            Language::Tm => redextape_core::tm::parse_tm_file(src).print(),
            Language::Rxm => redextape_core::tm::print_rxm_doc(&redextape_core::tm::parse_rxm_full(src)),
        }
    }

    /// What hover says at `offset`, or `None` when this form has nothing to say there.
    ///
    /// **THE FOURTH ONE-CALL-INTO-CORE, AND IT DECIDES AS LITTLE AS THE OTHER THREE.** `.rxlambda`
    /// answers `None` for the reason `nav` does and one more: `LambdaTerm` carries no span on any
    /// variant, so there is nothing to resolve a document position against. That is a designed gap,
    /// asserted by a test rather than left as an omission.
    ///
    /// **`nav` IS `doc.nav`, PASSED THROUGH RATHER THAN REBUILT.** Building it inside core's three
    /// functions would be a full re-parse on every hover request, on top of the one `Document::nav`
    /// already pays and caches per version. `Document::hover` passes its own `nav` straight
    /// through; core uses it instead of building its own.
    #[must_use]
    pub fn hover(
        self,
        src: &str,
        offset: usize,
        nav: Option<&NameIndex>,
    ) -> Option<redextape_core::hover::HoverAnswer> {
        match self {
            Language::Source(l) => redextape_core::hover::source(l, src, offset, nav),
            Language::Tm => redextape_core::hover::tm(src, offset, nav),
            Language::Rxm => redextape_core::hover::rxm(src, offset, nav),
            Language::Lambda => None,
        }
    }

    /// What renames a name in this form, or `None` for a form with no index: `.rxlambda`. `options` are
    /// `diagnostics_with`'s, so that a rename is held to the errors the editor shows.
    #[must_use]
    pub fn rename_form(self, options: redextape_core::language::Options) -> Option<redextape_core::rename::Form> {
        use redextape_core::rename::Form;
        match self {
            Language::Source(l) => Some(Form::Source(l, options)),
            Language::Tm => Some(Form::Tm),
            Language::Rxm => Some(Form::Rxm),
            Language::Lambda => None,
        }
    }

    /// What can be written at `offset`, best first, or `None` where nothing is offered.
    ///
    /// Core answers for the source forms and leaves the other three out. It takes no index, unlike
    /// `hover`: `Document::nav`'s is of the text as it stands, and a half-written program is completed
    /// from a text of its own.
    #[must_use]
    pub fn complete(self, src: &str, offset: usize) -> Option<Vec<redextape_core::complete::Item>> {
        match self {
            Language::Source(l) => redextape_core::complete::source(l, src, offset),
            Language::Tm | Language::Rxm | Language::Lambda => None,
        }
    }

    /// The name-span index for this form, or `None` for a form that has none.
    ///
    /// **`None` IS NOT AN EMPTY INDEX.** An empty index says "this document contains no names",
    /// which is a claim about the document; `None` says "this server cannot answer navigation
    /// for this form", which is a claim about the server. `.rxlambda` waits on a term type that
    /// carries no source positions at all.
    ///
    /// `.rxt` answers `None` for a second reason: a document above `MAX_TOKENS` is refused by the
    /// parser before it runs, so there is no tree to index. `.tm` and `.rxm` are line-oriented and
    /// have no such cap, which makes this asymmetry `.rxt`'s alone.
    #[must_use]
    pub fn nav(self, src: &str) -> Option<NameIndex> {
        match self {
            Language::Tm => Some(redextape_core::tm::parse_tm_file_nav(src).1),
            Language::Rxm => Some(redextape_core::tm::parse_rxm_nav(src).1),
            Language::Source(l) => redextape_core::binder::nav(l, src),
            Language::Lambda => None,
        }
    }
}

/// The `SymbolKind` a document outline lists this definition as, or `None` for a definition an
/// outline should not list.
///
/// **THIS TAKES NO `Language`.** A per-form kind would let a form gain an index without gaining a
/// kind and report nothing in an outline, with no compile error. `DefKind` moves the answer to the
/// push site, so the match is exhaustive over kinds and a new one is a compile error here.
///
/// **`None` MEANS "NOT AN OUTLINE SYMBOL", NOT "NOT INDEXED".** A parameter must be in the index —
/// go-to-definition on one has to land — but an outline node per parameter is noise whether flat
/// or nested under its `fn`: a parameter's navigability is what the index is for, and that is a
/// different question from what belongs in a document's outline.
pub(crate) fn outline_kind(kind: DefKind) -> Option<SymbolKind> {
    match kind {
        // A TM state is a place the machine can be in; an rxm label names a point in a program.
        // `Class` and `Function` are the nearest of the protocol's fixed set.
        DefKind::State => Some(SymbolKind::Class),
        DefKind::Label | DefKind::Fn => Some(SymbolKind::Function),
        DefKind::Let => Some(SymbolKind::Variable),
        // A declared type and its constructors are what the protocol's `Enum` and `EnumMember` name, and a
        // C `enum` and its enumerators, named constants rather than constructors, are listed the same way.
        DefKind::SumType | DefKind::IntConsts => Some(SymbolKind::Enum),
        DefKind::Variant | DefKind::IntConst => Some(SymbolKind::EnumMember),
        // A `struct` lists its fields under it, by their extents.
        DefKind::RecordType => Some(SymbolKind::Struct),
        DefKind::Field => Some(SymbolKind::Field),
        // A type alias, rxC's `typedef` and rxML's abbreviation included, is another name for a type, which
        // the protocol's `TypeParameter` comes nearest to.
        DefKind::TypeAlias => Some(SymbolKind::TypeParameter),
        // A loop's label, like a parameter, is found from its uses; it names no part of a program to list.
        DefKind::Param | DefKind::TypeParam | DefKind::Pattern | DefKind::LoopLabel => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_filetypes_resolve_and_nothing_else_does() {
        // Each source language's id is core's own, so the editor and core cannot name one two ways.
        for l in Source::ALL {
            assert_eq!(Language::from_language_id(l.lsp_id()), Some(Language::Source(l)), "{l:?}");
        }
        assert_eq!(Language::from_language_id("redextape"), Some(Language::Source(Source::Redextape)));
        assert_eq!(Language::from_language_id("redextape_c"), Some(Language::Source(Source::C)));
        assert_eq!(Language::from_language_id("redextape_ml"), Some(Language::Source(Source::Ml)));
        assert_eq!(Language::from_language_id("redextape_lambda"), Some(Language::Lambda));
        assert_eq!(Language::from_language_id("redextape_tm"), Some(Language::Tm));
        assert_eq!(Language::from_language_id("redextape_rxm"), Some(Language::Rxm));

        // Not a near miss the server should be generous about: `rust` is a real `languageId` a
        // misconfigured client could send, and guessing a front end for it would answer a Rust
        // buffer with redextape diagnostics.
        assert_eq!(Language::from_language_id("rust"), None);
        assert_eq!(Language::from_language_id("redextape_"), None);
        assert_eq!(Language::from_language_id(""), None);
    }

    #[test]
    fn each_form_reports_the_diagnostics_its_own_front_end_reports() {
        // One erroring source per form, asserted against the front end directly rather than
        // against a message string — the dispatch is what is under test, not the wording.
        let rxt = "1 + true";
        assert_eq!(Language::Source(Source::Redextape).diagnostics(rxt), redextape_core::analyze(rxt).diagnostics);
        assert_ne!(Language::Source(Source::Redextape).diagnostics(rxt), [] as [redextape_core::Diagnostic; 0]);

        let lam = "λx.";
        assert_eq!(Language::Lambda.diagnostics(lam), redextape_core::lambda::parse_lambda(lam).1);
        assert_ne!(Language::Lambda.diagnostics(lam), [] as [redextape_core::Diagnostic; 0]);

        let tm = "tapes\n";
        assert_eq!(Language::Tm.diagnostics(tm), redextape_core::tm::parse_tm_full(tm).diagnostics);
        assert_ne!(Language::Tm.diagnostics(tm), [] as [redextape_core::Diagnostic; 0]);

        let rxm = "li\n";
        assert_eq!(Language::Rxm.diagnostics(rxm), redextape_core::tm::parse_rxm_full(rxm).diagnostics);
        assert_ne!(Language::Rxm.diagnostics(rxm), [] as [redextape_core::Diagnostic; 0]);
    }

    #[test]
    fn a_break_in_a_closure_in_a_loop_is_reported_over_the_break() {
        let src = "while true { let f = || { break; }; }";
        let errors: Vec<_> = Language::Source(Source::Redextape)
            .diagnostics(src)
            .into_iter()
            .filter(|d| d.severity == redextape_core::Severity::Error)
            .map(|d| (src[d.span.start..d.span.end].to_string(), d.message))
            .collect();
        assert_eq!(errors, [("break".to_string(), "`break` cannot leave a closure or `fn`".to_string())]);
    }

    /// rxm's label marks join the parse's own, and a parse that fails does not hide them: the one line
    /// that does not parse and the jump to nothing are both reported, in that order.
    #[test]
    fn rxm_reports_its_label_marks_beside_its_parse_errors() {
        let marked = |src: &str| {
            Language::Rxm
                .diagnostics(src)
                .into_iter()
                .map(|d| src[d.span.start..d.span.end].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(marked("f:\n\tjmp\tnowhere\n\thalt\n"), ["nowhere"]);
        assert_eq!(marked("f:\n\tjmp\tnowhere\n\tbogus\n"), ["\tbogus", "nowhere"]);
        assert_eq!(marked("f:\n\tjmp\tf\n\thalt\n"), Vec::<String>::new());
    }

    /// Clean. 7 newlines, 116 bytes, so the document ends at line 7, character 0.
    const TM_COMMENTS: &str = "\
; a machine
tapes 1
start q0

state q0:
  [a] -> write [b], move [R], goto q1 ; and a trailing one
state q1: accept
";

    /// Clean. Note the TAB after `li` — that is what the printer emits and what the
    /// existing `rxm_comments.rs` fixture uses.
    const RXM_COMMENTS: &str = "\
; a program
result Nat
f: ; the entry
    li\tr0, #1 ; and a trailing one
    ret
";

    #[test]
    fn each_form_formats_through_its_own_printer() {
        let rxt = "let   x=1;\nx+1";
        assert_eq!(Language::Source(Source::Redextape).format(rxt), redextape_core::format(rxt).ok());
        assert!(Language::Source(Source::Redextape).format(rxt).is_some());

        let lam = "λx.  x";
        let printed = redextape_core::lambda::parse_lambda(lam).0.as_ref().map(redextape_core::lambda::print_lambda);
        assert_eq!(Language::Lambda.format(lam), printed);
        assert!(Language::Lambda.format(lam).is_some());
    }

    /// An `assert` with its message formats as the printer spaces it, and an rxm `fail` line keeps its
    /// quoted message whole, `,` and `;` included, with its trailing comment after it.
    #[test]
    fn an_assert_and_a_fail_line_format_through_their_printers() {
        let rxt = "let x = 1;\nassert(x>0,\"m\");\nx";
        assert_eq!(
            Language::Source(Source::Redextape).format(rxt).as_deref(),
            Some("let x = 1;\nassert(x > 0, \"m\");\nx\n")
        );
        let rxm = "result Nat\n    li rr, #1\n    fail   \"a, b; c\" ; why\n    halt\n";
        assert_eq!(
            Language::Rxm.format(rxm).as_deref(),
            Some("result Nat\n\n    li\trr, #1\n    fail\t\"a, b; c\"  ; why\n    halt\n")
        );
    }

    #[test]
    fn formatting_keeps_the_comments_in_the_two_forms_that_have_them() {
        // Comments survive formatting these two forms — the files hand-writing is most plausible in.
        // This asserts the property from the consumer's side, which is where a regression would
        // actually be felt: nothing else in this crate would notice a printer that stably dropped them.
        let out = Language::Tm.format(TM_COMMENTS).expect("the fixture parses");
        assert!(out.contains("; a machine"), "own-line comment lost:\n{out}");
        assert!(out.contains("; and a trailing one"), "trailing comment lost:\n{out}");
        // The two assertions above would ALSO pass against a `format` that returned `src` unchanged
        // — `TM_COMMENTS` already holds both substrings verbatim. This one only the printer can
        // satisfy: it normalises the single space before a trailing comment to two, so a real
        // `print ∘ parse` round trip must differ from the input, byte for byte.
        assert_ne!(
            out, TM_COMMENTS,
            "format must answer with the PRINTER's output, not its input — the assertions above \
             would otherwise pass against a `format` that returned `src` unchanged"
        );

        let out = Language::Rxm.format(RXM_COMMENTS).expect("the fixture parses");
        assert!(out.contains("; a program"), "own-line comment lost:\n{out}");
        assert!(out.contains("; and a trailing one"), "trailing comment lost:\n{out}");
        // Same, and rxm's printer differs from its input twice over: the same trailing-comment
        // spacing, plus a blank line written before the `f:` label the fixture does not have.
        assert_ne!(
            out, RXM_COMMENTS,
            "format must answer with the PRINTER's output, not its input — the assertions above \
             would otherwise pass against a `format` that returned `src` unchanged"
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_not_formatted() {
        // There is no partial format. A file with an error has no machine, so nothing will print
        // it — and handing the editor a truncated buffer is worse than handing it nothing.
        assert_eq!(Language::Tm.format("tapes\n"), None);
        assert_eq!(Language::Rxm.format("li\n"), None);
        assert_eq!(Language::Lambda.format("λx."), None);

        // A PARSE error, not a type error. `redextape_core::format` calls `parser::parse_full` and
        // nothing else, so `1 + true` — which does not typecheck — formats perfectly well. This
        // assertion is about the file the printer has nothing to print from.
        assert_eq!(Language::Source(Source::Redextape).format("let x = "), None);
        assert!(Language::Source(Source::Redextape).format("1 + true").is_some(), "a type error still formats");
    }

    #[test]
    fn the_forms_with_a_navigation_index_and_the_ones_without() {
        assert!(Language::Tm.nav("tapes 1\nstart q0\nstate q0: accept\n").is_some());
        assert!(Language::Rxm.nav("f:\n\tret\n").is_some());
        assert!(Language::Source(Source::Redextape).nav("let x = 1;\nx\n").is_some(), "the binder pass ships here");
        // `.rxlambda` waits on a term type that carries no source positions at all. `None` is the
        // answer and not an empty index: an empty index would claim the file has no names in it.
        assert!(Language::Lambda.nav("λx. x").is_none());
        assert!(Language::Source(Source::C).nav("nat main() { nat x = 1; return x; }").is_some(), "the rxC front-end");
        assert!(Language::Source(Source::Ml).nav("let x = 1\nlet main = x\n").is_some(), "the rxML front-end indexes");
    }

    #[test]
    fn hover_reaches_core_for_every_dispatching_form_and_lambda_never_calls_in() {
        // What this proves is that `Language::hover`'s match has a LIVE arm for each of the three
        // non-Lambda forms that reaches `redextape_core::hover` at all, rather than a `Lambda`-only
        // path with the other three silently falling through to the same hard-coded `None`.
        // `hover_answers_content_only_through_the_matching_form` below is what proves WHICH arm —
        // this test's own job stays narrower: only that the call reaches core at all.
        //
        // Each fixture below is a position its own live handler genuinely has nothing to say
        // about — a directive or declaration KEYWORD, never an occurrence or a construct with
        // content — so a `None` answer here means "the arm ran and had nothing to add", not "the
        // arm never ran".
        assert_eq!(Language::Source(Source::Redextape).hover("let x = 1;\nx", 0, None), None);
        assert_eq!(Language::Tm.hover("tapes 1\nstart q0\nstate q0: accept\n", 0, None), None);
        // On the `result` directive keyword — rxm's own analogue of `.rxt`'s `let` and `.tm`'s
        // `tapes` above: a header line names no mnemonic and no label, so neither `instr_at` nor the
        // navigation index has anything here, unlike `"f:\n\tret\n"`, whose `f:` and `ret` both answer.
        assert_eq!(Language::Rxm.hover("result Nat\n", 0, None), None);
        // `.rxlambda` is the one arm that is deliberately hard-coded rather than dispatched — it
        // never reaches `redextape_core::hover` at all, which is the designed gap `Language::hover`'s
        // own doc comment names.
        assert_eq!(Language::Lambda.hover("λx. x", 0, None), None);
    }

    #[test]
    fn hover_answers_content_only_through_the_matching_form() {
        // `hover::rxt` answers content for a literal, which is exactly the disagreement a swapped
        // `Redextape`/`Tm` arm in `Language::hover` needs to be caught: feeding this `.rxt` source
        // through `Source(Redextape)` must answer something, and the SAME text through `Language::Tm`
        // or `Language::Rxm` must still answer `None`, a pair no crossed arm could satisfy.
        let src = "let x = 42;\nx\n";
        let at = src.find("42").expect("fixture holds it");
        assert!(
            Language::Source(Source::Redextape).hover(src, at, None).is_some(),
            "a literal must hover through Redextape"
        );
        assert_eq!(Language::Tm.hover(src, at, None), None);
        assert_eq!(Language::Rxm.hover(src, at, None), None);
    }

    /// A struct's source, in which each use of a type, a field and a shorthand is checked below.
    const RECORDS: &str = "struct P { x: Nat, y: Nat }\nfn mk(x: Nat) -> P { P { x, y: 2 } }\n\
                           let mut p: P = mk(1);\np.y = p.x;\np\n";

    /// The definition the name at the `n`th match of `needle` (from 0) resolves to, by its offset.
    fn resolves(src: &str, needle: &str, n: usize) -> Option<usize> {
        let nav = Language::Source(Source::Redextape).nav(src).expect("indexes");
        let at = src.match_indices(needle).nth(n).expect("fixture holds it").0;
        let (i, _) = nav.at(at)?;
        nav.definition_of(i).and_then(|d| nav.get(d)).map(|o| o.span.start)
    }

    /// Type uses, explicit labels, `p.x` and an assignment's segment resolve to their declarations,
    /// which name them among their references; a shorthand resolves to the variable it reads.
    #[test]
    fn a_struct_s_type_and_fields_resolve_to_their_declarations() {
        let src = RECORDS;
        let (p, x, y) = (7, 11, 19);
        assert_eq!(resolves(src, "P", 1), Some(p), "`-> P`");
        assert_eq!(resolves(src, "P", 2), Some(p), "the literal's `P`");
        assert_eq!(resolves(src, "P", 3), Some(p), "`: P`");
        assert_eq!(resolves(src, "y: 2", 0), Some(y), "the label `y`");
        assert_eq!(resolves(src, "p.x", 0).map(|_| ()), Some(()), "the root `p`");
        assert_eq!(resolves(src, "x;", 0), Some(x), "`p.x`'s `x`");
        assert_eq!(resolves(src, "y =", 0), Some(y), "the assigned segment `y`");
        let param = src.find("x: Nat)").unwrap();
        assert_eq!(resolves(src, "x, y", 0), Some(param), "the shorthand `x` reads the parameter");
        let nav = Language::Source(Source::Redextape).nav(src).unwrap();
        let refs = |def: usize| {
            let (i, _) = nav.at(def).unwrap();
            nav.references_to(i).map(|o| o.span.start).collect::<Vec<_>>()
        };
        assert_eq!(refs(y), [src.find("y: 2").unwrap(), src.find("y =").unwrap()], "`y`'s references");
        assert_eq!(refs(x), [src.find("x;").unwrap()], "`x`'s references, not the shorthand");
    }

    #[test]
    fn structs_and_enums_navigate_across_each_others_declarations() {
        let src = "struct Link<T> { next: Chain<T> }\n\
                   enum Chain<T> { End(T), Next(Link<T>) }\n\
                   let link = Link { next: Chain::End(true) };\n\
                   Chain::Next(Link { next: link.next })";
        let link = src.find("Link").unwrap();
        let chain = src.find("Chain<T> {").unwrap();
        let field = src.find("next:").unwrap();
        assert_eq!(resolves(src, "Chain<T>", 0), Some(chain), "struct field type");
        assert_eq!(resolves(src, "Link<T>", 1), Some(link), "enum variant field type");
        assert_eq!(resolves(src, "End", 1), src.find("End(T)"), "qualified variant");
        assert_eq!(resolves(src, "Next", 1), src.find("Next(Link"), "qualified variant");
        assert_eq!(resolves(src, "next:", 1), Some(field), "literal label");
        assert_eq!(resolves(src, "next }", 0), Some(field), "field read");
    }

    /// Hover on `P` shows its declaration, a field per line, and on a field its declared type.
    #[test]
    fn hover_shows_a_struct_s_declaration_and_a_field_s_type() {
        let src = RECORDS;
        let lang = Language::Source(Source::Redextape);
        let nav = lang.nav(src);
        let at = |needle: &str| src.find(needle).unwrap();
        for needle in ["P {", ": P"] {
            let p = lang.hover(src, at(needle) + needle.find('P').unwrap(), nav.as_ref()).expect("hover on `P`");
            assert_eq!(
                (p.title.as_str(), p.lines.as_slice()),
                ("struct P", &["x: Nat".to_string(), "y: Nat".to_string()][..])
            );
        }
        let x = lang.hover(src, at("x;"), nav.as_ref()).expect("hover on `p.x`'s `x`");
        assert_eq!((x.title.as_str(), x.lines.len()), ("x: Nat", 0));
    }

    /// A program of nested structs and a copy formats to itself through the editor, demo 9's form.
    #[test]
    fn a_struct_program_formats_to_itself() {
        let src = "struct In {\n    v: Nat,\n}\nstruct Out {\n    i: In,\n    w: Bool,\n}\n\
                   let mut o = Out { i: In { v: 1 }, w: true };\nlet before = o;\no.i.v = 7;\n(before.i.v, o)\n";
        let lang = Language::Source(Source::Redextape);
        assert_eq!(lang.format(src).as_deref(), Some(src));
        assert_eq!(lang.format(&src.replace('\n', " ")).as_deref(), Some(src));
    }

    #[test]
    fn an_outline_lists_functions_and_bindings_and_not_parameters() {
        // A parameter must be IN the index — go-to-definition on one has to land — but an outline
        // node per parameter is noise whether flat or nested under its `fn`: a parameter's
        // navigability is what the index is for. `None` here means "not an outline symbol", which
        // is why this is not called symbol_kind.
        assert_eq!(outline_kind(DefKind::Fn), Some(SymbolKind::Function));
        assert_eq!(outline_kind(DefKind::Let), Some(SymbolKind::Variable));
        assert_eq!(outline_kind(DefKind::Param), None);
        assert_eq!(outline_kind(DefKind::TypeParam), None);
        assert_eq!(outline_kind(DefKind::State), Some(SymbolKind::Class));
        assert_eq!(outline_kind(DefKind::Label), Some(SymbolKind::Function));
        assert_eq!(outline_kind(DefKind::Pattern), None);
        assert_eq!(outline_kind(DefKind::LoopLabel), None);
        assert_eq!(outline_kind(DefKind::SumType), Some(SymbolKind::Enum));
        assert_eq!(outline_kind(DefKind::Variant), Some(SymbolKind::EnumMember));
        assert_eq!(outline_kind(DefKind::RecordType), Some(SymbolKind::Struct));
        assert_eq!(outline_kind(DefKind::Field), Some(SymbolKind::Field));
        assert_eq!(outline_kind(DefKind::IntConsts), Some(SymbolKind::Enum));
        assert_eq!(outline_kind(DefKind::IntConst), Some(SymbolKind::EnumMember));
        assert_eq!(outline_kind(DefKind::TypeAlias), Some(SymbolKind::TypeParameter));
    }
}
