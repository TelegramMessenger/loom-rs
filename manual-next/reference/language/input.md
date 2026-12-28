# Input

These modifiers go on almost any view. Each has a block of [actions](actions.md), which may give a name to what it gets. A `Group` takes none of them, since it isn't a view of its own, and `.onKey` has [places of its own](#onkey).

## Taps

### `.onTap`

```text
.onTap { e => … }
```

Runs when the pointer or a finger is let go over the view, and on Enter and Space when the view has the keyboard.

<!--
tap Ann
shows Opened
-->
```loom
state text = "Ann"

Text(text).padding(12).onTap { text = "Opened" }
```

A view with `.onTap` is a button for a screen reader, and Tab stops there. The tap goes to the topmost view that takes one, and to that one only. So a button in a row takes its own taps, and the row the others. On a text field, and on a control that has an `.onChange`, a tap [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

`e.x` and `e.y` are where it was in the view, `e.inPage` where in the page, and `e.keys` which keys were held:

<!--
tap Row 0
shows 1 chosen
tapWith Mod 10 30
shows 2 chosen
tap Row 2
shows 1 chosen
-->
```loom
state chosen: [int] = []

for n in range(3) {
    Text("Row \(n)").onTap { e =>
        if e.keys.mod { chosen.append(n) } else { chosen = [n] }
    }
}
Text("\(chosen.count()) chosen")
```

`e.keys.mod` is Ctrl, or Cmd on a Mac. `e.keys.shift` and `e.keys.alt` are the others.

### `.onDoubleTap`

```text
.onDoubleTap { e => … }
```

Runs on the second of two quick taps. It needs a view that also has `.onTap` or `.onLongPress`, and `.onTap` runs for both taps. The block gets `e.x` and `e.y`, where it was in the view. The rest of what `.onTap` gets [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

<!--
tapTwice Photo
shows 2 taps, 1 double
-->
```loom
state taps = 0
state doubles = 0

Text("Photo").onTap { taps += 1 }.onDoubleTap { doubles += 1 }
Text("\(taps) taps, \(doubles) double")
```

### `.onLongPress`

```text
.onLongPress { e => … }
```

Runs when a press is held for about a third of a second. The tap then doesn't run. Moving away ends the press. Where it was [can't be read](../../instead.md#the-pointer-and-the-keyboard).

<!--
press Hold me
wait 0.4
shows Held
-->
```loom
state text = "Hold me"

Text(text).onTap { text = "Tapped" }.onLongPress { text = "Held" }
```

### `.onMenu`

```text
.onMenu { e => … }
```

Runs when the user asks for a menu there: with the right button, or with the menu key. It gets what `.onTap` gets. The key asks the view that has the keyboard and those around it, so Tab has to stop on the view or on something in it.

<!--
key Tab
key Menu
shows Copy or delete
-->
```loom
state isAsked = false

Text("Ann").onTap { }.onMenu { isAsked = true }
if isAsked { Text("Copy or delete") }
```

### `.onPress`

```text
.onPress { e => … }
```

Runs when a press begins, with `e.down` as `true`, and when it ends, with `false`. The tap still runs.

<!--
press Hold to record
shows Recording
letGo
shows Hold to record
-->
```loom
state isHeld = false

Text(isHeld ? "Recording" : "Hold to record")
    .padding(12)
    .onPress { e => isHeld = e.down }
```

## Moving

### `.onHover`

```text
.onHover { e => … }
```

Runs when the pointer comes, with `e.inside` as `true`, and when it leaves, with `false`. To only look different, a view needs [no action](drawing.md#under-the-pointer).

`e.x` and `e.y` are where the pointer is in the view, measured as for `.onTap`. A block that reads one of them also runs each time that place changes, with `e.inside` as `true`. The place also changes when the view moves under a pointer that stands still, as a row does in a list that scrolls. When the pointer leaves, they are the last place inside:

<!--
pointAt 30 20
shows At 30
pointAt 60 20
shows At 60
pointAt 300 20
shows Nothing
-->
```loom
state at: number? = nil

VStack(alignment: .leading) {
    Rectangle()
        .fill(.accent)
        .frame(width: 100, height: 40)
        .onHover { e => at = e.inside ? e.x : nil }
    if let x = at { Text("At \(x)") } else { Text("Nothing") }
}
```

Both go on while a button is held, beside `.onDrag` and `.onPress`. A finger counts from when it touches the view until it lifts.

### `.onDrag`

```text
.onDrag(axis?: Axis) { e => … }
```

Runs for each move of a press, from 3 points on, and once more when it ends, with `e.ended` as `true`. `e.dx` and `e.dy` are how far it is from where it began, and `e.x` and `e.y` where that was in the view. `axis:` [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

<!--
drag 20 20 30 0
draws offset: (30.0, 0.0)
drag 50 20 10 0
draws offset: (40.0, 0.0)
-->
```loom
state start = 0.0
state x = 0.0

Circle()
    .fill(.accent)
    .frame(width: 40, height: 40)
    .offset(x: x)
    .onDrag { e =>
        x = start + e.dx
        if e.ended { start = x }
    }
```

### `.onScroll`

```text
.onScroll { e => … }
```

Runs for each turn of the wheel and each move on a touchpad, and takes it from what would scroll there. `e.dx` and `e.dy` are how far, in points when `e.precise` is `true`, as for a touchpad, and in lines otherwise. `e.ended` tells the end of a move on a touchpad, and `e.keys` which keys were held.

### `.onPinch`

```text
.onPinch { e => … }
```

Runs for each step of a pinch with two fingers. `e.scale` is what this step changed: `1.1` is a tenth larger, so multiply. `e.ended` tells the last one.

### `.onRotate`

```text
.onRotate { e => … }
```

Runs for each step of a turn with two fingers. `e.degrees` is what this step changed, counterclockwise.

<!--
pinch 0.5
draws scale: (1.5, 1.5)
turn 30
draws rotation: -30.0
-->
```loom
state zoom = 1.0
state turn = 0.0

Image(.cat)
    .frame(width: 200, height: 200)
    .scale(zoom)
    .rotation(turn)
    .onPinch { e => zoom = clamp(zoom * e.scale, 1, 5) }
    .onRotate { e => turn -= e.degrees }
```

## The keyboard

### `.onKey`

```text
.onKey(string, when: bool = true) { e => … }
```

Runs when that key goes down. It stands on the outermost view of the page, for all of it, or on a [field](controls.md#text-fields), while the user types there. On another view it [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

<!--
key Mod+R
shows Reloaded 1 times
-->
```loom
component Page {
    state count = 0
    state isOpen = false

    VStack {
        Text("Reloaded \(count) times")
        if isOpen { Text("Details") }
    }
    .onKey("Mod+R") { count += 1 }
    .onKey("Escape", when: isOpen) { isOpen = false }
}
```

- Before the key stand `Mod`, `Ctrl`, `Cmd`, `Alt` or `Shift`, each with a `+`. `Mod` is Ctrl, and Cmd on a Mac.
- The keys are `Enter`, which is Return on a Mac, `Space`, `Tab`, `Escape`, `Left`, `Right`, `Up`, `Down`, `PageUp`, `PageDown`, `Home`, `End`, `Backspace`, `Delete`, `Insert`, `F1` to `F12`, and every letter, digit and sign.
- The key is written out, and can't be worked out.
- A letter, a digit or a sign needs `Mod`, `Ctrl` or `Cmd` before it. A field takes only [some of the keys](../../instead.md#the-pointer-and-the-keyboard), and Return there is [`.onSubmit`](controls.md#onsubmit).
- While the user types in a field, the field comes first: the page's `"Enter"`, `"Shift+Enter"` and `"Alt+Enter"` don't run in a field with `.onSubmit`, nor where they add a line, in a field with `.lineLimit`. In a field that does nothing with them they run, and with `Mod` they always do.
- While `when:` is `false`, the key goes on to whoever else wants it.
- A key that is held comes again and again.

A misspelled key is a mistake:

```loom error
Text("Search").onKey("Crtl+F") { ui.focus("search") }
```

```text
There is no key `Crtl`. Write `"Ctrl+F"`, or `"Mod+F"` for Cmd on a Mac
```

### `.focusable`

```text
.focusable(bool = true)
```

Whether Tab stops here. Buttons, controls and views with `.onTap` are stops already, and a list is one stop, in which the arrow keys go from row to row. `.focusable()` makes a [`Surface` or a `Port`](drawing.md) a stop too, and does nothing on other views.

With `.focusable(false)` Tab goes past the view, and a press on it leaves the keyboard where it is. So a button that clears a field doesn't end the typing. `ui.focus` and the arrow keys of a list still reach it. It says nothing about the views inside:

<!--
key Tab
key Enter
shows Saved
-->
```loom
state text = "Open"

VStack {
    Button("Help").onTap { text = "Help" }.focusable(false)
    Button("Save").onTap { text = "Saved" }
    Text(text)
}
```

### `.onFocus`

```text
.onFocus { e => … }
```

Runs when the view gets the keyboard, with `e.focused` as `true`, and when it loses it, with `false`.

### `ui.focus`

```text
ui.focus(string)
```

Gives the keyboard to the view with that [`.id`](layout.md#id).

### `ui.unfocus`

```text
ui.unfocus()
```

Takes the keyboard away from the page's views.

<!--
tap Search
shows Type a name
keyInField 0 Escape
hides Type a name
-->
```loom
state query = ""
state isTyping = false

Button("Search").onTap { ui.focus("query") }
TextField($query)
    .id("query")
    .onFocus { e => isTyping = e.focused }
    .onKey("Escape") { ui.unfocus() }
Text(isTyping ? "Type a name" : "")
```

## Turned off

### `.disabled`

```text
.disabled(bool = true)
```

Turns off the view and everything inside: no taps, no keys, no Tab. A button with a title fades by itself. A view inside reads [`env.enabled`](app.md#what-the-system-says) to look different too.

<!--
tap Send
shows Not sent
change 0 true
tap Send
shows Sent
-->
```loom
state hasAgreed = false
state isSent = false

Toggle($hasAgreed).accessibility("I agree")
Button("Send").disabled(!hasAgreed).onTap { isSent = true }
Text(isSent ? "Sent" : "Not sent")
```
