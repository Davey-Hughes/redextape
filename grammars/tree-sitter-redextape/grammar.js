/**
 * The redextape mini-language, for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/parser.rs` is the semantic source
 * of truth; this file may never be lowered into Core. Its agreement with the real front end is
 * enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify_source` span for span.
 *
 * NO KNOWN DIVERGENCE FROM THE REAL PARSER. `parse_postfix` runs its call and method postfixes on any
 * atom `parse_atom` produced, blocks included, so `{ f }(1)`, `{ f }.m(1)` and `while { a } { b }`
 * are all legal, and the generated parser resolves callee, receiver and condition position with no
 * declared conflict.
 */
module.exports = grammar({
  name: 'redextape',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  // The class lists EXACTLY the code points `is_ascii_whitespace()` accepts — the WhatWG Infra set:
  // TAB, LF, FF, CR, SPACE. `/\s/` is nearly right and diverges on ONE code point, U+000B VERTICAL
  // TAB: `/\s/` accepts it and the lexer's `is_ascii_whitespace()` rejects it. POSIX counts VT as
  // whitespace and Rust does not, which is the whole disagreement.
  //
  // THE DIFFERENTIAL CANNOT SEE THIS. `classify_source` is total on malformed input: it skips the
  // byte and emits no span for it, so it returns the same spans either way and the span comparison
  // passes. `the_grammar_and_the_lexer_agree_on_every_ascii_whitespace_candidate` in
  // `redextape-grammar-check`'s `tests/captures.rs` asks `parser::parse` instead, which is the only
  // authority that can answer.
  //
  // DO NOT HARMONISE THIS WITH `tree-sitter-redextape-lambda`'s `extras`, which is deliberately wider:
  // λ's `skip_ws` tests `char::is_whitespace()`, the Unicode White_Space property. Two grammars, two
  // authorities, and the classes are only both correct while each answers to its own.
  extras: $ => [/[\t\n\f\r ]/, $.comment],

  rules: {
    // A source file is a block body with no braces: statements, then an optional tail expression
    // carrying no semicolon.
    source_file: $ => seq(repeat($._statement), optional($._expression)),

    _statement: $ => choice(
      $.let_statement,
      $.function_definition,
      $.while_statement,
      $.for_statement,
      $.assignment,
      $.expression_statement,
    ),

    // A tuple pattern takes no `mut`: `parse_let_tuple` refuses `let mut (a, b)`.
    let_statement: $ => seq(
      'let',
      choice(
        seq(optional('mut'), field('name', $.identifier)),
        field('pattern', $.tuple_pattern),
      ),
      '=',
      field('value', $._expression),
      ';',
    ),

    // Two or more names, a trailing comma after the second allowed, as `parse_let_tuple` reads them.
    tuple_pattern: $ => seq(
      '(',
      field('name', $.identifier),
      repeat1(seq(',', field('name', $.identifier))),
      optional(','),
      ')',
    ),

    function_definition: $ => seq(
      'fn',
      field('name', $.identifier),
      '(',
      optional($.parameters),
      ')',
      field('body', $.block),
    ),

    while_statement: $ => seq(
      'while',
      field('condition', $._expression),
      field('body', $.block),
    ),

    // `a..b` is header syntax only, not an expression, as in the core parser's `parse_for`.
    for_statement: $ => seq(
      'for',
      field('variable', $.identifier),
      'in',
      field('start', $._expression),
      '..',
      field('end', $._expression),
      field('body', $.block),
    ),

    assignment: $ => seq(
      field('target', $.identifier),
      '=',
      field('value', $._expression),
      ';',
    ),

    expression_statement: $ => seq($._expression, ';'),

    block: $ => seq('{', repeat($._statement), optional($._expression), '}'),

    parameters: $ => seq(
      field('parameter', $.identifier),
      repeat(seq(',', field('parameter', $.identifier))),
      optional(','),
    ),

    arguments: $ => seq($._expression, repeat(seq(',', $._expression)), optional(',')),

    // Blocks are included; the module doc says why.
    _expression: $ => choice(
      $.binary_expression,
      $.unary_expression,
      $.call_expression,
      $.method_call,
      $.if_expression,
      $.closure,
      $.list,
      $.parenthesized_expression,
      $.tuple,
      $.field_expression,
      $.block,
      $.identifier,
      $.number,
      $.boolean,
      $.string,
      $.char,
    ),

    // Binding powers mirror `parser.rs`'s `infix_op` exactly: `||` 1, `&&` 2, comparisons 3, additive 4,
    // multiplicative (`*`, `/`, `%`) 5, all left-associative (`parse_binary_inner` recurses at `bp + 1`).
    binary_expression: $ => choice(
      prec.left(1, seq($._expression, '||', $._expression)),
      prec.left(2, seq($._expression, '&&', $._expression)),
      prec.left(3, seq($._expression, choice('==', '!=', '<', '<=', '>', '>='), $._expression)),
      prec.left(4, seq($._expression, choice('+', '-'), $._expression)),
      prec.left(5, seq($._expression, choice('*', '/', '%'), $._expression)),
    ),

    // Prefix `!` binds tighter than every infix operator and looser than the postfixes, matching
    // `parse_prefix` running in `parse_binary_inner`'s operand position and calling `parse_postfix`
    // for its operand: `!a == b` is `(!a) == b`, `!f(x)` is `!(f(x))`.
    unary_expression: $ => prec(6, seq('!', field('operand', $._expression))),

    // Postfix binds tighter than any infix operator, matching `parse_postfix` running inside
    // `parse_binary_inner`'s operand position.
    call_expression: $ => prec(10, seq(
      field('function', $._expression),
      '(',
      optional($.arguments),
      ')',
    )),

    method_call: $ => prec(10, seq(
      field('receiver', $._expression),
      '.',
      field('method', $.identifier),
      '(',
      optional($.arguments),
      ')',
    )),

    // `else` is REQUIRED — `parse_if_rest` calls `expect(TokenKind::Else)`, so an `else if` chain
    // still ends in a braced `else`. After `else` comes a block or another `if` (`else if`).
    if_expression: $ => seq(
      'if',
      field('condition', $._expression),
      field('consequence', $.block),
      'else',
      field('alternative', choice($.block, $.if_expression)),
    ),

    // `||` starts a closure with no parameters, as in Rust: the lexer takes `||` as one token, so
    // `parse_atom` accepts it where `|` would open a parameter list. After a closure's parameters, a
    // `||` is the `|` closing them run together with the `|` opening the body's closure, as in
    // `|x||y| x`; `closing_pipe` splits it in the real parser. `classify_source` still reads one `||`
    // token and calls it an operator, so the grammar takes it whole too, and the body's closure node
    // starts at it.
    closure: $ => choice(
      seq('|', optional($.parameters), '|', field('body', $._expression)),
      seq('||', field('body', $._expression)),
      seq('|', optional($.parameters), field('body', alias($._closure_from_shared_bar, $.closure))),
    ),

    _closure_from_shared_bar: $ => seq('||', optional($.parameters), '|', field('body', $._expression)),

    // Deliberately NOT `optional($.arguments)`: `arguments` is a named node (see `call_expression`
    // and `method_call`), and reusing it here would wrap each element in an extra `arguments` node.
    // `ast.rs`'s `Expr::List` holds a flat `Vec<Expr>` with no such wrapper, so this inlines the
    // same comma / trailing-comma pattern `arguments` uses without introducing the wrapper node.
    list: $ => seq(
      '[',
      optional(seq($._expression, repeat(seq(',', $._expression)), optional(','))),
      ']',
    ),

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    // Two or more parts, a trailing comma after the second allowed; `(e)` is grouping and `(e,)` is
    // `parse_atom`'s error.
    tuple: $ => seq(
      '(',
      $._expression,
      repeat1(seq(',', $._expression)),
      optional(','),
      ')',
    ),

    // `recv.k`: a postfix like a call or a method, so at the same precedence. The index is the lexer's
    // `Nat` token, which is why `1.0` is a projection on `1` here as in `parse_postfix`.
    field_expression: $ => prec(10, seq(
      field('value', $._expression),
      '.',
      field('field', $.number),
    )),

    identifier: $ => /[_A-Za-z][_A-Za-z0-9]*/,

    number: $ => /[0-9]+/,

    boolean: $ => choice('true', 'false'),

    comment: $ => token(seq('//', /[^\n]*/)),

    // Each literal is ONE token with no escape child, so its one capture meets the one span
    // `classify_source` gives the whole literal. An escape is a backslash and any one character but a
    // line break, so in a string `\u{e9}` reads as `\u` and plain characters; a character literal holds
    // one escape, so it spells `\u{…}` out. The lexer, not this grammar, judges whether an escape is
    // known. Neither literal holds a raw line break: the lexer reports the literal unterminated there.
    string: $ => token(seq('"', repeat(choice(/[^"\\\r\n]/, /\\[^\r\n]/)), '"')),

    char: $ => token(seq("'", choice(/[^'\\\r\n]/, /\\u\{[0-9A-Fa-f]*\}/, /\\[^\r\n]/), "'")),
  },
});
