<!-- verified=68e82b7 sources=page/src/pointer.rs page/src/keys.rs page/src/view.rs page/src/view/focus.rs page/src/view/act.rs page/src/view/lists.rs page/src/drawing.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/views.rs compiler/libraries/ui.json include/loom.h -->
# Input

How a page hears taps, presses, drags, the wheel, pinches, hover, keys and focus. Read it when a view should react to the user, or when a press goes to a different view than you expected.

## The handlers

A handler is a modifier with a block. The block runs when the event happens, and it can read the names in the table without declaring them.

```loom
state log = ""

VStack(spacing: 12) {
    Text(log)
    Rect().fill(.blue).frame(width: 120, height: 60)
        .onTap { log = "tap at \(x), \(y)" }
        .onLongPress { log = "held" }
    Rect().fill(.green).frame(width: 120, height: 60)
        .onDrag { log = ended ? "dropped" : "moved \(dx), \(dy)" }
}
```

| Modifier | Runs | The block reads |
| --- | --- | --- |
| `onTap` | When a press is let go over the view | `x`, `y`, `rootX`, `rootY`, `modifiers` |
| `onDoubleTap` | On the second click of a double click | `x`, `y` |
| `onLongPress` | When a press is held for 0.35 seconds | |
| `onPress` | When a press starts, and again when it ends | `pressed`, `x`, `y` |
| `onHover` | When the pointer comes over the view, and when it leaves | `hovering` |
| `onMenu` | When the right button is released, when a finger or a pen is held for 0.35 seconds, or on the menu key | `x`, `y`, `rootX`, `rootY`, `modifiers` |
| `onDrag` | While a press moves, from 3 points on, and once when it ends | `dx`, `dy`, `ended`, `x`, `y` |
| `onScroll` | For each wheel or touchpad event | `dx`, `dy`, `phase`, `momentum`, `x`, `y`, `t`, `precise`, `modifiers` |
| `onMagnify` | For each step of a pinch | `magnification`, `ended`, `cancelled`, `x`, `y` |
| `onRotate` | For each step of a turn with two fingers | `degrees`, `ended`, `cancelled`, `x`, `y` |
| `onChange` | When a control or field changes its value | `newValue` |
| `onFocus` | When the view gets or loses the keyboard | `focused`, `responder`, `animated` |
| `onLink` | When a link in the text is clicked | `url` |

What the names hold:

| Name | Type | Meaning |
| --- | --- | --- |
| `x`, `y` | number | The pointer in the view's own frame, before its transforms. For `onDrag`, where the press started. |
| `rootX`, `rootY` | number | The pointer in the page. |
| `pressed` | bool | `true` when the press starts, `false` when it ends, wherever the pointer is then. |
| `hovering` | bool | `true` on entering, `false` on leaving. |
| `dx`, `dy` | number | For `onDrag`, how far the pointer is from where the press started. For `onScroll`, how far the wheel would scroll: in points when `precise`, in lines otherwise. |
| `ended` | bool | `true` on the last event of a drag, pinch or turn. |
| `cancelled` | bool | `true` when the system cancelled the pinch or turn. |
| `phase` | string | For a touchpad: `"began"`, `"changed"`, `"ended"` or `"cancelled"`. `""` for a mouse wheel. |
| `momentum` | bool | `true` while the touchpad coasts on after the fingers left. |
| `precise` | bool | `true` for a touchpad. |
| `t` | number | The time of the event, on the app's clock. |
| `modifiers` | list of strings | The keys held, in this order: `"shift"`, `"ctrl"`, `"option"`, `"cmd"`. For `onTap` and `onMenu`, those held when the button is let go, or when a finger or a pen that opens a menu went down; empty when the keyboard, a screen reader or the app taps. Swift Loom's `onTap` and `onMenu` have no `modifiers`. |
| `magnification` | number | The change in scale since the last event: `0.1` is 10% larger. |
| `degrees` | number | The turn since the last event, counterclockwise. |
| `newValue` | any | The control's new value. |
| `focused` | bool | Whether the view has the keyboard now. |
| `url` | string | The link's address. |

A page that declares a state or a parameter with one of these names keeps its own meaning for it inside the block. `onTap` on a field reads no position: a field's `onTap` runs on Return, and a block there that reads `x` or `y` doesn't compile.

### Taps, holds and presses

- A tap runs on release, when the pointer is over the view. A press that leaves the view and comes back still taps.
- A long press starts after 0.35 seconds. Before that the mouse may move 2 points, and a finger or a pen 10; more cancels it. After a long press the release doesn't tap, and moving on lifts no row ([lists](lists.md)).
- `onDoubleTap` runs on the second click, and `onTap` runs on both clicks. It runs only when a view under the pointer has `onTap` or `onLongPress` as well, the same view or another.
- `onPress` runs with `pressed` true on the press and false on the release or when the press is cancelled. It doesn't stop the press from tapping.
- The right button runs `onMenu` when it is released, at the point where it is released, as Windows' menus open. It never taps. A cancelled press opens no menu.
- A finger or a pen held still for 0.35 seconds runs the nearest `onMenu`, at the point where it went down. As with a long press, it may move 10 points before that, and a list that scrolls with it cancels the hold. Once the menu runs, the press ends as a cancelled one does, with `onPress` and its look: the release doesn't tap, a drag doesn't start, and lists don't scroll with that finger until it is up. A mouse never holds for a menu.
- **On a row that can be moved, the hold lifts the row**, and the menu opens when the finger goes up again, if it has moved less than the drag distance since the row lifted and the row is where it was ([lists](lists.md)). A drag that is cancelled opens no menu.
- **Of an `onLongPress` and an `onMenu` under the finger, the nearer one runs**, and for the same view that is `onLongPress`. A hold on a control or a field of the app's opens no menu. At a hold on the `moveHandle` of a row no `onLongPress` and no `onMenu` runs, not even the handle's own, so that moving still lifts the row. The right button opens the menu there as anywhere else on the row.
- The app can change the hold time and the drag distance in its theme, to match its own controls. 0 keeps 0.35 seconds and 3 points.

`tapOnPress(true)` runs `onTap` when the press starts, and the release then doesn't run it again. Use it for tabs and segments that should react at once. With a finger, the focus still moves on the release.

### Drags

A drag starts when the pointer has moved 3 points from where it was pressed. From then on the press doesn't tap or hold, and `onDrag` runs for every move with `ended` false. On release it runs once more with `ended` true. When the press is cancelled, it runs with `dx` and `dy` 0 and `ended` true.

```loom
state offset = 0.0
state from = 0.0

Rect().fill(.blue).frame(width: 80, height: 80)
    .offset(x: offset)
    .onDrag {
        offset = from + dx
        if ended { from = offset }
    }
```

### The wheel and the touchpad

`onScroll` gets the wheel over the view. A touchpad gesture goes to the handler that was under the pointer when it began, until it ends, and its coasting goes there too, with `momentum` true. Without `onScroll`, the wheel scrolls the scroll view under the pointer along its direction: a sideways wheel, or Shift with the wheel, scrolls a horizontal one.

`swallowsScroll(true)` on a view stops the wheel there: nothing under it scrolls. `blocksPaging(true)` keeps a sideways wheel over the view from turning the pages of a `Pager` around it.

### Pinches and turns

`onMagnify` and `onRotate` take a pinch and a turn on a touchpad or touch screen. A gesture goes to the handler under the pointer when it began, until it ends or is cancelled.

When a pinch or a turn starts, a finger or a pen that is already down stops waiting for a hold, whether or not a view hears the gesture: it runs no `onLongPress`, opens no menu and lifts no row. A hold that has already begun goes on.

### Hover

Every view with `onHover` under the pointer hears its own enter and leave, nested ones too. The engine checks again after every update and scroll, so a view that moves away from a still pointer, or is removed, hears that it left.

### Links

A link in a text runs the `onLink` of the text or of a view around it, when the press is let go over the same link. Without one, the page's `on link(url)` runs, and without that the app gets the link as an event and opens it.

```loom
state opened = ""

on link(url) {
    opened = url
}

VStack {
    Text {
        Span("Read the ")
        Span("rules").link("https://example.com/rules")
    }
    Text(opened)
}
```

## Which view gets a press

The engine looks at the views under the pointer from the top down: a view is above the views before it, and a child is above its parent. A sticky header is above the rows beside it.

- Each kind of event goes to the topmost view that has a handler for it. A view drawn above it without a handler doesn't block it.
- A tap goes to the topmost view that is a control or a field, or has `onTap` or `onLongPress` and isn't disabled.
- The engine follows `offset`, `scale`, `rotation` and scrolling when it looks. It ignores tilt and perspective, so a view turned in 3D is hit where it would be without them.
- A switch, check box or radio button inside a row with `onTap` isn't a Tab stop of its own: the row is.

`yieldsToControls(true)` on a view with `onDrag`, `onPress`, `onScroll`, `onMagnify` or `onRotate` lets a control drawn above it, and not inside it, take the pointer instead. For `onScroll` only scroll views count as controls.

## Turning input off

`disabled(true)` turns off the handlers of the view and of everything inside it, and nothing in it is a Tab stop.

```loom
state agreed = false
state sent = false

VStack(spacing: 12) {
    HStack(spacing: 8) {
        Toggle(isOn: $agreed)
        Text("I agree")
    }
    Button("Send") { sent = true }.disabled(!agreed)
    Text(sent ? "Sent" : "")
}
```

## Cursors and tooltips

`cursor(name)` sets the pointer's shape over the view. The topmost view under the pointer with a cursor decides it, and over a link it is the hand.

| Name | Shape |
| --- | --- |
| `"pointingHand"`, `"pointer"` | A hand |
| `"iBeam"`, `"text"`, `"iBeamVertical"` | A text cursor |
| `"resizeLeftRight"`, `"resizeLeft"`, `"resizeRight"` | Resizing sideways |
| `"resizeUpDown"`, `"resizeUp"`, `"resizeDown"` | Resizing up and down |
| anything else | The arrow |

`tooltip(text)` gives the view a tooltip. The topmost view under the pointer with a tooltip that isn't empty decides it, and the app shows it.

## Keys

A page hears keys in its `on key` handler. It runs for each key pressed, and for each repeat while a key is held.

```loom
state count = 0

on key(name, modifiers) {
    if name == "up" {
        count += 1
    } else if name == "down" {
        count -= 1
    } else if name == "r" && modifiers.contains("ctrl") {
        count = 0
    }
}

Text("\(count)")
```

| Handler | Runs |
| --- | --- |
| `on key(name, modifiers)` | When a key is pressed while the page has the keyboard. `modifiers` may be left out. |
| `on keyUp(name)` | When a key that went to `on key` is let go. |
| `on fieldKey(name, id, send, modifiers)` | When a key is pressed in one of the page's fields. `id` is the `.id` of the field, or of the nearest view around it that has one. `send` is `true` for the Return that sends what was typed. On Windows that is each Return, except one that repeats because it is held, and one with Shift or Alt in a field of several lines. |

A key's name is one of these, or a single character in lower case:

| Names |
| --- |
| `return`, `space`, `tab`, `escape` |
| `left`, `right`, `up`, `down` |
| `pageUp`, `pageDown`, `home`, `end` |
| `delete` (Backspace), `forwardDelete` (Delete), `insert`, `menu` |
| `f1` to `f12` |
| A letter or digit, such as `a` or `7`, or the character another key types, such as `+` or `?` |

When the keyboard layout's letters aren't Latin, a letter is the one the key has in a Latin layout, so shortcuts work in every language. Keys that type a character with AltGr aren't sent.

A held key comes again and again, in a field too, and the handler can't tell a repeat from a press.

Which keys reach which handler:

- `on key` gets every key except a character typed without Ctrl or Cmd, the menu key, and Tab. With `meta takesTab = true` at the top of the page, it gets Tab too.
- `on fieldKey` gets a character with Ctrl or Cmd, and `return`, `up`, `down`, `tab`, `escape`, `pageUp` and `pageDown`. While a field has the keyboard, `on key` gets nothing.
- `modifiers` lists the keys held, in this order: `"shift"`, `"cmd"`, `"option"`, `"ctrl"`.

When a handler runs, the page takes the key, and the app doesn't use it. `ui.pass()` in the handler gives that key back: the handler goes on, and the key is treated as if the page had no handler. It lasts for the one key. A page with `on fieldKey` gets Return too: without `ui.pass()`, the field's `.onTap` doesn't run, and a field of several lines gets no new line.

```loom
import ui

state query = ""

on fieldKey(name, id, send, modifiers) {
    if name == "escape" {
        query = ""
    } else {
        ui.pass()
    }
}

TextField("Search", text: $query).id("search")
```

What happens to a key, in order:

1. The view that has the keyboard uses it: Space and Return press it, the arrows, `home` and `end` move a slider or segments, the arrows move in a list and among radio buttons, and with Alt+Shift they move a row that can be moved.
2. `on key` gets it.
3. Tab moves the focus, Escape clears it if it came by the keyboard, and `pageUp`, `pageDown`, `space`, `home` and `end` scroll. Shift with Space scrolls up. A page is the height that shows between the insets, less 24 points. `up` and `down` alone scroll by 0.15 of that height, as XAML does, and glide on while the key is held. They scroll the `ScrollView` around the view with the focus, or the one around that if it is at its end; without a focus, or with nothing around it that can scroll at all, the first on the page, as `pageDown` does. They don't scroll while a slider, segments, a combo box, a radio button of a group or a view in a `List` has the focus.
4. Anything left goes back to the app.

## Focus and Tab

The engine keeps which view has the keyboard, and the app draws the ring around it. The renderer for Windows shows the ring only when the focus came by the keyboard: a press hides it, and Tab or a key the page uses shows it again.

These views are Tab stops:

- a field;
- a control that the page can change: with a binding, `onChange` or `onTap`;
- a text with `onTap` or `onLongPress`, and each link in a text;
- a `Button`, and any other view with `onTap` or `onLongPress`;
- one of the app's own views with `takesFocus(true)` or `focusable(true)`;
- a row of a loop with `.onMove`, while it can be moved and Tab stops at nothing in it, unless the row itself is one of the views above and Tab passes it ([lists](lists.md)).

A view that is disabled, inside a view with `accessibilityRole("none")`, or on a page of a `Pager` that isn't showing is not a stop.

`focusable(false)` on a view keeps Tab from stopping there. A press, `ui.focus` and the arrows of a list still give it the keyboard, and it counts only for that view, not for what is inside it. On anything but the app's own views, `focusable(true)` changes nothing.

One of the app's own views with only `focusable(open)` loses the keyboard when `open` turns false, and a press doesn't give it back. With `.takesFocus(true).focusable(open)` it keeps the keyboard, and only Tab passes it.

Tab goes through the stops in page order, alone or with Shift. It starts from the last view clicked. At the last stop it leaves the page, and the app moves on to its own next control.

A `List` is one stop. The arrows move among its rows, along the list's direction, and in a grid sideways too. `pageUp` and `pageDown` move a screen, `home` and `end` to the first and last row. Rows that aren't built yet are built when the focus reaches them. Tab goes on to the next row from a control that uses the list's arrows itself: a slider, a combo box in a vertical list or a grid, and segments in a horizontal list or a grid. Rows that take no focus are passed: Tab looks about 40 rows ahead, and leaves the list when none of those takes it. The first time, the focus enters at the row that is chosen, if it is built: a radio button that is on, or a row with `.accessibility(selected: true)`. Later it enters at the row it had last.

Radio buttons in the same stack are one stop too. Tab enters at the one that is on, or at the first if none is, and goes on past the group from any of them. The arrows move from one to the next and stop at the first and the last. They choose nothing: Space or Return does.

- **A group** is the nearest view around a radio button with another one in it, whether they are in rows, in a `for` or under an `if`. Two sections with two or more each are two groups.
- **A radio button** is here a `RadioButton`, a view with `onTap` around a `RadioButton`, such as a row, or a view with the role `radioButton`.
- **In a `List`** they are the list's rows, with the list's keys. A radio button with no other beside it leaves the arrows to the page.
- **Disabled ones** are passed. Other views between them, such as a field, stay stops of their own.
- Down and Right go on, Up and Left go back. On a page from right to left, Left goes on and Right goes back.

The view that has the keyboard reacts to keys:

| Key | What it does |
| --- | --- |
| Space, Return | Turns a switch, check box or radio button; runs `onTap` at the middle of the view; or else `onLongPress`. On a row that is a stop only because it can be moved, runs the `onTap` around it, as a click does ([lists](lists.md)). Once per press, not on repeats. |
| Left, Right | Moves a slider by its step, or by a twentieth of its range; moves segments. |
| Up, Down | Raises or lowers a slider by the same step, whatever the direction of the page. |
| The arrows, on a radio button | Move the focus to the one after or before it in its group. |
| Home, End | Moves a slider to its `min` or `max`; moves segments to the first or last. |
| The menu key, Shift-F10 | Runs the nearest `onMenu`. |
| Alt+Shift with an arrow key | Moves the row around the view by one place, in a loop with `.onMove` ([lists](lists.md)). |

When the view that has the keyboard goes away, the focus moves to the next stop, and from a radio button to another one of its group if there is one.

`onFocus` runs when the view gets or loses the keyboard.

### Focus from the page

| Function | What it does |
| --- | --- |
| `ui.focus(id)` | Gives the keyboard to the view with that `.id`, or the first stop inside it. |
| `ui.focus(id, options)` | The same, and passes `options` to the app, when the view is one of the app's own. |
| `ui.returnFocus()` | Clears the focus and gives the keyboard back to the app. |

```loom
import ui

state name = ""

VStack(spacing: 12) {
    TextField("Name", text: $name).id("name")
    Button("Edit name") { ui.focus("name") }
    Button("Done") { ui.returnFocus() }
}
```

### Clicks and the keyboard

A press on the page asks the app to give the page the keyboard, unless it lands on one of the app's own fields or views, which take it themselves. `takesFocus(false)` on a view keeps a press there from taking the keyboard from the app.

When the app gives the page the keyboard, as the presenter for Windows does, the focus moves with the press:

- **To what was pressed**, if it can take the keyboard, also when Tab passes it: a link, a control, a row, or the nearest one around what is under the pointer. A view that takes no press, such as an icon laid over a button, leaves the press and the focus to what is under it. The right button does the same, except on a link: the focus then goes to the one around the text. Nothing scrolls, and `onFocus` runs.
- **Nowhere, where nothing takes the keyboard.** The focus stays on the view that had it, and Tab goes on from the press. One of the app's own fields loses it.
- **With a finger, not on the press but on the tap**, or when it drags what it pressed, such as a slider. A switch that a finger slides takes it only when the finger is let go over it. When it goes on to scroll, lifts a row, or its hold runs `onLongPress` or `onMenu`, the focus doesn't move, and a field that is being edited keeps the keyboard. `onFocus` runs after `onTap` then, and not before it. A pen moves the focus on the press, like the mouse.
- **Then the keys go on from there.** The arrows move a slider that was dragged, or go on from a row that was clicked. Space presses a button again that was clicked, and no longer scrolls the page; `pageDown` still does.
- **Escape isn't used** to clear a focus that came by a press, until Tab or an arrow moves it to another view. It goes to `on key`, and then to the app.

When the app keeps the keyboard, a press moves no focus.

## Not yet

These compile to an error that says they aren't supported yet: `onSwipe`, `onScrub`, `onDrop`, `onDropHover`, `dropKinds`, `onZoom`, `onZoomOut`, `onAppear`, `onDisappear`, `hitThrough`, `aboveNatives`, `belowNatives`, `busy`, `dragThreshold`, `longPressDelay`, `onTextAction`, `hitShape`, `windowPointerPress`, `morphRadius`, `ripple`, `onLook` (pointer lock) and `pointerTransform`.
