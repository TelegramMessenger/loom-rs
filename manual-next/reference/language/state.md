# State

A `state` is a value that the page keeps. A view that reads it changes when it does, and nothing else is worked out again.

<!--
tap Add one
shows 1 apple
tap Add one
shows 2 apples
-->
```loom
component Basket {
    state count = 0

    let word = count == 1 ? "apple" : "apples"

    VStack(spacing: 8) {
        Text("\(count) \(word)")
        Button("Add one").onTap { count += 1 }
    }
}
```

**A `let` is worked out from others**, and follows them: `word` changes with `count`. Use a `state` only for what nothing else tells.

**An action sees the new value too**, as soon as it has changed what the `let` is worked out from. That also holds after an [`await`](time.md#waiting):

<!--
tap 0
shows 3
tells cheer["3 apples"]
-->
```loom
extern action cheer(text: string)

component Basket {
    state count = 0

    let words = "\(count) apples"

    Text("\(count)").onTap {
        count += 3
        cheer(words)
    }
}
```

A `let` inside the action keeps its value. So `let before = words`, written before the change, is still the old one after it. One that holds a function reads `words` when it is called.

States, `let`s, events and functions stand at the top of the component, before its views. Any component can have them, and [each place that uses it keeps its own](components.md#pages).

## The first value

A state starts with a value, and gets its type from it. Say the type when the value doesn't tell it:

```loom
state query = ""
state chosen: int? = nil
state names: [string] = []
```

**One that starts from a parameter says that it does so once**, with `once(…)`. When the app changes `name` later, the draft stays as the user left it:

<!--
given name "Ann"
shows Ann
-->
```loom
component RenamePage(name: string) {
    state draft = once(name)

    TextField($draft, placeholder: "Name")
    Text(draft)
}
```

Without `once` it is a mistake, since most values should follow:

```loom error
component RenamePage(name: string) {
    state title = name

    Text(title)
}
```

```text
`title` starts from `name`, and doesn't change when `name` does. Write `let` if it should follow, or
`once(name)` if it shouldn't
```

## Changing it

Only an [action](actions.md) changes a state.

| Written | Does |
| --- | --- |
| `count = 3` | Sets it |
| `count += 1`, `count -= 1`, `count *= 2` | Adds, takes away, multiplies. `+=` also adds to a text. |
| `isOn.toggle()` | `true` becomes `false`, and the other way round |
| `names.append("Ann")` | Adds an item at the end of a list |
| `names.insert("Ann", at: 0)` | Adds one before that place |
| `names.remove(at: 0)` | Takes one out |
| `names.move(from: 0, before: 2)` | Puts the first item before the third |
| `ages["Ann"] = 32` | Sets the value of a key, or adds the key |

**The change can go as deep as the data**:

<!--
tap 0 done
shows 1 done
-->
```loom
type Task { title: string, isDone: bool = false }

component Tasks {
    state tasks = [Task(title: "Bread"), Task(title: "Salt")]

    Text("\(tasks.count(task => task.isDone)) done").onTap {
        tasks[0].isDone = true
    }
}
```

- `move` counts both places before the move. `before:` with the number of items is the end.
- To take out what doesn't fit, filter: `tasks = tasks.filter(task => !task.isDone)`.
- A value of a dictionary may be missing, so it is changed as a whole: `if let vote = votes["a"] { votes["a"] = { ...vote, count: 1 } }`.

## Letting a control change it

`$` before its name hands the state to a [control](controls.md), or to a component that [says that it changes it](components.md#a-parameter-that-the-component-changes):

<!--
change 0 "Ann"
shows Hello, Ann
change 1 true
shows HELLO, ANN
-->
```loom
type Settings { name: string, isLoud: bool }

component Greeting {
    state settings = Settings(name: "", isLoud: false)

    let greeting = "Hello, \(settings.name)"

    VStack(spacing: 8, alignment: .stretch) {
        TextField($settings.name, placeholder: "Name")
        Toggle($settings.isLoud)
        Text(settings.isLoud ? greeting.upper() : greeting)
    }
}
```

A control can also change the value of a key that may be missing, as in `Toggle($flags["sound"])`. It is off until the first change, which adds the key. A component can't be given such a value.

## A state that follows something

`from` ties a state to a source: something outside the page that changes by itself, such as the clock or [the app's data](app.md).

<!--
shows 0 new
delivers 4
shows 4 new
-->
```loom
extern source unread() -> int

component Counter {
    state count = 0 from unread()

    Text("\(count) new")
}
```

- The value before `from` is shown until the source has told its first one.
- What the source is given may be a parameter or another state: `state rows: [Chat] = [] from chats(folder)`. When `folder` changes, the page asks for the new one.
- The page can change such a state too. The next value of the source replaces it.

**`on change(of:)` runs when the source has changed it**, with the value before and the one now:

<!--
delivers 7
delivers 3
shows 3 of 7
-->
```loom
extern source volume() -> int

component Volume {
    state now = 0 from volume()
    state loudest = 0

    on change(of: now) { old, new =>
        if new > loudest { loudest = new }
    }

    Text("\(now) of \(loudest)")
}
```

The block names both values, or none.
