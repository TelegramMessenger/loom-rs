# What the app gives

A page reaches the app through what `extern` declares: its functions, its data, its colors and its pictures. The compiler then checks every use. If the app lacks a function that a page uses, the page doesn't open.

## Functions

| Declaration | What it is | Used |
| --- | --- | --- |
| `extern func price(id: int) -> string` | A value, given at once. It changes nothing. | Anywhere |
| `extern source status(id: int) -> string` | A value that changes by itself | After `from`, for [a state](state.md#a-state-that-follows-something) |
| `extern async func search(text: string) -> [string]` | An answer that comes later | With [`await`](time.md#waiting) |
| `extern action copy(text: string)` | Something that the app does | In actions |
| `extern modifier ripple(color: color)` | Something that the app's renderer does to a view | As a modifier |

<!--
delivers "online"
shows Ann is online
tap Copy
tells copy["Ann"]
-->
```loom
extern source status(id: int) -> string
extern action copy(text: string)

component PersonPage(id: int) {
    state now = "" from status(id)

    VStack(spacing: 8) {
        Text("Ann is \(now)")
        Button("Copy").onTap { copy("Ann") }
    }
}
```

**When the app's code for an `extern func` fails**, the app is told, and it decides whether the page goes on. In a port it can also [stop what called](files.md#mistakes-while-a-page-runs). If the page goes on, the function gives the empty value of its type: `""`, 0, `false` or an empty list. That is a real value too, so `.opacity(level())` hides the view after a failure. Where that matters, let the function give a `T?`, and say with `??` what shows then:

<!--
shows Playing
-->
```loom
extern func level() -> number?

Text("Playing").opacity(level() ?? 1)
```

**`extern library` gives a group a name**:

<!--
tap Play
tells music.play[true]
-->
```loom
extern library music {
    source position() -> number
    async func lyrics(title: string) -> [string]
    action play(isOn: bool)
}

component Player {
    state at = 0.0 from music.position()

    VStack {
        Progress(at)
        Button("Play").onTap { music.play(true) }
    }
}
```

- A name of the language, such as `find` or `count`, can't be declared again. A library solves that: `chats.find(…)`.
- What an action asks of the app runs when the action is over. It never comes back into the middle of it.
- A page can't open a file, copy a text or show another page by itself. It asks the app, with an action or an [event](actions.md#events-of-the-page).

## Names

The app's colors, fonts, pictures, materials and texts are names. Declare them in one file, and give it to the compiler for [all pages](../loom-compile.md):

```loom
extern color accent, danger
extern font title, body
extern image send
extern material panel
extern string Send, Files

HStack(spacing: 8) {
    Image(.send).frame(width: 16, height: 16)
    Text(l10n("Send")).font(.title).foreground(.danger)
}
```

**A name that no `extern` declares is a mistake**, so a misspelled one doesn't pass:

```loom error
Text("Late").foreground(.acent)
```

```text
There is no color `.acent`. Write `.accent`
```

**Nothing compares this file with the app**, so change both together. A color that is declared and that the app doesn't give is no color: a background isn't drawn, and a text takes `text`. Only texts are checked, in [a C# app that lists them](../../how-to/embed-from-csharp.md#texts-in-the-users-language).

Each kind of name is a type, for a parameter or a field:

<!--
shows Favorites
draws star
-->
```loom
component IconRow(icon: image, title: string, color: color = .text) {
    HStack(spacing: 8) {
        Image(icon).frame(width: 16, height: 16)
        Text(title).foreground(color)
    }
}

component Page {
    IconRow(icon: .star, title: "Favorites", color: .accent)
}
```

A picture can also have a name that comes from data: `Image(chat.photo)`. Then the compiler can't check it, and an unknown one is an empty picture.

## Texts in the user's language

| Function | Gives |
| --- | --- |
| `l10n(string, count?: int, string \| number?, …) -> string` | The app's text for a key, in the user's language |

`l10n("Hello", name)` puts values into the text, where the app's text has places for them. `count:` also chooses the right form for a number: "1 file", "3 files".

```loom
extern string Hello, Files

let name = "Ann"

Text(l10n("Hello", name))
Text(l10n("Files", count: 3))
```

A key that is written out and that no `extern string` declares is a mistake, once the app declares any.

## What the system says

`env` has what a page may want to know about its surroundings. The page follows it when it changes.

| Value | What it is |
| --- | --- |
| `env.dark` | `true` in a dark theme |
| `env.highContrast` | `true` when the user wants strong contrast |
| `env.rightToLeft` | `true` in a language that is written [from right to left](layout.md#direction) |
| `env.scale` | Pixels in a point: 1, 1.25, 1.5 and so on |
| `env.textScale` | How large the user wants text: 1, or more or less |
| `env.reducedMotion` | `true` when the user wants [less motion](motion.md#less-motion) |
| `env.powerSaving` | `true` while the system saves power |
| `env.active` | `true` while the window is in front |
| `env.enabled` | `false` inside a view that is [turned off](input.md#disabled) |

A `state` can start from one of them with `once`, and keeps it: `state wasDark = once(env.dark)`. Only `env.reducedMotion` can't be a first value.

## Values that the app sets

`environment` declares a value of your own, at the top of a file, with its type and its default. Read it as `env.` and its name, in this file and in each file that imports it:

<!--
shows Hello
-->
```loom
environment bubbleRadius: number = 12

component Bubble(words: string) {
    Text(words).padding(8).background(.card).cornerRadius(env.bubbleRadius)
}

component Page {
    Bubble("Hello")
}
```

The app gives the values by name, and may change them while the page is open. The page then follows, and what stands outside of an `if` that reads one keeps its states, its focus and its scroll. Nothing plays its entrance. A page that the app gives no such value has the default.

- **The default stands on its own.** It is worked out before the page opens, so it can't read `env` or ask the app.
- **A name is declared once.** Put a value that several files read into one file, and import that file.
- **The app has to give a value of the declared type.** Otherwise the page doesn't open. That counts for each item of a list and each field of your own types too. An `int` takes no 2.5, and only an optional value takes `nil`.

### `.environment`

```text
.environment(name: T, …)
```

Sets declared values for everything inside a view, however deep: the views in its block, and all of a component. The app's value still counts everywhere else.

<!--
shows Ann, gap 4
shows Ben, gap 12
-->
```loom
environment gap: number = 4

component Person(name: string) {
    Text("\(name), gap \(env.gap)").padding(env.gap)
}

component Page {
    VStack {
        Person("Ann")
        VStack {
            Person("Ben")
        }.environment(gap: 12)
    }
}
```

- **The view itself reads what is around it**, in its arguments and its other modifiers. So `.environment(gap: env.gap * 2)` doubles the gap for what is inside.
- **What a component is given reads what is around its place** in the component: its `content` and its slots.
- **A component's own `let`, `state` and `func` read what is around the component.** A function or a `let` of a file reads what is around the place that uses it.
- **After an `await`, an action and a component's own function read the new value.** An `async func` of a file keeps what it was called with, for each value that the page sets with `.environment`. A value that only the app or the system sets, it reads anew.
- **A page sets only values that a file declares.** The others come from the user and the system. For two of them there is a modifier: [`.disabled`](input.md#disabled) and [`.direction`](layout.md#direction).
- **`env.enabled` follows the `.disabled` that counts.** One that you write on a component replaces the one on the view it shows, so after `.disabled(false)` it is `true` inside.
- **`env.rightToLeft` is the direction of the whole page**, also inside a `.direction`.
