<!-- verified=68e82b7 sources=page/src/view/spoken.rs page/src/view/act.rs page/src/view/focus.rs page/src/drawing.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/views.rs include/loom.h docs/FEATURES.md -->
# Accessibility

What a screen reader gets from a page, what it says by default, and the modifiers that change it: `accessibility`, its parts, the actions and `onAccessibilityPress`. Read it to check what a page sounds like, and before giving a view a label or a role.

## What a screen reader gets

While a screen reader is on, the app tells the engine, and each update carries a list of what to say, in reading order. Each entry is an item, or a part of one such as a link in a text or a title of segments, with:

| Field | What it is |
| --- | --- |
| Role | What it is: a group, a text, a heading, an image, a link, a button, a check box, a radio button, a switch, a slider, a progress bar, a tab, a list, a row, a field, or content the app describes. |
| Name | What it is called. |
| Value | Its value as text, and for a slider or a progress bar a number with its range and step. |
| Help | A hint about what it does. |
| State | Whether it can be pressed, has a menu, is on, is selected, takes the keyboard, or is disabled. |
| Place | For a row of a list: which one of its section, and of how many. |
| Actions | Other things it does, by name. |

Entries nest: the children of a list, a row or a group come after it, inside it. The app hands the list to the platform's screen reader, and is told which entries changed, so the screen reader can say a change.

The screen reader can do four things to an entry:

| Action | What it does |
| --- | --- |
| Press | What a click or Return does: runs `.onTap`, turns a switch or a check box over, opens a link, chooses a title of segments. |
| Menu | Runs `.onMenu`. |
| Show | Scrolls every list around the entry until it is in view, with 8 points to spare. |
| Another action | Runs one of the entry's actions by name. |

A slider is set by the screen reader to a new value, as the user would set it, and runs `.onChange` ([controls](controls.md)).

## What is said by default

Most pages need no accessibility modifiers. The engine works out what to say from the views:

| View | Said as |
| --- | --- |
| `Text` | A text, with its words as its name. An empty text says nothing. |
| A view with `.onTap`, and a `Button` | A button. The texts inside it are said once, as the button's: the first is its name, the rest, joined with commas, its value. |
| A view with only `.onLongPress` | A button that can be pressed: the press runs `.onLongPress`. |
| A view with `.onMenu` | It has a menu. |
| `Image` | Nothing, unless it has a label. In a button or a row, its label is one of the texts. |
| `Toggle` | A switch. |
| `CheckBox`, `RadioButton` | A check box, a radio button. Radio buttons in the same stack say their place too: "2 of 3". |
| `Slider` | A slider, with its value, range and step. A slider with no step moves by a twentieth of its range. |
| `Progress` | A progress bar, with its value and range. |
| `Spinner` | A progress bar with no value. |
| `Segments` | A group whose value is the title chosen, with each title a radio button inside it. Inside a view with the role `tabGroup`, each title is a tab. |
| `ComboBox` | A combo box whose value is the title chosen. A press opens it. |
| `TextField`, `SearchField` | A field, whose name is its placeholder and whose value is its text. A secure field doesn't say its text. |
| `List`, `HList` | A list. |
| A row of a list | A row, with its texts as for a button, and its place: "2 of 50". |
| A section header or a sticky row | A heading. |
| `ScrollView` | Nothing of its own, unless it has a label and its content doesn't fit. A scroll view that holds only a list gives the list its label and help. |
| `Media` | Content the app describes, with its label and value. |
| `VStack`, `HStack`, `ZStack` and other stacks | Nothing of their own: their children are said in their place. |
| A disabled view | It says it is disabled, and can't be pressed. |

More rules:

- A chevron at either end of a button's or a row's text, `>`, `›`, `→` or `❯`, isn't said. `Button("Next →")` is the button "Next".
- Inside a tappable row, a button, a field, a link or a slider is said inside the row, and can be pressed or set on its own.
- Inside a tappable row, a switch, a check box or a radio button is the row's state: the row is said as a switch, a check box or a radio button, with the row's text as its name.
- A row of a loop with `.onMove` that is not in a list, such as an `HStack` in a `VStack`, is said as one group while it can be moved, with its texts as for a button.
- A row that takes the keyboard only because it can be moved can be pressed when a click on it runs an `.onTap` around it: the press runs that ([lists](lists.md)).
- A text with links is a text with each link inside it. A link of several spans is one link.
- A view that is `.hidden`, or left out by `if` or by a `ViewThatFits`, says nothing.

```loom
state alerts = true
state volume = 40.0
state log: [string] = []

VStack(spacing: 12, alignment: .leading) {
    Text("Settings").font(.title).accessibility(role: "heading")
    HStack {
        Text("Alerts")
        Spacer()
        Toggle(isOn: $alerts)
    }.onTap { alerts.toggle() }
    HStack {
        Text("Language")
        Spacer()
        Text("English")
        Text("›")
    }.onTap { log.append("language") }
    Slider(value: $volume, min: 0, max: 100, step: 5).accessibility("Volume", value: "\(round(volume)) percent")
    Button {
        Image("trash")
    }.onTap { log.append("delete") }.accessibilityLabel("Delete")
}.padding(16)
```

A screen reader says this page as:

```text
Heading "Settings"
Switch "Alerts", on
Button "Language", value "English"
Slider "Volume", value "40 percent"
Button "Delete"
```

## Reading order

The order is the order the views are written in the page, each view before what is inside it. In a `ZStack`, later children are read after earlier ones, so an overlay written last is read last. Tab goes through the views that take the keyboard in the same order ([input](input.md)).

A list's rows are in the list's order. Each row says its place among the rows of its section, including rows that aren't built because they are off screen; a row inside another row says no place. [Lists](#lists) says what a section is.

A radio button outside a list says its place among those of its group, disabled ones included. [Input](input.md#focus-and-tab) says what a group is. One alone says none.

## The modifiers

| Modifier | What it does |
| --- | --- |
| `.accessibility(label, role:, value:, help:, selected:)` | Any of the five at once. Each part is also a modifier of its own. |
| `.accessibilityLabel(text)` | The name. On a button or a row, it replaces the words of the texts inside, which aren't said. `.label(text)` is the same. |
| `.accessibilityRole(name)` | What it is said as, from the table below. |
| `.accessibilityValue(value)` | Its value: text, a number, or `true` and `false` for a check box or a switch. |
| `.accessibilityHelp(text)` | A hint about what it does. `.help(text)` is a different modifier: it sets the tooltip ([input](input.md)). |
| `.accessibilitySelected(condition)` | Says that it is selected, or not. |
| `.accessibilityAction(names) { … }` | Other things it does, by name. |
| `.onAccessibilityAction { … }` | The block for the names of `.accessibilityAction`, when they are given apart. |
| `.onAccessibilityPress { … }` | What a screen reader's press does, instead of the view's tap. |

A label on a view that isn't said by itself, such as a plain `VStack`, isn't said: the views inside are said instead. To have such a view said as one thing, give it a role too.

```loom
VStack(spacing: 12, alignment: .leading) {
    HStack {
        Text("Battery")
        Text("82%")
    }.accessibility("Battery", role: "group", value: "82 percent, charging")
    Text("Left").accessibility("Battery left", role: "staticTextValue")
    Text("Images and files are saved for 30 days").accessibility(help: "Change it in Storage")
}.padding(16)
```

### Roles

| Role | Said as |
| --- | --- |
| `button`, `menuItem` | A button. A role doesn't make a view pressable: give it `.onTap` too. |
| `buttonWithChildren` | A button whose views inside are said inside it, each on its own. |
| `checkBox`, `switch`, `radioButton` | A check box, a switch or a radio button. Its value, `true` or `false`, says whether it is on. The value `"mixed"` says on, with ", mixed" after its name. A `CheckBox(mixed: true)` is said as mixed, neither on nor off. |
| `heading` | A heading. |
| `link` | A link. |
| `image` | An image. |
| `slider` | A slider. |
| `progressIndicator`, `levelIndicator` | A progress bar. |
| `staticText`, `text` | A text. |
| `staticTextValue` | A text whose label is its name and whose own words are its value. |
| `group` | One thing: with a label, the label alone; without, the texts inside, the first as the name. |
| `groupWithChildren` | A group whose views inside are said inside it, each on its own. |
| `tabGroup` | A group whose `Segments` inside have tabs for titles. |
| `none` | Nothing: neither the view nor anything inside it is said, and nothing inside it takes the keyboard. |

A role that isn't one of these doesn't compile when it is written as a constant. A role worked out while the page runs, such as `open ? "none" : ""`, is used when it is one of these, and ignored otherwise, so the view keeps the role it would have had. A page uses that to quiet what is behind a dialog while the dialog is open ([layout](layout.md)).

```loom
state tab = 0

VStack(spacing: 12) {
    VStack {
        Segments(titles: ["Chats", "Calls"], binding: $tab).id("tabs")
    }.accessibility("Sections", role: "tabGroup")
    Text(tab == 0 ? "No chats yet" : "No calls yet")
}.padding(16)
```

### Actions

`.accessibilityAction(names) { … }` gives a view other things to do, which a screen reader offers in a menu of its own. `names` is a string or a list of strings. When the user chooses one, the block runs with `action`, the index of the name in the list. An empty name isn't offered, and the names after it keep their indexes, so a list can leave out what doesn't apply.

```loom
state muted = false
state log: [string] = []

HStack {
    Text("Ada")
    Text("online")
}.padding(12).onTap { log.append("open") }
    .accessibilityAction(["Archive", muted ? "Unmute" : "Mute", ""]) {
        if action == 0 {
            log.append("archive")
        } else {
            muted.toggle()
        }
    }
```

The names can be given apart from the block: `.accessibilityAction(["Archive", "Mute"]).onAccessibilityAction { … }`.

A row's swipe actions, from `.reveal`, are offered after the named ones ([lists](lists.md)). A disabled view offers none.

A row of a loop with `.onMove` offers "Move up" and "Move down" after those, or "Move earlier" and "Move later" where the rows go across, each only when the row can go there. The row's help names the keys that do the same, unless the row is disabled or has an `.accessibilityHelp` of its own. The app gives these texts in the user's language ([strings](../../how-to/theme-fonts-and-strings.md)).

### `onAccessibilityPress`

`.onAccessibilityPress { … }` runs when a screen reader presses the view, in place of its `.onTap`. A view with only `.onAccessibilityPress` is a button to a screen reader, and to nothing else. On a bound switch or check box, the press still turns it over and runs `.onChange` first, then the block.

Use it where a tap needs a pointer, such as a view that does something at the point of a tap, and the screen reader should do one thing.

```loom
state rating = 0

HStack(spacing: 4) {
    for n in [1, 2, 3, 4, 5] key n {
        Image(n <= rating ? "star.fill" : "star").frame(width: 24, height: 24)
    }
}.padding(16).onTap { rating = clamp(ceil((x - 16) / 28), 1, 5) }
    .onAccessibilityPress { rating = rating % 5 + 1 }
    .accessibility("Rating", role: "slider", value: "\(rating) of 5")
```

## Lists

- A `List` is a list, and its label and help come from `.accessibility` on it, or on the `ScrollView` around it.
- Each row is said as a row with its place, "3 of 120", counting every row of its section, built or not.
- A heading among the rows of a `for` starts a new section: a `.section` or `.sticky` row, or one with the role `heading`. It isn't counted. A list without headings is one section.
- A list with a `for` over a [long list from the app](lists.md#long-lists-from-the-app) whose rows can be headings is one section too, and its headings are counted: the engine reads only some of those rows.
- A row with `.onTap` can be pressed; its texts are its name and value, as for a button.
- A section header and a sticky row are headings, without a place.
- Moving the screen reader to a row that isn't on screen scrolls the list to it.

```loom
state chats = [["id": 1, "name": "Ada", "text": "See you"], ["id": 2, "name": "Bob", "text": "Thanks"]]
state log: [string] = []

ScrollView {
    List {
        for chat in chats key chat.id {
            HStack {
                Text(chat.name)
                Text(chat.text)
                Button("Call") { log.append("call") }.id("call-\(chat.id)")
            }.padding(12).onTap { log.append("open") }
        }
    }.accessibility("Chats")
}
```

Here each row is the row "Ada", value "See you", 1 of 2, with the button "Call" inside it.

## Not yet

`accessibilityUnclippedFrame`, and `accessibilityAdjustable`, with which a screen reader could raise and lower the value of any view as it does a slider's, are not yet. A page that uses them doesn't compile, and the error says that they aren't supported yet.
