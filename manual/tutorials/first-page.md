<!-- verified=68e82b7 sources=windows/src/main.rs windows/harness/Stage.cpp windows/harness/Host.cpp windows/harness/Window.cpp windows/toolchain.rs command/src/main.rs compiler/src/codegen/views.rs compiler/src/codegen/modifiers.rs -->
# Your first page

In this tutorial you build Loom from a fresh clone, write a page, and open it in a window. Along the way you add layout, state, a tap, a control and a list, and you read a mistake the way the compiler reports it. It takes about half an hour, most of it the first build.

You need nothing but this repository. The window is Loom's test window, which runs a page with no app around it.

## What you need

- **Windows 10 or 11**, x64. The window is drawn with the Windows compositor, so this tutorial runs on Windows only. On another system you can still do the steps that compile pages.
- **Rust 1.96 or later**, from [rustup.rs](https://rustup.rs).
- **Visual Studio 2022 or later** with the workload "Desktop development with C++". It brings the C++ compiler and the Windows SDK, whose `cppwinrt.exe` the build needs.
- **Git.**

## 1. Build the window

Clone the repository and build the test window:

```powershell
git clone <the repository's address> loom
cd loom
cargo build -p loom-windows --bin loom-window
```

The first build compiles the engine and the C++ renderer, and takes a few minutes. Later builds take seconds.

## 2. Open a page

Make a folder for your pages, `pages`, beside the repository's folders, and write this into `pages\hello.loom`:

```loom
Text("Hello, Loom")
```

Open it:

```powershell
cargo run -p loom-windows --bin loom-window -- pages\hello.loom
```

A window of 400 by 720 points opens, with the text in it. The page is the whole program: a `.loom` file holds one view tree, here a single `Text`. The window compiles the page when it opens, so after each change below, close the window and run the same command again.

## 3. Lay it out

Views go inside stacks. A `VStack` puts its children one under the other, an `HStack` side by side. Every property is a modifier, written `.name(value)` after the view. Replace the page with:

```loom
VStack(alignment: .leading, spacing: 8) {
    Text("Hello, Loom").fontSize(24).bold()
    Text("A page is a tree of views.").color("#666666")
    Spacer()
}.padding(16)
```

- `alignment: .leading` lines the children up on their left edge, and `spacing: 8` puts 8 points between them.
- `Spacer()` takes all the height that is left, so the text stays at the top.
- `.padding(16)` keeps 16 points free inside the stack's edges.
- A color is a string: `"#666666"`, or a name such as `.accent` that the app gives. The test window gives two names, `text` and `accent`. A real app gives many more.

## 4. Add state and a tap

A `state` is a value the page keeps. A view that reads it changes when it changes, and nothing else is redrawn. The code in `{ … }` after `.onTap` is an *action*: it runs when the view is tapped or clicked, and it is the only place a state can be changed.

```loom
state taps = 0

VStack(alignment: .leading, spacing: 8) {
    Text("Hello, Loom").fontSize(24).bold()
    Text("Tapped \(taps) times")
    Text("Tap me")
        .padding(h: 16, v: 8)
        .background("#2080f0")
        .color("#ffffff")
        .cornerRadius(6)
        .hoverColor("#4a9af5")
        .cursor("pointingHand")
        .onTap { taps += 1 }
    Spacer()
}.padding(16)
```

`\(taps)` puts the value into the string. Click the blue box: the count goes up, and the box is lighter while the mouse is over it.

A `Button` does the same with less code. Its title takes the app's look for buttons, its accent color and a press effect:

```loom
state taps = 0

VStack(alignment: .leading, spacing: 8) {
    Text("Tapped \(taps) times")
    Button("Add one") { taps += 1 }.color("#ffffff")
    Button("Start again") { taps = 0 }.color("#ffffff").disabled(taps == 0)
    Spacer()
}.padding(16)
```

`.disabled(taps == 0)` follows the state: the second button is dimmed and takes no clicks until the count is above 0.

## 5. Bind a control

A control can change a state by itself, through a *binding*: `$name` hands the control the state, and the control reads it and writes it.

```loom
state loud = false

VStack(alignment: .leading, spacing: 12) {
    HStack(spacing: 8) {
        CheckBox(isOn: $loud)
        Text("Loud")
    }
    Text(loud ? "HELLO, LOOM" : "hello, loom").fontSize(loud ? 28 : 15)
    Spacer()
}.padding(16)
```

The check box is drawn by the app, in its own look: here, that of the Windows controls. Click it, and the text follows.

## 6. Show a list

`for` repeats a view for each item of a list. `key` names what tells the items apart, so that a row keeps its place when the list changes. Records are written `["name": value]`, and their fields are read with a dot.

```loom
state people = [
    ["id": 1, "name": "Ada", "online": true],
    ["id": 2, "name": "Grace", "online": false],
    ["id": 3, "name": "Linus", "online": true]
]
state onlineOnly = false

func shown() = onlineOnly ? filter(people, p => p.online) : people

VStack(alignment: .leading, spacing: 8) {
    HStack(spacing: 8) {
        CheckBox(isOn: $onlineOnly)
        Text("Online only")
    }
    for person in slice(shown(), 0, 20) key person.id {
        HStack(spacing: 8) {
            Circle().frame(width: 8, height: 8).background(person.online ? "#2db84d" : "#bbbbbb")
            Text(person.name)
        }
    }
    Spacer()
}.padding(16)
```

- `func shown() = …` is a function that computes a value. A view that calls it changes when what it reads changes, here `people` and `onlineOnly`.
- `p => p.online` is a lambda: `filter` keeps the people for whom it is true.
- A `for` outside a list builds every row at once, so the compiler wants to know how many there can be. `slice(…, 0, 20)` says at most 20. Without it the page still compiles, with a warning.
- A list that can grow without limit belongs in a `List` inside a `ScrollView`, which builds only the rows on screen. See [lists](../reference/language/lists.md).

## 7. Read a mistake

Change `.padding(16)` at the end to `.paddng(16)` and run the window again. No window opens, and the command prints:

```text
open: 22:3 unknown modifier argument .paddng(_:)
```

The numbers are the line and the column. `loom-compile`, the command that compiles pages while an app builds, says the same with the line itself:

```powershell
cargo run --release -p loom-compile -- pages\hello.loom
```

```text
pages\hello.loom:22:3: error: unknown modifier argument .paddng(_:)
22 | }.paddng(16)
   |   ^
```

It exits with 1 on a mistake. Without one, it writes `pages\hello.loomp`, the compiled page, and prints the warnings, if there are any. Put the `i` back.

The compiler stops at the first mistake, so fix it and compile again until there are none.

## What you have learned

- A page is one `.loom` file with a view tree, its states and its functions.
- Modifiers set every property of a view, and a state that changes redraws only what reads it.
- Actions in `{ … }` change states, and `$name` lets a control change one.
- The compiler gives the line and the column of a mistake.

## Next

- [Set up your editor](editor.md), for colors, completion and mistakes while you type.
- [Put a page in an app](../how-to/embed-from-csharp.md), or [from C](../how-to/embed-from-c.md).
- [The language](../reference/language/README.md), to look up every view and modifier.
- [The examples](../examples/README.md): small, complete pages to copy from.
