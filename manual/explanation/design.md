<!-- verified=68e82b7 sources=include/loom.h engine/src/lib.rs page/src/view.rs page/src/layout.rs page/src/heights.rs page/src/items.rs page/src/view/focus.rs page/src/view/lists.rs compiler/tests/rounding.rs engine/tests/idle.rs bench/tests/allocation.rs windows/renderer/Box.cpp windows/renderer/Play.cpp windows/renderer/Clock.cpp windows/renderer/Renderer.cpp windows/renderer/Tree.cpp windows/renderer/Paint.cpp windows/renderer/Brushes.cpp windows/renderer/Ink.cpp windows/renderer/Graphics.cpp windows/renderer/Text.cpp windows/renderer/Scroll.cpp windows/renderer/Pointer.cpp windows/renderer/Controls.cpp windows/presenter/Devices.cpp windows/presenter/app/Loom/Modern/LoomNative.cs windows/presenter/app/Loom/LoomArena.cs -->
# Why Loom is built this way

The reasons behind choices that look odd until you know what the other way cost. Read it when you are about to change one of them, or when you wonder why Loom didn't do the obvious thing. Each section says what Loom does, what the obvious alternative was, and why it lost.

Times come from two machines: a Mac mini for the engine alone, and Windows 11 x64 for drawing, either on the desktop or in Windows Sandbox. Each figure says which, and when.

## The interface

**The app reads a finished page.** The engine returns every item with its frame, style and animations already decided, and the app draws it. The other way is an interface where the app builds controls and the engine drives them through calls. That ties every app to the engine's inside: a new kind of layout or a fix to hover would need each app to change. With a finished list, the engine can change how it gets there and the apps don't notice. How a page runs is in [How a page runs](how-a-page-runs.md).

**The page's wishes wait in a queue.** When a handler opens a link or calls the app, the call becomes an event that the app reads after the engine returns. A callback would run the app's code in the middle of a handler, and the app's code may close the page. The engine would then be freed while it runs.

**The app gives the time.** Every call takes `now`, and the engine has no clock of its own. Animations then start on the frame that shows them, not on the frame when the engine happened to run. Tests pass a time and get the same answer on every run. `now` only goes forward, and the time of day comes apart from it as `utc`, because the user can set the system clock back.

**Colors are plain numbers.** The theme gives named colors, and the engine resolves them before the app sees them. The app could have kept its own brushes and had the engine name them, but the engine then couldn't mix a color with another, lighten it for a press or animate between two. A view also has a theme of its own, so two pages in one window can differ.

**The app formats dates, numbers and strings.** The engine asks the app for each. The data to format dates and numbers in every language is several megabytes, and the app already has it and uses it on its other screens. A page then shows a date the way the rest of the app does.

**A fault in the engine closes one page.** Every call into the engine catches a fault, marks that view as failed and returns `LOOM_PAGE_FAILED`. The other views and the app go on. Letting it through would end the app for a bug in one page.

## Layout and lengths

**Each length is rounded once, to whole pixels.** A padding, a frame or a measured size is rounded to the pixel grid when it is known, and every position is a sum of rounded lengths. Two alternatives were tried before:

- Laying out in points and rounding each edge at the end. A size then depended on where the item was: 19.5 pixels became 19 or 20. An animated reorder sent 800 changes out of 1,800 that only moved an edge by a pixel.
- Rounding sizes but placing items by rounded edges. At 125%, cells of a grid came out 43 and 42 pixels, and lines 1 or 2.

Rounded once, equal lengths are equal wherever they are, and items that touch leave no gap between them. The cost is that small errors add up: nine steps of 46.25 pixels end 2 pixels short of 416.25. `compiler/tests/rounding.rs` lays out every page of the test corpus at 7 scales, from 100% to 300%, and checks that every edge is whole.

**A half rounds down.** A length is `round(|v| × scale − 0.01)`, and never 0 unless it is 0. So a 1-point line is 1 pixel at 150%, not 2, and stays a hairline. The theme's `halves_up` rounds halves up instead, as XAML does. Shares of free space and centring round down, and a measured text rounds up so it is never cut.

**Each layout node keeps 3 measures.** A container asks a child for its size more than once with different proposals. With 2 entries kept, building a page measured 5% more items and 13% more texts (Mac mini).

## Lists

**A list is lazy whatever its rows come from.** Inside a `List`, `LazyGrid` or horizontal `List`, a `for` over a list in the page's state or from a source builds only the rows near the screen, as one over the app's long list does. The engine finds what changed by comparing the rows' keys. The other way builds every row of a list the page holds, and made every page with such a list pay for rows nobody sees. Lazy, the list benchmark went from 13.3 ms to 0.54 ms and the resize benchmark from 330.6 ms to 9.6 ms, and the list's peak memory from 38.4 MB to 5.4 MB (Mac mini, 14 December 2026). A page that opened with 10,000 small rows already in its list took 47 MB; it takes 0.7 MB.

The exception is a grid, a `LazyGrid` or a `List` with `columns:`, over a list in the page's state whose rows carry `section`: it is built whole. A `VStack` builds every row too, because it is not a list.

**A row that isn't built costs its key and its height.** About 30 bytes. 100,000 rows in a `List` take 3.7 MB (Windows x64, 14 December 2026). Heights are kept in a tree of sums, 128 rows to a leaf, so finding the row at a position or the position of a row costs a walk down the tree rather than a pass over every row. Rows not yet measured count as the average of those that are.

**Rows are prepared around where a moving list is, not only where it rests.** The app tells the engine where a list is and where it will come to rest. Preparing rows only where it rests leaves the screen empty on the way: a fling across 1,000 rows showed up to 2,494 points with nothing in them. The engine hears of a position 2 to 3 frames after it is shown, so it prepares rows between the two, never more than a screen from where the list is.

**What is on the screen never moves to make room.** When a row above the screen is added or changes height, `min` moves and the rows on the screen keep their positions. Moving them instead would be a correction made while the compositor scrolls, and shows as a jump.

## Focus and keys

**The engine keeps the focus, not the app.** The page's items are not the app's controls, and most rows of a long list don't exist. Only the engine knows which row comes after the focused one when that row isn't built. A list is one Tab stop, and the arrows move among its rows, built or not, so Tab leaves a list of 1,000 rows in one press. The focused row is always kept built, wherever the list scrolls.

`ui.pass`, `ui.focus` and `ui.returnFocus` are the engine's own functions, and an app can't replace them, because the engine has to know that a key was passed on before it decides to scroll or to clear the focus.

A click moves the focus to what was clicked if the app gives the page the keyboard, so that the arrows go on with a slider that was just dragged. The app decides, because apps differ: on Windows a clicked button takes the keyboard, and in a chat app a click on a button may have to leave it in the message field. If the app keeps the keyboard, the focus stays where it is.

A click where nothing takes the focus leaves it where it is too, and Tab goes on from the click, unless one of the app's fields kept the keyboard: then Tab goes on from the field. Escape clears a focus that came by the keyboard, and leaves one that came by a click alone: a click must not cost the app an Escape, which often goes back. When the focused item goes, the focus moves to its neighbour, or to the next stop.

It costs little. Down in a list of 1,000 chats, with its update, takes 66 µs a key, and 73 µs with a screen reader on. A key in the typing benchmark takes 8% longer with a screen reader on (Mac mini, 15 December 2026).

## Updates and idle

**An update with nothing to do allocates nothing.** `engine/tests/idle.rs` and `bench/tests/allocation.rs` check this on pages of every kind, and on one that animates its rows. While a list scrolls the app updates on every frame, 1,055 times in a test where a `ListView` laid out 236 times (Windows 11 x64, 240 Hz, 16 December 2026), and most of those updates change nothing. An allocation in each would cost on every frame of every scroll.

**Animations don't call the engine.** The app plays the key frames, and `next` is `INFINITY` while nothing else is due, so a page that only animates runs none of the engine's code until the animation ends or input comes.

## Drawing on Windows

**A box is a compositor shape.** Its fill, border and corners are a shape visual, at rest and while it moves. The alternative was to draw boxes into Direct2D surfaces, nine-grid stretched, and it is better on several counts. On 1,000 rows of three boxes at 150% (Windows 11 x64, 14 December 2026):

| | Surfaces | Shapes |
| --- | ---: | ---: |
| Until the first frame | 33 ms | 57 ms |
| Drawing | 14.5 ms | 19.5 ms |
| The process's memory | 24.6 MB | 22.2 MB |
| Its GPU memory | 8.5 MB | 0 |
| DWM's memory | 1.0 MB | 5.9 MB |

Surfaces drew the sharper edges too, with shapes close behind. They lost because boxes in motion would have needed a second way to be drawn, and shapes are one way at rest and in motion. A box with differing corners moves by a `PathKeyFrameAnimation`. Each one of those leaks about 10 KB in DWM, which isn't returned even when the process ends, so the renderer never loops one. A box with equal corners animates a rounded rectangle and doesn't leak.

**A visual only where an item needs one.** A group that only places what is inside it gets no visual of its own: its children go into the nearest item above them that has one, with the group's offset added to theirs. When the group later needs a visual, because it fades or clips, it gets one and its children move into it. A visual for every item would be simpler, but each costs about 2 KB of the process's memory and about 3 µs to draw (Windows 11 x64, 14 December 2026), and most groups in a page only place things.

**One-color text is drawn as coverage.** A text with one color, no color glyphs and no images in its lines is drawn into an 8-bit surface of how much each pixel is covered, and a mask brush colors it. Other text goes into a 32-bit color surface. On 1,000 rows of text at 150% the process's GPU memory was 24.7 MB with coverage against 57.8 MB with color, and DWM's 11.0 MB against 44.0 MB. The first frame took 178 ms against 172 ms; XAML's `TextBlock`s took 465 ms (Windows 11 x64, 15 December 2026).

Direct2D adjusts coverage for the brightness of the color it draws with, so the coverage is drawn with the text's own color, and a white text is up to 50 levels lighter than a black one. A new color therefore draws the surface again, while a color that animates only changes the brush.

Text is antialiased in grayscale, never ClearType. ClearType blends with the background it is drawn on, and a text on the compositor has no known background: it may move over anything.

**Springs are expressions, not key frames.** A spring plays as an expression of the time on the compositor, exact on every frame, also after a dropped one. Sampled into key frames, 1,000 springs of 1,024 keys each took the UI thread 405 to 415 ms to start and 337 MB. As expressions they took 28 to 41 ms and 2.2 to 2.5 MB (Windows 11 x64).

**Every animation reads one clock.** The renderer keeps one property set with the time, and every animation's expression reads it, rather than relying on the compositor's own clock in each animation. The compositor's clock ran 4% slow at 240 Hz, and its key frames start on whole milliseconds. The renderer measures the compositor's time with a tracker that follows it, anchors its own clock to that, and starts the clock again from 0 after 64 seconds. Animations that share a timing share one controller: a message arriving in a chat went from 4.8 ms of the renderer's work to 1.4 ms (Windows 11 x64, 14 December 2026).

**The graphics device is shared.** Every Direct3D and Direct2D device takes about 15 MB, so all the pages on one compositor share one. It stays for as long as the app runs, so only the first page makes one. Opening a page takes 0.6 ms with the shared device and 44.5 ms with a new one (Windows Sandbox, 16 December 2026).

## Scrolling on Windows

**A list has two trackers.** One `InteractionTracker` takes fingers and the touchpad, and a second one counts only mouse-wheel notches. The list's position is the first plus the second times a step, `Scroller::Step`, which is 15% of the list's height for each notch. An `InteractionTracker` alone always moves 32 points a notch, where a `ScrollViewer` moves 15% of its height, so the wheel would move a list unlike every other list on the system. Four ways to fix it with one tracker failed:

- A modifier on the position had no effect on the wheel.
- An inertia modifier went 430 to 570 points for 12 quick notches, against 940.
- Moving the tracker from the app stuttered, and waited for a busy UI thread.
- Larger units threw a touch fling twice as far.

With two trackers, 1, 8 and 12 notches went 78, 627 and 941 points, against a `ScrollViewer`'s 78, 626 and 940. The second tracker costs 46 to 52 KB a list against 20 to 25 KB, and 100 µs to make against 45 to 55 µs (Windows Sandbox, 15 December 2026). So it is made only the first time a mouse is over the list, by `Scroller::TakeWheel`.

**The compositor scrolls, not the app.** A list goes on moving under a finger or after a fling while the UI thread is busy laying out the next rows. This is why the engine is told where a list is, rather than deciding it.

**Overscroll is limited to a tenth of the height.** Past an end the list follows `0.1 × h × tanh(6.5 × p / h)`, where `h` is the list's length and `p` how far past the end it was pulled, which is what a `ScrollViewer` does.

**A press on a moving list stops it and doesn't tap.** The engine's idea of where the list is may be 2 to 3 frames old, so the row under the finger may not be the row the engine would find there.

## Controls

**The app's switches, sliders and checks are drawn with visuals.** A switch, check box, radio button, slider, progress bar, spinner and segments are drawn by the renderer's `Controls.cpp`, not made of XAML controls. XAML's leaked: after a page with them was opened 300 times, XAML's controls left 166 MB behind and the drawn ones 4 MB. XAML's switches and sliders alone, added and removed 300 times, left 443 MB (Windows Sandbox, 16 December 2026).

Text fields and the app's own content stay XAML elements, placed over the page and moved by the compositor with it.

## C#

**No WinRT between C# and the engine.** The C# side calls the plain C functions of `loom.h` with P/Invoke, passing numbers and pointers. Strings go as UTF-8 in a native buffer that is reused, and nothing that happens on every frame reaches C#: the C++ presenter runs the frame loop. A WinRT component would wrap objects on both sides, under reference counts on one side and the garbage collector on the other, and a cycle across the two is never freed. It would also copy every string and make a delegate for every callback.

On a settings page (Windows Sandbox, 100%, 16 December 2026):

| | Loom | XAML |
| --- | ---: | ---: |
| Opening it again, the median of 100 | 0.8 ms | 22.7 ms |
| Memory after 100 openings | 5 MB more | 260 MB more |
| The UI thread, scrolling slowly, each second | 1.3 ms | 42.9 ms |
