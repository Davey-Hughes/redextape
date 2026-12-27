; Highlight captures for the redextape mini-language.
;
; THE BROAD `(identifier) @variable` PATTERN AND THE NARROW ONES BELOW IT DELIBERATELY OVERLAP. An
; editor resolves that by override order; `crates/redextape-grammar-check` reads raw query matches
; instead, and resolves it by requiring the overlapping captures to project to the same TokenClass —
; which they do, since every identifier role is `Ident`. Adding a pattern that overlaps an existing
; one with a DIFFERENT class is what that check exists to catch.

; Keywords. `true`/`false` are NOT here: `class_of` in `analysis.rs` maps them to `TokenClass::Bool`.
["fn" "let" "mut" "if" "else" "while" "for" "in" "return" "match" "panic" "assert" "enum" "struct" "loop" "break" "continue" "type"] @keyword

; A loop's label where it is written and where a `break` or `continue` names it, quote included, as the
; lexer's one `Label` token.
(label) @label

(boolean) @boolean

(number) @number

; Both literals project to `Str`, one capture per literal, as `class_of` gives each one span.
(string) @string

(char) @character

(comment) @comment

; `||` is `Operator` in `class_of` wherever it stands, also where it opens a closure with no
; parameters, so it is captured here and never with `|` below.
["==" "!=" "<" "<=" ">" ">=" "+" "-" "*" "=" "&&" "||" "!" ".." "..=" "/" "%" "+=" "-=" "*=" "/=" "%=" "?"] @operator

["(" ")" "{" "}" "[" "]"] @punctuation.bracket

; `.` and `|` are `Punct` in `class_of`, NOT `Operator` — `TokenKind::Dot` and `TokenKind::Pipe` fall
; in the punctuation arm. Capturing either as `@operator` is the single most likely way to fail
; the differential. Type and pattern delimiters are `Punct` there too.
["," ";" "." "|" ":" "->" "=>" "@" "::"] @punctuation.delimiter

; Every identifier, whatever its role. Required: without it, an identifier in a position no narrow
; pattern below names would go uncaptured and the differential would fail on a length mismatch.
(identifier) @variable

; Roles, refining the above for an editor's benefit. All project to `Ident`, so the differential
; cannot tell them apart — design §6.1 states that gap and prices the alternatives.
(call_expression function: (identifier) @function.call)
(method_call method: (identifier) @function.call)
(function_definition name: (identifier) @function)
(parameters parameter: (identifier) @variable.parameter)

; A type's name, a declared type parameter's included. It projects to `Ident` like every identifier
; role; the capture is for an editor, which colours a type apart from a value.
(type_identifier) @type

; A path's type and an enum's variants, coloured as a type and as constructors, as the header grammars
; colour a declaration's variants. Both project to `Ident`.
(scoped_identifier type: (identifier) @type)
(scoped_identifier name: (identifier) @constructor)
(variant name: (identifier) @constructor)
