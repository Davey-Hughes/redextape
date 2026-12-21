/**
 * The redextape TM text form — HIGHLIGHTING ONLY.
 *
 * Not authoritative. `redextape_core::tm::syntax`'s `parse_tm_full` is the parser, and
 * `print_tm_inner` (through `print_tm_mapped` and `print_tm_with_mapped`) is the printer AND the
 * classifier. This grammar is held to that classifier span for span by
 * `crates/redextape-grammar-check`; a disagreement is a defect here, never there.
 *
 * ## The form is LINE-ORIENTED and this grammar is not, deliberately
 *
 * `parse_tm_full` walks `src.split_inclusive('\n')` and decides each line's kind from its leading
 * token. A newline is therefore structural to the authority. Here it is in `extras`, so this grammar
 * accepts `tapes 5 start pc0` on one line where the authority rejects it.
 *
 * THAT IS AN ACCEPT-MORE DIVERGENCE AND IT IS THE RIGHT DIRECTION FOR AN EDITOR, which is where a
 * half-typed buffer is not an error worth underlining. It is also unreachable by the differential,
 * whose corpus is printed output and therefore always one construct per line. The opposite
 * divergence — a rule REJECTING input the real parser accepts — is a defect.
 *
 * Five of the accept-more divergences reachable from a hand-typed buffer:
 *
 *   1. one construct per line is not enforced (above);
 *   2. header directives are not required to precede the first `state`, where `header_position`
 *      returns a diagnostic if they do not;
 *   3. a header is not required to be COMPLETE. `HeaderParts::finish` answers "incomplete header:
 *      missing ..." unless all four of `encoding`/`width`/`slots`/`result` are present once ANY
 *      header directive is, and it separately rejects a `tape <i>` whose index falls outside
 *      `0..n_tapes`. This grammar has no opinion about either, because both are whole-file
 *      properties and a CST is the wrong place to check them — an editor should not underline a
 *      header the moment you type its first line.
 *   4. a `reduced` line's stages need not be the STRICTLY ASCENDING list `header.rs`'s
 *      `is_stage_list` demands. `reduced` here is `_stage (',' _stage)*`, so a repeat and a
 *      reordering both parse — `reduced fold, fold, fold` gives three `fold` nodes, and `reduced
 *      single-tape 5, fold` gives them in that order — where the authority answers a diagnostic for
 *      either. The one arrangement that ERRORs here is a `two-symbol` followed by a comma, because
 *      its `symbols` is one `identifier` and swallows that comma; that is an accident of the token
 *      and not a check, and `reduced single-tape 5, fold, two-symbol _#` parses clean.
 *   5. a stage name may end in a `\r` MID-LINE, because `fold` is `/fold\r?/` (see the rule). The
 *      authority strips a `\r` only from a line's END, so `reduced fold\r, single-tape 5` reaches
 *      `parse_stages` with `fold\r` as the item, matches no stage name, and is a diagnostic.
 *
 * Every one of the five is unreachable from printed output, so none of them can reach the
 * differential: `write_reduced` writes the stages it is handed and never writes a `\r`, and
 * `Reduction`'s precondition requires those stages to satisfy `is_stage_list`. They matter only to a
 * hand-typed buffer, where accepting more is the point.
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
 * Three things are deliberately NOT `identifier`:
 *   - `symbol` is a SINGLE character, because `write_syms` pushes one span per symbol inside `[..]`
 *     while `write_header` pushes ONE span for a whole packed run. Same-looking text, two span
 *     shapes, so two nodes.
 *   - `head_move` is its own token, `/[LRS]/`.
 *   - a `result` type is `_type`, a node per part: `write_header` pushes a span per type name and
 *     per bracket, `,` and `->`, as the rxm printer does.
 *
 * ## What this grammar does NOT accept, on purpose
 *
 *   - `<state 7>` — `write_state_name`'s fallback for a `Machine` whose `next` is out of range. It
 *     contains spaces, `Machine::validate()` rejects such a machine and `lower_tm` never builds one.
 *     Widening `identifier` to admit it would be shaping a rule around text no authority produces.
 */
module.exports = grammar({
  name: 'redextape_tm',

  // The mini-language's `extras` answers to `is_ascii_whitespace()` and λ's to
  // `char::is_whitespace()`. THIS one answers to neither: `parse_tm_full` does its own line splitting
  // and then `trim_start()`/`trim()`, which is `char::is_whitespace()` — but every construct here is
  // separated by literal spaces the printer wrote, and the header's `strip_prefix("tapes ")` family
  // requires a literal SPACE rather than any whitespace. The narrow ASCII set is what the printer
  // actually emits; widening it would claim agreement this grammar has no authority to check.
  extras: $ => [/[ \t\r\n]/, $.comment],

  // Makes the generated parser extract keywords from `identifier`.
  word: $ => $.identifier,

  // A function's parameter list and a tuple share `(T, T` and part only at what follows the `)`: `->`
  // makes a function, anything else a tuple. That is past LR(1)'s one token of lookahead, so the two are
  // declared a conflict and parsed both ways until the `)` settles it, as `parse_ty` does by peeking.
  conflicts: $ => [[$.function_type, $.tuple_type]],

  rules: {
    source_file: $ => repeat($._line),

    // Order is NOT enforced. `parse_tm_full` requires header directives to precede the first `state`
    // (`header_position` returns a diagnostic otherwise) and this grammar does not, which is the same
    // accept-more choice as the newline one above. The printer always emits them in position.
    _line: $ => choice($.tapes, $.start, $._directive, $.tape, $.state),

    tapes: $ => seq('tapes', $.number),

    start: $ => seq('start', field('target', $.identifier)),

    // One node per directive rather than a shared `(directive key: value:)`, because the queries must
    // give `encoding`'s operand and `result`'s operand DIFFERENT captures (`@variable` and `@type`,
    // both projecting to `Ident`).
    _directive: $ => choice($.version, $.encoding, $.width, $.slots, $.result, $.type_declaration, $.reduced, $.steps),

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
    // The `<` after a declared name. A complete `result Tree` may be followed by a line's keyword, which is lexed
    // as an `identifier` first, and an `identifier` matches `<Nat>` whole, so without the precedence the longer
    // token would win the `<`.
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
    // What fixes it is keeping the token OUT of the generated keyword lexer, and `\r?` is what does
    // that. `/fold\r?/` stays out because it matches a string `identifier` cannot, so `word` does not
    // subsume it.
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

    // `cells` is optional: `TmHeader::new` drops empty tapes, so a written `tape` line always has a
    // run — but `parse_cells` answers `[]` for an empty one, so the form admits it.
    tape: $ => seq('tape', field('index', $.number), optional(field('cells', $.identifier))),

    // Rules nest INSIDE their state rather than sitting beside it. `parse_tm_full` attaches each rule
    // line to `states.last_mut()`, so nesting is what the authority already means; it also gives an
    // editor something to fold. An `accept` state carries no rules — `print_tm_mapped` drops them and
    // `Machine::validate()` rejects any that survive — so the choice is exclusive here too.
    state: $ => seq('state', field('name', $.identifier), ':', choice('accept', repeat($.rule))),

    rule: $ => seq(
      field('read', $.group),
      '->',
      'write', field('write', $.group), ',',
      'move', field('move', $.move_group), ',',
      'goto', field('target', $.identifier),
    ),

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

    // MUST NOT CROSS A NEWLINE. `parse_tm_full` strips a whole-line comment before dispatch and every
    // line kind splits at its FIRST `;`, so a comment ends at the end of its line and nowhere else.
    comment: _ => token(seq(';', /[^\n]*/)),
  },
});
