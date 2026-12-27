# Controls

A control is something that the user works: a button, a switch, a slider, a text field.

## What all controls share

**The first argument is what the control changes.** With `$`, the control changes a state by itself:

<!--
shows Off
change 0 true
shows On
-->
```loom
state isOn = false

Toggle($isOn)
Text(isOn ? "On" : "Off")
```

Without `$`, the control only shows a value, and the page decides what a change does:

<!--
change 0 true
shows Asked for true
-->
```loom
state isOn = false
state asked = "Not asked"

Toggle(isOn).onChange { now => asked = "Asked for \(now)" }
Text(asked)
```

Use the first for what the page keeps, and the second for what the app keeps. An app that gets the change as an event can then refuse it.

**`.disabled()`** turns a control off, and everything inside a view that has it.

## Buttons

### `Button`

```text
Button(string)
Button { … }
```

With a title, a button looks like the app's: the color `.accent` behind it and `.accentText` on it. A modifier of yours replaces that part. With a block, it has no look of its own, and shows what is in the block. In a button that is higher than that, it stands in the middle.

<!--
tap Save
shows Saved 1 times
-->
```loom
state saved = 0

HStack(spacing: 8) {
    Button("Save").onTap { saved += 1 }
    Button {
        HStack(spacing: 6) {
            Image(.star).frame(width: 16, height: 16)
            Text("Keep")
        }
    }
    .padding(h: 12, v: 6)
    .background(.card, hover: .cardOver, press: .cardPressed)
    .cornerRadius(8)
}
Text("Saved \(saved) times")
```

What the button does always stands in `.onTap`. It also runs on Enter and on Space. A block right after the button holds views, so this is a mistake:

```loom error
state saved = 0

Button("Save") { saved += 1 }
```

```text
This is an action, and a block after a view holds views. Write `Button(…).onTap { … }`
```

The app draws all the other controls, so that they look as they do in the rest of the app. The page gives them a place, a value and, with `.tint`, a color. A `Toggle`, a `CheckBox` and a `RadioButton` take their label as a block. Put what the others are for beside them, and tell it [to a screen reader](accessibility.md).

## On or off

**The block of a `Toggle`, a `CheckBox` or a `RadioButton` is its label.** It stands after the control, 8 points away. A click on it works the control, and a screen reader reads it as the control's name. The modifiers are for the two together. But `.tint` colors only the control, and `.foreground` only the label. Several views in it stand side by side, 8 points apart: put them into a stack for another look. Without a block, give the control an [`.accessibility`](accessibility.md) name.

### `Toggle`

```text
Toggle($bool | bool) { … }
```

A switch.

### `CheckBox`

```text
CheckBox($bool | bool, mixed: bool = false) { … }
```

A check box. With `mixed: true` it shows a dash, as for a folder in which only some files are chosen. Beside a label, that [needs a `$` or an `.onChange`](../../instead.md#controls).

<!--
tap File 2
shows 2 chosen
tap File 1
shows 1 chosen
-->
```loom
state sound = true
state files = [true, false]

HStack(spacing: 8) {
    Text("Sound").grow()
    Toggle($sound).accessibility("Sound")
}
for isChosen, n in files key n {
    CheckBox($files[n]) { Text("File \(n + 1)") }
}
Text("\(files.count(isChosen => isChosen)) chosen")
```

## One of several

### `RadioButton`

```text
RadioButton($T | T, T) { … }
```

On while the state is its second argument. A tap sets the state to that.

<!--
shows 10 pages
tap Large
shows 14 pages
-->
```loom
enum PrintSize { small, large }

component Print {
    state size: PrintSize = .small

    RadioButton($size, .small) { Text("Small") }
    RadioButton($size, .large) { Text("Large") }
    Text(size == .large ? "14 pages" : "10 pages")
}
```

### `Segments`

```text
Segments($T | T) { Option … }
```

A few choices side by side.

### `ComboBox`

```text
ComboBox($T | T) { Option … }
```

Many choices, in a list that opens.

### `Option`

```text
Option(T) { … }
```

One choice of either. Its argument is what the state becomes, and its block is one plain `Text`. More [doesn't work](../../instead.md#controls).

<!--
change 0 1
shows Unread only
change 1 2
shows 20 on a page
-->
```loom
enum Filter { all, unread }

component Search {
    state filter: Filter = .all
    state rows = 10

    Segments($filter) {
        Option(.all) { Text("All") }
        Option(.unread) { Text("Unread") }
    }
    ComboBox($rows) {
        for count in [5, 10, 20] {
            Option(count) { Text("\(count) rows") }
        }
    }
    Text(filter == .all ? "All" : "Unread only")
    Text("\(rows) on a page")
}
```

### `.compact`

```text
.compact(bool = true)
```

Makes the segments lower.

## Numbers

### `Slider`

```text
Slider($number | number, min: number = 0, max: number = 1, step?: number, ticks: number = 0)
```

A value between `min:` and `max:`. With `step:` it goes in steps, and with `ticks:` the app draws that many marks.

### `Progress`

```text
Progress(number, min: number = 0, max: number = 1)
```

A bar that shows how far something is.

<!--
change 0 30
shows 30 of 100
-->
```loom
state volume = 50.0

Slider($volume, max: 100, step: 5).tint(.accent)
Progress(volume, max: 100)
Text("\(volume) of 100")
```

### `Spinner`

```text
Spinner()
```

Turns for as long as it is there: something goes on, and nobody knows for how long.

### `.tint`

```text
.tint(color)
```

The color of a control. What it colors is the app's choice.

## Text fields

### `TextField`

```text
TextField($string | string, placeholder: string = "")
```

A text that the user types. `placeholder:` shows while it is empty.

<!--
change 0 "Hi"
key Enter
tells emit send["Hi"]
-->
```loom
event send(text: string)

state draft = ""

TextField($draft, placeholder: "Message")
    .lineLimit(5)
    .onSubmit {
        emit send(draft)
        draft = ""
    }
```

A field has one line. With `.lineLimit(5)` it grows up to five. `.font`, `.foreground` and `.background` color it.

### `.onSubmit`

```text
.onSubmit { … }
```

Runs on Return in the field.

### `.limit`

```text
.limit(int)
```

The most characters that it takes.

### `.secure`

```text
.secure()
```

Hides what is typed, for a password.

## Hearing a change

### `.onChange`

```text
.onChange { now => … }
```

Runs after the user has changed the control, with its new value. It doesn't run when the page changes the state.

<!--
change 0 "Ann7"
shows Letters only
-->
```loom
state name = ""
state hint = ""

TextField($name, placeholder: "Name").onChange { now =>
    hint = now.contains("7") ? "Letters only" : ""
}
Text(hint)
```
