/**
 * rxC (`.rxc`), for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/frontend/c/parser.rs` is the
 * semantic source of truth; this file may never be lowered into Core. Its agreement with the real front
 * end is enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify(Language::C, …)` span for span.
 *
 * It covers what the front-end runs and nothing it refuses: no `void`, pointers, arrays, `->`,
 * nested designators, the comma operator, an increment inside an expression, or an escape C reads but
 * the front-end refuses. See "What the grammar covers" in the README.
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
  'void', 'auto', 'const', 'double', 'extern', 'float', 'goto', 'inline', 'long', 'register',
  'restrict', 'short', 'signed', 'sizeof', 'static', 'union', 'unsigned', 'volatile',
]

// `{` at a statement's start opens a block, so an expression statement cannot START with a list
// literal (`parse_stmt` reads `{` as a block before it reads an expression). `lead` builds the variant
// whose leftmost operand excludes one. An operand is never a `?:`, which sits below `||`, so a binary
// operand is `_binary_operand` and not a whole expression.
function binaryRules(lead) {
  const left = $ => lead ? $._lead_expression : $._binary_operand
  return {
    [lead ? '_lead_binary_expression' : 'binary_expression']: $ => choice(
      ...LEVELS.map((ops, i) => prec.left(i + 1, seq(
        field('left', left($)),
        field('operator', ops.length === 1 ? ops[0] : choice(...ops)),
        field('right', $._binary_operand),
      ))),
    ),
  }
}

// `c ? a : b`, grouping to the right: the condition is a binary operand, each value a whole expression.
function conditionalRule(condition) {
  return $ => prec.right(seq(
    field('condition', condition($)),
    '?',
    field('consequence', $._expression),
    ':',
    field('alternative', $._expression),
  ))
}

module.exports = grammar({
  name: 'redextape_c',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  reserved: {
    global: _ => [
      'if', 'else', 'while', 'for', 'return', 'break', 'continue', 'switch', 'case', 'default', 'struct', 'enum',
      'true', 'false', 'int', 'nat', 'bool', 'list', 'char', 'do', 'typedef',
      ...UNSUPPORTED,
    ],
  },

  // A name followed by `.` starts a member read in an expression and a member path in a stored-into
  // target alike, and only the token after the path tells them apart, as `simple_inner` looks ahead.
  // `(name)` before `{` is a compound literal's type, and before anything else a parenthesized name:
  // only the token after the `)` tells them apart.
  conflicts: $ => [[$._primary, $._member_target], [$._primary, $._type_name]],

  // EXACTLY the code points `is_ascii_whitespace()` accepts: TAB, LF, FF, CR, SPACE. Vertical tab and
  // no-break space are not whitespace to the lexer. `tests/c.rs` asks the parser itself, the only
  // authority that can see this: the classifier skips a byte it cannot lex either way.
  extras: $ => [/[\t\n\f\r ]/, $.comment],

  rules: {
    source_file: $ => repeat(choice(
      $.function_definition,
      $.enum_declaration,
      $.struct_declaration,
      $.type_definition,
      $.unsupported_keyword,
    )),

    // Keep unsupported words reserved inside functions and recover at the next top-level item.
    unsupported_keyword: _ => choice(...UNSUPPORTED),

    // `enum tag { A, B = -1, C = '+' };`, the tag optional and a trailing comma allowed, as `enum_decl` reads it.
    // A value is a decimal integer or a character, never a general expression.
    enum_declaration: $ => seq(
      'enum',
      optional(field('name', $.identifier)),
      '{',
      commaSeparated($.enumerator),
      optional(','),
      '}',
      ';',
    ),

    enumerator: $ => seq(
      field('name', $.identifier),
      optional(seq('=', field('value', choice($.number, $.negative_number, $.char)))),
    ),

    negative_number: $ => seq('-', $.number),

    // `struct tag { T member; … };`: a tag, and its members.
    struct_declaration: $ => seq('struct', field('name', $.identifier), '{', repeat1($.member_declaration), '}', ';'),

    // `T a;` or `T a, b;`: one type and every member that has it, as `member` reads them.
    member_declaration: $ => seq(field('type', $._type), commaSeparated(field('name', $.identifier)), ';'),

    // `typedef T name;`, `typedef struct tag { … } name;` or `typedef enum tag { … } name;`, the tag
    // optional, at the top level only: one name, as `typedef_decl` reads it.
    type_definition: $ => seq(
      'typedef',
      field('type', choice($._type, $.struct_specifier, $.enum_specifier)),
      field('name', $._type_name),
      ';',
    ),

    // A `struct` or `enum` a typedef declares where it names it, its tag optional.
    struct_specifier: $ => seq('struct', optional(field('name', $.identifier)), '{', repeat1($.member_declaration), '}'),

    enum_specifier: $ => seq(
      'enum',
      optional(field('name', $.identifier)),
      '{',
      commaSeparated($.enumerator),
      optional(','),
      '}',
    ),

    // A typedef's name, where it is declared and wherever it stands for its type.
    _type_name: $ => alias($.identifier, $.type_identifier),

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

    // `int`, `nat`, `char`, `bool`, `list<T>`, `struct tag`, `enum tag` and a typedef's name. `>>` lexes as two
    // `>`, so `list<list<nat>>` closes twice: this grammar has no `>>` token at all.
    _type: $ => choice($.primitive_type, $.list_type, $.struct_type, $.enum_type, $._type_name),

    struct_type: $ => seq('struct', field('name', $.identifier)),

    enum_type: $ => seq('enum', field('name', $.identifier)),

    primitive_type: _ => choice('int', 'nat', 'char', 'bool'),

    list_type: $ => seq('list', '<', field('item', $._type), '>'),

    block: $ => seq('{', repeat($._statement), '}'),

    _statement: $ => choice(
      $.block,
      $.empty_statement,
      $.if_statement,
      $.while_statement,
      $.do_statement,
      $.for_statement,
      $.switch_statement,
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

    // `do body while (test);`: the body runs before the first test.
    do_statement: $ => seq(
      'do',
      field('body', $._statement),
      'while',
      '(',
      field('condition', $._expression),
      ')',
      ';',
    ),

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

    // `switch (e) { case 1: case A: … default: … }`. A section is its stacked `case` labels, or `default`
    // alone, and the statements after them; a statement before the first label is refused, as
    // `switch_stmt` refuses it.
    switch_statement: $ => seq(
      'switch',
      '(',
      field('value', $._expression),
      ')',
      '{',
      repeat($.switch_section),
      '}',
    ),

    switch_section: $ => prec.right(seq(
      choice(repeat1($.case_label), $.default_label),
      repeat($._statement),
    )),

    // A label is a decimal integer, a character or an enumerator, never a general expression.
    case_label: $ => seq('case', field('value', choice($.number, $.negative_number, $.char, $.identifier)), ':'),

    default_label: _ => seq('default', ':'),

    return_statement: $ => seq('return', optional(field('value', $._expression)), ';'),

    break_statement: _ => seq('break', ';'),

    continue_statement: _ => seq('continue', ';'),

    // `T a = e` or `T a = e, b = e`: every name initialized, each in turn, as `decl` reads them. A value
    // may be a designated initializer, which the front end takes where the written type holds a struct.
    declaration: $ => seq(
      field('type', $._type),
      commaSeparated(seq(field('name', $.identifier), '=', field('value', $._initial))),
    ),

    // What a `for` clause other than the condition reads: `simple` without its `;`. Unlike a statement,
    // a clause may start with a list: `{` opens a block only at a statement's start.
    _simple: $ => choice($.assignment, $.update, $._expression),

    assignment: $ => seq(
      field('target', $._target),
      field('operator', choice('=', '+=', '-=', '*=', '/=', '%=')),
      field('value', $._expression),
    ),

    // `x++`, `++x`, `x--` or `--x`, a statement and never an operand.
    update: $ => choice(
      seq(field('operator', choice('++', '--')), field('target', $._target)),
      seq(field('target', $._target), field('operator', choice('++', '--'))),
    ),

    // What a store names: a name, or a member path rooted in one, `p.inner.x`. `f().x = 2` is refused.
    _target: $ => choice($.identifier, alias($._member_target, $.member_expression)),

    _member_target: $ => seq(
      field('object', choice($.identifier, alias($._member_target, $.member_expression))),
      '.',
      field('field', $.identifier),
    ),

    expression_statement: $ => seq(
      choice($._lead_expression, alias($._lead_conditional_expression, $.conditional_expression)),
      ';',
    ),

    _expression: $ => choice($.conditional_expression, $._binary_operand),

    // What a binary operator takes on either side: anything but a `?:`.
    _binary_operand: $ => choice($.binary_expression, $.list, $._operand),

    // A binary operand that does not start with `{`.
    _lead_expression: $ => choice(alias($._lead_binary_expression, $.binary_expression), $._operand),

    ...binaryRules(false),
    ...binaryRules(true),

    conditional_expression: conditionalRule($ => $._binary_operand),

    _lead_conditional_expression: conditionalRule($ => $._lead_expression),

    // What a binary operand can start with besides a list: prefix `!`, `-`, `(int)` and `(nat)` stack,
    // and bind tighter than every infix operator; a member read binds tighter still.
    _operand: $ => choice(
      $.not_expression,
      $.neg_expression,
      $.cast_expression,
      $.member_expression,
      $._primary,
      $.number,
      $.char,
      $._strings,
      $.boolean,
    ),

    // Adjacent string literals, which join into one list. Each is its own token, as the lexer reads it.
    _strings: $ => repeat1($.string),

    // What a member may be read from: `postfix` takes one after any primary, but a number or a boolean
    // has no member to read, so the grammar leaves those out.
    _primary: $ => choice($.call_expression, $.parenthesized_expression, $.compound_literal, $.identifier),

    member_expression: $ => prec(8, seq(
      field('object', choice($._primary, $.member_expression)),
      '.',
      field('field', $.identifier),
    )),

    not_expression: $ => prec(7, seq('!', field('operand', choice($._operand, $.list)))),

    neg_expression: $ => prec(7, seq('-', field('operand', choice($._operand, $.list)))),

    // Only `(int)e` and `(nat)e` are casts; a following `{` stays refused as in `prefix`.
    cast_expression: $ => prec(7, seq('(', field('type', choice('int', 'nat')), ')', field('operand', $._operand))),

    // `(struct tag){.x = e, …}` or `(name){…}` through a typedef: a struct's value wherever an expression
    // stands.
    compound_literal: $ => seq(
      '(',
      field('type', choice($.struct_type, $._type_name)),
      ')',
      field('value', $.initializer_list),
    ),

    // `{.x = e, .y = e}`, each member named once, a trailing comma allowed.
    initializer_list: $ => seq('{', commaSeparated($.designator), optional(','), '}'),

    designator: $ => seq('.', field('field', $.identifier), '=', field('value', $._initial)),

    // A value where a written type may supply a struct: an expression, or a designated initializer.
    _initial: $ => choice($._expression, $.initializer_list),

    // Only a named function is called, and a call's result is not called again.
    call_expression: $ => seq(field('function', $.identifier), '(', optional($.arguments), ')'),

    arguments: $ => commaSeparated($._expression),

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    // `{}` or `{a, b}`: a list literal. Its items may be designated initializers, with a trailing comma,
    // as a list of structs reads them; see "What the grammar covers" in the README.
    list: $ => seq('{', optional(seq(commaSeparated($._initial), optional(','))), '}'),

    identifier: _ => /[A-Za-z_][A-Za-z0-9_]*/,

    // Decimal digits, no leading `0` but `0` itself: C reads `010` as octal, which the lexer refuses.
    number: _ => /0|[1-9][0-9]*/,

    boolean: _ => choice('true', 'false'),

    // A string or character literal: printable ASCII and tab, and C's simple escapes. Past ASCII, `\0`,
    // octal, hex and unicode escapes are refused by the front-end, so they are left out here too.
    string: _ => token(seq('"', repeat(choice(/[\t !#-\[\]-~]/, /\\[ntrabfv\\'"?]/)), '"')),

    char: _ => token(seq("'", choice(/[\t -&(-\[\]-~]/, /\\[ntrabfv\\'"?]/), "'")),

    // `//` to the line's end, or `/* … */` closed by the first `*/`: comments do not nest.
    // Spell NUL runs separately so the generated lexer distinguishes a NUL byte from EOF.
    comment: _ => token(choice(
      seq('//', /([^\n\x00]+|\x00+)*/),
      seq('/*', /([^*\x00]+|\x00+)*\*+(([^/*\x00]|\x00+)([^*\x00]+|\x00+)*\*+)*/, '/'),
    )),
  },
})
