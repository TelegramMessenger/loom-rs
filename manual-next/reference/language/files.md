# Files and writing

A `.loom` file is UTF-8 text. It holds declarations, in any order, and each is known in the whole file.

## What a file holds

| Written | What it declares |
| --- | --- |
| `import "./parts.loom"` | Everything that another file declares |
| `component Name(…) { … }` | A view of your own, or a [page](components.md) |
| `type Name { … }`, `enum Name { … }` | A [type](values.md#records) |
| `let name = value` | A constant |
| `func name(…) -> type = …` | A [function](actions.md#functions) |
| `extern …` | Something that [the app gives](app.md) |

```loom
type Track { title: string, seconds: int }

let limit = 600

func isLong(track: Track) -> bool = track.seconds > limit

component TrackRow(track: Track) {
    HStack(spacing: 8) {
        Text(track.title)
        if isLong(track) { Text("Long").foreground(.secondary) }
    }
}
```

**A page is a component that the app opens.** If a file has several, it's the one with the name of the file: `Shopping` in `Shopping.loom`, `ChatList` in `chat-list.loom`. If none has it, the build has to name one.

**Two declarations that a file sees can't share a name**, and none can have the name of a [type that comes with the language](types.md). A `let` of a file is a constant: it can use other constants, and no state.

## Compile and look

`loom-compile` turns a page into a `.loomp` file, which the app opens. From the folder of this repository, with Rust installed:

```powershell
cargo run --release -p loom-compile -- --prelude app.loom Shopping.loom
```

| Option | Says |
| --- | --- |
| `--prelude app.loom` | The file that all pages share, with the app's names |
| `--component Shopping` | Which component is the page, when the file has several and none has the file's name |
| `--root pages` | The folder of all pages. A page that imports from `../` needs it. |
| `-o Shopping.loomp` | Where the result goes. Without it, beside the page. |

**The first line of each file is `// converted`**, also of `app.loom`. The samples here leave it out, and the [examples](../../examples/README.md) have it.

A mistake comes with its file, line and column, and with what to write instead.

**To look at a page** on Windows, open it in the test window:

```powershell
cargo run -p loom-windows --bin loom-window -- Shopping.loom
```

It needs Visual Studio's C++ tools and the Windows SDK, and the first build takes minutes. The window shows a page by itself, without an app:

- The file holds one component, and imports nothing.
- There is no shared file. The page declares the names that it uses itself, as in `extern color accent`. The window knows the colors `text` and `accent`.
- Parameters stay empty, so a list from the app has no rows. Give them a [default](components.md#parameters) to see something.
- Nobody answers the page's events and questions.

## Imports

<!--
file parts.loom
-->
```loom
type Person { id: int, name: string }

component Badge(count: int) {
    Text("\(count)").padding(h: 6).background(.accent).cornerRadius(8)
}
```

If this is `parts.loom`, a file beside it can use what it declares:

<!--
shows Ann
shows 3
-->
```loom
import "./parts.loom"

component People {
    state ann = Person(id: 1, name: "Ann")

    HStack(spacing: 8) {
        Text(ann.name)
        Badge(count: 3)
    }
}
```

`import parts from "./parts.loom"` gives the file a name, and everything in it is then `parts.Person` and `parts.Badge(…)`. Use it when two files declare the same name:

<!--
shows 3
-->
```loom
import parts from "./parts.loom"

component Page {
    parts.Badge(count: 3)
}
```

- A path starts with `./` or `../`, uses `/`, and stays inside the folder of the app's pages, which is [`--root`](#compile-and-look).
- Files can't import each other in a circle.
- An import isn't handed on: a file sees what it imports itself.
- The app can give the compiler one shared file, which every page sees without an import. It is the place for the app's colors and for components that all pages use.

## Names

A name starts with a letter or `_`, in any script. **Components, types and enums start with a capital**, and everything else that you declare with a small letter. The cases of an enum may start with either. A capital in the other names is a warning, and the page still compiles. A component, type or enum whose name starts with a small letter is a mistake:

```loom error
component badge(count: int) {
    Text("\(count)")
}
```

```text
The name of a component starts with a capital. Write `Badge`
```

## Lines

**A line break ends a statement**, unless it is inside brackets, or the next line starts with `.`, `?`, `:` or an operator that has a space after it. So modifiers can stand below their view:

```loom
Text("Hello")
    .bold()
    .foreground(.secondary)
```

`;` ends a statement on one line, as in `a = 1; b = 2`.

**Comments** are `// …` to the end of the line, and `/* … */` over several.

## Written values

| Written | Is |
| --- | --- |
| `42`, `1_000` | An `int` |
| `2.5` | A `number` |
| `"Hello"` | A `string` |
| `true`, `false` | A `bool` |
| `nil` | Nothing, for what [may be missing](values.md#nil) |
| `#f80`, `#ff8800`, `#ff880080` | A color. The last two digits of eight say how opaque it is. |
| `12px` | A length in [whole pixels](values.md#lengths) |
| `50%` | Half of what the parent offers. Only `.frame` and `.lineHeight` take it. |
| `[1, 2, 3]` | A list |
| `["a": 1, "b": 2]`, `[:]` | A dictionary, and an empty one |
| `.accent`, `.leading` | One of the names that the place knows: a color, a case, a font |

**In a text**, `\(…)` puts in a text, a number or a `bool`. What may be `nil` needs `??` first, a date [`format.date`](functions.md#written-for-people), and a list a `join`. `\n` is a new line, `\t` a tab, `\"` a quote, `\\` a backslash, and `\u{1F600}` a character by its number. Three quotes start a text in which nothing is special:

<!--
shows 2 of 3
shows C:\new
-->
```loom
let done = 2

Text("\(done) of \(done + 1)")
Text("""C:\new""")
```

## Limits

| What | Most |
| --- | --- |
| Brackets inside brackets, views inside views | 128 |
| Components inside each other | 32 |
| Parameters of a function | 16 |
| The name of a `public func`; the name of an `extern func`, `source` or `action`, with the path of its file | 4,096 bytes |
| A list that a page makes; a text | 100,000 items; 1 MiB |
| All values in one list, record or dictionary, with every field and item inside | 1,048,576 |
| Timers of a page that run at once | 256 |
| Steps of one action | 100,000 |
| Steps of one value that a page works out | 4,000,000 |
| A function that calls itself | 32 deep |

**A page can run into these while it runs.** The last two are [mistakes](#mistakes-while-a-page-runs). This is what happens with the others, and nothing tells you of it, but for the steps:

- **A list or a text:** `range` stops at the limit, and `append` to a state adds nothing more. These give an empty list or text instead of one that is too long, and what was there before is lost: `+`, `insert`, `split`, `join`, `replace`, `upper`, `lower` and `\(…)`, and `append` to a list in a record or in another list, or to a `var`. `padStart` and `padEnd` stop at the limit if every letter takes one byte, as in English, and give an empty text if not.
- **All values in one list, record or dictionary:** a record counts as one, and so does each of its fields. So a list of records with 12 fields is full at 80,659.
  - `append` to a state adds nothing more. `append` to a list in a record or to a `var` gives an empty list, and so do `+`, `insert`, `unique`, `zip` and `chunk`. `groupBy` gives an empty dictionary.
  - A record or a dictionary with 60,000 of them in one list has no room for 60,000 in a second: that one stays as it was. A record or a dictionary that is written with both at once is empty.
  - `map` and `filter` still give a list that is over the limit.
- **Timers:** one more doesn't start.
- **Steps:** the action ends there. What it has changed stays, and the lines after that don't run. The app is told the file and the line of the loop, or of a loop inside it that was running. Each round of a loop takes several steps: a loop with only `count += 1` in it ends after 12,500 rounds. After an `await` they count anew. To work on a long list, use `map` or `filter`: they go through all 100,000 items.

## Mistakes while a page runs

Most mistakes stop the compiler. These show only while the page runs. What they do depends on how the app shows the page: in a view (`LoomView` in the C interface) or in a port (`LoomPort`). The view [`Port`](drawing.md#port) is something else.

| Mistake | In a view | In a port |
| --- | --- | --- |
| An index outside its list | It gives `nil`, or an empty text where a text shows it. A write changes nothing, and an action goes on. The app is told. | It stops |
| A loop that runs out of steps | The action ends there, and the app is told | The same |
| A function that calls itself more than 32 deep | It gives `nil`, and nothing tells you | It stops |
| A value that takes more than 4,000,000 steps | It is `nil`, and nothing tells you | It stops |
| A size that isn't a number (NaN), such as one that the app gives, in `.frame`, `.padding` or `spacing:` | The view has no such size, and nothing tells you | It stops |
| The app's own code, when the app says that it failed | The function gives an empty value | It stops |

**What stops in a port** is the smallest part around the mistake:

- **In an action:** the rest of it doesn't run. What it has changed stays, and so does what the page shows.
- **In a row of a `for`, or in its key:** that row is left out, and the others stay.
- **Anywhere else:** the page shows nothing. Its states stay.

A row or a page comes back by itself when something that it reads changes. An action runs again the next time.

**The app is told** the file and the line, once for each line in a view, and in a port once until the part works again. An action tells once for each line.

`at()`, `first()`, `last()`, a key that a dictionary doesn't have and a division by zero give `nil` in both. That is no mistake and stops nothing, and nothing tells you.
