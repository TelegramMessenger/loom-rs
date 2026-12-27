<!-- verified=68e82b7 sources=include/views/loom.h engine/src engine/Cargo.toml ci/umbrella tests/abi/c/view.c tests/abi/c/drawing.c -->
# Put a page in an app from C

This guide shows an app written in C or C++ how to run a Loom page: load it, give it what it asks for, draw what it gives back, pass on input, and close it. Every function and type is in [`views/loom.h`](../../include/views/loom.h), whose comments are the reference. On Windows, with XAML, the presenter does all of this for you: see [embedding from C#](embed-from-csharp.md).

Read [how a page runs](../explanation/how-a-page-runs.md) first if the shape of it is new: the engine never acts by itself, and the app calls it on each frame.

## 1. Link the engine

The engine is the Rust crate `loom-engine`, in [`engine`](../../engine). Build it one of two ways:

- **Into the app's own Rust library**, if the app has one: add `loom-engine` as a dependency. An app has one Rust library only, because each carries its own copy of Rust's standard library.
- **As a library of its own.** [`ci/umbrella`](../../ci/umbrella) is a crate with nothing but the engine in it:

  ```powershell
  cargo rustc -p loom-umbrella --lib --release --crate-type cdylib --crate-type staticlib
  ```

  This makes `loom_umbrella.dll` and its import library on Windows, `libloom_umbrella.so` on Linux and `libloom_umbrella.dylib` on macOS, with the static libraries beside them, in `target/release`.

Include `include/views/loom.h`. It is C11 and C++17.

On macOS and iOS, make the engine's allocator the global one, unless the app's Rust library already has one. Apple's allocator keeps the memory of a large block that grew in place after the block is freed:

```rust
#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;
```

## 2. Load a page

Pages are compiled while the app builds, by [`loom-compile`](../reference/loom-compile.md). Load the bytes of a `.loomp` file:

```c
LoomPage* page = NULL;
if (loom_page_load(bytes, size, (LoomString){"chat", 4}, &page) != LOOM_OK) {
    LoomString why = loom_error();
    /* log why.data, why.size */
}
```

The engine copies what it needs, so the bytes can be freed at once. A page can be used by any number of views, on any thread.

While you develop, the engine can compile from source instead, so that a page reloads when it is saved. That needs the crate's `compiler` feature, which a release leaves out:

```c
LoomCompile compile = {0};
compile.source = (LoomString){ source, strlen(source) };
compile.prelude = (LoomString){ prelude, strlen(prelude) };   /* or empty */
compile.libraries = manifests;                                /* the app's library manifests, as JSON */
compile.library_count = manifest_count;
LoomStatus status = loom_page_compile(&compile, &page);
```

A page that imports modules needs `compile.module`, a callback that gives the text of each one. Without it, every import is refused.

## 3. Say what the app answers

A `LoomApp` holds the callbacks through which the engine asks the app things, and the names of the app's functions. Leave a callback `NULL` until a page needs it.

```c
static LoomString const functions[] = {
    { "chats.title", 11 },
    { "chats.open", 10 },
};

LoomApp app = {0};
app.context = my_state;
app.measure_text = measure_text;   /* how big a text is, with the app's fonts */
app.text_at = text_at;             /* which run of a text is at a point, for links */
app.forget_text = forget_text;     /* a text layout the engine no longer uses */
app.measure = measure;             /* how big an image, control, field or content would like to be */
app.call = call;                   /* the value of one of the app's functions */
app.subscribe = subscribe;         /* the values of a source, now and later */
app.unsubscribe = unsubscribe;
app.read_rows = read_rows;         /* rows of a long list */
app.row_with_key = row_with_key;   /* where in a long list the row with a key is; can be left out */
app.string = string;               /* a string by key, in the user's language */
app.format = format;               /* a number, date, size or duration in the user's language */
app.wake = wake;                   /* the view needs an update on the next frame */
app.fault = fault;                 /* a mistake in the page, for the app's log */
app.functions = functions;
app.function_count = 2;
```

The rules for every callback:

- **Answer at once**, on the view's thread, with `loom_answer(answer, &value)`. Not answering is an answer: none.
- **Never call the view** from inside one. Such a call fails.
- **Never throw or unwind** into the engine. That ends the app.
- `measure_text` may be asked about the same text many times, and `call` whenever the page needs the value, so both should be quick.

`functions` is every function of the app's libraries that pages may call, by its full name. In `call` and `subscribe`, `function` is an index into it. A page that calls a function that isn't in it doesn't load.

```c
static void call(void* context, uint32_t function, const LoomValue* arguments, size_t count, LoomAnswer* answer)
{
    if (function == 0 && count == 1 && arguments[0].kind == LOOM_VALUE_INT) {
        LoomString title = title_of(context, arguments[0].as.integer);
        LoomValue value = { .kind = LOOM_VALUE_STRING, .as.string = title };
        loom_answer(answer, &value);
    }
}
```

`loom_answer` copies the value, so it can point at the app's own memory.

`fault` hears of two mistakes that don't stop a page: an index outside its list, and a loop that runs out of steps. The page goes on: such a read gives `nil`, such a write does nothing, and the loop's action ends. `LoomFault` has the file and the line, a `message` that is the same for every fault of its kind, and `details` such as `index 7, 3 items`. For a loop, the line is that of the loop that last went round, which can have ended since. `details` never holds a text of the page's: an index that isn't a number is named by its kind, as in `index a text, 3 items`. A number can be one of the page's, so leave `details` out of a report that leaves the device. A view tells each kind once for each line, until the page is reloaded. Only a page whose compiled file says where these mistakes can be tells of them, and the compiler doesn't write that.

## 4. Open a view

```c
LoomView* view = NULL;
if (loom_view_create(LOOM_INTERFACE, page, &app, &view) != LOOM_OK) { /* loom_error() says why */ }
loom_page_free(page);   /* the view keeps what it needs */

loom_view_theme(view, &theme);
loom_view_resize(view, width, height, scale);
```

- `LOOM_INTERFACE` is the version of `loom.h` the app was built with. When it isn't the engine's, no view is created.
- A view belongs to the thread that made it. Call it from no other.
- The theme gives colors and fonts by name, and must have a color named `text`. See [theme, fonts and strings](theme-fonts-and-strings.md).
- `width` and `height` are in points. `scale` is how many of the app's pixels a point is: 1.5 at 150%.

## 5. Update on each frame

The engine says when it needs to run by calling `wake`. Then, on the app's next frame:

```c
const LoomUpdate* update = NULL;
if (loom_view_update(view, now, utc, &update) == LOOM_OK) {
    draw(update);
    take_events(view);
    next_update = update->next;   /* INFINITY when nothing is due */
}
```

- `now` is the time the frame will be shown, in seconds, on a clock that only goes forward. Every other call that takes a time uses the same clock.
- `utc` is the time of day, in seconds since 1970, which the page reads as the time.
- `update->next` is when the page needs to run again if nothing happens before, for a timer or an animation. `moving_until` says when the last animation ends.

`wake` can come from inside any call that runs the page. It only asks for a frame: don't update from inside it.

## 6. Draw the items

`update->items` is the whole page as a flat list, `item_count` long, in drawing order. An item comes before the items inside it, and is drawn under them and under what follows. Each has:

| Field | What it is |
| --- | --- |
| `id` | Stays the same while the item exists. |
| `parent`, `end` | The index of its parent, and the index after the last item inside it. |
| `kind` | A group, text, image, path, control, field, content, scroll or scene. |
| `frame` | Its place in its parent, in points, with every edge on a whole pixel at the view's scale. |
| `style` | Its background, border, corners, shadow, opacity and transform, or null. |
| `animations` | How each property gets to its final value. |
| `as` | What it holds, by kind: the text, the image, the path and so on. |

An item always has its final value. Its animations say how to get there, as key frames the app plays; an app that plays none still shows the right page.

`update->changes` lists the items that were added, moved, restyled or changed since the last update, and `update->removed` the ids that are gone. An app can draw the whole page each time and ignore them, or change only those items. [`tests/abi/c/drawing.c`](../../tests/abi/c/drawing.c) reads items from C.

What the app draws itself:

| Kind | What the app does |
| --- | --- |
| Text | Draws its runs with the layout it made in `measure_text`. |
| Control | Draws a switch, a check box, a slider and the rest in the app's own look, from the value the engine keeps. |
| Field | Puts the app's own text field there. |
| Content | Draws something the page names, or puts one of the app's own controls there. See [functions and views of the app's own](app-functions-and-views.md). |
| Scroll | Scrolls what is inside, and tells the engine where it is with `loom_view_scrolled`. |

Everything in an update can be read until the next update. Never change it.

## 7. Take the events

What the page wants done waits in a queue. Take it after every call that can run the page, until there is nothing left:

```c
static void take_events(LoomView* view)
{
    const LoomEvent* event;
    while ((event = loom_view_next_event(view)) != NULL) {
        switch (event->kind) {
        case LOOM_EVENT_NAMED:   /* emit("name", ...): event->name, event->arguments */ break;
        case LOOM_EVENT_CALL:    /* an action or an await on the app's function event->function */ break;
        case LOOM_EVENT_STATE:   /* a watched state changed: event->name, event->arguments[0] */ break;
        case LOOM_EVENT_SCROLL:  /* scroll event->item to event->to, over event->duration */ break;
        case LOOM_EVENT_GLIDE:   /* move event->item at event->to points a second up to event->until, 0 to stop */ break;
        case LOOM_EVENT_FOCUS:   /* move the keyboard to event->item, the page, or the app */ break;
        case LOOM_EVENT_CANCEL:  /* the page stopped waiting for event->call */ break;
        case LOOM_EVENT_FAILED:  /* an await without catch failed: log it */ break;
        }
    }
}
```

An event can be read until the next call of `loom_view_next_event`. Events don't call `wake`, so read them after `loom_view_set`, `loom_view_send`, input and the rest, not only after an update.

A `LOOM_EVENT_CALL` with a `call` other than 0 is an `await`: the page waits until the app answers it with `loom_view_answer(view, now, event->call, &value, failed)`, later and from the view's thread. With `failed` true, the value is the error the page's `catch` gets.

The app may close the view from inside an event: nothing in the engine is running then.

## 8. Give it data

| To | Call |
| --- | --- |
| Set a state | `loom_view_set(view, now, name, &value)` |
| Hear when the page changes a state | `loom_view_watch(view, names, count)`, then `LOOM_EVENT_STATE` |
| Run a handler, `on name(…)` | `loom_view_send(view, now, name, arguments, count)` |
| Answer an `await` | `loom_view_answer(view, now, call, &value, failed)` |
| Give a source a new value | `loom_view_deliver(view, now, subscription, &value)` |
| Say that rows of a long list changed | `loom_view_rows_changed(view, now, list, changes, count)` |
| Ask which rows of a long list the engine holds | `loom_view_rows_held(view, list, from, &first, &count)` |
| Say that an item the app draws has another size | `loom_view_size_changed(view, item)` |
| Change the theme, or the language | `loom_view_theme(view, &theme)`, `loom_view_locale(view)` |

A value is none, a bool, an int, a number, a string, a list (`LOOM_VALUE_ITEMS`), a record of named fields, or a long list. Each of these copies what it is given.

A **long list**, such as every chat, is a `LOOM_VALUE_LONG_LIST` with an id the app chooses and a length. The engine asks for the rows it needs with `read_rows`, and the app says when rows come and go with `loom_view_rows_changed`. A page can loop over it and count it, and nothing else: the app sorts and filters.

When a row's content changes, such as a chat's last message, the app tells the engine only if it holds that row: `loom_view_rows_held` gives the held rows a run at a time, and a row it doesn't hold is read afresh when the engine next needs it. The engine holds the rows on screen and a few screens around them, so a change to a chat far down the list costs nothing.

```c
uint64_t first, count;
if (loom_view_rows_held(view, list, index, &first, &count) && first == index) {
    LoomRowChange changed = {index, 1, 1};
    loom_view_rows_changed(view, now, list, &changed, 1);
}
```

When a page calls `scroll.toRow`, the engine asks where the row with that key is, with `row_with_key`. The key is what the page writes after `key`, such as the row's id. Answer from a table by id, with `LOOM_ROW_FOUND` and the row's place, or with `LOOM_ROW_NOWHERE`. `CHATS` is the id that you gave the list:

```c
static LoomRowPlace row_with_key(void* context, uint64_t list, const LoomValue* key, uint64_t* row)
{
    if (list != CHATS || key->kind != LOOM_VALUE_INT) {
        return LOOM_ROW_UNKNOWN;
    }
    return index_of_chat(context, key->as.integer, row) ? LOOM_ROW_FOUND : LOOM_ROW_NOWHERE;
}
```

The engine reads that row and compares its key, so a wrong place never scrolls to a wrong row. `LOOM_ROW_NOWHERE` is believed: nothing is read. After a wrong place or `LOOM_ROW_UNKNOWN`, and when `row_with_key` is left out, it reads the rows from the first on, at most 10,000 for each id and key in an update. A row further down isn't found then. Like `read_rows`, it must be quick and change nothing.

Setting a state the page doesn't have fails. The page hears nothing of the app's own changes: `loom_view_set` brings no `LOOM_EVENT_STATE`.

## 9. Pass on input

| Input | Call | What comes back |
| --- | --- | --- |
| Mouse, touch, pen, wheel, pinch | `loom_view_pointer(view, &pointer, &result)` | Whether the page used it, what is under it, which list should scroll, and whether the page keeps the pointer until it is up |
| Keys | `loom_view_key(view, &key, &result)` | Used, unused, or Tab leaving the page forward or back |
| The keyboard comes to the page | `loom_view_focus(view, now, LOOM_FOCUS_FIRST, 0, LOOM_NO_INDEX, &focused)` | What took focus, or 0 when nothing did |
| `LOOM_POINTER_FOCUSES` came back, on a press, or on a finger's tap or drag, and the app gave the page the keyboard | `loom_view_focus(view, now, LOOM_FOCUS_PRESSED, 0, LOOM_NO_INDEX, &focused)` | What was pressed, or 0 when nothing there takes the focus |
| A list the app scrolled | `loom_view_scrolled(view, now, scroll, at, rest)` | |
| A control or field the app draws changed | `loom_view_changed(view, now, item, &value, done)` | |

A finger scrolls the list that `result.scroll` names, unless `result.flags` keeps it for the page. The page can also keep a finger or a pen later, when it has held a row until it lifted or a view until its menu opened: `update->keeps_pointer` is then true, and `update->kept_pointer` is its id, until it is up or cancelled. Don't scroll a list with it meanwhile.

Pass on the input that is waiting before you update. A finger that went up in time still counts as holding if the update runs first, so a short tap could open a menu or lift a row. Give every pointer an `id` of its own, whatever its kind: a mouse and a finger can't both be 0.

Keys go by name: `"return"`, `"space"`, `"tab"`, `"left"`, a letter in lower case, and the others `loom.h` lists. Send the page every key with such a name while it or one of its fields has the keyboard, and do what the app would have done with those the page didn't use. Take the app's own shortcuts first.

The engine keeps the focus. `update->focused` is what has it, and the app draws the ring around it, at `loom_view_corners`. After `LOOM_FOCUS_PRESSED`, draw no ring until the page uses a key. An app that leaves the keyboard where it is on a press doesn't make that call, and the press then moves no focus.

## 10. When something fails

Every call returns a `LoomStatus`:

| Status | Meaning |
| --- | --- |
| `LOOM_OK` | It worked. |
| `LOOM_BAD_CALL` | A mistake in the app, such as a call from another thread. `loom_error()` says which. |
| `LOOM_BAD_PAGE` | A mistake in the page. `loom_error()` says where. |
| `LOOM_PAGE_FAILED` | The engine had a fault. The view has stopped for good: every later call on it fails the same way. The app and its other views go on. |

`loom_error()` is the last error of the calling thread, until its next call.

## 11. Close it

Take the last events, then free the view:

```c
take_events(view);
loom_view_free(view);
```

Freeing a view ends its sources, through `unsubscribe`, and forgets its text layouts, through `forget_text`, so both must still work then. The calls it was waiting for aren't cancelled one by one. A view that failed is freed the same way.

## A complete example

[`tests/abi/c/view.c`](../../tests/abi/c/view.c) runs a page from C as an app does: functions, strings and formats, a source and its values, `loom_view_set`, `loom_view_send`, an `await` answered and one failed, a change of language, a reload, watched states, and freeing the view.
