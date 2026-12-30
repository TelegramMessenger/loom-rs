# Interface

How an app and the engine talk to each other. [`loom.h`](../include/loom.h) has every function and type.

The engine is a library with a C interface, so that C++ can use it directly, and C# and other languages can too.

**Not all of it is written yet.** Contexts, roots, ports and frames work. Where `loom.h` says "Not written yet", the engine does less than this page says: `loom_frame_sample`, and some faults of a page. An app can also give each page a view of its own, with the `loom_view_` functions of [`views/loom.h`](../include/views/loom.h). An app includes one of the two files. What only the views do differently is under [Views](#views).

## Basic rules

1. **The engine never does anything by itself.** It has no threads and no timers. It works only when the app calls it, and says when it wants to be called next.
2. **The engine asks, but never acts.** While it works, it may ask the app a question, such as how wide a text is. Whatever the page wants done, such as opening a chat, waits in a queue until the app takes it. So the app can close a page at any moment, even from a click on that page.
3. **A context belongs to one thread**, with everything in it. Contexts on different threads can share a loaded page. Only the functions about pages, `loom_frame_free`, `loom_frame_sample` and `loom_curve_at` work on any thread.
4. **The app never changes what the engine gives it.** It can keep a frame for as long as it wants, and read the rest until the next update.
5. **A callback can't call back.** While the engine asks the app something, a call about any root or port fails, except that `measure` can make ports and use every port that isn't waiting for an answer itself.
6. **A mismatch is an error.** If the app and the engine were built with different versions of the interface, no context can be created.

## The parts

| | What it is | How many |
| --- | --- | --- |
| Context | What talks to the app: its callbacks, the queue of events, the app's strings and formats | One for a thread |
| Root | A window: its frame loop, its scale, and the frame that the app draws | One for each window, also for a popup that is a window of its own |
| Port | A place in the window that shows a page, with a size, a focus and a screen reader's tree of its own | One for each element or widget that shows a page |

A context is a pointer. Roots and ports are numbers that are never used again: a call about one that was freed gives `LOOM_GONE`, and never crashes. An item's id is unique in the whole context.

The app gives each port a `tag`, a number of its own. It comes back with every callback and event about the port, so the app finds its object for the page without a table.

**A port that is hidden**, with `loom_port_show`, keeps its states and its last items. Its timers and animations stop, and its sources go on. It is for an element that has left the window and may come back. Whatever the first update after it is shown again changes is there at once, a scroll too. Only an item that [flies in from another port](#from-one-port-to-another) still moves, key frames that repeat for ever start, and an animation that was under way when the port was hidden goes on if its time isn't over and it still ends at the same place.

## One update

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant E as Engine
    U->>A: clicks
    A->>E: loom_port_pointer
    E->>A: wake: this root needs an update
    Note over A: the next frame
    A->>E: loom_root_update(now, utc)
    E->>A: How big is this text?
    A-->>E: 120 × 16
    E-->>A: a frame, and what changed
    Note over A: draws it
    A->>E: loom_context_next_event
    E-->>A: call "chats.open"
    A->>E: loom_event_free
    A->>E: loom_frame_free, when it draws another
```

1. The app passes on what happened: input, new data, a new size. Each call that can run a page says when it happened, and the engine first runs that port up to then, so what was due before it happens first. No other port runs.
2. When a root needs an update, the engine calls `wake`. The app calls `loom_root_update` on the window's next frame, with the time that the frame will be shown and the time of day.
3. The engine runs every port of the root, lays out what changed and returns a `LoomUpdate`. It also says when it wants the next one, for example when a timer is due.
4. The app draws the frame.
5. The app takes the events, one at a time, until there are none. There is one queue for all windows, and each event says which port it is about.

All times in a context are on one clock that only goes forward. Two windows on displays with different refresh rates each update for their own next frame.

## What the app gets

### Frames

A frame has all that is needed to draw a window: each port with its size, its focus and its items. It never changes. Any thread can read it while the engine makes the next one, so an app can draw it on a thread of its own. The app gives it back with `loom_frame_free`, once for each update that gave it, on any thread. It can outlive its root, but not the context.

- **What didn't change is shared.** An item is the same `LoomItem` in every frame in which it is the same. Where it is in the list is beside it, in `LoomPlace`, since an item that comes or goes moves all those behind it. A port in which nothing changed shares its whole list.
- **Once a frame is given back, the address of an item says nothing** about whether it changed: `changes` does, for all but what is inside an item that leaves. While the app holds a frame that has items of a port, that port makes a new `LoomItem` for each that changes. While it holds none, the port changes them where they are, which is cheaper. So an app that needs a frame only to draw it gives it back before the next update.
- **When nothing changed at all**, the update gives the same frame again, with no changes.
- **A text that is only in a frame which the app still holds** keeps its `layout`. `forget_text` comes when no port and no such frame has it, in a later call on the context's own thread.
- **A port that waits or has failed** says so in its `state`, and why in `why`. The others go on.

### The page

A page is a flat list of items. An item comes before the items inside it, and is drawn under them and under what follows. Each has an id that stays the same while the item exists, a position in its parent, and a style.

| Item | What the app does with it |
| --- | --- |
| Group | Draws its style, if it has one |
| Text, image, path | Draws it |
| Control: switch, slider, progress, spinner, segments | Draws it in the app's own look, a slider with its tick marks `ticks` apart, or without any when `ticks` is 0 |
| Field | Puts the app's own text field there |
| Content | Draws something the engine knows only by name, or puts one of the app's own controls there |
| Scroll | Scrolls what is inside |
| Scene | Draws 3D models |

The engine has already decided everything that depends on the page: which color a hovered button has, which rows exist, what is on top. The app only draws.

### Modifiers of the app's own

A page declares them, or the shared file does: `extern modifier sheen(color: color? = nil)`. It uses them like any other, `.sheen()` or `.sheen(.windowBgOver)`, and the compiler checks the name, the types and the labels of the arguments. The engine does nothing with them: each item gives the app the ones the page put on it, in the page's order, as a list of `[name, arguments...]`, and their values follow the state like any other. What a sheen is, how it starts from the press and what it looks like is the app's.

### What changed

Beside the frame, every update lists the ports in which something changed, and for each the items that were added, moved, restyled or removed. An app that draws by this list uses every update; one that skips an update draws the next frame whole. **An app can also draw the whole page and ignore the list**, as TDesktop does today, or touch only those items, as Unigram needs for the compositor.

### Positions

Positions are in points and in their port, and every edge is on a whole pixel at the root's scale, which is in the app's own pixels. A length is rounded once, as TDesktop rounds it: `v` points are `round(|v| × scale − 0.01)` pixels with the sign put back, and never 0 unless `v` is 0, so half a pixel rounds down and a 1-point line never disappears. An app that sets `halves_up` in the settings of its root has halves round up instead, as XAML does. Lengths are fixed sizes and their limits, padding, margins, spacing and border widths, for every item, an `Image` or a `Surface` too. What a text or a control measures is rounded up to a pixel. Percentages and aspect ratios are taken from the parent's whole pixels and rounded half down. Shares and centring round down, and the pixels a share leaves go one each to the last shares; a grid splits its width once, for every row. Everything else adds whole pixels, so an item's size never depends on where it is, equal lengths are equal in pixels wherever they are, and items that touch never leave a gap. Moving and transformed items aren't rounded.

An item's frame has its padding in it. A text, an image, a control, a field and the app's own content say in `bounds` where they go inside their frame, so that a page can give a field a background with room around the words. A press on the padding is a press on the item.

### Right to left

The app sets `right_to_left` in its environment, and the page is laid out as a mirror of itself: frames, padding, offsets, corners and borders, slides, and lists and scrolls across, which start at their right edge with `min` below zero. `.direction` turns a part of the page back. Every item laid out right to left is marked `LOOM_IS_RIGHT_TO_LEFT`, and the app draws its controls, fields, content and a row's swipe actions that way, a row's `leading` actions on the right. A text carries its direction in `LoomText.right_to_left`: `LOOM_ALIGN_START` is then on the right, and a paragraph with no letter that has a direction reads right to left. `LOOM_ALIGN_NATURAL`, from `.textAlign(.natural)`, puts each paragraph on the side it starts from. A picture with `.mirrored()`, such as a back arrow, has `LoomStyle.mirrored` from right to left: the app mirrors it across the middle of its frame, before its other transforms. Positions the app gives and gets stay as drawn, and a key stays the key that was pressed. A page reads the direction as `env.rightToLeft`. It comes from the environment, and the contract leaves it out.

### Animations

An item always has its final value. An animation says how to get there, as key frames: the property, the values, the curves, when it starts and how long it takes. The app plays it. If the app does nothing, the page is still right.

- There is at most one animation for each property and component of an item, so two of one property play separate components: a frame's x can have one, and its y, width and height another. When one is interrupted, the engine starts a new one from where it was.
- An animation's id tells it apart from the others of the same item. Two items can have the same id: from right to left, the children of a container whose width animates often do. So look an animation up by its item and its id.
- Appearing, leaving and being pressed have their own properties (`fade`, `grow` and `shift`), so they never get in the way of the page's own animations.
- A shadow that an animation fades out stays in the item's style, with its color and an opacity of 0, until the animation ends. The item then changes once more, without it. A shadow's color is always opaque, and its opacity says how strong it is. A shadow whose color is see-through all the way, such as `.clear`, stays in the style with an opacity of 0: at rest that means that there is none to draw.
- A spring or a curve can take an opacity, a fade or a shadow's opacity below 0 or above 1 for a while, and an animation that starts from there has such a first key. A renderer keeps the opacity times the fade between 0 and 1, and a shadow's opacity too.
- From right to left, a child stays beside the right edge of its container. While the container's width animates, the child gets an animation of its x with the same curve: of its frame, or of `shift` or `offset` if its frame already plays another one.
- An item that leaves stays on the page, marked `LOOM_IS_LEAVING`, until its animation ends. What is inside it is marked too, without a change of its own.
- A row that was dropped is marked `LOOM_IS_LANDING` for the 0.25 s it takes to its place, or back when the drag is cancelled. The app draws it above the items beside it, sticky ones too, as it drew the lifted row; without that, the row slides under the next one at the drop. With reduced motion the row is there at once, and nothing is marked.

### From one port to another

An item with `.matchedGeometry` that leaves one port and comes in another of the same root, in the same update, flies between them, as it does inside one page. The engine asks the app where the two ports are, with `port_at`. A root whose pages have no such item never asks and does nothing for this. In a window of one port, the engine asks only when that port is hidden or freed while it shows such an item.

- **A port that is hidden or freed counts as left, and one that is new or shown again as entered.** So opening a page from a list and going back both fly. The engine asks inside `loom_port_show` and `loom_port_free`, while the port's number still means something, and keeps the place until the next update of the root. The other page has to be ready in that update: made, with its size and all states that it needs.
- **The port that the item comes to draws it**, from the first frame on. During the flight it is outside of that port, so the app must not clip it there, and must draw the port above the one that the item left. `flying_until` in `LoomPortFrame` says until when. What clips inside the page still does.
- **An app that can't do this says no**, and the item comes and goes as any other. So does one whose curve nobody gives: the item that comes, or a `withAnimation` or `.contentAnimation` in one of the two ports. `.contentAnimation` doesn't count in a port that is hidden or freed.
- **The places are asked for once.** If the app scrolls or moves a port during a flight, the item moves with the port that it comes to.

### Scrolling

The app scrolls, and tells the engine where each list is and where it will come to rest. The engine prepares rows ahead, and says how far they reach.

- **What is on screen never jumps.** When older messages load above, they take positions below zero, and the start of the list moves. So a list doesn't always start at 0.
- **Headers that stay in sight** are described as data, so they don't lag behind when the compositor scrolls. The app draws them above the items beside them.
- When the page wants to scroll, the app gets an event. While a row is held near the end of a list, the event is a glide: the list moves at a speed, up to where the end of the list comes into sight, until the next one, and the app goes on telling the engine where it is. Any other scroll ends the glide, and once the list rests the engine sends another if the row is still held there.

### 3D

No page can have a scene today, but a file that an earlier version compiled may. A scene has a camera, lights and models. The engine moves the models and animates them like any other item. The app loads them and draws them with its own graphics code, and picks the look by name, such as `gold`. Part of a page can be drawn on a model.

### Screen readers

When one is running, the engine describes the page: the role, name, value and actions of each item, in reading order. The app passes this to the system, and tells the engine what the screen reader wants to do: press an item, open its menu, run one of its own actions, or bring it on screen. A row that can be moved has actions of the engine's, such as "Move up": the engine asks the app's `string` for these four texts, with the English text as the key. Each update says which items were added, changed or removed.

## What the app gives

### Pages

Pages are compiled while the app is built, into a file that the app loads. Compiling from source at run time is only for development: `loom_page_compile` takes a page with its prelude, and a callback that gives the modules it imports. `libraries`, `library_count` and `LOOM_COMPILE_PIXELS` do nothing any more. The compiler runs on a thread of its own with a large stack, one page at a time in the process, and asks for each module on the thread that called it.

**Pixel lengths** are for apps whose pages should calculate as their own widgets do, in whole pixels.

- `12px` is 12 points rounded to whole pixels at the root's scale, by the rule for lengths. A value stays in points, so layout and this interface don't change; `3px + 3px` is 8 pixels at 150%, where `6px` is 9.
- A length adds to a length, multiplies by a number, and divided by a number is part of a pixel, which `floor`, `round` or `ceil` turn back into whole pixels; a length divided by a length, and two lengths compared, work on their pixel counts. `min`, `max`, `clamp` and `abs` keep the unit.
- The compiler knows the unit of every expression. It refuses a length added to or compared with a plain number, and part of a pixel where a length goes.
- A parameter `width: px` holds points, as the app gives them. A calculation takes it as it is, and what comes out is rounded where it becomes a size, a padding or another length. A `let` at the top of a file that names a length is read where it is used.
- Each length a page writes is a hidden state that is set from the scale, and the rounding reads the scale from one more. What depends on a length runs again when the scale changes, and a page with lengths is built at its first `loom_port_resize`, so nothing runs twice when it opens.

### Answers

| The engine asks | The app answers |
| --- | --- |
| How big is this text? | Its size, with the app's fonts, and where its last line ends. The app can keep what it made to measure it, and draw with it. |
| What is at this point of the text? | The link, so that clicks work |
| How big is this image, control or content? | Its size |
| What is the string for this key? | The string, in the language that the engine says. It is asked once for all ports and each language, until `loom_context_locale`. |
| What does this function return? | A value, at once |
| How is this number, percentage, amount, date, size or duration written? | A string, in the language that the engine says. An amount comes in the currency's smallest unit. It is asked once for all ports and each language, until `loom_context_locale`. A date with "Today" or "Yesterday" is asked by each port, and again when the user's day changes. |
| What is the user's offset from UTC at this time? | A number of seconds |
| What does this function return, when the page `await`s it? | A value or an error, later, unless the engine cancels the call first. An error that the page doesn't catch comes back to the app as `LOOM_EVENT_FAILED`, for its log |
| What is the value of this, now and later? | The first value, and each new one when it changes |
| What are rows 200 to 240? | The rows |
| Where in this list is the row with this key? | Its place, that no row has it, or that the app doesn't know. The app can leave this one out |
| Where is this port in its window? | Its top left corner, or that the app can't say or can't draw outside of the port. It is asked only about a port with an item that [flies from one port to another](#from-one-port-to-another), or that could when the port is hidden or freed |

What depends on the page comes with a `LoomCaller`: the root, the port and its tag.

When the app's own code fails while it answers a call, a source or rows, it says so with `loom_answer_failed`. That [stops what asked](#when-something-goes-wrong), and the app hears of it in `fault`, with the words it gave as `details`. A failed answer to anything else counts as no answer. When it could read the other rows, it answers with those and names each one that failed with `loom_answer_row_failed`.

**`line_end` in a text's size** is how far its last line reaches, from the side where the item's direction starts. Something can stand after it on the same line when both fit in the width. A line that is centred or stands at the other side has `INFINITY`.

### The size of a port

The app gives each port a size with `loom_port_resize`. A size within a thousandth of a pixel of a whole pixel counts as that pixel. In a direction where the page's content decides, it gives `INFINITY`, and `LoomPortFrame` says what the port became. When that is another size than before, the app lets its own layout run, and gives `INFINITY` again.

In such a direction a list or a `ScrollView` grows with its rows only up to `largest`, and then scrolls. Without that, a list of 50,000 rows would be built whole. A page that its lists make higher than `largest` is laid out as one with that height: the lists get what the other views leave, and the whole page stays within `largest`. Only what doesn't scroll makes it higher. `largest` is in `LoomRootSettings`, and the app gives the size of its window there, again whenever that changes. `loom_port_largest` gives one port another. Where that is 0, the root's holds, and where that is 0 too, 2,000 points. A page with a size of its own does nothing when `largest` changes. A `Pager` is as high as the page it shows, up to `largest`, and as wide as `largest` where nothing gives it a width. While it turns, the size of such a port may change with each `loom_port_scrolled`.

An app whose layout needs the size at once asks `loom_port_measure`. It lays out that port and no other, and runs no timers. What changed is shown, and animates, in the next update.

### Data

A value is nothing, true or false, a whole number, a number, a string, a list or a record. The C# generator writes a page's values as typed properties, so that nobody has to build them by hand. [How](CSHARP.md).

**A long list, such as the chats, is different.** The app gives only its length, the engine reads the rows it needs, and the app says when rows are added or removed. A page can loop over such a list, but not sort or filter it: the app does that. The app can ask which rows the engine holds, and a row whose content changes needs telling only while it is held: the engine reads any other row when it next needs it. When a page scrolls to a row by its key, the engine asks the app where it is and checks the key of the row there. Without an answer it reads the rows from the first on, at most 10,000 of them.

**The page changes states too**, such as the one behind a switch. The app names the states it wants to hear about with `loom_port_watch`, and gets a `LOOM_EVENT_STATE` with the new value when the page changes one. It hears nothing of its own changes. Several changes in a row are one event, and it comes before any event or call that the page makes after them, so a page that calls an action of the app's, such as `search()`, knows that the app has the text of its field by then.

### The environment

The environment is what a page looks like and how it reads: colors and fonts by name, light or dark, the direction, the size of the user's text and the language. The app sets it for the context, and can set a part of it again for one root or one port. The nearest value counts.

A page reads it as `env.dark`, `env.highContrast`, `env.rightToLeft`, `env.textScale`, `env.reducedMotion` and `env.powerSaving`, and from the settings of its root `env.scale` and `env.active`. A page that reads none of them does nothing when only they change. A page also declares values of its own, such as `environment gap: number = 4`, and reads them as `env.gap`. The app gives them by that name in `values`, and a name that it doesn't give has the page's default. A value that doesn't fit the declared type gives `LOOM_BAD_PAGE` for a new port, and `LOOM_BAD_CALL` for a new environment. `loom_error` then names the place in the value, such as `steps[1]`. The compiled page holds the types for this. They count for each item of a list, each value of a dictionary, each field of a record that a file declares and the value of an enum's case. Of a built-in type, such as `Frame` or `Edge`, the engine checks only the kind, and not its fields or whether it knows the word. An `int` takes 3.0 and refuses 2.5, and only an optional value or field may be missing. Fields that the type doesn't have are ignored. The items of a long list aren't checked.

The context's environment must have the color `text`, which text without a color of its own takes. The engine replaces the names, so the app gets plain colors back.

When the app sets another environment, each root shows all of it in its next update, at once. What has an `.animation` in the page moves to its new value, and the rest has it at once. A `withAnimation` in that update doesn't play. Nothing plays its entrance or its exit, and what was already moving goes on. Key frames that play take the new colors. Nothing starts to move when the port also gets another size, scale, `halves_up` or page in that update, after `loom_context_locale`, or when the user's day changes. States, timers, focus and waiting calls stay. The page asks the app's functions again.

- **Another set of images, or of fonts with the same names,** is another number in `assets`. Every item with an image or a text is then in the changes.
- **The size of the user's text** comes with each text, control, field and content, in `text_scale`. The app applies it, since a system may enlarge small text more than large.
- **The language** comes with them too, for the shapes of letters, and with each question for a string or a format. For new answers in the same language, such as in another time zone, the app calls `loom_context_locale`.
A color can also have a gradient, for the borders that use its name: the edge it starts from, how far it goes and its stops. The engine passes it on as it is, and the renderer lays it on the item.

A color can also name a material, such as an acrylic, which the app knows how to draw. An item whose background is that name, also as the side that `color(light:dark:)` picks, gets the material in `LoomStyle.material`, and the color stays its `background`. The renderer draws the material in place of the color; a renderer that doesn't know the material draws the color. A page can also name the two apart, as `.material(.header, else: .card)`: the item gets the material of `header` and the color of `card`. A color made from the name, such as `.header.opacity(0.5)`, gives the color only, and so do text, borders, dividers and shadows. An environment that adds, changes or removes a material restyles the items that use its name, at once.

The settings of a root say what belongs to the window, the device or the user: the scale, whether a screen reader runs, whether the window is in front, and how the app's own controls behave, so pages feel the same as the rest of the app. That is how long a hold takes and how far a press moves before it becomes a drag (0 keeps the engine's own), whether a pressed item stays hovered until the release, and whether the parents of what is hovered are hovered too. Without the last one only the topmost item under the pointer that takes hover is hovered; with it, every item it is inside that takes hover is hovered as well, as a Qt widget stays hovered while the pointer is over its children.

### Input

The app passes on the mouse, touch and the keyboard, to the port that they are for, before it updates the root. The engine says whether the page used it, what is under the pointer, and which list should scroll. It also says when Tab has left the page, so that the app can move on to its next control.

A finger or a pen on a row that can be moved scrolls the app's list as anywhere else, and the answer to its press doesn't keep it. If it holds still for the hold time, within 10 points of where it went down, the row lifts, and the page keeps the pointer from then on: the port has `keeps_pointer` and the pointer's id in `kept_pointer`, until that pointer is up or cancelled. While it does, the app's lists must not scroll with it, also when the row has gone back before that, such as after Escape. The update's `next` says when the hold is due, so the app needs no timer of its own. The same holds for a finger or a pen on a view with `.onMenu`, whose menu the hold opens; on a row that can be moved, the menu opens when the pointer goes up without having moved. On a `.moveHandle` there is no hold: the answer to the press has `LOOM_POINTER_KEEPS`, as for a drag of the page's own, and `keeps_pointer` stays false.

A key goes by its name in Loom, listed in `loom.h`. The app sends a page every key with such a name while the page or one of its fields has the keyboard, and does what it would have done with those the page didn't use.

The engine keeps what has focus, and the app draws the ring around it. Tab goes from item to item, a list is one stop, and the arrows move among its rows, those that aren't built yet included. The radio buttons of one stack are one stop too, at the chosen one, and the arrows move among them without choosing. A row that can be moved takes the focus itself when Tab stops at nothing in it. An item that takes the focus but that Tab passes, because of the page's `.focusable(false)`, is marked `LOOM_TAB_PASSES`: a page whose items that take the focus are all marked is no Tab stop of the app's. Alt+Shift with an arrow moves the row around the focus by one place, where the page lets its rows be moved, and the page's own keys don't get it. One of the app's own controls, such as a field, has the keyboard itself: the engine says when the keyboard should go there, back to the page or back to the app, and the app says when the control got it some other way. A press moves the focus only if the app gives the page the keyboard for it and says so, with `LOOM_FOCUS_PRESSED`; an app that keeps the keyboard, as a chat app may do in its message field, doesn't. The engine asks for the keyboard with `LOOM_POINTER_FOCUSES`: on the press of the mouse or a pen, and with a finger on the tap or when it drags what it pressed, so that a finger that scrolls takes it from no field. An app that looks at the flag only on a press gives the page no keyboard for a finger. The page's `.onKey` gets a field's keys before the field: Return, the arrows up and down, Tab, Escape, the page keys and shortcuts. A Return without Ctrl or Cmd stays with the field if it has an `.onSubmit` or if the Return adds a line. The app sets `sends` on the Return that sends what was typed, by the user's settings: in a field of several lines, any other adds a line.

Each port has a focus of its own. When the keyboard goes from one port to another, the app says so to both: it clears the focus of the one, and gives it to the other.

The cursor, the tooltip and `keeps_pointer` of a port hold until the port is in an update again.

## When something goes wrong

| What | What happens |
| --- | --- |
| A page that doesn't compile | The app doesn't build |
| A page that asks for something the app doesn't have | It doesn't load. The app's checks catch this first. |
| A page that needs states the app hasn't set | Its port waits, and `why` in its `LoomPortFrame` names every one of them. The other ports go on, and it does once the app has set them all. |
| A page that runs for too long or makes too much | The page goes on without what it asked for, and no limit stops the port. The manual [lists the limits](../manual/reference/language/files.md#limits). |
| An index outside its list, a function that calls too deep, an expression or an action's loop that runs out of steps, or a size that isn't a number | In an action, the action stops. What it changed before stays changed, and what is shown stays. In what a page shows, a row is left out, or the page shows nothing when it isn't in a row, until something that it reads changes. The states stay. The app hears of it in `fault`: the file, the line and the component. That needs a compiled file that says where such mistakes can be. The compiler writes one, but a file compiled by an older version may have none. Without it the index, the function and the expression give nil, the size counts as none, the page goes on, and the app hears nothing. |
| The app's own code fails | The same for a call, with or without such a file. Rows that can't be read are left out until they are read again, such as after `loom_port_rows_changed`: all that were asked for after `loom_answer_failed`, and one after `loom_answer_row_failed`. The other rows keep their states and places. The page of a source that can't be answered shows nothing until the source gives a value or its arguments change. |
| A bug in the engine | That port stops, for good. The app and the other ports go on. A panic in the engine is caught: the app hears of it in `fault`, every later call on that port returns `LOOM_FAILED`, and freeing it still works. A panic in what the ports of a root share stops the root in the same way. `engine` in the fault says where in the engine's code it began. |
| A callback of the app that throws or unwinds into the engine | The app ends. `loom.h` asks that none do. The C# runtime catches the app's exceptions before they get here. In `call` and `subscribe` it answers with `loom_answer_failed` and the exception's message. In `read_rows` it names each row that threw with `loom_answer_row_failed` and gives the others. If it can't count the list, it refuses the whole read with `loom_answer_failed`. |
| A mistake in the app, such as a call from the wrong thread | The call returns an error |

`fault` is called at once, inside the call in which it happened, and `loom_root_update` still gives a frame with everything else. A row or a page that fails tells it once, and again when it starts again and fails again, or fails at another place. Rows that one read couldn't give tell it once together, and a row that failed alone tells it once for each read. An action tells each kind of fault once for each line and port, and again after a reload. Everything in a `LoomFault` but `details` can go into a report that leaves the device: `details` can quote what a user wrote, and so can `loom_error()` and `why`.

## Views

`views/loom.h` has a `LoomView` for each page, in place of a context, a root and a port. What this page says holds for a view too, but for this:

- **A view is on its own.** It has a `LoomApp`, a queue of events, strings and formats of its own. The ids of its items count in the view. Its calls and callbacks are guarded against its own thread and its own callbacks only, so inside a callback of one view the app can call another.
- **What an update gives can be read until the next one.** The items are in `LoomUpdate`, each with its `parent` and `end`, and nothing in it can be used on another thread.
- **An event can be read until the next one is read.**
- **`LoomTheme`** has the colors and fonts, `dark`, `right_to_left`, `less_motion`, and what the settings of a root have. A new theme changes everything at once, also what has an `.animation`. `loom_view_resize` has the scale. The engine doesn't know the size of the user's text or the language.
- **The page goes on after an index outside its list**, or a loop that runs out of steps: the index gives nil, and the loop's action stops. The app hears of each kind once for each line and view.
- **`LOOM_NOT_READY`** comes from `loom_view_update`, and `LOOM_PAGE_FAILED` is `LOOM_FAILED`.

## Why it is this way

| Decision | Instead of | Why |
| --- | --- | --- |
| The app reads a finished frame | Reading the engine's live objects, as the prototype does | The engine can change inside without breaking the apps |
| One root for a window | An engine for each page | One frame loop, one clock, and one renderer for all pages in a window |
| Items are shared between frames, and their places aren't | A list of items made new for each update | A changed item costs itself and 16 bytes for each item of its port, and not a copy of them all. While the app holds no frame, a changed item costs neither |
| Roots and ports are numbers | Pointers | They come and go with windows and elements, and a late call finds nothing instead of freed memory |
| Events wait in a queue | Calling the app at once | A click that closes the page would destroy it while it is running |
| The app says what time it is | The engine's own clock | Animations match the frame that is shown, and tests always give the same result |
| Time only goes forward, and the time of day comes apart | One clock in seconds since 1970 | The system clock can be set back, which would stop timers and hold animations |
| The engine gives plain colors | Color names | It can mix and animate them, and each port can have its own environment |
| Animations are in the engine | In each app, as in the prototype's Qt part | Both apps move the same way, and it is tested once |
| The app scrolls | The engine | The compositor can scroll while the app is busy |
| The rows on screen stay, the start moves | Correcting the position | A correction made while the compositor scrolls is visible as a jump |
| Pages are compiled beforehand | When the app starts | Pages open faster, and mistakes are found earlier |

## Not in the first version

Each of these gets added when a screen needs it: selecting text, drag and drop, pinch and rotate, swiping a row, gradients and paths that change shape, image masks and shaders.

Glass has no plan. Acrylic and similar backgrounds work, because the app names them in its environment and draws them.

## How it was checked

- `loom.h` compiles as C and C++, for 32 and 64 bits, without warnings.
- A test made 24,000 random page updates. It worked out where everything goes in two ways, from the whole page and only from the changes. The results were always the same. It doesn't cover input, text or animations.
