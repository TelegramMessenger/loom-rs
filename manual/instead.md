# What to write instead

Some things don't work, or don't work together. A page that uses them doesn't compile, and the message names them. Only an index outside a list and a division by zero [do compile](#in-the-language). This page has what pages meet most, and what to write instead. The [feature list](../docs/FEATURES.md) has every view, modifier and function, with what each can't do under "But not".

## In the language

| This isn't compiled | Write instead |
| --- | --- |
| `Text("\(log(2.0))")` | A function of the app's |
| `Text(format.compact(12000))` | `format.number` |
| `component Page { state sum = 0; func add(n: int) -> int { sum += n; return sum }; Text("\(sum)").onTap { let sums = [1, 2].map(n => add(n)) } }` | A `for` that calls it |
| `component Page { state many = 0; func keep(test: int => bool) { many = [1, 2, 3].filter(test).count() }; Text("\(many)").onTap { keep(n => n > 1) } }` | Hand over what it gives: `keep([1, 2, 3].filter(n => n > 1))` |
| `component Page { state n = 3; func fall(to: int) { if n > to { n -= 1; fall(to: to) } }; Text("\(n)").onTap { fall(to: 0) } }` | A `for` in the function |
| `type Alarm { clock: Timer? }; component Page { state alarm = Alarm(); Text("Tea").onTap { alarm.clock = after(1) { } } }` | A state of its own for the timer |
| `type Card { place: Frame }; component Page { state card = Card(place: Frame()); Text("Tea").geometry($card.place) }` | A state of its own for the frame |

Some things have another way:

- **A row that opens and closes and has a field or a timer in it:** a component can't do that with a [state of its own](reference/language/components.md#pages) yet. Keep the state in the page, and give it to the component as a [parameter that it changes](reference/language/components.md#a-parameter-that-the-component-changes).
- **Rows inside rows, as deep as the data goes:** a component can't stand inside itself. Make a flat list of rows, each with how deep it is.
- **Something to do when the page appears:** a [public function](reference/language/actions.md#calls-from-the-app) that the app calls when it shows the page.
- **Something to do when a state changes:** do it where the state changes, in `.onChange` or `.onTap`. For a state that [follows a source](reference/language/state.md#a-state-that-follows-something) there is `on change`.
- **Something else in the dark theme:** a color with two sides, `color(light: …, dark: …)`.

**Don't build a page on these two:**

- **An index outside a list:** ask with `at()` or `count()` first. It can [stop the action, the row or the whole page](reference/language/files.md#mistakes-while-a-page-runs). A `let row = rows[n]` can count where it stands, also when only an `if` after it reads `row`. A parameter `Line(next: rows[n])` can count as soon as an action of `Line` that waits starts. Write `rows.at(n)` in both.
- **A division by zero,** with `/` or `%`: compare with 0 first. It gives `nil`, or an empty text where a text shows it, and nothing tells you.

## Above the page

- **A dialog:** an `if` at the end of a `ZStack` around the whole page.
- **A menu on a right click:** `.onMenu`, and the app shows the menu.

Such a dialog has a [`Rectangle`](reference/language/drawing.md#rectangle) behind it that takes the taps:

<!--
tap Delete
shows Delete the photo?
tap Cancel
hides Delete the photo?
-->
```loom
component PhotoPage {
    state isAsking = false

    ZStack {
        VStack {
            Text("Photo").grow()
            Button("Delete").onTap { isAsking = true }
        }
        .fillWidth()
        .fillHeight()
        .accessibility(hidden: isAsking)
        if isAsking {
            Rectangle()
                .fill(#00000066)
                .onTap { isAsking = false }
                .accessibility(hidden: true)
            VStack(spacing: 12) {
                Text("Delete the photo?")
                Button("Cancel").onTap { isAsking = false }
            }
            .padding(24)
            .background(.card)
            .cornerRadius(12)
        }
    }
    .onKey("Escape", when: isAsking) { isAsking = false }
}
```

## Placing

| This isn't compiled | Write instead |
| --- | --- |
| `Grid(columns: [.fill, .auto]) { Text("Tea"); Text("3 min") }` | An `HStack` for each row, with `.frame(width: …)` on what must line up |
| `Wrap(spacing: 8, rowSpacing: 4) { Text("Tea") }` | The same number for both |
| `Wrap(alignment: .center) { Text("Tea") }` | `.leading`, which it is without the word |
| `Pager($text) { Text("Tea").id("tea") }` | The number of the page, from 0, in the state |
| `Pager($part) { Text("Tea"); if isOn { Text("Milk") } }` | A `Pager` with one `for` over a list of pages |
| `Pager($part) { Text("Tea"); for n in rows { Text("\(n)") } }` | The same |
| `Pager($page) { for n in rows { if n > 1 { Text("\(n)") } } }` | `for n in rows.filter(n => n > 1)` |
| `Pager($page) { for n in rows { Text("\(n)").hidden(n > 1) } }` | The same |
| `Pager($page) { for n in rows { Text("\(n)"); Text("Milk") } }` | A `VStack` around the views of a page |
| `Pager($page) { for n in rows { for m in rows { Text("\(n + m)") } } }` | One list of all the pages |
| `Pager($page) { Group { Text("Tea"); for n in rows { Text("\(n)") } } }` | The same |
| `Pager($page) { Group { if isOn { for n in rows { Text("\(n)") } } } }` | The `if` around the `Pager` |
| `Text("Tea").align(isOn ? .leading : .trailing)` | A `ZStack` around the text, with the frame and this `.align` |
| `Text("Tea").frame(height: 40).align(.center)` | A `ZStack` around the text, with the frame and the `.align` |
| `HStack { Text("Tea").alignSelf(.firstBaseline) }` | `HStack(alignment: .firstBaseline)`, which lines up all its texts |
| `HStack { Text("Tea").alignSelf(.lastBaseline) }` | `HStack(alignment: .lastBaseline)`, which lines up all its texts |

To put one child of a `ZStack` above the others, write it last.

## Drawing

| This isn't compiled | Write instead |
| --- | --- |
| `Text("Tea").background(mix(.accent, .card, 0.5))` | Name the color in the app |
| `Circle().stroke(.accent, to: 0.5)` | A `Path` with a round drawing takes `from:` and `to:` |
| `Text("Tea").foreground(.linear([.accent, .warning]))` | One color. A gradient goes into `.background` and `.fill`. |
| `Text("Tea").border(.linear([.accent, .warning]))` | One color, or a view with the gradient behind one that is a little smaller |
| `Circle().stroke(.linear([.accent, .warning]))` | One color |
| `Circle().stroke(.accent, dash: [10, 6, 5])` | One or two numbers |
| `Text("Tea").background(.card, hover: .linear([.accent, .warning]))` | One color for `hover:` and `press:` |
| `Text("Tea").border(.material(.menu, else: .card))` | A material goes only into `.background` and `.fill`, and not into `hover:` and `press:` |
| `Text("Tea").background(.material(.menu, else: .linear([.accent, .card])))` | One color after `else:` |
| `Path("M0 0 L8 8").stroke(.accent).background(.card)` | A stack around the path, with the background |
| `Text(spans: [Span(text: "Tea", font: .heading)])` | `size:` and `bold:` |
| `Text(spans: [Span(text: "12", digits: .equal)])` | A `Text` of its own for the number |
| `Text { Span("Tea").font(.heading) }` | `.font(17)`, `.font(weight: …)` and `.bold()` |
| `Text { Span("12").font(digits: .equal) }` | A `Text` of its own for the number |
| `Text { Span("Tea").font(design: .serif) }` | `.monospaced` and `.rounded` work |
| `Text { Span("Tea").foreground(.linear([.accent, .warning])) }` | One color, without `hover:` and `press:` |
| `component Page(name: string?) { Text { if let one = name { Span(one) } } }` | `Span(name ?? "")` |
| `Text { for n in rows { Span("\(n)"); Span(", ") } }` | One `Span` for each: `Span("\(n), ")` |
| `Text { for n in rows { if isOn { Span("\(n)") } } }` | A list with only those rows, made with a `let` |
| `enum Cup { small, large }; component Page { state cup: Cup = .small; Text { switch cup { case .small: Span("Tea") else: Span("Milk") } } }` | `if` and `else` |
| `Text("12").font(design: .rounded, digits: .natural)` | One of the two |
| `Rectangle().fill(.accent).background(.card)` | A stack around the shape, with the background |
| `Rectangle().stroke(.accent).border(.card)` | A stack around the shape, with the border |

For a blurred view, use a picture that is blurred already. For a picture to show while another one loads, put it behind that one, in a `ZStack`.

## The pointer and the keyboard

| This isn't compiled | Write instead |
| --- | --- |
| `Text("Tea").scale(1, hover: 1.1)` | `press:` works. For the pointer, change a background. |
| `Text("Tea").opacity(0.5, hover: 1)` | The same |
| `TextField($text).onTap { isOn = true }` | `.onFocus` |
| `Toggle(isOn).onTap { part = 0 }.onChange { now => isOn = now }` | Everything in the `.onChange` |
| `Text("Tea").onDrag(axis: .horizontal) { e => part = e.dx }` | `.onDrag` without `axis:`, and pass over `e.dy` |
| `Text("Tea").onLongPress { e => part = e.x }` | The block without `e` |
| `Text("Tea").onDoubleTap { e => isOn = e.keys.shift }` | `e.x` and `e.y` work |
| `Text("Tea").onKey("Space") { e => isOn = e.repeated }` | The block without `e` |
| `Text("Tea").onKey("N") { isOn = true }` | A key with `Mod`, such as `"Mod+N"` |
| `VStack { Text("Tea"); VStack { Text("Milk") }.onKey("Escape") { isOn = false } }` | The key on the page's outermost view, with `when:` |
| `for n in rows { TextField($text).onKey("Escape") { text = "" } }` | The same |
| `Text("Tea").onKey("Menu") { isOn = true }` | `.onMenu` on a view that Tab stops at. This key calls it too. |
| `Text("Tea").onKey(text) { isOn = true }` | One `.onKey` for each key, with `when:` |

A field gets only `Up`, `Down`, `Tab`, `Escape`, `PageUp`, `PageDown` and letters with `Mod`. For Return it has `.onSubmit`.

## Lists

| This isn't compiled | Write instead |
| --- | --- |
| `List { for n in rows { Text("\(n)") } }.onLoadMore(.start) { rows.append(3) }` | A button at the top |
| `List(.horizontal) { for n in rows { Text("\(n)") } }.onLoadMore { rows.append(3) }` | A button at the end |
| `List { for n in rows { for m in rows { Text("\(n + m)") } } }.onLoadMore { rows.append(3) }` | One list of rows, made with a `let` |
| `List { for m in rows { List { for n in rows { Text("\(n)") } }.onLoadMore { rows.append(3) } } }` | A button at the end |
| `List { VStack { for n in rows { Text("\(n)") } } }` | The `for` directly in the `List` |
| `List { for n in rows { if n > 1 { Text("\(n)") } } }` | `for n in rows.filter(n => n > 1)` |
| `List { for n in rows { Text("\(n)").hidden(n > 1) } }` | The same |
| `ScrollView { Text("Tea"); ScrollView { Text("Milk") } }` | One `ScrollView`, or a `.frame(height: 200)` on the inner one |
| `List(.horizontal) { for n in rows { Text("\(n)") } }.contentInsets(top: 8)` | A `.margin` on the first and the last row |
| `List(isOn ? .horizontal : .vertical) { Text("Tea") }` | An `if` with a list on each side. A `ScrollView` is the same. |
| `component Page { state place = [0.0]; ScrollView(offset: $place[0]) { Text("Tea") } }` | A state of its own for the offset |
| `List { for n in rows { Text("\(n)") } }.contentAnimation(.spring)` | `.easeOut` with a time |
| `VStack { Text("Tea"); VStack { Text("Milk") }.contentAnimation(.easeOut(0.2)) }` | On the outermost view |

On a `List`, `.onLoadMore` needs a plain `for`, and not one inside another `for`, a component or a `switch`. For days with their notes, make one list of rows first, in which some are headers.

## Controls

| This isn't compiled | Write instead |
| --- | --- |
| `Toggle($isOn) { Text("Tea") }.accessibility(value: "3 cups")` | Put it into the label, or into the name |
| `Toggle($isOn) { Text("Tea") }.accessibility(role: .checkBox)` | A `CheckBox` |
| `Text("Tea").accessibility(role: .checkBox, value: "3 cups", selected: isOn)` | Put the value into the name. A `.switch` and a `.radioButton` are the same. |
| `component Page { state role: Role = .link; Text("Tea").accessibility(role: role, value: "3 cups", selected: true) }` | Roles that are written out, as in `isOn ? .link : .button` |
| `Slider($part).accessibility(role: .switch, selected: isOn)` | Leave out the role |
| `Toggle($isOn) { Text("Tea") }.align(.trailing)` | An `HStack` around it with `.justify(.end)` |
| `Toggle($isOn) { Text("Tea") }.onAccessibilityPress { isOn = true }` | A control without a label, with a name from `.accessibility("…")` |
| `CheckBox(isOn, mixed: true) { Text("Tea") }` | An `.onChange`, or the text beside the check box |
| `ComboBox($text) { Option("a") { Image(.star) } }` | One plain `Text` in each option |
| `component Page(more: string?) { state text = "a"; Segments($text) { Option("a") { Text("A") } if let one = more { Option(one) { Text("B") } } } }` | `if more != nil`, and `more ?? ""` in the option |
| `Segments($part) { for n in rows { Option(n) { Text("A") }; Option(n + 9) { Text("B") } } }` | A list with all of them, made with a `let` |

A `Progress` needs a value. Where nobody knows how long it takes, use a `Spinner`.

Some things have another way:

- **Tabs:** `Segments`, or a row of buttons.
- **When a slider is let go:** `.onChange`, with a `debounce`.
- **A field that takes only some characters:** `.onChange`, which cleans the text.

## Motion

| This isn't compiled | Write instead |
| --- | --- |
| `if isOn { Text("Tea").transition(.fade, .ease(0.2)) }` | `.linear`, `.easeIn`, `.easeOut` or `.easeInOut`, each with a fixed time |
| `if isOn { Text("Tea").transition(.scale(from: part)) }` | A fixed number |
| `if isOn { Text("Tea").transition(.fade, .spring) }` | The same four. `.bezier` doesn't work either. |
| `if isOn { Text("Tea").transition(.scale + .slide(.bottom)) }` | One of the two |
| `if isOn { Text("Tea").transition(.slide(part > 1 ? .top : .bottom)) }` | A fixed side |
| `Text("Tea").keyframes(duration: 1, curve: .spring, opacity: [0, 1])` | Another curve, with a fixed time |

`env.reducedMotion` can't be the first value of a state. Read it where the motion is.
