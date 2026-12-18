<!-- verified=a38dac5 sources=manual/examples compiler/src/codegen windows/harness/Host.cpp -->
# Examples

Small, complete pages to copy from. Each one compiles with no warnings, and a test compiles them again on every change. Each is a page an app could ship: its text is by key, its colors and fonts are the theme's, and what it can't do itself, it asks the app with `emit`.

| Page | What it shows |
| --- | --- |
| [`settings.loom`](settings.loom) | A settings page: check boxes, one that needs another, a slider, segments, sections with a footer |
| [`search.loom`](search.loom) | A list with a search field, a filter, and a page for no results |
| [`form.loom`](form.loom) | A form: fields, a count of characters, a button that waits for the fields to be valid and for the app's answer |
| [`menu.loom`](menu.loom) | A menu that opens over the page, closes on a click outside or on Escape, and animates |
| [`undo.loom`](undo.loom) | Rows that leave with an animation, and a toast with Undo that the app hears of only after 5 seconds |
| [`tabs.loom`](tabs.loom) | Tabs drawn by the page, with what they show fading from one to the other |

## Opening one

```powershell
cargo run -p loom-windows --bin loom-window -- manual\examples\settings.loom
```

The test window gives the theme colors `text` and `accent` only, and no fonts but the default, so most of the names below are no color there, and every key shows as itself. In an app, all of them have the app's values.

## What they expect from the app

**Colors**: `text`, `secondary`, `disabled`, `accent`, `danger`, `card`, `cardOver`, `menu`, `toast`, `toastText`.

**Fonts**: `body`, `subtitle`, `caption`, `icon`.

**Images**: `More`.

**Strings**: every key passed to `l10n`. A key with no answer shows as the key itself.

**States the app sets**: `contacts` in `search.loom` and `sessions` in `undo.loom`, as ordinary lists. A long list the app gives by its length can't be filtered by the page, so for a long list of contacts the app filters, from the `query` it watches.

**Events and handlers**: each `emit` is an event for the app, and `form.loom`'s `on saved(ok, message)` is how the app answers `create`.

## What to notice

- **`settings.loom`**: `$sounds` binds a check box to a state, and `.disabled(!sounds)` follows it, so the preview can only be changed with sounds on. `row(on)` picks a color by state. The page is at most 640 points wide, and scrolls when the window is shorter than it.
- **`search.loom`**: the filter is a function of two states, `contacts` and `query`, so the list follows every key typed. The rows are in a `List` inside a `ScrollView`, which builds only the rows on screen.
- **`form.loom`**: `valid()` is pure, so the button's `.disabled` follows every key. The button sets `saving` before it emits, so a second click can't send the form twice, and the app's `saved` clears it.
- **`menu.loom`**: the menu is an `if` in a `ZStack`, over a clear `Rect` that takes the click outside it. `on key(name)` hears Escape. `withAnimation` plays its `transition` both ways.
- **`undo.loom`**: `after(5)` returns a handle, kept in a state so that Undo can cancel it. The app hears `terminate` when the time is up, or at once for the earlier row when another is removed before then.
- **`tabs.loom`**: each tab tells a screen reader that it is a button, and whether it is selected. The three panes are `if`s, so only one exists at a time, and `.transition(.fade)` with `withAnimation` crossfades them.
