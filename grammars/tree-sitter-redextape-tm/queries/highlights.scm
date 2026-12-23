; Highlight queries for the redextape TM text form, a char machine's and a symbolic one's.
;
; THESE MUST BE TOTAL OVER THE GRAMMAR'S OWN TOKENS. `print_tm_inner` and `print_symbolic_mapped` push a
; span for EVERY non-whitespace byte they write — separators included — so a token this file leaves uncaptured
; becomes a length mismatch in the differential rather than merely an uncoloured character. That is
; a feature: it means nothing here can quietly go unchecked.
;
; NOTHING OVERLAPS. A state's name, an encoding's, a `tape` line's cells and a `two-symbol` code's symbols are
; each one `identifier` token, told apart by the FIELD it sits in. Resist adding a broad
; `(identifier) @variable` catch-all: it would land on the same byte range as the field-scoped patterns and ask
; for `Ident` where the printer says `Label` or `StateName`. `tests/tm.rs`'s `a_conflicting_query_is_rejected`
; runs exactly that query and asserts it is refused.

[
  "tapes"
  "start"
  "state"
  "accept"
  "write"
  "move"
  "goto"
  "version"
  "encoding"
  "width"
  "slots"
  "tape"
  "result"
  "reduced"
  "steps"
  "reg-tapes"
  "arithmetic"
  "if"
  "and"
  "is"
  "number"
  "n2i"
  "i2n"
] @keyword

; A reduced file's stage names are keywords to the printer, but tokens of their own here, for the reason
; the comment on `reduced` in `grammar.js` gives.
(stage) @keyword

(number) @number

; A state name in DEFINING position is a `Label`; the same name as a `start` or `goto` target is a
; `StateName`. The standard capture vocabulary has no clean pair for that, so the pair is `@label` and
; `@label.reference`: nvim-treesitter and Helix both fall back to a dotted capture's prefix when the theme
; has no rule for the full name, so an editor with no opinion about `@label.reference` colours it as
; `@label` — correct, if less specific — while the projection map still sees two distinct keys.
(state name: (identifier) @label)
(start target: (identifier) @label.reference)
(rule target: (identifier) @label.reference)
(symbolic_rule target: (identifier) @label.reference)

; Both project to `Ident`, and both rows are needed. `write_header`'s own comment says why the class
; is `Ident` for each: "`encoding` and `result` name an encoding and a type; neither has a class of
; its own, and `Ident` is the vocabulary's word for a name whose meaning comes from elsewhere in the
; file." Splitting the CAPTURE is what gets `result List<Nat>` coloured as a type in an editor. A
; type is a node per part: each type name is `@type`, and its brackets, `,` and `->` are punctuation.
(encoding name: (identifier) @variable)
; What the numbers of a symbolic file mean, one fixed text and one `Ident` span to `print_symbolic_mapped`.
(arithmetic_rules) @variable
(primitive_type) @type
(list_type "List" @type)

; A header's type declarations: `enum`/`struct` are keywords, and every name in a declaration is an `Ident` to the
; printer (`ty::show_def_mapped`). The declared type, its parameters and each type it names are `@type`; a variant
; is `@constructor` and a record field `@property`, so an editor can tell the three apart, though all project to
; `Ident`.
["enum" "struct"] @keyword
(named_type name: (type_name) @type)
(type_declaration name: (type_name) @type)
(type_parameters parameter: (type_name) @type)
(variant name: (type_name) @constructor)
(field_declaration name: (type_name) @property)

; A packed cell run is ONE span (`write_header`), a symbol inside `[..]` is one span EACH
; (`write_syms`). Two nodes, same capture, same class.
(tape cells: (identifier) @character)
(two_symbol symbols: (identifier) @character)
(symbol) @character
(cell) @character

; A symbolic machine's tapes, most of which are registers, and all of which are `Register` to its printer. The
; capture is the one rxm's queries give a register.
(tape_name) @variable.builtin

(operator) @operator
":=" @operator

(head_move) @constant.builtin

(comment) @comment

["[" "]" "(" ")" "<" ">" "{" "}"] @punctuation.bracket

; `->` is a DELIMITER here, not an operator: both printers write it as `Punct`, in a rule and in a type.
[":" "," "->"] @punctuation.delimiter
