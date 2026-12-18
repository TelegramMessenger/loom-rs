<!-- verified=68e82b7 sources=windows/src windows/harness windows/tests/drawing.rs windows/renderer/Renderer.h tests/drawing windows/presenter/Presenter.cpp -->
# Find a drawing fault

When a page looks wrong on Windows, the fault is in one of four places: the page, the engine's layout, the renderer that turns items into visuals, or the presenter that puts them into XAML. This guide narrows it down, from the cheapest check to the most work.

## 1. Is it the page?

Compile it and read the warnings first:

```powershell
cargo run --release -p loom-compile -- page.loom
```

A warning often names the fault: a `frame` that doesn't leave room for its `padding`, a `for` that builds every row, a text transition on a view that has no text. Then check the two traps that look most like drawing faults:

- **A frame includes the padding.** `.padding(16).frame(width: 100)` is 100 points wide in all, with 68 for the content.
- **A color name the app doesn't give is no color.** The background isn't drawn, and a text takes `text`. Try the page with a `"#rrggbb"` in its place.

## 2. Does it happen without XAML?

Loom's test windows draw a page with the same renderer and no XAML around it:

```powershell
cargo run -p loom-windows --bin loom-window -- page.loom
cargo run -p loom-windows --features winui --bin loom-island -- --log page.loom
```

The first draws on the system compositor, the second on WinUI's. `--log` prints each event and each list's place as it happens. The test windows give only two theme colors, `text` and `accent`, and no images from the app, so replace the app's names with literal colors to compare.

- **Wrong in both** the test window and the app: the page, the engine or the renderer. Go on to 3.
- **Right in the test window, wrong in the app**: the presenter, or what the app gives it: its theme, its fonts, the size it gives the element, or its own content in a `Media`. A page that doesn't change after the app sets a value is often a missing `loom_presenter_refresh`.

## 3. Does it match the reference renderer?

Loom has a second renderer that draws with Direct2D, as a reference to compare the compositor's picture with. Put the page in [`tests/drawing/pages`](../../tests/drawing/pages) and run:

```powershell
cargo test -p loom-windows --test drawing
```

The test draws every page there at 360 by 640 points, at 100%, 125%, 150% and 200%, both ways. A pixel may be off by 2 in a channel, or match a pixel next to it, since edges can land a pixel apart. A picture that differs by more is saved in `target\loom-windows`, as `name@scale.drawn.png` with `name@scale.reference.png` beside it. With `LOOM_WINDOWS_PICTURES=1`, every picture is saved.

- **The two differ**: the compositor renderer is wrong. Go on to 4.
- **The two agree, and both are wrong**: the items the engine gave are wrong, which is layout or style. Look at the frames in 5.

The test also checks that the visual tree the renderer built over many updates is the same as one it builds fresh from the last update, which catches visuals that an update left behind.

## 4. Where in the renderer

`Renderer::Dump` writes the renderer's visual tree as text, with the item that owns each visual and what plays on it. The drawing test compares two of them. Start there, then:

| What you see | Where to look |
| --- | --- |
| An item is missing or in the wrong place | `Renderer::Dump`, then `NeedsVisual`, `HostOf`, `BaseX` |
| Items are in the wrong order | `Renderer::Place` |
| A box, border or shadow looks wrong | `PlanOf`, `Paint` and `DecorateBox` in `Renderer.cpp` |
| A text is blurred, cut or has the wrong color | `Renderer::PaintText` and `Ink`, then `Texts::InkOf`, `Texts::Draw` |
| A text has the wrong size | `Texts::Make`, `Texts::SizeOf`; with larger text in Windows' settings, `TextPoints` |
| A text has the wrong font | `Texts::FamiliesOf`: which of the names were found, and where |
| One property doesn't animate, or jumps at the end | `Renderer::Bind` and `BindLooks` |
| All animations are early, late or uneven together | `Clock::Refine`, `Clock::NextFrame` |
| Only key frames are off, and springs are right | `Renderer::Progress`, `Clock::Ahead` |
| Only a control's hover or slide is off | `ControlPicture::Grip`, `ControlPicture::Slide` |
| A list jumps or goes back | `Scroller::Moved`, `Scroller::Jump` |
| Empty rows in a fling | A busy UI thread, then `Scroller::Heard` |
| The wheel does nothing or goes the wrong distance | `Pointers::Hover`, `Scroller::TakeWheel`, `Scroller::Step` |
| A press does nothing | `Pointers::Route`: was it taken by a moving list or the scroll bar? |
| Everything is blank after a driver reset | `Devices::Replace`, `Renderer::Repaint` |

Everything that moves is uneven on one monitor only? That is likely Windows: with a 240 Hz and a 60 Hz monitor, a plain program without Loom was as uneven on the 60 Hz one (16 December 2026, Windows 11 x64).

## 5. Read the frames

An item's frame is in `LoomUpdate.items`, in points in its parent. From C, read them after `loom_view_update`; [`tests/abi/c/drawing.c`](../../tests/abi/c/drawing.c) shows how. Three things explain most wrong frames:

- **A size of 0.** A view with nothing in it and no `frame` takes no room.
- **What fills.** A `Spacer`, a `fillWidth()` or a `grow` takes the room that is left.
- **Rounding.** Every edge is on a whole pixel at the view's scale, so a 1-point line at 150% is 1 pixel or 2 depending on where it starts, and equal lengths are always equal. See [layout](../reference/language/layout.md).

When the layout is wrong for a page that should work, write the smallest page that shows it: a scenario in [`tests/layout`](../../tests/layout) pins frames down, and is how the engine's layout is tested.

## Not drawn yet

On Windows, these are laid out but not drawn: scenes and swipe actions, of which only the box is drawn; materials, in the presenter; and an animated blur, of which only the final one is drawn.
