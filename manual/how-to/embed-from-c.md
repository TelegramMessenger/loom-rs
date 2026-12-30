# Put a page in an app from C

This guide shows an app in C or C++ how to run a page: load it, answer what it asks, draw what it gives, pass on input, and close it. Every function and type is in [`loom.h`](../../include/loom.h), and its comments are the reference. [The interface](../../docs/INTERFACE.md) says how the parts work together and why.

**In a XAML app on Windows** the presenter does all of this. Use [the guide for C#](embed-from-csharp.md).

The C on this page is one small program, from top to bottom. It leaves the drawing out.

## How it fits together

| Part | What it is |
| --- | --- |
| `LoomPage` | A compiled page. Any number of ports can show it, on any thread. |
| `LoomContext` | What the pages of one thread share: the app's answers, and the queue of events |
| `LoomRoot` | A window. All its pages are updated together, once a frame. |
| `LoomPort` | A place in the window that shows a page |

**The engine never acts by itself.** It has no thread and no timer, and runs only inside a call of the app. It draws nothing either: it gives the app a list of finished items. [How a page runs](../explanation/how-a-page-runs.md) has the whole picture.

An app can also give each page a view of its own, with the `loom_view_…` functions of [`views/loom.h`](../../include/views/loom.h). An app includes one of the two files. [Views](../../docs/INTERFACE.md#views) says what they do differently. A new app takes ports.

## 1. Link the engine

The engine is the Rust crate `loom-engine`, in [`engine`](../../engine).

- **If the app has a Rust library**, add `loom-engine` to it. An app has only one such library, since each carries its own copy of Rust's standard library.
- **If not**, build the engine as a library of its own:

```sh
cargo rustc -p loom-umbrella --lib --release --crate-type cdylib --crate-type staticlib
```

That makes `loom_umbrella.dll` with its import library on Windows, `libloom_umbrella.so` on Linux and `libloom_umbrella.dylib` on macOS, each with a static library beside it, in `target/release`.

On macOS and iOS, the Rust library of the app takes the engine's allocator, unless it has one of its own. Apple's keeps the memory of a large block that grew, also after it was freed. The library above already has it:

```rust
#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;
```

`loom.h` is C11 and C++17.

## 2. Write a page and load it

This page uses each way in which a page and its app talk:

<!--
given id 7
delivers 3
shows 3 unread
tap Search
tells await chats.search["tea"]
answers ["Tea"]
shows 1 found
tap Close
tells emit closed[7]
-->
```loom
extern library chats {
    func title(id: int) -> string
    action open(id: int)
    source unread(id: int) -> int
    async func search(text: string) -> [string]
}

component ChatPage(id: int) {
    event closed(id: int)
    state unread = 0 from chats.unread(id)
    state found: [string] = []

    public func clear() { found = [] }

    VStack(spacing: 8) {
        Text(chats.title(id)).onTap { chats.open(id) }
        Text("\(unread) unread")
        Button("Search").onTap { found = await chats.search("tea") }
        Text("\(found.count()) found")
        Button("Close").onTap { emit closed(id) }
    }
}
```

[`loom-compile`](../reference/loom-compile.md) turns it into a `.loomp` file while the app builds. The app loads the bytes of that file:

```c
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "loom.h"

static LoomString text(const char* s)
{
    LoomString string = {s, strlen(s)};
    return string;
}

static void complain(const char* what)
{
    LoomString why = loom_error();
    fprintf(stderr, "%s: %.*s\n", what, (int)why.size, why.data);
}

static LoomPage* load(const void* bytes, size_t size)
{
    LoomPage* page = NULL;
    if (loom_page_load(bytes, size, text("chat"), &page) != LOOM_OK) {
        complain("The page doesn't load");
    }
    return page;
}
```

The engine copies what it needs, so the app can free the bytes at once. The name, here `chat`, stands in front of every error about the file.

## 3. Answer the engine

The engine asks through the functions of a `LoomApp`. These are the rules for all of them:

- **Answer at once**, with `loom_answer`. It copies the value. No answer counts as nothing.
- **Don't call the engine back.** Such a call fails, but for `loom_answer` and the few that `loom.h` names. `measure` may use other ports.
- **Don't throw.** An exception that reaches the engine ends the app. Say `loom_answer_failed` instead.
- **Be quick.** Texts are measured over and over, and a function of the app is asked whenever the page needs its value.

```c
typedef struct App {
    LoomContext* context;
    LoomRoot root;
    LoomPort port;
    bool needs_update;
    double next_update;
    uint64_t unread;
} App;

enum { TITLE, OPEN, UNREAD, SEARCH };

static const LoomString functions[] = {
    {"chats.title", 11},
    {"chats.open", 10},
    {"chats.unread", 12},
    {"chats.search", 12},
};

static void call(void* context, const LoomCaller* caller, uint32_t function, const LoomValue* arguments, size_t count,
                 LoomAnswer* answer)
{
    (void)context, (void)caller, (void)count;
    if (function == TITLE) {
        LoomValue title = {.kind = LOOM_VALUE_STRING};
        title.as.string = arguments[0].as.integer == 7 ? text("Ann") : text("Unknown");
        loom_answer(answer, &title);
    }
}

static void subscribe(void* context, const LoomCaller* caller, uint64_t subscription, uint32_t function,
                      const LoomValue* arguments, size_t count, LoomAnswer* answer)
{
    App* app = context;
    (void)caller, (void)arguments, (void)count;
    if (function == UNREAD) {
        LoomValue first = {.kind = LOOM_VALUE_INT, .as.integer = 3};
        app->unread = subscription;
        loom_answer(answer, &first);
    }
}

static void unsubscribe(void* context, uint64_t subscription)
{
    App* app = context;
    if (app->unread == subscription) {
        app->unread = 0;
    }
}

static void measure_text(void* context, const LoomText* what, LoomTextSize* size)
{
    double longest = 0;
    (void)context;
    for (size_t i = 0; i < what->run_count; ++i) {
        longest += 0.5 * what->runs[i].font.size * what->text_scale * (double)what->runs[i].text.size;
    }
    size->width = fmin(longest, what->max_width);
    size->height = 20 * what->text_scale;
    size->baseline = size->last_baseline = 15 * what->text_scale;
    size->lines = 1;
    size->line_end = size->width;
}

static void forget_text(void* context, uint64_t layout)
{
    (void)context, (void)layout;
}

static void fault(void* context, const LoomFault* what)
{
    (void)context;
    fprintf(stderr, "%.*s:%u: %.*s\n", (int)what->at.file.size, what->at.file.data, what->at.line,
            (int)what->message.size, what->message.data);
}

static void wake(void* context, LoomRoot root)
{
    App* app = context;
    (void)root;
    app->needs_update = true;
}
```

**`functions` lists every function that a page may ask for**, by its full name. In `call`, `subscribe` and the events, `function` is the index in that list. An `extern` in a library has the library's name in front, `chats.title`. One outside of a library has the path of its file, from the folder of all pages: `parts/bubble.loom.title`. [The contract](../reference/contract.md#a-function) lists them. A page that asks for another one doesn't open.

A callback that no page needs can stay empty:

| Callback | Answers | Without it |
| --- | --- | --- |
| `measure_text` | How large a text is, in the app's fonts | Texts take no room |
| `text_at` | Which run of a text is at a point | Links in a text can't be pressed |
| `forget_text` | Nothing. No port has the text with this `layout` any more. | |
| `measure` | How large a picture, a control, a field or a view of the app wants to be | Controls have a size of the engine's own. A picture or a view of the app has none, and needs a `.frame`. |
| `call` | What a function gives | It gives the empty value of its type |
| `subscribe`, `unsubscribe` | The first value of a source, and that nobody follows it any more | The state keeps its first value |
| `read_rows` | [Rows of a long list](#a-long-list) | The rows are there, without their values |
| `row_with_key` | Where the row with a key is | The engine reads the rows until it finds it, at most 10,000 |
| `string` | [The app's text for a key](#texts-numbers-and-dates) | The page shows the key |
| `format` | [A number or a date, written for people](#texts-numbers-and-dates) | The page gets an empty text |
| `port_at` | Where a port is in the window, for [a view that flies](../reference/language/motion.md#matchedgeometry) from one port to another | It comes and goes as any other |
| `fault` | Nothing. A [mistake](#when-something-goes-wrong) stopped a part of a page. | |
| `wake` | Nothing. The window needs an update on its next frame. | |

**Measure as you draw.** The engine lays out with what `measure_text` says. The sizes in a text's runs are without the user's text size: multiply them, and the line height, by `text_scale`. As long as `layout` is the same, the size for one `max_width` is too, so the app can keep what it made for it and draw with that.

## 4. Open a page

```c
static const LoomNamedColor colors[] = {
    {.name = {"text", 4}, .color = 0xff111111},
    {.name = {"accent", 6}, .color = 0xff2080f0},
};

static const LoomNamedFont fonts[] = {
    {.name = {"body", 4}, .font = {.family = {"Segoe UI", 8}, .size = 14, .weight = 400}},
};

static bool start(App* app)
{
    LoomApp answers = {
        .context = app,
        .measure_text = measure_text,
        .forget_text = forget_text,
        .call = call,
        .subscribe = subscribe,
        .unsubscribe = unsubscribe,
        .fault = fault,
        .wake = wake,
        .functions = functions,
        .function_count = 4,
    };
    LoomEnvironment environment = {.colors = colors, .color_count = 2, .fonts = fonts, .font_count = 1};
    LoomRootSettings window = {.scale = 1.5, .active = true};
    if (loom_context_create(LOOM_INTERFACE, &answers, &app->context) != LOOM_OK ||
        loom_context_environment(app->context, &environment) != LOOM_OK ||
        loom_root_create(app->context, &window, &app->root) != LOOM_OK) {
        complain("Loom doesn't start");
        return false;
    }
    return true;
}

static bool open_page(App* app, const LoomPage* page, double width, double height)
{
    LoomValue id = {.kind = LOOM_VALUE_INT, .as.integer = 7};
    if (loom_port_create(app->context, app->root, page, 1, &app->port) != LOOM_OK) {
        complain("The page doesn't open");
        return false;
    }
    loom_port_set(app->context, app->port, 0, text("id"), &id);
    loom_port_resize(app->context, app->port, width, height);
    return true;
}
```

- **One context for a thread**, with all its windows. A call from another thread fails.
- `LOOM_INTERFACE` is the version of `loom.h` that the app was built with. If the engine has another one, there is no context.
- **The environment needs the color `text`**, before the first update. [More about colors and fonts](#colors-fonts-and-the-users-settings).
- `scale` is how many pixels a point is: 1.5 at 150%. Everything else is in points.
- The `1` is the port's `tag`, a number of the app's own. It comes back with every question and event of that port.
- **A page waits for each parameter that has no default.** Until the app has set them all, the port shows nothing. `why` in its `LoomPortFrame` names what is missing.
- **`INFINITY` for a height or a width** means that the port takes the size of its content. The frame says what it became. An app that has to know at once asks `loom_port_measure`. A list or a `ScrollView` in it grows only up to `largest` in [the window's settings](#colors-fonts-and-the-users-settings), and then scrolls. A `Pager` ends there too. A long list leaves room for the views around it, so that the whole page fits.

## 5. Update on each frame

The engine calls `wake` when a window needs an update. The app then calls `loom_root_update` on that window's next frame, and also when the time in `next` has come:

```c
static void draw(const LoomPortFrame* port);
static void take_events(App* app, double now);

static void frame(App* app, double now, double utc)
{
    const LoomUpdate* update = NULL;
    if (!app->needs_update && now < app->next_update) {
        return;
    }
    app->needs_update = false;
    if (loom_root_update(app->context, app->root, now, utc, &update) != LOOM_OK) {
        complain("The window can't be updated");
        return;
    }
    for (size_t i = 0; i < update->frame->port_count; ++i) {
        draw(&update->frame->ports[i]);
    }
    app->next_update = update->next;
    loom_frame_free(update->frame);
    take_events(app, now);
}
```

- **`now` is when the frame will be on the screen**, in seconds, on a clock that only goes forward. Every other call with a time uses the same clock.
- **`utc` is the time of day at that moment**, in seconds since 1970. The page reads it as [the time](../reference/language/time.md#the-clock).
- `next` is `INFINITY` when nothing is due.
- `wake` only asks for a frame. Don't update inside of it.
- **Give each frame back**, once for each update that gave it. Until then it stays as it is, and any thread can read it, so an app can draw it on a thread of its own. Give it back before the next update if you can: then the engine changes its items in place.

## 6. Draw the items

A port's `places` are the whole page as a flat list. An item comes before what is inside it, and is drawn under that and under what follows:

```c
static void draw(const LoomPortFrame* port)
{
    if (port->state != LOOM_PORT_READY) {
        fprintf(stderr, "%.*s\n", (int)port->why.size, port->why.data);
    }
    for (size_t i = 0; i < port->place_count; ++i) {
        const LoomPlace* place = &port->places[i];
        const LoomItem* item = place->item;
        printf("%u in %d at %g, %g: %g by %g\n", (unsigned)i, (int)place->parent, item->frame.x, item->frame.y,
               item->frame.width, item->frame.height);
        if (item->kind == LOOM_ITEM_TEXT) {
            printf("  %.*s\n", (int)item->as.text->runs[0].text.size, item->as.text->runs[0].text.data);
        }
    }
}
```

| In a `LoomItem` | What it is |
| --- | --- |
| `id` | Its number, which stays as long as the item does |
| `frame` | Where it is in its parent, in points. Each edge is on a whole pixel. |
| `style` | Background, border, corners, shadow, opacity, transform, or null |
| `animations` | How each value gets to where it is now |
| `modifiers` | [The app's own modifiers](#modifiers-of-the-apps-own) |
| `sticky`, `lift`, `swipe` | How a header stays in sight, where a dragged row is drawn, and [what a swipe shows](../reference/language/lists.md#swipe-actions) |
| `kind`, `as` | What it is, and what it holds |

| Kind | What the app does |
| --- | --- |
| `LOOM_ITEM_GROUP` | Draws the style |
| `LOOM_ITEM_TEXT` | Draws the runs in `bounds`, as it measured them |
| `LOOM_ITEM_IMAGE`, `LOOM_ITEM_PATH` | Draws it |
| `LOOM_ITEM_CONTROL` | Draws a switch, a slider or another control in its own look, with the value that the engine keeps |
| `LOOM_ITEM_FIELD` | Puts its own text field there |
| `LOOM_ITEM_CONTENT` | Draws or puts there what [a `Surface` or a `Port`](#views-of-the-apps-own) names |
| `LOOM_ITEM_SCROLL` | [Scrolls](#scrolling) what is inside |
| `LOOM_ITEM_SCENE` | Pages have no 3D scenes yet |

**An item already has its final values.** The animations say how it gets there, with key frames, and the app plays them. `loom_curve_at` works out a curve. An app that plays none still shows the right page.

An item with `LOOM_IS_LEAVING` in its `flags` is no longer on the page, and stays in the frame until its transition is over. `moving_until` in the frame is when the last animation ends, so an app that plays them itself knows how long to draw.

**What changed** is in `update->ports`: for each port that changed, the items that were added, moved or restyled, in `changes`, and the ids of those that are gone, in `removed`. An app that draws everything again can ignore it. One that keeps an object for each item touches only those. The address of an item doesn't tell whether it changed.

## 7. Take the events

What a page wants done waits in a queue. Read it after every call that can run a page, not only after an update, since events don't call `wake`:

```c
static void take_events(App* app, double now)
{
    const LoomEvent* event;
    while ((event = loom_context_next_event(app->context)) != NULL) {
        switch (event->kind) {
        case LOOM_EVENT_NAMED:
            printf("The page says %.*s\n", (int)event->name.size, event->name.data);
            break;
        case LOOM_EVENT_CALL:
            if (event->function == OPEN) {
                printf("Open chat %lld\n", (long long)event->arguments[0].as.integer);
            } else if (event->function == SEARCH) {
                LoomValue tea = {.kind = LOOM_VALUE_STRING, .as.string = text("Tea")};
                LoomValue found = {.kind = LOOM_VALUE_ITEMS, .as.items = {&tea, 1}};
                loom_context_answer(app->context, now, event->call, &found, false);
            }
            break;
        case LOOM_EVENT_FAILED:
            fprintf(stderr, "The page didn't catch an error\n");
            break;
        default:
            break;
        }
        loom_event_free(app->context, event);
    }
}
```

| Event | What happened |
| --- | --- |
| `LOOM_EVENT_NAMED` | The page's [`emit`](../reference/language/actions.md#events-of-the-page), by `name`, or a [link](../reference/language/text.md#onlink) that the page leaves to the app: `link`, with its address |
| `LOOM_EVENT_CALL` | The page asks for an `action`, or waits for an `async func`: then `call` isn't 0 |
| `LOOM_EVENT_CANCEL` | The page no longer waits for `call` |
| `LOOM_EVENT_FAILED` | An `await` failed, and the page has no `catch` for it. The argument is the error. |
| `LOOM_EVENT_STATE` | A state that [the app watches](#8-give-the-page-its-data) has another value |
| `LOOM_EVENT_SCROLL`, `LOOM_EVENT_GLIDE` | [A list should move](#scrolling) |
| `LOOM_EVENT_FOCUS` | The keyboard should go to `item`, to the page, or back to the app |
| `LOOM_EVENT_CHOOSE` | The user opens the combo box `item`: show its titles |

The app can do anything here, also close the page. Nothing of the page is running.

**An `async func`** stops the page's action at the `await`, and the rest of the page goes on. The answer may come later, on the context's thread. With `true` at the end, the value is the error that the page catches. A call that nobody answers fails after 60 seconds, unless the page [says otherwise](../reference/language/time.md#waiting).

## 8. Give the page its data

| To | Call |
| --- | --- |
| Set a parameter | `loom_port_set` |
| Hear when the page changes a [`$` parameter](../reference/language/components.md#a-parameter-that-the-component-changes) | `loom_port_watch` with its name, and then `LOOM_EVENT_STATE` |
| Call a [`public func`](../reference/language/actions.md#calls-from-the-app) | `loom_port_send` |
| Give a source its next value | `loom_context_deliver` |
| Answer an `await` | `loom_context_answer` |
| Say that something the app draws wants another size | `loom_port_size_changed` |

```c
static void more_unread(App* app, double now, int64_t unread)
{
    LoomValue value = {.kind = LOOM_VALUE_INT, .as.integer = unread};
    if (app->unread) {
        loom_context_deliver(app->context, now, app->unread, &value);
    }
}

static void clear(App* app, double now)
{
    if (loom_port_send(app->context, app->port, now, text("clear"), NULL, 0) != LOOM_OK) {
        complain("The page has no clear()");
    }
}
```

The engine copies each value. The app doesn't hear of its own `loom_port_set`.

This is how a type of the page looks in C:

| In the page | `LoomValue` |
| --- | --- |
| `bool`, `int`, `number`, `string` | `LOOM_VALUE_BOOL`, `LOOM_VALUE_INT`, `LOOM_VALUE_NUMBER`, `LOOM_VALUE_STRING` |
| `date` | A number: seconds since 1970 |
| `color` | A string: a name of the app's, or `#rrggbb` or `#rrggbbaa` |
| `image`, `font`, `material` | A string: the name |
| `[T]` | `LOOM_VALUE_ITEMS`, or [a long list](#a-long-list) |
| `T?` | `LOOM_VALUE_NONE`, or the value |
| A `type` | `LOOM_VALUE_RECORD`, with a field for each of its fields |
| `[string: T]` | `LOOM_VALUE_RECORD`, with a field for each key |
| A case of an `enum` | A string: the name of the case |
| A case that holds a value | A record: `$enum` with the name of the enum, `$case` with that of the case, and `$payload` with what it holds |

[The contract](../reference/contract.md) of a page lists all its parameters, events and functions with their types, so that a program can write this code. The C# generator does that.

### A long list

A list with thousands of rows, such as all chats, stays in the app. The page gets a `LOOM_VALUE_LONG_LIST` with an `id` that the app chooses, and a `size`. In the page it is a parameter as any other, `chats: [Chat]`. The page can loop over it and count it, and the app sorts and filters.

```c
enum { CHATS = 1 };

static void read_rows(void* context, const LoomCaller* caller, uint64_t list, uint64_t first, uint64_t count,
                      LoomAnswer* answer)
{
    LoomValue rows = {.kind = LOOM_VALUE_ITEMS};
    LoomValue* ids = calloc((size_t)count, sizeof(LoomValue));
    (void)context, (void)caller, (void)list;
    if (!ids) {
        loom_answer_failed(answer, text("no memory"));
        return;
    }
    for (uint64_t i = 0; i < count; ++i) {
        ids[i].kind = LOOM_VALUE_INT;
        ids[i].as.integer = (int64_t)(first + i);
    }
    rows.as.items.data = ids;
    rows.as.items.size = (size_t)count;
    loom_answer(answer, &rows);
    free(ids);
}

static LoomRowPlace row_with_key(void* context, const LoomCaller* caller, uint64_t list, const LoomValue* key,
                                 uint64_t* row)
{
    (void)context, (void)caller;
    if (list != CHATS || key->kind != LOOM_VALUE_INT) {
        return LOOM_ROW_UNKNOWN;
    }
    *row = (uint64_t)key->as.integer;
    return LOOM_ROW_FOUND;
}

static void row_changed(App* app, double now, uint64_t row)
{
    uint64_t first, count;
    if (loom_port_rows_held(app->context, app->port, CHATS, row, &first, &count) && first == row) {
        LoomRowChange change = {.first = row, .removed = 1, .added = 1};
        loom_port_rows_changed(app->context, app->port, now, CHATS, &change, 1);
    }
}
```

- **Tell the engine of every row that comes or goes**, with `loom_port_rows_changed`. A row that moves is removed and added. Its `key` in the page says that it is the same.
- **A row with other content** has to be told only while the engine holds it, as above. The engine reads any other row when it needs it.
- `row_with_key` is for [`scroll.toRow`](../reference/language/lists.md#scrollto). The engine compares the key of the row that it finds there, so a wrong place scrolls to no wrong row. It believes `LOOM_ROW_NOWHERE`.
- If one row can't be read, name it with `loom_answer_row_failed`. The others are shown.

## 9. Pass on input

Pass on what is waiting before the update of the window, or a short tap may count as a long press.

```c
static LoomPointerFlags press(App* app, double now, double x, double y, bool down)
{
    LoomPointer pointer = {
        .action = down ? LOOM_POINTER_DOWN : LOOM_POINTER_UP,
        .kind = LOOM_POINTER_MOUSE,
        .button = LOOM_BUTTON_LEFT,
        .clicks = 1,
        .position = {x, y},
        .time = now,
    };
    LoomPointerResult result = {0};
    loom_port_pointer(app->context, app->port, &pointer, &result);
    if (result.flags & LOOM_POINTER_FOCUSES) {
        loom_port_focus(app->context, app->port, now, LOOM_FOCUS_PRESSED, 0, LOOM_NO_INDEX, NULL);
    }
    take_events(app, now);
    return result.flags;
}
```

**The pointer.** Positions are in the port. Pass on every move, press, release, turn of the wheel and pinch.

- Each pointer has an `id` that no other has at the same time, whatever its kind.
- `result.item` is what is under it, `result.cursor` the cursor to show, and `result.scroll` the list to scroll.
- With `LOOM_POINTER_KEEPS`, the page has the pointer until it is up. Don't scroll with it. With `LOOM_POINTER_KEEPS_ACROSS` or `LOOM_POINTER_KEEPS_DOWN`, that holds for one direction.
- The page can also take a finger later, when it held a row until it lifted. `keeps_pointer` in the update says so.

**Keys** go to `loom_port_key` by name: `return`, `space`, `left`, or a letter. `loom.h` lists them. Take the app's own shortcuts first, then send the page each key while it has the keyboard. The app does what it always does with a key that comes back as `LOOM_KEY_UNUSED`. `LOOM_KEY_LEAVES_FORWARD` and `LOOM_KEY_LEAVES_BACK` mean that Tab goes on after the page or before it.

**The focus** is the engine's. When Tab comes to the page, call `loom_port_focus` with `LOOM_FOCUS_FIRST`, or `LOOM_FOCUS_LAST` for Shift+Tab. `focused` in the `LoomPortFrame` says what has it, and `loom_port_corners` where to draw the ring. After a press, call it with `LOOM_FOCUS_PRESSED`, as above, if the app gives the page the keyboard for a press, and show no ring until the page uses a key. When the keyboard leaves the page, call it with `LOOM_FOCUS_NONE`.

**The app's controls and fields.** When the user changes one, call `loom_port_changed` with its new value. `done` is Return in a field.

### Scrolling

The app scrolls, with whatever its system has. What is inside a list is placed as if it were scrolled to 0. `min` and `max` say how far it goes, and `min` can be below 0.

- **Say where a list is** with `loom_port_scrolled`: where it is now, and where it will come to rest. The engine builds the rows around that. `ready_from` and `ready_to` say how far they reach.
- `LOOM_EVENT_SCROLL` asks to scroll to a place, over some time or at once.
- `LOOM_EVENT_GLIDE` asks to move at a speed, up to a place: a dragged row is held at the end of the list.
- An item with `sticky` stays in sight while its list moves. The app keeps it there.

## Colors, fonts and the user's settings

A page writes [names](../reference/language/app.md#names), and the environment says what they are. Set it again whenever something in it changes. Each window then follows in its next update.

```c
static void dark(App* app, bool is_dark)
{
    static const LoomStop stops[] = {{0.33, 0x29000000}, {1, 0x0f000000}};
    static const LoomEdgeGradient line = {.from = LOOM_EDGE_BOTTOM, .length = 3, .stops = stops, .stop_count = 2};
    LoomNamedColor names[] = {
        {.name = text("text"), .color = is_dark ? 0xffffffff : 0xff111111},
        {.name = text("accent"), .color = 0xff2080f0},
        {.name = text("cardLine"), .color = 0x0f000000, .gradient = &line},
        {.name = text("header"), .color = 0xff2c2c2c, .material = text("acrylic")},
    };
    LoomField radius = {.name = text("bubbleRadius"), .value = {.kind = LOOM_VALUE_INT, .as.integer = 16}};
    LoomEnvironment environment = {
        .colors = names,
        .color_count = 4,
        .fonts = fonts,
        .font_count = 1,
        .values = &radius,
        .value_count = 1,
        .parts = LOOM_ENVIRONMENT_DARK | LOOM_ENVIRONMENT_TEXT_SCALE | LOOM_ENVIRONMENT_LANGUAGE,
        .dark = is_dark,
        .text_scale = 1.25,
        .language = text("it"),
    };
    if (loom_context_environment(app->context, &environment) != LOOM_OK) {
        complain("The environment isn't valid");
    }
}
```

**Colors**

- They are `0xAARRGGBB` in sRGB, not premultiplied.
- `background` is the color behind the page. A row that is dragged is drawn on it.
- A background whose name isn't there isn't drawn, and a text with such a name takes `text`.
- **A `gradient`** is drawn by a border that has the name. Everything else with the name takes the color.
- **A `material`** is a name of the app's own, such as `acrylic`, for a background. With [`.material(.header, else: .card)`](../reference/language/drawing.md#paints), the item has the material of `header` in `LoomStyle.material`, and the color of `card` in `background`. Draw the material, or the color if you can't. With `.header` alone, `background` has the color of `header`.

**Fonts**

- A text without a font takes `body`, and so does one whose font isn't there. Without `body`, it is the app's own font at 13 points.
- A size has to be above 0. The weight goes from 100 to 900. A `line_height` of 0 is the font's own.
- The app measures and draws every text itself. So a family is whatever its text code can find.

**What the page reads as [`env`](../reference/language/app.md#what-the-system-says)** is in the environment too, but for `env.scale` and `env.active`, which are in the settings of the window. `parts` says which of the fields count. [Values of the app's own](../reference/language/app.md#values-that-the-app-sets) go into `values`, by name. A value of another type than the page declares is refused.

**A window or a port can have a part of its own**, with `loom_root_environment` and `loom_port_environment`. The nearest one counts, name by name.

**Give another number in `assets`** when a name of a picture or of a font family stands for something else than before. All pictures and texts then come with the changes.

**The settings of a window** go to `loom_root_settings`, all of them each time:

| Field | What it does |
| --- | --- |
| `scale` | Pixels in a point |
| `active` | The window is in front |
| `screen_reader` | A screen reader is running: each update then describes the page |
| `hold_time`, `drag_distance` | How long a press lasts until it is a long one, and how far it moves until it drags. 0 stands for 0.35 seconds and 3 points. |
| `hover_keeps_press` | What is pressed stays hovered until the release |
| `hover_includes_parents` | What a hovered view is inside of is hovered too |
| `halves_up` | Half a pixel rounds up, as in XAML, and not down |
| `largest` | How large a list, a `ScrollView` or a `Pager` gets at most in a page that takes the size of its content: the size of the window. 0 stands for 2,000 points. `loom_port_largest` gives one port another. |

## Texts, numbers and dates

**[`l10n`](../reference/language/app.md#texts-in-the-users-language)** asks the `string` callback, once for each key with its values:

| In the page | `key` | `arguments` |
| --- | --- | --- |
| `l10n("Send")` | `Send` | None |
| `l10n("Hello", name)` | `Hello` | The name |
| `l10n("Files", count: 3)` | `Files_other` | 3. The app chooses the form for that number. |

```c
static void string(void* context, LoomString language, LoomString key, const LoomValue* arguments, size_t count,
                   LoomAnswer* answer)
{
    char written[64];
    LoomValue value = {.kind = LOOM_VALUE_STRING};
    (void)context, (void)language;
    if (key.size == 11 && !memcmp(key.data, "Files_other", 11) && count == 1) {
        long long files = arguments[0].as.integer;
        snprintf(written, sizeof written, files == 1 ? "%lld file" : "%lld files", files);
        value.as.string = text(written);
        loom_answer(answer, &value);
    }
}
```

- **The app puts the values into its text.** The engine shows the answer as it is.
- Without an answer, the page shows the key, with the values in place of each `%@`.
- When a screen reader is on and rows can be moved, the engine also asks for `Move up`, `Move down`, `Move earlier` and `Move later`.

**The [`format` functions](../reference/language/functions.md#written-for-people)** ask the `format` callback, with a `LoomFormat` that says which one it is. `loom.h` lists what each gets. Each is answered with a string, but for `LOOM_FORMAT_UTC_OFFSET`: that is a number, the user's offset from UTC in seconds.

Both are asked once for each language. Call `loom_context_locale` when the answers change and the language doesn't, such as in another time zone.

## Views and modifiers of the app's own

### Views of the app's own

[`Surface`](../reference/language/drawing.md#surface) and [`Port`](../reference/language/drawing.md#port) both come as a `LOOM_ITEM_CONTENT`, with the name that the page gave. The page lays them out, clips them and moves them as any other view. The app draws in `bounds`, or puts a control there.

If the page gives it no size, the engine asks `measure`. When it wants another size later, call `loom_port_size_changed`.

A `Port` of the language and a `LoomPort` are two things. An app may well show a page in one, though: then `measure` can make that `LoomPort` and ask `loom_port_measure`.

### Modifiers of the app's own

`extern modifier ripple(color: color)` lets a page write `.ripple(color: .accent)`. The item then has it in `modifiers`: a list of lists, each with the name first and then what the page gave. The engine does nothing else with it. When a value changes, the item is in the changes with `LOOM_CHANGE_CONTENT`.

## Screen readers

With `screen_reader` on, each changed port has a `spoken`: what there is to read, in reading order, with its role, its name, its value and what can be done with it. Hand it to the system. When the reader wants something done, call `loom_port_do`. `spoken_changes` and `spoken_removed` say what is new since the last update.

## While you develop

An engine that is built with the feature `compiler` also has `loom_page_compile`. It takes the text of a page, so that an app can show it as it is edited. A release leaves the feature out.

- `prelude` is the text of [the file that all pages share](../reference/language/app.md#names).
- **Give it a `module` function** if a page imports others. It gets the path as the page writes it, and answers with the text. Without one, no page can import.
- `loom_root_reload` puts the new page in place of the old one in every port of a window. States with the same name and kind keep their values, and so does the scroll.

## When something goes wrong

| Status | Means |
| --- | --- |
| `LOOM_OK` | It worked |
| `LOOM_BAD_CALL` | A mistake in the app, such as a call from another thread |
| `LOOM_BAD_PAGE` | A mistake in the page, or a page that this app can't run |
| `LOOM_FAILED` | The engine itself failed. The port, or the window, has stopped for good and can only be freed. Everything else goes on. |
| `LOOM_NOT_READY` | The page needs a size or parameters first |
| `LOOM_GONE` | The port or the window was freed. That never crashes. |

`loom_error()` says more, until the next call on the thread.

**`fault` hears of what a call can't return**: a [mistake while a page runs](../reference/language/files.md#mistakes-while-a-page-runs), an answer that failed, and a failure of the engine. `at` is the file and the line, `stops` how much of the page stopped. `message` is the same for every fault of a kind and can go into a report. `details` can quote what a user wrote, and so can `loom_error()`, so keep both on the device.

## 10. Close it

```c
static void stop(App* app, LoomPage* page, double now)
{
    take_events(app, now);
    loom_port_free(app->context, app->port);
    loom_root_free(app->context, app->root);
    if (loom_context_free(app->context) != LOOM_OK) {
        complain("The app still holds a frame");
    }
    loom_page_free(page);
}
```

- Freeing a port ends its sources with `unsubscribe` and its texts with `forget_text`. Both still have to work then.
- What the page was waiting for isn't cancelled one by one.
- **A port that only leaves the screen for a while** can be hidden with `loom_port_show`. It keeps its states, and its timers and animations stop.
- A context can't be freed while the app holds a frame of it.

[`port.c`](../../tests/abi/c/port.c) runs whole pages from C, as a test: a page with an event, a frame that is held, an answer that failed, and a long list with a row that can't be read.

## Things to know

- **Not written yet**: `loom_frame_sample` gives 0. Play the animations with `loom_curve_at`.
- Of what `measure` answers, the engine reads only the width and the height, and `line_end` of a text isn't read either. Fill them in all the same.
- `loom.h` changes. `LOOM_INTERFACE` grows with every change, so build the app and the engine from the same commit.
