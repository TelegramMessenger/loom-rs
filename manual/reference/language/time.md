# Time and waiting

All times are in seconds.

## Timers

| Written | Runs its block |
| --- | --- |
| `after(0.3) { … }` | Once, 0.3 seconds later |
| `every(1) { … }` | Again and again, each second |
| `debounce(0.3) { … }` | Once, when no new call has come for 0.3 seconds |
| `throttle(0.3) { … }` | At once, and then not again for 0.3 seconds |

They stand in actions.

<!--
tap Save
shows Saved
wait 2
hides Saved
-->
```loom
state isSaved = false

Button("Save").onTap {
    isSaved = true
    after(2) { isSaved = false }
}
if isSaved { Text("Saved") }
```

**`debounce` is for what the user types**: the search starts once they stop.

<!--
change 0 "a"
change 0 "an"
tells 
wait 0.3
tells emit find["an"]
-->
```loom
event find(text: string)

state query = ""

TextField($query, placeholder: "Search").onChange { text =>
    debounce(0.3) { emit find(text) }
}
```

**Each of the four gives a timer**, and `cancel()` stops it. Keep it in a state to stop it later, and not in [a part of a state](../../instead.md#in-the-language), which doesn't work:

<!--
tap Start
wait 1
wait 1
shows 2
tap Stop
wait 1
shows 2
-->
```loom
state seconds = 0
state clock: Timer? = nil

VStack(spacing: 8) {
    Text("\(seconds)")
    Button("Start").onTap {
        clock = every(1) { seconds += 1 }
    }
    Button("Stop").onTap {
        if let clock { clock.cancel() }
    }
}
```

The timers of a page end with it. A time is at most an hour: with a longer one, no timer starts, and it is `nil`.

## Waiting

`await` waits for an answer and then goes on. Meanwhile the page works as always.

<!--
tap Search
tells await search["tea"]
shows Searching
answers ["Green tea", "Black tea"]
shows 2 found
-->
```loom
extern async func search(text: string) -> [string]

component SearchPage {
    state found: [string] = []
    state isBusy = false

    VStack(spacing: 8) {
        Button("Search").onTap {
            isBusy = true
            found = await search("tea")
            isBusy = false
        }
        Text(isBusy ? "Searching" : "\(found.count()) found")
    }
}
```

| Written | Waits |
| --- | --- |
| `await sleep(0.2)` | That long |
| `let found = await search("tea")` | For the answer of [the app](app.md), for a minute at most. Then it fails. |
| `await(timeout: 5) search("tea")` | The same, for 5 seconds at most. Then it fails. |
| `let both = await all(first(), second())` | For all, and gives a list of the answers |
| `let one = await race(first(), second())` | For the first answer, and drops the others |
| `let one = await race(first(), sleep(5))` | For 5 seconds at most. Then `one` is `nil`. |

- `all` and `race` take 2 to 8 calls of the app's functions or of `sleep`. If one fails before they are done, they fail.
- An `await` stands alone, or right after `=`.
- An action keeps its own names. After a wait, states, parameters and `let`s are as they are now, [and may be about something else](#what-a-wait-can-change).
- In `rows[i] = await load()`, `i` is worked out before the wait.
- A function that waits and gives a value starts with `async`: `async func load() -> int { … }`. It is called with `await` too.
- One that waits and gives nothing is a plain `func`. What stands after its call runs when it is done, and `await` before the call changes nothing.
- A function also waits when it calls one that waits.
- What a page waits for ends with the page.

## What a wait can change

While an action waits, the user goes on, and the page may show another chat by then. So keep in a `let` what the action is about, before the wait:

<!--
tap Delete
tap Next
answers true
tells await confirm["Delete this chat?"]; delete[1]
-->
```loom
extern async func confirm(text: string) -> bool
extern action delete(chat: int)

component DeleteButton(id: int) {
    Button("Delete").onTap {
        let chat = id
        let isSure = await confirm("Delete this chat?")
        if isSure { delete(chat) }
    }
}

component Page {
    state open = 1

    VStack(spacing: 8) {
        DeleteButton(id: open)
        Button("Next").onTap { open += 1 }
    }
}
```

With `delete(id)` it would delete chat 2 here. The same holds in a timer, and after an `emit` that changes something.

### A row that goes after a wait

A question in a row takes its time, and the list may change meanwhile. So the row sends its key, and the page looks for the row with it:

<!--
tap Delete Salt
tap Eat the first
answers true
shows Delete Tea
hides Delete Salt
-->
```loom
extern async func confirm(text: string) -> bool

type Item { id: int, name: string }

component ItemRow(item: Item) {
    event delete(id: int)

    Button("Delete \(item.name)").onTap {
        let id = item.id
        let isSure = await confirm("Delete it?")
        if isSure { emit delete(id) }
    }
}

component Page {
    state items = [Item(id: 1, name: "Bread"), Item(id: 2, name: "Salt"), Item(id: 3, name: "Tea")]

    VStack(spacing: 8) {
        for item in items key item.id {
            ItemRow(item).onDelete { id =>
                let i = items.findIndex(item => item.id == id)
                if i >= 0 { items.remove(at: i) }
            }
        }
        Button("Eat the first").onTap { items.remove(at: 0) }
    }
}
```

With `for item, i in …` and `items.remove(at: i)` the tea would go here: `i` is still the place from before the wait. A list whose items are their own key, as in `for name in names key name`, is searched the same way.

## When it fails

`try` runs its block, and `catch` when something in it failed. `reason` is a text that says why. It is `"timeout"` when no answer came in time, and otherwise what the app says:

<!--
tap Load
fails "No network"
shows No network
-->
```loom
extern async func load() -> string

component Page {
    state text = ""

    VStack {
        Button("Load").onTap {
            try {
                text = await load()
            } catch reason {
                text = reason
            }
        }
        Text(text)
    }
}
```

Without a `try`, the action ends there, and the app is told.

## One at a time

What happens when the user taps again while the action still waits? As written so far, it runs twice. Two words change that:

- **`exclusive: true` ignores the new one**, as for a button that sends something.
- **`latest: true` ends the old one**, as for a search that a newer one replaces.

<!--
tap Send
tap Send
tells await send[]
answers true
shows 1 sent
-->
```loom
extern async func send() -> bool

component Page {
    state sent = 0

    VStack {
        Button("Send").onTap(exclusive: true) {
            let isSent = await send()
            if isSent { sent += 1 }
        }
        Text("\(sent) sent")
    }
}
```

Every modifier that starts with `on` takes them. In the rows of a `for`, a control's `.onChange` and a component's event don't.

Each counts for itself: a button and a field's `.onSubmit` that send the same thing need a state such as `isSending` between them. Before `on change(of:)` they stand as a word: `latest on change(of: folder) { … }`.

## The clock

### `time.now`

```text
time.now(every: number = 1, running: bool = true) -> date
time.now() -> date
```

`time.now(every: 60)` is a source: a state [that follows it](state.md#a-state-that-follows-something) is the moment, told anew each minute. `time.now()` without `every:` is the moment once, for a first value and in actions.

```loom
state now = time.now() from time.now(every: 60)

Text(format.date(now, .time))
```

With `running: false` it stands still, as in `time.now(every: 1, running: isOpen)`.

### `time.tick`

```text
time.tick(every: number, limit?: int, restart?: T, running: bool = true) -> int
```

Counts 0, 1, 2 and so on. `limit:` is the last one, and a new `restart:` begins again at 0.

<!--
shows 0
wait 0.5
wait 0.5
wait 0.5
shows 2
-->
```loom
state step = 0 from time.tick(every: 0.5, limit: 2)

Text("\(step)")
```

### `time.frame`

```text
time.frame(rate: number = 60, restart?: T, running: bool = true) -> number
```

The seconds since it started, for each frame that is drawn, at most 60 times a second, or `rate:` times. It works out the page again each time, so prefer an [animation](motion.md), which doesn't.

### `sleep`

```text
sleep(number)
```

Waits, and gives nothing. In a `race` it is the limit for the others.
