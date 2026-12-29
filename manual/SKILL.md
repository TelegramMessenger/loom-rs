---
name: loom
description: Write, check and fix Loom pages, the .loom files of the Loom UI engine. Use when a task creates or changes a .loom file, or asks why one doesn't compile or looks wrong.
---

# Writing Loom pages

A page is a `.loom` file: what it shows, what it remembers, and what happens when somebody uses it. You have hardly read any of this language, so don't guess. Write, compile, read the message, repair, and compile again. The messages say what to write instead.

Compile from the folder of this repository, with the app's shared file:

```powershell
cargo run --release -p loom-compile -- --prelude app.loom Shopping.loom
```

[Compile and look](reference/language/files.md#compile-and-look) has the other options.

## In short

1. **A page is a component.** Its members come first: `event`, `state`, `let`, `func`. Then come its views.
2. **Data comes in as parameters, and events go out** with `emit`. A state is only for what the app needn't know.
3. **A block after a view holds views.** What happens on a tap stands after a modifier: `Button("Save").onTap { … }`.
4. **Only actions change a state.** They stand after `.on…`, in timers, and in functions with such a block.
5. **`$state` lets a control change it.** Without `$`, the control shows a value, and `.onChange` decides.
6. **Every `for` over records has a `key`**: `for chat in chats key chat.id { … }`.
7. **Colors, fonts and pictures are the app's**, by name and without quotes: `.accent`. Look for the file with its `extern` lines, and use only what is there.
8. **What may be missing has a `?`**, and `if let` or `??` before it is used.
9. **All times are in seconds**, and all lengths in points.

## One page

<!--
given chats [{"id": 1, "title": "Ann", "isMuted": false}, {"id": 2, "title": "Ben", "isMuted": true}]
change 0 "b"
hides Ann
tap Ben
tells emit open[2]
change 1 false
tells emit mute[2, false]
change 0 "x"
shows Nothing found
-->
```loom
type Chat { id: int, title: string, isMuted: bool }

component Chats(chats: [Chat]) {
    event open(id: int)
    event mute(id: int, isMuted: bool)

    state query = ""

    let found = chats.filter(chat => chat.title.lower().contains(query.lower()))

    VStack(alignment: .stretch) {
        TextField($query, placeholder: "Search").margin(12)
        List {
            for chat in found key chat.id {
                HStack(spacing: 8) {
                    Text(chat.title).lineLimit(1).grow()
                    Toggle(chat.isMuted)
                        .onChange { now => emit mute(chat.id, now) }
                        .accessibility("Mute \(chat.title)")
                }
                .padding(h: 16, v: 12)
                .background(.clear, hover: .cardOver, press: .cardPressed)
                .onTap { emit open(chat.id) }
            }
        }
        .grow()
        if found.isEmpty() { Text("Nothing found").padding(24) }
    }
}
```

## What goes wrong most

- A `List` or a `ScrollView` beside other views is as high as its rows, and scrolls once it has no more room. With `.grow()` it always takes all the room that is left.
- The `for` stands directly in its `List`, and its rows always show something. Rows to leave out go before it: `for chat in chats.filter(chat => chat.isOpen)`.
- A round picture needs `.clip()` besides `.cornerRadius`.
- `.frame` includes the padding. For room outside, there is `.margin`.
- A button with only a picture and a control without a label have no name for a screen reader. Give them `.accessibility("…")`. `CheckBox`, `RadioButton` and `Toggle` take a label: `CheckBox($isOn) { Text("Stay") }`.
- Two statements on one line need a `;` between them.
- Something that the language doesn't have is refused by name. [What to write instead](instead.md) helps with what pages meet most. Don't build around it in silence: say that the page needs it.

## Where to look

| For | Read |
| --- | --- |
| What a file holds, how things are written | [Files](reference/language/files.md), [Types and expressions](reference/language/values.md) |
| Components, events, content | [Components](reference/language/components.md) |
| States, sources | [State](reference/language/state.md) |
| Actions, timers, `await` | [Actions](reference/language/actions.md), [Time](reference/language/time.md) |
| `extern` | [What the app gives](reference/language/app.md) |
| Views and modifiers | [Layout](reference/language/layout.md), [Text](reference/language/text.md), [Drawing](reference/language/drawing.md), [Lists](reference/language/lists.md), [Controls](reference/language/controls.md), [Input](reference/language/input.md), [Motion](reference/language/motion.md), [Screen readers](reference/language/accessibility.md) |
| Functions and types | [Functions](reference/language/functions.md), [Types](reference/language/types.md) |
| Pages to copy from | [Examples](examples/README.md) |

## Before you are done

- The page compiles without a warning.
- Read it once for each case: nothing there, one row, many, a very long text, turned off.
- Follow each action: which states change, and which events go out.
