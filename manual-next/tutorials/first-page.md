# Your first page

You build a shopping list, one step at a time: a text, a button, a field, and a list that the app keeps. It takes about 20 minutes. Each step is a whole page, so you can compile it.

## 1. A text

A page is a file that ends in `.loom`. Write this into `Shopping.loom`:

<!--
shows Shopping
-->
```loom
component Shopping {
    Text("Shopping").font(.heading)
}
```

Put the line `// converted` above it. Save it in the folder of this repository, copy [app.loom](../app.loom) from `manual-next` there too, and run this in that folder:

```powershell
cargo run --release -p loom-compile -- --prelude app.loom Shopping.loom
```

The first time, this builds the compiler, which takes minutes. `app.loom` is the file with the app's fonts and colors. [Compile and look](../reference/language/files.md#compile-and-look) says more, and how to see the page in a window.

`component` gives the page a name and holds its views. `Text` is a view, and `.font(.heading)` a modifier: it changes the view before it. `.heading` is one of the fonts that the app names.

## 2. Two rows

Views stand in stacks. A `VStack` puts them one below the other, and an `HStack` side by side:

<!--
shows Bread
-->
```loom
component Shopping {
    VStack(spacing: 12, alignment: .stretch) {
        Text("Shopping").font(.heading)
        HStack(spacing: 8) {
            Text("Bread").grow()
            Text("2").foreground(.secondary)
        }
        .padding(12)
        .background(.card)
        .cornerRadius(8)
    }
    .padding(16)
}
```

- `.stretch` makes everything in the stack as wide as the stack.
- `.grow()` gives the name all the width that is left, so the number stands at the end.
- `.padding(12)` is room inside the row, and its background reaches under that.

## 3. Something that changes

A `state` is a value that the page keeps. What reads it changes with it. Only an action changes it, and an action stands in a block after a modifier such as `.onTap`:

<!--
shows 1
tap More
shows 2
-->
```loom
component Shopping {
    state count = 1

    VStack(spacing: 12) {
        Text("Bread")
        Text("\(count)").foreground(.secondary)
        Button("More").onTap { count += 1 }
    }
    .padding(16)
}
```

`\(count)` puts the value into the text.

## 4. A list

A `type` says what one thing is made of. `for` shows a row for each, and `key` says how to tell them apart:

<!--
shows 0 of 2 bought
change 0 true
shows 1 of 2 bought
-->
```loom
type Item { id: int, name: string, isBought: bool = false }

component Shopping {
    state items = [Item(id: 1, name: "Bread"), Item(id: 2, name: "Salt")]

    let bought = items.count(item => item.isBought)

    VStack(spacing: 12, alignment: .stretch) {
        Text("\(bought) of \(items.count()) bought")
        List {
            for item, n in items key item.id {
                HStack(spacing: 8) {
                    CheckBox($items[n].isBought).accessibility(item.name)
                    Text(item.name).foreground(item.isBought ? .secondary : .text)
                }
                .padding(8)
            }
        }
        .grow()
    }
    .padding(16)
}
```

- `let bought` is worked out from the items, and follows them.
- `$items[n].isBought` hands that part of the state to the check box, which changes it.
- A `List` builds only the rows near the screen. `.grow()` gives it the height that is left.

## 5. A field

The user types a name, and Return adds it:

<!--
change 0 "Milk"
key Enter
shows Milk
-->
```loom
type Item { id: int, name: string }

component Shopping {
    state items = [Item(id: 1, name: "Bread")]
    state name = ""

    func add() {
        if name.trim().isEmpty() { return }
        let last = items.maxBy(item => item.id)?.id ?? 0
        items.append(Item(id: last + 1, name: name.trim()))
        name = ""
    }

    VStack(spacing: 12, alignment: .stretch) {
        TextField($name, placeholder: "What do you need?").onSubmit { add() }
        List {
            for item in items key item.id {
                Text(item.name).padding(8)
            }
        }
        .grow()
    }
    .padding(16)
}
```

A function that changes something is an action too, so only an action can call it.

## 6. The app keeps the items

So far the page keeps the items, and they are gone when it closes. In a real app, the app keeps them. The page then gets them as a parameter, and tells the app what the user wants with events:

<!--
given items [{"id": 1, "name": "Bread", "isBought": false}]
shows Bread
change 0 "Milk"
key Enter
tells emit add["Milk"]
-->
```loom
type Item { id: int, name: string, isBought: bool }

component Shopping(items: [Item]) {
    event add(name: string)
    event buy(id: int, isBought: bool)

    state name = ""

    VStack(spacing: 12, alignment: .stretch) {
        TextField($name, placeholder: "What do you need?").onSubmit {
            if !name.trim().isEmpty() { emit add(name.trim()) }
            name = ""
        }
        List {
            for item in items key item.id {
                HStack(spacing: 8) {
                    CheckBox(item.isBought)
                        .onChange { now => emit buy(item.id, now) }
                        .accessibility(item.name)
                    Text(item.name)
                }
                .padding(8)
            }
        }
        .grow()
        if items.isEmpty() {
            Text("Nothing to buy").foreground(.secondary)
        }
    }
    .padding(16)
}
```

The check box has no `$` now: it shows what the app says, and asks the app for a change. The app stores it and gives the page the new items.

**That is the whole idea of a page.** Data comes in as parameters, events go out, and a state is only for what nobody else needs to know, such as a text that is half typed.

## Where to go on

- [Components](../reference/language/components.md) make one row out of many views.
- [Layout](../reference/language/layout.md) and [Controls](../reference/language/controls.md) show what else there is.
- [The examples](../examples/README.md) are whole pages to copy from.
