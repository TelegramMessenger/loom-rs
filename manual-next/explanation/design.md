# Why Loom is built this way

The reasons for choices that look odd until you know what the other way costs. Read it before you change one of them. [How a page runs](how-a-page-runs.md) says what happens, and [the interface](../../docs/INTERFACE.md#why-it-is-this-way) has more reasons for how the app and the engine talk.

Each figure has its date and its machine. The Mac mini runs the engine alone. Windows 11 x64 draws too, on the desktop or in Windows Sandbox.

## The engine and the app

**The app gets finished items.** The other way is that the app builds controls, and the engine changes them. Then each app hangs on how the engine works inside, and a new kind of layout needs a change in all of them.

**What a page wants waits in a queue.** The other way is that the engine calls the app at once, in the middle of an action. The app may then close the page, and the engine goes on in a page that is gone.

**The app says what time it is.** So an animation starts with the frame that shows it, and not when the engine happened to run. And a test gives the same result each time.

**The app writes dates and numbers.** The data to do that in all languages takes several megabytes, and the app has it already. A date in a page then looks like one anywhere else in the app.

**A fault in the engine stops one page.** Every call catches it. The other way is that a mistake in one page ends the app.

## Lengths are rounded once

A length becomes whole pixels when it is known: a padding, a width, the size of a text. Every place is a sum of such lengths. Two other ways were tried:

- **Lay out in points, and round each edge at the end.** The size then depends on the place: 19.5 pixels are 19 here and 20 there. When rows changed places, 800 of 1,800 changes only moved an edge by a pixel.
- **Round the sizes, and place by rounded edges.** At 125%, the cells of a grid were 43 and 42 pixels wide, and lines 1 or 2.

Rounded once, what is equal in the page is equal on the screen, and views that touch leave no gap. The price is that small errors add up: nine steps of 46.25 pixels end 2 pixels short.

**Half a pixel rounds down**, so a line of 1 point stays a thin line of 1 pixel at 150%. XAML rounds it up. Pages in a XAML app do as well, so that they fit beside it. A length is never 0 unless the page says so. A text is rounded up, so that nothing of it is cut off.

**Each view keeps its last 3 measures.** What is around it asks for its size several times, with different room. With 2, a page measured 5% more views and 13% more texts while it was built (Mac mini).

[`rounding.rs`](../../compiler/tests/rounding.rs) lays out every page of the tests at 7 scales, from 100% to 300%, and checks each edge.

## Lists

**A list builds only the rows near the screen, wherever its rows come from.** For a list of the app that was so from the start. A list in a state of the page was once built whole. Without that, the benchmark of a list went from 13.3 ms to 0.54 ms, and its memory from 38.4 MB to 5.4 MB (Mac mini, 14 December 2026). A page that opened with 10,000 small rows took 47 MB, and then 0.7 MB.

**A row that isn't built costs about 30 bytes**: its key and its height. 100,000 rows take 3.7 MB (Windows 11 x64, 14 December 2026). The heights are in a tree of sums. So the row at a place is found on a short way down, and not by going through all rows.

**Rows are made ready around where the list is, and not only where it will rest.** With the second alone, a throw across 1,000 rows showed up to 2,494 points without a row on the way. The engine hears where the list is 2 to 3 frames late. So it makes rows ready between the two places, but never more than a screen from where the list is.

**What is on the screen never moves to make room.** The start of the list moves instead. If the app scrolled by the difference, the correction would come a frame or more after the rows, and be seen as a jump.

## Focus and keys

**The engine keeps the focus, and not the app.** Most rows of a long list don't exist, and only the engine knows which comes after the focused one. A list is one stop for Tab, and the arrow keys go through its rows. So one Tab leaves a list of 1,000 rows. The row with the focus always exists, wherever the list is scrolled.

**The app decides whether a press gives the page the keyboard.** In most apps it does. In a chat, a press on a button may have to leave the keyboard in the message field.

**When the view with the focus goes, a neighbour gets it.** So somebody who deletes one row after another with the keyboard needn't find the list again.

**Escape clears a focus that came from the keyboard, and not one that came from a click.** Escape often goes back in an app, and a click shouldn't cost one more.

A step down in a list of 1,000 chats takes 66 µs with its update, and 73 µs with a screen reader on (Mac mini, 15 December 2026).

## Updates

**An update with nothing to do allocates no memory.** While a list scrolls, the app updates on every frame, and most of these updates change nothing. [`idle.rs`](../../engine/tests/idle.rs) and [`allocation.rs`](../../bench/tests/allocation.rs) check it.

**Animations don't call the engine.** It gives the app the whole curve at once. So a page that only moves runs none of the engine's code.

## Drawing on Windows

[How a page is drawn on Windows](../../docs/WINDOWS.md) explains the renderer. These are its choices.

**A box is a shape of the compositor**, at rest and while it moves. The other way is to draw it into a surface. On 1,000 rows of three boxes, at 150% (Windows 11 x64, 14 December 2026):

| | Surfaces | Shapes |
| --- | ---: | ---: |
| Until the first frame | 33 ms | 57 ms |
| Memory of the app | 24.6 MB | 22.2 MB |
| Its graphics memory | 8.5 MB | 0 |
| Memory of the compositor's own process | 1.0 MB | 5.9 MB |

Surfaces are better in most of this, and their edges are sharper. But a box that moves would then need a second way to be drawn. Shapes are one way for both.

**Only what needs a visual has one.** A group that just places what is inside gets none. A visual costs about 2 KB and 3 µs (Windows 11 x64, 14 December 2026), and most groups only place things.

**A text of one color is drawn as coverage**: how much of each pixel it covers, in 8 bits. A brush gives it the color. 1,000 rows of text take 24.7 MB of graphics memory that way, and 57.8 MB in full color. They were on the screen after 178 ms, and after 465 ms as `TextBlock`s of XAML (Windows 11 x64, at 150%, 15 December 2026).

**Text is smoothed in gray, and never with ClearType.** ClearType mixes the text with what is behind it, and a text that may move over anything has nothing fixed behind it.

**A spring is a formula that the compositor works out in each frame.** Written as a row of values instead, 1,000 springs take more than ten times as long to start. [The figures](../../docs/WINDOWS.md#springs) are in the guide.

**All animations of a window read one clock**, which the renderer keeps. The compositor's own ran 4% slow at 240 Hz, and starts key frames on whole milliseconds only. [How the clock works](../../docs/WINDOWS.md#the-clock).

**All pages share one graphics device.** Each takes about 15 MB. A page opens in 0.6 ms with the shared one, and in 44.5 ms if it has to make one (Windows Sandbox, 16 December 2026).

## Scrolling on Windows

**The compositor scrolls**, so a list goes on moving while the app is busy. That is why the engine is told where a list is, and doesn't decide it.

**A list has two trackers**, one for fingers and the touchpad, and one for the mouse wheel. A tracker of the compositor always goes 32 points for a step of the wheel. A `ScrollViewer` goes 15% of its height, and a list of Loom has to feel the same. Four ways with one tracker failed:

- A modifier on the position did nothing for the wheel.
- One on the inertia went 430 to 570 points for 12 quick steps, where a `ScrollViewer` goes 940.
- Moving the tracker from the app stuttered, and waited whenever the app was busy.
- Larger units threw a list twice as far with a finger.

With two, 1, 8 and 12 steps go 78, 627 and 941 points. A `ScrollViewer` goes 78, 626 and 940. The second tracker takes 46 to 52 KB (Windows Sandbox, 15 December 2026), so it is made when a mouse first comes over the list.

**Past its end, a list follows a finger less and less**, up to a tenth of its height: `0.1 × h × tanh(6.5 × p / h)`, for a list of the height `h` that was pulled `p` too far. A `ScrollViewer` does the same.

**A press on a moving list stops it, and taps nothing.** What the engine knows of its place is 2 to 3 frames old, so it might take the wrong row.

## Controls

**Switches, sliders and the like are drawn, and are no controls of XAML**, because those leaked. After a page with them was opened 300 times, XAML's had left 166 MB behind, and the drawn ones 4 MB (Windows Sandbox, 16 December 2026).

Text fields and the app's own controls are XAML elements. They lie over the page, and the compositor moves them with it.

## C#

**C# calls plain C functions**, with numbers and pointers, and no component of WinRT. Such a component would wrap objects on both sides. If two of them hold each other across the border, neither is ever freed. It would also copy every string. What happens in each frame doesn't reach C# at all: the presenter does it in C++.

On a page of settings (Windows Sandbox, at 100%, 16 December 2026):

| | Loom | XAML |
| --- | ---: | ---: |
| To open it again, the median of 100 times | 0.8 ms | 22.7 ms |
| More memory after 100 times | 5 MB | 260 MB |
| The UI thread for a second of slow scrolling | 1.3 ms | 42.9 ms |
