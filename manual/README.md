<!-- verified=68e82b7 sources=compiler/src page/src engine/src include/loom.h windows/presenter -->
# Loom

Loom is a UI engine for apps. A page is a `.loom` file in a small declarative language: states, a tree of views, and actions that change the states. The engine, written in Rust, runs the page, lays it out and tells the app what to draw. The app draws it with its own graphics, text and controls, so a page looks and feels like the rest of the app.

The engine runs wherever Rust does and has a C interface, [`views/loom.h`](../include/views/loom.h). Drawing is the app's: Loom comes with a renderer and a XAML element for Windows, and other systems draw from the same items.

## Where to start

| You want to | Read |
| --- | --- |
| Try it, from a fresh clone to a page in a window | [Your first page](tutorials/first-page.md) |
| Colors, completion and mistakes in your editor | [Set up your editor](tutorials/editor.md) |
| Copy a page that works | [Examples](examples/README.md) |
| Look up a view, a modifier or a function | [The language](reference/language/README.md) |
| Put pages in an app | [From C](how-to/embed-from-c.md), [from C#](how-to/embed-from-csharp.md) |
| Understand how a page runs, and why Loom is built as it is | [How a page runs](explanation/how-a-page-runs.md), [design](explanation/design.md) |

## Everything

**Tutorials**, to learn by doing:

- [Your first page](tutorials/first-page.md)
- [Set up your editor](tutorials/editor.md)

**How-to guides**, to get one thing done:

- [Put a page in an app from C](how-to/embed-from-c.md)
- [Put a page in a XAML app from C#](how-to/embed-from-csharp.md)
- [Give a page the app's theme, fonts and strings](how-to/theme-fonts-and-strings.md)
- [Give a page the app's own functions and views](how-to/app-functions-and-views.md)
- [Find a drawing fault](how-to/find-a-drawing-fault.md)

**Reference**, to look things up:

- [The language](reference/language/README.md): every view, modifier, function and statement
- [`loom-compile`](reference/loom-compile.md): compiling pages, and its messages
- [Library manifests](reference/library-manifest.md): how an app declares its functions
- [The contract](reference/contract.md): what a page needs from its app, as JSON
- [`loom.json`](reference/loom-json.md): what the editor reads
- [`views/loom.h`](../include/views/loom.h): the C interface of a page in a view, whose comments are its reference

**Explanation**, to understand why:

- [How a page runs](explanation/how-a-page-runs.md)
- [Design](explanation/design.md): the reasons behind Loom's choices

**For coding agents**: [`SKILL.md`](SKILL.md) is a guide written for an AI that writes pages. It is short, and points into the reference.

## What works

| | State |
| --- | --- |
| The language and the engine | Every system Rust runs on. Pages compile, run, lay out, animate and answer input. |
| Drawing | Windows 10 and 11: a renderer on the compositor, and a XAML element for WinUI 3. |
| C# | Pages generate their C# classes, on WinUI 3. |
| Editors | VS Code, with mistakes, completion and definitions; Visual Studio, with colors. |
| `loom.h` | Still changes. Each version has a number, and a view refuses an app built with another. |

Some views and modifiers aren't available yet. A page that uses one doesn't compile, and the message says that it isn't supported yet. The [feature list](../docs/FEATURES.md) has them all.

## Keeping this manual right

Every page names, on its first line, the commit it was last checked against and the files it describes:

```text
<!-- verified=68e82b7 sources=command/src/main.rs compiler/src/error.rs -->
```

`SKILL.md` has the same in its frontmatter, as `verified` and `sources`. `sh manual/stale.sh` lists the pages whose files have changed since, with the files; changes inside `manual` itself are left out. Read those files, correct the page, and set its commit to the one you checked it against.

`cargo test -p loom-compiler --test manual` checks the manual on every build:

- **Every sample compiles.** A block tagged `loom` must be a whole page that compiles with no warnings, with Loom's own libraries and no prelude. A block that is only part of a page has a line `<!-- fragment -->` before it, and isn't compiled.
- **Every example compiles**, in [`examples`](examples/README.md).
- **Every page has its pin**, and every file it names exists.
- **Every link resolves**, and every `#anchor` is a heading of the page it points to.
