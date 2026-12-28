# Types and expressions

Everything has a type, and the compiler knows it. A name that is misspelled, a field that isn't there or a text where a number belongs is a mistake that it tells you, and not something that a user finds.

## Types

| Type | Holds |
| --- | --- |
| `string` | A text |
| `bool` | `true` or `false` |
| `int` | A whole number of 64 bits |
| `number` | A number with a fraction. An `int` can stand wherever a `number` does, but not behind a `$`: the state of a slider starts as `1.0`. |
| `length` | A distance, in points or in pixels |
| `px` | A distance in whole pixels |
| `date` | A moment |
| `color`, `paint`, `curve` | A [color, a paint](drawing.md), a [curve](motion.md#curves) |
| `image`, `font`, `material` | A name [of the app's](app.md#names) |
| `[int]` | A list |
| `[string: int]` | A dictionary. Its keys are always texts. |
| `int?` | An `int` or `nil` |
| `Name` | A `type` or an `enum` |
| `(int) => bool` | A function, for a parameter of a function |

A `state` or a `let` gets the type of its value. Say the type when the value doesn't tell it, as an empty list doesn't:

```loom
state count = 0
state names: [string] = []
state chosen: int? = nil
```

A parameter always says its type.

**Values are copied, never shared.** When you change a list in one state, nothing that was made from it before changes.

## Records

A `type` is a record: several values with names.

<!--
shows Ann, 3
shows Ann, 0
-->
```loom
type Chat { id: int, title: string, photo: string?, unread: int = 0 }

let ann = Chat(id: 1, title: "Ann", unread: 3)
let read = { ...ann, unread: 0 }

Text("\(ann.title), \(ann.unread)")
Text("\(read.title), \(read.unread)")
```

- A record is made by the name of its type, with the name of each field.
- A field with a default may be left out. So may one that may be missing, such as `photo: string?`, which is then `nil`.
- `{ ...ann, unread: 0 }` is a copy of `ann` with another value in one field.

## Enums

An `enum` is one of several cases, and a case can hold a value:

<!--
shows 40%
-->
```loom
enum Download { waiting, running(number), done }

state download: Download = .running(0.4)

switch download {
    case .waiting: Text("Waiting")
    case .running(part): Text("\(round(part * 100))%")
    case .done: Text("Done")
}
```

- `.done` is enough where the type is known. Elsewhere write `Download.done`.
- **A `switch` names every case**, or has an `else:` at the end. `case .waiting, .done:` is for two cases at once.
- `Name.allCases` lists the cases of an enum in which none holds a value.

A case that you forget is a mistake:

```loom error
enum Answer { yes, no, later }

func word(answer: Answer) -> string = switch answer {
    case .yes: "Yes"
    case .no: "No"
}
```

```text
`later` is missing in this `switch`. Write `case .later: …`, or `else: …` for the rest
```

## `nil`

A value whose type ends with `?` may be missing, and then it is `nil`. You can't use it as if it were there:

```loom error
type Chat { title: string, note: string? }

component Row(chat: Chat) {
    Text(chat.note)
}
```

```text
`Text` takes a string, not `string?`, which may be `nil`. Write `chat.note ?? ""`, or take it with
`if let`
```

| Written | Is |
| --- | --- |
| `a ?? b` | `a`, or `b` when `a` is `nil` |
| `a?.field` | The field, or `nil` when `a` is `nil` |
| `a == nil` | Whether it is missing |
| `if let b = a { … } else { … }` | The first part with `b` when `a` is there |
| `if let a { … }` | The same, and the name stays |
| `if let b = a && b > 3 { … }` | The first part when `a` is there and more than 3 |

<!--
shows No note
shows 4 letters
-->
```loom
type Chat { title: string, note: string? }

let ann = Chat(title: "Ann")
let ben = Chat(title: "Ben", note: "Call")

Text(ann.note ?? "No note")
if let note = ben.note { Text("\(note.count()) letters") }
```

`if let` works in views and in actions.

## Lists and dictionaries

<!--
shows 5, 3, 0
shows true
-->
```loom
let sizes = [5, 8, 13]
let ages = ["Ann": 31, "Ben": 28]

Text("\(sizes[0]), \(sizes.count()), \(ages["Cleo"] ?? 0)")
Text("\(sizes.at(7) == nil)")
```

- `list[i]` gives the item at `i`, counted from 0. Use it when you know that it is there, and `list.at(i)`, which may be `nil`, when you don't. An index outside the list is a [mistake](files.md#mistakes-while-a-page-runs).
- `ages["Ann"]` may always be `nil`, since a key can be missing.
- `for key in ages.keys()` goes through a dictionary, in the order of its keys.

[Functions](functions.md) has everything else that a list can do.

## Lengths

Sizes and distances are numbers, in points. A point is one pixel on a screen with a scale of 100%, and two with 200%.

- **`12px`** is 12 points, rounded to whole pixels at the window's scale. Use it for a thin line that must stay sharp.
- **`50%`** is a part of what the parent offers. It stands in `.frame`, and in `.lineHeight`, where it is a part of the text's size.
- Lengths in `px` add up with each other, as in `40px + 2px`, and not with points.
- A negative size in `.frame` is a mistake. Padding and spacing may be negative.

## Operators

From the loosest to the tightest:

| Operators | |
| --- | --- |
| `c ? a : b` | `a` when `c` is true, and `b` otherwise |
| `??` | |
| `\|\|`, then `&&` | Or, and. Both sides are a `bool`. |
| `==` `!=`, then `<` `<=` `>` `>=` | Order is for numbers, texts and dates |
| `+` `-`, then `*` `/` `%` | `+` also joins two texts, or two lists |
| `!a`, `-a` | |
| `a.f`, `a?.f`, `a[i]`, `f(…)` | |

- **A condition is a `bool`.** Write `count > 0` and `!name.isEmpty()`, and not only `count` or `name`.
- **`&&`, `||`, `??` and `? :` work out only the side that they need.** So `i < rows.count() && rows[i].isOn` is safe.
- `==` compares what two values hold, lists and records too. The two have one type.
- `??` beside `&&`, `||` or a comparison needs brackets: `(isMuted ?? false) || isAway`.
- `/` always gives a `number`. `round`, `floor` and `ceil` make an `int` of it.
- Dividing by zero, with `/` or `%`, [gives `nil`](../../instead.md#in-the-language). Don't build a page on it: compare with 0 first.
- `switch` can stand where a value does: each case then gives one, as in the enum's sample above.

**A function can be written after its first argument**: `names.sort().join(", ")` is `join(sort(names), ", ")`.

**A function without a name** is `x => …`, or `(a, b) => …`. Give it to a function that takes one:

<!--
shows Cleo, Ben
-->
```loom
type Person { name: string, age: int }

let people = [Person(name: "Ann", age: 12), Person(name: "Ben", age: 40), Person(name: "Cleo", age: 35)]

Text(people.filter(person => person.age > 17).sortBy(person => person.age).map(person => person.name).join())
```

An expression changes nothing. What changes something is an [action](actions.md).
