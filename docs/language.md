# Language guide

redextape compiles three small languages. They share one type checker and one set of backends, so a
program behaves the same whichever you write it in.

| Language | Extension | In the style of |
|---|---|---|
| [redextape](#redextape) | `.rxt` | Rust |
| [rxC](#rxc) | `.rxc` | C |
| [rxML](#rxml) | `.rxml` | OCaml |

You can write all three at [redextape.com](https://redextape.com), which has example programs in
each, or run a file with the [command-line tool](../crates/redextape-cli/README.md):

    redextape run shapes.rxt

In the examples below, a `// =>` comment gives the program's answer.

## redextape

A program is a list of declarations and statements, and its answer is the expression at the end.

```rust
fn fact(n) {
    if n == 0 {
        1
    } else {
        n * fact(n - 1)
    }
}

fact(4)
// => 24
```

Comments start with `//` and run to the end of the line.

### Types

| Type | Values |
|---|---|
| `Nat` | `0`, `1`, `42` |
| `Bool` | `true`, `false` |
| `Char` | `'a'`, `'\n'`, `'\u{41}'` |
| `String` | `"hi"` |
| `List<T>` | `[]`, `[1, 2, 3]` |
| `(A, B)` | `(1, true)`, with two or more parts |
| `fn(A) -> B` | functions and closures |

The checker works types out for itself, and you can write them where you want them. Functions can
take type parameters.

```rust
fn twice(f: fn(Nat) -> Nat, x: Nat) -> Nat { f(f(x)) }
fn id<T>(x: T) -> T { x }

let xs: List<Nat> = [];
let first = |p: (Nat, Nat)| p.0;

(twice(|x| x * 3, 2), id(true), first((7, 8)))
// => (18, true, 7)
```

### Operators

- Arithmetic is `+`, `-`, `*`, `/` and `%`. There are no negative numbers: `3 - 5` is `0`. Dividing by
  zero stops the program.
- `&&`, `||` and `!` work on booleans.
- `==` and `!=` compare numbers, booleans, characters, strings, lists, tuples, enums and structs by
  structure. They refuse functions, `Unit`, and any enum or struct whose fields could hold a function
  or `Unit`.
- `<`, `<=`, `>` and `>=` order two numbers, two characters by code point, or two strings character by
  character. A string that starts another comes before it.
- `+` also joins two strings.

### Variables and functions

`let` names a value and `let mut` names one you can change. `+=`, `-=`, `*=`, `/=` and `%=` change a
variable in place. A function's parameters can be changed without `mut`. A parameter can also be a
tuple or struct pattern, like `|(a, b)| a + b`, and the names a pattern binds can't be changed.

```rust
let (a, b) = (3, 4);
let mut total = a;
total += b;
let add_a = |x| x + a;
add_a(total)
// => 10
```

A function or closure gives back its last expression, or leaves early with `return`. A function can
call itself, and `fn`s written one after another can call each other. Otherwise, declare a function
above the code that uses it. A closure can't call itself.

### Control flow

`if` is an expression when it has an `else`, and a statement when it doesn't. `while` loops on a
condition, `for` goes over a list or a range, and `loop` repeats until a `break`. A list loop can take
each item apart with a pattern, like `for (a, b) in pairs`, while a range loop binds one name. `break`
and `continue` work in all three.

```rust
let mut total = 0;
for i in 1..=10 {
    if i == 2 { continue; }
    if i > 4 { break; }
    total += i;
}
total
// => 8
```

A `loop` is an expression: `break value` leaves it with that value, and a `loop` with only a bare
`break` gives `()`. `while` and `for` take no value with their `break`. `return`, `break` and
`continue` can also stand where a value is wanted, such as an operand, an argument or an `if` branch.
Anything to their left has already run, and anything to their right doesn't run. In a `while`
condition, `break` and `continue` belong to the loop around the `while`.

```rust
fn first_even(xs: List<Nat>) -> Nat {
    let mut i = 0;
    loop {
        let x = if i < xs.len() { xs.get(i).unwrap_or(0) } else { return 0 };
        i += 1;
        if x % 2 == 0 { break x * 10 }
    }
}
first_even([3, 4, 6]) + first_even([1])
// => 40
```

`0..n` leaves `n` out and `1..=n` includes it. Used as a value, a range is a list: `0..3` is
`[0, 1, 2]`.

### Lists, strings and numbers

| Method | What it gives |
|---|---|
| `xs.len()` | the number of items |
| `xs.append(ys)` | the items of `xs`, then those of `ys` |
| `xs.reverse()` | the items in the opposite order |
| `xs.map(f)` | `f` applied to each item |
| `xs.filter(p)` | the items `p` is true for |
| `xs.fold(start, f)` | `f(acc, x)` applied to each item in turn, left to right |
| `xs.sum()` | the total |
| `xs.zip(ys)` | pairs of items, as long as the shorter list |
| `xs.take(n)` | the first `n` items, or every item when there are fewer |
| `xs.skip(n)` | the items after the first `n`, or `[]` when there are fewer |
| `xs.any(p)` | whether `p` is true for some item, stopping at the first match |
| `xs.all(p)` | whether `p` is true for every item, stopping at the first mismatch |
| `xs.find(p)` | the first item `p` is true for as `Option`, stopping at the first match |
| `xs.get(i)` | the item at index `i` (from `0`) as `Option`, or `Option::None` past the end |
| `xs.first()`, `xs.last()` | the first or last item as `Option`, or `Option::None` when empty |
| `xss.concat()` | the items of each list in turn |
| `xs.sort()` | a `List<Nat>` in ascending order |
| `o.unwrap_or(d)` | the value inside `Option::Some`, or `d` for `Option::None` |
| `o.is_some()`, `o.is_none()` | whether an `Option` holds a value or not |
| `o.and_then(f)` | `f` applied to the value inside `Option::Some`, or `Option::None` |
| `s.len()` | the number of characters in a string |
| `s.parse_nat()` | the number a string of decimal digits spells; anything else stops the program |
| `n.to_string()` | a number in decimal |

| Function | What it gives |
|---|---|
| `cons(x, xs)` | `xs` with `x` in front |
| `head(xs)`, `tail(xs)` | the first item, and the rest; an empty list stops the program |
| `is_empty(xs)` | whether a list has no items |
| `nil` | the empty list, the same as `[]` |
| `chars(s)`, `string(cs)` | a string as a list of characters, and back |
| `code(c)`, `char(n)` | a character's code point, and the character with that code point |

You can call your own functions as methods too: `x.f(y)` is `f(x, y)`.

```rust
fn double(x) { x * 2 }

let words = ["one", "three"];
(words.map(|w| w.len()).sum(), string(chars("abc").reverse()), 4.double())
// => (8, "cba", 8)
```

The type has to be known where you call a method with more than one version, such as `len`, which
lists and strings both have, and where you read a struct field or a tuple part. Bound with `let`,
`|xs| xs.len()` needs an annotation on `xs`, and `|p| p.0` needs one on `p`. Passed to `xs.map`, they
don't, because the list gives the type.

### Pattern matching

`match` picks the first arm whose pattern fits.

```rust
fn score(xs) {
    match xs {
        [] => 0,
        [1] | [2] => 1,
        [a, b] if a == b => a * 10,
        [first, rest @ ..] => first + rest.sum(),
    }
}

(score([2]), score([4, 4]), score([7, 8, 9]))
// => (1, 40, 24)
```

A pattern can be a literal, a name, `_`, a tuple, a list, an enum variant, a struct, or several of
these nested. `..` stands for the rest of a list or for the fields a struct pattern leaves out, and
has to come last. The compiler rejects a `match` that misses a case and names a value it misses. It
warns about an arm that can never be taken.

`if let` and `while let` test one pattern. Put parentheses around a `&&` or `||` on the right of the
`=`.

```rust
let mut xs = [1, 2, 3];
let mut total = 0;
while let [h, t @ ..] = xs {
    total += h;
    xs = t;
}
total
// => 6
```

### Enums

An enum's variants can hold values. Enums can take type parameters and refer to themselves. They're
declared at the top level of a program.

```rust
enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }

fn total(t: Tree<Nat>) -> Nat {
    match t {
        Tree::Leaf => 0,
        Tree::Node(left, n, right) => total(left) + n + total(right),
    }
}

total(Tree::Node(Tree::Leaf, 3, Tree::Node(Tree::Leaf, 4, Tree::Leaf)))
// => 7
```

The standard library declares `enum Option<T> { None, Some(T) }`, so you can write
`Option::Some(3)` or `Option::None` without declaring it; it prints as `Some(3)` or `None`. Your
own top-level `Option` shadows the library's, and if it has a different shape, calling a library
method whose type mentions `Option` is an error.

```rust
let found = [4, 5, 6].find(|x| x > 4);
let next = found.and_then(|x| Option::Some(x + 1));
(next, [1, 2].get(5).unwrap_or(0))
// => (Some(6), 0)
```

### Structs

```rust
struct Point { x: Nat, y: Nat }

let mut p = Point { x: 1, y: 2 };
let x = 9;
let q = Point { x, ..p };
p.y += 10;
(p, q.x)
// => (Point { x: 1, y: 12 }, 9)
```

`Point { x, ..p }` copies `p` with `x` changed. Assigning to a field needs a `let mut` variable or a
parameter, and works through nested fields. Structs can take type parameters.

A struct pattern takes a struct apart in a `match`, `if let`, `while let`, `let`, `for` or a
parameter. `x` binds the field `x`, `x: pattern` matches it against a pattern, and a final `..` stands
for the fields left out. Without `..`, the pattern names every field. A `let`, `for` or parameter
pattern has to match every value of its type.

```rust
struct Point { x: Nat, y: Nat }

fn norm2(Point { x, y }: Point) -> Nat { x * x + y * y }

let Point { x: a, .. } = Point { x: 3, y: 4 };
let on_axis = match (Point { x: 0, y: 5 }) {
    Point { x: 0, y: v } | Point { x: v, y: 0 } => v,
    _ => 0,
};
(norm2(Point { x: 3, y: 4 }), a, on_axis)
// => (25, 3, 5)
```

A struct literal right after `match`, `if`, `while` or `for` needs parentheses, as above.

`p.f(1)` is a method call, so to call a function kept in a field, write `(p.f)(1)`.

Enums and structs compare by structure with `==` and `!=`, unless a type's fields could hold a
function or `Unit`:

```rust
struct Point { x: Nat, y: Nat }

let a = Option::Some(Point { x: 1, y: 2 });
let b = Option::Some(Point { x: 1, y: 3 });
(a == Option::Some(Point { x: 1, y: 2 }), a != b, a == Option::None)
// => (true, true, false)
```

### Stopping with an error

`panic("message")` stops the program with a message. `assert(condition)` and
`assert(condition, "message")` stop it when the condition is false.

A statement whose value always stops the program or leaves, such as `let x = 1 + panic("boom");`,
ends its block the way a `return` does: the compiler warns that any code after it can't be reached, and
a block that ends that way fits where a value of any type is wanted.

```rust
fn at(xs: List<Nat>, i: Nat) -> Nat {
    match xs.get(i) {
        Option::Some(x) => x,
        Option::None => { let _ = panic("past the end"); }
    }
}
at([4, 5], 1)
// => 5
```

## rxC

rxC has the types `nat`, `char`, `bool`, `list<T>`, `struct` and `enum`, and `typedef` names any of them. The answer is what `main` returns.

```c
enum kind { SQUARE, RECT };
struct shape { enum kind kind; nat w; nat h; };

nat area(struct shape s) {
    switch (s.kind) {
    case SQUARE: return s.w * s.w;
    case RECT: return s.w * s.h;
    }
    return 0;
}

nat main() {
    list<struct shape> shapes = {
        {.kind = SQUARE, .w = 3, .h = 0},
        {.kind = RECT, .w = 2, .h = 5}
    };
    nat total = 0;
    while (!is_empty(shapes)) {
        total += area(head(shapes));
        shapes = tail(shapes);
    }
    return total;
}
// => 19
```

It has `if`, `while`, `do { ... } while (...);`, `for`, `switch`, `?:`, `break`, `continue`,
`return`, compound assignment, `++` and `--`. Lists use `cons`, `head`, `tail`, `is_empty` and
`nil`. `do` runs its body once before the first test (`continue` goes to the test; `break` and
`return` skip it), and `c ? a : b` evaluates only the chosen arm. Character literals (`'a'`, `'\n'`)
and string literals (`"hi"`, with adjacent literals joined) work in expressions, and characters can
also be `case` labels or enumerator values.

A `typedef` gives a type another name, and one declaration can declare several variables or members
of the same type:

```c
typedef nat u64;
typedef struct { u64 lo, hi; } range;

u64 width(range r) {
    return r.hi - r.lo;
}

u64 main() {
    range a = {.lo = 2, .hi = 7}, b = (range){.lo = 1, .hi = a.lo};
    u64 total = 0;
    for (u64 i = 0, step = 2; i < 6; i += step) total += i;
    return width(a) * 10 + width(b) + total;
}
// => 57
```

`typedef struct { … } range;` declares a struct that is only called `range`, and `typedef enum { … }
kind;` does the same for an enum. With a tag, `typedef struct box { … } box_t;` declares both `struct
box` and `box_t`. A name declared later in a declaration can use an earlier one, as in
`nat a = 1, b = a + 2;`.

Where it differs from C:

- There are no pointers, arrays, `int`, `void`, global variables, prototypes or `#include`. A
  function can call one written below it.
- `char` is another name for `nat` and doesn't wrap (`'a'` is `97`, `c - '0'` needs no cast, and
  `char c = 300;` holds `300`). A string literal has type `list<char>` with no terminating zero, so
  `"hi"` prints as `{104, 105}`; only ASCII characters and C's simple escapes are supported (no
  `\0`, octal, hex or Unicode escapes).
- A variable needs a value when it's declared, also each one in `nat a = 1, b = 2;`, and a struct
  initializer names every member: `{.x = 1, .y = 2}`.
- A variable can be declared again in the same block or declaration, which C refuses, and the later one
  wins: after `nat a = 1, a = 2;`, `a` is `2`.
- A `typedef` is declared at the top level and names one type, which can't be a pointer, an array or
  a function type. A function can use one declared below it. Its name can't be used again for a
  variable, function or enumerator, or be the tag of another `struct` or `enum`.
- Structs are copied when you assign or pass them, and can't be compared with `==` or `!=`.
- A condition has to be a `bool`, so write `n != 0` and not `n`.
- `case` labels can share a section, but a section can't fall through into the next. End it with
  `break;` or `return`.
- An `enum` is a set of named `nat` constants.

### Standard library

rxC provides these library functions by name; a program's own function or local variable of the same
name wins:

| Function | What it gives |
|---|---|
| `length(xs)` | the number of items in `xs` |
| `reverse(xs)` | the items of `xs` in the opposite order |
| `append(xs, ys)` | the items of `xs`, then those of `ys` |
| `sum(xs)` | the total of the numbers in `xs` |
| `strlen(s)` | the number of characters in the string `s` (`list<char>`) |
| `min(a, b)` | the smaller of `a` and `b` |
| `max(a, b)` | the larger of `a` and `b` |
| `take(xs, n)` | the first `n` items of `xs`, or all of them if it has fewer |
| `skip(xs, n)` | the items of `xs` after the first `n`, or `{}` if it has no more |
| `nth(xs, i)` | the item of `xs` at index `i`, counting from 0; past the end it stops with an error |
| `strcat(a, b)` | the string `a`, then the string `b`, as a new string |

```c
nat digit(char c) {
    return c >= '0' && c <= '9' ? c - '0' : 0;
}

list<nat> main() {
    list<char> s = "4" "2";
    nat n = 0;
    list<char> cur = s;
    do {
        n = n * 10 + digit(head(cur));
        cur = tail(cur);
    } while (!is_empty(cur));
    return append(reverse({1, 2}), {strlen(s), sum({n, 8})});
}
// => {2, 1, 2, 50}
```

```c
list<nat> main() {
    list<nat> xs = {5, 8, 3, 9};
    list<char> s = strcat("ab", "c");
    return append(take(xs, 2), {nth(xs, 2), length(skip(xs, 1)), min(4, 7), max(4, 7), strlen(s)});
}
// => {5, 8, 3, 3, 4, 7, 3}
```

## rxML

In rxML, the answer is the value of `main`, which comes last.

```ocaml
type shape =
  | Square of nat
  | Rect of nat * nat

let area s =
  match s with
  | Square n -> n * n
  | Rect (w, h) -> w * h

let rec total shapes =
  match shapes with
  | [] -> 0
  | s :: rest -> area s + total rest

let main = total [Square 3; Rect (2, 5)]
(* => 19 *)
```

It has `let` (including `let (a, b) = ...`), `let rec` with `and`, `fun`, `function`, `if`, `match`
with guards and `|` patterns, lists with `::`, tuples written in parentheses (type `nat * bool`, with
`fst` and `snd`), strings (`"hi"`, joined with `^`, converted with `chars` and `string`), characters
(`'a'`, converted with `code` and `char`; write `\u{0}` for NUL), and `type` declarations that can
take parameters (`'a`) and refer to each other with `and`. Numbers are `nat`, with `+`, `-`, `*`, `/`
and `mod`. Equality is `=` and `<>`, including on tuples and variant types whose fields hold no
functions; `<`, `<=`, `>`, `>=` order numbers, characters and strings.

```ocaml
let rec split_pairs = function
  | [] -> ([], [])
  | (a, b) :: rest ->
      let (xs, ys) = split_pairs rest in
      (a :: xs, b :: ys)

let main =
  let pair = split_pairs [(17 / 5, 'h'); (17 mod 5, 'i')] in
  (fst pair, string (snd pair) ^ "!", chars "ab", code (char 65))
(* => ([3; 2], "hi!", ['a'; 'b'], 65) *)
```

A record type names its fields, `type point = { x : nat; y : nat }`, and takes parameters as a
variant type does, `type 'a box = { value : 'a }`. `{ x = 1; y = 2 }` builds one, its fields in any
order, `{ x; y }` takes each field's value from the variable of the same name, and
`{ p with x = 3 }` copies `p` with the fields written replaced, `p` first and then each field in the
order written. `p.x` reads a field and binds tighter than application, so `f p.x` passes `p.x`. A
field name belongs to one record type in a program, which is how `fun p -> p.x` knows the type of
`p` without an annotation; that type is declared above any literal or read that names the field.
Records compare with `=` and `<>` when their fields hold no functions, and
print with their fields in the order the type declares them.

```ocaml
type point = { x : nat; y : nat }

let move p dx = { p with x = p.x + dx }

let main =
  let y = 2 in
  let p = move { x = 1; y } 5 in
  let q = { y = 7; x = 0 } in
  (p, p.x * p.y, List.map (fun r -> r.y) [p; q], q)
(* => ({ x = 6; y = 2 }, 12, [2; 7], { x = 0; y = 7 }) *)
```

A pattern can name the whole value it matches with `as`: `first :: _ as kept` matches a list of at
least one item and names the list `kept`. As in OCaml, `as` is the loosest part of a pattern, below
`|`, `,` and `::`, and names all that is written before it: `1 | 2 as n` names whichever alternative
matched, and `(x, _ as p)` names the pair. What it names goes on as the first part of a later `,` or
`|`, so `(_ as a, 1)` names the first part; parentheses name any one part, `(1, (_ as b))`, or a
constructor's payload, `Some (h :: _ as xs)`. A parameter, and a `let` that takes its value apart, take
an `as` only in parentheses and only around a name, `_` or a tuple: `let f (x as y)`,
`fun ((a, b) as p) ->` and `let (a, b as p) = e` each name the whole value. A `match` or `function` arm
takes an `as` around any pattern. The tail of a `::` pattern stays a name, `_` or a list pattern, so
`h :: (t as r)` is refused. `x |> f` passes `x` to `f`, so a chain reads left to right in the order it
runs; `f @@ x` is `f x` reaching as far right as it can, which saves parentheses around a long
argument. `|>` groups with the comparisons and `@@` with `^`.

```ocaml
let rec dedup = function
  | x :: y :: rest when x = y -> dedup (y :: rest)
  | x :: rest -> x :: dedup rest
  | [] -> []

let main =
  match [1; 1; 2; 3; 3] |> dedup with
  | first :: _ as kept -> (first, List.length kept)
  | [] -> (0, 0)
(* => (1, 3) *)
```

```ocaml
let main =
  match (3, [4; 5]) with
  | (n, (x :: _ as xs) as pair) -> (n + x, List.length xs, fst pair)
  | (_, []) -> (0, 0, 0)
(* => (7, 2, 3) *)
```

```ocaml
let span (lo, hi as range) = (hi - lo, range)

let main = span (3, 8)
(* => (5, (3, 8)) *)
```

It has no `()`, `ref`, `mutable` fields, record patterns, type abbreviations, unary minus, `open` or
user-defined modules.

### The `List` module

The standard library provides a `List` module:

| Function | What it gives |
|---|---|
| `List.length xs` | the number of items |
| `List.rev xs` | the items in the opposite order |
| `List.rev_append xs ys` | `xs` reversed, then `ys` |
| `List.append xs ys` | the items of `xs`, then those of `ys` |
| `List.concat xss` | the items of each list in turn |
| `List.map f xs` | `f` applied to each item |
| `List.filter p xs` | the items `p` is true for |
| `List.fold_left f acc xs` | `f acc x` applied to each item in turn, left to right |
| `List.fold_right f xs acc` | `f x acc` applied to each item in turn, right to left |
| `List.exists p xs` | whether `p` is true for some item |
| `List.for_all p xs` | whether `p` is true for every item |
| `List.hd xs`, `List.tl xs` | the first item, and the rest; an empty list stops the program |
| `List.nth xs n` | the item at index `n` (from `0`); an index past the end stops the program |
| `List.nth_opt xs n` | `Some` of the item at index `n`, or `None` past the end |
| `List.find_opt p xs` | `Some` of the first item `p` is true for, or `None` |
| `List.combine xs ys` | the pairs of items at the same place; lists of different lengths stop the program |
| `List.split ps` | the first parts of the pairs and their second parts, as two lists |
| `List.partition p xs` | the items `p` is true for and the items it is false for |
| `List.mapi f xs` | `f i x` for each item `x` and its index `i`, from `0` |

```ocaml
let main =
  let scores = [3; 7; 4; 9] in
  let passing = List.filter (fun s -> s >= 5) scores in
  let doubled = List.map (fun s -> s * 2) passing in
  (List.length passing, List.fold_left (fun acc n -> acc + n) 0 doubled, List.rev passing)
(* => (2, 32, [9; 7]) *)
```

`xs |> List.map f |> List.filter p |> List.length` and `List.length @@ List.filter p @@ List.map f xs`
are the same pipeline, written left to right and right to left.

### `option`, and the `Option` and `String` modules

`'a option` is built in: `None`, or `Some x`. A program may still declare
`type 'a option = None | Some of 'a`, and that is the same type. A program that declares an `option`
of another shape uses its own, and can't then call the `Option` functions, `List.find_opt` or
`List.nth_opt`, which name the library's.

| Function | What it gives |
|---|---|
| `Option.map f o` | `Some (f x)` for `Some x`, and `None` for `None` |
| `Option.bind o f` | `f x` for `Some x`, and `None` for `None` |
| `Option.value d o` | `x` for `Some x`, and the default `d` for `None` |
| `Option.is_none o`, `Option.is_some o` | whether there is no value, and whether there is one |
| `Option.to_list o` | `[x]` for `Some x`, and `[]` for `None` |
| `Option.join oo` | the inner option, or `None` |
| `String.length s` | the number of characters |
| `String.cat s t` | `s ^ t`, as a function |
| `String.concat sep ss` | the strings joined in order, `sep` between each two |
| `String.make n c` | `n` copies of the character `c` |

`Option.value` takes the default first, where OCaml's takes a labelled `~default`, so
`o |> Option.value 0` pipes as OCaml's `o |> Option.value ~default:0` does.

```ocaml
let lookup (key : string) pairs = List.find_opt (fun (k, _) -> k = key) pairs |> Option.map snd

let main =
  let ages = [("ada", 36); ("alan", 41)] in
  (lookup "alan" ages, lookup "kurt" ages |> Option.value 0, List.nth_opt [5; 6] 3)
(* => (Some 41, 0, None) *)
```

```ocaml
let main =
  let (evens, odds) = List.partition (fun n -> n mod 2 = 0) [1; 2; 3; 4] in
  (List.combine evens odds, String.concat ", " ["a"; "b"], String.length "hello", String.make 3 'z')
(* => ([(2, 1); (4, 3)], "a, b", 5, "zzz") *)
```

### Currying

Functions take one argument at a time, as in OCaml, so `add 1` is a function; the `List`, `Option`
and `String` modules' functions follow the same mode. Each extra argument is another call, which costs
the Turing machine many steps. The all-at-once setting passes a known function all its arguments in one
call, and `add 1` still works. It's *functions* in the site's source view menu, and
[`--ml-currying all-at-once`](../crates/redextape-cli/README.md#currying) on the command line.

## What each backend can run

The backends agree on every program they can all finish, but some programs are out of reach for one of
them. The site and the command-line tool then say why.

### λ

- A number above 2,998 written in the program is refused, because its Church numeral is too deep for
  the reducer. So is a character with a code point above that, such as `'€'`.
- Some programs with `let mut` have no λ-term. The common case is a closure that uses a `let mut`
  variable from outside itself.
- An rxC `for` loop is refused when its first or last clause calls a function, or divides by something
  that could be zero.
- Normal order only works out what the answer needs, so the λ-calculus works out each statement's value
  before it goes on, and stops where the interpreter reports an error: `let x = 1 / 0; 3` has no answer
  in either. It can still skip an error the answer doesn't need:
  - an argument the function never reads, as in `fn k(x, y) { x } k(5, 1 / 0)`;
  - part of a calculation the result doesn't depend on, as in `0 * head([])` or `(1, head([])).0`;
  - a value that is a function, or whose type the function leaves open, such as a `T` parameter's;
  - whatever lies past the first 64 parts of a value's type, counting the type itself, such as the last
    field of a struct that has 64;
  - the value at the end of a block statement that changes a variable from outside itself, as in
    `{ x = 1; head([]) };`, or that reads one and has a `let mut` of its own; a call statement whose
    argument is such a block; and everything after a `fn` in such a block or in a loop's body;
  - a statement that can `return`, `break` or `continue`, as in
    `if n > 5 { return 1; } else { head([]) };`.
- A loop that never ends is no error. When nothing reads what such a loop changes, and nothing in it or
  around it can fault, the λ-calculus can give the answer after it: `let mut x = 0; while true { x = 1; } 3`
  is `3`. A loop whose test can fault does run, so `while head([]) { } 3` has no answer in either.
- Working out a value the answer doesn't need costs steps. A list of 200 numbers, each built by counting
  down, stops at the λ-calculus's limits even when only its head is read, and so does an unread call that
  returns a large number, such as `sq(60)` where `fn sq(n) { n * n }`.

### Turing machine

- Numbers have to fit a tape field, which is 64 cells at most. In unary that's a number up to 63, so
  even the string `"hi"` is too big. Binary holds far larger numbers.
- The machine's own heap addresses have to fit too, so a long list can be too big in unary.

### Both

- Neither can report an error such as a division by zero or a `panic`. A run that reaches one goes on
  until it hits a limit, and its message isn't shown.
- A run stops at a step limit, and on the site you can carry on past it. A λ-term that nests too deep
  stops for good. Division is slow in the λ-calculus, and even a small one can reach either limit.
