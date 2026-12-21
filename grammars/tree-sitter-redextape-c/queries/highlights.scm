; Highlight captures for rxC.
;
; The broad `(identifier) @variable` pattern and the narrow ones below it deliberately overlap. An
; editor resolves that by override order; `crates/redextape-grammar-check` reads raw query matches and
; requires overlapping captures to project to the same TokenClass, which they do: every identifier
; role is `Ident`.

; Keywords. `true`/`false` are NOT here: the C classifier makes them `Bool`.
["if" "else" "while" "do" "for" "return" "break" "continue" "switch" "case" "default" "struct" "enum" "typedef" (unsupported_keyword)] @keyword

; The written types. The C lexer reads each as a keyword wherever it stands, so all five are
; `Keyword` to the classifier; the capture lets an editor colour them as types.
["int" "nat" "char" "bool" "list"] @type.builtin

(boolean) @boolean

(number) @number

; Both literals project to `Str`, one capture per literal: adjacent strings are one list but each is a
; token of its own, as the classifier gives each one span.
(string) @string

(char) @character

(comment) @comment

; `<` and `>` are the lexer's `Lt` and `Gt` in a type too, so a list type's angles are operators.
["||" "&&" "==" "!=" "<" "<=" ">" ">=" "+" "-" "*" "/" "%" "!" "?" "=" "+=" "-=" "*=" "/=" "%=" "++" "--"] @operator

["(" ")" "{" "}"] @punctuation.bracket

; `.` reads a member or names one in a designator; `:` ends a `switch` label or opens the second value
; of `?:`.
["," ";" "." ":"] @punctuation.delimiter

; Every identifier, whatever its role. Without it, an identifier in a position no narrow pattern below
; names would go uncaptured and the differential would fail on a length mismatch.
(identifier) @variable

; Roles, refining the above for an editor. All project to `Ident`, so the differential cannot tell
; them apart.
(function_definition name: (identifier) @function)
(call_expression function: (identifier) @function.call)
(parameter name: (identifier) @variable.parameter)

; A typedef's name, declared or standing for its type. It is not an `identifier` node, so the broad
; pattern above does not reach it; the C classifier calls it `Ident`, as it calls every name.
(type_identifier) @type
