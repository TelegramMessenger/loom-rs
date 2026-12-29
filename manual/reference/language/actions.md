# Events and actions

An action is a block that changes something: after `.onTap`, after every other modifier that starts with `on`, in a timer, or in a function.

<!--
tap Save
tells emit save["Tea"]
shows Saved
-->
```loom
component NotePage {
    event save(text: string)

    state text = "Tea"
    state isSaved = false

    VStack(spacing: 8) {
        Button("Save").onTap {
            emit save(text)
            isSaved = true
        }
        if isSaved { Text("Saved") }
    }
}
```

**A block after a view holds views.** So what a button does stands after `.onTap`, and never after the button itself.

## What an action holds

| Written | Does |
| --- | --- |
| `count += 1`, `names.append("Ann")` | [Changes a state](state.md#changing-it) |
| `let half = count / 2` | Names a value |
| `var sum = 0` | Names one that the action changes: `sum += 1` |
| `if … { … } else { … }`, `if let`, `for … in … { … }`, `switch … { … }` | As among views, with actions inside. A `for` needs no key here. |
| `return` | Ends the function |
| `emit name(…)` | Sends an event |
| `withAnimation(curve) { … }` | What it changes [moves](motion.md) there |
| `after(…) { … }`, `await …`, `try { … }` | [Time and waiting](time.md) |
| `save(3)`, `scroll.to("top")`, `ui.focus("name")` | Calls something that does something |

Each stands on a line of its own.

<!--
tap 0
shows 9
-->
```loom
state total = 0

Text("\(total)").onTap {
    var sum = 0
    for n in [2, 3, 4] {
        if n > 2 { sum += n } else { sum += 1 }
    }
    total = sum + 1
}
```

A line that is only a value does nothing, so it is a mistake:

```loom error
state count = 0

Text("\(count)").onTap { count + 1 }
```

```text
This value isn't used. Leave it out, or keep it with `let`
```

## What a block gets

A block after `.on…` may name what it is given. `e.x` is where the tap was:

<!--
tapAt 50 10
shows Left
tapAt 150 10
shows Right
-->
```loom
state side = "Nowhere"

Rectangle().fill(.card).frame(width: 200, height: 100).onTap { e =>
    side = e.x < 100 ? "Left" : "Right"
}
Text(side)
```

One that needs nothing names nothing, as `.onTap { count += 1 }`. [Input](input.md) says what each block gets.

## Events of the page

A page tells the app what happened with an event. It declares the event with its types, and sends it with `emit`:

<!--
tap Open
tells emit open[7]
-->
```loom
component Page {
    event open(id: int)

    Button("Open").onTap { emit open(7) }
}
```

An event of a component goes [to whoever uses it](components.md#events), and on to the app if nobody handles it.

## Calls from the app

**A function with `public` before it can be called by the app**, as something that happens now: the user pressed a key in the window, or the page is shown again.

```loom
component SearchPage {
    state query = ""

    public func search() {
        query = ""
        ui.focus("query")
    }

    TextField($query, placeholder: "Search").id("query")
}
```

- Only the page's own component has such functions, also when others have states. Only the app and the page call them.
- It gives nothing back. It may wait, and send events.
- An event and a public function can't have one name.
- What *is* so is a parameter instead, such as `isShown: bool`.

## Functions

**A function that gives a value** has the value after `=`, or a block with `let`s and one `return` at its end. An `if` can't stand there: choose with `? :` or `switch`. It changes nothing, so you can call it anywhere:

<!--
shows Two hours
shows 120
-->
```loom
func minutes(hours: int) -> int = hours * 60

func words(hours: int) -> string {
    let count = minutes(hours)
    return count > 60 ? "Two hours" : "An hour"
}

Text(words(2))
Text("\(minutes(2))")
```

- A parameter says its type, and may have a default. A call gives it by place or by name.
- It may call itself, up to 32 deep. Beyond that it is a [mistake](files.md#mistakes-while-a-page-runs).
- It may be for any type: `func firstOr<T>(items: [T], other: T) -> T = items.first() ?? other`.
- It may take a function: `func pick(from: [int], where: (int) => bool) -> [int] = from.filter(n => where(n))`.

**A function that changes something** has a block of actions, and stands in the component whose states it changes. Only an action can call it:

<!--
tap Three more
shows 3
-->
```loom
component Counter {
    state count = 0

    func add(n: int) {
        count += n
    }

    VStack {
        Text("\(count)")
        Button("Three more").onTap { add(3) }
    }
}
```

It can give a value too, with its type after `->`. It then has a `return` on every way to its end, also inside an `if`. Another action uses the value like any other:

<!--
tap Two, then four
shows 3 left, 2 sold
-->
```loom
component Tickets {
    state left = 5
    state sold = 0

    func take(n: int) -> int {
        if n > left { return 0 }
        left -= n
        return n
    }

    VStack {
        Text("\(left) left, \(sold) sold")
        Button("Two, then four").onTap { sold += take(2) + take(4) }
    }
}
```

- Calls run from left to right. What comes after a call sees what it changed: with `left` at 5, `left + take(2) + left` is 5 + 2 + 3.
- `&&`, `||`, `??`, `? :` and `switch` make only the calls that they need.
- A view, a `let` of the component and a function that holds only `let`s and a `return` can't call it.
- An action can't call itself, and a function with `=>` [can't call an action](../../instead.md#in-the-language). Write a `for` there.
- One that waits is called with [`await`](time.md).

```loom error
component Counter {
    state count = 0

    func add() { count += 1 }

    Text("\(add())")
}
```

```text
`add` is an action, and no value. Write it on a line of its own
```
