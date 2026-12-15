; Highlight captures for the redextape ML-like language.
;
; The broad `(identifier) @variable` pattern and the narrow ones below it deliberately overlap. An
; editor resolves that by override order; `crates/redextape-grammar-check` reads raw query matches and
; requires overlapping captures to project to the same TokenClass, which they do: every identifier
; role is `Ident`.

; Keywords, `not` included. `true`/`false` are NOT here: the ML classifier makes them `Bool`.
["let" "rec" "and" "in" "fun" "if" "then" "else" "match" "with" "when" "not" (unsupported_keyword)] @keyword

; The written types. The ML lexer reads `nat`, `bool` and `list` as names, so they are `Ident` to the
; classifier and these tokens exist only inside a type; outside one the same words are identifiers.
["nat" "bool" "list"] @type.builtin

(boolean) @boolean

(number) @number

(comment) @comment

; A binding's `=` is the lexer's `Eq` and a pattern's `::` its `ColonColon`, so both are operators.
["+" "-" "*" "=" "<>" "<" ">" "<=" ">=" "&&" "||" "::"] @operator

["(" ")" "[" "]"] @punctuation.bracket

; `->` and `:` are punctuation to the classifier, in a type, an arm or a `fun` alike.
[";" ";;" "|" "->" ":"] @punctuation.delimiter

; Every name, and `_` in a pattern or a type, which the classifier calls an identifier too.
(identifier) @variable
(wildcard) @variable

; Roles, refining the above for an editor. All project to `Ident`, so the differential cannot tell
; them apart.
(binding name: (identifier) @function parameters: (parameters))
(application_expression function: (identifier) @function.call)
(parameter name: (identifier) @variable.parameter)
