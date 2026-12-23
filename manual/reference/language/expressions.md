<!-- verified=68e82b7 sources=compiler/src/lexer.rs compiler/src/parser.rs compiler/src/codegen/exprs.rs compiler/src/codegen/types.rs compiler/src/codegen/cps.rs compiler/src/codegen/mod.rs page/src/vm.rs page/src/value.rs page/src/view.rs page/src/awaits.rs page/src/limits.rs -->
# Expressions and types

The values a page works with and how it combines them: types, operators, interpolation, lists and records, lambdas, generic functions, enums, and `await` with its timeouts and failures. Read it when an expression doesn't give what you expect.

## Values

| Kind | Written | Notes |
| --- | --- | --- |
| Text | `"Ann"`, `"""raw"""` | [Strings](pages.md#strings) |
| Whole number | `42`, `-3`, `1_000` | [Numbers](#numbers) |
| Number with a fraction | `2.5` | |
| Boolean | `true`, `false` | |
| Nothing | `nil` | `null` is another name for it |
| List | `[1, 2, 3]`, `[]` | [Lists](#lists) |
| Record | `["name": "Ann"]`, `[:]` | [Records](#records) |

**True and false.** `nil`, `false`, `0`, `""`, an empty list and an empty record are false. Everything else is true. `if`, `!`, `&&`, `||` and `? :` use this rule.

**Nothing fails.** An operation on values of the wrong kind gives `nil` rather than stopping the page: `"a" - 1`, `1 / 0`, `[1, 2][5]` and a field of `nil` are all `nil`. Interpolated, `nil` is empty text.

## Numbers

A number is whole or has a fraction, and the two mix freely.

| Expression | Is | Why |
| --- | --- | --- |
| `7 / 2` | `3.5` | `/` divides exactly |
| `6 / 3` | `2` | a result with no fraction is shown without one |
| `-7 % 3` | `-1` | `%` keeps the sign of the left side |
| `7.5 % 2` | `1.5` | `%` takes fractions too |
| `1 / 0`, `1 % 0` | `nil` | |
| `0.1 + 0.2` | `0.30000000000000004` | fractions are 64-bit binary numbers |
| `9223372036854775807 + 1` | `9.223372036854776e+18` | whole numbers are 64-bit; one that overflows becomes a number with a fraction |
| `1 == 1.0` | `true` | a whole number and a fraction compare exactly |

A string that holds a number is read as that number by `-`, `*`, `/`, `%` and the comparisons: `"4" - 1` is 3. `+` with a string on either side joins text instead: `"4" + 1` is `"41"`. To turn text into a number on purpose, use `parseInt` or `parseDouble` from the [functions](functions.md).

## Operators

From the loosest to the tightest:

| Operators | What they do |
| --- | --- |
| `c ? a : b` | `a` when `c` is true, else `b`. `a ? b : c ? d : e` reads as `a ? b : (c ? d : e)`. |
| `a ?? b` | `a`, unless it is `nil`; then `b`. `false ?? 1` is `false`. |
| `a \|\| b` | `a` when it is true, else `b`: `0 \|\| "none"` is `"none"` |
| `a && b` | `b` when `a` is true, else `a` |
| `==`, `!=` | Equal, not equal |
| `<`, `<=`, `>`, `>=` | Order |
| `+`, `-` | Add, subtract. `+` also joins text and lists. |
| `*`, `/`, `%` | Multiply, divide, remainder |
| `!a`, `-a`, `await a` | Not, minus, [await](#await) |
| `a.f`, `a?.f`, `a[i]`, `a.f(…)` | Field, index, method call |

Operators of one level group from the left: `10 - 2 - 3` is 5. Use parentheses to group otherwise.

- **`&&` and `||` give one of their sides**, not always a boolean. Both sides are worked out every time; that is safe, since nothing fails.
- **`??` is the loosest after `? :`**: `a ?? b + 1` is `a ?? (b + 1)`.
- **`+` on two lists joins them**: `[1, 2] + [3]` is `[1, 2, 3]`. A list plus anything else is `nil`. Text plus anything else is text: `"n = " + 3`.

## Comparisons

- **`==` compares values**, not identity. Lists are equal when their items are equal in order, records when they have the same fields with equal values, in any order.
- **`==` doesn't convert**: `"2" == 2` is `false`. A whole number and a fraction are both numbers, inside a list or a record too: `2 == 2.0` and `[2] == [2.0]` are `true`.
- **`<` and the others compare numbers, and text with text.** Text compares by its UTF-8 bytes: `"B" < "a"`, and `"10" < "9"`. A number and a string that holds a number compare as numbers: `2 < "10"`. Anything else, such as lists or `nil`, gives `false`.

## Fields, indexes and `?.`

| Expression | Is |
| --- | --- |
| `record.name`, `record["name"]` | The field, or `nil` when it is missing |
| `list[0]` | The item, or `nil` for an index that is negative or past the end |
| `text[0]` | The character, as text |
| `list.count`, `list.first`, `list.last`, `list.isEmpty` | The number of items, the first and last item, and whether there is none |
| `text.count`, `text.isEmpty`, `text.upper`, `text.lower` | The number of characters, whether there is none, and the text in capitals or small letters |
| `nil.name`, `nil[0]` | `nil` |

`a?.b` is the same as `a.b`: reading a field of `nil` already gives `nil`. It is there to say that `a` may be `nil`.

`value.function(…)` calls a built-in function with `value` as its first argument: `names.join(", ")` is `join(names, ", ")`. The functions are in [functions](functions.md).

## Interpolation

`"\(expression)"` puts the expression's value into the text. Any expression can go inside, strings with interpolation of their own included.

| Value | Becomes |
| --- | --- |
| `nil` | Nothing |
| `true`, `false` | `true`, `false` |
| `40.0`, `2.5` | `40`, `2.5` |
| `[1, 2]` | `[1, 2]` |
| `["a": 1, "b": [2]]` | `{a: 1, b: [2]}` |

For numbers, dates and sizes in the user's language, use the [`format` library](functions.md). For text the user reads, use the app's strings: [themes, fonts and strings](../../how-to/theme-fonts-and-strings.md).

## Lists

```loom
state names = ["Ann", "Bo"]
state more = ["Cy"]

VStack(spacing: 4) {
    let all = names + more
    Text("\(all.count) people, first \(all.first)")
    Text(join(all, ", "))
    Text("\(all[1]) \(all[9] ?? "nobody")")
}
```

A list is a value: changing a list in a state makes a new one, and nothing else that held the old one changes. A list has at most 100,000 items; a function that would make a longer one gives at most that many.

To change a list in a state, see [assignment](state.md#assignment). To show one, see [lists](lists.md).

## Records

A record holds named fields. `[:]` is an empty record. A key is written as a string or as a name; a name stands for itself: `[id: 1]` is `["id": 1]`.

A spread copies a record and adds or replaces fields. Two forms do the same:

<!-- fragment -->
```loom
[...item, "done": true]
{ ...item, done: true }
```

| Expression | Is |
| --- | --- |
| `{ ...["a": 1, "b": 2], b: 3 }` | `{a: 1, b: 3}` |
| `[...["a": 1], "c": 4]` | `{a: 1, c: 4}` |
| `{ ...a, ...b }` | `a`'s fields, then `b`'s over them |

A spread takes 1 to 16 parts, and can't go into a list: `[1, ...rest]` doesn't compile.

## Types

A type is optional everywhere. Where it is written, the compiler checks the values that go there.

| Type | Holds |
| --- | --- |
| `string` | Text |
| `int` | A whole number |
| `double` | A number. A whole number is also a `double`. |
| `number` | A whole number or one with a fraction |
| `bool` | `true` or `false` |
| `record` | Any record |
| `date` | A record with a `seconds` field, a number |
| `value`, `any` | Anything |
| `fn` | A lambda, as a parameter: [lambdas](#lambdas-and-closures) |
| `px` | A length in pixels: [pixel lengths](pages.md#pixel-lengths) |
| `[T]` | A list of `T` |
| `[K: V]` | A record used as a dictionary: keys `K`, values `V` |
| `T?` | `T` or `nil` |
| `Name` | A `type` or an `enum` of the page. One from a module is `alias.Name`. |

Where types go:

<!-- fragment -->
```loom
state items: [Item] = []
state selected: Item? = nil
func title(item: Item) -> string = item.name
component Row(item: Item, compact: bool = false) { Text(item.name) }
```

`int` doesn't take a fraction: `state i: int = 2.5` doesn't compile. A type without `?` doesn't take `nil`. `cond ? value : nil` fits `T?`.

### Records and their types

```loom
type Message {
    id: string,
    text: string,
    date: int?
}

state messages: [Message] = [["id": "1", "text": "Hello"]]

VStack {
    for m in slice(messages, 0, 50) key m.id {
        Text(m.text)
    }
}
```

`type Name { field: Type, … }` declares the fields of a record. Fields are separated by commas; a type has at least one. Checked against it, a record:

- must have every field whose type isn't optional: `missing field text on Message`;
- may leave out an optional field;
- can't read a field that isn't declared: `unknown field name on Message`;
- must give each field a value of its type, also in an assignment: `expected string, got int`.

The value is still a plain record: the app sets it as one, and it prints as one.

## Enums

```loom
enum Filter { all, unread, archived }

state filter: Filter = .unread

VStack(spacing: 4) {
    Text(filter == .unread ? "Unread only" : "Everything")
    Text("\(Filter.allCases)")
    Text("\(Filter.from("archived") ?? "unknown")")
    Button("All") { filter = .all }
}
```

`enum Name { case, … }` declares a set of cases, with at least one.

| Form | Is |
| --- | --- |
| `Filter.unread` | The case. Its value is the text `"unread"`, so the app sets it as a string. |
| `.unread` | The same, where the type is known: a typed state, a comparison with one, a typed parameter |
| `Filter.allCases` | `["all", "unread", "archived"]` |
| `Filter.from(text)` | The case named `text`, or `nil` when there is none |

An unknown case doesn't compile: `unknown case missing on Filter`.

### Cases with a payload

A case can carry one value of a type: `case(Type)`.

```loom
enum Selection { none, ticket(string), count(int) }

state selection: Selection = Selection.ticket("Review")

VStack(spacing: 4) {
    Text(match(selection, Selection.ticket, name => "Ticket \(name)", "No ticket"))
    Button("Clear") { selection = Selection.none }
    Button("Three") { selection = Selection.count(3) }
}
```

`Selection.ticket("Review")` is a record: `["$enum": "Selection", "$case": "ticket", "$payload": "Review"]`. A case without a payload is still its name as text.

`match(value, Enum.case, payload => expression, fallback)` gives the expression, with the payload named, when `value` is that case, and `fallback` otherwise. It tests one case; nest a second `match` in the fallback to test another. `Enum.from` and `allCases` know only the cases without a payload.

## Lambdas and closures

A lambda is a function written in place: `x => x * 2`, or `(a, b) => a + b` for more than one parameter. It goes:

- **as the last argument of a function that takes one**, such as `map`, `filter`, `sortBy` or `reduce`. Most also give the index: `map(items, (x, i) => …)`. The full list is in [functions](functions.md).
- **in a `let`, as a closure**: `let label = x => "[" + x + "]"`, in a view block or an action, then called as `label(name)` or passed on. It reads the names around it, such as the view's other `let`s.
- **as the argument of a parameter typed `fn`** of the page's own function.

```loom
func applyTwice(x, f: fn) = f(f(x))

state step = 10

VStack(spacing: 4) {
    let add = n => n + step
    Text("\(applyTwice(1, add))")
    Text("\(applyTwice(2, n => n * n))")
    Text("\(map([1, 2, 3], add))")
}
```

A lambda anywhere else doesn't compile: not in a state, not as a function's result, not in a `var`. A closure needs `let`. A `fn` parameter given something other than a lambda: `f expects a closure`.

## Functions with types

<!-- fragment -->
```loom
func title(item: Item, limit: int) -> string = substring(item.name, 0, limit)
```

A parameter may take a type, and so may the result, after `->`. Calls are checked against them: `title(item, "3")` doesn't compile.

A pure function can be generic: its type parameters go in `<…>` after the name, at most 8.

```loom
func firstOr<T>(items: [T], fallback: T) -> T = count(items) > 0 ? items[0] : fallback
func pair<T>(a: T, b: T) -> [T] = [a, b]

VStack {
    Text("\(firstOr(["Ann"], "nobody"))")
    Text("\(pair(1, 2))")
}
```

Each call binds `T` to one type: `pair(1, "x")` doesn't compile, `type parameter T is both int and string`. Action functions can't be generic.

## Await

An action can wait for the app: for an `async` function of a library, for the page's own `async func`, or for `time.sleep`. While it waits, the page goes on: views update, other actions run. When the answer comes, the action goes on where it stopped, with its locals as they were and the states as they are now.

```loom
import time

state status = ""

async func pause(ms) {
    await time.sleep(ms)
    return "waited \(ms) ms"
}

exclusive on load() {
    status = "Loading"
    try {
        let first = await pause(200)
        let both = await all(time.sleep(100), time.sleep(50))
        let fastest = await race(time.sleep(100), time.sleep(50))
        status = "\(first), \(both), \(fastest)"
    } catch err {
        status = "Failed: \(err)"
    }
}

VStack(spacing: 8) {
    Text(status)
    Button("Load") { emit("load") }
}
```

| Form | What it does |
| --- | --- |
| `await lib.f(…)`, `let r = await lib.f(…)` | Waits for one call, and gives its answer |
| `await all(a(…), b(…))` | Waits for 2 to 8 library calls, made at once, and gives their answers as a list, in order |
| `await race(a(…), b(…))` | Waits for the first of 2 to 8 library calls to answer, and gives that answer. The others are cancelled. |
| `await(timeout: 5) lib.f(…)` | Waits at most 5 seconds |
| `let r = await pick(x)` | Runs the page's own action function or `async func`, and gives what it returns |
| `try { … } catch err { … }` | Runs the `catch` block if a wait in the `try` block fails, with the error as `err`. The name may be left out. |
| `exclusive on`, `exclusive: true` | Ignores new runs while one is waiting: [handlers](state.md#handlers) |

Where `await` may go:

- Only in actions: `await is only allowed inside actions`. Not in a view, a pure function, a lambda or a [timer](state.md#timers).
- An `async func` is called with `await`: ``pause is async; call it with `await` ``.
- `all` and `race` take library calls only, such as `time.sleep` or the app's. Put the page's own functions in calls of their own.

### Timeouts and failures

| Case | Timeout |
| --- | --- |
| A call of the app's | 60 seconds |
| A call of the app's declared with `"timeout": null` in its [library manifest](../library-manifest.md) | None: it waits as long as the view lives |
| `time.sleep(ms)` alone | None. `ms` is kept between 0 and 3,600,000, and the answer is `true`. |
| `await(timeout: s)` | `s` seconds, at most 3,600. 0 or less fails at once. `timeout:` is for library calls. |

A wait fails when:

| Error | When |
| --- | --- |
| `"timeout"` | The timeout passed before the answer came |
| `"limit"` | 256 calls are already waiting in the view |
| The app's error | The app answered the call with a failure |

In `all`, the first failure fails the whole wait, and the other calls are cancelled.

A failure inside `try` runs `catch`. A failure outside one ends the action, and the app hears that the call failed. What the action changed before stays changed.

`time.cancelAwaits()` cancels every action that is waiting in the view: none of them goes on.
