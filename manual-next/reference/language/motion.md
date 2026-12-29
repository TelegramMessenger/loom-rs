# Motion

Nothing moves by itself: a change is there at once, unless the page says how it moves.

## A change that moves

### `withAnimation`

```text
withAnimation(curve) { … }
```

What its block changes moves to its new place, size and look. The [curve](#curves) says how, and can't be left out.

<!--
tap Change
moves
wait 2
rests
-->
```loom
state isWide = false

VStack(spacing: 12) {
    Rectangle().fill(.accent).frame(width: isWide ? 240 : 80, height: 40)
    Button("Change").onTap {
        withAnimation(.spring) { isWide.toggle() }
    }
}
```

Place, size, opacity, offset, scale, rotation, corners, shadow, how much of a [`.stroke`](drawing.md#stroke) is drawn, and the colors of the background and the border move. The color of a text doesn't. A shadow fades when its color only gets more or less opaque, and when it comes from or goes to `.clear`. From one color to another it changes at once, its strength too.

### `.animation`

```text
.animation(curve, for: AnimationKind)
```

How this view's own changes move, whoever makes them, and in place of what `withAnimation` says. `for: .color` is for the background and the border alone, and `for: .all` for everything.

<!--
tapAt 12 12
moves
wait 2
rests
-->
```loom
state isOn = false

Circle()
    .fill(isOn ? .accent : .outline)
    .frame(width: 24, height: 24)
    .offset(x: isOn ? 40 : 0)
    .animation(.spring(duration: 0.3, bounce: 0.2), for: .all)
    .animation(.ease(0.1), for: .color)
    .onTap { isOn.toggle() }
```

A change in the middle of a movement goes on from where the view is.

## Curves

A curve says how a movement begins and ends. All times are in seconds.

| Written | Moves |
| --- | --- |
| `.ease(0.2)` | Gently, for 0.2 seconds. What most things need. |
| `.linear(0.2)` | At one speed |
| `.easeIn(0.2)` | Slow at first |
| `.easeOut(0.2)` | Slow at the end |
| `.easeInOut(0.2)` | Slow at both |
| `.spring` | As if a spring pulled it. `.spring(duration: 0.4, bounce: 0.2)` says how quick it is, and how far it swings beyond. It comes to rest a little later. |
| `.bezier(0.2, 0, 0, 1, 0.3)` | Along a curve from a design tool: its four numbers, then the time |

Without a time, as in `.ease`, it takes 0.25 seconds.

| Function | Gives |
| --- | --- |
| `delay(curve, number) -> curve` | The curve, after a wait: `.ease(0.2).delay(0.1)` |

A time that must be a slip is a mistake:

```loom error
state x = 0

Text("Go").offset(x: x).animation(.ease(200), for: .all)
```

```text
This would take 200 seconds. Times are in seconds: `.ease(0.2)`
```

## Views that come and go

### `.transition`

```text
.transition(Transition, out?: Transition, curve?)
```

How a view comes and goes, when an `if` or a `for` adds it or takes it away. It plays without `withAnimation` too, and takes 0.2 seconds unless a curve says another time. The curve is `.linear`, `.easeIn`, `.easeOut` or `.easeInOut`, with a time that is written out. [Others don't work](../../instead.md#motion).

<!--
tap Show
shows Saved
moves Saved
wait 1
rests
tap Show
shows Saved
wait 1
hides Saved
-->
```loom
state isShown = false

VStack(spacing: 8) {
    Button("Show").onTap { isShown.toggle() }
    if isShown {
        Text("Saved").transition(.slide(.bottom, by: 12) + .fade, out: .fade, .easeOut(0.2))
    }
}
```

- **`.fade`** comes from nothing.
- **`.scale(from: 0.8)`** grows from that much of its size, while it fades in. `from:` is 0.6 if you don't say.
- **`.slide(.bottom)`** comes from below its place, by its own height, or by as many points as `by:` says. The side is fixed, and [can't be worked out](../../instead.md#motion).
- **`.none`** is there at once.

`+` joins one with `.fade`.

- It goes the same way back, unless `out:` says another.
- Without a `.transition`, a view that comes or goes in a `withAnimation` fades.
- When the page first shows, nothing plays.
- A row of a `List` that only scrolls into view or out of it doesn't play it, also when the page changes its state meanwhile. The rows that go play it, and so do new ones. The rows that move up into their place don't.

<!--
scroll 2000
rests
tap Remove
moves Row 50
rests Row 51
rests Row 64
wait 1
hides Row 50
tap Add
moves Row 100
rests Row 51
-->
```loom
state rows = range(100)

VStack {
    HStack {
        Button("Remove").onTap { rows = rows.filter(n => n != 50) }
        Button("Add").onTap { rows = rows.slice(0, 50) + [100] + rows.slice(50) }
    }.frame(height: 40)
    List {
        for n in rows key n {
            Text("Row \(n)").frame(height: 40).transition(.fade)
        }
    }.grow()
}.fillHeight()
```

### `.matchedGeometry`

```text
.matchedGeometry(string)
```

One element that is in two places. When a change in a `withAnimation` takes one view away and brings another with the same name, the new one flies there from where the old one was.

<!--
tap Change
moves
wait 1
rests
-->
```loom
state isLarge = false

VStack {
    if isLarge {
        Rectangle().fill(.accent).frame(width: 240, height: 160).matchedGeometry("cover")
    } else {
        Rectangle().fill(.accent).frame(width: 60, height: 40).matchedGeometry("cover")
    }
    Button("Change").onTap {
        withAnimation(.ease(0.3)) { isLarge.toggle() }
    }
}
```

## Movement that plays by itself

### `.keyframes`

```text
.keyframes(scale?: [number], opacity?: [number], rotation?: [number], x?: [number], y?: [number], background?: [color], foreground?: [color], times?: [number], duration: number, curve: curve = .linear, repeat: int | Repeat = 1, reverses: bool = false, restart?: T)
```

Goes through lists of values, one after the other. Each list has at least two, and they are as far apart in time as each other, unless `times:` says where each stands, from 0 to 1.

<!--
moves
wait 60
moves
-->
```loom
state mistakes = 0

VStack(spacing: 12) {
    Circle()
        .fill(.warning)
        .frame(width: 8, height: 8)
        .keyframes(scale: [1, 1.4, 1], opacity: [1, 0.5, 1], duration: 1.2, repeat: .forever)
    Text("Wrong code")
        .keyframes(x: [0, -6, 6, -3, 0], duration: 0.3, restart: mistakes)
        .onTap { mistakes += 1 }
}
```

- `curve:` can't be a spring, and its time is written out. The rest [doesn't work](../../instead.md#motion).
- `repeat:` is how many times it plays, or `.forever`.
- With `reverses: true` it goes back the same way each time.
- It plays once when the view comes, and again when `restart:` or another of its values changes. To play it only after a mistake, put the view into two branches of an `if`, one without `.keyframes`.
- `x:` and `y:` move the view as [`.offset`](layout.md#offset) does. While it plays, each stands in for the view's own `.offset`, `.scale` or `.opacity`.

## Less motion

Some people get dizzy from movement, and tell their system so. `env.reducedMotion` is `true` for them. Give them a fade instead:

<!--
shows Hello
rests
-->
```loom
state isShown = true

if isShown {
    Text("Hello").transition(env.reducedMotion ? .fade : .scale(from: 0.8))
}
```
