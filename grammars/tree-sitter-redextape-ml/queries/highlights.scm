; Highlight captures for rxML.
;
; The broad `(identifier) @variable` pattern and the narrow ones below it deliberately overlap. An
; editor resolves that by override order; `crates/redextape-grammar-check` reads raw query matches and
; requires overlapping captures to project to the same TokenClass, which they do: every identifier
; role is `Ident`.

; Keywords, `not` and `mod` included. `true`/`false` are NOT here: the ML classifier makes them `Bool`.
["let" "rec" "and" "in" "fun" "function" "if" "then" "else" "match" "with" "when" "not" "type" "of" "mod" "as"
 (unsupported_keyword)] @keyword

; The written types. The ML lexer reads `int`, `nat`, `bool` and `list` as names, so they are `Ident` to the
; classifier and these tokens exist only inside a type; outside one the same words are identifiers.
["int" "nat" "bool" "char" "string" "list"] @type.builtin

(boolean) @boolean

(number) @number

(string) @string

(character) @character

(comment) @comment

; A binding's `=` is the lexer's `Eq` and a pattern's `::` its `ColonColon`, so both are operators.
["+" "-" "*" "/" "^" "=" "<>" "<" ">" "<=" ">=" "&&" "||" "::" "|>" "@@"] @operator

["(" ")" "[" "]" "{" "}"] @punctuation.bracket

; `->` and `:` are punctuation to the classifier, in a type, an arm or a `fun` alike. A `,` separates
; a tuple's parts, a constructor's fields, its pattern's fields or a type's arguments; a `*` between a
; constructor's fields or a tuple type's parts is the lexer's `Star`, an operator, above. A `.` joins a
; library module and its function, or a record and the field it reads.
[";" ";;" "|" "->" ":" "," "."] @punctuation.delimiter

; Every name, and `_` in a pattern or a type, which the classifier calls an identifier too.
(identifier) @variable
(wildcard) @variable

; A constructor, a declared type's name and a type variable are one word each to the lexer, so each
; is an `Ident` to the classifier, as a name is.
(constructor) @constructor
(type_identifier) @type
(type_variable) @type

; Roles, refining the above for an editor. All project to `Ident`, so the differential cannot tell
; them apart. `@module` is the `List` of `List.map`.
(binding name: (identifier) @function parameters: (parameters))
(application_expression function: (identifier) @function.call)
(parameter name: (identifier) @variable.parameter)
(library_name module: (constructor) @module)
(application_expression function: (library_name member: (identifier) @function.call))
