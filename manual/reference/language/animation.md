<!-- verified=68e82b7 sources=page/src/motion.rs page/src/transition.rs page/src/keyframes.rs page/src/curve.rs page/src/drawing.rs page/src/view.rs compiler/src/parser.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/lint.rs compiler/libraries/motion.json include/loom.h -->
# Animation

How a change on the page moves instead of jumping: animated updates, curves and springs, transitions for views that come and go, key frames, and views that fly from one place to another. Read it when something should animate, or when it animates in a way you didn't expect.

## What animates

Nothing animates by itself. A change animates when the update that makes it is animated, or when the view has an animation of its own.

| How | What animates |
| --- | --- |
| `withAnimation { ... }` around the change | Every property of every view the change moves, and views that come and go. |
| `.animation(...)` on a view | That view's properties, whenever they change, on its own curve. |
| `.colorAnimation(...)` on a view | That view's colors, on a curve of their own. |
| `meta structuralAnimation = seconds` | Only frames and views that come and go, and only when views are added, removed or moved. |

The properties that animate are the frame, opacity, `offset`, `scale`, `rotation`, the corner radius, the background, the border's color and width, the shadow, and the value of a control. The color of text doesn't, though [key frames](#key-frames) can play it.

A resize, a new theme or a new language never animates.

## Animated updates

`withAnimation { ... }` runs its block, and the update that follows animates over 0.25 seconds on an ease-out curve. `withAnimation(0.4) { ... }` takes another duration, a number written in place. `animate` is another name for it.

```loom
state open = false

VStack(spacing: 12) {
    Button(open ? "Close" : "Open") { withAnimation { open = !open } }
    Rect().fill(.blue).frame(width: open ? 240 : 80, height: 40).cornerRadius(8)
}
```

A view with an `.animation` of its own keeps its own curve in an animated update.

`meta structuralAnimation = 0.2` at the top of a page animates the frames of every update that adds, removes or moves views, over that many seconds on an ease-out curve. Other properties don't animate in those updates. It is 0, off, unless the page sets it. A view that comes in such an update comes where it ends: when a stack around it moves or grows, the view stays in its place on screen rather than moving with it.

## A view's own animation

`.animation(curve)` animates the view whenever one of its properties changes, in any update. `.animation()` with nothing is 0.25 seconds.

```loom
state on = false

VStack(spacing: 12) {
    HStack(spacing: 8) {
        Toggle(isOn: $on)
        Text("Move")
    }
    Circle().fill(.blue).frame(width: 40, height: 40)
        .offset(x: on ? 160 : 0)
        .animation(.bouncy)
}
```

It applies to the view itself, not to the views inside it.

`.colorAnimation(curve)` times the background and border colors apart from the rest. `.colorAnimation()` is 0.25 seconds.

## Curves

A curve is one of these:

| Form | Curve |
| --- | --- |
| a number, `0.3` | The default curve, a bezier of (0.25, 0.1, 0.25, 1), over that many seconds, at most 10. |
| `true` | The default curve over 0.25 seconds. `false` or 0 is none. |
| `.linear`, `.easeIn`, `.easeOut`, `.easeInOut`, `.default` | That curve over 0.25 seconds. |
| `.spring`, `.smooth` | A spring with a response of 0.5 seconds and no bounce. |
| `.bouncy` | Response 0.5, bounce 0.3. |
| `.snappy` | Response 0.3, bounce 0.15. |
| `.interactive` | Response 0.15, no bounce. |
| `[x1, y1, x2, y2]`, `cubicBezier(x1, y1, x2, y2)`, `"cubic-bezier(x1, y1, x2, y2)"` | A cubic bezier over 0.25 seconds. `x` is held to 0 to 1, `y` to -10 to 10. |

The named curves are `easeIn` (0.42, 0, 1, 1), `easeOut` (0, 0, 0.58, 1), `easeInOut` (0.42, 0, 0.58, 1) and `linear`.

With labels, `.animation(...)` takes the parts of a curve:

| Labels | Curve |
| --- | --- |
| `duration:`, `curve:` | A timing curve, or a named spring, over `duration` seconds: `.animation(duration: 0.4, curve: "easeInOut")`. `duration` is 0.25 when left out. |
| `response:` or `spring:`, `bounce:` | A spring: how long it takes to get near its target, and how much it overshoots, -1 to 0.95. |
| `stiffness:`, `damping:`, `mass:` | A spring by its physics. `mass` is 1 and `damping` critical when left out. |
| `springDuration:`, `duration:` | With `stiffness:`: plays `springDuration` seconds of the spring over `duration` seconds. |
| `delay:` | Waits that many seconds first, at most 10. Goes with any of the above. |

A spring ends when it is within 0.1% of its target, after 0.1 to 4 seconds. `.spring` takes 0.73 seconds.

```loom
state on = false

VStack(spacing: 12) {
    Button("Move") { on = !on }
    Rect().fill(.blue).frame(width: 40, height: 40)
        .offset(x: on ? 160 : 0)
        .animation(response: 0.4, bounce: 0.2, delay: 0.1)
    Rect().fill(.green).frame(width: 40, height: 40)
        .offset(x: on ? 160 : 0)
        .animation(duration: 0.5, curve: "easeInOut")
}
```

A change in the middle of an animation starts from where the view is.

## Views that come and go

A view comes when an `if` turns true or a `for` gets an item, and goes when it turns false or loses one. `.transition(...)` says how it comes and goes.

```loom
state shown = false

VStack(spacing: 12) {
    Button(shown ? "Hide" : "Show") { withAnimation(0.3) { shown = !shown } }
    if shown {
        Text("Hello").padding(12).background(.secondary).cornerRadius(8)
            .transition("slideBottomFade|fade")
    }
}
```

Without `.transition`, a view that comes in an animated update fades in over the update's duration, and one that goes fades out. Only the topmost new view fades, so nested fades don't multiply. A view with a transition plays it in any update, animated or not. Views that are there when the page first shows don't play theirs.

### How a view comes

| Name | What it does |
| --- | --- |
| `none` | Nothing. |
| `fade`, `opacity` | Fades in. |
| `grow` | Grows from 0.2 of its size, fading in. |
| `springGrow` | The same, on a bouncing spring. |
| `softGrow` | Grows from 0.1 of its size on a soft spring, fading in over 0.2 seconds. |
| `scale`, `pop` | Grows from 0.6 on a spring, fading in over 0.2 seconds. |
| `bounce` | Grows from 0.1, bouncing, over 0.3 seconds. |
| `slide` | Rises 12 points and fades in, over 0.25 seconds. |
| `slideLeading` | Slides in from the leading edge of its parent, fading in, over 0.2 seconds. |
| `slideLeft`, `slideRight`, `slideTop`, `slideBottom` | Slides in from that side, by its own width or height. |
| `slideLeftFade`, `slideRightFade`, `slideTopFade`, `slideBottomFade` | The same, fading in. |

A name can be followed by its numbers: `name@amount/seconds/curve`.

| Part | Meaning |
| --- | --- |
| `@amount` | For `grow`, `springGrow`, `softGrow` and `bounce`, the size it starts from. For a slide, the distance in points. |
| `/seconds` | Its duration, at most 10. |
| `/curve` | `linear`, `easeIn`, `easeOut`, `easeInOut` or `spring`, after a duration. |

Without them, a transition whose row above gives no duration takes the view's own `.animation` curve, or else `easeInOut` over 0.2 seconds. `softGrow` takes 0.3 seconds.

### How a view goes

A `|` splits the transition in two: how the view comes, then how it goes. `"grow|shrink"` grows in and shrinks out.

| After `\|` | What it does |
| --- | --- |
| `none` | Goes at once. |
| `fade` | Fades out. |
| `shrink`, `springShrink`, `softShrink` | Shrinks to 0.2 of its size (`softShrink` to 0.1), fading out. `@amount` sets the size. |
| `slideLeft`, `slideRight`, `slideTop`, `slideBottom` | Slides out to that side. Add `Fade` to fade too. |
| `+xN` | Drifts `N` points sideways as it goes: `"fade\|shrink@0.5+x20"`. |

The same `@amount/seconds/curve` parts work after `|`. `"|shrink"` keeps the default for coming and only says how to go.

Without `|`, the view goes by fading out: over the update's duration in an animated update, and otherwise on the fade of its own transition played backwards. A slide without `Fade` has no fade, so then the view goes at once.

A view that is going stays on screen until its transition ends, and the app gets it marked as leaving.

### Rows that come and go

Rows of a `for` come and go like any view. In an update that isn't animated, the rows after one that comes or goes jump to their new places. With `meta structuralAnimation`, they slide there.

Rows of a `List` that come into view or go out of it because the user scrolls don't come or go: they have no transition, also when the page changes its state while it scrolls. Rows that come up because other rows of the list went have one, and so do rows that leave because others came.

```loom
meta structuralAnimation = 0.25

state items = [1, 2, 3]

VStack(spacing: 8) {
    Button("Add") { items.append(items.count + 1) }
    for i in slice(items, 0, 20) key i {
        Text("Row \(i)").transition("slideLeftFade|fade")
    }
}
```

## Views that fly

`.matchedGeometry(name)` makes a view that comes fly from where a view of the same name went, in the same update. The one that goes leaves at once. `.matched(name)` is another name for it. It also flies from one page to another in the same window, in an app that supports this.

```loom
state big = false

VStack {
    Button("Swap") { withAnimation { big = !big } }
    if big {
        Rect().fill(.blue).frame(width: 240, height: 160).cornerRadius(16).matchedGeometry("card")
    } else {
        Rect().fill(.blue).frame(width: 80, height: 60).cornerRadius(8).matchedGeometry("card")
    }
}
```

It flies only in an animated update, or when the view has its own `.animation`. It takes the view's own curve, or else the ease-out curve and the duration of the update, like everything else that moves in it.

## Changing text

`.contentTransition(name)` on a `Text` animates a change of its text: the old text goes as the new one comes, over 0.22 seconds on an ease-out curve. It plays whenever the text changes after the first time, in any update.

| Name | What it does |
| --- | --- |
| `push`, `pushDown` | The new text comes from above and pushes the old one down. |
| `pushUp` | The new text comes from below. |
| anything else, such as `fade` or `textMorph` | The old text fades out and the new one in. |

```loom
state count = 0

VStack(spacing: 12) {
    Text("\(count)").font(.title).contentTransition("push")
    Button("Add") { count += 1 }
}
```

The compiler warns about `push`, `pushUp`, `pushDown` and `textMorph` on a view that isn't a `Text`, such as `Button("title")`: put the `Text` inside it.

## Key frames

`.keyframes(...)` plays values one after another on a view, by itself, without a change to the page. Each track is a list of at least 2 values, at most 128.

```loom
state shakes = 0

VStack(spacing: 16) {
    Rect().fill(.red).frame(width: 60, height: 40)
        .keyframes(rotation: [0, -15, 15, -10, 0], duration: 0.5, restart: shakes)
    Button("Shake") { shakes += 1 }
    Circle().fill(.blue).frame(width: 20, height: 20)
        .keyframes(scale: [1, 1.3, 1], opacity: [1, 0.6, 1], duration: 1.2, curve: "easeInOut", repeat: true)
}
```

| Track | Values |
| --- | --- |
| `opacity` | 0 to 1. |
| `scale`, `scaleX`, `scaleY` | Factors of its size. |
| `rotation` | Degrees. |
| `x`, `y` | Offsets in points. |
| `width`, `height` | Sizes in points. `width` grows the view to the right, also from right to left. |
| `shadowOpacity` | The shadow's opacity. |
| `background` | Colors. |
| `foreground`, `color` | Colors of its text or image. |

| Label | Default | Meaning |
| --- | --- | --- |
| `duration` | 1 | Seconds for one pass, 0.01 to 60. |
| `times` | evenly spaced | When each value is reached, 0 to 1. It needs as many times as values. |
| `curve` | `linear` | The curve between values. |
| `curves` | | A curve for each step, in order, at most 64. The last is used for the rest. |
| `<track>Curve` | | A curve for one track: `opacityCurve`, `colorCurve`. |
| `repeat` | once | `true` plays forever; a number plays that many times, at most 1,000,000. |
| `autoreverse` | `false` | Each pass plays forward and back. |
| `delay` | 0 | Seconds before it starts. |

Key frames start again whenever one of their arguments changes. A label the engine doesn't know, such as `restart:` above, still counts, so a counter there restarts them. When they end, the view shows its own values again.

## Less motion

The app tells the engine when the user wants less motion. The page reads it from the `motion` library, and can choose a plainer animation then.

| Function | What it is |
| --- | --- |
| `motion.reduced()` | A source: `true` while the user wants less motion. It changes when the setting does. |

```loom
import motion

state reduced = false from motion.reduced()
state shown = false

VStack(spacing: 12) {
    Button("Toggle") { withAnimation { shown = !shown } }
    if shown {
        Text("Hello").transition(reduced ? "fade" : "springGrow|springShrink")
    }
}
```

The engine itself doesn't turn animations off.

## What the app plays

The engine works out each animation, and the app plays it: for each property, the value it goes from and to, the curve and when it starts, or the key frames. A property has one animation at a time. The engine's own fade, grow and shift play how views come, go and look pressed, on top of the view's own values. See [how a page runs](../../explanation/how-a-page-runs.md).

## Not yet

These compile to an error that says they aren't supported yet: `speed`, `timeOffset`, `beginTime`, `scrub`, `flightSource`, `flightTarget`, `onFlight`.

These compile, and do nothing yet: `keyframes(offset:)`, `keyframes(settle:)`, `keyframes(phase:)`, `contentTransition("stream")`, `contentTransition("pushNumeric")`, and `contentTransition` on a view that isn't a `Text`.
