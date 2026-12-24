/**
 * rxML (`.rxml`, OCaml-flavoured), for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/frontend/ml/parser.rs` is the
 * semantic source of truth; this file may never be lowered into Core. Its agreement with the real front
 * end is enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify(Language::Ml, …)` span for span.
 *
 * It covers what the front-end runs and nothing it refuses: no unit, sequencing with `;`,
 * or modules of a program's own. Variant types and their constructors are in: `type`, `of`, `Some x`,
 * `Rect (w, h)` and the patterns that match them. So are tuples, `char` and `string` literals, `^`, `/`,
 * `mod` and `function`, and a library function named through its module, `List.map`. So are record types,
 * `{ x = 1; y }` and `{ p with x = 2 }`, the pattern `{ x; y = p; _ }` and a field read `p.x`, a type
 * abbreviation, `type pair = int * int`, and an annotated expression, `(e : t)`. See "What the grammar
 * covers" in the README.
 */

// Binding powers, loosest first, as `binding_power` orders them. `let`, `fun`, `if` and `match` sit
// below every operator: each reaches as far right as it can, so an operator after one of them belongs
// to its last expression, and any of them can stand as an operator's right operand.
const PREC = {
  loose: 0,
  or: 1,
  and: 2,
  compare: 3,
  concat: 4,
  cons: 5,
  add: 6,
  multiply: 7,
  neg: 8,
  apply: 9,
  construct: 10,
  field: 11,
}

// `UNSUPPORTED` in the ML lexer. The type words remain available as names.
const UNSUPPORTED = [
  'assert', 'begin', 'class', 'constraint', 'do', 'done', 'downto', 'end', 'exception', 'external', 'for',
  'functor', 'include', 'inherit', 'initializer', 'land', 'lazy', 'lor', 'lsl', 'lsr', 'lxor', 'asr',
  'method', 'module', 'mutable', 'new', 'nonrec', 'object', 'open', 'or', 'private', 'raise', 'ref',
  'sig', 'struct', 'to', 'try', 'val', 'virtual', 'while',
]

module.exports = grammar({
  name: 'redextape_ml',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  reserved: {
    global: $ => [
      'let', 'rec', 'and', 'in', 'fun', 'function', 'if', 'then', 'else', 'match', 'with', 'when', 'true', 'false',
      'not', 'type', 'of', 'mod', 'as',
      $.wildcard,
      ...UNSUPPORTED,
    ],
  },

  // EXACTLY the code points `is_ascii_whitespace()` accepts: TAB, LF, FF, CR, SPACE. Vertical tab and
  // no-break space are not whitespace to the lexer. `tests/ml.rs` asks the parser itself, the only
  // authority that can see this: the classifier skips a byte it cannot lex either way.
  extras: $ => [/[\t\n\f\r ]/, $.comment],

  // In `x :: (y) :: z`, only the next `::` says that `(y)` starts another cons; in a parameter or a `let`
  // `(_ as a`, only what follows the name says whether it names the whole or the first of its parts.
  // `((x)`, `((a, b)` and more parentheses around them read the same whether they are the whole of a
  // parameter or a `let`'s pattern or the first of a tuple's parts, which the next token says.
  conflicts: $ => [
    [$._cons_tail, $._pattern_atom],
    [$._cons_tail, $._cons_level_pattern],
    [$._whole_as_pattern, $._pattern_atom],
    [$._parenthesized_name, $._pattern_atom],
    [$._parenthesized_whole, $._pattern_atom],
    [$._parenthesized_whole, $.parenthesized_pattern],
  ],

  rules: {
    // An unsupported word can recover at the start or after `;;`. Without that boundary it could
    // turn a bad application argument into a separate item: line breaks do not end expressions.
    source_file: $ => seq(
      repeat($.unsupported_keyword),
      repeat(choice($.let_definition, $.type_definition, seq(';;', repeat($.unsupported_keyword)))),
    ),

    // `type t = …`, or a group of them joined by `and`, each seeing the others.
    type_definition: $ => seq('type', $.type_binding, repeat(seq('and', $.type_binding))),

    // `['a | ('a, 'b)] name = [|] C [of t * …] | …`, a record, `… name = { x : t; … }`, or an abbreviation,
    // `name = t`, which takes no parameters and whose type is a whole one, so a `*` there makes a tuple.
    type_binding: $ => choice(
      seq(
        optional(field('parameters', $.type_parameters)),
        field('name', $._type_name),
        '=',
        choice(
          $.record_declaration,
          seq(optional('|'), $.constructor_declaration, repeat(seq('|', $.constructor_declaration))),
        ),
      ),
      seq(field('name', $._type_name), '=', field('type', $._type)),
    ),

    // One field or more, separated by `;`, a final `;` allowed. A field's type is a whole type, so a `*`
    // there makes a tuple, as it does in an annotation.
    record_declaration: $ => seq(
      '{',
      $.field_declaration,
      repeat(seq(';', $.field_declaration)),
      optional(';'),
      '}',
    ),

    field_declaration: $ => seq(field('name', $.identifier), ':', field('type', $._type)),

    type_parameters: $ => choice(
      $.type_variable,
      seq('(', $.type_variable, repeat(seq(',', $.type_variable)), ')'),
    ),

    // A constructor and its fields, separated by `*`: a bare `*` here always starts another field, and a
    // tuple field is parenthesized. Only one field may be an unparenthesized arrow, which the front end
    // checks; the grammar reads an arrow of postfix types in each place.
    constructor_declaration: $ => seq(
      field('name', $.constructor),
      optional(seq('of', field('field', $._field_type), repeat(seq('*', field('field', $._field_type))))),
    ),

    _field_type: $ => choice(alias($._field_function_type, $.function_type), $._postfix_type),

    _field_function_type: $ => prec.right(seq(
      field('parameter', $._postfix_type),
      '->',
      field('result', $._field_type),
    )),

    unsupported_keyword: _ => choice(...UNSUPPORTED),

    // `let x = e`, `let f p … = e`, `let (a, b) = e`, `let { x; y } = e` or `let rec f p … = e and g p … = e …`.
    // `and` follows `rec` only, and a recursive binding takes at least one parameter or is a `function`.
    let_definition: $ => choice(
      seq('let', $.binding),
      seq('let', alias($._pattern_binding, $.binding)),
      seq('let', 'rec', alias($._recursive_binding, $.binding), repeat(seq('and', alias($._recursive_binding, $.binding)))),
    ),

    binding: $ => seq(
      field('name', $.identifier),
      optional(field('parameters', $.parameters)),
      optional(seq(':', field('type', $._type))),
      '=',
      field('body', $._expression),
    ),

    // A tuple's names or a record's, never annotated: the front end refuses `let (a, b) : t =`. In
    // parentheses an `as` may name the whole of a tuple, a record, a name or `_`: `let (a, b as p) =`,
    // `let ((a, b) as p) =`, `let (x as y) =`, as a parameter takes one. More parentheses may go around any
    // of them.
    _pattern_binding: $ => seq(
      field('pattern', choice($.tuple_pattern, $.record_pattern, alias($._parenthesized_whole, $.parenthesized_pattern))),
      '=',
      field('body', $._expression),
    ),

    // What a `let` or a parameter takes, in parentheses of its own: a tuple, a record or an `as`.
    _parenthesized_whole: $ => seq(
      '(',
      choice(
        $.tuple_pattern,
        $.record_pattern,
        alias($._parts_as_pattern, $.as_pattern),
        alias($._whole_as_pattern, $.as_pattern),
        alias($._parenthesized_whole, $.parenthesized_pattern),
      ),
      ')',
    ),

    // A name or `_` in parentheses, which a parameter takes and a `let` does not: `let (x) =` is refused.
    _parenthesized_name: $ => seq(
      '(',
      choice($.identifier, $.wildcard, alias($._parenthesized_name, $.parenthesized_pattern)),
      ')',
    ),

    _recursive_binding: $ => choice(
      seq(
        field('name', $.identifier),
        field('parameters', $.parameters),
        optional(seq(':', field('type', $._type))),
        '=',
        field('body', $._expression),
      ),
      seq(field('name', $.identifier), '=', field('body', $.function_expression)),
    ),

    parameters: $ => repeat1($.parameter),

    // `x`, `_`, `(a, b)`, `{ x; y }`, or one of those in parentheses, annotated or not: `(x)`, `(x : t)`,
    // `((a, b) : t)`, `({ x; y } : t)`, and in parentheses named whole by `as`: `(x as y)`,
    // `((a, b) as p)`, `(a, b as p)`. More parentheses may go around each, inside an annotation: `((x))`,
    // `((x) : t)`. Any other pattern is no parameter.
    parameter: $ => choice(
      field('name', $.identifier),
      $.wildcard,
      $.tuple_pattern,
      $.record_pattern,
      seq(
        '(',
        choice(
          field('name', $.identifier),
          $.wildcard,
          $.tuple_pattern,
          $.record_pattern,
          alias($._whole_as_pattern, $.as_pattern),
          alias($._parts_as_pattern, $.as_pattern),
          alias($._parenthesized_whole, $.parenthesized_pattern),
          alias($._parenthesized_name, $.parenthesized_pattern),
        ),
        optional(seq(':', field('type', $._type))),
        ')',
      ),
    ),

    // `p as x` around what a parameter or a `let` takes without one: a name, `_`, a tuple or a record, in
    // parentheses or not.
    _whole_as_pattern: $ => prec.left(seq(
      field('pattern', choice(
        $.identifier,
        $.wildcard,
        $.tuple_pattern,
        $.record_pattern,
        alias($._whole_as_pattern, $.as_pattern),
        alias($._parenthesized_whole, $.parenthesized_pattern),
        alias($._parenthesized_name, $.parenthesized_pattern),
      )),
      'as',
      field('name', $.identifier),
    )),

    // Types: `nat`, `bool`, `char`, `string`, `_`, a declared type and a type variable, grouping, postfix
    // `list` and declared types, `(t, u) name`, `*` between a tuple's parts, and `->` to the right. A
    // suffix binds tighter than `*`, and `*` tighter than `->`.
    _type: $ => choice($.function_type, $.tuple_type, $._postfix_type),

    function_type: $ => prec.right(seq(
      field('parameter', choice($.tuple_type, $._postfix_type)),
      '->',
      field('result', $._type),
    )),

    tuple_type: $ => seq(field('part', $._postfix_type), repeat1(seq('*', field('part', $._postfix_type)))),

    _postfix_type: $ => choice(
      $.list_type,
      $.constructed_type,
      $.primitive_type,
      $._type_name,
      $.type_variable,
      $.wildcard,
      $.parenthesized_type,
    ),

    list_type: $ => seq(field('item', $._postfix_type), 'list'),

    // A declared type applied to its arguments: `nat option`, `(nat, bool) either`.
    constructed_type: $ => seq(
      choice(field('argument', $._postfix_type), seq('(', field('argument', $._type), repeat1(seq(',', field('argument', $._type))), ')')),
      field('name', $._type_name),
    ),

    _type_name: $ => alias($.identifier, $.type_identifier),

    // `'a`: only a type declaration's fields name one, which the front end checks.
    type_variable: _ => /'[a-z][A-Za-z0-9_]*/,

    primitive_type: _ => choice('int', 'nat', 'bool', 'char', 'string'),

    parenthesized_type: $ => seq('(', $._type, ')'),

    // Both operands of an operator are whole expressions, so precedence alone settles each conflict. A
    // `let`, `fun`, `if` or `match` never ends up on an operator's left: the operator is taken into its
    // last expression first, as `operand` reads it.
    _expression: $ => choice(
      $.let_expression,
      $.fun_expression,
      $.function_expression,
      $.if_expression,
      $.match_expression,
      $.binary_expression,
      $.cons_expression,
      $.unary_expression,
      $.not_expression,
      $.application_expression,
      $.constructor_expression,
      $._atom,
    ),

    let_expression: $ => prec.right(PREC.loose, seq($.let_definition, 'in', field('body', $._expression))),

    fun_expression: $ => prec.right(PREC.loose, seq('fun', field('parameters', $.parameters), '->', field('body', $._expression))),

    // `function` is a `fun` of one parameter that matches it at once, arms as a `match` writes them.
    function_expression: $ => prec.right(PREC.loose, seq('function', optional('|'), $.match_arm, repeat(seq('|', $.match_arm)))),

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
        field('operator', choice('=', '<>', '<', '>', '<=', '>=', '|>')),
        field('right', $._expression),
      )),
      prec.right(PREC.concat, seq(
        field('left', $._expression),
        field('operator', choice('^', '@@')),
        field('right', $._expression),
      )),
      prec.left(PREC.add, seq(field('left', $._expression), field('operator', choice('+', '-')), field('right', $._expression))),
      prec.left(PREC.multiply, seq(
        field('left', $._expression),
        field('operator', choice('*', '/', 'mod')),
        field('right', $._expression),
      )),
    ),

    cons_expression: $ => prec.right(PREC.cons, seq(field('head', $._expression), '::', field('tail', $._expression))),

    // A function and its arguments, all atoms, read left to right. A constructor is never the function:
    // `Some x` is a constructor applied to its payload, and an argument constructor takes none.
    application_expression: $ => prec.left(PREC.apply, seq(
      field('function', choice(
        $.identifier,
        $.library_name,
        $.number,
        $.boolean,
        $.string,
        $.character,
        $.parenthesized_expression,
        $.annotated_expression,
        $.tuple,
        $.list,
        $.record_expression,
        $.field_expression,
      )),
      repeat1(field('argument', $._atom)),
    )),

    // `Some x`, `Rect (w, h)`: one payload, an atom or a parenthesized list of the fields. A list of
    // fields is spelled as a tuple is, and wins: which one it is, the declaration alone decides.
    constructor_expression: $ => prec(PREC.construct, seq(
      field('constructor', $.constructor),
      field('payload', choice($._atom, $.constructor_arguments)),
    )),

    constructor_arguments: $ => prec(1, seq('(', $._tuple_items, ')')),

    // Unary `-` binds tighter than `*`/`/`/`mod` and looser than application, and is not an atom so
    // `f -3` stays binary subtraction while `-f x` is `-(f x)`.
    unary_expression: $ => prec(PREC.neg, seq('-', field('operand', $._expression))),

    // `not` takes ONE atom: `not (f x)`, never `not f x`, and nothing follows it.
    not_expression: $ => seq('not', field('operand', $._atom)),

    _atom: $ => choice(
      $.identifier,
      $.library_name,
      $.constructor,
      $.number,
      $.boolean,
      $.string,
      $.character,
      $.parenthesized_expression,
      $.annotated_expression,
      $.tuple,
      $.list,
      $.record_expression,
      $.field_expression,
    ),

    // `p.x`, `o.inner.a`, `(f x).y`: a field read binds tighter than application, to the left. A
    // constructor before `.` names a library module instead, and a number before it is a refused float.
    field_expression: $ => prec.left(PREC.field, seq(
      field('record', choice(
        $.identifier,
        $.library_name,
        $.boolean,
        $.string,
        $.character,
        $.parenthesized_expression,
        $.annotated_expression,
        $.tuple,
        $.list,
        $.record_expression,
        $.field_expression,
      )),
      '.',
      field('field', $.identifier),
    )),

    // `{ x = 1; y }` builds a record, and `{ p with x = 2 }` copies `p` with the written fields replaced.
    // A name followed by `=`, `;` or `}` starts a field, as `parser::record` decides, so `{ x = 1 }` is
    // never a comparison.
    record_expression: $ => seq(
      '{',
      optional(seq(field('base', $._expression), 'with')),
      $.field_initializer,
      repeat(seq(';', $.field_initializer)),
      optional(';'),
      '}',
    ),

    // `x = e`, or `x` alone for `x = x`.
    field_initializer: $ => prec(PREC.field + 1, seq(field('name', $.identifier), optional(seq('=', field('value', $._expression))))),

    // `List.map`: a library module and one of its functions, a value as a name is.
    library_name: $ => seq(field('module', $.constructor), '.', field('member', $.identifier)),

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    // `(e : t)`, always in parentheses. It is looser than a `,`, so `(a, b : t)` annotates the tuple.
    annotated_expression: $ => seq(
      '(',
      field('value', choice($._expression, alias($._tuple_items, $.tuple))),
      ':',
      field('type', $._type),
      ')',
    ),

    // Two parts or more, always in parentheses: a bare `,` makes no tuple.
    tuple: $ => seq('(', $._tuple_items, ')'),

    _tuple_items: $ => seq($._expression, repeat1(seq(',', $._expression))),

    // `[]`, or items separated by `;`, a final `;` allowed after the last one.
    list: $ => seq('[', optional(seq($._expression, repeat(seq(';', $._expression)), optional(';'))), ']'),

    // `p as x`, loosest, naming the whole of what is written before it; then alternatives with `|`; each
    // one a `::` chain, to the right, of atoms. `as` takes only a name, and `x as a as b` names it twice.
    // What an `as` names goes on as the first of later alternatives: `1 as n | n`.
    _pattern: $ => choice($.as_pattern, $.or_pattern, alias($._as_or_pattern, $.or_pattern), $._cons_level_pattern),

    as_pattern: $ => prec.left(seq(field('pattern', $._pattern), 'as', field('name', $.identifier))),

    or_pattern: $ => seq($._cons_level_pattern, repeat1(seq('|', $._cons_level_pattern))),

    _as_or_pattern: $ => seq($.as_pattern, repeat1(seq('|', $._cons_level_pattern))),

    _cons_level_pattern: $ => choice($.cons_pattern, $.constructor_pattern, $._pattern_atom),

    cons_pattern: $ => seq(field('head', choice($._pattern_atom, $.constructor_pattern)), '::', field('tail', $._cons_tail)),

    // `Some p`, `Rect (p, q)` or `Rect _`. As an atom, a constructor takes no payload.
    constructor_pattern: $ => seq(
      field('constructor', $.constructor),
      field('payload', choice($._pattern_atom, $.constructor_pattern_arguments)),
    ),

    constructor_pattern_arguments: $ => prec(1, seq('(', $._tuple_parts, ')')),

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
      $.constructor,
      $.wildcard,
      $.number,
      $.negative_number,
      $.boolean,
      $.string,
      $.character,
      $.parenthesized_pattern,
      $.tuple_pattern,
      $.list_pattern,
      $.record_pattern,
    ),

    negative_number: $ => seq('-', $.number),

    parenthesized_pattern: $ => seq(
      '(',
      choice($._pattern, alias($._parts_as_pattern, $.as_pattern), alias($._parts_or_pattern, $.or_pattern)),
      ')',
    ),

    tuple_pattern: $ => seq('(', $._tuple_parts, ')'),

    // In parentheses `,` joins parts: looser than `|` and tighter than `as`, so `(p, q as x)` names the
    // pair, while what an `as` names goes on as the first part, `(p as x, q)`. Only the first part can
    // hold an `as` unparenthesized, as the front end reads them.
    _tuple_parts: $ => prec.left(seq(
      choice($._pattern, alias($._parts_as_pattern, $.as_pattern), alias($._parts_or_pattern, $.or_pattern)),
      repeat1(seq(',', choice($.or_pattern, $._cons_level_pattern))),
    )),

    // `p, q as x`: an `as` that names parts joined in parentheses, or such an `as` named again.
    _parts_as_pattern: $ => prec.left(seq(
      field('pattern', choice(
        alias($._tuple_parts, $.tuple_pattern),
        alias($._parts_as_pattern, $.as_pattern),
        alias($._parts_or_pattern, $.or_pattern),
      )),
      'as',
      field('name', $.identifier),
    )),

    _parts_or_pattern: $ => seq(alias($._parts_as_pattern, $.as_pattern), repeat1(seq('|', $._cons_level_pattern))),

    list_pattern: $ => seq('[', optional(seq($._pattern, repeat(seq(';', $._pattern)), optional(';'))), ']'),

    // `{ x; y = p }`: one field or more, separated by `;`, a final `;` allowed, then `_` for the rest, with
    // or without a `;` of its own.
    record_pattern: $ => seq(
      '{',
      $.field_pattern,
      repeat(seq(';', $.field_pattern)),
      optional(seq(';', optional(seq($.wildcard, optional(';'))))),
      '}',
    ),

    // `x = p`, or `x` alone, which binds the name `x`.
    field_pattern: $ => seq(field('name', $.identifier), optional(seq('=', field('pattern', $._pattern)))),

    // `_` is its own token, never a name: it is a pattern or a type left to inference.
    wildcard: _ => '_',

    // Extract `_` from a whole word, like the type words, so `_list` cannot split in a type.
    identifier: _ => /[a-z_][A-Za-z0-9_]*/,

    // A capitalized word is a constructor, or a library module before `.`: the lexer reads both as one.
    constructor: _ => /[A-Z][A-Za-z0-9_]*/,

    number: _ => /[0-9]+/,

    boolean: _ => choice('true', 'false'),

    // Each literal is one token, as `escape::scan_in` reads it whole. An escape is a backslash and any
    // one character but a line break, so in a string `\u{e9}` reads as `\u` and plain characters; a
    // character holds one escape, so it spells `\u{…}` out. The lexer, not this grammar, judges whether
    // an escape is known. A quote opens a character only where one character and a quote, or an escape,
    // follow it; otherwise it starts a type variable.
    string: _ => token(seq('"', repeat(choice(/[^"\\\r\n]/, /\\[^\r\n]/)), '"')),

    character: _ => token(seq("'", choice(/[^'\\\r\n]/, /\\u\{[0-9A-Fa-f]*\}/, /\\[^\r\n]/), "'")),

    // `(*` to the first `*)`. The lexer refuses nested `(*`, which this token cannot see.
    // Spell NUL runs separately so the generated lexer distinguishes a NUL byte from EOF.
    comment: _ => token(seq('(*', /([^*\x00]+|\x00+)*\*+(([^)*\x00]|\x00+)([^*\x00]+|\x00+)*\*+)*/, ')')),
  },
})
