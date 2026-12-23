# The rxC front end, catalogued for its own tree

Date: 2026-12-22. Read at `main` @25a8e5aa (#347) for the [rxC and rxML formatters design](../specs/2026-12-19-rxc-rxml-formatters-design.md); the plan that builds from it is [formatters PR 1](../plans/2026-12-22-formatters-pr1-rxc-tree.md). A dated observation: line numbers and counts are that commit's.

It tests four working rules, which it calls D1 to D4:

- **D1.** The parser's control flow stays as it is. Formatting reads with a mode, *Layout*, that leaves out the checks only a declaration table or the whole program can make; the program and library modes raise them where they do today.
- **D2.** Lowering is a separate pass from the own tree to the shared `Program` that cannot fail.
- **D3.** Left spines are flat: a run of same-level operators is one node, and so is a chain of member reads.
- **D4.** A test-only copy of today's parser stays until the differential test passes.

The plan differs from this catalogue in two places. The fall-through check runs `exits::falls_through` on lowered statements rather than on a port of `exits::Turn`. And Layout mode, with every tree field only the printer reads, comes with the printer in PR 2.

Files: `frontend/c/parser.rs` (2,798 lines, tests from 2393), `lexer.rs` (359), `mod.rs` (362). Read in full; nothing was built or run. Line numbers are `parser.rs` unless a file is named. "Shared" = `ast.rs`'s tree; "own" = the new rxC tree.

## 0. Verdict on D1-D4

- **D1 holds for Program and Library mode, not as "simply not raised" for Layout.** Three *raised* errors sit on branches a table picks, so skipping them needs a reading rule, not a silenced message (section 3, L1-L3). Everything else is a silenced `record`.
- **D1 needs flow analysis on the own tree.** `switch_arms` (1672) calls `exits::falls_through` (exits.rs:209), which reads shared `Stmt`s, in the middle of the parse. It cannot move to lowering: `block` (1254) and `switch_inner` (1658) drop a missing-`}` diagnostic only when it equals `self.diags.last()`, and the 100 cap (270) counts in recording order, so a fall-through message recorded later changes both. Port `exits::Turn` (exits.rs:220-295) to the own tree, about 50 lines, and pin it with a test that it equals `exits::falls_through` on the lowered statements.
- **D2 holds** if the parser also hands lowering a small `Facts` side table (section 5). Without it lowering must redo `holds_struct`/`typedef_target`/`taken_typedef`. Keep `Facts` out of the tree: then the tree is purely what was written, and "Layout tree == Program tree for every program with no diagnostic" is a one-line test over the whole corpus.
- **D3 holds for left spines, with two limits.** (a) Every node must still *store* its span: computing it from the last operand is O(depth), quadratic down a right nest. (b) Right nests are not bounded by 300 nodes: one `expr` depth unit holds six operator levels and a call without charging for them, so 7 nested nodes, about 2,100 in all at depth 300. Derived `Drop` glue and a recursive `lower_expr` both walk that. The parser spends about 13 frames on the same unit, so it is plausible, not proven: it needs a debug-build test on a small stack (section 4).
- **D4 holds.** `parser.rs` is private to `frontend::c`, so the old copy and the differential test must be `#[cfg(test)]` inside the crate, not in `tests/`.
- **The spec is wrong for rxC on literals.** `'\x41'` and `007` are both *refused by the lexer* (lexer.rs:183, escape.rs:171), so "`'\x41'` becomes `'A'`, `007` becomes `7`" cannot happen here. And **there is no rxC escape writer**: `escape::write_code_with` writes `'\a'`, `'\b'`, `'\f'`, `'\v'` as `\u{7}` etc., which rxC refuses. rxC's printer needs its own (`\n \t \r \a \b \f \v \\` and its own quote; `\?` becomes `?`; other controls can only have come from a raw byte in the source, so write them raw).

## 1. Forms the parse loses

Spec rows, all confirmed: item order and `main` call (`program` 326); `x++` (`step_by_one` 1552); char and string literals, adjacency (`literal_expr` 2183); `case 'a'` (`case_label` 1741), `= 'x'` (`enumerators` 525); `else if` (`if_stmt` 1365, `else_if: false` always); braceless and empty bodies (`body` 1281); stray `;` (`stmt_inner` 1304); switch (`switch_inner` 1586, `switch_arms` 1672); contextual vs `(struct t){…}` (`init_typed` 2035, `designated_inner` 2101); `struct t` vs `enum t` (`ty_inner` 1180); enumerator use (`primary` 2271).

New since the spec, or missing from its table:

| Written | Lost in | The tree keeps |
|---|---|---|
| `c ? a : b` | `conditional` 1847: an `Expr::If` with tail-only blocks | a `Cond` node (**missing from the spec's table**) |
| `nat a = 1, b = 2;` | `decl` 1424: one `Let` each, later types zero-width (`unwritten` 2362) | one declaration, its type once, its declarators |
| `coord x, y;` in a struct | `member` 690, same rewrite | one member declaration, its names (`box-span.rxc` shows it) |
| `typedef struct pt pt;` | `declare_typedef` 935 returns `None`: **no shared node at all** | the typedef |
| `typedef struct { … } p;` / `typedef enum { … } p;` | `typedef_decl` 759: `RecordType`/`IntConsts` named `p` | typedef with an untagged body |
| `typedef struct t { … } p;` | `typedef_decl` 787: two shared statements | one typedef with a tagged body |
| `(point){ … }` through a typedef | `compound_literal` 2222; kept today only as `RecordLit.written`, and only when alias differs from the struct's name | the alias as written |
| `struct pt x` vs `pt x` | both `Named{pt}`, told apart only by `span.start` (mod.rs:226) | the keyword or its absence |
| `A = 3`, `A = -1`, `A = 'c'`, `A` | `enumerators`: only the value | the written value, or none |
| `case -1:` | `case_label` 1758: `PatternKind::Int` | a negative label |
| `;` in a switch section | `switch_inner` 1606: an empty `Block` statement | the `;` (see below) |
| `list` in its own parentheses, `({1, 2})` | `primary` 2306 | the parentheses (see section 9) |
| trailing `,` in an enum, a designated initializer, a list of structs | `enumerators` 589, `designated_inner` 2121, `init_typed` 2052 | nothing; the printer drops it. **A plain list or argument list refuses one** (2318, 2284), so a broken list must never gain one |

Not lost: `(int)e`, `(nat)e` (`Cast`), `-e` (`Neg`), `char` (kept as the word), `do` (`body_first`), an absent `for` clause. Stdlib names (#336) are ordinary calls.

**A `;` in a switch section cannot be dropped like others.** `default: ;` and `case 1: ; case 2:` are read as a section holding an empty block (1603-1610). Dropping it turns `case 1: ; case 2:` into two stacked labels, and `break; ;` (refused today) into a legal section. Rule: the tree records `Empty` everywhere; the printer drops it in a block and prints it in a switch section and as a body.

## 2. Every diagnostic

E = raised (aborts to `stmt` 1265, `declaration` 467, `members` 654 or `program` 355, which record it and skip). R = recorded, parse goes on. **Skip** = Layout must not report it. Rule used: *Layout reports a diagnostic exactly when the tree lost something the source wrote, the form is one rxC refuses, or a limit was hit.*

### Lexer (all: refuse formatting)

`unterminated comment`; `a number is written in decimal digits only`; `a number with a leading `0` is octal in C…`; `empty character literal`; `a character literal holds one character…`; from `escape::scan_in`: unterminated literal, non-ASCII character, `\0`, octal/hex/unicode escape, unknown escape (two wordings); `unexpected character`.

### Skipped in Layout

| Message | Where | E/R | Class | What the parser does when it is skipped; is the source still recorded |
|---|---|---|---|---|
| the program has no `main` function | program 382 | R | whole | nothing more; yes |
| `main` takes no parameters | item 1003 | R | whole | carries on already; yes |
| no `struct x` / `enum x` is declared | ty_inner 1208 | R | table | carries on; yes. But see L1: `holds_struct` is then false |
| `x` names a …: write … | ty_inner 1205 | R | table | carries on; yes |
| `x` is an enumerator of …; choose another name | not_a_declared_name 723 | R | table | carries on; yes |
| `x` is a typedef; choose another name | 726; enumerators 581 | R | table | carries on; yes |
| the enumerator `x` is already declared in … | 578 | R | table | carries on, first stays in `consts`; yes |
| the typedef `x` is declared twice; `x` is an enumerator of …; `x` is already declared as `struct x` | taken_typedef 899-908 | R | table | today returns `Stmt::Error` and does not enter `typedefs`. Layout: keep the item; enter the table only if the name is in neither `typedefs` nor `consts` |
| `x` is an enumerator of … and cannot be assigned | path 1533 | **E** | table | read the path on; yes |
| `x` is an enumerator of …, not a function | primary 2273 | **E** | table | fall into the call branch; yes |
| a `case` label is a number, a character or an enumerator | case_label 1779 | R | table **only** for a lone identifier (cursor at `end`) | record the name as the label. Any other shape stays refused |
| duplicate `case` value | 1793 | R | whole construct (needs enumerator values) | carries on; yes |
| `n` is larger than the largest `nat` / `int`, `-n` is smaller than … | checked_* 604-620, via 561, 1754, 1767 | R | value range | carries on with a saturated value; yes, **if the printer prints the digits from the source** |
| `x` would be one past the largest `int` | 570 | R | value range | as above |
| a `switch` has one `default`; `default` takes a section of its own… | 1628, 1643 | R | whole construct | carries on; yes |
| this `case` falls through to the next…; `break` in a `switch` must be the last statement… | 1684, 1690 | R | flow | carries on; yes |
| this initializer needs its type: write `(struct name){…}` | primary 2316 | **E** | table or context | L2 |

### Reported in Layout too

- **Refused forms** (`unsupported`…): global variable 518/637/991; `struct` without a tag 629; pointer 706/821/828/1120/1432/1969; bit-field 709; array 710/848/993/1036/1442/1922/2113; function pointer or type 828/836/851; parenthesized name 838; several typedefs at once 847; `#` line 981/1344; prototype 1007 (R, whole item becomes `Error`); reserved words 966 (R), 1229, 1355, 2334; `void` 1179; `string` 1165 (R, type lost); C type words 1222 (R, **word lost**, e.g. `static nat` keeps only `nat`, so it must refuse); comma operator 1475/1821; bitwise 1520/1913/1920/1971; `->` 1923; unary `+` 1968; address 1970; nested designator 2112; cast 2216/2304; `name each member: {…}` (`name_each_member` 2156: rxC refuses positional initializers; its text reads `members` but the refusal is of the form).
- **Grammar**: every `expect` (259); `enum`/`struct` needs `{ … }` 514/632; enumerator value shape 549; empty enum 595 (R), empty struct 674 (R); expected a function 982; expected `(` 995; declared at the top level only 1188/1197/1346/1444; expected a tag 1193; expected a type 1230; missing `}` 1254/1658 (R, deduped against `diags.last()`); `case` outside a `switch` 1326; `else` without `if` 1345; `for` step declares 1393; needs an initial value 1447; statement before the first label 1618 (R, **statement dropped from the tree**); missing label `:` 1806 (R); an operator is a statement 1814; only a named function can be called 2023/2295/2309; expected an expression 2335/2336; a type cannot stand in an expression 2269/2332. The typedef case at 2269 reads a table, but C's grammar says the same thing: keep it.
- **Limits**: program too large 71; type 1127 (E) and 1158 (R, through `typedef_levels`); block 1242/1289/1595; `switch` 1573; initializer 2032/2092/2212/2244; expression 1831/1851/1931/2009; field path 1542; `N further parse errors not reported` 98.

## 3. Tables that decide reading or depth

| Table | Read by | Effect | Lowering needs |
|---|---|---|---|
| `typedefs` | `at_type` 1062, `at_function_start` 1090, `ty_inner` 1154, `primary` 2268, `compound_literal` 2227, `typedef_target` 951 | declaration or expression; cast; which struct an initializer builds | nothing with `Facts` |
| `typedef_levels` | `ty_inner` 1157, `levels_below` | depth charge only | nothing |
| `tags`, `untagged` | `is_struct` 2083 → `holds_struct` → `init` 2031; `compound_literal`; `ty_inner` message | **chooses `init_typed` (limit 24, `{.x=…}`, trailing comma) or `expr`** | nothing |
| `members` | `designated_inner` 2104: the type of each member's value; `name_each_member` text | the same choice, one level down | nothing |
| `consts` | `primary`, `path`, `case_label`, `not_a_declared_name`, `taken_typedef` | errors only, no reading | name → value. The final table is right for every use: uses stand only in function bodies, read after `declarations` |
| `declared` | `program` 332 | takes the pre-read item at its token | nothing |
| `library` | `at_type` 1063, `ty_inner` 1145, `program` 380 | `T` is a type | one `bool` |
| `wrote_type_param` | `item` 1013 | none | nothing: it is the first `T` in source order in the function (return type, parameters, body) |

Layout must build every table as today, including the pre-read, and treat `T` as Library mode does (`T x` is otherwise never valid, so this accepts nothing wrong). A program's own `typedef … T;` changes nothing: either branch records the name.

Reading rules Layout needs beyond silence:

- **L1. `is_struct` by keyword.** In Layout a type *written* `struct t` is a struct whether or not `t` is declared, also through a typedef. Otherwise `struct nope q = {.x = 1};` falls to `expr` and dies at `{ .`, and `(n){.x = 1}` through `typedef struct nope n;` dies as "a cast".
- **L2. Unknown type, read by shape.** Where a struct is undeclared or a member is not in it, `members` has no type and `init(None)` goes to `expr`. In Layout an initializer with an unknown type reads `{ .` as designated, any other `{` as a list whose items are read the same way, and anything else as an expression. About 15 lines. Do **not** instead let `primary` accept `{ .`: that also accepts `struct p q = {.x = 1} + 2;`, a syntax error today.
- **L3. Known types keep today's path**, limit 24 included, so Layout and Program build the same tree.

## 4. Depth

- `descend` (1980) charges: `ty`, `block`, braceless `body`, `switch` braces, `expr`, `conditional`, `unary_operand`, each `.member`, `init_typed`. Not charged: operator levels (`binary`), the call itself, `path` (counted apart, 1538).
- `height` (postfix 1991): a member chain is charged from the deepest point its receiver reached, then given back. It exists for the *shared* spine's sake. All of it is parser state, so D3 keeps it exact as long as the parser's control flow is untouched. Flattening `(p.a).b` into one chain also keeps it: shared spans are the same and the charge is made before the node is built.
- `MAX_EXPANDED_DEPTH` = 24 is an **absolute** depth: `with_expanded_depth` refuses at depth ≥ 24 and lowers `depth_limit` to 24 for everything inside a `switch` or a struct-typed initializer, not 24 more levels.
- Statement nesting in the own tree: ≤ 300 (each `block`/`body` charges one). `else if` costs one per link.
- **Deepest lowering recursion:** `1 || 1 && 1 == 1 < 1 + 1 * (…)` nested to the cap gives 6 `Binary` nodes per level, and 7 with `f(…)` in place of the parentheses, so about 2,100 (`?:`, a prefix and each member are charged a level of their own). Keep `lower_expr` a thin dispatcher with a helper per variant so arms' temporaries stay off the recursive frame, as `parser.rs` does.
- `Drop`: left spines gone, but that right nest of about 2,100 nodes drops through several glue frames a node. Measure it in a debug build on a 1 MiB stack (the bound `MAX_LET_CONDITION_DEPTH`'s comment names, parser.rs:163). If it overflows, one iterative `Drop` on the own `Expr`, as ast.rs:697.
- Existing depth tests (2637, 2668) cover parentheses, blocks, types, `if` chains and field chains, **not** the mixed-operator nest. Add it, through today's pipeline first, so an old overflow is not blamed on the new tree.

## 5. Proposed tree

Names are spans; text is `&src[span]`. Every `span` below is the one the shared node gets unless marked *full* (first token through the closing `;` or `}`).

```rust
pub(crate) struct Unit {
    /// In source order.
    pub items: Vec<Item>,
    /// Declarations the item loop skipped past inside a broken item, by start. Empty in a clean parse.
    pub skipped: Vec<Item>,
}
pub(crate) enum Item {
    Enum(EnumDecl), Struct(StructDecl), Typedef(Typedef), Fn(Function),
    Error { span: Span },
}
pub(crate) struct EnumDecl { pub body: EnumBody, pub span: Span }            // full
pub(crate) struct StructDecl { pub body: StructBody, pub span: Span }        // full
/// `struct tag { … }` without its `;`. span: keyword through `}`.
pub(crate) struct StructBody { pub tag: Option<Span>, pub members: Vec<Member>, pub span: Span }
pub(crate) struct Member { pub ty: Type, pub names: Vec<Span>, pub span: Span }  // full
pub(crate) struct EnumBody { pub tag: Option<Span>, pub items: Vec<Enumerator>, pub span: Span }
pub(crate) struct Enumerator { pub name: Span, pub written: Option<Constant>, pub value: i64, pub span: Span }
/// A number, `-number`, a character or a name where C wants a constant.
pub(crate) struct Constant { pub kind: ConstantKind, pub span: Span }
pub(crate) enum ConstantKind { Number(u64), Negative(i64), Char(char), Name }
pub(crate) struct Typedef { pub target: TypedefTarget, pub name: Span, pub span: Span }  // full
pub(crate) enum TypedefTarget { Type(Type), Struct(StructBody), Enum(EnumBody) }
pub(crate) struct Function { pub ret: Type, pub name: Span, pub params: Vec<Param>, pub body: Block, pub span: Span } // full
pub(crate) struct Param { pub ty: Type, pub name: Span }

pub(crate) struct Type { pub kind: TypeKind, pub span: Span }
pub(crate) enum TypeKind {
    Nat, Int, Char, Bool,
    List { word: Span, item: Box<Type> },
    Struct { tag: Span }, Enum { tag: Span },
    /// A typedef's name, or a library file's `T`.
    Name,
    /// A refused word: only in a tree with a diagnostic.
    Refused,
}

pub(crate) struct Block { pub stmts: Vec<Stmt>, pub span: Span }
pub(crate) struct Stmt { pub kind: StmtKind, pub span: Span }                // full
pub(crate) enum StmtKind {
    Empty,
    Block(Block),
    If { cond: Expr, then: Body, other: Option<Body> },
    While { cond: Expr, body: Body },
    For { init: Option<ForInit>, cond: Option<Expr>, step: Option<Simple>, body: Body },
    Do { body: Body, cond: Expr },
    Switch { scrutinee: Expr, sections: Vec<Section>, close: Span },
    Return(Option<Expr>), Break, Continue,
    Decl(Decl),
    Simple(Simple),
    Error,
}
/// `else if` is `Bare` holding an `If`; an empty body is `Bare` holding `Empty`.
pub(crate) enum Body { Block(Block), Bare(Box<Stmt>) }
pub(crate) enum ForInit { Decl(Decl), Simple(Simple) }
/// `start` is the first token's, which a refused qualifier puts before `ty`.
pub(crate) struct Decl { pub start: usize, pub ty: Type, pub names: Vec<Declarator> }
pub(crate) struct Declarator { pub name: Span, pub value: Expr }
pub(crate) enum Simple {
    Assign { target: Span, path: Vec<Span>, op: Option<BinOp>, value: Expr },
    /// Prefix when `op_span` is before `target`.
    Step { op: BinOp, op_span: Span, target: Span, path: Vec<Span> },
    Expr(Expr),
}
pub(crate) struct Section { pub labels: Vec<Label>, pub stmts: Vec<Stmt> }
/// `colon` is of no width after the last token taken when the `:` is missing.
pub(crate) struct Label { pub kw: Span, pub kind: LabelKind, pub colon: Span }
pub(crate) enum LabelKind { Default, Case(Constant), Refused }

pub(crate) enum Expr {
    Number { value: u64, span: Span },
    Bool { value: bool, span: Span },
    /// `None` once the lexer refused it: lowered to `Expr::Error`.
    Char { value: Option<char>, span: Span },
    Str { parts: Vec<StrPart>, span: Span },
    Name { span: Span },
    Call { name: Span, args: Vec<Expr>, span: Span },
    /// `base.a.b`, never on another `Fields`.
    Fields { base: Box<Expr>, names: Vec<Span>, span: Span },
    /// `parens`: written in parentheses of its own.
    List { items: Vec<Expr>, parens: bool, span: Span },
    Record { ty: RecordTy, open: usize, fields: Vec<Designator>, span: Span },
    Unary { op: UnaryOp, op_span: Span, operand: Box<Expr>, span: Span },
    /// One level's run, left to right; `first` is never a run of the same level.
    Binary { first: Box<Expr>, rest: Vec<Link>, span: Span },
    Cond { cond: Box<Expr>, then: Box<Expr>, other: Box<Expr>, span: Span },
}
pub(crate) struct StrPart { pub span: Span, pub chars: Option<Vec<(char, Span)>> }
pub(crate) enum RecordTy { Context, Struct { tag: Span }, Alias(Span) }
pub(crate) struct Designator { pub name: Span, pub value: Expr }
pub(crate) struct Link { pub op: BinOp, pub op_span: Span, pub operand: Expr }
pub(crate) enum UnaryOp { Not, Neg, Cast(CastTarget) }

/// What the parser's tables resolved, for `lower` alone. The printer never sees it.
pub(crate) struct Facts {
    pub library: bool,
    pub consts: HashMap<String, i64>,
    /// The struct each `Context` or `Alias` record builds, by the offset of its `{`.
    pub records: HashMap<usize, String>,
    /// By the offset of the typedef's name; absent means it declares an alias.
    pub typedefs: HashMap<usize, TypedefFate>,
}
/// `SameTag`: `typedef struct pt pt;`, which declares nothing beside the tag.
pub(crate) enum TypedefFate { SameTag, Refused }
```

`Parsed` becomes `{ unit: Option<Unit>, facts, comments, diags }`; keep a `parse(src) -> { program, diags }` facade over parse + lower, which the inline tests and mod.rs call. The enumerator `value` sits in the tree because `case_label` needs it during the parse; it is computed the same way in every mode, so tree equality across modes still holds.

## 6. Shared spans lowering must reproduce

`merge` is min/max (span.rs:22). Operand spans **exclude** the operand's own parentheses.

| Shared node | Span today |
|---|---|
| `Binary` | fold: first ∪ operand, one node per link (1904) |
| `Field` | receiver ∪ member (2015), per link |
| `Not` | `!` ∪ operand, so `!(a)` ends **before** `)` (1945) |
| `Neg`, `Cast` | `-` or `(` through the **last token taken**, so `-(a)` ends after `)` (1951, 1965). Hence a stored span |
| `?:` → `If` | cond ∪ second; each tail block has its value's span; `else_if: false` (1860-1865) |
| `Expr::If` statement | `if` ∪ last body's shared block span. A braceless `if (c) f();` therefore ends before the `;` |
| body block | braces: `{`..`}`; braceless: first ∪ last shared statement span; empty `;`: zero width at the `;`'s start (1294) |
| `While`, `StepLoop` (`for`) | keyword ∪ body block; `do`: keyword ∪ `;` |
| expression statement | the expression's, without `;` (`through` 2389 leaves it) |
| `Let` | first: `Decl.start`..value end; later: name start..value end; only the **last** ∪ `;`; in a `for` clause none is |
| later declarators' and members' types | every span zero-width at the name's start (`unwritten`) |
| `Assign` | target ∪ value, ∪ `;` outside a `for` clause; `target_span` the name |
| `x++` | value `Nat 1` at the operator; span operator ∪ target path, ∪ `;` outside a clause |
| `Return`, `Break`, `Continue` | keyword ∪ `;` |
| switch `Match` | `switch` ∪ `}` (zero width at the last token's end if missing) |
| section body block | ∪ of shared statement spans, trailing `break;` **included** though popped; no statements: zero width after the last label's `:` |
| arm | first label's keyword ∪ body; pattern: the constant's span, or first ∪ last kept label (`Or`); `default`: a wildcard at its keyword |
| added wildcard arm | zero width at `close.start` |
| section `;` | `Expr::Block`, both spans the `;` |
| string | list over first ∪ last part; each item at its character's source |
| contextual `RecordLit` | `name_span` zero width at `{`; `written: None` |
| `(struct t){…}` | from `(`; `name_span` the tag |
| `(alias){…}` | resolved name equals the alias: `name_span` the alias, `written: None`; else zero width at the alias's start, `written` the alias type |
| `List` type | word..`>`, `name_span` the word; `struct t` type: keyword ∪ tag, `name_span` the tag |
| tagged typedef body | declaration spans `struct`..`}` when an alias or `Error` stands beside it, the whole `typedef` when `SameTag`; alias target `name_span` zero width at the tag's end, span `struct`..tag (787-797) |
| untagged typedef body | `name_span` the typedef name, whole span |
| refused typedef | `Stmt::Error` over the whole declaration, beside a tagged body, alone for an untagged one |
| `Fn` | first token..body end; `type_params`: `T` at its first use, library only |
| `main()` call | zero width at the end of the first `main`'s name; no tail when that `main` has parameters |
| `Program` block | 0..`src.len()` |

Switch lowering order: sections in order; a `default` section is held back and pushed last; second and later `default`s stay in place; a section whose labels are all `Refused` yields no arm.

## 7. Inline tests

parser.rs has 12, and **all survive as they are** behind the `parse(src).program/.diags` facade: `each_statement_form_runs`, `a_missing_return_value_is_void_and_mismatches`, `equality_binds_looser_than_comparison`, `binary_levels_and_associativity`, `each_refusal_is_at_its_construct`, `the_parse_recovers_after_an_error`, `c_refusals_name_the_construct_at_its_span`, `an_unclosed_function_keeps_its_body`, `deep_nesting_is_refused_rather_than_overflowing`, `a_program_over_the_token_cap_is_refused_whole`, `chains_under_parentheses_count_their_receivers_height`, `parse_c_int_neg_cast_enum_and_negative_case`. The last four and `refusals` call `super::parse`; the last also reaches `super::super::type_expr`. lexer.rs's and mod.rs's tests are untouched if `lex` keeps its tuple. `mutability.rs`, `tests/c_typedef_decls_stdlib.rs`, `c_structs.rs`, `c_everyday.rs` and grammar-check's `c.rs` go through `Language::C.parse` and need no change. `mutability::mark_assigned_mutable` keys on `name_span` through the binder: run it after lowering, unchanged.

The differential test should also mutate tokens inside `switch`, typedefs and initializers, run Library mode, compare over-100-error inputs (cap and `diags.last()`), and assert the Layout == Program tree equality.

## 8. The pre-read, and source order

`declarations` (407) runs before the item loop: one scan collects `struct t {`/`enum t {` tags outside braces, a second parses each declaration at brace depth 0 in order and stores it in `declared` by first-token index; then `pos = 0`. `program` (326) walks the tokens in source order and *takes* a stored declaration when it reaches its index, so **pushing each item as the loop meets it gives source order for free**. Entries never reached (inside a broken item's skipped text) go to `skipped`.

Shared order to reproduce: all declarations, stably sorted by `span.start`; then functions; then errors in loop order, then `skipped`'s errors by start. The sort matters in clean programs: a tagged typedef lowers to `[RecordType at `struct`, TypeAlias at `typedef`]` and the sort puts the **alias first**.

## 9. Printer traps found in the grammar

Parentheses the tree drops but the output needs, beyond precedence:

- An expression statement whose leftmost token would be `{` (`({1} == y);`) reads back as a block.
- `- -x`: printed `--x` it is a decrement. Print `- -x`; `-(-x)` costs an extra depth level and can cross the cap.
- `(5).x`: `5.x` is a refused number.
- `({1, 2})` as a struct-typed variable's value or after `(int)`: without the parentheses the first takes the initializer path and is refused, the second is refused as a cast. Hence `List.parens`, printed as written.
- Numbers print from the source digits: an expression literal above `u64::MAX` is saturated by the lexer with no diagnostic (lexer.rs:191), so printing `value` would rewrite it.
- `a ? (b ? c : d) : e` and `a ? b : (c ? d : e)` need no parentheses; a `?:` as the condition or any operand does.
