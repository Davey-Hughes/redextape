# Formatters for rxC and rxML

Date: 2026-12-19. Status: approved by Davey, 2026-12-19. Amended 2026-12-22 (last section); its questions A to D are open.

Builds on the [surface trivia and printer design](2026-08-18-surface-trivia-and-printer-design.md), which made redextape's formatter, and on [`fmt` for `.tm` and `.asm`](2026-09-05-cli-fmt-tm-asm-design.md), which made `fmt` choose a printer by file kind. Names are at `main` @5a714e41 (#330). The parsers' current shape was catalogued on 2026-12-19 by reading `frontend/c/` and `frontend/ml/`. The catalogue appears below as the two tables in "What each tree keeps".

## Intent

Consistency. redextape has a formatter, and so should rxC and rxML, working the same way and making the same promises. Today `format_in` (`lib.rs`) answers `None` for both. So `redextape fmt m.rxc` says "`m.rxc` is rxC source, which `fmt` does not format", the language server sends no edits, and the web app hides Format in an rxC or rxML editor (`sourceFormats` in `web/src/main.ts`).

## Goals

1. `redextape fmt` formats `.rxc` and `.rxml` files as it does `.rxt`: in place, with `--check` and `--width`, following `fmt.width` in `redextape.toml`, with the same exit codes.
2. `format_in` answers for both languages. That gives the language server's formatting, the web app's Format item and *format when leaving the editor* in rxC and rxML editors, and Neovim through `conform.nvim`'s `lsp_format`.
3. Both formatters hold the seven properties of the trivia design's §10 that `format_properties.rs` and `printer.rs` test for `.rxt`: idempotence, every comment kept in order and byte for byte, meaning unchanged, output that parses again with no diagnostic, the width budget with its exceptions listed, comment anchoring, and source order.
4. **Every form prints as written.** `x++` stays `x++`, a `for` stays a `for`, `else if` stays `else if`. In rxML, `let f x = …` stays itself and does not become `let f = fun x -> …`, and a `function` stays a `function`. `'a'` stays `'a'`, and `"hi"` stays a string. What changes is listed under "What `fmt` does change".
5. **The shipped files format to themselves**, each exactly as committed: every `.rxc` and `.rxml` file under `web/src/examples/` (16 files at @5a714e41), plus `library/list.rxc`. These files are the authority on house style wherever this document is silent. The one exception is `library/list.rxml`. Its 11 one-line `match`es disagree with the four examples that break a `match` one arm to a line. Davey chose the examples' layout (2026-12-19), so `list.rxml` is reformatted in the PR that adds rxML's printer, and it is a fixed point from then on.
6. The docs that describe formatting say so for all three languages (see Docs).

## Non-goals

- **Standard input as rxC or rxML.** `fmt -` stays `.rxt` and gains no `--form`, as the 2026-09-05 design decided.
- **Style options** other than width.
- **Keeping the author's line breaks.** The formatter is `print ∘ parse`, as `.rxt`'s is.
- **Range formatting**, or any edit smaller than the whole document. The server sends one whole-buffer edit, as it does now.
- **Formatting through the tree-sitter grammars.** They stay highlight-only and non-authoritative.
- **New syntax** in either language. Lanes 11 and 12, signed ints, rxC arrays and rxML `ref` bring their own.

## Anti-goals

These would count as failures even if everything else worked:

- A formatter that changes what a program computes, or one that changes a form the author chose (`x++` to `x += 1`, `function` to `fun x -> match x with`, `'a'` to `97`).
- rxML output that depends on `ml.currying`.
- A comment dropped, duplicated or moved out of order.
- **Any change to the shared tree an existing program produces**, positions included. Type checking, lints, hover, definitions, references, outline, `redextape-grammar-check`'s span comparison and every backend read that tree.
- A parser that panics or overflows its stack on input today's parser refuses, or that accepts more depth or tokens than today's limits allow.

## Constraints

- **The shared tree and every diagnostic stay as they are.** For every input, the restructured front end must produce the same `Program`, spans included, and the same diagnostics (messages and spans) as today's, until a later PR changes them on purpose.
- **Limits carry over.** `MAX_TOKENS`, `MAX_PARSE_DEPTH`, `MAX_TUPLE_PARTS` and #330's chain-height accounting (`descend` and `height`) apply to the new parsers exactly as they do now. A long left spine (`a + b + …`, a long call or field chain) must not recurse in the new trees' `Drop`, in lowering or in the printers, as `ast.rs`'s iterative `Drop` and `printer.rs`'s `binary_chain` and `postfix_chain` already ensure.
- **`redextape-core` gains no dependency.**
- **Timing.** Lanes 11 (`rxml-option-pipes-and-as`) and 12 (`rxc-typedef-decls-stdlib`) of the 2026-12-17 batch, and the signed-ints PRs (`int`, rxC's `(int)e` and `(nat)e`, rxML's `~-`, `IntConst`), edit these same parsers. Building starts once they have merged, and the plan catalogues both parsers again on the `main` of that day. My call: build this before rxC arrays and rxML `ref`, so those two are built on the new trees and their forms are printable from the start.

## Approaches

**A. Each language gets its own tree (chosen by Davey).** Each parser builds a tree that records what was written, a separate lowering step turns it into the shared tree, and each language's printer prints its own tree. This matches `.rxt`, whose parser's tree sits close to the source and whose heavy rewriting happens later in `desugar`. A form added to a language's tree does not compile until its printer handles it. rxML's two currying modes differ only in lowering, so the printer never sees them. Cost: both parsers are restructured, about 3,800 lines with `ml/lower.rs` and `ml/arity.rs`, and they share files with the work under "Timing".

**B. Marks on the shared tree.** The parsers stay as they are. Each place that loses a form records a mark, as `MatchForm::Switch` and `StepLoop.body_first` do today, and a printer per language reads the shared tree and undoes each rewrite. Rejected for three reasons. The tree every backend reads would gain about 40 marks that only printing uses. A forgotten mark compiles and silently rewrites the author's code. And rxML's shared tree differs between currying modes, so its printer would have to undo two rewrites.

Ruled out early: a formatter that only re-indents tokens, which can't re-wrap to a width and so isn't consistent with `.rxt`; and one built on the tree-sitter grammars, whose READMEs promise they can't produce a wrong program and which trail the parsers.

## Design

### The pipeline

For each language: `lex` gives tokens and comments. `parse` builds that language's tree. `lower` turns the tree into the shared `Program`. The steps after that stay as they are: rxC's `mutability::mark_assigned_mutable`, and rxML's `arity::resolve` in all-at-once mode.

Formatting stops after `parse`: the printer reads the language's tree, the comments and the source.

**What formats.** A file formats when it lexes and parses into the language's tree with no diagnostic. A diagnostic from lowering does not stop formatting, just as a type error does not stop `.rxt`'s formatter. Lowering errors are the ones that need a declaration table: an unknown struct tag or member, an enumerator lookup, an rxML record or constructor type lookup, arity. The parser may still consult tables to decide how to read the source, as C must for typedef names once lane 12 lands, but it records what it read, not what it resolved. My call: which of today's diagnostics move to lowering is settled one diagnostic at a time in the plan. The public parse entry points still return the same diagnostics, in the same order, either way. Three checks move to lowering, so the two library files format through `format_in` like any other file (my call):

- rxC's "the program has no `main` function";
- rxML's "an rxML program ends with `let main = …`, which it lacks";
- rxC's library-only type `T`, which the tree records as a name and lowering accepts only in library mode.

A half-written file with no `main` formats too.

### What each tree keeps

A form today's parser loses must survive in its language's tree. A form it already keeps needs nothing special. Parentheses are the exception: as in `.rxt`, the tree drops them, and the printer adds back only the ones meaning needs. The one exception to that is three kinds of rxML parentheses that all-at-once mode reads. The tree keeps those as written in every mode (the rows marked *all-at-once* below).

rxC (`frontend/c/parser.rs`):

| Written | Lost today in | The tree keeps |
|---|---|---|
| top-level order; `main` as the program's value | `program` (sorts declarations first, appends a zero-width `main` call) | items in source order; no synthetic call |
| `x++`, `++x`, `x--`, `--x` | `step_by_one` (same as `x += 1`) | the operator and prefix or postfix |
| `'a'`; an escape's spelling | `literal_expr` (a `Nat`) | a character literal and its value |
| `"hi"`, `"a" "b"` | `literal_expr` (a list of codes, adjacent strings joined) | each string literal, and the adjacency |
| `case 'a':` vs `case 97:`; `= 'x'` in an `enum` | `case_label`, `enum_decl` | the literal as written |
| `else if` vs `else { if … }` | `if_stmt` (`else_if` always false) | which one was written |
| a body without braces; an empty `;` body | `body` | braced or not; the empty body |
| a stray `;` between statements | `stmt_inner` drops it | nothing: the printer drops it (see below) |
| `switch`: `default` in place, a section's last `break;`, stacked labels, no `default` | `switch_arms` | sections in order with their labels and statements; the rewrite moves to lowering |
| `{.x = e}` under a typed declaration vs `(struct t){…}` | `init_typed`, `designated_inner` | which one was written |
| `struct t` vs `enum t` as a type | `ty_inner` (both `Named`) | the keyword |
| an enumerator use | `primary` (resolved to `NatConst`) | the name; lowering resolves it |

rxML (`frontend/ml/parser.rs`, `lower.rs`):

| Written | Lost today in | The tree keeps |
|---|---|---|
| `let main = e` | `item`, `program` (only the tail) | the item |
| `;;` | `program` skips it | nothing: the printer drops it |
| `let f p… [: r] = e` vs `let f = fun …` | `Lowering::params`, `binding`, `arrows` | the parameters and the return annotation as written |
| `let rec … and …` | `Lowering::binding` (curried mode splits parameters) | the group and each binding's parameters |
| `type a = … and b = …` | `type_group` (no group flag) | the group |
| `function \| p -> e …` | `function_parts`, `hidden_param` | a `function` node with its arms |
| parameters `_`, `(a, b)`, `((a, b) : t)` | `hidden_param`, `patterned` | each parameter as a pattern |
| `fun x y -> e` vs `fun x -> fun y -> e` | `fun` (curried mode nests) | the parameter list as written |
| `f a b` vs `(f a) b`; `(f) a b` | `Lowering::apply`, `arity::resolve` | one application with its arguments, plus parentheses around a callee that is a name or a call. *All-at-once* reads both: `(f) a b` passes every argument at once, and `(f a) b` passes one, then applies the result |
| `a -> (b -> r)` vs `a -> b -> r` | `Lowering::arrow` | parentheses around a right-hand arrow. *All-at-once* reads the first as a function that returns a function and the second as a function of two parameters |
| `x :: [y]` vs `x :: y :: []` vs `[x; y]` | `cons_pattern` (`lower.rs`) | the pattern as written |
| `C _` for a constructor of several fields | `constructor_pattern` (expands to `C (_, _)`) | `C _` |
| `007`; a character's escape | `primary` | the literal and its value (the printer canonicalises, below) |
| type `_` | `TypeExprKind::Infer` (the same node `written` makes) | a written `_` |
| a constructor's or record's type | filled in by lookup (`construct`, record literal) | nothing: lowering looks it up |
| a leading `\|`; a trailing `;` in a list or record | `arms`, `record_fields`, list and record literals | nothing: the printer settles both (below) |

Lane 11's pipes, `as` patterns and `option`, lane 12's `typedef` and declarations, and signed ints' casts and `~-` each get a node in the tree that records them as written.

### Comments

Both lexers already collect comment spans and the parsers discard them (`parse_as` in rxC, `parse_items` in rxML). The new parse keeps them as `token::Comment` values, with `own_line` computed as `.rxt`'s lexer computes it, so placement can follow the trivia design's §3–§7 unchanged. rxC has `//` and `/* */` comments, and rxML has `(* *)`. `parse_library`'s doc-line spans and `classify`'s comment classes keep working as they do now.

### Printers

Each language has its own printer, which prints that language's tree: `frontend/c/printer.rs` and `frontend/ml/printer.rs` (my call on the names). The parts of `printer.rs` that don't depend on the language are shared by all three printers: the trivia cursor that flushes comments by span, blank-line gaps, `Mark` and rewind for speculative layout, width fitting, and bracketed and vertical rows. My call: move those parts into one shared module, and leave `.rxt`'s output byte for byte unchanged, which `.rxt`'s existing tests check.

Each printer re-derives the parentheses that meaning needs, and rxML's printer also prints the *all-at-once* parentheses its tree keeps. In rxML that includes a `match`, `function`, `fun`, `if` or `let … in` that is not the last thing in its context, since an unparenthesised one would swallow the arms or operands after it. `run-lengths.rxml` shows the allowed case: a `match` in the last arm, with no parentheses. For the same reason, `list.rxml`'s `nth` loses the parentheses around the `match` in its last arm.

### House style

The fixed-point files are the authority. What they show:

- **rxC:** braces on the same line (K&R), 4-space indents, and `case` labels in the same column as their `switch`. A section that is a single statement and fits stays on its label's line (`case SQUARE: return s.w * s.w;`). A `struct` or `enum` declaration stays on one line when it fits. A list or designated initializer that doesn't fit breaks one element to a line, one level in. A list whose items are themselves braced initializers puts one item to a line, one level in, even when it would fit (`shapes.rxc`). My call for a body without braces: it stays on its `if`, `while` or `for` line when it fits (`if (n == 1) return false;` in `is-even.rxc`), and otherwise goes on the next line, one level in.
- **rxML:** 2-space indents. Every `match` and `function` puts one arm on each line, each arm starting with `|`, even when it would fit on one line, as `.rxt` puts one arm to a line (Davey, 2026-12-19). A `match` that is a binding's body starts on its own line after `=`. An arm's body that doesn't fit after `->` goes on the next line, 2 in from the `|`. A sum type puts one variant to a line with a leading `|`. A record type or value stays on one line when it fits. A `let … in` chain puts one binding to a line.

### What `fmt` does change

- whitespace, line breaks and indentation;
- runs of blank lines collapse to one, as in `.rxt`;
- parentheses beyond the ones meaning needs;
- literals go through the language's own escape writer, as `.rxt`'s go through `escape::write_code_with` (`'\x41'` becomes `'A'`, `007` becomes `7`). A character literal stays a character literal, and a string stays a string;
- rxC drops a stray `;` between statements but keeps an empty body (`while (c);`);
- rxML drops `;;` and a trailing `;` in a list or record, and gives every arm and broken variant its leading `|`.

### Where it plugs in

- One width for all three languages: `fmt.width` and `--width` apply to `.rxc` and `.rxml` as they do to `.rxt`, default 120 (`printer::MAX_WIDTH`). My call: a separate default per language would undo the consistency this is for.
- `format_in` returns `Some` for `Language::C` and `Language::Ml`. `format` and `format_with_width` stay `.rxt`'s.
- CLI `fmt.rs`: accepts `.rxc` and `.rxml`. The messages that list what `fmt` formats name all five kinds, and the `fmt_c_source*` trycmd cases change from refusal to formatting.
- Language server: nothing beyond `Language::format`'s doc, since it already calls `format_in`. Tests cover formatting one file of each language.
- Web app: `sourceFormats` answers true for all three languages, and the tests that pin Format as absent in rxC and rxML editors flip. *Format when leaving the editor* then covers them too.
- Neovim: `grammars/README.md`'s `conform.nvim` line adds `redextape_c` and `redextape_ml`.

### Tests

- **Same tree, old and new.** Until today's parser is deleted, a test runs both front ends on every `.rxc` and `.rxml` input in the repo (examples, library, CLI fixtures, the front ends' inline test programs) and on generated programs. It asserts the same `Program`, spans included, and the same diagnostics. Today's parser goes when this test passes. Whether it goes in the same PR is the builder's call.
- **The seven properties**, per language, in the shape of `format_properties.rs`: a corpus covering every construct with comments in different places, and a proptest generator of programs with comments, like `arb_program_with_trivia`. "Meaning unchanged" runs the program before and after, as `.rxt`'s test does. It also checks that the lowered shared trees match once positions are ignored, which also catches a change in a program that does not run.
- **Forms as written:** one input per row of the two tables above, asserting that its form survives formatting.
- **Fixed points:** each file in Goal 5 formats to itself. `web_examples.rs` covers the rxC and rxML examples as it covers `.rxt`'s.
- **Depth:** the nesting inputs that #327 and #330 measured, in rxC and rxML form, are refused or formatted in a debug build, never by a stack overflow.
- The CLI trycmd cases, the language server tests and the web tests for each language.

### Delivery

My call on how to split it, which the plan may refine:

1. rxC's tree and lowering. No visible change; the same-tree test holds it.
2. The shared layout module, rxC's printer and the wiring for rxC (`format_in`, CLI, web, Neovim, docs).
3. rxML's tree and lowering. No visible change.
4. rxML's printer and the wiring for rxML, with `list.rxml` reformatted. The plan finds every test and doc that quotes that file's text.

Each PR adds a roadmap entry.

### Docs

- `crates/redextape-cli/README.md`: the extension table's `fmt` column, the `fmt` section, and `fmt.width`'s comment ("the formatter's .rxt line width").
- `grammars/tree-sitter-redextape-c/README.md` and `grammars/tree-sitter-redextape-ml/README.md`: the "Formatting stays unavailable" sentence.
- `grammars/README.md`: the `conform.nvim` line.
- `docs/architecture.md`: "Front ends" describes rxC and rxML as lex, parse to their own tree, then lower to the shared AST.
- `docs/language.md`: one line saying `redextape fmt` formats all three languages.
- The doc comments on `format_in`, `Language::format` and `sourceFormats`.

## Left to the builder

- The tree types and module names, and how the parser and lowering split each of today's functions.
- How the layout code is shared, as long as `.rxt`'s output stays byte for byte the same.
- Line-break rules beyond what the fixed-point files and House style show, and the list of over-budget constructs, which are pinned by tests as `.rxt`'s three are.
- The corpora and generators.
- Which of today's diagnostics belong to parsing and which to lowering, within the rule under "What formats".

## Amendments, 2026-12-22

The parsers, `printer.rs`, the wiring and every shipped `.rxc` and `.rxml` file were read again at `main` @25a8e5aa (#347), after lanes 11 and 12 (#335, #336) and the signed-ints series (#338 to #341, #343, #346) merged. Where this section and the text above disagree, this section holds.

### Settled in planning

1. **Declaration-table checks stay in the parser.** Many of them abort a statement, and the parser then skips tokens from that point, so moving them to lowering would change the errors that follow. Instead the parser gets a third mode, *Layout*, beside program and library. It leaves out the checks that need a declaration table or the whole program, `main` and the library-only `T` among them. What formats is as "What formats" says, and program and library mode raise what they raise today, where they raise it. Lowering cannot fail. rxML's `arity::resolve` stays a separate pass after it.
2. **Layout mode reads some forms by shape.** In rxC a written `struct t` counts as a struct even when undeclared, and an initializer of unknown type reads `{ .` as designated and any other `{` as a list. In rxML an unknown constructor followed by `(` takes fields.
3. **Forms missing from the tables.** rxC: `?:`, a declaration's or member's several names, every `typedef` with a body, `typedef struct pt pt;`, `(alias){…}`, negative labels and enumerators, a list's own parentheses. rxML: `|>` and `@@`, `List.map`, a pattern's `-0`.
4. **A `;` in a `switch` section is kept.** `case 1: ; case 2: return 5;` is refused; without the `;` the labels stack and it is accepted.
5. **rxML keeps more parentheses.** Beside a callee's and a right-hand arrow's: round the right operand of `|>` when it is a name, an application or `@@`, and round the left operand of `@@` when it is a name or an application. All-at-once mode reads those too, and the printer never adds a pair there.
6. **Literals.** `'\x41'` is refused in both languages, and `007` in rxC. `007` becomes `7` in rxML only. rxC numbers print their source digits. rxC needs its own escape writer, because `escape::write_code_with` spells `'\a'` as `\u{7}`, which rxC refuses. rxML has no `~-`, only prefix `-`, and its lexer refuses nested comments.
7. **No trailing separator is ever added.** rxC refuses one in a plain list, a call and a parameter list.
8. **The width check counts what follows a construct** (`;`, `) {`, `,`) in the two new printers. `.rxt`'s does not, and stays as it is.
9. **Tab in an rxML editor becomes 2 columns** (`web/src/editor-tab.ts`), in the PR that adds rxML's printer, so Tab and Format agree.
10. **The fixed-point set** is now 20 examples (9 `.rxc`, 11 `.rxml`) plus the library's files. The test walks the directories.
11. **Each PR gets its own plan**, written on the `main` it starts from.

### Waiting on Davey

- **A. `box-span.rxc` line 17** keeps a list of three designated initializers on one line. `shapes.rxc` breaks a list like it, and House style follows `shapes.rxc`. Recommended: keep the rule and reformat `box-span.rxc`. Needed for PR 2.
- **B. `option.rxml` and `string.rxml`** landed in #335 with 11 one-line `match`es and a one-line sum type. Recommended: reformat both with `list.rxml`, and make all three fixed points. Needed for PR 4.
- **C. Parentheses round `match`, `function`, `fun`, `if` and `let … in`** as a tuple part, a list item, a record field, a condition, a guard or a scrutinee. rxML reads `(match a with 1 -> 5 | _ -> 6, 3)` as a pair; OCaml puts `6, 3` in the last arm. Recommended: print the parentheses, one step past "only the ones meaning needs". Needed for PR 4.
- **D. A bug in `.rxt`'s formatter.** A comment on its own line before a closing `]` or `)` moves out of the brackets, and formatting again gives a different file. Goal 3's properties fail on it, and no test covers it. Recommended: fix it in a small PR of its own before PR 2 shares the layout code.
