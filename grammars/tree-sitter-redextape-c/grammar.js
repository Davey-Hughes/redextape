/**
 * The redextape C-like language (`.rxc`), for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/frontend/c/parser.rs` is the
 * semantic source of truth; this file may never be lowered into Core. Its agreement with the real front
 * end is enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify(Language::C, …)` span for span.
 *
 * It covers what the front-end runs and nothing it refuses: no `void`, strings, pointers, arrays,
 * members, casts, the comma or conditional operator, or an increment inside an expression. See "What
 * the grammar covers" in the README.
 */

function commaSeparated(rule) {
  return seq(rule, repeat(seq(',', rule)))
}

// Binary levels, loosest first, as `binary_op` numbers them; each operator is left-associative.
const LEVELS = [
  ['||'],
  ['&&'],
  ['==', '!='],
  ['<', '<=', '>', '>='],
  ['+', '-'],
  ['*', '/', '%'],
]

// `Void` and `RESERVED` in the C lexer.
const UNSUPPORTED = [
  'void', 'auto', 'case', 'char', 'const', 'default', 'do', 'double', 'enum', 'extern', 'float', 'goto',
  'inline', 'int', 'long', 'register', 'restrict', 'short', 'signed', 'sizeof', 'static', 'struct',
  'switch', 'typedef', 'union', 'unsigned', 'volatile',
]

// `{` at a statement's start opens a block, so an expression statement cannot START with a list
// literal (`parse_stmt` reads `{` as a block before it reads an expression). `lead` builds the variant
// whose leftmost operand excludes one; every other operand is a whole expression as usual.
function binaryRules(lead) {
  const left = $ => lead ? $._lead_expression : $._expression
  return {
    [lead ? '_lead_binary_expression' : 'binary_expression']: $ => choice(
      ...LEVELS.map((ops, i) => prec.left(i + 1, seq(
        field('left', left($)),
        field('operator', ops.length === 1 ? ops[0] : choice(...ops)),
        field('right', $._expression),
      ))),
    ),
  }
}

module.exports = grammar({
  name: 'redextape_c',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  reserved: {
    global: _ => [
      'if', 'else', 'while', 'for', 'return', 'break', 'continue', 'true', 'false', 'nat', 'bool', 'list',
      ...UNSUPPORTED,
    ],
  },

  // EXACTLY the code points `is_ascii_whitespace()` accepts: TAB, LF, FF, CR, SPACE. Vertical tab and
  // no-break space are not whitespace to the lexer. `tests/c.rs` asks the parser itself, the only
  // authority that can see this: the classifier skips a byte it cannot lex either way.
  extras: $ => [/[\t\n\f\r ]/, $.comment],

  rules: {
    source_file: $ => repeat(choice($.function_definition, $.unsupported_keyword)),

    // Keep unsupported words reserved inside functions and recover at the next top-level item.
    unsupported_keyword: _ => choice(...UNSUPPORTED),

    function_definition: $ => seq(
      field('type', $._type),
      field('name', $.identifier),
      '(',
      optional($.parameters),
      ')',
      field('body', $.block),
    ),

    // No trailing comma: `params` reads a type after every `,`.
    parameters: $ => commaSeparated($.parameter),

    parameter: $ => seq(field('type', $._type), field('name', $.identifier)),

    // `nat`, `bool` and `list<T>`. `>>` lexes as two `>`, so `list<list<nat>>` closes twice: this grammar
    // has no `>>` token at all.
    _type: $ => choice($.primitive_type, $.list_type),

    primitive_type: _ => choice('nat', 'bool'),

    list_type: $ => seq('list', '<', field('item', $._type), '>'),

    block: $ => seq('{', repeat($._statement), '}'),

    _statement: $ => choice(
      $.block,
      $.empty_statement,
      $.if_statement,
      $.while_statement,
      $.for_statement,
      $.return_statement,
      $.break_statement,
      $.continue_statement,
      seq($.declaration, ';'),
      seq($.assignment, ';'),
      seq($.update, ';'),
      $.expression_statement,
    ),

    empty_statement: _ => ';',

    // `else` binds to the nearest `if`, as `if_stmt` takes it: right-associative.
    if_statement: $ => prec.right(seq(
      'if',
      '(',
      field('condition', $._expression),
      ')',
      field('consequence', $._statement),
      optional(seq('else', field('alternative', $._statement))),
    )),

    while_statement: $ => seq('while', '(', field('condition', $._expression), ')', field('body', $._statement)),

    // Every clause is optional; only the first may declare.
    for_statement: $ => seq(
      'for',
      '(',
      optional(field('initializer', choice($.declaration, $._simple))),
      ';',
      optional(field('condition', $._expression)),
      ';',
      optional(field('update', $._simple)),
      ')',
      field('body', $._statement),
    ),

    return_statement: $ => seq('return', optional(field('value', $._expression)), ';'),

    break_statement: _ => seq('break', ';'),

    continue_statement: _ => seq('continue', ';'),

    // `T name = value`: always initialized, one name at a time.
    declaration: $ => seq(field('type', $._type), field('name', $.identifier), '=', field('value', $._expression)),

    // What a `for` clause other than the condition reads: `simple` without its `;`. Unlike a statement,
    // a clause may start with a list: `{` opens a block only at a statement's start.
    _simple: $ => choice($.assignment, $.update, $._expression),

    assignment: $ => seq(
      field('target', $.identifier),
      field('operator', choice('=', '+=', '-=', '*=', '/=', '%=')),
      field('value', $._expression),
    ),

    // `x++`, `++x`, `x--` or `--x`, a statement and never an operand.
    update: $ => choice(
      seq(field('operator', choice('++', '--')), field('target', $.identifier)),
      seq(field('target', $.identifier), field('operator', choice('++', '--'))),
    ),

    expression_statement: $ => seq($._lead_expression, ';'),

    _expression: $ => choice($.binary_expression, $.list, $._operand),

    // An expression that does not start with `{`.
    _lead_expression: $ => choice(alias($._lead_binary_expression, $.binary_expression), $._operand),

    ...binaryRules(false),
    ...binaryRules(true),

    // What a binary operand can start with besides a list: prefix `!` stacks, and binds tighter than
    // every infix operator.
    _operand: $ => choice(
      $.not_expression,
      $.call_expression,
      $.parenthesized_expression,
      $.identifier,
      $.number,
      $.boolean,
    ),

    not_expression: $ => prec(7, seq('!', field('operand', choice($._operand, $.list)))),

    // Only a named function is called, and a call's result is not called again.
    call_expression: $ => seq(field('function', $.identifier), '(', optional($.arguments), ')'),

    arguments: $ => commaSeparated($._expression),

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    // `{}` or `{a, b}`: a list literal, no trailing comma.
    list: $ => seq('{', optional(commaSeparated($._expression)), '}'),

    identifier: _ => /[A-Za-z_][A-Za-z0-9_]*/,

    // Decimal digits, no leading `0` but `0` itself: C reads `010` as octal, which the lexer refuses.
    number: _ => /0|[1-9][0-9]*/,

    boolean: _ => choice('true', 'false'),

    // `//` to the line's end, or `/* … */` closed by the first `*/`: comments do not nest.
    // Spell NUL runs separately so the generated lexer distinguishes a NUL byte from EOF.
    comment: _ => token(choice(
      seq('//', /([^\n\x00]+|\x00+)*/),
      seq('/*', /([^*\x00]+|\x00+)*\*+(([^/*\x00]|\x00+)([^*\x00]+|\x00+)*\*+)*/, '/'),
    )),
  },
})
