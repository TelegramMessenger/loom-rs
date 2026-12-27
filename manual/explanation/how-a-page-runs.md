<!-- verified=68e82b7 sources=include/loom.h engine/src/lib.rs engine/src/view.rs engine/src/page.rs page/src/view.rs page/src/view/lists.rs page/src/layout.rs page/src/items.rs page/src/machine.rs page/src/limits.rs page/src/pointer.rs windows/presenter/Presenter.cpp -->
# How a page runs

What the engine does with a page and what it leaves to the app, from a key press to the pixels. Read it before you embed Loom, and come back to it when the engine does something you didn't expect. The calls themselves are in [Embed from C](../how-to/embed-from-c.md) and [Embed from C#](../how-to/embed-from-csharp.md).

## The engine and the app

The **engine** runs a page. It keeps the page's state, runs its handlers, builds its items, lays them out and decides how they move. It draws nothing, owns no window and reads no input device. It is a library with the C interface of [`views/loom.h`](../../include/views/loom.h).

The **app** is the program that shows the page. It loads compiled pages, gives the engine input and time, draws what the engine returns, and answers the engine's questions: how large a text is, what a string says in the user's language, what one of the app's functions returns.

On Windows the app's side is already written: `loom-presenter` is a XAML element that owns one view and draws it with the compositor. An app that uses it writes none of the loop below. An app on another system writes it once.

## The engine never acts by itself

The engine has no threads and no timers. It runs only inside a call the app makes, and returns when that call returns. The one thread it ever starts belongs to `loom_page_compile`, which is for development and waits for that thread before it returns.

When a page wants something done, it doesn't do it. Opening a link, calling one of the app's functions, scrolling a list, moving the keyboard to the app's own control: each is an event that waits in a queue until the app reads it with `loom_view_next_event`. The app may do any of them, including closing the page, without the engine being in the middle of a handler.

When the page has to change later, because a timer is due or an animation of a leaving item ends, the engine says when in the update's `next`. When something the app passed in changes the page, the engine calls the app's `wake`. Between those, the engine costs nothing: an update with nothing to do allocates nothing.

## One update

An update runs the page up to a time and lays it out. It goes like this:

1. The app passes input: a pointer, a key, a value from a source, an answer to a call, a new size. Each of these calls carries `now`, and the page first runs up to it, so a timer that was due before the press fires before the press.
2. If the input changed the page, the engine calls `wake` once. It doesn't call it again until the app has updated.
3. On the next frame the app calls `loom_view_update(view, now, utc, &update)`. `now` is on any clock that only goes forward, such as the frame clock. `utc` is the time of day then, which the page reads as the time.
4. The engine fires what is due, updates the items whose inputs changed, measures, lays out, prepares list rows, starts and ends animations, and settles focus.
5. It returns a `LoomUpdate`: every item, what changed since the last update, what was removed, `next`, and `moving_until`, when the last animation ends.
6. The app draws.
7. The app reads events until there are none.

```c
const LoomUpdate* update;
if (loom_view_update(view, now, utc, &update) == LOOM_OK) {
    draw(update);
    for (const LoomEvent* event; (event = loom_view_next_event(view));) {
        handle(event);
    }
}
```

Events don't call `wake`, so the app reads them after every call that can run the page, and before `loom_view_free`.

A handler's calls reach the app only once the handler has finished. So a handler doesn't see what its own calls did: `app.remove(1)` followed by `app.count()` gives the count from before.

`now` never goes back. If the app passes an earlier time than the last one, the engine uses the last one. The time of day is separate because the system clock can be set back while the frame clock can't.

## A compiled page

The app doesn't ship `.loom` files. `loom-compile` turns each page, with the libraries it imports, into a compiled page while the app builds, and the app loads it with `loom_page_load`. See [`loom-compile`](../reference/loom-compile.md).

This has three effects:

- A page with a mistake stops the build, with the file and line. It never reaches a user.
- Opening a page decodes the compiled file. No source is parsed and no type is checked while the user waits.
- The app ships no compiler. `loom_page_compile`, which compiles from source, is in the engine only when it is built with the `compiler` feature, for an app that shows a page as it is edited.

A loaded page can be used by any number of views on any thread. The engine prepares its expressions once, when the page loads, and every view of it shares that work. Each view keeps its own state.

`loom_view_create` checks the page against the app. A page that calls a function the app doesn't list in `functions` doesn't open: the call fails with `LOOM_BAD_PAGE`. The app and the engine must also be built with the same `loom.h`: `loom_view_create` takes `LOOM_INTERFACE` and fails when it differs.

## Items, ids and what changed

The engine gives the page as a flat list of items. An item comes before the items inside it, and is drawn under them and under the items that follow it. Each item has:

| Field | What it is |
| --- | --- |
| `id` | Never reused while its view lives |
| `parent`, `end` | Where it sits in the list, and where the items inside it end |
| `kind` | Group, text, image, path, control, field, content, scroll or scene |
| `frame` | In its parent, in points |
| `style` | Fill, border, corners, shadow, opacity, transform, clipping |
| `animations` | How it moves to the values it has |
| `sticky`, `lift`, `swipe` | How it stays in sight in a list, where it is drawn while it is dragged, and the actions a swipe shows |

With the list come `changes` and `removed`. `changes` names, in item order, each item that was added or whose frame, style, content, animations or children changed. `removed` gives the ids that are gone, with everything inside them.

An app may redraw every item after every update and ignore `changes`. One that keeps a visual for each id touches only what changed, and an update that changes one text then costs one text.

The list is finished. The engine has already decided the hover colors, which rows of a list exist, what is on top and where each edge falls. Every edge is on a whole pixel at the view's scale, except while an item moves. The app draws what it is given and doesn't change it. What the engine returns can be read until the next call that runs the page.

## Animations

An item always has its final value. When a page changes a color with an animation, the item's color in the update is already the new one, and its `animations` say how to get there from where it was: the property, the start, the length, and key frames that each carry a value and the curve to the next.

The app plays them. On Windows the compositor plays them on its own thread, so the engine isn't called while they run, and `next` is `INFINITY` when nothing else is due. The app knows that something still moves from `moving_until`.

The final value is there so that an app that can't animate, or a user who asked for less motion, still shows the right page. It also means that an app that reads an item's frame for hit testing or for a screen reader reads where the item will be.

There is one animation for each item, property and component at a time. A new one that interrupts an old one starts from where the item was at that moment. `loom_curve_at` evaluates a curve, for an app that plays them itself. Curves are linear, cubic Bezier, spring and hold.

An item that is leaving stays in the list, marked `LOOM_IS_LEAVING`, until its animation ends. It no longer takes input.

The animations are the engine's because every app then moves the same way, and the motion is tested once, in the engine's tests.

## Scrolling and rows

The app scrolls. The engine gives each list as a scroll item with how far it goes, `min` and `max`, and the app moves it with the system's own scrolling, which keeps up with a finger and goes on while the app is busy. After a list moves, the app calls `loom_view_scrolled` with where it is and where it will come to rest.

The engine prepares the rows around that point. It builds rows from one and a half screens before it to two and a half after, and lets go of rows more than two screens before or three after. While a list is thrown, it prepares rows between where the list is and where it will rest, never more than a screen from where it is, because by the time the engine hears of a position the list has already moved on. The update's `ready_from` and `ready_to` say what the prepared rows cover.

What is on the screen never jumps. When rows are added above what is shown, or a row above it changes height, the rows on the screen keep their positions and `min` moves instead, below 0 if it has to. A correction made under the user's finger would show as a jump.

A page that scrolls a list, with `scroll.to` or by moving the focus, sends a `LOOM_EVENT_SCROLL`, and the app scrolls. A sticky header is an item with a `sticky` record: the list it stays in sight of, its inset and how far it may go. The app pins it, so it stays put while the system scrolls. A row being dragged is drawn from items with a `lift` record: the list and the place in it to draw them, above the rest. The app pins them in the same way, so they stay under the pointer while the list scrolls. A row held near the end of a list sends a `LOOM_EVENT_GLIDE`: the app moves the list at that speed until the next glide, and no further than `until`, where the end of the list comes into sight, and keeps reporting where it is.

## Long lists from the app

A list that the app holds, such as the messages of a chat, doesn't go into the page as a value. The app gives it as a long list: an id and a length. The page loops over it like any other list, and counts it, but can't sort or filter it.

The engine asks for the rows it needs with `read_rows`, a range at a time, and keeps an unread row as its height alone. A long list can have up to 2^28 rows in a 32-bit app and 2^60 in a 64-bit one. When rows change, the app calls `loom_view_rows_changed` with where they changed, how many went and how many came. A row that moved is removed and added, and its key says it is the same row.

A list that the page holds in its own state, or gets from a source, is built the same way when it is inside a `List`: only the rows near the screen exist. See [Lists](../reference/language/lists.md).

## Questions the engine asks

The engine knows nothing of the user's language, the app's fonts or the app's data. It asks, with the callbacks in `LoomApp`:

| Callback | What it answers | How often |
| --- | --- | --- |
| `measure_text`, `text_at`, `forget_text` | The size of a text, the run at a point, a layout no longer used | Whenever a text is laid out; the same text may be asked many times |
| `measure` | The size of one of the app's controls or views | As layout needs it |
| `call` | One of the app's functions | Whenever the page needs the value |
| `subscribe`, `unsubscribe` | A source: a value now and every later one | Once a source starts and ends |
| `read_rows` | Rows of a long list | As rows are prepared |
| `row_with_key` | Where in a long list the row with a key is; can be left out | When `scroll.toRow` looks for a row that isn't built |
| `string` | A string in the user's language | Once for each key and arguments, until `loom_view_locale` |
| `format` | A number, date, size or duration as text | Once for each format and arguments, until `loom_view_locale` |
| `wake` | Nothing; the view needs an update | Once until the app updates |

Every callback comes on the view's thread, inside a call the app made, and is answered at once. A callback may not call the view, except `loom_answer` to give its answer: a call from inside one fails. It may not throw or unwind into the engine; that ends the app.

Each question has an answer for when the app gives none. A string with no answer is its key, with the arguments put in its `%@`. A format with no answer gives the page none, and a UTC offset of 0. An icon with no answer is `""`.

Dates and numbers are the app's because the data for formatting them in every language is several megabytes, and the app already formats them its own way on its other screens. A page shows a date the way the rest of the app does.

A call that takes time doesn't block. A page that writes `await app.send(text)` sends a `LOOM_EVENT_CALL` with a call id, and goes on. The app answers later with `loom_view_answer`. If the page stops waiting, because the call timed out or the page ran `time.cancelAwaits`, the app gets `LOOM_EVENT_CANCEL` for that id and can stop what it started. Freeing a view doesn't cancel its calls one by one. A call that fails with no `catch` in the page comes back as `LOOM_EVENT_FAILED`. See [App functions and views](../how-to/app-functions-and-views.md).

## One view per thread

A view belongs to the thread that made it. A call from another thread fails with `LOOM_BAD_CALL` and does nothing. A page, the result of `loom_page_load`, can be shared by views on any number of threads.

Text layouts are numbered across every view in the process, so views on one thread can share one set of measured texts.

## When a page fails

| What happens | What the app sees |
| --- | --- |
| A page doesn't compile | The app doesn't build |
| A page calls a function the app doesn't have | `loom_view_create` fails with `LOOM_BAD_PAGE`; the page doesn't open |
| A handler runs for more than 100,000 steps | The handler stops there; the view goes on. If a loop did it, `fault` [can name](../how-to/embed-from-c.md#3-say-what-the-app-answers) the loop that last went round, which can have ended since |
| An index is outside its list | A read gives `nil` and a write does nothing; `fault` can say where |
| An `await` fails with no `catch` | `LOOM_EVENT_FAILED`; the handler stops; the view goes on |
| The app calls the view from another thread, or from inside a callback | That call fails with `LOOM_BAD_CALL`; the view goes on |
| A fault in the engine | The call returns `LOOM_PAGE_FAILED` with the message, every later call on that view does too, and `loom_view_free` still works. Other views go on |
| A callback throws or unwinds | The app ends. A WinUI app in C# [can handle it](../how-to/embed-from-csharp.md#when-the-apps-code-throws) and go on |

`loom_error` gives the message of the last call that failed on the calling thread.

A fault in the engine is caught at the edge of every call, so a bug in the engine closes one page rather than the app. If freeing a failed view faults too, the engine keeps its memory rather than stopping the app.
