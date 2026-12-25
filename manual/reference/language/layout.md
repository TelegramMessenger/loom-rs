<!-- verified=68e82b7 sources=page/src/layout.rs page/src/view.rs page/src/drawing.rs page/src/document.rs page/src/transition.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/views.rs compiler/src/codegen/lint.rs docs/INTERFACE.md docs/FEATURES.md -->
# Layout

How a page gives each view its size and place: the stacks, `Grid`, `Wrap`, `Group`, `ViewThatFits`, `Spacer` and `Divider`, every modifier that sizes, pads or moves a view, `geometry`, whole pixels, and how to build layouts that change with the page's width and overlays such as dialogs and menus. Read it when a view is the wrong size or in the wrong place.

## How layout works

Layout runs from the root view down, once per update in which something changed.

1. A parent offers each child a size: a width and a height, either of which may be unlimited.
2. The child answers with the size it takes. A stack answers with the size of its children, plus its padding. A `Text` answers with its text, wrapped at the offered width. A control, an `Image` or a `Media` answers with what the app measures for it.
3. The parent puts the child at a position inside itself, by its alignment.

Some views take all the space they are offered, rather than the size of what is in them:

| View or modifier | Takes |
| --- | --- |
| `Rect()`, `Circle()` with no size | All the offered space. When one side is unlimited, it takes the other side's length: a `Rect()` in a `VStack` 400 wide is 400 by 400. A `Circle()` is a square of the shorter side. |
| `Spacer()` | The free space along its stack. |
| `.fillWidth()`, `.fillHeight()` | The offered width or height. |
| `.grow()` | A share of the free space along its stack. |
| `Divider()` | The whole length across its stack. |
| `Slider`, `Progress`, `TextField`, `SearchField` | The offered width, when the app doesn't measure them. |

A view's frame is the box it is drawn in. It includes its padding and not its margin.

## Stacks

| View | Lays out its children |
| --- | --- |
| `VStack(spacing, alignment:) { … }` | From top to bottom. |
| `HStack(spacing, alignment:) { … }` | From leading to trailing. |
| `ZStack(alignment:) { … }` | On top of each other: later children are drawn above earlier ones. |

| Argument | What it is | Default |
| --- | --- | --- |
| `spacing`, first and unlabelled, or `spacing:` | Points between children. | 8 |
| `alignment:` | Where children go across the stack. | `.center` |

```loom
VStack(spacing: 12, alignment: .leading) {
    Text("Storage").font(.headline)
    HStack(spacing: 4, alignment: .firstBaseline) {
        Text("12.4").font(size: 28)
        Text("GB used").color(.secondary)
    }
    ZStack(alignment: .bottomTrailing) {
        Rect().fill(.surface).frame(height: 80).cornerRadius(8)
        Text("62%").padding(8)
    }
}.padding(16)
```

### Alignment

| Stack | `alignment:` values |
| --- | --- |
| `VStack` | `.leading`, `.center`, `.trailing`, `.stretch` |
| `HStack` | `.top`, `.center`, `.bottom`, `.firstBaseline` (also `.baseline`), `.lastBaseline`, `.stretch` |
| `ZStack` | `.topLeading`, `.top`, `.topTrailing`, `.leading`, `.center`, `.trailing`, `.bottomLeading`, `.bottom`, `.bottomTrailing` |

`.stretch` (also `.fill`) gives every child the stack's whole width in a `VStack`, or its whole height in an `HStack`. `.firstBaseline` lines texts up by their first lines, `.lastBaseline` by their last.

`.align(value)` on a stack is the same as its `alignment:`, and so is the `alignment:` of its `.frame`. On a `Text`, `.frame(alignment:)` doesn't move the text inside its frame: use `.textAlign` ([text](text.md)).

`.alignSelf(value)` on a child places that child alone, whatever its stack's alignment says.

### Free space along a stack

When a `VStack` is taller than its children, or an `HStack` wider, `.justify(value)` says where the children go. It applies only when no child is flexible: a `Spacer`, a child with `.grow()`, or a child with an unlimited `maxHeight` in a `VStack` or `maxWidth` in an `HStack`.

| `.justify` value | The children go |
| --- | --- |
| `.center` | In the middle. The default. |
| `.start`, `.top`, `.leading` | At the start. |
| `.end`, `.bottom`, `.trailing` | At the end. |
| `.spaceBetween` | First at the start, last at the end, the free space shared between them. |

`.spacing(n)` on a stack is the same as its `spacing` argument.

### How a stack shares its space

A `VStack` offers each child its own width and an unlimited height, so texts wrap at its width. Then it shares what is left of its height among its flexible children:

- A `Spacer()` gets exactly its share.
- A child with `.grow(n)` gets its share, or its own height if that is more.
- Shares are weighted by `grow`: `.grow(2)` gets twice the share of `.grow()`. A `Spacer` and a child flexible by its `maxHeight` weigh 1.
- Nothing gets less than 0: when the children don't fit, flexible children get nothing.

An `HStack` with a limited width works in this order:

1. Children with a size of their own are laid out first: `Image`, `Toggle`, `CheckBox`, `RadioButton`, `Spinner`, `Circle`, `Media`, `Segments`, and any child with a fixed or percentage width.
2. The others are asked for their width with no limit. If they all fit, each gets that width.
3. If they don't, the width left is shared by `.priority(n)`, highest first: a child of a higher priority gets up to its whole width before one of a lower priority gets any. Children of equal priority share the width equally, and their texts wrap. The default priority is 0.
4. Flexible children share what is still free, as in a `VStack`.

```loom
HStack {
    Text("A very long name that would push the date off the row").lineLimit(1)
    Text("Yesterday").priority(1)
}.padding(16)
```

Here the date keeps its whole width, and the name gets the rest and is cut short.

A `ZStack` is as big as its largest child. A child with `.fillWidth()` or `.fillHeight()` takes the whole box in that direction.

## `Grid`

`Grid(columns) { … }` puts its children in rows of `columns` cells, left to right, then top to bottom.

| Argument or modifier | What it is | Default |
| --- | --- | --- |
| `columns`, first and unlabelled, or `columns:` | The number of columns, 1 to 64. | 2 |
| `spacing:` | Points between columns and between rows. | 8 |

The grid takes the offered width, or 80 points a column when the width is unlimited. It splits the width into equal columns once, for every row; pixels left over go one each to the last columns. Each child fills its cell: the column's width and the row's height, which is the height of the row's tallest child.

```loom
Grid(3, spacing: 4) {
    for n in range(9) key n {
        Text("\(n + 1)").padding(12).background(.surface)
    }
}.padding(16)
```

For a grid over a long list, which builds only the rows on screen and can choose its columns from a cell width, use `LazyGrid` ([lists](lists.md)).

## `Wrap`

`Wrap(spacing) { … }` lays its children out in a row, and starts a new row when the next child doesn't fit.

| Argument | What it is | Default |
| --- | --- | --- |
| `spacing`, first and unlabelled, or `spacing:` | Points between children, and between rows. | 6 |

Each child keeps its own size. Children in a row line up at their tops, and a row is as tall as its tallest child. The `Wrap` is as wide as its widest row.

```loom
Wrap(8) {
    for tag in ["Travel", "Food", "Photography", "Music", "Books"] key tag {
        Text(tag).padding(h: 10, v: 4).background(.surface).cornerRadius(12)
    }
}.padding(16)
```

## `Group`

`Group { … }` holds views without being a view of its own: its children are laid out by the `Group`'s parent, as if they were written there. It is for giving several views a modifier at once.

Only the modifiers that children inherit apply to a `Group`: `.foreground` (`.color`), `.font`, `.fontSize`, `.fontWeight`, `.fontDesign`, `.monospaced`, `.italic` and `.hidden`. The page compiles with any other modifier on a `Group`, such as `.padding` or `.background`, and that modifier does nothing. To pad or fill several views, put them in a stack.

```loom
state compact = false

VStack(alignment: .leading) {
    Group {
        Text("Name")
        Text("Phone")
    }.font(size: 13).color(.secondary)
    Group {
        Text("Notes")
        Text("History")
    }.hidden(compact)
}.padding(16)
```

## `ViewThatFits`

`ViewThatFits { … }` shows the first child that fits in the offered width without wrapping, and the last child when none does. A child fits when its width with no limit is at most the offered width. Only the child chosen is laid out, drawn and read by a screen reader.

The child chosen takes its own width. To make it take the whole offered width, give it `.fillWidth()`.

```loom
ViewThatFits {
    HStack {
        Button("Save changes") {}.id("save-wide")
        Button("Discard changes") {}.id("discard-wide")
    }
    VStack {
        Button("Save") {}.id("save")
        Button("Discard") {}.id("discard")
    }
}.padding(16)
```

## `Spacer` and `Divider`

`Spacer()` takes the free space along its stack, shared with other flexible children. `Spacer().frame(width: 30)` in an `HStack`, or `.frame(height: 30)` in a `VStack`, is a fixed gap. `.grow(n)` weighs its share.

`Divider()` is a line 1 point thick, across the direction its parent lays out in: a horizontal line in a `VStack`, a vertical one in an `HStack`, an `HList`, a horizontal `ScrollView`, a `Wrap` or a `Button`'s row. It is as long as its parent is across. A vertical divider in a parent whose height is unlimited is 16 points tall. Its color is `.foreground`, or else the theme's color named `separator`. `.frame(height: 2)` makes a horizontal one thicker.

```loom
VStack(spacing: 0) {
    Text("Inbox").padding(12)
    Divider()
    HStack {
        Text("Read")
        Divider()
        Text("Unread")
    }.frame(height: 32)
    Divider().frame(height: 2).color(.accent)
    Spacer()
}
```

## Size

| Modifier | What it does |
| --- | --- |
| `.frame(width:, height:)` | A fixed size. Either may be left out. The first argument may be unlabelled: `.frame(120)` is a width. |
| `.frame(minWidth:, maxWidth:, minHeight:, maxHeight:)` | Limits on the size the view would take. |
| `.frame(alignment:)` | The same as `.align`: where the view's children go. |
| `.width(n)`, `.height(n)` | The same as `.frame(width: n)` and `.frame(height: n)`. |
| `.minWidth(n)`, `.maxWidth(n)`, `.minHeight(n)`, `.maxHeight(n)` | The same as the `frame` arguments. |
| `.fillWidth()` | Takes the offered width: `.frame(maxWidth: .infinity)`. |
| `.fillHeight()` | Takes the offered height: `.frame(maxHeight: .infinity)`. |
| `.grow(n)` | Takes a share of the free space along its stack, weighted by `n`. `.grow()` is `.grow(1)`, and `.flexible()` is the same. |
| `.priority(n)` | In an `HStack` that is too narrow, which children keep their width first. Higher first; default 0. |
| `.aspect(ratio)` | Keeps width ÷ height at `ratio`. |

**Lengths.** A length is a number of points, a percentage, or `.infinity`. A percentage, `50%` or `"50%"`, is of the space the parent offers inside the view's margin, and needs that space to be limited. `.infinity` (also `"infinity"`) as a `maxWidth` or `maxHeight` takes the offered space; as a `minWidth` or `minHeight` it fills the offered space too.

**Limits.** A view takes the size its content needs, then its `max` limits make it smaller and its `min` limits make it bigger. When a `min` and a `max` disagree, the `min` wins. A `Text` with a `maxWidth` smaller than its text wraps.

**Aspect.** With a `width`, or `fillWidth()` in a parent whose width is known, `.aspect(ratio)` gives the height; with only a `height`, or `fillHeight()`, it gives the width. When a limit then cuts one side, the other side follows so the ratio holds. With neither, it sets the height of a plain `Rect()` or `Circle()` where the parent's height isn't known, as in a `VStack`. On other views with neither a `width` nor a `height` it has no effect.

```loom
VStack(spacing: 12) {
    Rect().fill(.accent).frame(width: 50%).aspect(16 / 9).cornerRadius(8)
    Text("A caption that wraps inside a narrow frame").frame(maxWidth: 160)
    Text("At least 120").frame(minWidth: 120).background(.surface)
    Text("Full width").fillWidth().background(.surface)
}.padding(16)
```

## Padding and margin

`.padding` adds space inside the view's frame, between its edge and its content. Its background fills it, and a tap on it is a tap on the view. `.margin` adds space outside the frame: the parent counts it, and nothing is drawn there.

| Form | Sides |
| --- | --- |
| `.padding(n)` | All four. |
| `.padding(h: n, v: m)` | `h:` (`horizontal:`) leading and trailing, `v:` (`vertical:`) top and bottom. |
| `.padding(top:, bottom:, leading:, trailing:)` | Each side. `left:` is `leading:`, `right:` is `trailing:`, `all:` is all four. |
| `.paddingH(n)`, `.paddingV(n)`, `.paddingTop(n)`, `.paddingBottom(n)`, `.paddingLeading(n)`, `.paddingTrailing(n)` | One or two sides. |
| `.margin(…)`, `.marginH(n)`, `.marginV(n)`, `.marginTop(n)`, `.marginBottom(n)`, `.marginLeading(n)`, `.marginTrailing(n)` | The same forms, outside the frame. |

**The frame includes the padding.** `.padding(10).frame(width: 100, height: 40)` and `.frame(width: 100, height: 40).padding(10)` both give a view 100 by 40 whose content has 80 by 20. The order of the two modifiers doesn't change that. The compiler warns about the second order, because it reads as if the padding were outside:

```text
padding after a fixed .frame(...) is inside the frame: the view keeps the frame's size and its content shrinks. For space outside the view use .margin(...), or put the padding before the frame
```

For space around a view of a fixed size, use `.margin`:

```loom
HStack(spacing: 0) {
    Text("Tag").frame(width: 60, height: 24).background(.surface).margin(4)
    Text("Next").padding(4).background(.surface)
}
```

## Hidden, moved and named views

| Modifier | What it does |
| --- | --- |
| `.hidden()`, `.hidden(condition)` | Takes the view out of the layout: it takes no space, the stack's spacing around it goes too, and it isn't drawn, tapped, focused or read by a screen reader. |
| `.offset(x:, y:)`, `.offsetX(n)`, `.offsetY(n)` | Draws the view moved by that many points. Its frame, and every other view, stay where layout put them. |
| `.id(name)` | Names the view, for `scroll.to`, `ui.focus`, tests, and the app, which gets the name with the item. |

## Geometry

`.geometry($slot)` writes the view's frame into a state after layout, as a record:

| Field | What it is |
| --- | --- |
| `width`, `height` | The frame's size, padding included, margin not. |
| `rootX`, `rootY` | The frame's top-left corner, from the page's top-left. |

A `ScrollView` adds its scroll position and the size of its content ([lists](lists.md)).

Give the state a starting value. When the geometry changes, the page is laid out again in the same update, up to 2 more times, so views that depend on it are right in the same frame. A value that would flip back to one it had less than 0.25 seconds ago isn't written, so a view whose size depends on its own geometry can't make the page loop. `.onChange` on the same view runs each time the geometry is written, with `newValue` the record.

```loom
state size = ["width": 0, "height": 0]

VStack(alignment: .leading) {
    Text("\(size.width) × \(size.height)")
    Spacer()
}.padding(16).fillWidth().fillHeight().geometry($size)
```

## Whole pixels

Every edge falls on a whole pixel at the page's scale:

- A length of `v` points is `round(|v| × scale − 0.01)` pixels, with its sign put back, and never 0 unless `v` is 0. Half a pixel rounds down, and a 1-point line never disappears. An app whose theme sets `halves_up` has halves round up.
- This holds for fixed sizes and their limits, padding, margins, spacing and border widths, on every view.
- What a text or a control measures is rounded up to a whole pixel.
- Percentages and aspect ratios are taken from the parent's whole pixels and rounded half down.
- Shares of free space and centring round down. The pixels left over go one each to the last shares.

So at a scale of 1.5, `.frame(width: 5)` is 7 pixels (4.67 points), and three equal shares of 100 points are 50 pixels each. Equal lengths are equal in pixels wherever they are, and views that touch never leave a gap. Moving and transformed views aren't rounded.

## The root view

The root view's frame is the whole page, whatever size modifiers it has. Its children are laid out inside it as in any other view, so a root `VStack` shorter than the page has its children centred, both ways. When an `if` or a `Group` is all there is at the top, the one view in it is the root view ([pages](pages.md#the-root-view)).

To start at the top, end the root `VStack` with a `Spacer()`, give it `.justify(.top)`, or make the root a `ScrollView`. To start at the leading edge, give it `alignment: .leading`.

```loom
VStack(alignment: .leading) {
    Text("Settings").font(.title)
    Text("Everything about this account")
    Spacer()
}.padding(16)
```

## Layouts that follow the width

A page lays out once for the width it has, and again when the app changes its size. To change the layout with the width, read the root's `geometry` and choose with `if`:

```loom
state size = ["width": 0, "height": 0]
state selected = 0
state items = [["id": 1, "title": "One"], ["id": 2, "title": "Two"]]

component ListPane() {
    VStack(spacing: 0, alignment: .leading) {
        for item in slice(items, 0, 50) key item.id {
            Text(item.title).padding(12).fillWidth().onTap { selected = item.id }.id("item-\(item.id)")
        }
        Spacer()
    }.fillHeight()
}

component Detail() {
    VStack(alignment: .leading) {
        Text("Item \(selected)").font(.title)
        Spacer()
    }.padding(16).fillWidth().fillHeight()
}

VStack(alignment: .leading) {
    if size.width >= 700 {
        HStack(spacing: 0) {
            ListPane().frame(width: 280)
            Divider()
            Detail()
        }.fillHeight()
    } else if selected == 0 {
        ListPane().fillWidth()
    } else {
        Button("Back") { selected = 0 }.id("back")
        Detail()
    }
}.fillWidth().fillHeight().geometry($size)
```

At 700 points or more the list and the item are side by side; below, the page shows one or the other. For smaller changes, `ViewThatFits` chooses between forms of one part, and `Wrap` moves children to the next row.

## Overlays: dialogs, sheets, toasts and menus

Loom has no separate layer for overlays. An overlay is a branch of an `if` at the end of a root `ZStack`: it is drawn above the rest of the page because it comes last, and it comes and goes with a state.

- A scrim is a `Rect` that fills the page, under the overlay. Its `.onTap` closes the overlay, and because it is above the page, taps don't reach what is behind it.
- `.transition` plays when the branch comes and goes, inside `withAnimation` ([animation](animation.md)).
- A page's `on key` gets Escape first, so it can close the overlay.
- While the overlay is open, `.accessibilityRole(open ? "none" : "")` on the page behind it keeps a screen reader and Tab inside the overlay ([accessibility](accessibility.md)).

### A dialog

```loom
import ui

state name = "Casey"
state confirming = false

func close() {
    withAnimation(0.2) { confirming = false }
}

on key(key) {
    if key == "escape" && confirming {
        close()
    } else {
        ui.pass()
    }
}

ZStack {
    VStack(spacing: 12, alignment: .leading) {
        Text("Name: \(name)")
        Button("Reset") { withAnimation(0.2) { confirming = true } }.id("reset")
        Spacer()
    }.padding(16).fillWidth().accessibilityRole(confirming ? "none" : "")
    if confirming {
        ZStack {
            Rect().fill("#000000@0.4").fillWidth().fillHeight().onTap { close() }.accessibilityLabel("Close")
            VStack(spacing: 12) {
                Text("Reset all settings?").font(.headline)
                HStack(spacing: 12) {
                    Button("Cancel") { close() }.id("cancel")
                    Button("Reset") {
                        withAnimation(0.2) {
                            name = "Alex"
                            confirming = false
                        }
                    }.id("confirm")
                }
            }.padding(20).frame(width: 280).background(.surface).cornerRadius(14)
        }.fillWidth().fillHeight().transition(.fade).id("dialog")
    }
}
```

### A sheet

A sheet is the same, at the bottom of the `ZStack`, sliding in by its own height with `.slideBottom`:

```loom
state open = false

ZStack(alignment: .bottom) {
    VStack {
        Button("Share") { withAnimation(0.25) { open = true } }.id("share")
    }.fillWidth().fillHeight()
    if open {
        Rect().fill("#000000@0.4").fillWidth().fillHeight().onTap { withAnimation(0.25) { open = false } }.accessibilityLabel("Close").transition(.fade)
        VStack(spacing: 12, alignment: .leading) {
            Text("Share to").font(.headline)
            Text("Copy link").padding(v: 8).fillWidth().onTap { withAnimation(0.25) { open = false } }.id("copy")
            Text("More…").padding(v: 8).fillWidth().onTap { withAnimation(0.25) { open = false } }.id("more")
        }.padding(20).fillWidth().background(.surface).cornerRadius(16).transition(.slideBottom).id("sheet")
    }
}
```

### A toast

A toast needs no scrim. A timer takes it away ([state](state.md)):

```loom
state toast = ""
state job = nil

func show(text) {
    job.cancel()
    toast = text
    job = after(3) { withAnimation(0.2) { toast = "" } }
}

ZStack(alignment: .bottom) {
    VStack {
        Button("Copy link") { show("Link copied") }.id("copy")
    }.fillWidth().fillHeight()
    if toast != "" {
        Text(toast).padding(h: 14, v: 8).background(.surface).cornerRadius(16).margin(bottom: 24).transition(.fade).id("toast")
    }
}
```

### A menu by a view

A menu goes where another view is. That view's `geometry` says where, and `.offset` moves the menu there from the `ZStack`'s top-leading corner. The scrim is clear, so the page stays visible, and a tap anywhere else closes the menu.

```loom
state sound = "Note"
state open = false
state anchor = ["width": 0, "height": 0, "rootX": 0, "rootY": 0]

func pick(s) {
    withAnimation(0.2) {
        sound = s
        open = false
    }
}

ZStack(alignment: .topLeading) {
    VStack(spacing: 12, alignment: .leading) {
        Button("Sound: \(sound)") { withAnimation(0.2) { open.toggle() } }.geometry($anchor).id("sound")
        Spacer()
    }.padding(16).fillWidth()
    if open {
        Rect().fill(.clear).fillWidth().fillHeight().onTap { withAnimation(0.2) { open = false } }.accessibilityLabel("Close")
        VStack(spacing: 0, alignment: .leading) {
            for s in ["Note", "Chime", "Pulse"] key s {
                Text(s).padding(h: 12, v: 8).fillWidth().onTap { pick(s) }.id("option-\(s)")
            }
        }.frame(width: 160).background(.surface).cornerRadius(8).shadow(8)
            .offset(x: anchor.rootX, y: anchor.rootY + anchor.height + 4).transition(.fade).id("menu")
    }
}
```

### A menu at the pointer

`.onMenu` runs when the right button is released, or when a finger or a pen is held still, with the point in `rootX` and `rootY` ([input](input.md)). `clamp` keeps the menu inside the page, whose size the root's `geometry` gives:

```loom
state menu = ["open": false, "x": 0, "y": 0]
state page = ["width": 400, "height": 600]
state log: [string] = []

func close() {
    withAnimation(0.2) { menu.open = false }
}

ZStack(alignment: .topLeading) {
    VStack {
        Text("Right-click this message").padding(12).background(.surface).cornerRadius(8)
            .onMenu { withAnimation(0.2) { menu = ["open": true, "x": rootX, "y": rootY] } }.id("message")
    }.fillWidth().fillHeight()
    if menu.open {
        Rect().fill(.clear).fillWidth().fillHeight().onTap { close() }.accessibilityLabel("Close")
        VStack(spacing: 0, alignment: .leading) {
            Text("Copy").padding(h: 12, v: 8).fillWidth().onTap { log.append("copy"); close() }.id("copy")
            Text("Delete").padding(h: 12, v: 8).fillWidth().onTap { log.append("delete"); close() }.id("delete")
        }.frame(width: 180).background(.surface).cornerRadius(8).shadow(8)
            .offset(x: clamp(menu.x, 8, page.width - 188), y: clamp(menu.y, 8, page.height - 80)).transition(.fade).id("menu")
    }
}.geometry($page)
```

An overlay covers the page's own items. A text field, and a `Media` the app fills with one of its own controls, may be drawn above the whole page by the app, overlay included: with the presenter for XAML they are ([controls](controls.md)).

## Right to left

When the app's theme says right to left, the page is laid out as its own mirror: stacks run from the right, padding and margins swap sides, `leading` and `trailing` swap, and offsets, corners, borders, gradients, anchors and slide transitions follow. Horizontal scroll views, lists and pagers start at their right edge, and the scroll bar of a list that goes down is on the left. A gesture's `x` and `dx` count from the leading edge, and Left and Right follow the screen in sliders, segments and lists.

- `.layoutDirection(.leftToRight)` keeps a part of the page left to right, such as a phone number or a media timeline, and `.layoutDirection(.rightToLeft)` turns a part right to left.
- A text's letters go by the text itself, whatever the direction: it reads in the direction of its first letter, and in the part's when it has none, such as `12:30`. Where its lines stand goes by the part: `.leading` is the right from right to left, and `.textAlign(.natural)` goes by the text ([text](text.md)). In a text field, the app decides.
- `.flipsForRightToLeft()` mirrors an icon that points somewhere, such as a back arrow, a chevron or a send icon, when it is right to left. It doesn't go on a `Text`, a `TextField` or a `SearchField`: glyphs never mirror.
- `env.rtl` is true when the page is right to left, for what the mirror can't express, such as an arrow inside a string:

```loom
Text(env.rtl ? "←" : "→")
```

## Not yet

A page that uses one of these modifiers doesn't compile, and the error says that it isn't supported yet.

| Modifier | What it will do |
| --- | --- |
| `pixelCenter`, `ceilShares` | Which pixel a centred child or a flexible child's share lands on. |
| `alignsOverflow` | Aligns a child that is larger than its stack. |
| `zIndex` | Draws a child above or below its siblings. Until then, children are drawn in the order they are written: in a `ZStack`, put the view that goes on top last. |
| `pixelSnap` | Turns whole pixels off. |
