# Loom

Loom is a UI engine for apps. A page is a `.loom` file: what it shows, what it remembers, and what happens when somebody uses it. The app opens the page, gives it data and hears what the user did.

**New here?** Build [your first page](tutorials/first-page.md). The [examples](examples/README.md) are whole pages to copy from.

## The language

- [Files and writing](reference/language/files.md)
- [Types and expressions](reference/language/values.md)
- [Components](reference/language/components.md)
- [State](reference/language/state.md)
- [Events and actions](reference/language/actions.md)
- [Time and waiting](reference/language/time.md)
- [What the app gives](reference/language/app.md)
- [Layout](reference/language/layout.md)
- [Text](reference/language/text.md)
- [Colors, shapes and pictures](reference/language/drawing.md)
- [Lists and scrolling](reference/language/lists.md)
- [Controls](reference/language/controls.md): buttons, switches, sliders, choices and text fields
- [Input](reference/language/input.md)
- [Motion](reference/language/motion.md)
- [Screen readers](reference/language/accessibility.md)
- [Functions](reference/language/functions.md)
- [Types that come with it](reference/language/types.md)

## Around a page

- [Set up your editor](tutorials/editor.md): colors, mistakes while you type, and completion
- [`loom.json`](reference/loom-json.md): what the editor reads about a folder of pages
- [Put a page in a XAML app from C#](how-to/embed-from-csharp.md)
- [Put a page in an app from C](how-to/embed-from-c.md)
- [`loom-compile`](reference/loom-compile.md): the command that turns pages into files for the app
- [The contract](reference/contract.md): what a page and its app need from each other, for a build that writes code from it
- [Find out why a page looks wrong on Windows](how-to/find-a-drawing-fault.md)
- [How a page runs](explanation/how-a-page-runs.md): what the engine does, and what it leaves to the app
- [Why Loom is built this way](explanation/design.md)

## How to read it

**A sample** is a whole page if it has a `component`. If not, it stands in one:

<!--
tap Tapped 0 times
shows Tapped 1 times
-->
```loom
state count = 0

Button("Tapped \(count) times").onTap { count += 1 }
```

is short for

<!--
tap Tapped 0 times
shows Tapped 1 times
-->
```loom
component Page {
    state count = 0

    Button("Tapped \(count) times").onTap { count += 1 }
}
```

The samples take colors, fonts and pictures such as `.accent` from an app. [app.loom](app.loom) declares them. To compile a sample, put the line `// converted` above it, and a `component` around it if it has none. [Compile and look](reference/language/files.md#compile-and-look) has the command.

**A line such as this** says what something takes:

```text
Slider($number | number, min: number = 0, max: number = 1, step?: number)
```

- `min: number = 0` is written with its name, as in `min: 10`. Left out, it is `0`.
- `step?:` may be left out too. The text says what happens then.
- `number` without a name is written without one, and comes first: `Slider(0.5)`.
- `$number` is a state that the control changes: `Slider($volume)`. `$number | number` takes either.
- `{ … }` is a block with views. `{ e => … }` is a block with an action, which may give a name to what it gets.

**Not everything works together.** [What to write instead](instead.md) has what pages meet most, and the [feature list](../docs/FEATURES-next.md) names everything.

**For agents** there is a [short guide](SKILL.md).
