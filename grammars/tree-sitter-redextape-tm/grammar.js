/**
 * The redextape TM text form — HIGHLIGHTING ONLY.
 *
 * Not authoritative. A `.tm` file is a char machine's or a symbolic one's, and `tm::file`'s `parse_tm_file`
 * hands each to the parser of its form. For a char machine `redextape_core::tm::syntax`'s `parse_tm_full` is
 * that parser, and `print_tm_inner` (through `print_tm_mapped` and `print_tm_with_mapped`) is the printer AND
 * the classifier. For a symbolic one they are `parse_symbolic_nav` and `print_symbolic_mapped`, and the module
 * doc of `tm/symbolic/syntax.rs` is the format. This grammar reads both forms and is held to those classifiers
 * span for span by `crates/redextape-grammar-check`; a disagreement is a defect here, never there.
 *
 * ## The form is LINE-ORIENTED and this grammar is not, deliberately
 *
 * Both parsers walk `src.split_inclusive('\n')` and decide each line's kind from its leading
 * token. A newline is therefore structural to the authority. Here it is in `extras`, so this grammar
 * accepts `tapes 5 start pc0` on one line where the authority rejects it.
 *
 * THAT IS AN ACCEPT-MORE DIVERGENCE AND IT IS THE RIGHT DIRECTION FOR AN EDITOR, which is where a
 * half-typed buffer is not an error worth underlining. It is also unreachable by the differential,
 * whose corpus is printed output and therefore always one construct per line. The opposite
 * divergence — a rule REJECTING input the real parser accepts — is a defect.
 *
 * A hand-typed buffer reaches these accept-more divergences too, and the README gives each its examples:
 *
 *   1. one construct per line is not enforced (above);
 *   2. header directives are not required to precede the first `state`;
 *   3. a header is not required to be COMPLETE, nor a `tape <i>`'s index to be in range. Both are whole-file
 *      properties and a CST is the wrong place to check them — an editor should not underline a header the
 *      moment you type its first line;
 *   4. a `reduced` line's stages need not be the STRICTLY ASCENDING list `header.rs`'s `is_stage_list`
 *      demands: `reduced` here is `_stage (',' _stage)*`, so a repeat and a reordering both parse;
 *   5. a stage name may end in a `\r` MID-LINE, because `fold` is `/fold\r?/` (see the rule);
 *   6. the blanks between a line's words are not checked: words may run together, as in `version1`, `[*1]`,
 *      `move [SR]` or `rr :=r0+1`, and a tab may stand where a char machine's line needs a space;
 *   7. a file may mix the two forms: a rule, a directive or a `tapes` line of one under an `encoding`
 *      that names the other. Which form a file has is a whole-file property, as in 3.
 *
 * No printer writes any of them, so none can reach the differential. They matter only to a hand-typed
 * buffer, where accepting more is the point.
 *
 * The one place a newline still matters is `comment`, whose pattern stops at the end of its line. A
 * comment pattern matching "any character" INCLUDING the newline would eat the following line,
 * silently deleting constructs from the tree, and the differential would report that as a span-count
 * mismatch a hundred lines further down rather than as a comment problem.
 *
 * ## ONE BARE-WORD TOKEN, DISTINGUISHED BY FIELD RATHER THAN BY PATTERN
 *
 * A state name is whatever is left after trimming: the module doc's rule is "no whitespace or
 * reserved `; * : [ ]`", so `wl1s2.s.sk0` and `add4.a.c.cwb` are single names and dots and digits are
 * ordinary characters. An encoding name (`unary`) and a packed tape run (`#0000#0000#`) fall inside
 * that same class. They are ONE token, `identifier`, because they genuinely are one lexical class in
 * this form — and `queries/highlights.scm` tells them apart by the FIELD they sit in, which is what
 * lets `state pc0:` be a `@label` and `goto pc0` a `@label.reference` without two
 * identically-patterned tokens fighting in the lexer.
 *
 * Five things are deliberately NOT `identifier`:
 *   - `symbol` is a SINGLE character, because `write_syms` pushes one span per symbol inside `[..]`
 *     while `write_header` pushes ONE span for a whole packed run. Same-looking text, two span
 *     shapes, so two nodes.
 *   - `head_move` is its own token, `/[LRS]/`.
 *   - a `result` type is `_type`, a node per part: `write_header` pushes a span per type name and
 *     per bracket, `,` and `->`, as the rxm printer does.
 *   - a name in a type declaration, a variant's and a field's among them, is `type_name`: an
 *     `identifier` would run on through the `<`, `(` or `,` after one.
 *   - a symbolic machine's tape is `tape_name`: there is a fixed set of them, and a rule sets one against
 *     a `(`, a `)` or a `,` that `identifier` would take in.
 *
 * ## What this grammar does NOT accept, on purpose
 *
 *   - `<state 7>` — what the printer of either form writes for a `goto` to a state its `Machine` does not
 *     have. It contains a space, and that form's `Machine::validate()` rejects such a machine. Widening
 *     `identifier` to admit it would be shaping a rule around text no valid machine prints.
 */
module.exports = grammar({
  name: 'redextape_tm',

  // The mini-language's `extras` answers to `is_ascii_whitespace()` and λ's to
  // `char::is_whitespace()`. THIS one answers to neither. Both parsers split lines themselves and then trim
  // by `char::is_whitespace()`, but they part a line's words differently: `parse_tm_full`'s
  // `strip_prefix("tapes ")` family requires a literal SPACE, and `parse_symbolic_nav` takes any whitespace.
  // The narrow ASCII set covers what the printers emit, a space or a newline; widening it would claim
  // agreement this grammar has no authority to check.
  extras: $ => [/[ \t\r\n]/, $.comment],

  // Makes the generated parser extract keywords from `identifier`.
  word: $ => $.identifier,

  // A function's parameter list and a tuple share `(T, T` and part only at what follows the `)`: `->`
  // makes a function, anything else a tuple. That is past LR(1)'s one token of lookahead, so the two are
  // declared a conflict and parsed both ways until the `)` settles it, as `parse_ty` does by peeking.
  //
  // `stack == _` tests a cell and `stack == 1` computes, and the two part after the `==`, by which time an
  // operand would have had to be reduced. So those are declared a conflict too, settled by the word after it.
  conflicts: $ => [[$.function_type, $.tuple_type], [$.cell_test, $._operand]],

  rules: {
    source_file: $ => repeat($._line),

    // Order is NOT enforced. Both parsers require header directives to precede the first `state`
    // (`header_position` returns a diagnostic otherwise) and this grammar does not, which is the same
    // accept-more choice as the newline one above. The printers always emit them in position.
    _line: $ => choice($.tapes, $.start, $._directive, $.tape, $.state),

    // A char machine's file counts its tapes and a symbolic one's lists them.
    tapes: $ => seq('tapes', choice($.number, repeat1(choice($.tape_name, $.shared_tape)))),

    // One tape and the registers its cells hold.
    shared_tape: $ => seq(alias('shared', $.tape_name), '(', repeat1($.tape_name), ')'),
    // Every tape's name but `shared`, which is a token apart because it alone opens a list on a `tapes` line.
    // In a rule `shared` is a tape's name like the others, which is what `_tape` makes of it.
    tape_name: _ => token(/rr|[ra][0-9]+|pairs|boxes|work|stack|heap|box/),
    _tape: $ => choice($.tape_name, alias('shared', $.tape_name)),

    start: $ => seq('start', field('target', $.identifier)),

    // One node per directive rather than a shared `(directive key: value:)`, because the queries must
    // give `encoding`'s operand and `result`'s operand DIFFERENT captures (`@variable` and `@type`,
    // both projecting to `Ident`).
    _directive: $ => choice(
      $.version, $.encoding, $.width, $.slots, $.result, $.type_declaration, $.reduced, $.steps, $.reg_tapes,
      $.arithmetic,
    ),

    version: $ => seq('version', $.number),
    encoding: $ => seq('encoding', field('name', $.identifier)),
    width: $ => seq('width', $.number),
    slots: $ => seq('slots', $.number),
    result: $ => seq('result', field('type', $._type)),

    // A declaration the `result` type reaches, `enum Tree<T> { Leaf, Node(Tree<T>, T) }` or `struct P<T> { x: Nat,
    // y: T }`, as `ty::show_def` writes it and `ty::parse_def` reads it. A trailing `,` is allowed, as `parse_def`
    // allows it.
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
    // name and each bracket the way the printer classifies them. Plain string tokens: the generated lexer
    // tries only what can stand at a place, and these stand only in a type, so a state spelled `Nat` is
    // still an `identifier`.
    _type: $ => choice($.primitive_type, $.list_type, $.named_type, $.function_type, $.tuple_type),
    primitive_type: _ => choice('Nat', 'Int', 'Bool', 'Unit', 'Char', 'String'),
    list_type: $ => seq('List', '<', field('element', $._type), '>'),
    // A declared type, `Tree` or `Option<Nat>`. Its name is a `type_name`, not an `identifier`, whose pattern would
    // run on through `<Nat>`. Its arguments open with `_open_arguments`, for the reason given there.
    named_type: $ => seq(field('name', $.type_name), optional(seq(
      $._open_arguments, field('argument', $._type), repeat(seq(',', field('argument', $._type))), '>'))),
    // The `<` after a declared name. After a mistake, such as the `,` in `enum Tree, <T> { L }`, the lexer looks
    // for every token there is, and an `identifier` matches `<T>` whole. The precedence keeps that longer token
    // from winning the `<`, so the parameters are still read.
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

    // A reduced file's stages. `identifier` is `[^\s;*:\[\]]+`, which admits `,` and stops only at
    // whitespace, so what a stage name is followed by decides whether it survives. `single-tape 5` and
    // `two-symbol _#` are followed by a SPACE, so `identifier` covers the name and no more. `fold` is
    // followed straight by the printer's `,`, so `identifier` covers `fold,` — one token, and the seq
    // fails.
    //
    // What fixes it is keeping every stage name OUT of the generated keyword lexer, and `\r?` is what does
    // that. A word in there is first read as an `identifier`, so with one stage name in it the lexer looks for
    // an `identifier` here, and `fold,` is a longer one than `fold`.
    //
    // The cost is divergence 5 in the module doc: this admits `fold\r` mid-line, which the authority
    // refuses. A stage name ending in `\r` at a line's END is read, since `parse_tm_full` strips
    // that one.
    reduced: $ => seq('reduced', $._stage, repeat(seq(',', $._stage))),
    _stage: $ => choice($.fold, $.single_tape, $.two_symbol),
    fold: $ => alias(token(/fold\r?/), $.stage),
    single_tape: $ => seq(alias(token(/single-tape/), $.stage), $.number),
    // The authority takes the code's symbols as the rest of the line, a `,` among them, and one
    // `identifier` token is exactly that: it stops only at whitespace or a reserved `; * : [ ]`.
    two_symbol: $ => seq(alias(token(/two-symbol/), $.stage), field('symbols', $.identifier)),
    steps: $ => seq('steps', $.number),

    // A symbolic file's two directives. What `arithmetic` says is one fixed text, which the printer gives one
    // span and the parser compares whole, so it is one token here.
    reg_tapes: $ => seq('reg-tapes', $.number),
    arithmetic: $ => seq('arithmetic', $.arithmetic_rules),
    arithmetic_rules: _ => 'nat 64-bit saturating, int 64-bit checked, division by 0 checked',

    // `cells` is optional so that a half-typed `tape 0` is no error here. The authority refuses one with no
    // cells, and no printer writes one: `TmHeader::new` drops empty tapes.
    tape: $ => seq('tape', field('index', $.number), optional(field('cells', $.identifier))),

    // Rules nest INSIDE their state rather than sitting beside it. Both parsers attach each rule line to
    // the last state begun above it, so nesting is what the authority already means; it also gives an
    // editor something to fold. An `accept` state carries no rules — either form's `Machine::validate()`
    // rejects any, and `print_tm_mapped` drops them — so the choice is exclusive here too.
    //
    // A file's rules are all of one form, the one its `encoding` line names. Which form that is is a fact about
    // the whole file, so a state here takes either.
    state: $ => seq('state', field('name', $.identifier), ':',
      choice('accept', repeat(choice($.rule, $.symbolic_rule)))),

    rule: $ => seq(
      field('read', $.group),
      '->',
      'write', field('write', $.group), ',',
      'move', field('move', $.move_group), ',',
      'goto', field('target', $.identifier),
    ),

    symbolic_rule: $ => seq(
      optional(seq('if', $._condition, repeat(seq('and', $._condition)))),
      '->',
      repeat(seq(choice($.assignment, $.tape_move), ',')),
      'goto', field('target', $.identifier),
    ),
    _condition: $ => choice($.cell_test, $._expression),
    cell_test: $ => seq(field('tape', $._tape), choice(seq(alias('==', $.operator), $.cell), seq('is', 'number'))),
    // The two cells that are no number: a blank and the mark. A rule tests for either and writes only the blank.
    cell: _ => choice('_', '#'),
    assignment: $ => seq(field('tape', $._tape), ':=', choice(alias('_', $.cell), $._expression)),
    tape_move: $ => seq('move', field('tape', $._tape), $.head_move),

    // One operation and no more, as the parser reads it: no operator has precedence, so an operand that is an
    // operation itself is in parentheses.
    _expression: $ => choice($._operand, $.binary_expression),
    binary_expression: $ => seq($._operand, $._operator, $._operand),
    _operand: $ => choice(
      $._tape, $.number, alias($._negative_number, $.number), $.conversion, seq('(', $._expression, ')'),
    ),
    conversion: $ => seq(choice('n2i', 'i2n'), '(', $._expression, ')'),
    // An `i` marks the operators that read their operands as signed. Each is aliased, which leaves the
    // `operator` node no child: a `<` or `>` inside it would be a type's bracket to the queries.
    _operator: $ => choice(...[
      '+', '-', '*', '/', '%', '==', '!=', '<', '<=', '>', '>=',
      '+i', '-i', '*i', '/i', '%i', '<i', '<=i', '>i', '>=i',
    ].map(spelling => alias(spelling, $.operator))),
    // Apart from `number`, so that a count such as `tapes -3` is still refused.
    _negative_number: _ => token(/-[0-9]+/),

    group: $ => seq('[', repeat($.symbol), ']'),
    move_group: $ => seq('[', repeat($.head_move), ']'),

    // `*` is the read-wildcard / write-unchanged marker and is excluded from `identifier`, so it is
    // spelled out here. Everything else is ONE character: `_` is the blank, and the rest is whatever
    // the machine's alphabet holds — the encodings write `# 1 0 @`, and a REDUCED file adds the
    // reductions' own markers (`single_tape.rs`'s `< >` and `A`-`Z`/`a`-`z`, `one_way.rs`'s `|`).
    symbol: $ => choice('*', $._symbol_char),
    _symbol_char: _ => token(/[^\s;*:\[\]]/),

    head_move: _ => token(/[LRS]/),

    number: _ => token(/[0-9]+/),

    // "No whitespace or reserved `; * : [ ]`" — the module doc's own rule, spelled as a character
    // class. BOTH brackets need a backslash inside the class — tree-sitter's regex engine rejects a
    // bare `[` there as an unclosed character class, which is a generate-time error, not a silent one.
    identifier: _ => token(/[^\s;*:\[\]]+/),

    // MUST NOT CROSS A NEWLINE. Both parsers strip a whole-line comment before dispatch and split every
    // line kind at its FIRST `;`, so a comment ends at the end of its line and nowhere else.
    comment: _ => token(seq(';', /[^\n]*/)),
  },
});
