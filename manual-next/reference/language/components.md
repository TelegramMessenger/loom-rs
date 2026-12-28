# Components

A component is a view of your own. It takes parameters, and holds what it shows.

<!--
shows Ann
shows 3
-->
```loom
component Badge(count: int, color: color = .accent) {
    Text("\(count)")
        .padding(h: 6)
        .foreground(.accentText)
        .background(color)
        .cornerRadius(8)
}

component Page {
    HStack(spacing: 8) {
        Text("Ann")
        Badge(count: 3)
        Badge(count: 1, color: .secondary)
    }
}
```

## Pages

**A page is a component that the app opens.** It is written like any other, and any component can be one. Its parameters come from the app. The page follows them when the app changes them, and it can't change them itself.

Any component can have [states](state.md) and functions that change them. Each place that uses it has its own: two counters on a page count apart, and a row that goes away takes its states with it. The component shows what it gets, and says what happened with an event, which goes to the app.

A component with a state can't yet have a `List`, a timer, an action that waits, a control bound to its state, a `$` parameter, a `.contentAnimation`, or what stands in a block after it, and it takes no modifier where it is used. Only the page's own component can. In a row of a `for` it shows one view, and nothing in it has an `.id`, a `.section`, a `.sticky` or a `.moveDisabled`. The compiler names each of these. When the rows of a `List` come from a component with a state, the list builds all of them, not only those that show. A long list of the app's that a state of such a component keeps doesn't follow the app's changes to its rows.

## Parameters

- **A parameter says its type**, also when it has a default: `color: color = .accent`.
- A call gives them by name in any order, or by place: `Badge(3)` and `Badge(count: 3)` are the same.
- One without a default has to be given.
- **A component sees its parameters and what its file sees, and nothing else.** It can't read a state of the page that uses it. Give it the value.

A `let` in a component is a value worked out from the parameters:

<!--
shows A
-->
```loom
component Avatar(name: string, size: number = 40) {
    let letter = name.substring(0, 1).upper()

    ZStack {
        Circle().fill(.card)
        Text(letter).font(size / 2)
    }.frame(width: size, height: size)
}

component Page {
    Avatar(name: "ann")
}
```

## A parameter that the component changes

With `$` before its name, the component can change it, and the change goes to whoever gave it. The one who uses the component writes the `$` too:

<!--
tap +
tap +
shows 2 people
-->
```loom
component Stepper($value: int) {
    HStack(spacing: 8) {
        Button("−").onTap { value -= 1 }.disabled(value == 0)
        Button("+").onTap { value += 1 }
    }
}

component Page {
    state people = 0

    VStack(spacing: 8) {
        Text("\(people) people")
        Stepper($people)
    }
}
```

Give it a state, or a part of one: `$people`, `$chat.isMuted`, `$rows[i].isOn`. Inside the component, `$value` hands it on to a control or to another component. Such a parameter has no default. When `i` changes, `$rows[i]` is another row, also for an action that waits in the component: what it writes afterwards goes to that one. The `i` of a `for` with a `key` follows its row: the write goes to the row with that key, wherever it stands by then, and nowhere when it is gone. When the action gives its row another key itself, it goes on with that row. The write stays at the place `i` in two cases: when the key is the item itself, as in `for name, i in names key name`, and in a long list of the app's.

An action sees every parameter as it is now, also one without `$` and after a wait. If it is about one chat, [keep that one in a `let`](time.md#what-a-wait-can-change) before the wait. When the row or the `if let` that a parameter comes from is gone by then, it keeps the value that the action saw last. What the action wrote itself counts as seen.

## Events

A component says what happened with an event. It declares it, and sends it with `emit`:

<!--
tap Ben
shows Open: 2
-->
```loom
type Person { id: int, name: string }

component PersonRow(person: Person) {
    event open(id: int)

    Text(person.name).padding(8).onTap { emit open(person.id) }
}

component Page {
    state opened = 0

    let people = [Person(id: 1, name: "Ann"), Person(id: 2, name: "Ben")]

    for person in people key person.id {
        PersonRow(person).onOpen { id => opened = id }
    }
    Text("Open: \(opened)")
}
```

- **Whoever uses the component hears the event** with `on` and its name: `open` becomes `.onOpen { id => … }`. The block names what the event holds.
- **An event that nobody handles goes on by itself**, from the component to the one that uses it, and at the end to the app. Nobody has to pass it on.
- **A handler that removes a row finds it by its key**, and not by the `i` of the `for`. If the component waited before it sent the event, `i` is the place from before the wait, and another row may stand there by now. [An example](time.md#a-row-that-goes-after-a-wait)
- What counts is where the view is written. A row that a page puts into the block of another component sends its events to the page, and not to that component.
- A component can't declare an event whose name the language has, such as `tap` or `change`. The page can, since its events go to the app only.

## Content and slots

`content` is where the views of the caller's block go:

<!--
shows Sound
shows On
-->
```loom
component Section(title: string) {
    VStack(spacing: 8, alignment: .stretch) {
        Text(title).font(.heading)
        VStack(alignment: .stretch) { content }.background(.card).cornerRadius(8)
    }
}

component Page {
    Section(title: "Sound") {
        Text("On").padding(12)
    }
}
```

**`slot name { … }` is another such place, with a name.** Its block is what it shows when the caller gives nothing. Without a block, the caller has to give something.

<!--
shows Ann
shows 3
shows ›
-->
```loom
component Line(title: string) {
    HStack(spacing: 12) {
        Text(title).grow()
        content
        slot trailing { Text("›") }
    }.padding(12)
}

component Page {
    Line(title: "Language") { Text("English") }
    Line(title: "Ann") {
        Text("Online")
        trailing: { Text("3").bold() }
    }
}
```

The caller fills a slot with its name and a colon. Everything else in the block is the `content`.

**A slot can hand something over**, as a list does with its rows:

<!--
shows 1. Bread
shows 2. Salt
-->
```loom
component Numbered(items: [string]) {
    for item, i in items key item {
        slot row(item, i + 1)
    }
}

component Page {
    Numbered(items: ["Bread", "Salt"]) {
        row: { item, number => Text("\(number). \(item)") }
    }
}
```

## Modifiers on a component

**A modifier on a component goes to the view at its root.** It wins over the component's own:

<!--
frame Wide: 24 24 _ _
-->
```loom
component Card {
    VStack { content }.padding(12).background(.card).cornerRadius(8)
}

component Page {
    Card { Text("Wide") }.padding(24).fillWidth()
}
```

Here the padding is 24, and the background and the corners are the card's own.

- If the root is an `if` or a `switch`, the modifier goes to the view that is shown.
- A component with several views at its root takes no modifier, since none of them is the one. Put them into a stack.

## What a block of views holds

| Written | |
| --- | --- |
| `Name(…) { … }.modifier(…)` | A view |
| `if c { … } else if d { … } else { … }` | Views under a condition. `if let` too. |
| `switch value { case .a: … else: … }` | The views of [one case](values.md#enums) |
| `for item in list key item.id { … }` | Views for each item |
| `for item, i in list key item.id { … }` | The same, with the item's place, from 0 |
| `let name = value` | A value for the views that follow |
| `content`, `slot name` | What the caller gives, in a component |

<!--
shows 1. Ann (new)
shows 2. Ben
-->
```loom
type Chat { id: int, title: string, unread: int }

let chats = [Chat(id: 7, title: "Ann", unread: 2), Chat(id: 9, title: "Ben", unread: 0)]

for chat, i in chats key chat.id {
    let mark = chat.unread > 0 ? " (new)" : ""
    Text("\(i + 1). \(chat.title)\(mark)")
}
```

**The `key` tells the items apart.** When the list changes, a row with the same key stays the same row: it moves, and doesn't start again. A list of numbers or texts needs no key, since each item is its own.
