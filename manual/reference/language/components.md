<!-- verified=68e82b7 sources=compiler/src/parser.rs compiler/src/codegen/views.rs compiler/src/codegen/modules.rs compiler/src/codegen/mod.rs compiler/src/codegen/actions.rs compiler/src/libraries.rs compiler/libraries command/src/main.rs include/loom.h docs/INTERFACE.md -->
# Components, modules and libraries

How a page reuses views and code: components with parameters, content and slots, bindings passed into them, modules in other files, the app's prelude, and libraries. Read it when a page starts to repeat itself, or needs the app's own functions.

## Components

A component is a view of the page's own, made of other views. It is declared once and used like a built-in view.

```loom
state alerts = true

component Card(title: string, subtitle = "\(title) settings") {
    VStack(alignment: .leading, spacing: 4) {
        Text(title).bold()
        Text(subtitle).foreground(.secondary)
        content
    }.padding(12).background(.card).cornerRadius(10)
}

VStack(spacing: 12) {
    Card(title: "Alerts") {
        HStack(spacing: 8) {
            Toggle(isOn: $alerts)
            Text("On")
        }
    }
    Card("Sounds", "Pick one")
    Spacer()
}.padding(16)
```

- **A component's name** is unique in the page, and by habit starts with a capital.
- **Parameters** take an optional type and an optional default: `subtitle = "\(title) settings"`. A default can use the parameters before it.
- **Arguments** go by label, in any order, or by position, in the order of the parameters. A parameter with no default needs an argument.
- **The body** holds views, and `let`s that name values for the views after them. A component holds no state of its own: what it shows comes from its parameters and the page's states.
- **A component is expanded where it is used**, as if its views were written there. It costs nothing at run time that the same views written out would not, and it can't use itself: expansion goes at most 32 levels deep.

| Error | When |
| --- | --- |
| `unknown parameter x for Card` | An argument has a label that isn't a parameter |
| `missing argument title for Card` | A parameter with no default has no argument |
| `too many arguments for Card` | More arguments than parameters |
| `duplicate component Card` | Two components of one name |
| `component Card expands too deeply` | It uses itself, directly or through others |

### Modifiers on a component

`Card(title: "Alerts").padding(4)` applies its modifiers to the component's root view, after the root's own: a modifier the call repeats wins. A component whose body is several views has them stacked in a `VStack` when the call has modifiers; with none, the views are placed where the call is, as if written there.

## Content and slots

`content` in a component's body marks where the views given after the call go. With no views after the call, it shows nothing. A component without `content` shows none of them.

A slot is content with a name. `slot footer { … }` in the body declares one, with views to show when the call gives none. `slot footer` with no block must be given by every call.

```loom
component Section(title: string) {
    VStack(alignment: .leading, spacing: 4) {
        slot header { Text(title).font(.headline) }
        content
        slot footer
    }.padding(12)
}

VStack(spacing: 12) {
    Section(title: "Private chats") {
        Text("Mom")
        slot footer { Text("1 exception") }
    }
    Section(title: "Groups") {
        slot header { Text("Groups and channels").bold() }
        Text("No exceptions")
        slot footer { Text("") }
    }
    Spacer()
}
```

The call gives a slot with `slot name { … }` among its views. The other views are the content.

A slot can pass values to the views the call gives. The component writes `slot row(o) { fallback }`, and the call names them, `slot row(name) { … }`:

```loom
component Picker(options) {
    VStack(alignment: .leading) {
        for o in slice(options, 0, 10) key o {
            slot row(o) { Text(o) }
        }
    }
}

VStack(spacing: 12) {
    Picker(options: ["Mom", "Dana"])
    Picker(options: ["Mom", "Dana"]) {
        slot row(name) { Text(name.upper).bold() }
    }
}
```

| Error | When |
| --- | --- |
| `missing slot footer` | The call doesn't give a slot that has no fallback |
| `unknown slot x for Section` | The call gives a slot the component doesn't declare |
| `slot` outside a component | A page's own view block can't declare one |

## Bindings

A component's parameter given a `$` binding is that state, inside the component: the component's controls can bind it, and its actions can change it. It is written without `$` in the body, and a component can pass it on to another component the same way.

```loom
state count = 0

component Stepper(value) {
    HStack(spacing: 8) {
        Button("-") { value -= 1 }
        Text("\(value)")
        Button("+") { value += 1 }
    }
}

component LabelledStepper(label, value) {
    HStack {
        Text(label)
        Spacer()
        Stepper(value: value)
    }
}

VStack(spacing: 12) {
    Stepper(value: $count)
    LabelledStepper(label: "Count", value: $count)
    Spacer()
}.padding(16)
```

A binding can also be a part of a state: an item, `$flags[i]`, a field, `$settings.sound`, or a field of an item, `$rows[i].on`. The component's actions change that part with `=`, a compound assignment such as `+=`, or `toggle()`, and the rest of the state stays as it was. The index is worked out where the component is used, so a `for` can give each row its own item. Any other change, such as `append`, is an error, and so is a control in the component that binds it: `a control binds a whole state, not a part of flags`.

```loom
state open = [false, false]

component Folder(title, open) {
    VStack(alignment: .leading) {
        Text(title).onTap { open.toggle() }
        if open { Text("Inside") }
    }
}

VStack(spacing: 12) {
    for name, i in ["Inbox", "Sent"] key i {
        Folder(title: name, open: $open[i])
    }
}.padding(16)
```

A parameter given a plain value can be read, not changed: `value was given a value, and only a $state can be changed`, also when the page has a state of the same name. A control in the component can't bind it either. To change an item of a list from a component, pass `$items[i]`, or pass the item and an id and `emit` an event the page handles: [editing an item of a list](state.md#editing-an-item-of-a-list).

## Modules

A module is a `.loom` file of declarations that pages and other modules import.

<!-- fragment -->
```loom
import format

type Contact { id: int, name: string, size: int }
enum Mood { calm, busy }

let rowPadding = 12

func sizeLabel(bytes) = format.fileSize(bytes)

component ContactRow(contact: Contact) {
    HStack {
        Text(contact.name)
        Spacer()
        Text(sizeLabel(contact.size))
    }.padding(rowPadding)
}
```

Saved as `parts/rows.loom`, it is imported with a name, and what it declares is used under that name:

<!-- fragment -->
```loom
import rows from "./parts/rows.loom"

state people: [rows.Contact] = [["id": 1, "name": "Ann", "size": 2048]]
state mood: rows.Mood = .calm

VStack {
    for p in slice(people, 0, 50) key p.id {
        rows.ContactRow(contact: p)
    }
    Text(mood == .calm ? "Calm" : "Busy").padding(rows.rowPadding)
    Spacer()
}
```

`import "./parts/rows.loom"`, with no name, puts what the module declares among the page's own names: `ContactRow(contact: p)`, `[Contact]`.

What a module may declare:

| Declaration | In a module |
| --- | --- |
| `type`, `enum` | Yes |
| `component` | Yes |
| `func` with an expression body, or `let`s and a `return` | Yes |
| `let name = value` | Yes. In a module it is a constant, not a state. |
| `import` | Yes: libraries and other modules |
| `state`, `var`, `on`, `title`, `meta`, root views | No: `modules may declare types, enums, components, functions and let constants` |

- **A module imports the libraries it uses itself.** The page that imports it doesn't need to: ``add `import format` to use format.fileSize`` is reported in the module.
- **`export`** may go before a declaration, and changes nothing: everything a module declares can be imported.
- **A name declared twice**, by two modules imported without a name, or by such a module and the page, doesn't compile: `duplicate imported declaration`. A module's name can't be a library's name either.
- **A cycle** of modules that import each other doesn't compile: `module import cycle`, with the files in order.

### Paths and the root folder

A path starts with `./` or `../`, ends in `.loom`, uses `/` and no `\`, and has at most 512 characters. It is read from the folder of the file that imports it.

A path may not leave the root folder: `the module path leaves the source folder`. The root is the page's own folder, unless `loom-compile --root folder` names another one that holds the page. An app that compiles pages itself finds modules with the `module` callback of `loom_page_compile`, which decides where a path leads: [embedding from C](../../how-to/embed-from-c.md).

| Limit | |
| --- | --- |
| A module file | 1 MiB |
| Modules in one page | 64 |
| `import`s in all of them | 256 |
| Modules importing modules | 32 deep |
| All the source of a page with its modules | 4 MiB |

## The app's prelude

A prelude is a `.loom` file that the app gives with every page: `loom-compile --prelude prelude.loom`, or `prelude` in `loom_page_compile`. Every page and every module sees what it declares, with no `import`. It is where the app keeps the components and constants of its design.

<!-- fragment -->
```loom
let pageInset = 16

component SectionHeader(title: string) {
    Text(title.upper).font(.caption).foreground(.secondary).padding(pageInset)
}
```

<!-- fragment -->
```loom
VStack(alignment: .leading) {
    SectionHeader(title: "Notifications")
    Text("Private chats").padding(pageInset)
}
```

- **A prelude gives components and `let` constants**, and nothing else: its `state`, `func`, `on` and views are ignored, with no error.
- **The page's own names win**: a page that declares its own `SectionHeader` uses it.
- **A page compiled without the prelude** fails on the names it takes from it: `unknown view SectionHeader`.

How the app adds its prelude when it builds: [loom-compile](../loom-compile.md).

## Libraries

A library is a set of functions, and sometimes modifiers, that a page calls by the library's name. A page imports each library it uses: `import format`. A call without the import doesn't compile: ``add `import chats` to use chats.title``.

Loom's own libraries are `format`, `text`, `time`, `motion`, `scroll` and `ui`, listed in [functions](functions.md). The app adds its own, each described by a JSON manifest that it gives the compiler: `loom-compile --library chats.json`. The format is in [library manifests](../library-manifest.md), and how the app answers the calls is in [functions and views of the app's own](../../how-to/app-functions-and-views.md).

A function of a library has one of four kinds, and each goes in its own place:

| Kind | Called | Example |
| --- | --- | --- |
| `pure` | In an expression. It gives a value now, and is asked again when its arguments change. | `Text(chats.title(chatId))` |
| `action` | As a statement in an action. It gives nothing back. | `Button("Open") { chats.open(chatId) }` |
| `source` | After `from`, to keep a state up to date: [sources](state.md#sources) | `state unread = 0 from chats.unread(chatId)` |
| `async` | With `await` in an action: [await](expressions.md#await) | `let found = await chats.search("Ann")` |

With the manifest of the library manifests page, `chats`, this page compiles:

<!-- fragment -->
```loom
import chats

state chatId = 1
state unread = 0 from chats.unread(chatId)
state status = ""

on load() {
    try {
        let found = await chats.search("Ann")
        status = "\(count(found)) found"
    } catch err {
        status = "Failed: \(err)"
    }
}

VStack(spacing: 8) {
    Text(chats.title(chatId))
    Text("\(unread) unread")
    Button("Open") { chats.open(chatId) }.sheen(.accent)
    Button("Search") { emit("load") }
    Text(status)
}
```

Each call is checked against the manifest:

| Error | When |
| --- | --- |
| `chats.title(id) takes 1 arguments` | A call with too few or too many arguments. Parameters the manifest marks optional may be left out. |
| `chats.title returns a value; use it in an expression` | A `pure` function called as a statement |
| `chats.open is an action; call it in an action block` | An `action` function called in an expression |
| ``chats.title is not a source; only sources go after `from` `` | Anything but a `source` after `from` |
| ``chats.search is async; call it with `await` `` | An `async` function called without `await` |

### Modifiers of the app's own

A manifest can declare modifiers, such as `.sheen(color?)` above. A page that imports the library uses them on any view, after or among the language's own. Without the import, `.sheen` is `unknown modifier .sheen`; with the wrong number of arguments, the error shows the modifier's parameters.

The engine doesn't act on them. It hands each view's modifiers of the app's own to the app, with their arguments worked out, and again when the states they read change. A theme name such as `.accent` reaches the app as the text `"accent"`. What a modifier does is the app's: [functions and views of the app's own](../../how-to/app-functions-and-views.md).

A manifest can't declare a modifier of the language: one named `padding` is refused when the compiler reads it.

### Names

- **A library of the app's with the name of one of Loom's replaces it.** The exception is `ui`: the app can add functions to it, but `ui.pass`, `ui.focus` and `ui.returnFocus` stay the engine's.
- **A library and a module can't share an import name.**
