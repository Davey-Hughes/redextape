//! The derive-site scanner each crate's `ts_bindings` gates run, and the JSDoc stripper the
//! `bigint` gate needs.
//!
//! **IT LIVES HERE BECAUSE THERE ARE SEVERAL CRATES TO SCAN AND ONE SCANNER IS THE POINT.**
//! `redextape-core`, `redextape-wire` and `redextape-clif` each declare types carrying `ts_rs::TS`, and
//! each needs the same coverage gate over its own sources. A second copy of that logic would drift from
//! the first the moment one is widened and the other is not, which is the same class of defect the gate
//! itself exists to catch. Parameterising by crate root costs one argument.
//!
//! **THE PANICS BELOW ARE THE PRODUCT, NOT A LIBRARY PATH THAT FORGOT TO RETURN `Result`.** This
//! module is a test gate: a source shape it cannot resolve must fail loudly, naming the file and
//! line, rather than be skipped. The workspace's `unwrap_used`/`expect_used`/`panic` lints are allowed
//! at module level for that reason, stated here rather than at each site. `clippy.toml`'s
//! `allow-*-in-tests` keys do not reach this code: these are free functions in a library crate, not
//! bodies of `#[test]` functions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use quote::ToTokens;
use syn::Token;
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;

/// The attributes a `cfg_attr` would apply, read WITHOUT parsing its predicate.
///
/// **`syn::Meta` CANNOT PARSE `cfg_attr(true, …)`, AND A BOOLEAN PREDICATE IS STABLE RUST.** Parsing
/// the whole argument list as `Punctuated<Meta, Comma>` therefore fails on ordinary source — which in
/// the gate guard would be a SILENT SKIP that walks a real attribute proc macro into a gate file with
/// every gate green, and on the field side a PANIC on a correct override. The predicate is not
/// something this module needs to understand, so it is consumed as opaque token trees up to the first
/// top-level comma and only the tail is parsed. A comma inside `all(a, b)` sits in a `Group` and is
/// never top-level, so nesting is handled by construction rather than by counting.
struct CfgAttrTail(Punctuated<syn::Meta, Token![,]>);

impl Parse for CfgAttrTail {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        while !input.is_empty() && !input.peek(Token![,]) {
            input.parse::<proc_macro2::TokenTree>()?;
        }
        if input.is_empty() {
            return Ok(Self(Punctuated::new()));
        }
        input.parse::<Token![,]>()?;
        Ok(Self(Punctuated::parse_terminated(input)?))
    }
}

/// The ts-rs field keys that say something about whether the field can be null.
///
/// **`optional` IS THE THIRD.** `ts-rs-macros` 12.0.1 documents it on `FieldAttr`'s `Optional`:
/// `#[ts(optional)]` turns `t: Option<T>` into `t?: T`, and only `#[ts(optional = nullable)]` turns
/// it into `t?: T | null`. So the bare flag drops the null exactly as `ts(type = "number")` does, on
/// a boundary where `serde_wasm_bindgen` really does put `null` in the value rather than omitting the
/// key.
///
/// **`skip` AND `flatten` ARE NOT ON THIS LIST AND ARE NOT SILENTLY IGNORED EITHER — THEY ARE A
/// DIFFERENT DEFECT.** `#[ts(skip)]` removes the field from the generated type altogether, which is
/// wrong about the wire in a way this rule does not describe (the field is present, not null), and
/// `#[ts(flatten)]` restructures rather than renullifies. `inline` and `rename` change neither.
/// Naming them is the point: a reader must not infer from a three-element list that every other key
/// is safe.
const NULLABILITY_KEYS: [&str; 3] = ["type", "as", "optional"];

/// Refuse the caller's gate file if it has started declaring types of its own.
///
/// **ONE WALK IN THIS MODULE SKIPS THAT FILE ENTIRELY, AND A WHOLE-FILE SKIP IS SAFE ONLY WHILE THE
/// FILE HOLDS NOTHING THAT WALK WOULD WANT TO READ.** The nullability rule does not skip it — see
/// [`assert_overrides_match_field_nullability`]. The walk that does is
/// [`ts_deriving_type_names_in_crate`], which is textual by design and genuinely cannot read a gate
/// file's `use ts_rs::TS;` without failing its own canonical-line check. **So this guard protects
/// one scan, and the honest question to ask of it is whether that scan could stop needing it too.**
/// A gate file declares no `pub struct` or `pub enum`, so it has no derive site and no field for an
/// override to sit on; a type moved INTO it would be invisible to every check in the binary that
/// scans for it. The exclusion exists because a gate file legitimately mentions `ts_rs` — the trait
/// import `export_to_string` needs — which is not a derive site and would otherwise fail the sibling
/// scan on its own correctness.
///
/// This is asserted rather than commented, for the reason this module's header gives about shared
/// implementations. It is called from one walk — the textual one — and the doc above says why.
fn assert_scanner_file_declares_no_types(path: &Path) {
    let own_src = fs::read_to_string(path).unwrap();

    // THE QUESTION IS NOT "DOES THIS FILE DECLARE A TYPE" BUT "CAN THIS FILE PRODUCE ONE", AND THE
    // SECOND IS THE ONLY ONE WORTH ASKING OF A FILE THE TEXTUAL WALK SKIPS WHOLE. So this refuses
    // every construct that can bring a declaration in AT MODULE SCOPE — a type, a module, an
    // item-position macro, or an attribute not known to be inert — rather than trying to recognise
    // the declaration itself.
    //
    // **MODULE SCOPE IS THE WHOLE OF IT.** `rustc` does not collect `#[test]` items nested in a
    // function body — it warns `unnameable_test_items` — so `ts-rs`'s generated `export_bindings_*`
    // test never runs and no file is written for a type declared there. None of the macro positions
    // (statement, expression, `impl`, trait, `extern` and type) can place an item at module scope, so
    // checking them would buy nothing while costing false reds on `env!`, `debug_assert_eq!`,
    // `format_args!` and every `std::`-qualified spelling.
    #[derive(Default)]
    struct Declares {
        ty: Option<&'static str>,
        item_macro: bool,
        module: bool,
        foreign_attr: Option<String>,
    }
    // Attributes that cannot expand to anything. Anything else — including every attribute proc-macro,
    // which `syn` reports as an ordinary `Item::Fn`/`Item::Mod`/`Item::Const` carrying an attribute and
    // which no amount of parsing can distinguish from an inert one — is refused. A whitelist, for the
    // blacklist-versus-whitelist reason this module's sibling records.
    // This is a list and a list goes stale; the refusal names the construct, so the next is added
    // deliberately rather than discovered.
    const INERT: [&str; 21] = [
        "allow",
        "deny",
        "warn",
        "expect",
        "forbid",
        "cfg",
        "cfg_attr",
        "test",
        "should_panic",
        "ignore",
        "doc",
        "inline",
        "must_use",
        "track_caller",
        "deprecated",
        "cold",
        "repr",
        "non_exhaustive",
        // The three `#[unsafe(...)]` wraps in edition 2024.
        "no_mangle",
        "export_name",
        "link_section",
    ];
    impl Declares {
        /// **THROUGH `cfg_attr`, BECAUSE `cfg_attr` CAN WALK A REAL PROC MACRO PAST THIS.**
        /// `#[cfg_attr(all(), wasm_bindgen::prelude::wasm_bindgen)]` compiles and expands, but
        /// `visit_attribute` sees only the OUTER attribute, `cfg_attr` is inert, and `syn` never
        /// surfaces what is nested inside its tokens. This is the identical class `ts_keys_under` in
        /// this same file handles for the key scan.
        ///
        /// **AND THE PATH MUST BE A SINGLE SEGMENT.** Matching only the LAST one would let
        /// `#[tokio::test]`, `#[async_std::test]` and `#[actix_rt::test]` — ordinary attribute
        /// proc-macros that expand to arbitrary items — answer to `test`. A qualified path is refused
        /// whatever its tail says, which also refuses `#[rustfmt::skip]`; that is the safe direction,
        /// and the message says which construct was refused so the reader can add it deliberately
        /// rather than by accident.
        fn check_meta(&mut self, meta: &syn::Meta) {
            let path = meta.path();
            let single = path.segments.len() == 1 && path.leading_colon.is_none();
            let name = path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            // `#[unsafe(no_mangle)]` is edition 2024's REQUIRED spelling of otherwise-inert built-in
            // attributes, and `syn` reports it as a list whose path is `unsafe`. Refusing it names a
            // construct the author did not write. Its contents are attributes with no predicate, so
            // every one of them is checked.
            if single && name == "unsafe" {
                if let syn::Meta::List(list) = meta
                    && let Ok(inner) = list.parse_args_with(Punctuated::<syn::Meta, Token![,]>::parse_terminated)
                {
                    for nested in &inner {
                        self.check_meta(nested);
                    }
                } else {
                    self.foreign_attr = Some("an unsafe(…) wrapper this scan cannot read".to_string());
                }
                return;
            }
            if single && name == "cfg_attr" {
                if let syn::Meta::List(list) = meta {
                    // NOT `if let Ok(…)`: that would be a silent skip, and `#[cfg_attr(true, <proc macro>)]`
                    // — which compiles — is exactly what it would skip, walking a real attribute proc macro
                    // past this whitelist with every gate green. Everywhere else this module treats an
                    // attribute it cannot read as a refusal.
                    match list.parse_args_with(CfgAttrTail::parse).map(|t| t.0) {
                        Ok(tail) => {
                            for nested in &tail {
                                self.check_meta(nested);
                            }
                        }
                        Err(e) => {
                            self.foreign_attr = Some(format!("a cfg_attr this scan cannot read ({e})"));
                        }
                    }
                }
                return;
            }
            if !(single && INERT.contains(&name.as_str())) {
                self.foreign_attr = Some(path.to_token_stream().to_string().replace(' ', ""));
            }
        }
    }
    impl<'ast> syn::visit::Visit<'ast> for Declares {
        fn visit_item_struct(&mut self, _: &'ast syn::ItemStruct) {
            self.ty = Some("struct");
        }
        fn visit_item_enum(&mut self, _: &'ast syn::ItemEnum) {
            self.ty = Some("enum");
        }
        fn visit_item_union(&mut self, _: &'ast syn::ItemUnion) {
            self.ty = Some("union");
        }
        fn visit_item_macro(&mut self, _: &'ast syn::ItemMacro) {
            self.item_macro = true;
        }
        fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {
            self.module = true;
        }
        fn visit_attribute(&mut self, node: &'ast syn::Attribute) {
            self.check_meta(&node.meta);
        }
    }
    // FAIL CLOSED: a gate file that does not parse must not leave every flag false and re-bless the
    // whole-file skip in silence. `check_source` panics on the identical condition, and its doc
    // explains why a parse failure must never be a skip.
    let parsed = syn::parse_file(&own_src).unwrap_or_else(|e| {
        panic!(
            "{} does not parse as Rust ({e}), so this scan cannot tell what it can produce — and it \
             is the file the textual walk in this module skips whole. A parse failure here must be \
             a refusal, never a pass.",
            path.display()
        )
    });
    let mut found = Declares::default();
    syn::visit::Visit::visit_file(&mut found, &parsed);

    let refusal = if let Some(kind) = found.ty {
        Some(format!(
            "declares a `{kind}` of its own, at some visibility — a `ts_rs::TS` derive or a field \
             override attached to a type declared HERE is invisible to every gate in this binary"
        ))
    } else if found.module {
        Some(
            "declares a `mod`, which can bring in a whole file this scan never opens — \
             `#[path = \"../../elsewhere.rs\"] mod m;` resolves outside the crate root and spells no \
             type name here"
                .to_string(),
        )
    } else if found.item_macro {
        Some(
            "contains an item-position macro — an invocation OR a `macro_rules!` definition; `syn` \
             reports both as `Item::Macro` and reads neither's tokens, so what it produces cannot be \
             known from here"
                .to_string(),
        )
    } else {
        found.foreign_attr.as_ref().map(|attr| {
            format!(
                "carries the item attribute `#[{attr}]`, which is not on this scan's list of \
                 attributes known to expand to nothing. An attribute proc-macro is reported by `syn` \
                 as an ordinary item carrying an attribute, so a parse cannot tell it from an inert one"
            )
        })
    };

    assert!(
        refusal.is_none(),
        "{} {}. That makes this module's whole-file self-exclusion unsafe. Move whatever needs it \
         into an ordinary crate source file, which the textual walk reads like any other — or, if \
         this really belongs in a gate file, the exclusion needs rethinking rather than one more \
         construct added to what it tolerates.",
        path.display(),
        refusal.unwrap_or_default()
    );
}

/// The one literal line every exported type in the crate being scanned must carry, verbatim, to be recognized as
/// exported: a feature-gated derive of `ts_rs::TS` with the crate path spelled out in full, paired
/// with the export flag, both inside one `cfg_attr`. `ts_deriving_type_names_in_crate` treats ANY
/// OTHER line that mentions the bytes `ts_rs` as a failure — see that function's doc for why that is a
/// whitelist and not one more banned spelling.
pub const CANONICAL_TS_DERIVE: &str = "#[cfg_attr(feature = \"ts\", derive(ts_rs::TS), ts(export))]";

/// The name of every type in the crate being scanned carrying [`CANONICAL_TS_DERIVE`], resolved by scanning
/// FORWARD from that line, past any further attribute lines and doc-comment lines, to the
/// `pub struct NAME` / `pub enum NAME` line it sits above.
///
/// THIS IS A TEXTUAL CHECK OVER THE CRATE'S OWN SOURCES, NOT A PARSE OF THE LANGUAGE.
///
/// **THIS IS A WHITELIST OVER EVERY MENTION OF `ts_rs`, NOT A BLACKLIST OF SPELLINGS TO REFUSE.** A
/// blacklist can only ever enumerate the spellings someone has already thought of, and there is
/// always one more.
///
/// So this asks the opposite question. Every line in the scanned crate's own `.rs` files — every file
/// at or below `crate_root`, `target/` excluded as build output, which is `src/`, `tests/`,
/// `benches/`, `examples/`, and any loose file sitting beside `Cargo.toml`, not `src/` alone — that
/// contains the literal bytes `ts_rs` — checked first, before any of the reasoning below runs, so the
/// check is over the BYTES the crate name itself must appear as, not over any one shape a derive or
/// import could take — must equal [`CANONICAL_TS_DERIVE`] EXACTLY, or the scan panics. `use ts_rs;`,
/// `use ::ts_rs;`, `use ts_rs as tsrs;`, `derive(Default, ts_rs::TS)`, and
/// every spelling nobody has thought of yet all share the one property this scan actually tests for:
/// none of them IS the canonical line, byte for byte. Closing the ALIAS-AND-IMPORT CLASS this way — by
/// asking every mention of the crate name to be one exact line, rather than trying to enumerate what it
/// must not be — is what stops a review round from finding one more spelling INSIDE A FILE THIS SCAN
/// ALREADY READS. It says nothing at all about a file this scan never opens — that is a different
/// class of gap, named below rather than conflated with this one.
///
/// **THE WALK COVERS THE WHOLE CRATE, NOT `src/` ALONE.** `pub use ts_rs::TS;` in
/// `crates/redextape-core/tsalias.rs` — a file directly under `crate_root`, never under `src/` —
/// pulled in via `#[path = "../tsalias.rs"] pub mod tsalias;` in `src/lib.rs`, then
/// `derive(crate::tsalias::TS)` on a new type with a `u64` field: the derive line itself carries no
/// `ts_rs` bytes (it names `crate::tsalias::TS`), and the one line that does — `pub use ts_rs::TS;` —
/// sits in a file a `src/`-only scan never reads. Walking the whole crate (below) closes exactly this
/// route: `tsalias.rs` is a file this scan opens, so its `pub use ts_rs::TS;` line fails the
/// canonical-line check like any other non-canonical mention. A `src/`-only scan would miss a derive
/// placed directly in `tests/` or `benches/`, not routed through `src/` at all, the same way.
///
/// WHAT THIS WHITELIST ACTUALLY GUARANTEES, AND WHAT REMAINS OUTSIDE IT, NAMED RATHER THAN DENIED. It
/// guarantees that every line in the scanned crate's own `.rs` files mentioning `ts_rs` is the one
/// canonical derive line, spelled exactly one way — so the whole alias/import class above (any name for
/// the crate or the item other than the literal one this scan matches) cannot compile silently past it,
/// from ANY file this scan reads; a build that tries fails the test binary outright, every time, rather
/// than needing the next spelling named first. It does NOT guarantee no derive can dodge the scan by a
/// route that never writes the bytes `ts_rs` in any `.rs` file this scan opens. Three such routes are
/// named, not denied.
///
/// A `Cargo.toml` rename of the `ts-rs` dependency (a different key in `[dependencies]` with
/// `package = "ts-rs"`, e.g. `bindgen = { package = "ts-rs" }`) routes every derive through a path —
/// `bindgen::TS` — that contains neither `ts_rs` nor the canonical line; this scan reads `.rs` source
/// text and never opens `Cargo.toml`, so such a derive is invisible to it, not refused by it. A macro
/// that expanded to `derive(...ts_rs::TS...)` only at its call site would hide the token from the TEXT
/// this function reads, since nothing here expands macros — the call site itself carries no `ts_rs`
/// bytes.
///
/// **A `#[path = "..."]` THAT RESOLVES OUTSIDE `crate_root` pulls in a file this walk never opens, and
/// IS THE THIRD ROUTE.** The walk starts at `crate_root` and reads only what sits at or below it — it
/// has no notion of Rust's module system at all, and does not RESOLVE `#[path]` in either direction: a
/// loose file inside the tree is read because it physically sits there, not because the walk followed
/// anything to find it, and a file outside the tree stays unread for the identical reason, regardless
/// of how many `#[path]` attributes name it. `#[path = "../../tsalias.rs"]` in `src/lib.rs`, resolving
/// to `crates/tsalias.rs` — one directory ABOVE `crate_root`, one level further out than the
/// whole-crate walk above already covers — reproduces the prior gap exactly, one level higher. **THIS
/// SCAN IS NOT WIDENED TO CLOSE IT.** A wider walk starting one directory higher is defeated by the
/// same construction moved one directory higher still, forever. The honest boundary is that this walk
/// reads `.rs` files by physical location under one root and does not, and cannot without parsing Rust
/// itself, resolve where a `#[path]` attribute sends the compiler.
///
/// None of the three is closed by this scan; each would need a different mechanism entirely (reading
/// `Cargo.toml`, expanding macros, or resolving `#[path]` the way `rustc` does) to see.
///
/// **The structural alternative, for whoever wants this class actually closed, is `ts-rs`'s own derive
/// macro, not a wider text scan.** `derive(TS)` emits one `export_bindings_*` test per exported type, so
/// filtering `--list`'s own output for that prefix counts them without shelling out to a second `cargo`
/// (see the lock hazard below): `cargo test -p redextape-core --features ts --lib export_bindings --
/// --list` reads one test more under every construction above (the crate-alias, the `src/`-only gap,
/// and this `#[path]`-outside-the-root gap alike) than on a clean tree. The filtered count comes from
/// macro expansion, which sees every derive site `rustc` compiles, not from source text a `#[path]` or
/// a `Cargo.toml` rename can route around. **This gate does not shell out to that
/// count instead, for a reason worth keeping rather than rediscovering: a test binary invoking
/// `cargo test`/`cargo` while it is itself running under `cargo nextest run`/`cargo test` is a
/// build-lock hazard** — cargo holds a lock on the target directory for the duration of a
/// build or test invocation, and a nested invocation launched from inside a running test contends for
/// that same lock, at best serializing this gate behind an unpredictable second build and at worst
/// deadlocking, depending on the invoking harness. The text scan above pays for avoiding that hazard
/// with the routes named above; the `--list` count would not need widening, at the cost of introducing
/// exactly the hazard this paragraph names.
///
/// And a doc comment or attribute shape `resolve_item_name` does not recognize is a PANIC, not a pass —
/// loud, but still a shape this heuristic cannot parse the way `rustc` can. What this scan is actually
/// measured against is the sabotage runs recorded against
/// `docs/superpowers/plans/2026-08-30-wire-type-generation-core-types.md`'s Task 2 Step 5 — read that for
/// the counterexamples this construction has been checked against, not this comment's word for it, and the
/// re-runs of those same sabotages recorded against
/// `docs/superpowers/plans/2026-08-31-wire-type-generation-wasm-types.md`'s Task 1 Step 6.
///
/// EVERY LINE THIS FUNCTION DOES NOT RECOGNIZE IS A PANIC NAMING THE FILE AND LINE, NEVER A SKIP. A
/// `continue` on an unrecognized line is exactly the defect this rules out — see `resolve_item_name`,
/// which this delegates the forward scan to and which is where that rule is enforced.
pub fn ts_deriving_type_names_in_crate(crate_root: &Path, scanner_path: &Path) -> BTreeSet<String> {
    fn walk(dir: &Path, self_path: &Path, names: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                // `target/` is the one directory under a crate root that is build output rather than
                // source — normally it lives at the workspace root instead, but a `CARGO_TARGET_DIR`
                // override could put one here, and it is large enough that walking into it by accident
                // would be its own kind of bug. Nothing else under a crate root is excluded by
                // directory: `tests/`, `benches/`, `examples/`, and any loose file beside `Cargo.toml`
                // are all Rust source this scan reads.
                if path.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
                walk(&path, self_path, names);
            } else if path == self_path {
                // THE CALLER'S OWN GATE FILE, BY THE PATH IT PASSES AS `scanner_path` — the one
                // file-level exclusion, and it is not a `src/`-shaped carve-out reopening the gap
                // above. `use ts_rs::TS;` at the top of the caller's gate file is the trait import
                // `export_to_string()` needs, present for a reason that has nothing to do with a
                // derive site: that file is a SCANNER's caller, not a candidate for the sabotage it
                // scans for. Widening the walk to include `tests/` (above) would otherwise make the
                // caller's gate file fail its own check on its own legitimate import — a false
                // positive, not a caught sabotage. The exclusion is safe precisely because the
                // caller's gate file declares no `pub struct`/`pub enum` of its own for a derive to
                // attach to; a sabotage that smuggled a real exported type into that gate file would
                // need to add one first, and every other file in the crate — including every other
                // file under `tests/` — is still read.
                //
                // THAT LAST CLAIM IS ENFORCED HERE, NOT MERELY OBSERVED IN THIS COMMENT. A `pub
                // struct`/`pub enum` appended to that same gate file would be exactly the sabotage
                // described above: the exclusion above hides it from the scan, so a `#[cfg_attr(feature
                // = "ts", derive(ts_rs::TS), ts(export))]` attached to it would generate a real
                // `export_bindings_*` test — running in this same binary, alongside the two gates that
                // cannot see it — with neither gate ever asking about it. Read the gate file's own
                // source and refuse the silent exclusion the moment that property stops holding, rather
                // than trusting the comment above to stay true.
                //
                // The assertion itself is [`assert_scanner_file_declares_no_types`]; this exclusion and
                // its guard are this scan's alone.
                assert_scanner_file_declares_no_types(&path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let src = fs::read_to_string(&path).unwrap();
                let lines: Vec<&str> = src.lines().collect();
                for (i, line) in lines.iter().enumerate() {
                    if !line.contains("ts_rs") {
                        continue;
                    }
                    assert!(
                        line.trim() == CANONICAL_TS_DERIVE,
                        "{}:{} mentions `ts_rs` on a line that is not the canonical derive attribute \
                         ({line:?}). This gate treats {CANONICAL_TS_DERIVE:?}, written verbatim at a \
                         type's derive site, as the ONLY line in the scanned crate's own `.rs` files \
                         allowed to mention `ts_rs` — an import (`use ts_rs::TS;` then bare `derive(TS)`), a \
                         crate alias (`use ts_rs as tsrs;` then `derive(tsrs::TS)`), a differently- \
                         shaped derive list, or any other spelling all fail this assertion, because \
                         every one of them would let a derive site avoid ever writing the exact line \
                         this scan looks for. Spell the canonical line out exactly, \
                         unmodified, at the derive site. An ordinary ts-rs key this line does not \
                         carry — `rename`, or any other `ts(...)` key — is not banned: put it on a \
                         SECOND `#[cfg_attr(feature = \"ts\", ts(...))]` line below this one, which \
                         this scan never touches because it does not mention `ts_rs`, and which \
                         `resolve_item_name` already skips over as just another attribute line.",
                        path.display(),
                        i + 1
                    );
                    names.insert(resolve_item_name(&path, &lines, i));
                }
            }
        }
    }
    let mut names = BTreeSet::new();
    walk(crate_root, scanner_path, &mut names);
    names
}

/// From `lines[marker]`, a line containing the literal path `ts_rs::TS`, scan forward over any further
/// attribute lines (`#[...]`) and doc-comment lines (`///...`) to the item they sit above, and return
/// its name. Handles the marker sitting anywhere inside a longer `derive(...)` list
/// (`derive(Default, ts_rs::TS)`), and the derive on its own `cfg_attr` line with `ts(export)` on a
/// separate `cfg_attr` line below it — those intervening attribute lines are skipped, not mistaken for
/// a second marker, because only a line containing `ts_rs::TS` itself triggers a call here.
///
/// PANICS, NAMING `path` AND THE LINE, AT THE FIRST LINE THAT FITS NONE OF: another attribute, a doc
/// comment, or `pub struct NAME` / `pub enum NAME` — including running off the end of the file. A
/// shape this function does not recognize must be loud, never a silently skipped line.
fn resolve_item_name(path: &Path, lines: &[&str], marker: usize) -> String {
    let mut i = marker + 1;
    loop {
        let Some(line) = lines.get(i) else {
            panic!(
                "{}:{} carries `ts_rs::TS` but no `pub struct NAME` / `pub enum NAME` line followed \
                 before the file ended. Teach this fixture the new shape.",
                path.display(),
                marker + 1
            );
        };
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with("///") {
            i += 1;
            continue;
        }
        let after_keyword = trimmed.strip_prefix("pub struct ").or_else(|| trimmed.strip_prefix("pub enum "));
        return match after_keyword {
            Some(rest) => rest
                .split(|c: char| c.is_whitespace() || c == '{' || c == '<' || c == '(')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    panic!(
                        "{}:{} carries `ts_rs::TS` but line {} has no type name after `pub \
                         struct`/`pub enum`: {line:?}",
                        path.display(),
                        marker + 1,
                        i + 1
                    )
                })
                .to_string(),
            None => panic!(
                "{}:{} carries `ts_rs::TS` but line {} is neither another attribute, a doc comment, \
                 nor `pub struct NAME` / `pub enum NAME`: {line:?}. Teach this fixture the new shape.",
                path.display(),
                marker + 1,
                i + 1
            ),
        };
    }
}

/// `ts` with every JSDoc block `export_to_string` copied verbatim from a Rust doc comment removed, so
/// a scan over the result asks about the generated declaration and not about prose a doc comment
/// happens to contain. `ts-rs` (without the `format` feature, which neither scanned crate enables)
/// always opens a block on a line that is exactly `/**`, closes it on a line that is exactly ` */`,
/// and writes every line between as ` * ...` or ` *` — verified against `redextape-core`'s own
/// generated output, which already carries a doc comment on `LambdaState` — so matching on those three
/// exact forms is precise, not a prefix heuristic that could also eat a declaration line.
pub fn without_doc_comments(ts: &str) -> String {
    let mut kept = String::new();
    let mut in_doc_comment = false;
    for line in ts.lines() {
        let trimmed = line.trim();
        if !in_doc_comment && trimmed == "/**" {
            in_doc_comment = true;
            continue;
        }
        if in_doc_comment {
            if trimmed == "*/" {
                in_doc_comment = false;
            }
            continue;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    kept
}

/// Panics naming the first type in `generated` (a type's name, and the file `export_to_string`
/// returns for it) whose declaration, outside the JSDoc [`without_doc_comments`] removes, carries
/// `bigint`.
pub fn assert_no_generated_type_carries_bigint(generated: &[(&str, String)]) {
    for (name, ts) in generated {
        assert!(
            !without_doc_comments(ts).contains("bigint"),
            "{name} generates `bigint`. A `u64`/`i64` field crosses this boundary as a JS number, so \
             it needs an override — `#[cfg_attr(feature = \"ts\", ts(type = \"number\"))]` for a bare \
             field, or `ts(type = \"number | null\")` for one behind an `Option`, because \
             `ts(type = ...)` replaces the WHOLE field type rather than the integer inside it. \
             Generated:\n{ts}"
        );
    }
}

/// Panics unless the names in `generated` are exactly the types [`ts_deriving_type_names_in_crate`]
/// finds deriving `ts_rs::TS` under `crate_root`, whose gate file is `tests/ts_bindings.rs`: a name
/// missing from either side is named in the message.
pub fn assert_generated_covers_every_derive_site(crate_root: &Path, generated: &[(&str, String)]) {
    let in_src = ts_deriving_type_names_in_crate(crate_root, &crate_root.join("tests").join("ts_bindings.rs"));
    let in_gate: BTreeSet<String> = generated.iter().map(|(name, _)| name.to_string()).collect();

    let missing_from_gate: Vec<&String> = in_src.difference(&in_gate).collect();
    let stale_in_gate: Vec<&String> = in_gate.difference(&in_src).collect();

    assert!(
        missing_from_gate.is_empty() && stale_in_gate.is_empty(),
        "`generated()` and this crate's `ts_rs::TS` derive sites disagree. Carry the derive but are \
         missing from `generated()`: {missing_from_gate:?}. Listed in `generated()` but no longer carry \
         the derive: {stale_in_gate:?}. Add the new type to `generated()`, or remove the stale entry — \
         or, if the derive was written in some other form, make the two agree."
    );
}

/// Refuse any ts-rs field override whose replacement disagrees with whether the Rust field is an
/// `Option`, in either direction.
///
/// **BOTH RUST GATES PASS ON THE DEFECT THIS EXISTS FOR.** `ts(type = "...")` substitutes the WHOLE
/// field type, `Option` and all, so `ts(type = "number")` on an `Option<u64>` generates `number` and
/// silently drops the `| null` that `None` puts on the wire. `no_generated_type_carries_bigint` finds
/// no `bigint` in `number`, and `the_gate_covers_every_exported_type` reads which types carry the
/// derive, never a field. What catches it is `tsc`, and only while a consumer assigns a literal `null`
/// to the field.
///
/// **THIS PARSES RUST WITH `syn`.** A text scan of this rule is defeated by ordinary Rust, and every
/// such defeat is a silent pass: a qualified `std::option::Option<u64>` read as not-an-`Option`; two
/// `ts(...)` groups on one line, of which only the first is read; an anchor sitting inside an
/// attribute opened on an earlier line; a `'"'` char literal, which really appears in
/// `redextape-core`'s tests, taken for an open string. **[`ts_deriving_type_names_in_crate`] records
/// the decision not to widen a text scan; this is that decision applied here, and the inversion is
/// not a wider scan but a parser.** Every one of those defects is a question about Rust's grammar,
/// which is closed, finite, and already answered by the crate `ts-rs` itself uses to read these
/// same attributes.
///
/// **THE SIBLING SCAN STAYS TEXTUAL ON PURPOSE, AND THE DIFFERENCE IS NOT INCONSISTENCY.** That one
/// asks whether a line IS one exact string, byte for byte — a question with no grammar in it, and one
/// whose answer must not depend on a parser agreeing that the line means what it says. This one asks
/// what type a field has and which attributes sit on it, which is a question only a parser can answer.
/// Two mechanisms in one module, each matched to its question.
///
/// **THIS WALK SKIPS NOTHING.** Both gate files quote `ts(type = ...)` inside their own assertion
/// messages. **A parser does not care.** Every one of those occurrences is a string literal or a doc
/// comment and not one is an attribute — which is the property that matters, stated instead of a
/// count, because the count differs between the two files and nothing gates either. So this walk
/// reads both gate files like any other source and both gates stay green. **Not skipping the file
/// closes the whole class of ways past a guard protecting a skip instead of refusing its members one at a
/// time**, including the members nobody has found yet. [`assert_scanner_file_declares_no_types`] serves
/// [`ts_deriving_type_names_in_crate`] alone, which is textual and genuinely cannot read a gate file's
/// `use ts_rs::TS;` without failing its own canonical-line check.
///
/// A consequence worth stating rather than leaving to be discovered: a type declared IN a gate file
/// with a bad override is caught by this rule directly, rather than only refused by the sibling's
/// guard.
///
/// **THE RULE, OVER THE KEYS THAT SAY ANYTHING ABOUT NULL** — see [`NULLABILITY_KEYS`] for a field's own, and
/// [`check_fields`] for the `optional_fields` it inherits. A field is an `Option` exactly when its override claims
/// a null, and any disagreement is a panic: `ts(type = "X")` claims one when `X` has a top-level `null` union
/// member, `ts(as = "Y")` when `Y` parses as a Rust `Option`, and `ts(optional)` as `= nullable`, or as
/// `= false` on an `Option`, which it leaves as it is — the bare flag generates `field?: T` and drops it.
///
/// **WHAT THIS DOES NOT COVER, NAMED RATHER THAN DENIED.** A field with NO override and no inherited
/// `optional_fields` is never examined: ts-rs maps `Option` to `| null` on its own, and nothing here
/// would notice that changing. Nullability INSIDE a generic is invisible — `CellRuleView::read`
/// is `Vec<Option<Symbol>>`, and an override rewriting the element type passes a rule that asks only
/// whether the field's own outermost type is an `Option`. A `type` alias for an `Option` reads as
/// not-an-`Option`, because `syn` parses one file and resolves no names. And a field introduced by a
/// macro is invisible, because nothing here expands macros — the same boundary the sibling scan names.
///
/// **AN OVERRIDE WRITTEN ON AN ENUM VARIANT RATHER THAN ON A FIELD IS NOT SEEN.** `ts-rs-macros`'s
/// `VariantAttr` carries `type` and `as` keys of its own, so that is a real override and not a mistake
/// the compiler would catch — this rule reads no variant key but `optional_fields`. What a
/// variant-level override does to the nullability of the variant's payload has not been measured, and a
/// rule guessing at it would be an unmeasured mechanism. Named here, pinned by a test, and left open.
pub fn assert_overrides_match_field_nullability(crate_root: &Path) {
    fn walk(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
                walk(&path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                check_source(&path, &fs::read_to_string(&path).unwrap());
            }
        }
    }
    walk(crate_root);
}

/// Every field in `src`, checked against the overrides on it. Split out from the walk so the rule can
/// be driven from source fixtures that never touch the filesystem.
///
/// A file that does not parse is a PANIC, not a skip: every file this walk opens is a file `rustc`
/// compiles, so a parse failure means this scan and the compiler disagree about the source — which is
/// exactly the condition under which its answers stop meaning anything.
fn check_source(path: &Path, src: &str) {
    let file = syn::parse_file(src).unwrap_or_else(|e| {
        panic!(
            "{} does not parse as Rust ({e}), so this scan cannot say anything about the overrides \
             in it. Every file this walk opens is one the compiler accepts, so this means the scan \
             and `rustc` disagree about the source rather than that the source is broken.",
            path.display()
        )
    });
    syn::visit::Visit::visit_file(&mut FieldWalk { path }, &file);
}

/// **THE WALK IS `syn`'s OWN VISITOR, NOT A HAND-WRITTEN DESCENT, AND THAT IS THE FIX FOR ONE CLASS
/// AND NOT FOR EVERY ONE.** The visitor does NOT make the two gates in this binary unable to answer
/// differently about the same type: that is FALSE for a type declared through an item-position
/// macro — `syn` reads the invocation as `Item::Macro` and never enters its tokens, while the
/// sibling's line-based scan resolves forward to the `pub struct` inside it and finds it. The gate
/// file is protected from that by [`assert_scanner_file_declares_no_types`]'s item-position-macro
/// refusal; ANY OTHER file in a scanned crate is not, and the macro boundary below is where that is
/// named. A hand-written descent leaves the next container out: a type declared in a nested block,
/// a closure body, a match arm, a `const _: () = { … }` initializer, or a `union` — all ordinary
/// Rust, and every one of them a silent pass. Each has the same witness: the sibling
/// [`ts_deriving_type_names_in_crate`] is line-based and finds a derive wherever it sits, so the
/// two gates in one binary would answer differently about the same type. Implementing `Visit` and
/// overriding only the three item kinds that HAVE fields makes "did you remember to descend into X"
/// stop being a question this code can get wrong.
struct FieldWalk<'a> {
    path: &'a Path,
}

impl<'ast> syn::visit::Visit<'ast> for FieldWalk<'_> {
    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        let owner = node.ident.to_string();
        let container = optional_fields_on(self.path, &owner, &node.attrs);
        check_fields(self.path, &owner, &node.fields, &container);
        syn::visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        let on_enum = optional_fields_on(self.path, &node.ident.to_string(), &node.attrs);
        for variant in &node.variants {
            let owner = format!("{}::{}", node.ident, variant.ident);
            let on_variant = optional_fields_on(self.path, &owner, &variant.attrs);
            let container = if on_variant.is_empty() { &on_enum } else { &on_variant };
            check_fields(self.path, &owner, &variant.fields, container);
        }
        syn::visit::visit_item_enum(self, node);
    }

    // ts-rs derives `TS` for no union, so no `optional_fields` can reach one's fields.
    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        check_fields(self.path, &node.ident.to_string(), &syn::Fields::Named(node.fields.clone()), &[]);
        syn::visit::visit_item_union(self, node);
    }
}

/// Each `optional_fields` value among a struct's, an enum's or a variant's own `ts(...)` keys.
fn optional_fields_on(path: &Path, owner: &str, attrs: &[syn::Attribute]) -> Vec<Option<String>> {
    ts_keys_on(path, owner, attrs).into_iter().filter(|(key, _)| key == "optional_fields").map(|(_, v)| v).collect()
}

/// A tuple field has no name, so it is reported by its index.
///
/// **`container` HOLDS THE `optional_fields` VALUES OF THE FIELDS' STRUCT, OR OF THEIR VARIANT ELSE
/// ITS ENUM**, one per occurrence, each judged alone as a field's own keys are. `ts-rs-macros` 12.0.1
/// gives that key to each field with no `optional` or `type` of its own, in any field list but a
/// newtype's, as the field's `optional`; inherited, it does nothing to a field that is not an
/// `Option`. So only its bare form can drop a null, and only from an `Option` field.
fn check_fields(path: &Path, owner: &str, fields: &syn::Fields, container: &[Option<String>]) {
    let newtype = matches!(fields, syn::Fields::Unnamed(f) if f.unnamed.len() == 1);
    for (index, field) in fields.iter().enumerate() {
        let name = field.ident.as_ref().map_or_else(|| index.to_string(), ToString::to_string);
        let keys = ts_keys_on(path, &format!("{owner}.{name}"), &field.attrs);
        for (key, value) in &keys {
            if NULLABILITY_KEYS.contains(&key.as_str()) {
                check_override(path, owner, &name, key, value.as_deref(), &field.ty);
            }
        }
        let own = keys.iter().any(|(key, _)| key == "optional" || key == "type");
        if !newtype && !own && container.contains(&None) && type_is_option(&field.ty) {
            panic!(
                "{}: `{owner}.{name}: {}` takes the bare `ts(optional_fields)` on its struct, enum or \
                 variant, which generates `field?: T` for an `Option` field with no `optional` or \
                 `type` of its own. That says the KEY MAY BE ABSENT, but this boundary sends the key \
                 with a `null` in it. Write `optional_fields = nullable` there instead, or give this \
                 field `ts(optional = nullable)` or `ts(optional = false)`, each of which keeps the null.",
                path.display(),
                field.ty.to_token_stream()
            );
        }
    }
}

/// Every `ts(...)` key on one field or container, from a bare `#[ts(...)]` and from inside any
/// `#[cfg_attr(...)]`. `site` names it in a panic.
fn ts_keys_on(path: &Path, site: &str, attrs: &[syn::Attribute]) -> Vec<(String, Option<String>)> {
    let mut found = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("ts") {
            found.extend(ts_keys_in(path, site, &attr.meta));
        } else if attr.path().is_ident("cfg_attr") {
            let inner = attr.parse_args_with(CfgAttrTail::parse).map(|t| t.0).unwrap_or_else(|e| {
                panic!(
                    "{}: `{site}` carries a `cfg_attr` whose contents this scan cannot \
                         read ({e}). This module's stated rule is that an unreadable attribute is a \
                         panic and never a skip.",
                    path.display()
                )
            });
            found.extend(ts_keys_under(path, site, inner.iter()));
        }
    }
    found
}

/// The `ts(...)` keys among `metas`, descending through any further `cfg_attr` nesting.
///
/// **A NESTED `cfg_attr` IS ORDINARY RUST.**
/// `#[cfg_attr(feature = "a", cfg_attr(feature = "ts", ts(type = "number")))]` compiles, reaches the
/// derive with both features on, and drops the `| null` exactly as the flat form does — while a scan
/// looking one level inside `cfg_attr` would find no `ts` key and move on, a silent pass. Recursion
/// closes it for any depth rather than for the one depth somebody thought of, which is the
/// blacklist-versus-whitelist lesson [`ts_deriving_type_names_in_crate`]'s doc records.
fn ts_keys_under<'a>(
    path: &Path,
    site: &str,
    metas: impl Iterator<Item = &'a syn::Meta>,
) -> Vec<(String, Option<String>)> {
    let mut found = Vec::new();
    for meta in metas {
        if meta.path().is_ident("ts") {
            found.extend(ts_keys_in(path, site, meta));
        } else if meta.path().is_ident("cfg_attr") {
            let syn::Meta::List(list) = meta else {
                panic!(
                    "{}: `{site}` carries a `cfg_attr` whose nested entry is not a list \
                     ({}), which this scan cannot read. Skipping it silently is the defect this \
                     module refuses everywhere else.",
                    path.display(),
                    meta.path().to_token_stream()
                )
            };
            let inner = list.parse_args_with(CfgAttrTail::parse).map(|t| t.0).unwrap_or_else(|e| {
                panic!(
                    "{}: `{site}` carries a nested `cfg_attr` this scan cannot read \
                         ({e}). An attribute it cannot read is one it cannot check.",
                    path.display()
                )
            });
            found.extend(ts_keys_under(path, site, inner.iter()));
        }
    }
    found
}

fn ts_keys_in(path: &Path, site: &str, meta: &syn::Meta) -> Vec<(String, Option<String>)> {
    let syn::Meta::List(list) = meta else {
        panic!(
            "{}: `{site}` carries a bare `ts` attribute with no key list, which this scan \
             cannot read. Skipping it silently is the defect this module refuses everywhere else.",
            path.display()
        )
    };
    match syn::parse2::<TsKeys>(list.tokens.clone()) {
        Ok(keys) => keys.0,
        Err(e) => panic!(
            "{}: `{site}` carries a `ts(...)` attribute this scan cannot read ({e}). A key \
             it cannot read is a key it cannot check, so this is a panic rather than a skip.",
            path.display()
        ),
    }
}

/// The key list inside one `ts(...)`, parsed the way ts-rs itself parses it.
///
/// **`Ident::parse_any`, BECAUSE `type` IS A KEYWORD**, which is why `syn::Meta` cannot be used for
/// the inside of these attributes even though it reads the outside of them perfectly well.
///
/// **A VALUE MAY BE AN UNQUOTED IDENT, AND REQUIRING QUOTES BREAKS THE ONE SPELLING THAT COMPILES.**
/// `ts-rs-macros` reads `optional`'s argument with `Ident::parse_any`, so `optional = nullable` is
/// the correct form and `optional = "nullable"` does not compile. A parser demanding a string
/// literal panics `cannot parse` on the only spelling a real crate can contain, and a fixture using
/// the quoted form proves nothing, being a shape no compiling tree can hold.
struct TsKeys(Vec<(String, Option<String>)>);

impl Parse for TsKeys {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut keys = Vec::new();
        while !input.is_empty() {
            let key = syn::Ident::parse_any(input)?.to_string();
            let value = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                if input.peek(syn::LitStr) {
                    Some(input.parse::<syn::LitStr>()?.value())
                } else {
                    // A container's `rename` and `export_to` take any expression, so an unquoted
                    // value runs to the next top-level comma. One ident reads as its own name.
                    let mut tokens = proc_macro2::TokenStream::new();
                    while !input.is_empty() && !input.peek(Token![,]) {
                        tokens.extend([input.parse::<proc_macro2::TokenTree>()?]);
                    }
                    Some(tokens.to_string())
                }
            } else if input.peek(syn::token::Paren) {
                // A container's `concrete(..)` and `repr(..)` take a list, which no rule here reads.
                input.parse::<proc_macro2::TokenTree>()?;
                None
            } else {
                None
            };
            keys.push((key, value));
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(Self(keys))
    }
}

/// Whether `ty` is an `Option<...>` at its outermost layer, by the last segment of its path.
///
/// `Option<T>`, `std::option::Option<T>` and `::core::option::Option<T>` all answer yes, because a
/// path's meaning is in its last segment and `syn` hands over the segments rather than a string to
/// match a prefix against.
fn type_is_option(ty: &syn::Type) -> bool {
    // `(Option<u64>)` is the same type as `Option<u64>`, and `rustfmt` preserves the parens. Without
    // this the field side would be a silent pass and the `as` side — which lives inside a string
    // literal, where no lint reaches it — a false red.
    // TO A FIXED POINT, not one layer: `((Option<u64>))` is the same type too, and a single `match`
    // would let it through silently. The reasoning applies at every depth, so the code should.
    let mut ty = ty;
    while let syn::Type::Paren(_) | syn::Type::Group(_) = ty {
        ty = match ty {
            syn::Type::Paren(p) => &p.elem,
            syn::Type::Group(g) => &g.elem,
            _ => unreachable!(),
        };
    }
    let syn::Type::Path(path) = ty else {
        return false;
    };
    path.path
        .segments
        .last()
        .is_some_and(|seg| seg.ident == "Option" && matches!(seg.arguments, syn::PathArguments::AngleBracketed(_)))
}

/// `ts_type` with any parentheses that enclose the whole of it removed, to a fixed point.
///
/// A WHOLE union may be parenthesised, and then nothing splits at depth zero: `(number | null)` and
/// `(null | number)` would both read as non-nullable and panic the gate on correct TypeScript.
/// Matching depth is what keeps `(a) | (b)` alone — its first `(` closes before the end, so it
/// encloses nothing.
fn strip_enclosing_parens(ts_type: &str) -> &str {
    let mut out = ts_type.trim();
    while out.starts_with('(') && out.ends_with(')') {
        let mut depth = 0i32;
        let mut encloses = true;
        for (i, c) in out.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 && i + 1 != out.len() {
                        encloses = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if !encloses {
            break;
        }
        out = out[1..out.len() - 1].trim();
    }
    out
}

/// Whether `ts_type` has `null` as a TOP-LEVEL member of its TypeScript union.
///
/// **`ends_with(" | null")` IS ONE EXACT SPELLING, AND ORDINARY ONES FAIL IT.**
/// `ts(type = "null | number")` and `ts(type = "number|null")` both admit null in TypeScript, and
/// `rustfmt` never reaches inside a string literal to normalise either. Splitting the union at depth
/// zero asks the question the rule is about rather than matching one way of writing the answer, and
/// it is still not a search for the bytes `null`: `"'null' | number"`, whose first member is a
/// string-literal type, is not a union admitting `null`.
///
/// **`=>` AND `->` DO NOT CLOSE A GENERIC.** Counting their `>` as a closer would leave the depth at
/// -1 by the time the top-level `|` was reached in `((x: number) => void) | null`, so no member would
/// be split off and a correct override would be reported as a violation.
fn union_admits_null(ts_type: &str) -> bool {
    let ts_type = strip_enclosing_parens(ts_type);
    let bytes = ts_type.as_bytes();
    let mut depth = 0i32;
    let mut start = 0;
    let mut members = Vec::new();
    let mut ended_at_arrow = false;
    // QUOTED SPANS ARE SKIPPED. A TypeScript string-literal type may contain any character, so
    // `'=>' | null` and `'>' | null` are ordinary nullable unions — and a depth-zero `=>` ENDS the
    // scan, so a quoted arrow would terminate it before the `null` member was ever reached: a false
    // red on correct source, panicking the gate.
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in ts_type.char_indices() {
        if let Some(q) = quote {
            // Escapes are honoured, because `'it\'s' | null` otherwise closes the span at the
            // backslashed quote, reopens it at the real one, and swallows the top-level `|`.
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '<' | '(' | '[' | '{' => depth += 1,
            // A `>` that closes an ARROW is not a closer. At depth zero it ends the search outright:
            // everything after it is the return type, so `(x: number) => void | null` is a function
            // returning `void | null` rather than a nullable function. Parenthesise the function type
            // and the `=>` sits at depth > 0, where it is merely skipped.
            '>' if i > 0 && bytes[i - 1] == b'=' => {
                if depth == 0 {
                    ended_at_arrow = true;
                    break;
                }
            }
            '>' if i > 0 && bytes[i - 1] == b'-' => {}
            '>' | ')' | ']' | '}' => depth -= 1,
            '|' if depth == 0 => {
                members.push(&ts_type[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if !ended_at_arrow {
        members.push(&ts_type[start..]);
    }
    // A MEMBER MAY ITSELF BE A PARENTHESISED UNION, so this recurses rather than string-comparing.
    // `number | (null)` fails a bare comparison, and `number | (null | undefined)` fails a paren trim,
    // because stripping the parens leaves a union and not the word. Recursion terminates because it
    // only happens when `strip_enclosing_parens` actually removed something.
    members.iter().any(|m| {
        let trimmed = m.trim();
        let inner = strip_enclosing_parens(trimmed);
        inner == "null" || (inner.len() < trimmed.len() && union_admits_null(inner))
    })
}

/// The rule itself, in both directions, over each key in [`NULLABILITY_KEYS`].
fn check_override(path: &Path, owner: &str, field_name: &str, key: &str, value: Option<&str>, field_ty: &syn::Type) {
    let is_option = type_is_option(field_ty);
    let claims_null = match (key, value) {
        // `optional` is a FLAG, and its bare form is the wrong one: `#[ts(optional)]` generates
        // `t?: T`, which says the key may be ABSENT — while this boundary sends the key with a `null`
        // in it. `optional = nullable` keeps the null, and `optional = false` leaves the type as is.
        ("optional", Some("false")) => is_option,
        ("optional", v) => v == Some("nullable"),
        ("type", Some(v)) => union_admits_null(v),
        // PARSED AS A RUST TYPE AND ASKED THE SAME QUESTION THE FIELD IS ASKED, rather than matched
        // against a prefix. `ts(as = ...)` names a Rust type, so `syn` can read it exactly.
        ("as", Some(v)) => {
            let parsed = syn::parse_str::<syn::Type>(v).unwrap_or_else(|e| {
                panic!(
                    "{}: `{owner}.{field_name}` has `ts(as = \"{v}\")`, which does not parse as a \
                     Rust type ({e}). `as` names a type ts-rs routes the field through, so a value \
                     that is not one cannot be checked and cannot have compiled either.",
                    path.display()
                )
            });
            type_is_option(&parsed)
        }
        _ => false,
    };
    if is_option == claims_null {
        return;
    }
    // Each key is wrong by a DIFFERENT mechanism, and saying so is the point of the message: an
    // explanation that fits one arm and is quietly false for another teaches the next reader the
    // wrong thing about the attribute they are holding.
    let mechanism = match key {
        "type" => {
            "`ts(type = ...)` replaces the WHOLE field type, `Option` and all, rather than the part \
             of it that needed changing"
        }
        "as" => {
            "`ts(as = ...)` routes the field through the named Rust type's own `TS` impl, so it is \
             THAT type's optionality that reaches the wire type, not the field's"
        }
        _ => {
            "`ts(optional)` generates `field?: T`, which says the KEY MAY BE ABSENT — but this \
             boundary sends the key with a `null` in it, so the two describe different wires. \
             `ts(optional = nullable)` generates `field?: T | null` and does not"
        }
    };
    let remedy = match (is_option, key) {
        (true, "type") => {
            "the field is an `Option`, so the override must say so too — give it a top-level `null` \
             union member, as in `\"number | null\"`"
        }
        (true, "as") => {
            "the field is an `Option`, so the type this routes through must be one as well: \
             `ts(as = \"Option<...>\")`, which carries the optionality in the Rust type by \
             construction"
        }
        (true, _) => {
            "the field is an `Option`, so this must be `ts(optional = nullable)` or `ts(optional = false)`, \
             each of which keeps the null"
        }
        (false, "type") => {
            "the field is not an `Option`, so nothing on the wire can be null and the override must \
             not claim otherwise — drop the `null` member"
        }
        (false, "as") => {
            "the field is not an `Option`, so nothing on the wire can be null and the type this \
             routes through must not be one either — drop the `Option<...>` wrapper"
        }
        (false, _) => "the field is not an `Option`, so `optional` has nothing to describe here — remove it",
    };
    let written = match value {
        Some(v) => format!("ts({key} = \"{v}\")"),
        None => format!("ts({key})"),
    };
    panic!(
        "{}: `{owner}.{field_name}: {}` carries `{written}`, and the two disagree about whether the \
         field can be null. {mechanism}. Here, {remedy}.",
        path.display(),
        field_ty.to_token_stream()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source fixture as `check_source` sees it: a path that only appears in panic messages, and
    /// text that never reaches a compiler.
    fn check(src: &str) {
        check_source(Path::new("fixture.rs"), src);
    }

    /// Two `Option<u64>` fields, `A::a` overridden to the TypeScript type `a_type` and `B::b` to
    /// `b_type`, through `check`.
    fn check_two_overrides(a_type: &str, b_type: &str) {
        check(&format!(
            r#"
pub struct A {{
    #[cfg_attr(feature = "ts", ts(type = "{a_type}"))]
    pub a: Option<u64>,
}}

pub struct B {{
    #[cfg_attr(feature = "ts", ts(type = "{b_type}"))]
    pub b: Option<u64>,
}}
"#
        ));
    }

    /// The guard run on `src` written to a real `gate.rs` in a fresh scratch directory named `name`.
    fn guard(name: &str, src: &str) {
        let dir = crate::ScratchDir::new(name).unwrap();
        let file = dir.join("gate.rs");
        std::fs::write(&file, src).unwrap();
        assert_scanner_file_declares_no_types(&file);
    }

    #[test]
    fn an_option_field_whose_override_keeps_the_null_passes() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_option_field_whose_override_drops_the_null_panics() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    #[test]
    fn a_bare_field_overridden_to_number_passes() {
        check(
            r#"
pub struct TmState {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub step: u64,
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "is not an `Option`")]
    fn a_bare_field_whose_override_invents_a_null_panics() {
        check(
            r#"
pub struct TmState {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub step: u64,
}
"#,
        );
    }

    #[test]
    fn an_option_field_routed_through_as_option_passes() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(as = "Option<u32>"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_option_field_routed_through_a_bare_as_panics() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(as = "u32"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// The case a `#[`-prefix anchor passes silently. This shape compiles as Rust.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_override_split_across_two_lines_is_still_read() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts",
        ts(type = "number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// The largest class of `ts(` occurrences in the two scanned crates is this one — identifier
    /// tails, not attributes.
    #[test]
    fn an_identifier_ending_in_ts_is_not_an_anchor() {
        check(
            r#"
fn sweep_targets() -> usize {
    let counts = simulate_counts();
    list_of_nats(counts)
}
"#,
        );
    }

    /// `redextape-wire`'s `TmStatus` really does quote the wrong override in the doc comment
    /// directly above the field it warns about.
    #[test]
    fn a_comment_quoting_the_wrong_override_is_not_an_anchor() {
        check(
            r#"
pub struct TmStatus {
    /// Do not write `ts(type = "number")` here: it drops the `| null`.
    // ts(type = "number") is likewise wrong
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    #[test]
    fn the_canonical_derive_line_is_not_an_anchor() {
        check(
            r#"
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Span {
    pub start: usize,
}
"#,
        );
    }

    #[test]
    fn a_rename_key_carries_no_nullability_claim() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(rename = "totalSteps"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// Parsing only the FIRST key would let this through.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_key_after_a_rename_key_is_still_checked() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(rename = "totalSteps", type = "number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// `ts(type = number)` does not COMPILE — ts-rs reads `type`'s argument with `parse_assign_str`,
    /// which requires a string literal — so no tree this gate walks can contain it, and what the gate
    /// does with it is moot as long as it is not a silent pass. It reads the bare ident as the value
    /// and judges it by the rule, because the parser must accept an unquoted ident for
    /// `optional = nullable`, which is the one spelling of THAT key that does compile.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_unquoted_type_value_is_judged_rather_than_passed() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = number))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A whitespace variant is a RULE violation, not an unparseable line: `cargo fmt` normalises
    /// spacing, and a gate that treated formatting as an unrecognized spelling would be noise.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_whitespace_variant_is_judged_by_the_rule() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type="number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// Two `ts(...)` groups on one line is legal Rust; reading only the first finds no override, and the
    /// scan moves on silently.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn two_ts_groups_on_one_line_are_both_read() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(rename = "totalSteps"), ts(type = "number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A `starts_with("Option<")` test would read this as not-an-`Option` and agree with an override
    /// that drops the very `| null` the field puts on the wire — a silent pass.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_fully_qualified_option_is_recognized() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: std::option::Option<u64>,
}
"#,
        );
    }

    /// The boundary [`type_is_option`] names and does not close: resolving this means resolving Rust's
    /// type system, not reading a line. Pinned as a test so the hole is a recorded property rather
    /// than something a later reader has to rediscover by being bitten.
    #[test]
    fn a_type_alias_for_an_option_is_a_named_boundary_rather_than_a_catch() {
        check(
            r#"
pub type MaybeSteps = Option<u64>;

pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: MaybeSteps,
}
"#,
        );
    }

    /// A trailing comma is correct source: a key loop that went round again after it would meet `)`
    /// where it wants a key, a false red.
    #[test]
    fn a_trailing_comma_inside_the_attribute_is_accepted() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number | null",))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A correct attribute whose `)]` sits on its own line must resolve to its field, not panic.
    #[test]
    fn an_attribute_spread_over_several_lines_resolves_to_its_field() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(
        feature = "ts",
        ts(type = "number | null")
    )]
    #[serde(
        default,
    )]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// `remedy` branches on the key as `mechanism` does; if it did not, this would print an
    /// instruction naming a `| null` that the attribute in front of the reader does not contain.
    #[test]
    #[should_panic(expected = "drop the `Option<...>` wrapper")]
    fn a_wrongly_wrapped_as_on_a_bare_field_says_which_wrapper_to_drop() {
        check(
            r#"
pub struct TmState {
    #[cfg_attr(feature = "ts", ts(as = "Option<u32>"))]
    pub step: u64,
}
"#,
        );
    }

    #[test]
    fn a_block_comment_line_is_not_an_anchor() {
        check(
            r#"
pub struct TmStatus {
    /* ts(type = "number") would be wrong here */
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// The anchor sits INSIDE an attribute opened two lines earlier: a resolver starting at depth zero
    /// would take the `serde(...)` continuation for a field, split it on the `::`, and check a
    /// fabricated name against a fabricated type.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_anchor_inside_an_already_open_attribute_still_finds_its_field() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(
        feature = "ts",
        ts(type = "number"),
        serde(deserialize_with = "crate::de::opt_u64")
    )]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A continuation line with no `::` must not panic on legal source.
    #[test]
    fn a_continuation_line_after_the_anchor_is_not_a_field() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(
        feature = "ts",
        ts(type = "number | null"),
        ts(rename = "totalSteps")
    )]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A qualified `Option` in an `as` override must be recognized: a `starts_with("Option<")` test in
    /// the `as` arm would miss it.
    #[test]
    #[should_panic(expected = "step")]
    fn a_qualified_option_in_an_as_override_is_recognized() {
        check(
            r#"
pub struct TmState {
    #[cfg_attr(feature = "ts", ts(as = "std::option::Option<u32>"))]
    pub step: u64,
}
"#,
        );
    }

    #[test]
    fn an_interior_block_comment_line_is_not_an_anchor() {
        check(
            r#"
pub struct TmStatus {
    /*
    Never write ts(type = "number") on this field.
    */
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// Anchoring on the trailing comment would report a violation against the NEXT field, naming an
    /// override that field does not carry.
    #[test]
    fn a_trailing_comment_after_code_is_not_an_anchor() {
        check(
            r#"
pub struct TmStatus {
    pub width: u64, // ts(type = "number") is wrong here
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// `#[ts(optional)]` generates `field?: T`, dropping the null — the third key that makes a
    /// nullability claim.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_bare_optional_flag_on_an_option_field_panics() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(optional))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// Both admit null in TypeScript, and `rustfmt` never reaches inside a string literal to
    /// normalise either into one spelling.
    #[test]
    fn null_in_any_union_position_or_spacing_is_accepted() {
        check_two_overrides("null | number", "number|null");
    }

    /// Still not a search for the bytes `null`: a string-literal type spelled `'null'` is a member
    /// whose value is the STRING, and the field can never actually be null.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_string_literal_type_spelled_null_is_not_a_null_member() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "'null' | number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A parser has no trouble with this shape: the field is unnamed, so it is reported by index.
    #[test]
    fn an_override_on_an_enum_variants_tuple_field_is_checked_by_index() {
        check(
            r#"
pub enum Decoded {
    Text(#[cfg_attr(feature = "ts", ts(type = "string"))] String),
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "Decoded::Text.0")]
    fn a_tuple_field_that_is_an_option_is_checked_like_any_other() {
        check(
            r#"
pub enum Decoded {
    Text(#[cfg_attr(feature = "ts", ts(type = "string"))] Option<String>),
}
"#,
        );
    }

    /// Ordinary Rust, and with both features on the inner `ts(...)` reaches the derive exactly as a flat
    /// one would.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_nested_cfg_attr_is_descended_into() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "a", cfg_attr(feature = "ts", ts(type = "number")))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// The sibling line-based scan DOES find a derive on a type declared inside a function, so the two
    /// gates in one binary would otherwise disagree about whether that type was covered.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_declared_inside_a_function_body_is_checked() {
        check(
            r#"
pub fn make() -> u8 {
    #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
    pub struct Inner {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub total_steps: Option<u64>,
    }
    0
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_declared_inside_an_impl_method_is_checked() {
        check(
            r#"
pub struct Outer;

impl Outer {
    pub fn make(&self) -> u8 {
        pub struct Inner {
            #[cfg_attr(feature = "ts", ts(type = "number"))]
            pub total_steps: Option<u64>,
        }
        0
    }
}
"#,
        );
    }

    /// Four containers, all ordinary Rust, that the visitor reaches because it descends everywhere by default.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_in_a_nested_block_is_checked() {
        check(
            r#"
pub fn outer() {
    {
        pub struct NestedInBlock {
            #[cfg_attr(feature = "ts", ts(type = "number"))]
            pub total_steps: Option<u64>,
        }
    }
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_in_a_closure_body_is_checked() {
        check(
            r#"
pub fn outer() {
    let _f = || {
        pub struct InClosure {
            #[cfg_attr(feature = "ts", ts(type = "number"))]
            pub total_steps: Option<u64>,
        }
    };
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_in_a_match_arm_is_checked() {
        check(
            r#"
pub fn outer(x: u8) {
    match x {
        0 => {
            pub struct InArm {
                #[cfg_attr(feature = "ts", ts(type = "number"))]
                pub total_steps: Option<u64>,
            }
        }
        _ => {}
    }
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_type_in_a_const_initializer_is_checked() {
        check(
            r#"
const _K: () = {
    pub struct InConst {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub total_steps: Option<u64>,
    }
};
"#,
        );
    }

    /// A `union`'s fields are visited too. Proved from the REVERSE direction, because
    /// `ts(type = "number")` on a bare `u64` is the CORRECT override and asserting a panic on it
    /// would be a mistake — a test that passes for the wrong reason proves nothing.
    #[test]
    #[should_panic(expected = "is not an `Option`")]
    fn a_union_field_is_checked() {
        check(
            r#"
pub union Overlap {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: u64,
    pub other: u32,
}
"#,
        );
    }

    /// `(x: number) => void | null` is a function RETURNING `void | null`, not a nullable function,
    /// so on an `Option` field it is a genuinely non-nullable override.
    #[test]
    #[should_panic(expected = "on_step")]
    fn an_unparenthesised_arrow_does_not_make_the_field_nullable() {
        check(
            r#"
pub struct Handlers {
    #[cfg_attr(feature = "ts", ts(type = "(x: number) => void | null"))]
    pub on_step: Option<u64>,
}
"#,
        );
    }

    /// The GUARD on the whole-file skip, exercised through a real file. A `pub(crate) struct` carrying
    /// the canonical derive and a bad override, appended to a gate file, must be refused at any
    /// visibility rather than leave every gate silent with a binding really generated.
    #[test]
    #[should_panic(expected = "declares a `struct`")]
    fn the_guard_refuses_a_type_at_any_visibility() {
        guard("ts-derive-scan-guard", "pub(crate) struct HiddenHere {\n    pub total_steps: Option<u64>,\n}\n");
    }

    #[test]
    fn the_guard_accepts_a_gate_file_that_declares_nothing() {
        guard("ts-derive-scan-guard-ok", "use ts_rs::TS;\n\n#[test]\nfn a_gate() {}\n");
    }

    /// `syn` reads this as `Item::Macro` and never enters its tokens, so a parse alone sees no type,
    /// while a check on the words finds them because they are literally there.
    #[test]
    #[should_panic(expected = "item-position macro")]
    fn the_guard_refuses_a_type_declared_through_a_macro_body_in_the_same_file() {
        guard(
            "ts-derive-scan-guard-macro",
            concat!(
                "macro_rules! declare_it { ($($t:tt)*) => { $($t)* }; }\n",
                "declare_it! {\n    pub struct SneakyViaMacro {\n",
                "        pub total_steps: Option<u64>,\n    }\n}\n",
            ),
        );
    }

    /// A bad override on a type declared IN a gate file is caught by the RULE, not merely refused by
    /// the guard: this walk reads the gate files too.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_bad_override_in_a_gate_file_is_caught_by_the_rule() {
        check(
            r#"
use ts_rs::TS;

pub struct InAGateFile {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A `ts(...)` attribute quoted inside a string stays invisible to the rule, because a parser
    /// reads it as a string.
    #[test]
    fn a_ts_attribute_quoted_inside_an_assertion_message_is_not_an_attribute() {
        check(
            r#"
pub fn a_gate() {
    assert!(
        false,
        "it needs an override — `#[cfg_attr(feature = "ts", ts(type = "number"))]` for a bare field"
    );
}
"#,
        );
    }

    /// Edition 2024 requires `#[unsafe(no_mangle)]`; refusing it would name a construct nobody wrote.
    #[test]
    fn the_guard_reads_through_an_unsafe_attribute_wrapper() {
        guard("ts-derive-scan-guard-unsafe-attr", "#[unsafe(no_mangle)]\npub extern \"C\" fn helper() {}\n");
    }

    #[test]
    #[should_panic(expected = "emit_a_type")]
    fn the_guard_still_refuses_a_proc_macro_inside_an_unsafe_wrapper() {
        guard("ts-derive-scan-guard-unsafe-evil", "#[unsafe(emit_a_type)]\npub fn helper() {}\n");
    }

    /// **THE GUARD ACCEPTS A MACRO OUTSIDE ITEM POSITION.** `rustc` does not collect `#[test]` items
    /// nested in a function body, so no `export_bindings_*` runs and no file is written; none of the
    /// statement, expression, `impl`, trait, `extern` and type positions reaches module scope. A gate
    /// file may invoke whatever expression macros it likes.
    #[test]
    fn the_guard_accepts_macros_outside_item_position() {
        guard(
            "ts-derive-scan-guard-stmt-macros",
            concat!(
                "#![forbid(unsafe_code)]\n\n#[test]\nfn a_gate() {\n",
                "    let root = env!(\"CARGO_MANIFEST_DIR\");\n",
                "    let v = vec![1, 2];\n",
                "    debug_assert_eq!(v.len(), 2);\n",
                "    std::assert_eq!(v.len(), 2);\n",
                "    some_crate::anything! { whatever }\n",
                "    assert!(!root.is_empty(), \"a struct or enum in prose\");\n}\n",
            ),
        );
    }

    /// `syn::Meta` cannot parse the keyword `true`, so parsing a `cfg_attr`'s WHOLE argument list fails,
    /// and an `if let Ok` that dropped it would walk a real proc macro past the whitelist. The predicate
    /// is opaque tokens.
    #[test]
    #[should_panic(expected = "wasm_bindgen")]
    fn the_guard_reads_a_cfg_attr_with_a_boolean_predicate() {
        guard(
            "ts-derive-scan-guard-cfg-true",
            "#[cfg_attr(true, wasm_bindgen::prelude::wasm_bindgen)]\npub fn helper() {}\n",
        );
    }

    /// A whole union may be parenthesised, and then nothing splits at depth zero.
    #[test]
    fn a_union_parenthesised_as_a_whole_is_still_a_union() {
        check_two_overrides("(number | null)", "number | (null | undefined)");
    }

    /// Unwrapping a single layer of parentheses would miss this; the reasoning applies at every depth.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_doubly_parenthesised_option_is_still_an_option() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: ((Option<u64>)),
}
"#,
        );
    }

    /// The false-red direction of the same `cfg_attr` defect: a correct override under a boolean
    /// predicate must not panic the whole nullability gate, on source that compiles.
    #[test]
    fn a_correct_override_under_a_boolean_cfg_predicate_is_read() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(true, ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// Without descending into `cfg_attr`, a real proc macro would walk past the whitelist, because
    /// `syn` never surfaces what is nested inside one.
    #[test]
    #[should_panic(expected = "wasm_bindgen")]
    fn the_guard_descends_into_cfg_attr_when_checking_attributes() {
        guard(
            "ts-derive-scan-guard-nested-attr",
            "#[cfg_attr(all(), wasm_bindgen::prelude::wasm_bindgen)]\npub fn helper() {}\n",
        );
    }

    /// Matching the LAST path segment would let `#[tokio::test]` answer to `test`.
    #[test]
    #[should_panic(expected = "tokio::test")]
    fn the_guard_refuses_a_qualified_attribute_whose_tail_is_inert() {
        guard("ts-derive-scan-guard-qualified-attr", "#[tokio::test]\nfn a_gate() {}\n");
    }

    /// `(Option<u64>)` is the same type, and `rustfmt` keeps the parens: a silent pass on the field
    /// side, and on the `as` side a false red inside a string literal where no lint reaches.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_parenthesised_option_field_is_still_an_option() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: (Option<u64>),
}
"#,
        );
    }

    #[test]
    fn a_parenthesised_option_in_an_as_override_is_accepted() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(as = "(Option<u32>)"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// `number | (null)` is legal TypeScript and genuinely nullable.
    #[test]
    fn a_parenthesised_null_member_is_a_null_member() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number | (null)"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A `mod` brings in a whole file — `#[path]` can point it outside the crate root, where neither walk
    /// ever reads it — and it is not a macro, so the guard refuses it as well.
    #[test]
    #[should_panic(expected = "declares a `mod`")]
    fn the_guard_refuses_a_module_declaration() {
        guard("ts-derive-scan-guard-mod", "#[path = \"../../sneaky_probe.rs\"]\nmod sneaky_probe;\n");
    }

    /// The same class one step further out: an attribute proc-macro is reported by `syn` as an
    /// ordinary item carrying an attribute, so no parse can tell it from an inert one. A whitelist of
    /// attributes known to expand to nothing is the only construction that refuses it.
    #[test]
    #[should_panic(expected = "not on this scan's list")]
    fn the_guard_refuses_an_unknown_item_attribute() {
        guard("ts-derive-scan-guard-attr", "#[emit_a_type]\nfn helper() {}\n");
    }

    /// The attributes the real gate files carry must NOT trip the whitelist.
    #[test]
    fn the_guard_accepts_the_attributes_a_real_gate_file_uses() {
        guard(
            "ts-derive-scan-guard-inert",
            concat!(
                "#![allow(clippy::pedantic)]\n#![cfg(feature = \"ts\")]\n\n",
                "/// A doc comment.\n#[test]\nfn a_gate() {\n",
                "    assert!(true, \"a struct or enum mentioned in prose\");\n}\n",
            ),
        );
    }

    /// The route neither a parse NOR a text scan can see: the macro's body lives elsewhere, so the
    /// word `struct` is spelled nowhere in this file.
    #[test]
    #[should_panic(expected = "item-position macro")]
    fn the_guard_refuses_an_item_macro_whose_body_lives_elsewhere() {
        guard("ts-derive-scan-guard-extern-macro", "crate::declare_a_type!();\n");
    }

    /// FAIL CLOSED: an unparseable gate file is refused, not skipped.
    #[test]
    #[should_panic(expected = "does not parse as Rust")]
    fn the_guard_refuses_a_gate_file_it_cannot_parse() {
        guard("ts-derive-scan-guard-unparseable", "pub struct Thing { pub a: u64, }\nfn broken( {\n");
    }

    /// A TypeScript string-literal type may contain any character, so a quoted arrow or angle bracket
    /// must not end the scan: that would be a false red that panics the gate on correct source.
    #[test]
    fn a_quoted_arrow_or_angle_bracket_does_not_end_the_union_scan() {
        check_two_overrides("'=>' | null", "'>' | null");
    }

    /// A NAMED BOUNDARY, PINNED RATHER THAN CLAIMED CLOSED. `ts-rs-macros`'s `VariantAttr` carries
    /// `type` and `as` of its own, so an override written on the VARIANT is a real ts-rs override —
    /// and this scan reads no variant key but `optional_fields`, so it does not see one. What such an
    /// override does to a variant's nullability has not been measured here, so no rule guesses at it.
    #[test]
    fn an_override_on_the_variant_itself_is_not_seen_by_this_rule() {
        check(
            r#"
pub enum Decoded {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    Text(Option<String>),
}
"#,
        );
    }

    /// The ONE spelling of the nullable form that compiles: ts-rs reads it with `Ident::parse_any`, so
    /// `optional = "nullable"` is rejected by the compiler and a parser demanding a string literal
    /// here would panic on every tree that could exist.
    #[test]
    fn optional_nullable_unquoted_is_the_form_that_compiles_and_it_passes() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// ts-rs 12's container key: the bare form gives every `Option` field `field?: T`, as the bare
    /// field `optional` does, with nothing written on the field for a field-only rule to read.
    #[test]
    #[should_panic(expected = "TmStatus.total_steps")]
    fn a_bare_optional_fields_on_a_struct_drops_its_option_fields_null_and_panics() {
        check(
            r#"
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct TmStatus {
    pub step: u64,
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "Decoded::Text.at")]
    fn a_bare_optional_fields_on_an_enum_reaches_each_variants_fields() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub enum Decoded {
    Text { at: Option<u64> },
}
"#,
        );
    }

    /// The key on one variant reaches that variant alone, so `Text` passes and `Bytes` panics.
    #[test]
    #[should_panic(expected = "Decoded::Bytes.at")]
    fn a_bare_optional_fields_on_a_variant_reaches_that_variants_fields() {
        check(
            r#"
pub enum Decoded {
    Text { at: Option<u64> },
    #[cfg_attr(feature = "ts", ts(optional_fields))]
    Bytes { at: Option<u64> },
}
"#,
        );
    }

    /// A variant's own `optional_fields` replaces its enum's, whichever form either takes.
    #[test]
    fn a_variants_own_optional_fields_replaces_its_enums() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub enum Decoded {
    #[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
    Text { at: Option<u64> },
    #[cfg_attr(feature = "ts", ts(optional_fields = false))]
    Bytes { at: Option<u64> },
}
"#,
        );
    }

    #[test]
    #[should_panic(expected = "Span.1")]
    fn a_tuple_struct_of_two_fields_takes_optional_fields_too() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct Span(u64, Option<u64>);
"#,
        );
    }

    /// What ts-rs does not apply the key to: a newtype, and a field with an `optional` or `type` of
    /// its own. Inherited, the key does nothing to a field that is not an `Option`, and its
    /// `nullable` form keeps the null.
    #[test]
    fn optional_fields_passes_where_it_keeps_the_null_or_does_not_apply() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct TmStatus {
    pub step: u64,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub total_steps: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub halted_at: Option<u64>,
}

#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct Steps(Option<u64>);

#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct TmState {
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// `optional = false` leaves the field's type as it is, `Option` and all, so it keeps the null
    /// whether or not the container carries `optional_fields`.
    #[test]
    fn optional_false_keeps_the_null_and_passes() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(optional = false))]
    pub total_steps: Option<u64>,
}

pub struct TmState {
    #[cfg_attr(feature = "ts", ts(optional = false))]
    pub total_steps: Option<u64>,
    #[cfg_attr(feature = "ts", ts(optional = false))]
    pub step: u64,
}
"#,
        );
    }

    /// A container key may take a parenthesised list or an expression, and the scan reads past both
    /// to the `optional_fields` after them.
    #[test]
    #[should_panic(expected = "TmStatus.total_steps")]
    fn container_keys_with_a_list_or_an_expression_are_read_past() {
        check(
            r#"
#[cfg_attr(feature = "ts", ts(repr(enum = name)))]
pub enum Side {
    Left,
}

#[cfg_attr(feature = "ts", ts(concrete(T = u32), rename = concat!("Tm", "Status"), optional_fields))]
pub struct TmStatus<T> {
    pub step: T,
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// A `/*` inside a multi-line raw string is not a comment; a line scanner that reset its string
    /// state per line would blank the rest of the file, a silent pass.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn a_raw_string_holding_a_comment_opener_does_not_blank_the_file() {
        check(
            r##"
pub const SAMPLE: &str = r#"
/* not really a comment
"#;

pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_steps: Option<u64>,
}
"##,
        );
    }

    /// A `'"'` char literal, live in `redextape-core`'s tests, is not an open string; a lexer that
    /// took it for one would false-red the rest of the line.
    #[test]
    fn a_char_literal_holding_a_quote_does_not_open_a_string() {
        check(
            r#"
pub fn scan(chars: &[char], i: usize) -> bool {
    chars[i] == '"' // ts(type = "number") mentioned in a comment
}

pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub total_steps: Option<u64>,
}
"#,
        );
    }

    /// An attribute sharing a line with its field is checked against that field, not the field below it.
    #[test]
    #[should_panic(expected = "total_steps")]
    fn an_attribute_sharing_a_line_with_its_field_is_checked_against_that_field() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number"))] pub total_steps: Option<u64>,
    pub other: Option<u64>,
}
"#,
        );
    }

    /// `pub(super)` is live in `redextape-core`'s `tm` module, so a visibility other than
    /// `pub`/`pub(crate)` must resolve too.
    #[test]
    fn a_restricted_visibility_field_is_read_like_any_other() {
        check(
            r#"
pub struct TmStatus {
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub(super) total_steps: Option<u64>,
}
"#,
        );
    }

    /// The `>` of an arrow must not close a generic that was never opened, or the union never splits
    /// and its `null` member is never seen.
    #[test]
    fn an_arrow_type_in_the_union_does_not_close_a_generic() {
        check(
            r#"
pub struct Handlers {
    #[cfg_attr(feature = "ts", ts(type = "((x: number) => void) | null"))]
    pub on_step: Option<u64>,
}
"#,
        );
    }
}
