# Interface

How an app and the engine talk to each other. [`loom.h`](../include/loom.h) has every function and type.

The engine is a library with a C interface, so that C++ can use it directly, and C# and other languages can too.

## Basic rules

1. **The engine never does anything by itself.** It has no threads and no timers. It works only when the app calls it, and says when it wants to be called next.
2. **The engine asks, but never acts.** While it works, it may ask the app a question, such as how wide a text is. Whatever the page wants done, such as opening a chat, waits in a queue until the app takes it. So the app can close a page at any moment, even from a click on that page.
3. **A view belongs to one thread.** Views on different threads can share a loaded page.
4. **The app never changes what the engine gives it**, and can read it until the next update.
5. **A mismatch is an error.** If the app and the engine were built with different versions of the interface, no view can be created.

## One update

```mermaid
sequenceDiagram
    participant U as User
    participant A as App
    participant E as Engine
    U->>A: clicks
    A->>E: loom_view_pointer
    E->>A: wake: I need an update
    Note over A: the next frame
    A->>E: loom_view_update(now, utc)
    E->>A: How big is this text?
    A-->>E: 120 × 16
    E-->>A: the page, and what changed
    Note over A: draws it
    A->>E: loom_view_next_event
    E-->>A: call "chats.open"
```

1. The app passes on what happened: input, new data, a new size. Each call that can run the page says when it happened, and the engine first runs the page up to then, so what was due before it happens first.
2. When the engine needs an update, it calls `wake`. The app calls `loom_view_update` on the next frame, with the time that the frame will be shown and the time of day.
3. The engine runs the page, lays it out and returns a `LoomUpdate`. It also says when it wants the next one, for example when a timer is due.
4. The app draws the result.
5. The app takes the events, one at a time, until there are none.

## What the app gets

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

An app's library can declare modifiers next to its functions: `"modifiers": [{"name": "sheen", "parameters": ["color"], "optional": 1}]`. A page that imports the library uses them like any other, `.sheen()` or `.sheen(.windowBgOver)`, and the compiler checks the name, the count and the labels of the arguments. A library can't take a modifier the language has. The engine does nothing with them: each item gives the app the ones the page put on it, in the page's order, as a list of `[name, arguments...]`, and their values follow the state like any other. What a sheen is, how it starts from the press and what it looks like is the app's.

### What changed

Every update also lists the items that were added, moved, restyled or removed. **An app can draw the whole page and ignore this list**, as TDesktop does today, or touch only those items, as Unigram needs for the compositor.

### Positions

Positions are in points, and every edge is on a whole pixel at the view's scale, which is in the app's own pixels. A length is rounded once, as TDesktop rounds it: `v` points are `round(|v| × scale − 0.01)` pixels with the sign put back, and never 0 unless `v` is 0, so half a pixel rounds down and a 1-point line never disappears. An app that sets `halves_up` in its theme has halves round up instead, as XAML does. Lengths are fixed sizes and their limits, padding, margins, spacing and border widths, for every item, an `Image` or `Media` too. What a text or a control measures is rounded up to a pixel. Percentages and aspect ratios are taken from the parent's whole pixels and rounded half down. Shares and centring round down, and the pixels a share leaves go one each to the last shares; a grid splits its width once, for every row. Everything else adds whole pixels, so an item's size never depends on where it is, equal lengths are equal in pixels wherever they are, and items that touch never leave a gap. Moving and transformed items aren't rounded.

An item's frame has its padding in it. A text, an image, a control, a field and the app's own content say in `bounds` where they go inside their frame, so that a page can give a field a background with room around the words. A press on the padding is a press on the item.

### Right to left

The app sets `right_to_left` in its theme, and the page is laid out as a mirror of itself: frames, padding, offsets, corners and borders, slides, and lists and scrolls across, which start at their right edge with `min` below zero. `layoutDirection` turns a part of the page back. Every item laid out right to left is marked `LOOM_IS_RIGHT_TO_LEFT`, and the app draws its controls, fields, content and a row's swipe actions that way, a row's `leading` actions on the right. A text carries its direction in `LoomText.right_to_left`: `LOOM_ALIGN_START` is then on the right, and a paragraph with no letter that has a direction reads right to left. `LOOM_ALIGN_NATURAL`, from `textAlign(.natural)`, puts each paragraph on the side it starts from. An item with `flipsForRightToLeft`, such as a back arrow, has `LoomStyle.mirrored` from right to left: the app mirrors it and everything in it across the middle of its frame, before its other transforms. Positions the app gives and gets stay as drawn, and a key stays the key that was pressed. A page reads the direction as `env.rtl`, a state the view sets from the theme; the app never sets it, and the contract leaves it out.

### Animations

An item always has its final value. An animation says how to get there, as key frames: the property, the values, the curves, when it starts and how long it takes. The app plays it. If the app does nothing, the page is still right.

- There is at most one animation for each property and component of an item, so two of one property play separate components: a frame's x can have one, and its y, width and height another. When one is interrupted, the engine starts a new one from where it was.
- An animation's id tells it apart from the others of the same item. Two items can have the same id: from right to left, the children of a container whose width animates often do. So look an animation up by its item and its id.
- Appearing, leaving and being pressed have their own properties (`fade`, `grow` and `shift`), so they never get in the way of the page's own animations.
- A shadow that an animation fades out stays in the item's style, with its color and an opacity of 0, until the animation ends. The item then changes once more, without it.
- From right to left, a child stays beside the right edge of its container. While the container's width animates, the child gets an animation of its x with the same curve: of its frame, or of `shift` or `offset` if its frame already plays another one.
- An item that leaves stays on the page, marked `LOOM_IS_LEAVING`, until its animation ends.
- A row that was dropped is marked `LOOM_IS_LANDING` for the 0.25 s it takes to its place, or back when the drag is cancelled. The app draws it above the items beside it, sticky ones too, as it drew the lifted row; without that, the row slides under the next one at the drop. With less motion the row is there at once, and nothing is marked.

### Scrolling

The app scrolls, and tells the engine where each list is and where it will come to rest. The engine prepares rows ahead, and says how far they reach.

- **What is on screen never jumps.** When older messages load above, they take positions below zero, and the start of the list moves. So a list doesn't always start at 0.
- **Headers that stay in sight** are described as data, so they don't lag behind when the compositor scrolls. The app draws them above the items beside them.
- When the page wants to scroll, the app gets an event. While a row is held near the end of a list, the event is a glide: the list moves at a speed, up to where the end of the list comes into sight, until the next one, and the app goes on telling the engine where it is. Any other scroll ends the glide, and once the list rests the engine sends another if the row is still held there.

### 3D

A scene has a camera, lights and models. The engine moves the models and animates them like any other item. The app loads them and draws them with its own graphics code, and picks the look by name, such as `gold`. Part of a page can be drawn on a model.

### Screen readers

When one is running, the engine describes the page: the role, name, value and actions of each item, in reading order. The app passes this to the system, and tells the engine what the screen reader wants to do: press an item, open its menu, run one of its own actions, or bring it on screen. A row that can be moved has actions of the engine's, such as "Move up", and a help that names the keys: the engine asks the app's `string` for these six texts, with the English text as the key. Each update says which items were added, changed or removed.

## What the app gives

### Pages

Pages are compiled while the app is built, into a file that the app loads. Compiling from source at run time is only for development: `loom_page_compile` takes a page with its prelude, the app's libraries, and a callback that gives the modules it imports. The compiler runs on a thread of its own with a large stack, one page at a time in the process, and asks for each module on the thread that called it.

**Pixel lengths** are a switch for apps whose pages should calculate as their own widgets do, in whole pixels: `LOOM_COMPILE_PIXELS`, or `loom-compile --pixels`. Off, `12px` doesn't compile, and every page compiles to the same bytes as without the switch.

- `12px` is 12 points rounded to whole pixels at the view's scale, by the rule for lengths. A value stays in points, so layout and this interface don't change; `3px + 3px` is 8 pixels at 150%, where `6px` is 9.
- A length adds to a length, multiplies by a number, and divided by a number is part of a pixel, which `floor`, `round` or `ceil` turn back into whole pixels; a length divided by a length, and two lengths compared, work on their pixel counts. `min`, `max`, `clamp` and `abs` keep the unit.
- The compiler knows the unit of every expression. It refuses a length added to or compared with a plain number, part of a pixel where a length goes, a length mixed with a value whose type it doesn't know (declare it, `: px`), `floor` of a value that may be a length, and a state that starts from a length.
- A `state width: px = 0` holds points, as the app sets them; read as a length, it is rounded at the view's scale, also after the scale changes. A top-level `let` that names a length is read where it is used, and so is a module's.
- Each length a page writes is a hidden state the view sets from its scale, and the rounding reads the scale from one more. What depends on a length runs again when the scale changes, and a page with lengths is built at its first `loom_view_resize`, so nothing runs twice when it opens.

### Answers

| The engine asks | The app answers |
| --- | --- |
| How big is this text? | Its size, with the app's fonts. The app can keep what it made to measure it, and draw with it. |
| What is at this point of the text? | The link, so that clicks work |
| How big is this image, control or content? | Its size |
| What is the string for this key? | The string, in the user's language. It is asked once, until the language changes. |
| What does this function return? | A value, at once |
| How is this number, percentage, amount, date, size or duration written? | A string, in the user's language. An amount comes in the currency's smallest unit. It is asked once, until the language changes. |
| What is the user's offset from UTC at this time? | A number of seconds |
| What does this function return, when the page `await`s it? | A value or an error, later, unless the engine cancels the call first. An error that the page doesn't catch comes back to the app as `LOOM_EVENT_FAILED`, for its log |
| What is the value of this, now and later? | The first value, and each new one when it changes |
| What are rows 200 to 240? | The rows |
| Where in this list is the row with this key? | Its place, that no row has it, or that the app doesn't know. The app can leave this one out |

### Data

A value is nothing, true or false, a whole number, a number, a string, a list or a record. The C# generator writes a page's values as typed properties, so that nobody has to build them by hand.

**A long list, such as the chats, is different.** The app gives only its length, the engine reads the rows it needs, and the app says when rows are added or removed. A page can loop over such a list, but not sort or filter it: the app does that. The app can ask which rows the engine holds, and a row whose content changes needs telling only while it is held: the engine reads any other row when it next needs it. When a page scrolls to a row by its key, the engine asks the app where it is and checks the key of the row there. Without an answer it reads the rows from the first on, at most 10,000 of them.

**The page changes states too**, such as the one behind a switch. The app names the states it wants to hear about with `loom_view_watch`, and gets a `LOOM_EVENT_STATE` with the new value when the page changes one. It hears nothing of its own changes. Several changes in a row are one event, and it comes before any event or call that the page makes after them, so a page that says `emit("search")` knows that the app has the text of its field by then.

### Theme

The app gives its colors and fonts by name, and it must give `text`, which text without a color of its own takes. The engine replaces the names, so the app gets plain colors back. When the user changes the theme, the app gives the new colors, and the items that use them change. A color can also have a gradient, for the borders that use its name: the edge it starts from, how far it goes and its stops. The engine passes it on as it is, and the renderer lays it on the item.

A color can also name a material, such as an acrylic, which the app knows how to draw. An item whose background is that name, as a plain name or the side of `light|dark` it picks, gets the material in `LoomStyle.material`, and the color stays its `background`. The renderer draws the material in place of the color; a renderer that doesn't know the material draws the color. `.darker`, `.lighter` and `@opacity` give the color only, and so do text, borders, dividers and shadows. A new theme that adds, changes or removes a material restyles the items that use its name, at once.

The theme also carries how the app's own controls behave, so pages feel the same as the rest of the app: how long a hold takes and how far a press moves before it becomes a drag (0 keeps the engine's own), whether a pressed item stays hovered until the release, and whether the parents of what is hovered are hovered too. Without the last one only the topmost item under the pointer that takes hover is hovered; with it, every item it is inside that takes hover is hovered as well, as a Qt widget stays hovered while the pointer is over its children.

### Input

The app passes on the mouse, touch and the keyboard. The engine says whether the page used it, what is under the pointer, and which list should scroll. It also says when Tab has left the page, so that the app can move on to its next control.

A finger or a pen on a row that can be moved scrolls the app's list as anywhere else, and the answer to its press doesn't keep it. If it holds still for the hold time, within 10 points of where it went down, the row lifts, and the page keeps the pointer from then on: every update has `keeps_pointer` and the pointer's id in `kept_pointer`, until that pointer is up or cancelled. While it does, the app's lists must not scroll with it, also when the row has gone back before that, such as after Escape. The update's `next` says when the hold is due, so the app needs no timer of its own. The same holds for a finger or a pen on a view with `onMenu`, whose menu the hold opens; on a row that can be moved, the menu opens when the pointer goes up without having moved. On a `moveHandle` there is no hold: the answer to the press has `LOOM_POINTER_KEEPS`, as for a drag of the page's own, and `keeps_pointer` stays false.

A key goes by its name in Loom, listed in `loom.h`. The app sends a page every key with such a name while the page or one of its fields has the keyboard, and does what it would have done with those the page didn't use.

The engine keeps what has focus, and the app draws the ring around it. Tab goes from item to item, a list is one stop, and the arrows move among its rows, those that aren't built yet included. The radio buttons of one stack are one stop too, at the chosen one, and the arrows move among them without choosing. A row that can be moved takes the focus itself when nothing in it does. Alt+Shift with an arrow moves the row around the focus by one place, where the page lets its rows be moved, and the page's own keys don't get it. One of the app's own controls, such as a field, has the keyboard itself: the engine says when the keyboard should go there, back to the page or back to the app, and the app says when the control got it some other way. A press moves the focus only if the app gives the page the keyboard for it and says so, with `LOOM_FOCUS_PRESSED`; an app that keeps the keyboard, as a chat app may do in its message field, doesn't. The engine asks for the keyboard with `LOOM_POINTER_FOCUSES`: on the press of the mouse or a pen, and with a finger on the tap or when it drags what it pressed, so that a finger that scrolls takes it from no field. An app that looks at the flag only on a press gives the page no keyboard for a finger. The page's `on fieldKey` gets a field's keys before the field: Return, the arrows up and down, Tab, Escape, the page keys and shortcuts. The app sets `sends` on the Return that sends what was typed, by the user's settings, and the page gets it as `send`.

## When something goes wrong

| What | What happens |
| --- | --- |
| A page that doesn't compile | The app doesn't build |
| A page that asks for something the app doesn't have | It doesn't load. The app's checks catch this first. |
| A page that needs states the app hasn't set | `loom_view_update` returns `LOOM_NOT_READY`, and `loom_error()` names every one of them. The page goes on once the app has set them all. |
| A page that runs for too long or makes too much | The page goes on without what it asked for, and no limit stops the view. The manual [lists the limits](../manual/reference/language/state.md#limits). |
| An index outside its list, or a loop that runs out of steps | The page goes on, and the app hears of it in `fault`: the file, the line and the component. That needs a compiled file that says where such mistakes can be, which the compiler doesn't write. Each kind is told once for each line and view. |
| A bug in the engine | That view stops, for good. The app and the other views go on. A panic in the engine is caught: the call returns `LOOM_PAGE_FAILED` with the panic's message, every later call on that view does too, and freeing it still works. |
| A callback of the app that throws or unwinds into the engine | The app ends. `loom.h` asks that none do. The C# runtime catches the app's exceptions before they get here, and gives the engine no answer. |
| A mistake in the app, such as a call from the wrong thread | The call returns an error |

## Saved pages

A saved page is a JSON file with one or more updates, under the same names as in `loom.h`. What is missing has its usual value.

```json
{
  "interface": 7,
  "width": 345, "height": 400, "scale": 1,
  "updates": [
    {
      "now": 0,
      "items": [
        { "id": 1, "kind": "group", "frame": [0, 0, 345, 400] },
        { "id": 2, "parent": 1, "kind": "text", "frame": [15, 10, 64, 18],
          "text": { "runs": [{ "text": "Stickers", "font": { "size": 13, "weight": 600 }, "color": "#FF808080" }] } }
      ]
    }
  ]
}
```

`loom_saved_open` was to turn one into a view that works like any other, so that an app could draw before the engine existed. Apps draw what the engine makes instead, so it isn't written, and it answers that it can't.

## Why it is this way

| Decision | Instead of | Why |
| --- | --- | --- |
| The app reads a finished page | Reading the engine's live objects, as the prototype does | The engine can change inside without breaking the apps |
| Events wait in a queue | Calling the app at once | A click that closes the page would destroy it while it is running |
| The app says what time it is | The engine's own clock | Animations match the frame that is shown, and tests always give the same result |
| Time only goes forward, and the time of day comes apart | One clock in seconds since 1970 | The system clock can be set back, which would stop timers and hold animations |
| The engine gives plain colors | Color names | It can mix and animate them, and each view can have its own theme |
| Animations are in the engine | In each app, as in the prototype's Qt part | Both apps move the same way, and it is tested once |
| The app scrolls | The engine | The compositor can scroll while the app is busy |
| The rows on screen stay, the start moves | Correcting the position | A correction made while the compositor scrolls is visible as a jump |
| Pages are compiled beforehand | When the app starts | Pages open faster, and mistakes are found earlier |

## Not in the first version

Each of these gets added when a screen needs it: selecting text, drag and drop, pinch and rotate, swiping a row, gradients and paths that change shape, image masks and shaders.

Glass has no plan. Acrylic and similar backgrounds work, because the app names them in its theme and draws them.

## How it was checked

- `loom.h` compiles as C and C++, for 32 and 64 bits, without warnings.
- A test made 24,000 random page updates. It worked out where everything goes in two ways, from the whole page and only from the changes. The results were always the same. It doesn't cover input, text or animations.
