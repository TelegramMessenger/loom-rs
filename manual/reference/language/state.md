<!-- verified=68e82b7 sources=compiler/src/parser.rs compiler/src/codegen/mod.rs compiler/src/codegen/actions.rs compiler/src/codegen/cps.rs compiler/src/codegen/views.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/exprs.rs page/src/view.rs page/src/handlers.rs page/src/time.rs page/src/items.rs page/src/expr.rs page/src/limits.rs compiler/libraries/time.json compiler/libraries/motion.json -->
# State, actions and handlers

What a page keeps, binds, changes and runs: states, `$` bindings, the bound and plain-value form of each control, actions and what may appear in them, assignment, functions, handlers, `emit`, timers and sources. Read it before you write the first action.

## In short

1. A `state` is a value the page keeps. The app can set it, and the page's actions change it.
2. Views are worked out from the states. When a state changes, what reads it is worked out again, and nothing else.
3. `$name` binds a control to a whole state, so the control changes it. To change a field of a list item, give the control the value and change the list in an action, or give a component `$items[i]` and let it change the item.
4. Only actions change anything. They run in the `{ … }` of a `Button`, of `.onTap` and the other action modifiers, of `on` handlers and of action functions.
5. A pure function returns a value and can be called anywhere. A function that assigns, emits or calls an action is an action function, and runs only in actions.
6. `emit("name", …)` runs the page's `on name(…)` handler. A page with no such handler sends the event to the app.
7. Timers (`after`, `every`, `debounce`, `throttle`) start in actions and run actions later.

## States

<!-- fragment -->
```loom
state query = ""
state selected = nil
state items: [Item] = []
let limit = 20
var page = 0
```

`state name = value` declares a state. At the top of a page, `let` and `var` declare states too: the app can set them and actions can change them, like any other. Inside a view block, an action or a function, `let` and `var` are locals instead.

- **The first value is a constant**, worked out when the page compiles. It can call built-in functions and the page's own pure functions, but not read another state or call the app. Working it out may take at most 100,000 steps: a few hundred records, not thousands. Larger data comes from the app.
- **A type is optional**: `state items: [Item] = []`. With one, the compiler checks the first value and every assignment. [Types](expressions.md#types)
- **The app can set any state** at any time. The page sees the new value at its next update, and no handler runs: views that read the state are worked out again. The app can also hear when the page changes a state. [Embedding from C](../../how-to/embed-from-c.md)
- **Keep the records of one list on one set of fields.** A field that a record lacks reads as `nil`.
- **A state holds at most 1,048,576 values**, counting each item of a list and each field of a record, nested at most 32 deep. A change that would make it larger is dropped.

## Bindings

`$name` lets a control read and write a state. The control shows the state, and when the user changes the control, the engine writes the new value into the state before any action runs.

```loom
state alerts = true
state name = ""
state volume = 0.5

VStack(spacing: 12) {
    HStack(spacing: 8) {
        Toggle(isOn: $alerts)
        Text("Alerts")
    }
    TextField("Name", text: $name)
    Slider(value: $volume, min: 0, max: 1)
    Text(alerts ? "\(name), at \(round(volume * 100))%" : "Off")
}.padding(16)
```

What can be bound:

- `$name`, where `name` is a state of the page.
- A component's parameter that was given a `$` binding of a whole state. Inside the component it is used without `$`: [components](components.md#bindings).

A component can also be given a part of a state, `$items[0]`, `$settings.on` or `$items[i].on`, and its actions change that part. A control can't bind one: [components](components.md#bindings).

What a control can't bind: a field (`$item.on`), a list item (`$items[0]`), a `for` item or a local. The error names the control's plain-value form. Use it, and change the state in an action: [editing an item of a list](#editing-an-item-of-a-list).

Two bindings are written and never read: `ScrollView(offset: $y)` writes how far the list has scrolled, and `.geometry($size)` writes a view's size. [Lists](lists.md), [layout](layout.md)

## Controls: bound and plain-value forms

| Control | Bound form | Plain-value form | The action gets |
| --- | --- | --- | --- |
| `Toggle` | `Toggle(isOn: $on)` | `Toggle(value: on).onChange { … }` | `newValue`, the flipped value |
| `CheckBox`, `RadioButton` | `CheckBox(isOn: $on)` | `CheckBox(value: on).onChange { … }` | `newValue`. A radio button can only be turned on. |
| `Slider` | `Slider(value: $v, min: 0, max: 1)` | `Slider(v).onChange { … }` | `newValue`, kept between `min` and `max` |
| `Segments` | `Segments(titles: […], binding: $i)` | `Segments(titles: […], selected: i).onChange { … }` | `newValue`, the index of the title |
| `TextField`, `SearchField` | `TextField("Name", text: $s)` | none | `.onChange` gets `newValue` after each edit; `.onTap` runs when the user is done, with Return |
| `Pager` | `Pager(selection: $page)` | `Pager(selection: page).onChange { … }` | `newValue`, the page, in the plain-value form |
| `ScrollView` | `ScrollView(offset: $y)`, written only | none | `.onChange` gets `newValue`, the offset |

- **A bound control writes the state, then runs `.onChange`.** When the new value equals the old one, neither happens.
- **A plain-value control writes nothing.** It shows the value the page gives it, and its action decides what changes. So the page can refuse a value, or change a field of a list item.
- **A switch, a check box or a radio button with no `.onChange`** runs its `.onTap` instead, when its value changes.

The controls themselves are in [controls](controls.md).

## Editing an item of a list

Show the item's value with the plain-value form, and change the list in an action that finds the item by its id. The same way edits a nested list.

```loom
state sections = [
    ["id": "private", "on": true, "exceptions": [["id": 1, "name": "Mom"]]],
    ["id": "groups", "on": false, "exceptions": []]
]

func at(id) = findIndex(sections, s => s.id == id)

func setOn(id, on) {
    withAnimation(0.25) { sections[at(id)].on = on }
}

func addException(id, exception) {
    sections[at(id)].exceptions.append(exception)
}

VStack(spacing: 12) {
    for s in slice(sections, 0, 10) key s.id {
        HStack {
            Text(s.id)
            Spacer()
            Toggle(value: s.on).onChange { setOn(s.id, newValue) }.accessibilityLabel(s.id)
        }
        Button("Add") { addException(s.id, ["id": 2, "name": "Dana"]) }
    }
    Spacer()
}.padding(16)
```

Find the item by its id, not by the loop's index, when the loop shows a filtered or sorted list: the index is then of the shown list, not of the state.

A component can change its item itself when it is given `$sections[i]` or `$sections[i].on`, where `i` is the item's index in the state. Its actions then assign or toggle that part, and the page needs no function for it: [bindings](components.md#bindings).

## Actions

An action is a block of statements. Actions run in:

- the `{ … }` of `Button("Title") { … }`;
- the `{ … }` of an action modifier: `.onTap`, `.onChange`, `.onHover` and the others in [input](input.md);
- `on` handlers, action functions and timers.

What an action may contain:

| Statement | What it does |
| --- | --- |
| `x = e`, `x += e`, `x -= e`, `x *= e` | Changes a state or a `var`: [assignment](#assignment) |
| `x.toggle()`, `list.append(e)`, `list.remove(at: i)`, `list.move(from: i, to: j)` | Changes a state: [assignment](#assignment) |
| `let x = e`, `var x = e` | A local, for the rest of the block. A `var` can be changed. A local hides a state of the same name. |
| `if c { … } else if d { … } else { … }` | Runs one branch |
| `for item in list { … }`, `for item, i in list { … }` | Runs the block for each item of the list as it was when the loop started |
| `save(id)` | Runs an action function of the page: [functions](#functions) |
| `lib.function(…)` | Runs an action of a library, such as `scroll.to("list", "bottom")` |
| `emit("name", …)` | Runs a handler, or sends an event to the app: [events](#events) |
| `withAnimation { … }`, `withAnimation(0.4) { … }` | Animates what the block changes, over 0.25 s or the seconds given. `animate` is another name for it. [Animation](animation.md) |
| `after(…) { … }`, `every`, `debounce`, `throttle`, `job.cancel()` | Starts or stops a timer: [timers](#timers) |
| `await lib.function(…)`, `try { … } catch err { … }` | Waits for the app, and catches its failure: [await](expressions.md#await) |
| `return`, `return e` | Ends the handler or the function. Only a function returns a value. |

The seconds of `withAnimation` are a number written in the page, not a value worked out: `withAnimation(d)` doesn't compile.

An action runs at most 100,000 statements. Past that, it stops where it is, and what it changed so far stays changed. It may have at most 255 locals in scope at once; more don't compile.

## Assignment

A target is a state `x`, a field `x.f`, an item `x[i]` or an item's field `x[i].f`, where `i` is an index of a list or a key of a record. A `var` takes `=`, `+=`, `-=` and `*=`; every other change is of a state.

| Change | Examples | What happens |
| --- | --- | --- |
| `= e` | `title = t`, `settings.sound = "chime"`, `rows[i] = row`, `rows[i].title = t` | The target becomes `e` |
| `+= e`, `-= e`, `*= e` | `count += 1`, `rows[i].n -= 1`, `name += "!"` | `x = x + e`, and so on |
| `.toggle()` | `flag.toggle()`, `rows[i].done.toggle()` | `x = !x` |
| `.append(e)` | `list.append(x)`, `rows[i].tags.append("new")` | Adds `e` at the end. A state that isn't a list, `nil` included, becomes `[e]`; a missing field starts a list. |
| `.remove(at: i)` | `list.remove(at: 0)`, `rows[i].tags.remove(at: j)` | Takes the item out. An index outside the list does nothing. |
| `.move(from: i, to: j)` | `list.move(from: from, to: to)`, `rows[i].tags.move(from: 0, to: 2)` | Moves item `i` so that it ends at index `j`, and the items between shift by one. An index outside the list does nothing. |

- **An index outside the list does nothing**, for every change: `rows[10].title = t` on a list of 3 items changes nothing. It doesn't grow the list.
- **On a record, `x[k]` is the field named `k`**, and assigning it adds the field when it is missing.
- **Assigning the value a target already has is no change**: nothing is worked out again.
- **Nothing deeper is a target.** `rows[i].meta.seen = true` and `x.a.b = e` don't compile, and the error says what a target is. Replace the inner value whole: `rows[i].meta = [...rows[i].meta, "seen": true]`, or filter a nested list: `rows[i].tags = filter(rows[i].tags, t => t != tag)`.
- **A `let` is not a target.** Declare it with `var` to change it.

## Functions

| Declaration | Body | Where it runs |
| --- | --- | --- |
| `func name(a, b) = expression` | An expression | Anywhere: views, conditions, actions, other functions |
| `func name(a) { let …; return expression }` | `let`s and one `return` | Anywhere, like the one above |
| `func name(a) { statements }` | An action | In actions only |
| `async func name(a) { statements }` | An action that waits | In actions only, with `await`: [await](expressions.md#await) |

```loom
state name = ""

func valid(n) = count(trim(n)) >= 3

func label(n) {
    let t = trim(n)
    return t == "" ? "Nobody" : t
}

func save() {
    if valid(name) { emit("save", trim(name)) }
}

on reset() { name = "" }

VStack(spacing: 8) {
    TextField("Name", text: $name)
    Text(label(name))
    Button("Save") { save() }.disabled(!valid(name))
    Button("Reset") { emit("reset") }
}.padding(16)
```

- **A function is pure** when its body is an expression, or `let`s followed by a `return`. It reads its parameters, the states and other pure functions, and a call to it is worked out again when what it reads changes: `.disabled(!valid(name))` follows every key the user types. A call with constant arguments is worked out when the page compiles.
- **Anything else makes it an action function**: an `if` statement, an assignment, an `emit`, a call of an action. Called from a view, it doesn't compile: `save is an action function; call it inside an action`.
- **An action function returns a value** with `return e`, and the caller gets it with `await`: `let r = await pick(x)`. Without `await`, only a call as a statement works.
- **An action function is copied into each action that calls it**, and calls nest at most 32 deep. So it can't call itself without end.
- **A pure function can call itself.** Calls nest about 32 deep; a deeper call gives `nil`.
- **A function can't take the name of most built-in functions**, such as `count` or `max`: the error says so. A pure function may take the name of some others, such as `clamp`, `split` or `groupBy`, and then the page's own is called.
- **A function takes at most 16 parameters.** A pure function's body holds at most 64 `let`s.

Typed parameters, results and generic functions are in [expressions](expressions.md#functions-with-types).

## Handlers

`on name(a, b) { … }` is an action with a name. It runs when:

- the page emits it: `emit("name", 1, 2)`;
- the app sends it, with `loom_view_send`;
- the engine sends it, for the names below.

Arguments are given in order. Extra ones are dropped, and missing ones are `nil`. A page has one handler of each name.

| Handler | Sent by the engine when | Arguments |
| --- | --- | --- |
| `on change(name)` | A [source](#sources) has written a new value into a state | The state's name |
| `on key(name, modifiers)`, `on keyUp(name)` | A key is pressed or let go while the page has the keyboard | [Input](input.md) |
| `on fieldKey(…)` | A key is pressed in one of the page's fields | [Input](input.md) |
| `on link(url)` | The user clicks a link in a text. With no such handler, the app gets the event `link`. | The link |
| `on loadMore(id)` | A list nears its end | [Lists](lists.md) |

`on change` doesn't run when the app sets a state, or when an action does. No handler runs by itself when the page opens: an app that wants one sends it.

`exclusive on name() { … }` ignores the handler while an earlier run of it is waiting in an `await`. `Button("Load", exclusive: true) { … }` and `.onTap(exclusive: true) { … }` do the same for one button; in a list, each row's button is apart. Rows are known by their keys, so a row that goes away and comes back still waits. Give the rows a [key](lists.md#keys), or their items an `id`: otherwise a row is known by its position, and a press on another row that is there by then is ignored too. A run that is ignored is dropped, not queued. [Await](expressions.md#await)

## Events

`emit("name", a, b, …)` sends an event. The name is a string written in the page, never a variable.

- **With an `on name` handler in the page**, the handler runs at once, and the app doesn't hear of the event.
- **Without one**, the app gets the event with its arguments.
- **Handlers that emit to handlers** go at most 8 deep. An `emit` deeper than that is dropped: neither a handler nor the app gets it.

## What re-evaluates

The engine keeps, for each expression of a view, the states it reads. A change to a state works out again only the expressions that read it, and what their new values change. Expressions that read nothing that changed cost nothing.

- **A state changes as a whole.** A change to one field of a record, or one item of a list, counts as a change of the state, and everything that reads any part of it is worked out again. Data that changes on its own is cheaper in a state of its own.
- **A call to a pure function** reads what the function reads.
- **Expressions that ask the app**, such as `l10n` or the `format` functions, are also worked out again when the app changes its language, and when the day changes.
- **An expression has a limit**: past 4,000,000 steps, it gives `nil`.

## Timers

| Timer | What it does |
| --- | --- |
| `after(seconds) { … }` | Runs the block once, after the delay |
| `every(seconds) { … }` | Runs the block after each period, until it is cancelled |
| `debounce(key, seconds) { … }` | Runs the block after the delay. A new `debounce` with the same key replaces the waiting one, so the block runs once the calls stop. |
| `throttle(key, seconds) { … }` | Runs the block at once, then drops every `throttle` with the same key until the delay has passed |
| `handle.cancel()` | Stops a timer. On anything that isn't a running timer's handle, `nil` included, it does nothing. |

```loom
state toast = ""
state job = nil
state items = [["id": 1, "name": "Mom"], ["id": 2, "name": "Dana"]]
state removed = nil

func remove(id) {
    removed = first(items, x => x.id == id)
    withAnimation(0.25) { items = filter(items, x => x.id != id) }
    job.cancel()
    toast = "Removed \(removed.name)"
    job = after(5) { toast = "" }
}

func undo() {
    job.cancel()
    withAnimation(0.25) {
        items = items + [removed]
        toast = ""
    }
}

ZStack(alignment: .bottom) {
    VStack {
        for item in slice(items, 0, 20) key item.id {
            Button(item.name) { remove(item.id) }
        }
        Spacer()
    }
    if toast != "" {
        HStack {
            Text(toast)
            Button("Undo") { undo() }
        }.padding(12).background(.card).cornerRadius(10).transition(.fade)
    }
}
```

- **Each timer gives a handle.** Keep it to cancel the timer: `job = after(5) { … }` in a state, or `let t = after(5) { … }` in a local.
- **The block reads the states as they are when it runs**, and the action's locals as they were when the timer started.
- **A block can't `await`**, and the `seconds` are worked out once, when the timer starts.
- **`every` doesn't catch up.** When the page wasn't updated for several periods, the block runs once, and the next period starts from then.
- **Timers belong to the view**, and stop when it closes.

Limits, past which a timer doesn't start: its handle is `nil` and its block never runs, while the rest of the action goes on.

| What | Limit |
| --- | --- |
| Delay | 0 to 3,600 seconds. Shorter than 1 ms is 1 ms, and shorter than 10 ms is 10 ms for `every` and `throttle`. |
| Timers running at once | 256 |
| A key of `debounce` and `throttle` | 128 bytes |

A `throttle` that is dropped also gives `nil`.

## Sources

`state name = first from library.source(arguments)` keeps a state up to date with something that changes on its own: the time, the system's settings, or the app's data. The state starts with `first`, and takes each value the source gives.

```loom
import time
import motion

state now = 0 from time.now(1000)
state count = 0 from time.tick(500, 10)
state reduce = false from motion.reduced()

VStack(spacing: 8) {
    Text("\(floor(now) % 60) seconds past the minute")
    Text("Tick \(count) of 10")
    Text(reduce ? "Reduced motion" : "Full motion")
}
```

- **When the value of an argument changes**, the source starts again with the new arguments.
- **A state has at most one source.** Actions can still change it, until the source gives its next value.
- **`on change(name)`** runs after a source writes a value that differs from the old one.

Loom's sources:

| Source | Gives |
| --- | --- |
| `time.now(ms?, running?)` | The time, in seconds since 1970, every `ms` milliseconds (default 1,000, at least 33), on whole multiples of `ms`. `running` `false` stops it. |
| `time.tick(ms, limit?, restart?, running?)` | 0, 1, 2… every `ms` milliseconds, at least 33. With a `limit` above 0 it stops there. A new `restart` value starts again from 0; `running` `false` pauses it. |
| `time.frame(maxFps?, restart?, running?)` | The milliseconds since it started, up to 60 times a second or `maxFps`. A frame adds at most 250 ms. `restart` and `running` work as in `tick`. |
| `motion.reduced()` | `true` while the user asks for less motion |

The app's sources are declared in its libraries: [library manifests](../library-manifest.md).

## Limits

| What | Limit |
| --- | --- |
| Working out a state's first value, when compiling | 100,000 steps |
| One expression, when the page runs | 4,000,000 steps, then `nil` |
| One action | 100,000 statements, then it stops; 255 locals in scope |
| Handlers emitting to handlers | 8 deep |
| A state's value | 1,048,576 values, 32 deep |
| A list | 100,000 items: an `append` to a full list does nothing |
| A string | 1 MiB of UTF-8, then `nil` |
| Timers | 256 at once, 3,600 seconds at most |
