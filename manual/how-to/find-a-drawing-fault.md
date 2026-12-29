# Find out why a page looks wrong on Windows

The fault is in one of four places: the page, the engine that lays it out, the renderer that draws it, or the presenter that puts it into XAML. These steps go from the cheapest check to the most work.

## 1. Is it the page?

Compile it, and read the warnings:

```sh
cargo run --release -p loom-compile -- --prelude app.loom Page.loom
```

These look most like a drawing fault, and are none:

- **`.frame` has the padding inside.** `.padding(16).frame(width: 100)` is 100 points wide, with 68 for what is inside.
- **A name that the app gives no color** draws no background, and a text with it takes the app's color `text`. Put a color such as `#2080f0` in its place to see.
- **A view without content and without a `.frame` has no size.**
- **A view that fills takes the room that is left**: a `Spacer`, `.fillWidth()`, `.grow()`. [Layout](../reference/language/layout.md#room-in-a-stack) says who gets how much.

## 2. Is it wrong without XAML too?

Two test windows draw a page with the same renderer, and no XAML around it:

```sh
cargo run -p loom-windows --bin loom-window -- Page.loom
cargo run -p loom-windows --features winui --bin loom-island -- --log Page.loom
```

The first draws with the compositor of Windows, the second with that of WinUI. `--log` prints what the page tells the app and where each list is.

They know no app. [Compile and look](../reference/language/files.md#compile-and-look) says what a page needs to open in them: one component, no imports, and only the colors `text` and `accent`.

- **Wrong there as well:** it is the page, the engine or the renderer. Go on with step 3.
- **Right there, and wrong in the app:** it is the presenter, or what the app gives. Look at its colors and fonts, at the size of its element, and at its own controls in a `Port`. If the page doesn't follow a value that the app set in C++, a call of `loom_presenter_refresh` may be missing after it.

## 3. Does the other renderer draw the same?

A second renderer draws with Direct2D, only to compare with. Put the page into [`tests/drawing/pages`](../../tests/drawing/pages), and run:

```sh
cargo test -p loom-windows --test drawing
```

The test draws each page there with both, in 360 by 640 points, at 100%, 125%, 150% and 200%. A pixel may be off by 2 of 255 in each color, or be one pixel beside its place. Other pictures are saved in `target/loom-windows`: `name@1.5.drawn.png`, and `name@1.5.reference.png` beside it. `LOOM_WINDOWS_PICTURES=1` saves all.

- **The two differ:** the renderer is wrong. Go on with step 4.
- **They are the same, and both are wrong:** the engine gave the wrong items. Go on with step 5.

The test also changes pages many times, and checks that the visuals are then the same as in a new window. That finds what an update left behind.

## 4. Where in the renderer

`Renderer::Dump` writes all visuals as text, each with its item and with what plays on it. Begin there. [When something is wrong](../../docs/WINDOWS.md#10-when-something-is-wrong) then has a table from what you see to the function to look at, for the renderer, the scrolling, the pointer and the presenter.

What isn't drawn yet, or in another way than you may expect, is in [Limits and traps](../../docs/WINDOWS.md#11-limits-and-traps). Two that pages meet: of [swipe actions](../reference/language/lists.md#swipe-actions) nothing is drawn but the row, and a blur that is animated shows its end at once.

## 5. Look at the items

In C, each item of a page is in its `LoomPortFrame`, with its frame in points inside its parent. [Draw the items](embed-from-c.md#6-draw-the-items) prints them.

A frame that looks off by a pixel is often rounding: a line of 1 point is 1 pixel at 150%, and 2 at 200%. [Why](../explanation/design.md#lengths-are-rounded-once).

If the engine is wrong, write the smallest page that shows it. A scenario in [`tests/layout`](../../tests/layout) then keeps its frames as they should be.
