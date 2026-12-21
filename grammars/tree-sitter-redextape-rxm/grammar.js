/**
 * The redextape rxm text form — HIGHLIGHTING ONLY.
 *
 * Not authoritative. `redextape_core::tm::rxm_syntax`'s `parse_rxm_full` is the parser, and
 * `print_rxm_mapped` and `print_rxm_with_mapped` are the printer AND the classifier. This
 * grammar is held to that classifier span for span by `crates/redextape-grammar-check`; a
 * disagreement is a defect here, never there.
 *
 * ## The form is LINE-ORIENTED and this grammar is not, deliberately
 *
 * `parse_rxm_full` walks `src.split_inclusive('\n')` and decides each line's kind from its first
 * `;`-delimited, trimmed text. A newline is therefore structural to the authority. Here it is in
 * `extras`, so this grammar accepts `halt jmp foo` on one line where the authority rejects it.
 *
 * THAT IS AN ACCEPT-MORE DIVERGENCE, and it is the right direction for an editor, which is where a
 * half-typed buffer is not an error worth underlining. It is also unreachable by the differential,
 * whose corpus is printed output and therefore always one construct per line. The opposite
 * divergence — a rule REJECTING input the real parser accepts — is a defect, and the aliasing below
 * exists to close exactly that hole rather than open a new one.
 *
 * The one place a newline still matters is `comment`, whose pattern stops at the end of its line. A
 * comment pattern matching "any character" INCLUDING the newline would eat the following line,
 * silently deleting constructs from the tree, and the differential would report that as a
 * span-count mismatch a hundred lines further down rather than as a comment problem.
 *
 * ## A LABEL MAY BE SPELLED LIKE A MNEMONIC, AND THE AUTHORITY SAYS SO FIRST
 *
 * `parse_rxm_nav`, which `parse_rxm_full` wraps, checks `strip_suffix(':')` BEFORE it dispatches on
 * `result` or on a mnemonic — its own comment says the label check "must win over the `result`
 * directive dispatch", and the same order applies to every mnemonic: `add:` is a label, not a
 * truncated `add` instruction.
 *
 * Without `_label_name`'s aliases, `word: $ => $.identifier` would make tree-sitter's automatic
 * keyword extraction claim `add` as the `reg_reg_reg_instruction` keyword everywhere the literal
 * text `add` appears, including at the position `_label_name` occupies — turning `add:` into an
 * ERROR node, a rule REJECTING input the real parser accepts. Aliasing each reserved word to
 * `$.identifier` inside `_label_name` gives the lexer a second, equally valid reading of that exact
 * text in label position, and LR(1) lookahead on the token that follows (`:` versus an operand, or
 * versus a type name for `result`) settles which reading applies — no `conflicts` declaration
 * is needed.
 *
 * The aliases are needed ONLY at line start, where the mnemonics and `result` genuinely are valid
 * productions. Tree-sitter's keyword substitution only fires where the keyword token is valid in the
 * current parser state, so `target:` position needs no aliasing of its own: `$.identifier` already
 * accepts any reserved spelling there. The same rule keeps a type name (`Nat`, `List`) a keyword only
 * after `result`, so a label spelled like one needs no alias either.
 *
 * ## EIGHT INSTRUCTION RULES, NAMED AFTER THEIR SHAPE, NOT COLLAPSED INTO ONE
 *
 * An operand's kind is fixed by its MNEMONIC, never by its spelling — `Operand`'s own doc says a
 * label named `retry` can never be mistaken for a register. A single generic `instruction` rule with
 * a repeated operand cannot express that: it would have to guess an operand's kind from its
 * spelling, which is the one thing both the printer and the parser refuse to do. So there is one
 * rule per `Shape`, a direct mirror of `MNEMONICS` rather than an invention, and the rules are named
 * `nullary_instruction` / `reg_instruction` / `reg_reg_instruction` / `reg_reg_reg_instruction` /
 * `imm_instruction` / `branch_instruction` / `jump_instruction` / `fail_instruction` because those names are what appears
 * in queries, in `test/corpus/*.txt`, and in an editor's structural navigation.
 *
 * ## No `locals.scm`
 *
 * A label reference resolves against the program's own label table, which `parse_rxm` builds and
 * `Program::validate()` checks. Name resolution has an owner and it is not this grammar.
 */

// The 41 mnemonics `MNEMONICS` (rxm_syntax) holds, grouped by the `Shape` that decides how many
// operands follow and what each one IS. The grouping is the whole reason there are eight
// instruction rules rather than one: an operand's kind comes from its mnemonic, never from its
// spelling, so a rule that read operands generically could not tell `jz r0, retry` apart from
// `mov r0, r1` without guessing.
const NULLARY = ['ret', 'halt'];
const R       = ['nil'];
const RR      = ['mov', 'n2i', 'i2n', 'head', 'tail', 'isempty', 'box', 'box_get', 'box_set'];
const RRR     = [
  'add', 'sub', 'mul', 'cmpeq', 'cmpne', 'cmplt', 'cmple', 'cmpgt', 'cmpge',
  'iadd', 'isub', 'imul', 'idiv', 'imod', 'icmpeq', 'icmpne', 'icmplt', 'icmple', 'icmpgt', 'icmpge',
  'cons', 'div', 'mod',
];
const RI      = ['li', 'ili'];
const RL      = ['jz'];
const L       = ['jmp', 'call'];
const S       = ['fail'];

// The header directive's keyword. Spelled once here and used both in `RESERVED` and in the
// `result` rule below, because those two spellings MUST agree: if `RESERVED` ever lost it, a
// label literally named `result:` would stop parsing, and `parse_rxm_full` handles that case
// explicitly.
const RESULT = 'result';

// The keywords of a type declaration line, spelled once for `RESERVED` and the `type_declaration` rule, for the
// reason `RESULT` gives: `enum:` and `struct:` are labels, as `parse_rxm_full` reads them.
const DECLARE = ['enum', 'struct'];

// `choice()` of a single element is a `tree-sitter generate` warning ("contains a `seq` or
// `choice` rule with a single element"), which four of the eight shapes below hit, since they hold
// exactly one mnemonic (`R`, `RI`, `RL`, `S`). `oneOf` collapses that case in one place so all eight
// rules stay written the same way rather than special-casing four of them.
const oneOf = xs => (xs.length === 1 ? xs[0] : choice(...xs));

// Every word this grammar spells as a string literal, and therefore every word tree-sitter's
// keyword extraction would otherwise refuse to read as a label name. See `_label_name`.
const RESERVED = [...NULLARY, ...R, ...RR, ...RRR, ...RI, ...RL, ...L, ...S, RESULT, ...DECLARE];

module.exports = grammar({
  name: 'redextape_rxm',

  extras: $ => [/[ \t\r\n]/, $.comment],

  word: $ => $.identifier,

  // A function's parameter list and a tuple share `(T, T` and part only at what follows the `)`: `->`
  // makes a function, anything else a tuple. That is past LR(1)'s one token of lookahead, so the two are
  // declared a conflict and parsed both ways until the `)` settles it, as `parse_ty` does by peeking.
  conflicts: $ => [[$.function_type, $.tuple_type]],

  rules: {
    source_file: $ => repeat($._line),

    _line: $ => choice($.result, $.type_declaration, $.label, $._instruction),

    // The whole header: one directive and the declarations its type reaches. `RxmHeader`'s doc says why
    // there is no `version`: the rxm form has had one encoding since it existed, and a directive with a
    // single legal value is a field nothing can use.
    result: $ => seq(RESULT, field('type', $._type)),

    // `enum Tree<T> { Leaf, Node(Tree<T>, T) }` or `struct P<T> { x: Nat, y: T }`, as `ty::show_def` writes a
    // declaration and `ty::parse_def` reads one. A trailing `,` is allowed, as `parse_def` allows it.
    type_declaration: $ => choice(
      seq('enum', field('name', $.type_name), optional($.type_parameters), '{',
        optional(seq($.variant, repeat(seq(',', $.variant)), optional(','))), '}'),
      seq('struct', field('name', $.type_name), optional($.type_parameters), '{',
        optional(seq($.field_declaration, repeat(seq(',', $.field_declaration)), optional(','))), '}'),
    ),
    type_parameters: $ => seq($._open_arguments, field('parameter', $.type_name),
      repeat(seq(',', field('parameter', $.type_name))), '>'),
    variant: $ => seq(field('name', $.type_name),
      optional(seq('(', field('field', $._type), repeat(seq(',', field('field', $._type))), ')'))),
    field_declaration: $ => seq(field('name', $.type_name), ':', field('type', $._type)),

    // A type is a node per part, `show`'s form and `parse_ty`'s grammar, so an editor colours each type
    // name and each bracket the way the printer classifies them. Plain string tokens: `word` makes the
    // type names keywords only where a type can stand, so a name spelled `Nat` elsewhere is still an
    // `identifier`.
    _type: $ => choice($.primitive_type, $.list_type, $.named_type, $.function_type, $.tuple_type),
    primitive_type: _ => choice('Nat', 'Int', 'Bool', 'Unit', 'Char', 'String'),
    list_type: $ => seq('List', '<', field('element', $._type), '>'),
    // A declared type, `Tree` or `Option<Nat>`. Its name is a `type_name`, not an `identifier`, whose pattern would
    // run on through `<Nat>`. Its arguments open with `_open_arguments`, for the reason given there.
    named_type: $ => seq(field('name', $.type_name), optional(seq(
      $._open_arguments, field('argument', $._type), repeat(seq(',', field('argument', $._type))), '>'))),
    // The `<` after a declared name. A label may follow a complete `result Tree` on the next line, and an
    // `identifier` matches `<Nat>:` whole, so without the precedence the longer label would win the `<`.
    _open_arguments: _ => alias(token(prec(1, '<')), '<'),
    // The names a header declares: a type, its parameters, its variants and its fields, all `parse_def`'s
    // `[A-Za-z_][A-Za-z0-9_]*`.
    type_name: _ => /[A-Za-z_][A-Za-z0-9_]*/,
    // A `(` opens a function's parameters when `->` follows its `)`, else a tuple, as in `parse_ty`; it
    // never groups, so `(Nat) -> (Nat) -> Nat` has one parse: a function whose result is a function.
    function_type: $ => seq(
      '(',
      optional(seq(field('parameter', $._type), repeat(seq(',', field('parameter', $._type))))),
      ')',
      '->',
      field('result', $._type),
    ),
    // Two or more parts and no `->` after them, as `parse_ty` reads a parenthesised list. No trailing
    // comma: `show` writes none and `parse_ty` refuses one.
    tuple_type: $ => seq(
      '(',
      field('part', $._type),
      repeat1(seq(',', field('part', $._type))),
      ')',
    ),

    label: $ => seq(field('name', $._label_name), ':'),

    // A LABEL MAY BE SPELLED LIKE A MNEMONIC, AND THE AUTHORITY SAYS SO FIRST. `parse_rxm_nav`, which
    // `parse_rxm_full` wraps, checks `strip_suffix(':')` BEFORE it dispatches on `result` or on a
    // mnemonic, with its own comment explaining that order. Without these aliases,
    // `word: $ => $.identifier` makes `add:` an ERROR node — see the module doc above. The alias
    // makes each one a plain `(identifier)` in the tree, so `queries/highlights.scm`'s
    // `(label name: (identifier) @label)` still fires on it.
    _label_name: $ => choice($.identifier, ...RESERVED.map(w => alias(w, $.identifier))),

    _instruction: $ => choice(
      $.nullary_instruction,
      $.reg_instruction,
      $.reg_reg_instruction,
      $.reg_reg_reg_instruction,
      $.imm_instruction,
      $.branch_instruction,
      $.jump_instruction,
      $.fail_instruction,
    ),

    nullary_instruction:     _  => oneOf(NULLARY),
    reg_instruction:         $  => seq(oneOf(R),   $.register),
    reg_reg_instruction:     $  => seq(oneOf(RR),  $.register, ',', $.register),
    reg_reg_reg_instruction: $  => seq(oneOf(RRR), $.register, ',', $.register, ',', $.register),
    imm_instruction:         $  => seq(oneOf(RI),  $.register, ',', $.immediate),
    branch_instruction:      $  => seq(oneOf(RL),  $.register, ',', field('target', $.identifier)),
    jump_instruction:        $  => seq(oneOf(L),   field('target', $.identifier)),
    fail_instruction:        $  => seq(oneOf(S),   field('message', $.string)),

    // `rr` FIRST. The three spellings `reg_str` produces, and the three `parse_reg` reads back.
    // The reader is more permissive than the printer is precise — `r007` reads as `Reg::Loc(7)`
    // and prints back as `r7` — and this pattern follows the reader there, since a hand-typed buffer
    // is what an editor colours.
    register: _ => token(/rr|r[0-9]+|a[0-9]+/),

    // ONE TOKEN INCLUDING THE `#` AND OPTIONAL `-`. `operand_str` writes `format!("#{n}")` /
    // `format!("#{v}")` and the printer pushes a single `Nat` span over the whole thing; splitting
    // it costs a span-count mismatch at the first `li` or `ili`.
    immediate: _ => token(/#-?[0-9]+/),

    // ONE TOKEN, QUOTES AND ESCAPES INCLUDED, AND IT HOLDS A `;` OR A `,`. `operand_str` writes the
    // message through the source language's literal writer and the printer pushes one `Str` span over
    // it; `split_comment` cuts a `fail` line's comment only after the closing quote. An escape is a
    // backslash and any one character but a line break, as in the mini grammar's `string`.
    string: _ => token(seq('"', repeat(choice(/[^"\\\r\n]/, /\\[^\r\n]/)), '"')),

    // `label_name_representable`'s alphabet, spelled as a character class: non-empty, no
    // whitespace, and none of `; : ,` — the format's own separators. A `>` or `<` is ordinary, so
    // `List<x>:` is a label; a `result` type is `_type`'s tokens, never this one.
    identifier: _ => token(/[^\s;:,]+/),

    // MUST NOT CROSS A NEWLINE. `parse_rxm_full` splits each line at its first `;`, so a comment
    // ends at the end of its line and nowhere else. A `/;.*/` that ate the following line would
    // silently delete constructs from the tree and surface as a span-count mismatch a hundred lines
    // further down rather than as a comment problem.
    comment: _ => token(seq(';', /[^\n]*/)),
  },
});
