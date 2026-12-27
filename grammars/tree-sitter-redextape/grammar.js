/**
 * The redextape mini-language, for editor highlighting ONLY.
 *
 * THIS IS NOT AN AUTHORITATIVE GRAMMAR. `crates/redextape-core/src/parser.rs` is the semantic source
 * of truth; this file may never be lowered into Core. Its agreement with the real front end is
 * enforced by `crates/redextape-grammar-check`, which compares every highlight capture against
 * `analysis::classify_source` span for span.
 *
 * See "What the grammar covers" in the README for compact type-annotation captures and the
 * editor grammar's treatment of open `if`s and exit expressions.
 */
function expressionRules(head) {
  // Only these forms carry a head's brace restriction into their operands. Delimited expressions
  // and closure bodies use the regular expression rule again, as `parse_head` and `allowing_struct` do.
  const bound = $ => head ? $._head_range_bound : $._range_bound
  const expr = $ => head ? $._head_expression : $._expression
  const rules = {
    // Binding powers match `infix_op`; each operator is left-associative.
    binary_expression: $ => choice(
      prec.left(1, seq(bound($), '||', bound($))),
      prec.left(2, seq(bound($), '&&', bound($))),
      prec.left(3, seq(bound($), choice('==', '!=', '<', '<=', '>', '>='), bound($))),
      prec.left(4, seq(bound($), choice('+', '-'), bound($))),
      prec.left(5, seq(bound($), choice('*', '/', '%'), bound($))),
    ),
    // A range binds below every infix operator. Nested ranges need grouping.
    range_expression: $ => prec.left(0, seq(
      field('start', bound($)),
      choice('..', '..='),
      field('end', bound($)),
    )),
    // Prefix `!` and `-` bind tighter than infix operators but looser than postfix ones.
    unary_expression: $ => prec(6, seq(choice('!', '-'), field('operand', bound($)))),
    call_expression: $ => prec(10, seq(field('function', bound($)), '(', optional($.arguments), ')')),

    // `.name(` is a method call; a called field must be grouped.
    method_call: $ => prec(11, seq(
      field('receiver', bound($)), '.', field('method', $.identifier), '(', optional($.arguments), ')',
    )),
    // A numeric field is a tuple projection; the same postfix precedence applies to named fields.
    field_expression: $ => prec(10, seq(field('value', bound($)), '.', field('field', choice($.number, $.identifier)))),
    // `e?`, one more postfix. The Rust grammar's name for it.
    try_expression: $ => prec(10, seq(field('value', bound($)), '?')),
    return_expression: $ => prec.right(seq('return', optional(field('value', expr($))))),
  }
  // In a head the `{` after an exit can open the body, as `parse_exit_rest` reads it, or start the exit's value, and only
  // what follows tells which. Where both fit, the value wins: `break -1` is no subtraction. See the README for two blocks.
  // The exit with no value is marked down, not the other up: `return || break 1 { }` read as an `||` holds as many exits
  // with a value as the right reading does.
  if (head) {
    rules.return_expression = $ => choice(
      prec.dynamic(-1, 'return'),
      prec.right(seq('return', field('value', expr($)))),
    )
    // As outside a head, the value can be a struct literal, so `if break x { }` needs parentheses here.
    rules.break_expression = $ => choice(
      prec.dynamic(-1, seq('break', optional(field('label', $.label)))),
      prec.right(seq('break', optional(field('label', $.label)), field('value', $._expression))),
    )
  }
  return head ? Object.fromEntries(Object.entries(rules).map(([name, rule]) => [`_head_${name}`, rule])) : rules
}

// `type` is a keyword only before a name (`lexer.rs` decides it there), but `word` reads it as one wherever
// a `type_alias` can also stand. Each rule a statement can start with, or that a parser state shares with
// one, takes the keyword back as the name it is.
const typeAs = rule => alias('type', rule)
const name = $ => choice($.identifier, typeAs($.identifier))
const typeName = $ => choice(alias($.identifier, $.type_identifier), typeAs($.type_identifier))

module.exports = grammar({
  name: 'redextape',

  // `word` makes the generated parser extract keywords from this token.
  word: $ => $.identifier,

  conflicts: $ => [
    [$._atoms, $._braced_match_body],
    [$._atoms, $._grouped_statement_match],
    [$._head_break_expression],
    [$._head_return_expression],
  ],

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
      $.struct_declaration,
      $.while_statement,
      $.for_statement,
      $.assignment,
      $.expression_statement,
      $.assert_statement,
      $.enum_declaration,
      $.type_alias,
    ),

    // Only a name takes `mut` or a type. The `else` block of a `let … else` follows the value; what the
    // parser refuses before it, and in it, is in the README.
    let_statement: $ => seq(
      'let',
      choice(
        seq(optional('mut'), field('name', name($)), optional(seq(':', field('type', $._type)))),
        field('pattern', $._compound_pattern),
      ),
      '=',
      field('value', $._expression),
      optional(seq('else', field('alternative', $.block))),
      ';',
    ),

    // Two or more patterns, a trailing comma after the second allowed, as `parse_tuple_pattern` reads
    // them. `let` takes one as `match` does; the type checker, not the parser, refuses a refutable one.
    tuple_pattern: $ => seq(
      '(',
      $._pattern,
      repeat1(seq(',', $._pattern)),
      optional(','),
      ')',
    ),

    // A pattern is one atom or alternatives of them, as `parse_pattern` reads it: `|` binds loosest,
    // and `(p)` groups.
    _pattern: $ => choice($._pattern_atom, $.or_pattern),

    or_pattern: $ => seq($._pattern_atom, repeat1(seq('|', $._pattern_atom))),

    // `_` is an identifier here as in the lexer, so it needs no rule of its own.
    _pattern_atom: $ => choice(name($), $._compound_pattern),

    // Every pattern atom but a bare name, which a `let` reads as its `name`.
    _compound_pattern: $ => choice(
      $.number,
      $.negative_number,
      $.boolean,
      $.string,
      $.char,
      $.tuple_pattern,
      $.list_pattern,
      $.parenthesized_pattern,
      $.variant_pattern,
      $.struct_pattern,
      $.range_pattern,
      $.at_pattern,
    ),

    negative_number: $ => seq('-', $.number),

    // `0..=9`, both ends written. `parse_range_rest`, not this grammar, refuses an empty range and a number
    // with a character.
    range_pattern: $ => seq(field('start', $._range_end), choice('..', '..='), field('end', $._range_end)),

    _range_end: $ => choice($.number, $.negative_number, $.char),

    // `name @ p` binds the whole value beside what `p` does, and takes one atom, since `@` binds tighter
    // than `|`. `parse_pattern_name` refuses `_ @ p`.
    at_pattern: $ => seq(field('name', name($)), '@', field('pattern', $._pattern_atom)),

    // `Name { field, field: pattern, .. }`, as `record_pattern_fields` reads it: a trailing comma may
    // follow a field, and `..` comes last. The name takes `struct_expression`'s capture. A name with
    // `@` before the `..` is a list's rest, which this grammar, wider, also takes here.
    struct_pattern: $ => seq(
      field('name', typeName($)),
      '{',
      optional(choice(
        seq($.field_pattern, repeat(seq(',', $.field_pattern)), optional(seq(',', optional($.rest_pattern)))),
        $.rest_pattern,
      )),
      '}',
    ),

    // `name`, which binds the field's value to its own name, or `name: pattern`.
    field_pattern: $ => seq(field('name', name($)), optional(seq(':', field('pattern', $._pattern)))),

    // A parameter's pattern, as `parse_param` reads one: no top-level `|`, which in a closure's list is
    // the `|` that closes it. What stands under an `@` is `parse_param`'s to refuse.
    _param_pattern: $ => choice(
      name($),
      $.tuple_pattern,
      $.parenthesized_pattern,
      $.struct_pattern,
      $.at_pattern,
    ),

    // `Type::Variant`, or `Type::Variant(p, …)` with at least one field and a trailing comma allowed, as
    // `parse_variant_path` reads it. The path is the expression's `scoped_identifier`, so a pattern's type
    // and variant take the same captures as a path's. Whether the field count matches is the type
    // checker's question.
    variant_pattern: $ => seq(
      field('path', $.scoped_identifier),
      optional(seq('(', $._pattern, repeat(seq(',', $._pattern)), optional(','), ')')),
    ),

    parenthesized_pattern: $ => seq('(', $._pattern, ')'),

    // Items, then optionally the rest, which comes last; a trailing comma may follow either, as in
    // `parse_list_pattern`.
    list_pattern: $ => seq('[', optional($._list_pattern_items), ']'),

    // Right-recursive, so each comma decides on the next token alone whether an item or the rest follows.
    _list_pattern_items: $ => choice(
      seq($.rest_pattern, optional(',')),
      seq($._pattern, optional(seq(',', optional($._list_pattern_items)))),
    ),

    // `..`, or `name @ ..` binding the rest of the list.
    rest_pattern: $ => choice('..', seq(field('name', name($)), '@', '..')),

    function_definition: $ => seq(
      'fn',
      field('name', $.identifier),
      optional(field('type_parameters', $.type_parameters)),
      '(',
      optional($.parameters),
      ')',
      optional(seq('->', field('return_type', $._type))),
      field('body', $.block),
    ),

    // `enum Name<T> { A, B(T, Nat) }`, as `parse_enum` reads it: a body may be empty and takes a trailing comma,
    // and a variant with fields lists at least one. An empty `()` is `parse_enum`'s error, not this grammar's.
    // Whether a declaration stands at the top level is the type checker's question.
    enum_declaration: $ => seq(
      'enum',
      field('name', $._type_identifier),
      optional(field('type_parameters', $.type_parameters)),
      '{',
      optional(seq($.variant, repeat(seq(',', $.variant)), optional(','))),
      '}',
    ),

    variant: $ => seq(
      field('name', $.identifier),
      optional(seq('(', $._type, repeat(seq(',', $._type)), optional(','), ')')),
    ),

    // Fields are written `name: T`, the type in full, a trailing comma allowed; `struct U {}` has none.
    // The type checker, not the parser, refuses a declaration that is not at the top level.
    struct_declaration: $ => seq(
      'struct',
      field('name', $._type_identifier),
      optional(field('type_parameters', $.type_parameters)),
      '{',
      optional(seq($.field_declaration, repeat(seq(',', $.field_declaration)), optional(','))),
      '}',
    ),

    field_declaration: $ => seq(field('name', $.identifier), ':', field('type', $._type)),

    // `type Name = T;`, as `parse_type_alias` reads it: no type parameters, and the `;` required. Whether it
    // stands at the top level and names a type of its own is the type checker's question.
    type_alias: $ => seq('type', field('name', $._type_identifier), '=', field('type', $._type), ';'),

    // `'name:` before a loop, as `parse_labels` reads it.
    _loop_label: $ => seq(field('label', $.label), ':'),

    while_statement: $ => seq(
      optional($._loop_label),
      'while',
      field('condition', choice($._head_expression, $.let_condition)),
      field('body', $.block),
    ),

    // `let p = e` as the head of an `if` or a `while`, as `parse_let_head` reads it: one pattern, no
    // guard and no chain. `parse_let_head` refuses a bare `&&` or `||` scrutinee; this grammar takes
    // one, which only widens what it accepts.
    let_condition: $ => seq('let', field('pattern', $._pattern), '=', field('value', $._head_expression)),

    // A range head counts directly and binds one name; other expressions supply a list to walk, each
    // item bound by a pattern with no top-level `|`, as `parse_for` reads it.
    for_statement: $ => seq(
      optional($._loop_label),
      'for',
      field('variable', $._pattern_atom),
      'in',
      field('list', $._head_expression),
      field('body', $.block),
    ),

    // A path target is `root.field…`, field names only: `parse_assign` refuses a tuple part, which this
    // grammar, wider, takes as a `field_expression` like any other.
    assignment: $ => seq(
      field('target', choice(name($), $.field_expression)),
      choice('=', '+=', '-=', '*=', '/=', '%='),
      field('value', $._expression),
      ';',
    ),

    // An `if` or `match` can end a statement with no `;`. Lower precedence leaves it as the
    // block's tail before `}`; the source parser treats an open `if` there as a statement instead.
    expression_statement: $ => choice(
      seq($._expression, ';'),
      prec(-1, choice($.if_expression, $.match_expression, $.loop_expression)),
      // A grouped match can be a statement too, but its value still wins at the end of a block.
      prec.dynamic(-1, alias($._grouped_statement_match, $.parenthesized_expression)),
    ),

    _grouped_statement_match: $ => seq(
      '(',
      choice($.match_expression, alias($._grouped_statement_match, $.parenthesized_expression)),
      ')',
    ),

    // A statement, never an expression: `parse_stmt` takes `assert` at a statement's start and wants the
    // `;`. The message is a string literal; `parse_assert` reads any arguments and refuses the rest by
    // name, so this grammar, stricter, leaves those as errors. A trailing comma is the argument list's.
    assert_statement: $ => seq(
      'assert',
      '(',
      field('condition', $._expression),
      optional(seq(',', field('message', $._fault_message))),
      optional(','),
      ')',
      ';',
    ),

    block: $ => seq('{', repeat($._statement), optional($._expression), '}'),

    // `fn` and closure parameters alike, each a name or a pattern with an optional `: T`, as
    // `parse_param_list` reads both.
    parameters: $ => seq($._parameter, repeat(seq(',', $._parameter)), optional(',')),

    _parameter: $ => seq(field('parameter', $._param_pattern), optional(seq(':', field('type', $._type)))),

    arguments: $ => seq($._expression, repeat(seq(',', $._expression)), optional(',')),

    // Blocks are included; the module doc says why.
    // A closure or return takes the entire range before reducing its first bound as a value.
    _expression: $ => choice($.range_expression, prec.right($._range_bound)),

    _head_expression: $ => choice(alias($._head_range_expression, $.range_expression), prec.right($._head_range_bound)),

    _head_range_bound: $ => choice(
      alias($._head_binary_expression, $.binary_expression),
      alias($._head_unary_expression, $.unary_expression),
      alias($._head_call_expression, $.call_expression),
      alias($._head_method_call, $.method_call),
      alias($._head_field_expression, $.field_expression),
      alias($._head_try_expression, $.try_expression),
      alias($._head_return_expression, $.return_expression),
      alias($._head_break_expression, $.break_expression),
      $._atoms,
    ),

    _range_bound: $ => choice(
      $.binary_expression,
      $.unary_expression,
      $.call_expression,
      $.method_call,
      $.field_expression,
      $.try_expression,
      $.return_expression,
      $.break_expression,
      $.struct_expression,
      $._atoms,
    ),

    _atoms: $ => choice(
      $.if_expression,
      $.match_expression,
      $.closure,
      $.list,
      $.parenthesized_expression,
      $.tuple,
      $.block,
      $.scoped_identifier,
      name($),
      $.number,
      $.boolean,
      $.string,
      $.char,
      $.loop_expression,
      $.continue_expression,
      $.panic_expression,
    ),

    ...expressionRules(false),
    ...expressionRules(true),

    // `else` is optional, and after it comes a block or another `if` (`else if`). An `if` without one
    // is a statement in `parse_if_rest`, which takes nothing after it; this grammar lets one stand as
    // an operand too, which only widens what it accepts.
    if_expression: $ => prec.right(seq(
      'if',
      field('condition', choice($._head_expression, $.let_condition)),
      field('consequence', $.block),
      optional(seq('else', field('alternative', choice($.block, $.if_expression)))),
    )),

    // `loop { … }` is an atom, as `parse_atom` reads it, so it can stand as an operand or a value.
    loop_expression: $ => seq(optional($._loop_label), 'loop', field('body', $.block)),

    // The label comes first, then a value, which runs as far as it can, as a `return`'s does;
    // `parse_exit_rest` reads none before `;`, `}`, `)`, `]`, `,`, `=>` or `else`. In `break 'a: loop { }` the label is
    // the loop's: `parse_exit_rest` asks for parentheses there, and this grammar, wider, takes it.
    break_expression: $ => prec.right(0, seq(
      'break',
      optional(field('label', $.label)),
      optional(field('value', $._expression)),
    )),

    continue_expression: $ => seq('continue', optional(field('label', $.label))),

    // At least one arm. An arm whose body is a block, an `if` or a `match` may leave out its comma,
    // as `parse_match_arms` lets it; any other arm takes one unless it is the last.
    match_expression: $ => seq(
      'match',
      field('value', $._head_expression),
      '{',
      choice(
        seq(repeat($._match_arm_before_another), $.match_arm),
        repeat1($._match_arm_before_another),
      ),
      '}',
    ),

    _match_arm_before_another: $ => choice(
      seq($.match_arm, ','),
      alias($._braced_match_arm, $.match_arm),
    ),

    match_arm: $ => seq(
      field('pattern', $._pattern),
      optional(seq('if', field('guard', $._expression))),
      '=>',
      field('body', $._expression),
    ),

    // Lower than any expression, so a braced body still takes a postfix, as `parse_postfix` gives it one:
    // `{ f } (a, b) => …` reads `{ f } (a, b)` as a call, and the real parser then wants a comma.
    _braced_match_arm: $ => prec(-1, seq(
      field('pattern', $._pattern),
      optional(seq('if', field('guard', $._expression))),
      '=>',
      field('body', choice(
        $.block, $.if_expression, $.match_expression, $.loop_expression,
        alias($._grouped_braced_match_body, $.parenthesized_expression),
      )),
    )),

    _braced_match_body: $ => choice(
      $.block, $.if_expression, $.match_expression, $.loop_expression,
      alias($._grouped_braced_match_body, $.parenthesized_expression),
    ),

    _grouped_braced_match_body: $ => seq('(', $._braced_match_body, ')'),

    // `||` starts a closure with no parameters, as in Rust: the lexer takes `||` as one token, so
    // `parse_atom` accepts it where `|` would open a parameter list. After a closure's parameters, a
    // `||` is the `|` closing them run together with the `|` opening the body's closure, as in
    // `|x||y| x`; `closing_pipe` splits it in the real parser. `classify_source` still reads one `||`
    // token and calls it an operator, so the grammar takes it whole too, and the body's closure node
    // starts at it.
    // Right-associative at a range's precedence, so `|| a..b` returns `a..b`, as a lambda body runs
    // as far as it can.
    closure: $ => prec.right(0, choice(
      seq('|', optional($.parameters), '|', field('body', $._expression)),
      seq('||', field('body', $._expression)),
      seq('|', optional($.parameters), field('body', alias($._closure_from_shared_bar, $.closure))),
    )),

    _closure_from_shared_bar: $ => prec.right(0, seq('||', optional($.parameters), '|', field('body', $._expression))),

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

    // An atom, as `parse_atom` reads it, so a postfix may follow it like any other. Its one argument is a
    // string literal, the fault's text.
    panic_expression: $ => seq('panic', '(', field('message', $._fault_message), optional(','), ')'),

    // Grouping leaves a literal as a literal in the surface AST; computed expressions still do not fit.
    _fault_message: $ => choice($.string, alias($._grouped_fault_message, $.parenthesized_expression)),
    _grouped_fault_message: $ => seq('(', $._fault_message, ')'),

    // Two or more parts, a trailing comma after the second allowed; `(e)` is grouping and `(e,)` is
    // `parse_atom`'s error.
    tuple: $ => seq(
      '(',
      $._expression,
      repeat1(seq(',', $._expression)),
      optional(','),
      ')',
    ),

    // `Type::Variant`, as `parse_path` reads it: exactly two segments, no type arguments. Called, it is a
    // `call_expression` whose function is this node.
    scoped_identifier: $ => seq(field('type', name($)), '::', field('name', $.identifier)),

    // A brace after a name starts a literal outside the restricted head grammar.
    struct_expression: $ => prec(1, seq(
      field('name', typeName($)),
      '{',
      optional(choice(
        seq($.field_initializer, repeat(seq(',', $.field_initializer)), optional(seq(',', optional($.base_expression)))),
        $.base_expression,
      )),
      '}',
    )),

    field_initializer: $ => seq(field('name', $.identifier), optional(seq(':', field('value', $._expression)))),

    base_expression: $ => seq('..', field('value', $._expression)),

    // Types, as `parse_type` reads them. A type parameter list takes at least one name, a trailing
    // comma allowed; `_` there is `parse_type_params`' error, not this grammar's, as a known escape is
    // the lexer's. `<` and `>` are the lexer's `Lt` and `Gt` here too, so they capture as operators.
    type_parameters: $ => seq(
      '<',
      field('parameter', $._type_identifier),
      repeat(seq(',', field('parameter', $._type_identifier))),
      optional(','),
      '>',
    ),

    _type: $ => choice(
      $._type_identifier,
      $.generic_type,
      $.tuple_type,
      $.function_type,
      $.parenthesized_type,
    ),

    // A type's name is an `identifier` to the lexer, `_` included, so it is the same token aliased.
    // Hidden, so the alias is the one node and does not wrap a second `type_identifier`.
    _type_identifier: $ => alias($.identifier, $.type_identifier),

    // One or more arguments: `List<>` is `parse_type`'s error.
    generic_type: $ => seq(
      field('name', $._type_identifier),
      '<',
      $._type,
      repeat(seq(',', $._type)),
      optional(','),
      '>',
    ),

    // Two or more parts, a trailing comma after the second allowed, as for an expression's tuple.
    tuple_type: $ => seq('(', $._type, repeat1(seq(',', $._type)), optional(','), ')'),

    // `(T)` is grouping, the type `T`, as `(e)` is for an expression.
    parenthesized_type: $ => seq('(', $._type, ')'),

    // The result is required: there is no writable unit type. It is a whole type, so a function type
    // that returns one runs to the right, as `parse_type` reads it.
    function_type: $ => seq(
      'fn',
      '(',
      optional(seq($._type, repeat(seq(',', $._type)), optional(','))),
      ')',
      '->',
      field('return_type', $._type),
    ),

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

    // The longer match keeps `'a'` a `char`, as the lexer's look for a closing quote does. Which names cannot be a
    // label (a keyword, `type`, `_`, `static`) is the parser's question.
    label: $ => /'[_A-Za-z][_A-Za-z0-9]*/,

    char: $ => token(seq("'", choice(/[^'\\\r\n]/, /\\u\{[0-9A-Fa-f]*\}/, /\\[^\r\n]/), "'")),
  },
});
