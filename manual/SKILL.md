---
name: loom
description: Write, check and fix Loom pages, the .loom files of the Loom UI engine. Use when a task creates or changes a .loom page, a Loom prelude or a Loom library manifest, or asks why a Loom page doesn't compile or looks wrong.
metadata:
  verified: 6ffcab3
  sources: compiler/src command/src/main.rs windows/src/main.rs windows/harness/Window.cpp windows/harness/Host.cpp
---

# Writing Loom pages

Loom is a UI engine. A page is one `.loom` file in a small declarative language that looks like SwiftUI and isn't SwiftUI. You have read little or no Loom, so expect your first guesses to be SwiftUI and to be wrong. Work in a loop: write, compile, read every message, fix, compile again. The compiler's messages are written for you: most say what to write instead.

This guide is short on purpose. Look things up in the reference as you go, rather than guessing:

| To find | Read |
| --- | --- |
| What a page is made of, the syntax | [pages](reference/language/pages.md) |
| States, bindings, actions, functions, handlers, events, timers | [state](reference/language/state.md) |
| Types, operators, strings, lists, records, `await` | [expressions](reference/language/expressions.md) |
| Components, slots, modules, the app's prelude | [components](reference/language/components.md) |
| Built-in functions, `format`, `time`, `scroll`, `ui` | [functions](reference/language/functions.md) |
| Every view, in one table | [views](reference/language/views.md) |
| Stacks, frames, padding, alignment, overlays | [layout](reference/language/layout.md) |
| Text, fonts, strings by key | [text](reference/language/text.md) |
| Colors, borders, corners, shadows, shapes, images | [colors](reference/language/colors.md) |
| Buttons, check boxes, sliders, fields | [controls](reference/language/controls.md) |
| Taps, drags, hover, keys, focus | [input](reference/language/input.md) |
| Scrolling, lists, grids, long lists from the app | [lists](reference/language/lists.md) |
| Animations and transitions | [animation](reference/language/animation.md) |
| Screen readers | [accessibility](reference/language/accessibility.md) |
| Pages to copy from | [examples](examples/README.md) |
| `loom-compile` and its messages | [loom-compile](reference/loom-compile.md) |
| The app's libraries | [library manifests](reference/library-manifest.md) |

## The model

1. **A page is states and a view tree.** `state` holds a value. Views are a function of the states: when one changes, only what reads it is computed and drawn again.
2. **States are the contract with the app.** The app sets them and hears events. Data the app gives replaces a state's first value.
3. **Only actions change states.** An action is the `{ … }` after `Button("…")`, `.onTap`, `.onChange` and the other `on…` modifiers, an `on name(…)` handler, or a `func` with statements. Only actions assign, `emit`, start timers and `await`.
4. **`$name` binds a control to a whole state.** A control can't bind a field of a list item: show the value, and change it in an action. A component can be given one, `$items[i].on`, and change it with `=` or `toggle()`.
5. **The page can't reach the app except by name.** It emits events (`emit("open", id)`), calls the app's library functions after `import`, and uses the app's colors, fonts, strings, icons and components by name. It has no clipboard, no navigation, no appear event, no window.
6. **Nothing animates unless asked**: `withAnimation(0.25) { … }` in an action, `.animation(…)` on a view, `.transition(…)` for a view that comes and goes.
7. **Every property is a modifier**, `.name(value)`, or a labelled argument, `VStack(spacing: 8)`.
8. **The app draws the controls and the text fields**, in its own look. The page lays them out and keeps their values.

## One page

```loom
title "Privacy"

type Exception { id: int, name: string, allowed: bool }

state lastSeen = 0
state exceptions: [Exception] = []
state saving = false

func choices() = [l10n("Everybody"), l10n("MyContacts"), l10n("Nobody")]
func allowedCount() = count(filter(exceptions, e => e.allowed))

on saved() { saving = false }

ScrollView {
    VStack(alignment: .leading, spacing: 12) {
        Text(l10n("LastSeenTitle")).font(.subtitle)
        Segments(titles: choices(), binding: $lastSeen)
        Text(l10n("AlwaysShareWith", allowedCount())).color(.secondary)
        List(spacing: 2) {
            for e in exceptions key e.id {
                HStack(spacing: 12) {
                    CheckBox(value: e.allowed)
                    Text(e.name).lineLimit(1)
                    Spacer()
                }.padding(h: 16, v: 10).background(.card).cornerRadius(4)
                    .onTap { emit("toggle", e.id, !e.allowed) }
            }
        }
        Button(l10n("Save")) { saving = true; emit("save", lastSeen) }.disabled(saving)
    }.padding(24)
}
```

What it shows:

- `type` declares the records the app gives, so the compiler checks every field and the app's build knows their types.
- `exceptions` starts empty: the app sets it. Never write sample data into a page.
- `func choices() = …` is pure: it can be called from a view, and follows what it reads.
- `CheckBox(value: e.allowed)` shows a value of a list item, and the row's `onTap` asks the app to change it. `CheckBox(isOn: $state)` is the bound form, for a whole state.
- `List` inside `ScrollView` builds only the rows on screen. `key e.id` keeps each row's identity when the list changes.
- Text is by key, `l10n("…")`, and colors and fonts are theme names, `.secondary`, `.card`, `.subtitle`, which the app gives.
- `on saved()` is a handler the app calls when it has saved.

## Where SwiftUI habits go wrong

| SwiftUI | Loom | What the compiler says to the SwiftUI form |
| --- | --- | --- |
| `@State var x = 0` | `state x = 0` | `unknown view @State` |
| `struct V: View { var body … }` | The page itself; reusable parts are `component Name(param) { … }` | |
| `ForEach(items) { item in … }` | `for item in items key item.id { … }` | `expected identifier` |
| `.onTapGesture { }` | `.onTap { }` | `use .onTap { … }` |
| `.contextMenu { … }` | `.onMenu { … }`, and the menu is an overlay of the page | `use .onMenu { … }` |
| `.onAppear`, `.task` | The app sets a state or calls an `on` handler when it shows the page | `a document has no appear or disappear event` |
| `.onKeyPress` | `on key(name, modifiers) { … }` at the top of the page | names the keys |
| `.foregroundColor(.red)`, `.foregroundStyle` | `.color(.danger)` for text, `.fill(.danger)` or `.background(…)` for a shape | `unknown modifier argument .foregroundColor(_:)` |
| `Color.red`, `.red` | A theme name such as `.danger`, or `"#e53935"` | `unknown name Color` |
| `.padding(.horizontal, 8)` | `.padding(h: 8)`, `.padding(top: 8)`, `.padding(h: 16, v: 8)` | `unknown modifier argument .padding(_:)` |
| `.multilineTextAlignment(.center)` | `.textAlign(.center)` | `unknown modifier argument` |
| `.overlay(…)`, `.background(View)` | A `ZStack` | `unknown modifier argument .overlay(_:)` |
| `.sheet`, `.alert`, `.popover`, `Menu`, `Picker` | An `if open { … }` in a root `ZStack`, or `Segments` for a short choice | `unknown modifier argument`, `unknown view` |
| `NavigationStack`, `NavigationLink` | `emit("open", id)`: the app shows the next page | `unknown view NavigationStack` |
| `Image(systemName:)` | `Image("name")` that the app gives | `unknown argument systemName` |
| `TextEditor` | `TextField(…).lineLimit(5)` | `unknown view TextEditor` |
| `LazyVStack` | `List` inside a `ScrollView`; `LazyVStack` is another name for `List` | |
| A `Binding` to a field, `$item.done` | `Toggle(value: item.done).onTap { … }` | `a field or a list item cannot be bound; pass the value and change it in an action` |
| Calling a function with side effects from a view | Only from an action | `bump is an action function; call it inside an action` |
| `emit(name)` with a variable | `emit("literal", …)`: one `emit` for each name | `the name cannot be a variable` |

A name that Loom will have but doesn't yet is an error that says so: `` `markdown` isn't supported yet``. Don't look for a way around it: say that the page needs it.

## How to work

1. **Find what the app gives.** Look for a `loom.json` beside or above the pages, or `LoomPrelude`, `LoomStrings` and `LoomPage` in the app's `.csproj`. The prelude has the app's components, which pages should use for rows, sections and buttons. The strings file has the keys. The library manifests have the functions. Read the app's other pages: they show its names for colors and fonts.
2. **Write the page.** Start from the nearest [example](examples/README.md) or the app's own page of the same kind.
3. **Compile it**, with the app's prelude and libraries:

   ```powershell
   loom-compile --prelude ui.prelude.loom --library chats.json page.loom
   ```

   From Loom's repository, `cargo run --release -p loom-compile -- …`. A mistake comes as `file:line:column: error: message`, with the line and a caret. The compiler stops at the first one: fix it and compile again.
4. **Fix every warning too.** Each one is a real cost: a list that builds every row, padding a frame can't hold, a transition that can't play.
5. **Look at it, when you can.** On Windows, the test window draws the page and can save a picture of its first frame:

   ```powershell
   cargo run -p loom-windows --bin loom-window -- --capture page.png page.loom
   ```

   It opens a window for a moment, 400 by 720 points, in a light theme with only `text` and `accent`, and keys shown as themselves. Look at the picture: is everything there, nothing cut, nothing of size 0? Ask before you open windows on someone's desktop.
6. **Check what you can't see.** Read the page again for each state: empty, one item, many, long text, disabled. Follow each action by hand: which states change, which events go out.

## Rules of a good page

- **Theme names, not literal colors**: `.color(.secondary)`, `.background(.card)`. A literal color doesn't follow the app's dark theme. Use the names the app's other pages use.
- **Text by key**: `l10n("Key")`, never a literal the user reads. Take keys from the app's strings file before you invent one.
- **The app's components** for its rows, sections and buttons, so the page looks like the rest of the app.
- **Data-sized lists in a `List` inside a `ScrollView`.** A `for` anywhere else builds every row, and needs a bound: `slice(items, 0, 20)`.
- **Key every loop over records**: `for chat in chats key chat.id`.
- **Declare the types of what the app gives**: `state chats: [Chat] = []`, with `type Chat { … }`.
- **Label what shows no text**: an icon that is a button takes `.accessibilityLabel(l10n("…"))`.
- **No states for testing, no sample data.** States are the app's contract.
- **Whole points** for sizes and spacing: 4, 8, 12, 16, 24.
- **Ask the app with `emit`** for anything outside the page: opening, copying, sharing, deleting.

## Traps

- **A frame includes the padding.** `.padding(16).frame(width: 100)` leaves 68 points for the content.
- **A color name the app doesn't give is no color**: the background isn't drawn.
- **There is no `\u{…}` escape** in strings. Write the character.
- **`emit` takes a literal name**, and an `on` handler of the same name in the page runs instead of the app hearing it.
- **A long list the app gives by its length** can be looped over and counted, but not filtered or sorted: the app does that.
- **`func` with an `if` or an assignment is an action**, and can't be called from a view. Use `cond ? a : b` in a pure function.
- **A loop over a list in a state and a `List` are not the same thing**: only a `List` (or `LazyGrid`, `HList`) is lazy.

## When the page is right

It compiles with no errors and no warnings with the app's prelude and libraries, it uses only theme names and string keys, every loop over records has a key, every long list is a `List` in a `ScrollView`, and every event it emits is one the app handles.
