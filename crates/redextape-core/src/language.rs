//! Which language a source program is written in, the one parse dispatcher, and the display seam.
//!
//! **EVERY FRONT-END PARSES INTO THE SAME SURFACE AST** (`ast.rs`), and everything after the parse is
//! shared: the binder, typecheck, lints, desugar, Core and every backend. What differs per language is
//! the parse and the spelling of what is printed back to the user, so those are the two things this
//! module dispatches on. A front-end lane replaces only its own arms here; `frontend/` holds its code.

use crate::ast::Program;
use crate::diagnostic::Diagnostic;
use crate::ty::Ty;
use crate::value::Value;

/// One of the source languages that parse into `ast::Program`.
///
/// Serialized as its LSP id, the one name the editor, the web worker and the wasm exports share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Language {
    /// redextape's own syntax, `.rxt`.
    #[cfg_attr(feature = "serde", serde(rename = "redextape"))]
    Redextape,
    /// The rxC front-end, `.rxc`.
    #[cfg_attr(feature = "serde", serde(rename = "redextape_c"))]
    C,
    /// The rxML front-end, `.rxml`.
    #[cfg_attr(feature = "serde", serde(rename = "redextape_ml"))]
    Ml,
}

/// How the rxML front-end lowers a function of several parameters and an application of several
/// arguments. Every other language reads no option, so a mode never changes its parse.
///
/// Serialized by its name, which the CLI's flag and config key, the editor setting and the wasm
/// exports share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Currying {
    /// One parameter per lambda and one argument per call, as OCaml reads them: `curried`.
    #[default]
    #[cfg_attr(feature = "serde", serde(rename = "curried"))]
    Curried,
    /// A function takes all its written parameters, and an application of a name whose arity is known
    /// passes them in one call: `all-at-once`.
    #[cfg_attr(feature = "serde", serde(rename = "all-at-once"))]
    AllAtOnce,
}

impl Currying {
    /// Every mode, the default first.
    pub const ALL: [Currying; 2] = [Currying::Curried, Currying::AllAtOnce];

    /// The mode's one spelling.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Currying::Curried => "curried",
            Currying::AllAtOnce => "all-at-once",
        }
    }

    /// The mode `name` spells exactly, or `None`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Currying> {
        Currying::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// What a parse may be told beyond its language. The default is every entry point's reading before
/// options existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Options {
    /// Read by the rxML front-end only.
    pub currying: Currying,
}

/// What a parse is for, which decides whether a partial tree is an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseFor {
    /// A tree only when all of `src` parsed: whatever runs, lowers or prints a program must not see
    /// a partial one.
    Run,
    /// A tree whenever the parser ran, recovery included: the file navigation and hover are worth
    /// most on is the broken one being typed into.
    Nav,
}

impl Language {
    /// Every language, in declaration order.
    pub const ALL: [Language; 3] = [Language::Redextape, Language::C, Language::Ml];

    /// The language a file extension (no dot) names, matched ASCII-case-insensitively, or `None`.
    #[must_use]
    pub fn from_extension(ext: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.extension().eq_ignore_ascii_case(ext))
    }

    /// The language an LSP `languageId` names, or `None`.
    #[must_use]
    pub fn from_lsp_id(id: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.lsp_id() == id)
    }

    /// The file extension, without the dot.
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Language::Redextape => "rxt",
            Language::C => "rxc",
            Language::Ml => "rxml",
        }
    }

    /// The LSP `languageId`, which is also the Neovim filetype `plugin/redextape.lua` attaches the server to.
    #[must_use]
    pub fn lsp_id(self) -> &'static str {
        match self {
            Language::Redextape => "redextape",
            Language::C => "redextape_c",
            Language::Ml => "redextape_ml",
        }
    }

    /// What a message calls the language.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Language::Redextape => "redextape",
            Language::C => "rxC",
            Language::Ml => "rxML",
        }
    }

    /// THE parse dispatcher: `src` in this language, to the shared surface AST.
    ///
    /// A front-end that is not built answers no tree and one error at `0..0`, so every caller reports
    /// it as the parse error it is, and none of them needs to name the language to do so.
    #[must_use]
    pub fn parse(self, src: &str, purpose: ParseFor) -> (Option<Program>, Vec<Diagnostic>) {
        self.parse_with(src, purpose, Options::default())
    }

    /// `parse`, with `options` for the front-ends that read them.
    #[must_use]
    pub fn parse_with(self, src: &str, purpose: ParseFor, options: Options) -> (Option<Program>, Vec<Diagnostic>) {
        match self {
            Language::Redextape => match purpose {
                ParseFor::Run => crate::parser::parse(src),
                ParseFor::Nav => {
                    let (parsed, diagnostics) = crate::parser::parse_for_nav(src);
                    (parsed.map(|p| p.program), diagnostics)
                }
            },
            Language::C => crate::frontend::c::parse(src, purpose),
            Language::Ml => crate::frontend::ml::parser::parse(src, purpose, options.currying),
        }
    }

    /// A type, spelled as this language writes one.
    ///
    /// `ty::show` stays redextape's own printer: a `.tm` or `.rxm` header parses its output back.
    #[must_use]
    pub fn type_text(self, ty: &Ty) -> String {
        self.type_text_named(ty, &std::collections::HashMap::new())
    }

    /// `type_text`, with each variable `names` holds written as its name rather than `t{v}`: how a
    /// message spells a declared type parameter, `T`.
    #[must_use]
    pub fn type_text_named(self, ty: &Ty, names: &std::collections::HashMap<u32, String>) -> String {
        self.types_text(&[ty], names).pop().unwrap_or_default()
    }

    /// `type_text_named` for the types of one message, in order. ML names its variables `'a`, `'b`, …
    /// as the message first meets them, across all of `tys`, so a variable two types share keeps one
    /// name; redextape and C print each variable by its number already.
    #[must_use]
    pub fn types_text(self, tys: &[&Ty], names: &std::collections::HashMap<u32, String>) -> Vec<String> {
        match self {
            Language::Redextape => tys.iter().map(|ty| crate::ty::show_named(ty, names)).collect(),
            Language::C => tys.iter().map(|ty| crate::frontend::c::type_text(ty, names)).collect(),
            Language::Ml => crate::frontend::ml::display::types_text(tys, names),
        }
    }

    /// A pattern a `match` misses, spelled as this language writes one: `[_, _, ..]` or `_ :: _ :: _`.
    #[must_use]
    pub fn pattern_text(self, p: &crate::pattern::Pat) -> String {
        match self {
            Language::Redextape | Language::C => crate::pattern::show(p),
            Language::Ml => crate::frontend::ml::display::pattern_text(p),
        }
    }

    /// A value, spelled as this language writes one, or `None` where `value::format_value_capped` refuses it: past
    /// `budget` logical nodes, or a limit on its depth or its types.
    #[must_use]
    pub fn value_text(self, v: &Value, ty: &Ty, budget: usize) -> Option<String> {
        let spelling = match self {
            Language::Redextape => &crate::value::Spelling::REDEXTAPE,
            Language::C => &crate::value::Spelling::C,
            Language::Ml => &crate::frontend::ml::display::VALUES,
        };
        crate::value::format_value_spelled(v, ty, budget, spelling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// The fact program in redextape.
    const F: &str = "fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } }\nfact(4)\n";

    #[test]
    fn the_table_names_each_language_once() {
        let rows = [
            (Language::Redextape, "rxt", "redextape", "redextape"),
            (Language::C, "rxc", "redextape_c", "rxC"),
            (Language::Ml, "rxml", "redextape_ml", "rxML"),
        ];
        assert_eq!(rows.map(|r| r.0), Language::ALL);
        for (l, ext, id, label) in rows {
            assert_eq!((l.extension(), l.lsp_id(), l.label()), (ext, id, label));
            assert_eq!(Language::from_extension(ext), Some(l));
            assert_eq!(Language::from_extension(&ext.to_ascii_uppercase()), Some(l));
            assert_eq!(Language::from_lsp_id(id), Some(l));
        }
        assert_eq!(Language::from_extension("RxC"), Some(Language::C));
        // `.c` and `.ml` are other languages' files, and `.rxm` is a register-machine listing.
        for ext in ["c", "ml", "rxm", "tm", "", ".rxc"] {
            assert_eq!(Language::from_extension(ext), None, "{ext:?}");
        }
        // An LSP id is exact: the editor sends the filetype it registered.
        for id in ["REDEXTAPE_C", "redextape_rxm", "rxc", ""] {
            assert_eq!(Language::from_lsp_id(id), None, "{id:?}");
        }
    }

    /// The fact program in the rxC front-end.
    const C_F: &str =
        "nat fact(nat n) { if (n == 0) return 1; return n * fact(n - 1); }\nnat main() { return fact(4); }\n";

    #[test]
    fn c_runs_only_a_whole_parse_and_navigates_a_recovered_one() {
        let broken = "nat f(nat a) { return a";
        assert_eq!(Language::C.parse(broken, ParseFor::Run).0, None);
        let (tree, diagnostics) = Language::C.parse(broken, ParseFor::Nav);
        let tree = tree.expect("navigation reads a recovered tree");
        assert!(
            matches!(tree.block.stmts.first(), Some(crate::ast::Stmt::Fn { name, .. }) if name == "f"),
            "the open function is kept: {:?}",
            tree.block.stmts
        );
        assert!(!diagnostics.is_empty());
        let (tree, diagnostics) = Language::C.parse(C_F, ParseFor::Run);
        assert_eq!(diagnostics, Vec::new());
        assert_eq!(tree.map(|p| p.language), Some(Language::C));
        // The redextape program is not C: the rxC parse refuses it rather than reading it as redextape.
        assert_eq!(Language::C.parse(F, ParseFor::Run).0, None);
    }

    #[test]
    fn the_rxml_front_end_runs_only_a_whole_parse_and_navigates_a_recovered_one() {
        let ml = "let rec fact n = if n = 0 then 1 else n * fact (n - 1)\nlet main = fact 4\n";
        let (tree, diagnostics) = Language::Ml.parse(ml, ParseFor::Run);
        assert_eq!(diagnostics, Vec::new());
        assert_eq!(tree.map(|p| p.language), Some(Language::Ml));
        // The redextape program is not ML: it has no `let main`, and its `fn` is not a name.
        assert_eq!(Language::Ml.parse(F, ParseFor::Run).0, None);
        let broken = "let rec f x = x +\nlet main = f 1\n";
        assert_eq!(Language::Ml.parse(broken, ParseFor::Run).0, None);
        let (tree, diagnostics) = Language::Ml.parse(broken, ParseFor::Nav);
        assert!(tree.is_some(), "navigation reads a recovered tree");
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn redextape_runs_only_a_whole_parse_and_navigates_a_recovered_one() {
        let broken = "fn f(a) { a";
        assert_eq!(Language::Redextape.parse(broken, ParseFor::Run).0, None);
        let (tree, diagnostics) = Language::Redextape.parse(broken, ParseFor::Nav);
        assert!(tree.is_some(), "navigation reads a recovered tree");
        assert!(!diagnostics.is_empty());
        assert_eq!(Language::Redextape.parse(F, ParseFor::Run), crate::parser::parse(F));
        assert_eq!(Language::Redextape.parse(F, ParseFor::Run).0.map(|p| p.language), Some(Language::Redextape));
    }

    #[test]
    fn only_redextape_formats() {
        assert_eq!(crate::format_in(Language::Redextape, "1+2", 80), Some(Ok("1 + 2\n".to_string())));
        for l in [Language::C, Language::Ml] {
            assert_eq!(crate::format_in(l, "1+2", 80), None, "{l:?}");
        }
    }

    #[test]
    fn redextape_display_keeps_the_canonical_spelling() {
        let types = [Ty::List(Box::new(Ty::Nat)), Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))];
        let list =
            Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Cons(Rc::new(Value::Nat(2)), Rc::new(Value::Nil))));
        let l = Language::Redextape;
        for ty in &types {
            assert_eq!(l.type_text(ty), crate::ty::show(ty));
        }
        assert_eq!(l.value_text(&list, &types[0], 100), crate::value::format_value_capped(&list, &types[0], 100));
        assert_eq!(l.value_text(&list, &types[0], 1), None);
    }

    #[test]
    fn c_spells_types_and_values_as_c_writes_them() {
        let list_of = |t| Ty::List(Box::new(t));
        let list =
            Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Cons(Rc::new(Value::Nat(2)), Rc::new(Value::Nil))));
        assert_eq!(Language::C.type_text(&list_of(Ty::Nat)), "list<nat>");
        assert_eq!(Language::C.type_text(&Ty::Fun(vec![Ty::Nat], Box::new(Ty::Bool))), "bool(nat)");
        let names = std::collections::HashMap::from([(0, "T".to_string())]);
        assert_eq!(Language::C.type_text_named(&list_of(Ty::Var(0)), &names), "list<T>");
        assert_eq!(Language::Redextape.type_text_named(&list_of(Ty::Var(0)), &names), "List<T>");
        assert_eq!(Language::C.value_text(&list, &list_of(Ty::Nat), 100).as_deref(), Some("{1, 2}"));
        assert_eq!(Language::C.value_text(&Value::Nil, &list_of(Ty::Nat), 100).as_deref(), Some("{}"));
        let one = Rc::new(Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil)));
        let nested = Value::Cons(one, Rc::new(Value::Cons(Rc::new(Value::Nil), Rc::new(Value::Nil))));
        assert_eq!(Language::C.value_text(&nested, &list_of(list_of(Ty::Nat)), 100).as_deref(), Some("{{1}, {}}"));
        assert_eq!(Language::C.value_text(&list, &list_of(Ty::Nat), 1), None, "C keeps the budget");
    }

    #[test]
    fn c_display_preserves_named_result_definitions() {
        let src = "enum Item { Empty, Number(Nat) } struct Box<T> { items: List<T> } Box { items: [Item::Number(1)] }";
        let (program, _) = Language::Redextape.parse(src, ParseFor::Run);
        let ty = crate::typeck::result_type(&program.expect("parsed named result")).expect("typed named result");
        let value = crate::run(src).expect("evaluated named result");
        assert_eq!(Language::C.type_text(&ty), "Box<Item>");
        assert_eq!(Language::C.value_text(&value, &ty, 100).as_deref(), Some("Box { items: [Number(1)] }"));
        assert_eq!(Language::C.value_text(&value, &ty, 4), None);
    }

    #[test]
    fn the_rxml_display_arms_print_ml_spelling_within_the_same_budget() {
        let list =
            Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Cons(Rc::new(Value::Nat(2)), Rc::new(Value::Nil))));
        let nats = Ty::List(Box::new(Ty::Nat));
        assert_eq!(Language::Ml.type_text(&Ty::Int), "int");
        assert_eq!(Language::Ml.type_text(&nats), "nat list");
        assert_eq!(Language::Ml.type_text(&Ty::Fun(vec![Ty::Nat, Ty::Nat], Box::new(Ty::Nat))), "nat -> nat -> nat");
        assert_eq!(Language::Ml.value_text(&list, &nats, 100).as_deref(), Some("[1; 2]"));
        assert_eq!(Language::Ml.value_text(&list, &nats, 1), None, "the budget is the same one");
        let pair = Ty::Tuple(vec![Ty::Var(4), Ty::Var(4)]);
        let names = std::collections::HashMap::from([(9, "T".to_string())]);
        assert_eq!(
            Language::Ml.types_text(&[&pair, &Ty::List(Box::new(Ty::Var(9)))], &names),
            ["'a * 'a", "'t list"],
            "one namer for the message, and a declaration's parameter keeps its name, quoted"
        );
        assert_eq!(
            Language::Redextape.types_text(&[&pair, &Ty::Var(9)], &names),
            [crate::ty::show(&pair), "T".to_string()]
        );
    }

    #[test]
    fn an_rxml_value_with_a_negative_argument_reads_back() {
        let t = "type t = A of int | B of int * int\n";
        let r = "type r = { x : int }\ntype t = A of r\n";
        let cases = [
            ("", "Some (-1)"),
            ("", "Some (Some (-3))"),
            ("", "Some (-1, 2)"),
            ("", "Some [-1]"),
            ("", "[Some (-2); None]"),
            (t, "A (-1)"),
            (t, "B (-1, 2)"),
            (r, "A { x = -1 }"),
        ];
        let printed = cases.map(|(decl, text)| {
            let src = format!("{decl}let main = {text}\n");
            let (program, diagnostics) = Language::Ml.parse(&src, ParseFor::Run);
            assert_eq!(diagnostics, Vec::new(), "{src}");
            let ty = crate::typeck::result_type(&program.expect("a program")).expect("a typed result");
            let value = crate::run_in(Language::Ml, &src).expect("a value");
            Language::Ml.value_text(&value, &ty, 100).expect("within the budget")
        });
        assert_eq!(printed, cases.map(|(_, text)| text));
    }

    #[test]
    fn redextape_and_ml_navigate_hover_and_classify() {
        let zero = F.find("0 {").unwrap();
        assert!(crate::binder::nav(Language::Redextape, F).is_some());
        assert!(crate::hover::source(Language::Redextape, F, zero, None).is_some());
        assert!(!crate::analysis::classify(Language::Redextape, F).is_empty());
        let ml = "let x = 0\nlet main = x\n";
        assert!(crate::binder::nav(Language::Ml, ml).is_some());
        assert!(crate::hover::source(Language::Ml, ml, ml.find('0').unwrap(), None).is_some());
        assert!(!crate::analysis::classify(Language::Ml, ml).is_empty());
    }

    #[test]
    fn c_navigates_hovers_and_classifies() {
        let zero = C_F.find("0)").unwrap();
        assert!(crate::binder::nav(Language::C, C_F).is_some());
        assert!(crate::hover::source(Language::C, C_F, zero, None).is_some());
        assert!(!crate::analysis::classify(Language::C, C_F).is_empty());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn each_language_serializes_as_its_lsp_id() {
        for l in Language::ALL {
            assert_eq!(serde_json::to_value(l).unwrap(), serde_json::json!(l.lsp_id()), "{l:?}");
            assert_eq!(serde_json::from_value::<Language>(serde_json::json!(l.lsp_id())).unwrap(), l);
        }
    }
}
