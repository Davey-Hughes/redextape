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
| `Int` | `-5`, `0`, `42` |
| `Nat` | `0`, `1`, `42` |
| `Bool` | `true`, `false` |
| `Char` | `'a'`, `'\n'`, `'\u{41}'` |
| `String` | `"hi"` |
| `List<T>` | `[]`, `[1, 2, 3]` |
| `(A, B)` | `(1, true)`, with two or more parts |
| `fn(A) -> B` | functions and closures |

`Int` is a signed 64-bit integer, like Rust's `i64`: it holds whole numbers from -9223372036854775808
to 9223372036854775807. `Nat` is an unsigned one, like `u64`, from 0 to 18446744073709551615, and is the
type of lengths, indices and code points. A number like `42` can be either: it's a `Nat` where the code
around it needs one, and an `Int` otherwise. While its type is still open, an error message calls it
`{integer}`. A number too large for its type is an error.

The type of `()` can't be written. Messages call it `Unit`, and no alias, `enum` or `struct` can take that
name.

The checker works types out for itself, and you can write them where you want them. A `fn` with no
types written that does arithmetic or compares works on `Int`s, so `fn same(a, b) { a == b }` refuses
two strings. For another type, write it: `n: Nat` or `a: String`. You don't need to when the body
shows the type, as `a == "hi"` does. Functions can take type parameters.

```rust
fn twice(f: fn(Int) -> Int, x: Int) -> Int { f(f(x)) }
fn id<T>(x: T) -> T { x }

let xs: List<Int> = [];
let first = |p: (Int, Int)| p.0;

(twice(|x| x * 3, 2), id(true), first((7, 8)))
// => (18, true, 7)
```

`type` gives a type another name, which you can use wherever a type is written:

```rust
type Pair = (Int, Int);
type Pairs = List<Pair>;

fn total(xs: Pairs) -> Int {
    let mut sum = 0;
    for (a, b) in xs { sum += a * b; }
    sum
}
total([(1, 2), (3, 4)])
// => 14
```

- The two names mean the same type, so a `Pair` and an `(Int, Int)` mix freely. A type in an error message
  or a result is shown written out, never as the alias.
- An alias goes at the top level, above or below the code that uses it. It can name other aliases, and
  an `enum` can mention itself through one: `type Kids = List<Tree>;`.
- An alias takes no type parameters, its type is written out in full with no `_`, and it can't stand
  for itself, as in `type A = List<A>;`. An alias whose written-out type is too large is refused, and so
  is one named `_`, one with a built-in type's name, and one whose name the program declares twice.
- An alias can't build or match a value: after `type P = Point;`, write `Point { x: 1 }`, not
  `P { x: 1 }`, and after `type O = Option<Int>;`, write `Option::None`.
- `type` is still an ordinary name anywhere else: `let type = 1;` works.

### Operators

- Arithmetic is `+`, `-`, `*`, `/` and `%`, on two `Int`s or two `Nat`s. Mixing them is a type error;
  [`to_int` and `to_nat`](#lists-strings-and-numbers) convert.
- `Int` division rounds toward zero, and a remainder has the sign of the number divided: `-7 / 2` is
  `-3` and `-7 % 2` is `-1`. A result too large or too small for an `Int` stops the program with
  `integer overflow`. So does `(-9223372036854775808) % -1`, whose remainder would be `0`, because the
  division it comes from overflows.
- A `Nat` can't go below 0, so `3 - 5` is `0` on `Nat`s. A result too large for a `Nat` becomes the
  largest `Nat`.
- Dividing by zero stops the program for both types, and so does taking a remainder by zero.
- `-x` negates an `Int`. A method call goes first, so `-3.abs()` is `-3` and `(-3).abs()` is `3`.
- `&&`, `||` and `!` work on booleans.
- `==` and `!=` compare numbers, booleans, characters, strings, lists, tuples, enums and structs by
  structure. They refuse functions, `Unit`, and any enum or struct whose fields could hold a function
  or `Unit`.
- `<`, `<=`, `>` and `>=` order two numbers, two characters by code point, or two strings character by
  character. A string that starts another comes before it.
- `+` also joins two strings.

```rust
let n: Nat = 3;
(3 - 5, n - 5, -7 / 2, -7 % 2, -(2 + 3))
// => (-2, 0, -3, -1, -5)
```

### Variables and functions

`let` names a value and `let mut` names one you can change. `+=`, `-=`, `*=`, `/=` and `%=` change a
variable in place. A function's parameters can be changed without `mut`. A parameter can also be a
tuple or struct pattern, like `|(a, b)| a + b`, and the names a pattern binds can't be changed, so a
pattern takes no `mut`. `let pair @ (a, b) = (3, 4);` names the whole value too, as a parameter
`pair @ (a, b)` does.

A `let` takes any pattern that every value of its type fits, such as an enum's only variant or a range over
every `Int`. A parameter can't be any other pattern than those above, even one like that, also after a
`name @`. `()` isn't a pattern: a parameter `_` takes one, and a call that gives `()` is written alone, as
`f();`. A `let` with a pattern takes no type after it, and no parentheses around it but those a `|` needs. A
parameter list can't bind one name twice.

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

A `fn` works at every type its body allows. So does a name that a `let` with no `mut` gives a value
written out in full: a closure, a literal, another name, an enum variant, a list, tuple or struct of
those, a part of one, or a block that only names such values and ends in one. A `let` of anything else,
such as a call, an `if` or a `match`, has one type, which its uses settle. So does a number: `let n = 5;` is
an `Int` or a `Nat`, whichever its uses need, and not both. A call can give back a closure that keeps a
`let mut` of its own, and that variable holds values of one type only.

```rust
fn counter() {
    let mut seen = [];
    |x| { seen = cons(x, seen); seen.len() }
}

let id = |x| x;
let empty = [];
let count = counter();
(id(1), id(true), cons(1, empty), cons("a", empty), count('a'), count('b'))
// => (1, true, [1], ["a"], 1, 2)
```

Here `count(1)` would be a type error, because `count('a')` made `seen` a list of characters. Only how the
value is written counts, not what the call does: after `fn compose(f, g) { |x| g(f(x)) }`, the program
`let h = compose(id, id); (h(1), h(true))` is a type error at `h(true)` too. With the call inside a closure,
`let h = |x| compose(id, id)(x);`, or inside a `fn`, `fn h(x) { compose(id, id)(x) }`, `h` works at both types,
and each use makes the call again. For a list or any other value, `let e = || [].reverse();` does the same, with
`e()` at each use. For a name in a pattern, put the whole `let` in the closure:
`let e = || { let (e, _) = pair(); e };`. The closure is the safer choice: `fn`s written one after another have
one type inside each other's bodies, unless they declare type parameters.

rxML has no assignment, so a `let` there works at every type its value allows, a call's included.

### Control flow

`if` is an expression when it has an `else`, and a statement when it doesn't. `while` loops on a
condition, `for` goes over a list or a range, and `loop` repeats until a `break`. A list loop can take
each item apart with a pattern, like `for (a, b) in pairs`, while a range loop binds one name and
takes no pattern. `break` and `continue` work in all three.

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
fn first_even(xs: List<Int>) -> Int {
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

A label, `'name:`, in front of a `loop`, `while` or `for` lets an exit inside it name it.
`break 'name` leaves the loop of that name, `break 'name value` leaves a `loop` with that value, and
`continue 'name` starts its next turn. Every loop in between ends, and nothing after the exit runs.

```rust
'find: loop {
    for row in [[1, 2], [3, 8], [9]] {
        for x in row {
            if x > 5 { break 'find x * 10; }
        }
    }
    break 0;
}
// => 80
```

If two loops around an exit have the same label, the nearer one is meant. A closure or `fn` body can't
name a loop around it. Nor can an exit in a `while`'s condition name that `while`, since the condition is
outside the loop. The value in `while let p = value` is inside it, so an exit there can. After a `break`
with no label of its own, a labelled `loop` goes in parentheses: `break ('a: loop { ... })`. A label can't
stand in front of a plain block, as it can in Rust. Its name is made of ASCII letters, digits and `_` and can't
start with a digit, where Rust takes letters outside ASCII too. A keyword, `_` and `static` can't be one, so
`'loop:`, `'type:`, `'_:` and `'static:` are errors.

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
| `xs.sum()` | the total of a list of `Int`s or of `Nat`s |
| `xs.zip(ys)` | pairs of items, as long as the shorter list |
| `xs.take(n)` | the first `n` items, or every item when there are fewer |
| `xs.skip(n)` | the items after the first `n`, or `[]` when there are fewer |
| `xs.any(p)` | whether `p` is true for some item, stopping at the first match |
| `xs.all(p)` | whether `p` is true for every item, stopping at the first mismatch |
| `xs.find(p)` | the first item `p` is true for as `Option`, stopping at the first match |
| `xs.get(i)` | the item at index `i` (from `0`) as `Option`, or `Option::None` past the end |
| `xs.first()`, `xs.last()` | the first or last item as `Option`, or `Option::None` when empty |
| `xss.concat()` | the items of each list in turn |
| `xs.flat_map(f)` | the items of each list `f` returns, in turn |
| `xs.enumerate()` | `(index, item)` pairs, with the index a `Nat` from `0` |
| `xs.contains(x)` | whether some item is `x`, for a list of `Int`s, `Nat`s, `Char`s or `String`s |
| `xs.sort()` | a list of `Int`s, of `Nat`s or of `String`s in ascending order, strings as `<` orders them |
| `xs.sort_by(f)` | the items with `a` ahead of `b` where `f(a, b)` is true; items `f` doesn't separate keep their order |
| `parts.join(sep)` | the strings of a list one after another, with the string `sep` between each two |
| `o.unwrap_or(d)` | the value inside `Option::Some`, or `d` for `Option::None` |
| `o.is_some()`, `o.is_none()` | whether an `Option` holds a value or not |
| `o.and_then(f)` | `f` applied to the value inside `Option::Some`, or `Option::None` |
| `o.map(f)` | `Option::Some` of `f` applied to the value inside, or `Option::None` |
| `s.len()` | the number of characters in a string |
| `s.split(c)` | the pieces of a string between each character `c`, empty ones kept |
| `s.starts_with(t)` | whether a string begins with the string `t`; `""` begins every string |
| `s.trim_ascii()` | a string without the ASCII white space at its two ends |
| `s.parse_nat()` | the `Nat` a string of decimal digits spells, or the largest `Nat` when they spell a larger number; anything else stops the program |
| `s.parse_int()` | the `Int` a string spells in decimal digits, with a `-` in front if it's negative; anything else, or a number too large or small, stops the program |
| `n.to_string()` | an `Int` or a `Nat` in decimal |
| `a.min(b)`, `a.max(b)` | the smaller or the larger of two `Int`s or two `Nat`s |
| `n.to_int()` | a `Nat` as an `Int`; one too large for an `Int` stops the program |
| `i.to_nat()` | an `Int` as a `Nat`; a negative one stops the program |
| `i.try_to_nat()` | an `Int` as a `Nat` in `Option::Some`, or `Option::None` for a negative one |
| `i.abs()` | an `Int` without its sign; the lowest `Int` has no positive counterpart and stops the program |
| `i.unsigned_abs()` | the same as a `Nat`, which every `Int` has |

| Function | What it gives |
|---|---|
| `cons(x, xs)` | `xs` with `x` in front |
| `head(xs)`, `tail(xs)` | the first item, and the rest; an empty list stops the program |
| `is_empty(xs)` | whether a list has no items |
| `nil` | the empty list, the same as `[]` |
| `chars(s)`, `string(cs)` | a string as a list of characters, and back |
| `code(c)`, `char(n)` | a character's code point, and the character with that code point |
| `int(n)`, `nat(i)` | the same as `n.to_int()` and `i.to_nat()` |

`xs.len()`, `s.len()` and `code(c)` give a `Nat`, and `xs.take(n)`, `xs.skip(n)`, `xs.get(i)` and
`char(n)` take one. So with three items `xs.len() - 5` is `0`, and `xs.len().to_int() - 5` is `-2`. A
counter you compare with `xs.len()` becomes a `Nat` too, so `i - 5` stops at `0`. Compared with a
plain `3` it's an `Int`, and `i - 5` can be `-2`.

```rust
let xs = [4, -9, 2];
let n = xs.sum();
(xs.sort(), xs.len().to_int() - 5, n, n.abs(), n.try_to_nat())
// => ([-9, 2, 4], -2, -3, 3, None)
```

`sort_by` asks whether `a` goes first, so its function should be strict, like `<`. With `<=`, items that
are equal come out in reverse order. Lists have no `min` or `max` of their own:
`xs.fold(start, |a, b| a.max(b))` finds the largest item, or `start` if that's larger. For a list that
`contains` doesn't take, write `xs.any(|y| y == x)`.

```rust
let scores = [("ann", 7), ("bob", 9), ("cy", 7)];
let sorted = scores.sort_by(|a, b| a.1 > b.1).map(|p| p.0);
let best = scores.map(|p| p.1).fold(0, |a, b| a.max(b));
(sorted, best, ["x", "y"].enumerate(), [1, 2].flat_map(|n| [n, n * 10]).contains(20))
// => (["bob", "ann", "cy"], 9, [(0, "x"), (1, "y")], true)
```

`parse_nat` and `parse_int` read a number from a string. Both work on every backend for small numbers,
within the limits [what each backend can run](#what-each-backend-can-run) gives.

```rust
("40".parse_nat(), "-12".parse_int())
// => (40, -12)
```

`split` takes a character and `join` a string, so `s.split(c).join(string([c]))` is `s` again.
`trim_ascii` cuts spaces, tabs, line feeds, carriage returns and form feeds, as Rust's does. There is no
`trim`: Rust's also cuts the vertical tab, the no-break space and the rest of Unicode's white space.

```rust
let words = " pear,fig,,figs ".trim_ascii().split(',');
(words, words.sort().join("-"), words.filter(|w| w.starts_with("fig")))
// => (["pear", "fig", "", "figs"], "-fig-figs-pear", ["fig", "figs"])
```

You can call your own functions as methods too: `x.f(y)` is `f(x, y)`.

```rust
fn double(x) { x * 2 }

let words = ["one", "three"];
(words.map(|w| w.len()).sum(), string(chars("abc").reverse()), 4.double())
// => (8, "cba", 8)
```

`x.name(…)` calls whatever `name` is in scope before it looks for a method, and that includes variables. With a
variable called `max`, `max.max(x)` is an error, so give the variable another name.

Some methods have more than one version: lists and strings both have `len`, and `Int` and `Nat` both
have `to_string`. The type has to be known where you call one, and where you read a struct field or a
tuple part. So `fn show(n) { n.to_string() }` needs `n: Int` or `n: Nat`. Bound with `let`,
`|xs| xs.len()` needs an annotation on `xs`, and `|p| p.0` needs one on `p`. Passed to `xs.map`, they
don't, because the list gives the type.

A few go ahead without the type. `x.map(f)` is then the list's, so `fn next(o) { o.map(|x| x + 1) }` needs
`o: Option<Int>` to take an `Option`. `a.min(b)`, `a.max(b)`, `xs.sum()` and `xs.sort()` are on numbers,
which are `Int`s if nothing makes them `Nat`s, as with `a + b`, so `fn f(xs) { xs.sort() }` needs
`xs: List<String>` to sort strings. `xs.contains(x)` goes by the type of `x`, or is on a list of numbers if
that isn't known either. What a function further down the program returns isn't known yet either, unless
you write it: `names().sort()` sorts strings if `names` is above it or starts `fn names() -> List<String>`.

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

A pattern can be a literal, such as `"hi"` or `-1`, a range, a name, `_`, a tuple, a list, an enum
variant, a struct, or several of these nested. `..` stands for the rest of a list or for the fields a
struct pattern leaves out, and has to come last. The compiler rejects a `match` that misses a case and
names a value it misses. It warns about an arm that can never be taken.

A range matches a number or a character between two literals: `0..=9` includes the `9` and `0..9` stops
before it. Both ends are written, so there is no `5..` as in Rust, and a range with nothing in it is an
error. `name @ pattern` binds the whole value to `name` when the pattern matches. `@` binds tighter than
`|`, so alternatives under a name go in parentheses.

```rust
fn size(n: Nat) {
    match n {
        0 => 0,
        small @ 1..=9 => small,
        big @ (10 | 20) => big + 1,
        _ => 60,
    }
}

fn kind(c) {
    match c {
        'a'..='z' | 'A'..='Z' => "letter",
        '0'..='9' => "digit",
        _ => "other",
    }
}

let whole @ (a, b) = (size(7), size(20));
(whole, a + b, kind('q'), kind('7'))
// => ((7, 21), 28, "letter", "digit")
```

Ranges can cover every `Int` or every `Nat` between them, so a `match` can do without a `_`:

```rust
fn sign(n: Int) {
    match n {
        -9223372036854775808..=-1 => -1,
        0 => 0,
        1..=9223372036854775807 => 1,
    }
}

(sign(-7), sign(0), sign(9))
// => (-1, 0, 1)
```

The check reads the patterns and not the type, so a `match` with `0..=9223372036854775807` alone, which
leaves out part of either type, is told that `_` isn't covered and not which number. Ranges never cover
`Char`, because `char(n)` makes a character of any number, also one past the last code point.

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

`let pattern = value else { … };` takes the value apart when the pattern fits, and its names last for the
rest of the block. When it doesn't fit, the `else` block runs. It can't see those names, and it has to leave
on every path, with `return`, `break`, `continue`, `panic` or a `loop` that never ends. It can't end in a
value, so `else { return 0; 5 }` and `else { 1 + return 0 }` are errors. Nor, after an exit, can it end in a
`while`, a `for` or an `if` with no `else`, though a `;` after that `if` makes it fine. Where it leaves by a
`match`, every arm has to leave, one that is never reached too.

```rust
fn first_pair_sum(pairs) {
    let mut total = 0;
    for pair in pairs {
        let (1 | 2, n) = pair else { continue; };
        total += n;
    }
    let true = total > 0 else { return -1; };
    total
}

(first_pair_sum([(1, 5), (3, 9), (2, 6)]), first_pair_sum([(3, 9)]))
// => (11, -1)
```

The pattern can be any that a `match` takes. Alternatives go in parentheses, as `(1 | 2)`, and no other
pattern can have them around the whole of it. It takes no `mut` or type. A value that ends in `}`, such as an
`if` or a `match`, also needs parentheses before the `else`, and so does one joined by `&&` or `||`. A
pattern that always fits gets a warning, since its `else` never runs. Without an `else`, a `let` takes the
same patterns but has to match every value of its type, so `let Option::Some(x) = o;` is an error that names
`Option::None`.

### Enums

An enum's variants can hold values. Enums can take type parameters and refer to themselves. They're
declared at the top level of a program, as structs are, and neither can be named `_`.

```rust
enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }

fn total(t: Tree<Int>) -> Int {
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
method whose type mentions `Option` is an error. `map` changes the value inside, and `and_then` is for a
function that gives back an `Option` itself.

```rust
let found = [4, 5, 6].find(|x| x > 4);
let next = found.map(|x| x + 1);
(next, found.and_then(|x| [1, 2].get(x.to_nat())), [1, 2].get(5).unwrap_or(0))
// => (Some(6), None, 0)
```

`o?` is the value inside an `Option::Some`. When `o` is `Option::None`, it leaves the nearest function or
closure with `Option::None` instead, so that function or closure has to give an `Option`. Anything to its
left has already run. `?` goes after a value as a field or a method call does: `xs.first()?.abs()` calls
`abs` on the number inside, and `-o?` is `-(o?)`. Your own `Option` works with `?` when it has the
library's shape.

```rust
fn add_ends(xs: List<Int>) -> Option<Int> {
    Option::Some(xs.first()? + xs.last()?)
}
(add_ends([3, 4, 5]), add_ends([]))
// => (Some(8), None)
```

### Structs

```rust
struct Point { x: Int, y: Int }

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
struct Point { x: Int, y: Int }

fn norm2(Point { x, y }: Point) -> Int { x * x + y * y }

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
struct Point { x: Int, y: Int }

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
fn at(xs: List<Int>, i: Nat) -> Int {
    match xs.get(i) {
        Option::Some(x) => x,
        Option::None => { let _ = panic("past the end"); }
    }
}
at([4, 5], 1)
// => 5
```

## rxC

rxC has the types `int`, `nat`, `char`, `bool`, `list<T>`, `struct` and `enum`, and `typedef` names
any of them. The answer is what `main` returns.

```c
enum kind { SQUARE, RECT };
struct shape { enum kind kind; int w; int h; };

int area(struct shape s) {
    switch (s.kind) {
    case SQUARE: return s.w * s.w;
    case RECT: return s.w * s.h;
    }
    return 0;
}

int main() {
    list<struct shape> shapes = {
        {.kind = SQUARE, .w = 3, .h = 0},
        {.kind = RECT, .w = 2, .h = 5}
    };
    int total = 0;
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
and string literals (`"hi"`, with adjacent literals joined) work in expressions. A `case` label is a
number, a character or an enumerator, and an enumerator's value is a number or a character. The numbers
can be negative.

`int` and `nat` are redextape's [`Int` and `Nat`](#types), with the same arithmetic: `int` is signed,
and `3 - 5` is `-2`, while a `nat` stops at `0`. An `int` that overflows stops the program. The two
don't mix without a cast: `(int)n` makes a `nat` an `int`, and `(nat)i` makes an `int` a `nat`. A
cast stops the program when the number doesn't fit, such as `(nat)i` when `i` is negative. There are
no other casts, not even to a `typedef` name: after `typedef nat u64;`, write `(nat)i`, not `(u64)i`.

```c
enum sign { MINUS = -1, ZERO, PLUS };

enum sign sign_of(int x) {
    switch (x) {
    case 0: return ZERO;
    case -1: return MINUS;
    default: return x < 0 ? MINUS : PLUS;
    }
}

list<int> main() {
    nat n = 3;
    return {(int)n - 5, (int)(n - 5), -7 / 2, -7 % 2, sign_of(-4)};
}
// => {-2, 0, -3, -1, -1}
```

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
`int a = 1, b = a + 2;`.

Where it differs from C:

- There are no pointers, arrays, `void`, global variables, prototypes or `#include`. A function can
  call one written below it.
- `int` is 64 bits wide, and `nat` takes the place of the unsigned types. There's no `short`, `long`,
  `signed`, `unsigned`, `float` or `double`.
- `char` is another name for `int` and doesn't wrap (`'a'` is `97`, `c - '0'` needs no cast, and
  `char c = 300;` holds `300`). A string literal has type `list<char>` with no terminating zero, so
  `"hi"` prints as `{104, 105}`; only ASCII characters and C's simple escapes are supported (no
  `\0`, octal, hex or Unicode escapes).
- A variable needs a value when it's declared, also each one in `int a = 1, b = 2;`, and a struct
  initializer names every member: `{.x = 1, .y = 2}`.
- A variable can be declared again in the same block or declaration, which C refuses, and the later one
  wins: after `int a = 1, a = 2;`, `a` is `2`. A function's parameters need different names, as in C.
- A `typedef` is declared at the top level and names one type, which can't be a pointer, an array or
  a function type. A function can use one declared below it. Its name can't be used again for a
  variable, function or enumerator, or be the tag of another `struct` or `enum`.
- Structs are copied when you assign or pass them, and can't be compared with `==` or `!=`.
- A condition has to be a `bool`, so write `n != 0` and not `n`.
- `case` labels can share a section, but a section can't fall through into the next. End it with
  `break;` or `return`.
- An `enum` is a set of named `int` constants.

### Standard library

rxC provides these library functions by name; a program's own function or local variable of the same
name wins. The numbers they take and return are `int`s, so cast a `nat` before you pass it to one:

| Function | What it gives |
|---|---|
| `length(xs)` | the number of items in `xs` |
| `reverse(xs)` | the items of `xs` in the opposite order |
| `append(xs, ys)` | the items of `xs`, then those of `ys` |
| `sum(xs)` | the total of the `int`s in `xs` |
| `strlen(s)` | the number of characters in the string `s` (`list<char>`) |
| `min(a, b)` | the smaller of `a` and `b` |
| `max(a, b)` | the larger of `a` and `b` |
| `take(xs, n)` | the first `n` items of `xs`, or all of them if it has fewer |
| `skip(xs, n)` | the items of `xs` after the first `n`, or `{}` if it has no more |
| `nth(xs, i)` | the item of `xs` at index `i`, counting from 0; a negative index, or one past the end, stops the program |
| `strcat(a, b)` | the string `a`, then the string `b`, as a new string |
| `strcmp(a, b)` | `-1` when the string `a` comes before `b`, `1` when it comes after, and `0` when they're equal |

```c
int digit(char c) {
    return c >= '0' && c <= '9' ? c - '0' : 0;
}

list<int> main() {
    list<char> s = "4" "2";
    int n = 0;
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
list<int> main() {
    list<int> xs = {5, 8, 3, 9};
    list<char> s = strcat("ab", "c");
    return append(take(xs, 2), {nth(xs, 2), length(skip(xs, 1)), min(-4, 7), max(-4, 7), strcmp(s, "b")});
}
// => {5, 8, 3, 3, -4, 7, -1}
```

## rxML

In rxML, the answer is the value of `main`, which comes last.

```ocaml
type shape =
  | Square of int
  | Rect of int * int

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

It has `let` (including `let (a, b) = ...` and `let { x; y } = ...`), `let rec` with `and`, `fun`,
`function`, `if`, `match` with guards and `|` patterns, lists with `::`, tuples written in
parentheses (type `int * bool`, with `fst` and `snd`), strings (`"hi"`, joined with `^`, converted
with `chars` and `string`), characters (`'a'`, converted with `code` and `char`; write `\u{0}` for
NUL), and `type` declarations that can take parameters (`'a`) and refer to each other with `and`.
Numbers have `+`, `-`, `*`, `/` and `mod`. Equality is `=` and `<>`, including on tuples and variant
types whose fields hold no functions; `<`, `<=`, `>`, `>=` order numbers, characters and strings.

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

A number is an `int`, or a `nat` where the code around it needs one. They are redextape's
[`Int` and `Nat`](#types), with the same arithmetic: `3 - 5` is `-2` on `int`s and `0` on `nat`s, and
an `int` that overflows stops the program. `int n` makes a `nat` an `int`, and `nat i` makes an `int`
a `nat`. Either stops the program when the number doesn't fit, such as `nat i` when `i` is negative.

Lengths, indices and counts in the `List` and `String` functions are `int`s, as in OCaml, so
`List.length [1; 2] - 5` is `-3`. If your index or count is a `nat`, write `int n`. `code` gives a
`nat`, and `char` takes one.

`-` before a value negates it, and binds as OCaml's does: looser than a call and tighter than `*`. So
`-f x` is `-(f x)`, and a negative argument needs parentheses: `f (-3)` calls `f`, while `f -3` takes
3 away from `f`. `Some (-1)` needs them too. A pattern can be a negative number.

```ocaml
let double x = x * 2

let sign n =
  match n with
  | 0 -> "zero"
  | -1 -> "minus one"
  | n -> if n < 0 then "negative" else "positive"

let main =
  let n : nat = 3 in
  (double (-3), -double 3, double 5 - 3, n - 5, -7 / 2, -7 mod 2, sign (-1))
(* => (-6, -6, 7, 0, -3, -1, "minus one") *)
```

A record type names its fields, `type point = { x : int; y : int }`, and takes parameters as a
variant type does, `type 'a box = { value : 'a }`. `{ x = 1; y = 2 }` builds one, its fields in any
order, `{ x; y }` takes each field's value from the variable of the same name, and
`{ p with x = 3 }` copies `p` with the fields written replaced, `p` first and then each field in the
order written. `p.x` reads a field and binds tighter than application, so `f p.x` passes `p.x`. A
field name belongs to one record type in a program, which is how `fun p -> p.x` knows the type of
`p` without an annotation; that type is declared above any literal, pattern or read that names the
field. Records compare with `=` and `<>` when their fields hold no functions, and print with their
fields in the order the type declares them.

```ocaml
type point = { x : int; y : int }

let move p dx = { p with x = p.x + dx }

let main =
  let y = 2 in
  let p = move { x = 1; y } 5 in
  let q = { y = 7; x = 0 } in
  (p, p.x * p.y, List.map (fun r -> r.y) [p; q], q)
(* => ({ x = 6; y = 2 }, 12, [2; 7], { x = 0; y = 7 }) *)
```

A record pattern takes one apart, wherever a pattern can stand: in a `match` or `function` arm, a
parameter, or `let { x; y } = p`. `{ x; y = q }` binds `x` to the field of that name and matches the
field `y` against the pattern `q`. The fields come in any order, and those you leave out can hold
anything, with or without a final `_`, as in `{ x; _ }`. The pattern names at least one field, and that
gives its type, so `fun { x; _ } -> x` needs no annotation. To annotate a parameter anyway, write
`({ x; y } : point)`.

```ocaml
type point = { x : int; y : int }
type line = { from : point; till : point }

let width { from = { x = a; _ }; till = { x = b; _ } } = b - a

let place = function
  | { x = 0; y = 0 } -> "origin"
  | { x = 0; _ } -> "y axis"
  | { x; y } when x = y -> "diagonal"
  | _ -> "plane"

let main =
  let l = { from = { x = 0; y = 3 }; till = { x = 4; y = 4 } } in
  let { from; till } = l in
  (width l, place from, place till)
(* => (4, "y axis", "diagonal") *)
```

`type pair = int * int` is an abbreviation: `pair` is another name for `int * int` wherever a type is
written, and an answer or an error shows `int * int`. It can stand for any type declared above it, and
for the others in its own `and` group in any order. A variant or a record can hold itself through one,
as `tree` does below, but an abbreviation can't stand for itself. It takes no type parameters, and its
type is written in full, without `_`. Types that double at each step are refused once one is too large.

`(e : t)` says that `e` has type `t`, always in parentheses. `t` can hold `_` for a part to be worked
out, and `(a, b : t)` annotates the pair. It is one way to have a number read as a `nat`, but it converts
nothing: where `i` is an `int`, write `nat i`, not `(i : nat)`.

```ocaml
type tree = Node of int * kids and kids = tree list
type pair = int * int

let rec size (t : tree) = match t with Node (_, ks) -> 1 + total ks
and total (ks : kids) = match ks with [] -> 0 | k :: rest -> size k + total rest

let flip ((a, b) : pair) : pair = (b, a)

let main = (size (Node (1, [Node (2, []); Node (3, [])])), flip (1, 2), (3 - 5 : nat), ([] : _ list) = [1])
(* => (3, (2, 1), 0, false) *)
```

A pattern can name the whole value it matches with `as`: `first :: _ as kept` matches a list of at
least one item and names the list `kept`. As in OCaml, `as` is the loosest part of a pattern, below
`|`, `,` and `::`, and names all that is written before it: `1 | 2 as n` names whichever alternative
matched, and `(x, _ as p)` names the pair. What it names goes on as the first part of a later `,` or
`|`, so `(_ as a, 1)` names the first part; parentheses name any one part, `(1, (_ as b))`, or a
constructor's payload, `Some (h :: _ as xs)`. A parameter, and a `let` that takes its value apart, take
an `as` only in parentheses and only around a name, `_`, a tuple or a record: `let f (x as y)`,
`fun ((a, b) as p) ->`, `let (a, b as p) = e` and `let ({ x; _ } as p) = e` each name the whole
value. A `match` or `function` arm takes an `as` around any pattern. The tail of a `::` pattern stays
a name, `_` or a list pattern, so `h :: (t as r)` is refused. `x |> f` passes `x` to `f`, so a chain
reads left to right in the order it runs; `f @@ x` is `f x` reaching as far right as it can, which
saves parentheses around a long argument. `|>` groups with the comparisons and `@@` with `^`.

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

It has no `()`, `ref`, `mutable` fields, `open` or user-defined modules.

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
| `List.nth xs n` | the item at index `n` (from `0`); a negative index, or one past the end, stops the program |
| `List.nth_opt xs n` | `Some` of the item at index `n`, or `None` when it's negative or past the end |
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
| `String.make n c` | `n` copies of the character `c`; a negative `n` stops the program |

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

### The interpreter

On a source file, `redextape run` uses the interpreter unless
[`--backend`](../crates/redextape-cli/README.md#run) names another backend. The site doesn't use the
interpreter. Two limits stop a run, and no setting raises them:

- A run stops after 5,000,000 steps, so a loop that never ends stops there, and so does a very long one.
- A run stops when its work nests more than 700 levels deep. A function that calls itself takes a few levels
  each time: with `fn count(n) { if n == 0 { 0 } else { 1 + count(n - 1) } }`, `count(200)` is `200` and
  `count(300)` stops, where `--backend native` and `--backend tm` run both. Some library functions, such as
  `len` and `map`, call themselves too, so a list of a few hundred items can be too long for them. A loop
  doesn't nest, however often it goes round.

Code that looks flat can nest too. Each element of a list literal, each statement or `fn` in a block or at
the top level, each number in a chain of `+`, each call in a chain of method calls, each character of a
string literal and each arm a `match` tries is a level. Native code and the Turing machine allow
[even fewer of these](../crates/redextape-cli/README.md#a-program-that-nests-too-deep-has-no-lowering), so
neither `--backend native` nor `--backend tm` helps here.

### λ

- A `Nat` above 2,998 written in the program is refused, because its Church numeral is too deep for
  the reducer. So is a character with a code point above that, such as `'€'`. An `Int` carries its sign
  as well, so its limit is 2,996 on either side of zero. A range pattern that starts at its type's smallest
  number, or ends with `..=` at its largest, is not refused for that end, since every value passes it. A
  number that `parse_nat` or `parse_int` reads has to be somewhat smaller than these limits, or the run
  stops.
- Some programs with `let mut` have no λ-term. The common case is a closure that uses a `let mut`
  variable from outside itself.
- An rxC `for` loop is refused when its first or last clause calls a function, divides by something
  that could be zero, casts between `int` and `nat`, or does arithmetic on an `int`, which could
  overflow. `i++` is arithmetic, so give the loop a `nat` counter, or write a `while`.
- Normal order only works out what the answer needs, so the λ-calculus works out each statement's value
  before it goes on, and stops where the interpreter reports an error: `let x = 1 / 0; 3` has no answer
  in either. It can still skip an error the answer doesn't need:
  - an argument the function never reads, as in `fn k(x, y) { x } k(5, 1 / 0)`;
  - part of a calculation the result doesn't depend on, as in `(1, head([])).0`, or `z * head([])` where
    `z` is a `Nat` of `0`. `Int` arithmetic reads both numbers, so `0 * head([])` on `Int`s does stop;
  - a value that is a function, or whose type the function leaves open, such as a `T` parameter's;
  - whatever lies past the first 64 parts of a value's type, counting the type itself, such as the last
    field of a struct that has 64;
  - the value at the end of a block statement that changes a variable from outside itself, as in
    `{ x = 1; head([]) };`, or that reads one and has a `let mut` of its own; a call statement whose
    argument is such a block; and everything after a `fn` in such a block or in a loop's body;
  - an `Int` that overflows, where the answer only tests it: the λ-calculus's numbers have no 64-bit
    range. With `fn sq(a: Int) -> Int { a * a }`, the program `sq(sq(sq(sq(sq(sq(2)))))) > 5` is `true`
    here and `integer overflow` in the interpreter;
  - a statement that can `return`, `break` or `continue`, as in
    `if n > 5 { return 1; } else { head([]) };`.
- A loop that never ends is no error. When nothing reads what such a loop changes, and nothing in it or
  around it can fault, the λ-calculus can give the answer after it: `let mut x = 0; while true { x = 1; } 3`
  is `3`. A loop whose test can fault does run, so `while head([]) { } 3` has no answer in either.
- Working out a value the answer doesn't need costs steps. A list of 200 numbers, each built by counting
  down, stops at the λ-calculus's limits even when only its head is read, and so does an unread call that
  returns a large number, such as `sq(60)` where `fn sq(n) { n * n }`.

### Turing machine

- A first visit to the site opens on the symbolic machine, which keeps a whole number in each cell, so it
  has no field to outgrow. A TM view's ⋯ menu switches to unary or binary. On the command line binary is
  the default, and [`--encoding symbolic`](../crates/redextape-cli/README.md#run) picks the
  symbolic machine.
- In unary and binary, numbers have to fit a tape field, which is 64 cells at most. In unary that's a
  `Nat` up to 63, so even the string `"hi"` is too big. An `Int` is stored as its place in the order 0,
  -1, 1, -2, 2 and so on, so in unary it runs from -32 to 31. Binary holds far larger numbers.
- In unary and binary, `parse_nat` and `parse_int` take many steps. Without
  [`-O`](../crates/redextape-cli/README.md#run), a few short `parse_int` calls in one program can pass
  the step limit in unary, and one long number can in binary. `-O` cuts the steps, but the longest
  numbers can still pass it.
- In unary and binary, the machine's own heap addresses have to fit a field too, so a long list can be
  too big in unary.
- A builtin such as `head` can't be used as a value: `let f = head; f([1])` is `1` in the interpreter and refused
  here. Write `let f = |xs| head(xs); f([1])` instead.

### λ and the Turing machine

- Neither can report an error such as a division by zero or a `panic`. A run that reaches one goes on
  until it hits a limit, and its message isn't shown. An `Int` that overflows is the exception on the
  Turing machine, which stops because the number doesn't fit.
- A run stops at a step limit, and on the site you can carry on past it. A λ-term that nests too deep
  stops for good. Division is slow in the λ-calculus, and even a small one can reach either limit.

### Native code

[`--backend native`](../crates/redextape-cli/README.md#run) runs a program as machine code, on the command
line only, and [`--lang exe`](../crates/redextape-cli/README.md#executables) makes an executable of it. Both
report an error such as a division by zero with the interpreter's message. On the site, the asm view
steps through x86-64 machine code and the clif view through the Cranelift IR it is made from, with limits of
their own. A native run and an executable share the limits below, and no setting raises them:

- Calls can nest up to 100,000 deep, so `count(5000)`, with the interpreter's `count` above, is `5000`. The limit can be
  lower when any function in the program, or its top-level code, is long: many variables, a long calculation, or
  a long list or string literal.
- A run stops when its loops have gone round more than 5,000,000 times in all. With
  [`-O2`](../crates/redextape-cli/README.md#run), a function that ends by calling itself is a loop too, and
  no longer nests.
- A run stops when it needs more than 5,000,000 heap cells. Each item in a list, part of a tuple or
  struct, and character of a string takes one. An enum value takes one more than it has parts, and a closure
  one more than the variables it captures. None is given back.
- Nothing limits how many calls a run makes if they return, so a function that calls itself twice can run for
  as long as that takes. With `fn f(n) { if n == 0 { 1 } else { f(n - 1) + f(n - 1) } }`, `f(24)` is `16777216`
  here and stops the interpreter at its step limit, and `f(90)` would not end in a lifetime.
- As on the Turing machine, a [builtin used as a value](#turing-machine) is refused, and so is code that
  [nests too deep](../crates/redextape-cli/README.md#a-program-that-nests-too-deep-has-no-lowering).
