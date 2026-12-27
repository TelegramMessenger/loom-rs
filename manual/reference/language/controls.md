<!-- verified=68e82b7 sources=compiler/src/codegen/views.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/lint.rs page/src/document.rs page/src/drawing.rs page/src/layout.rs page/src/view.rs page/src/view/focus.rs page/src/pointer.rs include/loom.h docs/WINDOWS.md docs/FEATURES.md -->
# Controls

Buttons, switches, check boxes, radio buttons, sliders, progress bars, spinners, segments, combo boxes and text fields: their arguments and modifiers, what they give the page when the user changes them, and what the app draws. Read it when a page takes input from a control.

## Who draws a control

A `Button` is the page's own: its title, its background and how it looks when pressed are modifiers, and it is drawn like any other view.

Every other control is the app's. The page says what the control is, its value and where it goes, and the app draws it in its own look, as its other controls are drawn:

| Item the app gets | Views | What it carries |
| --- | --- | --- |
| A control | `Toggle`, `CheckBox`, `RadioButton`, `Slider`, `Progress`, `Spinner`, `Segments`, `ComboBox` | Its kind, its value, whether a check box is mixed, `min`, `max` and `step`, the titles of segments and combo boxes, its tint, and its `bounds`, the box inside its padding. |
| A field | `TextField`, `SearchField` | Its text, placeholder, font, color, most lines and longest length, whether it is secret, and its `bounds`. `look` is `"search"` for a `SearchField`. The app puts its own text field there. |

With the presenter for XAML, the switch, check box, radio button, slider, progress bar, spinner, segments and combo box are drawn with the colors and shapes of WinUI's controls, and a field is a XAML `TextBox`, or a `PasswordBox` when it is secret. Text fields are above the whole page, whatever the order of the items.

**Size.** The app measures each control and field. When it has no answer, the engine uses these sizes, in points:

| View | Width | Height |
| --- | --- | --- |
| `Toggle` | 44 | 24 |
| `CheckBox`, `RadioButton`, `Spinner` | 20 | 20 |
| `Slider` | The offered width, or 160 | 22 |
| `Progress` | The offered width, or 160 | 6 |
| `Segments` | 68 for each title, plus 6 | 40, or 30 when `compact` |
| `ComboBox` | 64 | 32 |
| `TextField` | The offered width, or 200 | 28 |
| `SearchField` | The offered width, or 200 | 30 |

**Tint.** `.tint(color)`, or else the view's `.foreground` (`.color`), is the color the app gets for a control. Where it shows is the app's choice.

## Values: bound or plain

A control that the user changes shows a value. It can get it in two ways.

**Bound.** `Toggle(isOn: $on)`: the control shows the state `on`, and when the user changes it, the engine writes the new value into `on`, then runs `.onChange`. This is the usual form.

**Plain.** `Toggle(value: on)`: the control shows the value, and when the user changes it, the engine only runs `.onChange`, with the new value in `newValue`. The page decides: if it doesn't change what `value` reads, the control goes back to the old value. Use it to check or turn down a change, or to change a value inside a list.

```loom
state wifi = true
state limit = false
state people = [["id": 1, "name": "Ada", "muted": false], ["id": 2, "name": "Bob", "muted": true]]

VStack(spacing: 12, alignment: .leading) {
    HStack {
        Text("Wi-Fi")
        Spacer()
        Toggle(isOn: $wifi).accessibilityLabel("Wi-Fi").id("wifi")
    }
    HStack {
        Text("Data limit")
        Spacer()
        Toggle(value: limit).onChange { limit = newValue && wifi }.accessibilityLabel("Data limit").id("limit")
    }
    for person, i in slice(people, 0, 20) key person.id {
        HStack {
            CheckBox(value: !person.muted).onChange { people[i].muted = !newValue }.accessibilityLabel(person.name).id("person-\(person.id)")
            Text(person.name)
        }
    }
}.padding(16)
```

The bound argument must be a `$` binding: `Slider(value: level)` doesn't compile, and the error says to write `Slider(value: $level)`, or `Slider(level)` for a value shown without a binding.

Changes from the user, the keyboard and a screen reader all go the same way:

- A disabled control takes no change.
- A bound control whose state already holds the new value doesn't run `.onChange`.
- `.onChange` gets `newValue`: `true` or `false` for a switch, a check box and a radio button, a number for a slider, the index of the title for segments, the text for a field.
- On a switch, a check box or a radio button with no `.onChange`, `.onTap` runs after a change instead.
- A switch, check box, radio button or progress bar that shows a plain value and has no `.onChange` or `.onTap` only shows it: a click on it is a click on the view it is in, and Tab doesn't stop at it.

## `Button`

| Form | What it is |
| --- | --- |
| `Button("Title") { … }` | A button with a title. The block runs when it is pressed. |
| `Button { views }.onTap { … }` | A button made of views, with no style of its own. |
| `Button(action: { … }) { views }` | The same, with the action first. |
| `Button("Title", exclusive: true) { … }` | While the action is still running, after an `await`, another press does nothing. `exclusive:` must be `true` or `false` as written. |

A button with a title gets a style before its own modifiers, which can change any of it:

| Modifier | Value |
| --- | --- |
| `.font(size: 13, weight: "medium")` | |
| `.color(.accentText)` | The theme's color named `accentText`. |
| `.background(.accent)` | The theme's color named `accent`. |
| `.padding(h: 12, v: 6)` | |
| `.cornerRadius(8)` | |
| `.pressScale(0.97)` | It shrinks a little while pressed. |
| `.cursor("pointingHand")` | |
| `.opacity(0.5)` | Only while it is disabled. |

The title is one line. The compiler warns when the title's color and the background are the same, which makes the title invisible: a button that is only text is `Button("Title") { … }.background(.clear).color(.accent)`.

A button made of views lays them out in a row, 6 points apart, and centres them across.

```loom
state count = 0

VStack(spacing: 12) {
    Button("Add one") { count += 1 }.id("add")
    Button("Reset") { count = 0 }.background(.clear).color(.accent).disabled(count == 0).id("reset")
    Button {
        Image("star")
        Text("\(count) stars")
    }.onTap { count += 1 }.padding(8).background(.surface).cornerRadius(8).id("star")
}.padding(16)
```

**What a press does.** A click or a tap runs the action. With the keyboard, Space or Return runs it when the button has the focus; holding the key runs it once. `.onTap` and the block get `x`, `y`, `rootX` and `rootY`, the point of the press, when they read them ([input](input.md)). `.onLongPress` runs on a long press, and on Space or Return when the button has no `.onTap`.

**Disabled.** `.disabled()` or `.disabled(condition)` on a button, or on any view around it, turns it off: it isn't pressed, takes no focus, and a screen reader says it is unavailable. A titled button is drawn at half its opacity; a button made of views looks the same unless the page changes its look.

## `Toggle`

A switch.

| Form | What it is |
| --- | --- |
| `Toggle(isOn: $on)`, `Toggle($on)` | Bound to a state that is `true` or `false`. |
| `Toggle(value: on)` | A plain value, with `.onChange`. `.value(on)` is the same. |

Its title is a `Text` beside it. A title given inside it, as `Toggle("Wi-Fi", isOn: $wifi)` or `Toggle(isOn: $wifi) { Text("Wi-Fi") }`, compiles, and isn't shown yet. A row that the user can tap anywhere is a tappable row with the switch in it: a screen reader says the row as the switch, with the row's text as its name.

```loom
state alerts = true

HStack {
    Text("Alerts")
    Spacer()
    Toggle(isOn: $alerts).id("alerts")
}.padding(16).onTap { alerts.toggle() }
```

Space or Return turns it over when it has the focus.

## `CheckBox` and `RadioButton`

The same forms as `Toggle`: `CheckBox(isOn: $on)`, `CheckBox($on)`, `CheckBox(value: on)`, and the same for `RadioButton`. Neither takes a title: put a `Text` beside it.

A radio button is only turned on by the user, never off. A change that would turn it off, and a press on one that is already on, do nothing. A group of radio buttons is the page's: each reads whether it is the one chosen, and its `.onChange` chooses it.

The radio buttons of one stack are one Tab stop, and the arrows move among them without choosing ([input](input.md#focus-and-tab)). Put two groups into two stacks, or they are one.

```loom
state sound = 0

VStack(spacing: 8, alignment: .leading) {
    for name, i in ["Note", "Chime", "Pulse"] key name {
        HStack {
            RadioButton(value: sound == i).onChange { sound = i }.id("sound-\(i)")
            Text(name)
        }.onTap { sound = i }
    }
}.padding(16)
```

Inside a tappable row, a check box or a radio button is the row's state: a screen reader says the row as a check box or a radio button, with the row's text as its name.

`CheckBox(value: on, mixed: some)` is neither on nor off while `some` is true: it is filled, with a dash in place of the tick, and a screen reader says it is mixed. A click still turns `value` over, so a box that turns a group of options on and off gives `value: false` while only some are on, and the click turns them all on.

```loom
state stickers = true
state emoji = false

VStack(spacing: 8, alignment: .leading) {
    HStack {
        CheckBox(value: stickers && emoji, mixed: stickers != emoji).onChange { stickers = newValue; emoji = newValue }
        Text("All")
    }
    HStack { CheckBox(isOn: $stickers); Text("Stickers") }
    HStack { CheckBox(isOn: $emoji); Text("Emoji") }
}.padding(16)
```

## `Slider`

| Form or argument | What it is | Default |
| --- | --- | --- |
| `Slider(value: $level)`, `Slider($level)` | Bound to a number. | |
| `Slider(level)` | A plain value, with `.onChange`. | |
| `min:` (`minValue:`), or `.minValue(n)` | The lowest value. | 0 |
| `max:` (`maxValue:`), or `.maxValue(n)` | The highest value. | 1 |
| `step:`, or `.step(n)` | The step the app's slider moves in. 0 moves freely. | 0 |
| `ticks:`, or `.ticks(n)` | How far apart the tick marks are, in the slider's own values, from `min` on. 0 draws none. | 0 |

The engine holds every change between `min` and `max`. The app rounds a drag to the step; the presenter for XAML does. There the thumb follows the pointer between two steps, `.onChange` runs once for each new step, and the thumb goes to its step when it is let go.

With the focus, which a click or a drag gives it on Windows, Left and Right move it by one step, or by a twentieth of the range when the step is 0. Up raises it and Down lowers it by as much, in both directions of the text, `home` moves it to `min` and `end` to `max`.

```loom
state volume = 40.0

HStack(spacing: 12) {
    Slider(value: $volume, min: 0, max: 100, step: 5).accessibilityLabel("Volume").id("volume")
    Text("\(round(volume))%").frame(width: 48)
}.padding(16)
```

Ticks don't depend on the step: a slider with a step of 0.01 can have a tick at every quarter, with `ticks: 0.25`. The presenter for XAML draws them above and below the track, as WinUI does. Where they would be less than 20 points apart, it leaves some out: every second, or every third, and so on. `ticks` as wide as the range or wider, such as 5 from 0 to 4, draws one tick at each end.

```loom
state delay = 0

Slider(value: $delay, min: 0, max: 6, step: 1, ticks: 1).accessibilityLabel("Slow mode").padding(16)
```

## `Progress` and `Spinner`

| Form | What it is |
| --- | --- |
| `Progress(value)`, `Progress(value: value)`, `.value(value)` | A bar filled to `value`, between `min:` and `max:`, by default 0 and 1. |
| `Progress(value, min: 0, max: 10)` | The same, with a range. `minValue:` and `maxValue:` are the same labels. |
| `Spinner()` | Something is happening. It takes no arguments. |

Neither changes by the user. A progress bar takes the offered width.

```loom
state done = 3

VStack(spacing: 12, alignment: .leading) {
    Text("Uploading \(done) of 10")
    Progress(done, min: 0, max: 10).accessibilityLabel("Upload")
    HStack {
        Spinner().accessibilityLabel("Loading")
        Text("Loading")
    }
}.padding(16)
```

## `Segments`

One of a few titles, chosen.

| Argument | What it is |
| --- | --- |
| `titles:` (`steps:`) | The titles: a list of strings, or of records whose `title` is shown. |
| `binding: $index` | Bound to the index of the title chosen, from 0. |
| `selected:` (`value:`) | A plain index, with `.onChange`. |
| `compact:`, or `.compact()` | Shorter, 30 points rather than 40, when the app doesn't measure it. |

A change outside the titles is turned down. With the focus, Left and Right choose the title before or after, and Home and End the first and last.

```loom
state filter = 0

VStack(spacing: 12) {
    Segments(titles: ["All", "Missed", "Saved"], binding: $filter).id("filter")
    Text(["All calls", "Missed calls", "Saved calls"][filter])
}.padding(16)
```

## `TextField` and `SearchField`

A text field of the app's own. The page gives it its text, its placeholder and its look; the app's field does the typing, the selection, the caret, the clipboard and the input methods, and reports each new text.

| Form or argument | What it is |
| --- | --- |
| `TextField("Placeholder", text: $name)` | Bound to a string. |
| `TextField($name)`, `TextField(text: $name)` | Bound, with no placeholder. |
| `placeholder:`, or `.placeholder(text)` | What it shows while it is empty. |
| `SearchField(…)` | The same forms. The app draws it as a search field. |

| Modifier | What it does | Default |
| --- | --- | --- |
| `.lineLimit(n)` | The most lines the field holds. | 1 |
| `.limit(n)` | The longest text, in Unicode code points. The engine cuts a longer text to its first `n`, but never inside a character: an emoji of several code points that would be cut is left out. | Any length |
| `.secure()`, `.secure(condition)` | A password field: the app hides the text, and a screen reader doesn't say it. | Off |
| `.font(…)`, `.color(…)` | The text's font and color. The color is otherwise the theme's `text`. | |
| `.background(…)` | Its background, otherwise the theme's color named `surface`. | |

Give a field a binding: it shows the state's text, and the engine writes each new text into it. `.onChange` then runs, with the text as `newValue`. `.onTap` runs when the user presses Return in the field, unless the page's `on fieldKey` takes it, and gets no point. A page can read keys as they are typed with `on fieldKey` ([input](input.md)).

```loom
state name = ""
state saved = ""

VStack(spacing: 12, alignment: .leading) {
    TextField("Your name", text: $name).limit(64).onTap { saved = trim(name) }.id("name")
    SearchField("Search", text: $saved).id("search")
    Text(saved == "" ? "Press Return to save" : "Saved \(saved)")
}.padding(16)
```

## `ComboBox`

One of a list of titles, chosen from a list that opens over the box.

| Argument | What it is |
| --- | --- |
| `titles:` (`steps:`) | The titles: a list of strings, or of records whose `title` is shown. |
| `binding: $index` | Bound to the index of the title chosen, from 0. |
| `selected:` (`value:`) | A plain index, with `.onChange`. |

The box shows the title chosen. A click opens the titles, and so do Return, Space, F4, and Alt with Up or Down when it has the focus: the engine sends the app `LOOM_EVENT_CHOOSE`, and the app shows them and tells the engine which one the user takes. Up, Down, Home and End choose the title before or after, the first and the last, without opening it. A change outside the titles is turned down.

```loom
state away = 1

HStack {
    Text("Delete my account if away for")
    Spacer()
    ComboBox(titles: ["1 month", "3 months", "6 months", "1 year"], selected: away).onChange { away = newValue }
}.padding(16)
```

## Disabled controls

`.disabled()` or `.disabled(condition)` turns off a control and every control inside the view it is on. A disabled control takes no change, no press and no focus, and a screen reader says it is unavailable. How it looks is the app's: the app is told it is disabled.

## Not yet

A page with one of these doesn't compile, and the error says that it isn't supported yet.

| View or modifier | What it will be |
| --- | --- |
| `StepSlider` | A slider whose value is one of a list of titled steps. |
| `TimePicker`, `ColorPicker` | A time of day and a color, chosen in a picker. |
| `TokenField`, `CodeField` | Text fields of the app's own: one that holds tokens, one for a code. |
| `KeyEntry` | An invisible text field whose text the page draws itself. |
| `secretField`, `rich`, `onRemove` | Modifiers for `CodeField` and `TokenField`. |
| `knob`, `vertical`, `linear`, `markers` | Slider styles. |
| `steps` on a `Slider` | A slider with titled steps: a `StepSlider`. |
| `position`, `overlapping` on a `Segments` | Where its selection sits, and segments that overlap. |
| `checkmark` | An `Image` drawn as a check box. |
| `offTint`, `disabledTint` | A switch's track when it is off and when it is disabled. |
| `controlled` | A `Toggle` that changes only when the page sets it. |
| `placeholderLines`, `allow`, `prefix`, `suffix` | A placeholder over several lines, the characters a field takes, and text fixed before and after what is typed. |
| `loading` | A spinner in a `SearchField`. |
| `caretColor` | The color of the text cursor. |
