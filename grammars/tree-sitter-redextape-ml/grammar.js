/**
 * The redextape ML-like language (`.rxml`, OCaml-flavoured), for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/frontend/ml/parser.rs` is the
 * semantic source of truth; this file may never be lowered into Core. Its agreement with the real front
 * end is enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify(Language::Ml, …)` span for span.
 *
 * It covers what the front-end runs and nothing it refuses: no tuples, unit, strings, sequencing with
 * `;`, unary minus, constructors or modules. See "What the grammar covers" in the README.
 */

// Binding powers, loosest first, as `binding_power` orders them. `let`, `fun`, `if` and `match` sit
// below every operator: each reaches as far right as it can, so an operator after one of them belongs
// to its last expression, and any of them can stand as an operator's right operand.
const PREC = {
  loose: 0,
  or: 1,
  and: 2,
  compare: 3,
  cons: 4,
  add: 5,
  multiply: 6,
  apply: 7,
}

// `UNSUPPORTED` in the ML lexer. The type words remain available as names.
const UNSUPPORTED = [
  'as', 'assert', 'begin', 'class', 'constraint', 'do', 'done', 'downto', 'end', 'exception', 'external', 'for',
  'function', 'functor', 'include', 'inherit', 'initializer', 'land', 'lazy', 'lor', 'lsl', 'lsr', 'lxor', 'asr',
  'method', 'mod', 'module', 'mutable', 'new', 'nonrec', 'object', 'of', 'open', 'or', 'private', 'raise', 'ref',
  'sig', 'struct', 'to', 'try', 'type', 'val', 'virtual', 'while',
]

module.exports = grammar({
  name: 'redextape_ml',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  reserved: {
    global: $ => [
      'let', 'rec', 'and', 'in', 'fun', 'if', 'then', 'else', 'match', 'with', 'when', 'true', 'false', 'not',
      $.wildcard,
      ...UNSUPPORTED,
    ],
  },

  // EXACTLY the code points `is_ascii_whitespace()` accepts: TAB, LF, FF, CR, SPACE. Vertical tab and
  // no-break space are not whitespace to the lexer. `tests/ml.rs` asks the parser itself, the only
  // authority that can see this: the classifier skips a byte it cannot lex either way.
  extras: $ => [/[\t\n\f\r ]/, $.comment],

  // In `x :: (y) :: z`, only the next `::` says that `(y)` starts another cons.
  conflicts: $ => [[$._cons_tail, $._pattern_atom], [$._cons_tail, $._cons_level_pattern]],

  rules: {
    // An unsupported word can recover at the start or after `;;`. Without that boundary it could
    // turn a bad application argument into a separate item: line breaks do not end expressions.
    source_file: $ => seq(
      repeat($.unsupported_keyword),
      repeat(choice($.let_definition, seq(';;', repeat($.unsupported_keyword)))),
    ),

    unsupported_keyword: _ => choice(...UNSUPPORTED),

    // `let x = e`, `let f p … = e`, or `let rec f p … = e and g p … = e …`. `and` follows `rec` only, and
    // a recursive binding takes at least one parameter.
    let_definition: $ => choice(
      seq('let', $.binding),
      seq('let', 'rec', alias($._recursive_binding, $.binding), repeat(seq('and', alias($._recursive_binding, $.binding)))),
    ),

    binding: $ => seq(
      field('name', $.identifier),
      optional(field('parameters', $.parameters)),
      optional(seq(':', field('type', $._type))),
      '=',
      field('body', $._expression),
    ),

    _recursive_binding: $ => seq(
      field('name', $.identifier),
      field('parameters', $.parameters),
      optional(seq(':', field('type', $._type))),
      '=',
      field('body', $._expression),
    ),

    parameters: $ => repeat1($.parameter),

    // `x` or `(x : t)`: a parenthesized parameter is always annotated.
    parameter: $ => choice(
      field('name', $.identifier),
      seq('(', field('name', $.identifier), ':', field('type', $._type), ')'),
    ),

    // Types: `nat`, `bool` and `_`, grouping, postfix `list`, and `->` to the right.
    _type: $ => choice($.function_type, $._postfix_type),

    function_type: $ => prec.right(seq(field('parameter', $._postfix_type), '->', field('result', $._type))),

    _postfix_type: $ => choice($.list_type, $.primitive_type, $.wildcard, $.parenthesized_type),

    list_type: $ => seq(field('item', $._postfix_type), 'list'),

    primitive_type: _ => choice('nat', 'bool'),

    parenthesized_type: $ => seq('(', $._type, ')'),

    // Both operands of an operator are whole expressions, so precedence alone settles each conflict. A
    // `let`, `fun`, `if` or `match` never ends up on an operator's left: the operator is taken into its
    // last expression first, as `operand` reads it.
    _expression: $ => choice(
      $.let_expression,
      $.fun_expression,
      $.if_expression,
      $.match_expression,
      $.binary_expression,
      $.cons_expression,
      $.not_expression,
      $.application_expression,
      $._atom,
    ),

    let_expression: $ => prec.right(PREC.loose, seq($.let_definition, 'in', field('body', $._expression))),

    fun_expression: $ => prec.right(PREC.loose, seq('fun', field('parameters', $.parameters), '->', field('body', $._expression))),

    // `else` is required: an `if` without one has no value.
    if_expression: $ => prec.right(PREC.loose, seq(
      'if',
      field('condition', $._expression),
      'then',
      field('consequence', $._expression),
      'else',
      field('alternative', $._expression),
    )),

    // A leading `|` is optional. An arm's body is a whole expression, so a bare inner `match` takes every
    // arm after it; parentheses give them back to the outer one.
    match_expression: $ => prec.right(PREC.loose, seq(
      'match',
      field('value', $._expression),
      'with',
      optional('|'),
      $.match_arm,
      repeat(seq('|', $.match_arm)),
    )),

    match_arm: $ => prec.right(PREC.loose, seq(
      field('pattern', $._pattern),
      optional(seq('when', field('guard', $._expression))),
      '->',
      field('body', $._expression),
    )),

    binary_expression: $ => choice(
      prec.right(PREC.or, seq(field('left', $._expression), field('operator', '||'), field('right', $._expression))),
      prec.right(PREC.and, seq(field('left', $._expression), field('operator', '&&'), field('right', $._expression))),
      prec.left(PREC.compare, seq(
        field('left', $._expression),
        field('operator', choice('=', '<>', '<', '>', '<=', '>=')),
        field('right', $._expression),
      )),
      prec.left(PREC.add, seq(field('left', $._expression), field('operator', choice('+', '-')), field('right', $._expression))),
      prec.left(PREC.multiply, seq(field('left', $._expression), field('operator', '*'), field('right', $._expression))),
    ),

    cons_expression: $ => prec.right(PREC.cons, seq(field('head', $._expression), '::', field('tail', $._expression))),

    // A function and its arguments, all atoms, read left to right.
    application_expression: $ => prec.left(PREC.apply, seq(field('function', $._atom), repeat1(field('argument', $._atom)))),

    // `not` takes ONE atom: `not (f x)`, never `not f x`, and nothing follows it.
    not_expression: $ => seq('not', field('operand', $._atom)),

    _atom: $ => choice($.identifier, $.number, $.boolean, $.parenthesized_expression, $.list),

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    // `[]`, or items separated by `;`, a final `;` allowed after the last one.
    list: $ => seq('[', optional(seq($._expression, repeat(seq(';', $._expression)), optional(';'))), ']'),

    // Alternatives with `|`, loosest; each one a `::` chain, to the right, of atoms.
    _pattern: $ => choice($.or_pattern, $._cons_level_pattern),

    or_pattern: $ => seq($._cons_level_pattern, repeat1(seq('|', $._cons_level_pattern))),

    _cons_level_pattern: $ => choice($.cons_pattern, $._pattern_atom),

    cons_pattern: $ => seq(field('head', $._pattern_atom), '::', field('tail', $._cons_tail)),

    // Parentheses preserve the kind of pattern that `lower::cons_pattern` checks at the tail.
    _cons_tail: $ => choice(
      $.cons_pattern,
      $.identifier,
      $.wildcard,
      $.list_pattern,
      alias($._parenthesized_cons_tail, $.parenthesized_pattern),
    ),

    _parenthesized_cons_tail: $ => seq('(', $._cons_tail, ')'),

    _pattern_atom: $ => choice(
      $.identifier,
      $.wildcard,
      $.number,
      $.boolean,
      $.parenthesized_pattern,
      $.list_pattern,
    ),

    parenthesized_pattern: $ => seq('(', $._pattern, ')'),

    list_pattern: $ => seq('[', optional(seq($._pattern, repeat(seq(';', $._pattern)), optional(';'))), ']'),

    // `_` is its own token, never a name: it is a pattern or a type left to inference.
    wildcard: _ => '_',

    // Extract `_` from a whole word, like the type words, so `_list` cannot split in a type.
    identifier: _ => /[a-z_][A-Za-z0-9_]*/,

    number: _ => /[0-9]+/,

    boolean: _ => choice('true', 'false'),

    // `(*` to the first `*)`. The lexer refuses nested `(*`, which this token cannot see.
    // Spell NUL runs separately so the generated lexer distinguishes a NUL byte from EOF.
    comment: _ => token(seq('(*', /([^*\x00]+|\x00+)*\*+(([^)*\x00]|\x00+)([^*\x00]+|\x00+)*\*+)*/, ')')),
  },
})
