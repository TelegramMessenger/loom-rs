# What the app gives

A page reaches the app through what `extern` declares: its functions, its data, its colors and its pictures. The compiler then checks every use, and the app's build checks that the app has them.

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

The app's colors, fonts, pictures, materials and texts are names. One file declares them, and the app's build writes it:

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

**A name that the app doesn't have is a mistake**, so a misspelled one doesn't pass:

```loom error
Text("Late").foreground(.acent)
```

```text
There is no color `.acent`. Write `.accent`
```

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
