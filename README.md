# loom-rs

**A UI engine that runs one declarative page on every system, drawn with each app's own native controls.**

**Status: experimental.** Loom is a work in progress. It is published early so that people can read it, try it and tell us what they think, not so that they can build on it. Anything can change between two commits, the C interface and the language included, and there are no releases yet.

## What Loom is

A page is a `.loom` file in a small declarative language: some states, a tree of views, and actions that change the states.

```loom
extern color text, disabled

component Notifications {
    state sounds = true
    state preview = true

    VStack(spacing: 8, alignment: .leading) {
        CheckBox($sounds) { Text("Play sounds") }
        CheckBox($preview) {
            Text("Show a preview").foreground(sounds ? .text : .disabled)
        }
        .disabled(!sounds)
    }
    .padding(16)
}
```

The engine, written in Rust, compiles the page, runs it, lays it out, animates it and answers input. It doesn't draw. It tells the app what is on screen, and the app draws it with its own graphics, text and controls, so a page looks and behaves like the rest of the app on that system.

The engine has no dependencies and a C interface, [`loom.h`](include/views/loom.h), so any app that can call C can host it.

## Swift Loom and loom-rs

Loom started in Swift. [Swift Loom](https://github.com/TelegramMessenger/Loom) is a Loom engine for macOS that draws with Core Animation. loom-rs began as an engine for the same pages on other systems, and has a language of its own since. Neither reads the other's pages.

## What Loom isn't

- **A framework for a whole app, for now.** Today a page lives inside an app that already exists, next to its other screens, and the app keeps its windows, its navigation and its data. Loom may grow to take on more of an app; this repository doesn't do that yet.
- **A theme.** Colors, fonts and controls come from the app and the system, so the same page looks at home in different apps.
- **Stable.** Nothing promises that a page or an app written today still works tomorrow.

## What works

| | State |
| --- | --- |
| The language and the engine | Every system Rust runs on. Pages compile, run, lay out, animate and answer input. |
| Drawing | Windows 10 and 11: a renderer on the system compositor, and a XAML element for WinUI 3. Other systems draw from the same items, and have no renderer here yet. |
| C# | Pages generate their C# classes, on WinUI 3. |
| Editors | VS Code, with mistakes, completion and definitions; Visual Studio, with colors. |
| `loom.h` | Changes often. Each version has a number, and the engine refuses an app built against another. |

[The feature list](docs/FEATURES.md) has every view, modifier and function. A page that uses something else doesn't compile, and the message names it.

## Getting started

The [manual](manual/README.md) has everything:

- [Your first page](manual/tutorials/first-page.md), from a fresh clone to a page in a window
- [The language](manual/README.md#the-language): every view, modifier and function
- [Putting pages in an app](manual/how-to/embed-from-c.md), from C or [from C#](manual/how-to/embed-from-csharp.md)
- [Examples](manual/examples/README.md) of whole pages
- [`SKILL.md`](manual/SKILL.md), a short guide for coding agents that write pages

## How the repository is laid out

| Folder | What it holds |
| --- | --- |
| `page` | The engine's core: the page format, the runtime, layout and motion |
| `compiler`, `command` | The compiler, and `loom-compile` |
| `engine` | The library apps link to, behind `loom.h` |
| `include` | `loom.h` |
| `windows` | The Windows renderer, the XAML element and the C# generator |
| `editor` | The language server and the editor extensions |
| `manual` | The manual |
| `tests`, `bench` | Tests and benchmarks |

The converter from the old language, `loom-convert`, is at the tag `last-with-converter`, together with the compiler for both languages.

## Contributing

Issues are welcome: bugs, crashes, pages that lay out wrongly, and places where the manual is unclear. Before a pull request that changes what the engine does, open an issue to talk about it first, because the design still moves under it. [`AGENTS.md`](AGENTS.md) lists how to build it and the checks every change passes.

This is a small team's work in progress, so we may be slow to answer, or not answer at all.

To report a security problem, don't open an issue: see [`SECURITY.md`](SECURITY.md).

## License

MIT. See [`LICENSE`](LICENSE).
