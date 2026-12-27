# Screen readers

A screen reader tells people who can't see the page what is on it. Most views need nothing for that:

- A text is read as it is.
- A button, and any view with `.onTap`, is a button. The first text inside is its name, and the others are read after it.
- A control says what it is and what its value is. A text field also says its placeholder.
- A list says how many rows it has, and a row which one it is.
- A picture says nothing.

So what is left are controls without a [label](controls.md#on-or-off) of their own, and buttons with only a picture.

### `.accessibility`

```text
.accessibility(string?, role?: Role, value?: string, hint?: string, selected?: bool, hidden?: bool)
```

Says what the view can't say by itself. The first argument is its name. A stack that nobody can tap needs `role: .group` with it.

<!--
hears Volume: 40 percent
hears Close
change 0 55
hears Volume: 55 percent
-->
```loom
state volume = 40.0
state isOpen = false

Text("Sound").font(.heading).accessibility(role: .heading)
Slider($volume, max: 100).accessibility("Volume", value: "\(round(volume)) percent")
Button {
    Image(.close).frame(width: 16, height: 16)
}
.accessibility("Close", hint: "Your draft is kept")
.onTap { isOpen = false }
```

- `value:` is what it stands at now, and `hint:` what it does.
- `selected:` tells which one of several is chosen. With `role: .checkBox` or `role: .switch` it says whether that is checked, as in the second sample.
- `hidden: true` leaves out the view and everything in it, as for what only decorates.
- `role:` is what it is taken for. Several texts with one role, such as `.group`, are read as one.
- On a control with a label, `role:` and `value:` [don't work](../../instead.md#controls), and neither does `value:` beside `selected:` on a check box, a switch or a radio button.

A row that works as a check box says so with its role:

<!--
hears Dark mode: not checked
readerTaps Dark mode
hears Dark mode: checked
-->
```loom
state isDark = false

HStack(spacing: 8) {
    Rectangle().fill(isDark ? .accent : .card).frame(width: 16, height: 16)
    Text("Dark mode")
}
.accessibility("Dark mode", role: .checkBox, selected: isDark)
.onTap { isDark = !isDark }
```

A `Toggle`, a `CheckBox` and a `RadioButton` say it by themselves, so `selected:` on one of them is a mistake:

```loom error
state isDark = false

Toggle($isDark).accessibility("Dark mode", selected: isDark)
```

```text
`selected:` can't stand on a `Toggle`, which says by itself whether it's on. Leave it out
```

### `.onAccessibilityAction`

```text
.onAccessibilityAction([string]) { i => … }
```

More things that can be done with the view, for those who can't swipe or right-click. The block gets the place of the chosen one in the list, from 0.

<!--
readerPicks Ann: 1
tells emit mute[]
-->
```loom
event archive()
event mute()

Text("Ann").onAccessibilityAction(["Archive", "Mute"]) { index =>
    if index == 0 { emit archive() } else { emit mute() }
}
```

### `.onAccessibilityPress`

```text
.onAccessibilityPress { … }
```

What a screen reader does instead of the tap, where the tap needs a place that only the eye finds. On a control with a label it [doesn't work](../../instead.md#controls).

<!--
tapAt 30 10
shows 2 of 5 stars
readerTaps 2 of 5 stars
shows 3 of 5 stars
-->
```loom
state stars = 0

Text("\(stars) of 5 stars")
    .onTap { e => stars = clamp(ceil(e.x / 20), 1, 5) }
    .onAccessibilityPress { stars = stars == 5 ? 1 : stars + 1 }
```
