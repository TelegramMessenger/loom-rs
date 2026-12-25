<!-- verified=68e82b7 sources=compiler/src/lexer.rs compiler/src/parser.rs compiler/src/codegen/mod.rs compiler/src/codegen/views.rs compiler/src/codegen/exprs.rs compiler/src/codegen/pixels.rs page/src/view.rs page/src/motion.rs page/src/keys.rs page/src/layout.rs engine/src/page.rs include/loom.h docs/INTERFACE.md -->
# Pages

What a `.loom` page is made of, from its first line to its root view, and the syntax every part shares: comments, names, numbers, strings, lists, records and lengths in pixels. Read it before your first page, and come back to it for the rules of a literal.

## A page

```loom
title "Notifications"
meta structuralAnimation = 0.2

import format

type Chat { id: int, name: string, muted: bool }

state chats: [Chat] = [["id": 1, "name": "Family", "muted": false]]
state cacheSize = 1536

func label(chat: Chat) -> string = chat.muted ? "\(chat.name), muted" : chat.name

on mute(id) {
    let i = findIndex(chats, c => c.id == id)
    chats[i].muted = true
}

component Row(chat: Chat) {
    HStack {
        Text(label(chat))
        Spacer()
        Button("Mute") { emit("mute", chat.id) }
    }.padding(12)
}

VStack(alignment: .leading, spacing: 8) {
    for chat in slice(chats, 0, 20) key chat.id {
        Row(chat: chat)
    }
    Text("Cache: \(format.fileSize(cacheSize))")
    Spacer()
}
```

## What a page is made of

A page is a list of declarations followed by its root views. The declarations can come in any order, and each name is known in the whole page, before and after its declaration. This is the usual order:

| Declaration | What it does | More |
| --- | --- | --- |
| `title "…"` | Names the page in its contract. | [Contract](../contract.md) |
| `meta key = value` | Says something about the page to the engine or the app. | [`meta`](#meta) |
| `import name` | Lets the page call a library: one of Loom's or one of the app's. | [Components and modules](components.md#libraries) |
| `import name from "./file.loom"` | Takes components, functions, types and constants from another file. | [Components and modules](components.md#modules) |
| `type Name { field: type, … }` | Declares the fields of a record. | [Expressions](expressions.md#records-and-their-types) |
| `enum Name { case, … }` | Declares a set of cases. | [Expressions](expressions.md#enums) |
| `state name = value` | A state: a value the page keeps, the app can set, and actions change. | [State](state.md#states) |
| `let name = value`, `var name = value` | At the top of a page, a state too. | [State](state.md#states) |
| `func name(…) = …`, `func name(…) { … }` | A function: pure, or an action. | [State](state.md#functions) |
| `on name(…) { … }` | A handler: an action that runs when the page, the app or the engine sends `name`. | [State](state.md#handlers) |
| `component Name(…) { … }` | A view of the page's own, made of other views. | [Components and modules](components.md) |
| Views | Everything else: the page's root views. | [The root view](#the-root-view) |

A name is declared once of each kind: a second `state`, `func`, `on` handler or `component` with the same name doesn't compile.

## `title`

`title "Notifications"` names the page. The string is a constant, with no interpolation. The name goes into the page's [contract](../contract.md); the engine doesn't use it.

## `meta`

`meta key = value` tells the engine or the app something about the page. The value is a constant, worked out when the page compiles: a number, a string, a boolean, a list or a record. Each key appears once.

The app reads any key it likes with `loom_page_meta`. The engine reads two:

| Key | Value | What it does |
| --- | --- | --- |
| `structuralAnimation` | Seconds, default 0 | When an update adds, removes or moves items and isn't animated otherwise, what moves animates for this long, easing out. 0 turns it off. |
| `takesTab` | `true` or `false`, default `false` | With `true`, the page's `on key` handler gets Tab. Without it, Tab moves the keyboard from item to item. [Input](input.md) |

## The root view

What follows the declarations is the page's root view. A page needs at least one view; a page with none is a module, and compiling it on its own fails with `no views`.

- **Several root views are stacked** in a `VStack`, as if the page had written one around them.
- **The root view fills the view.** It is as wide and as tall as the size the app gives the view. When the app gives no limit for a side, the root takes the size it measures on that side.
- **An `if`, a `for`, a `Group` or a component at the top has no frame of its own.** The page is laid out as if its views were written there: the one view of a branch or a `Group` fills the view, and several are stacked in a `VStack`. An `if` beside a view counts as a second one, also while it shows nothing, unless its condition never changes, as in `if false`. A `for` is always stacked, with one row too.
- **The views of a branch come and leave by themselves**, each with its own `.transition`, whether one or several.
- **A `ScrollView` scrolls at the top only as the one view.** With another view or an `if` beside it, it is in a `VStack`, where it is as tall as its content. Give it `.frame(maxHeight: .infinity)` there.
- **A stack places what it holds in the middle** of the space it has. So a root `VStack` shorter than the view is centred. End it with `Spacer()` to put its content at the top, or use a `ScrollView`.

```loom
VStack(alignment: .leading, spacing: 12) {
    Text("Settings").font(.title)
    Text("Everything below the title starts at the top.")
    Spacer()
}.padding(16)
```

Here the `VStack` and the `ScrollView` each fill the view while they are shown:

```loom
state names = ["Ann", "Bo", "Cy"]

if count(names) == 0 {
    VStack { Text("Nobody here") }
} else {
    ScrollView {
        List {
            for name in names key name { Text(name).padding(8) }
        }
    }
}
```

## View blocks

The `{ … }` after a view holds the views inside it. Besides views, a view block takes:

| Form | What it does |
| --- | --- |
| `if condition { … } else if other { … } else { … }` | Shows the views of the first branch whose condition is true |
| `for item in list key item.id { … }` | Repeats the views for each item. `for item, i in list` also names the index. [Lists](lists.md) |
| `let name = value` | Names a value for the views after it in the same block. [State](state.md#what-re-evaluates) |

```loom
state names = ["Ann", "Bo", "Cy"]

VStack(spacing: 4) {
    let total = count(names)
    if total == 0 {
        Text("Nobody")
    } else if total == 1 {
        Text("One person")
    } else {
        Text("\(total) people")
    }
    for name, i in slice(names, 0, 20) key name {
        Text("\(i + 1). \(name)")
    }
}
```

A view block that holds an action, such as `Button("Save") { … }` or `.onTap { … }`, holds statements instead: [actions](state.md#actions).

## Syntax

### Comments

`// …` runs to the end of the line. `/* … */` can span lines and doesn't nest: the first `*/` ends it. A `/*` that is never closed runs to the end of the file.

### Names

A name starts with a letter or `_`, and goes on with letters, digits and `_`. Letters of every script count. Names are case-sensitive. By habit, views, components, types and enums start with a capital, and everything else with a small letter.

`true`, `false` and `nil` are values. `null` is another name for `nil`.

### Statements and line breaks

A line break and a `;` are both plain space: a declaration, a view or a statement ends where its grammar ends, and the next one can follow on the same line, with or without a `;`.

```loom
state a = 1 state b = 2
VStack { Text("a"); Text("b") }
```

So a line break never ends an expression. A modifier can start the next line, and so can an operator. Here `b` is 3, not 5:

```loom
VStack {
    let a = 5
    let b = a
    -2
    Text("\(b)")
}
```

The second `let` is `let b = a - 2`. Put the `-` on the line it belongs to, or wrap the value in parentheses.

The one place a line break counts is `return` in an action: with nothing after it on the same line, it returns no value.

### Numbers

| Written | Is |
| --- | --- |
| `42`, `1_000` | A whole number. `_` is left out, wherever it is. |
| `2.5`, `0.25` | A number with a fraction. A digit must come before the point: `.5` is not a number. |
| `-3` | `-` applied to 3. |
| `50%` | The string `"50%"`, when what follows is `)`, `,`, `]`, `}`, `;`, a line break or a comment. Elsewhere `%` is the remainder: `5 % 2`. |
| `12px` | A length in pixels, behind the compiler's switch: [pixel lengths](#pixel-lengths). |

There is no exponent and no hexadecimal: `1e3` and `0x10` don't compile. A whole number of 9,000,000,000,000,000 or more is kept as a number with a fraction. How numbers add up and divide is in [expressions](expressions.md#numbers).

### Strings

A string is written between `"`. It can span lines, and the line breaks are part of it.

| Escape | Is |
| --- | --- |
| `\n` | A line break |
| `\t` | A tab |
| `\"` | `"` |
| `\\` | `\` |
| `\(expression)` | The expression's value as text: [interpolation](expressions.md#interpolation) |

Any other character after `\` stands for itself, and the `\` is dropped: `"\u{41}"` is `"u{41}"`. There is no escape for a code point. Write the character itself, which the page's UTF-8 can hold.

```loom
state name = "Ann"
state unread = 3

VStack(spacing: 4) {
    Text("Hello, \(name)")
    Text("\(unread) unread\nin \"Inbox\"")
    Text("Two
lines")
}
```

### Raw strings

`"""` opens a raw string and the next `"""` closes it. Nothing in it is an escape, `\(…)` included. A line break straight after the opening `"""` is left out; every other character is kept, the line break before the closing `"""` too.

```loom
let path = """
M 0 0 L 10 10
"""

Text(path)
```

### Lists

`[a, b, c]` is a list, and `[]` an empty one. The items can be of any kind and can mix. [Expressions](expressions.md#lists)

### Records

`["name": "Ann", "age": 30]` is a record: names with values. `[:]` is an empty record. A key is a string or a name, and a name stands for itself, not for a variable: `[id: 1]` is `["id": 1]`.

`[...base, "done": true]` and `{ ...base, done: true }` are a copy of `base` with fields added or replaced. [Expressions](expressions.md#records)

## Pixel lengths

Pixel lengths are for apps whose pages must work out sizes in whole pixels, as the app's own controls do. They are behind a switch of the compiler: `loom-compile --pixels`, or the flag `LOOM_COMPILE_PIXELS` of `loom_page_compile`. Without the switch, `12px` doesn't compile.

A plain number in a page is in points. The engine rounds every length of a layout to whole pixels at the view's scale: a length of `v` points is `round(|v| × scale − 0.01)` pixels, with its sign, and never 0 unless `v` is 0. So half a pixel rounds down, and a 1-point line never disappears. An app can set its theme's `halves_up`, and then halves round up.

`12px` is 12 points rounded to whole pixels at the view's scale by that rule. It is still a value in points, so layout and the app see nothing new. What it adds is that sums are made of whole pixels: at a scale of 1.5, `3px + 3px` is 4 + 4 = 8 pixels, where `6px` is 9.

<!-- fragment -->
```loom
let gap = 6px
state width: px = 0

VStack(spacing: gap) {
    Text("Title").padding(12px)
    Rect().frame(width: width / 2 > 40px ? round(width / 2) : 40px, height: 1px)
    Rect().frame(width: max(gap * 2, 3px + 3px), height: floor(gap / 3))
}
```

| With lengths | Gives |
| --- | --- |
| A length `+` or `-` a length | A length |
| A length `*` an `int`, or an `int` `*` a length | A length |
| A length `*` any other number | Part of a pixel |
| A length `/` a number | Part of a pixel |
| `floor`, `round` or `ceil` of part of a pixel | A length: whole pixels again |
| A length `/` a length | A number: one pixel count divided by the other |
| A length compared with a length | The pixel counts, compared |
| `min`, `max`, `clamp`, `abs` of lengths | A length |

The compiler knows the unit of every expression, and these don't compile:

| Written | Error |
| --- | --- |
| `12px + 2`, `12px > 10` | A length adds to and compares with lengths only. |
| `.padding(12px / 5)` | Part of a pixel where a length goes: round it. |
| `12px % 5px`, `3 / 2px`, `2px * 2px` | `%` doesn't take lengths, a number doesn't divide by one, and two don't multiply. |
| `w + 2px`, where the compiler doesn't know `w`'s type | Declare it: `state w: px = 0`, or `: number`. |
| `state size = 12px` | A state can't start from a length, whose pixels would stay those of the first scale. |

- **`state width: px = 0`** holds points, as the app sets them. Read as a length, it is rounded at the view's scale, and again when the scale changes.
- **A top-level `let` that names a length**, such as `let gap = 6px`, is not a state: it is read where it is used. So is a module's.
- **What depends on a length runs again when the scale changes.** A page with lengths is first built when the app first gives the view its size, so nothing runs twice when it opens.

## Limits

| What | Limit |
| --- | --- |
| Nesting of views, statements, expressions and types, `? :` included | 128 levels |
| Operators in one expression without parentheses | 128 |
| `.` and `[…]` after one value | 128 |
| Parameters of a `func` or an `on` handler | 16 |
