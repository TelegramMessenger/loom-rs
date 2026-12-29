# Layout

Views stand in stacks, one inside the other. Each view takes the room that its content needs, and modifiers change that.

**The root of a page:**

- A single view fills the page. Its own `.frame()`, `.aspect()`, `.margin()`, `.grow()` and `.alignSelf()` do nothing there. Only where the app leaves the page's width or height open, as in a popup, the view's own size counts in that direction.
- Several views stand one below the other, from the top at the leading side. So do the rows of a `for` at the root, also if there is only one.
- The same goes for each branch of an `if` or a `switch` at the root, and for a component there. A `Group` counts as the views in it. What is written counts: a view beside an `if` is one of several, also while the `if` shows nothing. Only an `if` whose condition is a constant `false`, as in `if false`, counts as not written.
- Each view of a branch comes and leaves with its own [`.transition`](motion.md).

<!--
frame Loading: 0 0 400 600
tap Loading
frame Tea: 0 0 24 20
frame Milk: 0 20 32 20
-->
```loom
state isLoading = true

if isLoading {
    Text("Loading").onTap { isLoading = false }
} else {
    Text("Tea")
    Text("Milk")
}
```

## Stacks

<!--
frame Tea: 12 _ 24 20
frame Hot: 60 _ 24 20
-->
```loom
VStack(spacing: 4) {
    Text("Tea").bold()
    HStack(spacing: 8) {
        Text("3 min")
        Text("Hot")
    }
}
.padding(12)
.background(.card)
```

### `VStack`

```text
VStack(spacing: length = 0, alignment: HorizontalAlignment = .leading) { … }
```

Puts its children one below the other. `spacing:` is the distance between them. `alignment:` says where they stand across it: `.leading`, `.center`, `.trailing`, or `.stretch`, which makes each as wide as the stack.

### `HStack`

```text
HStack(spacing: length = 0, alignment: VerticalAlignment = .center) { … }
```

Puts them side by side, from the leading to the trailing edge. `alignment:` is `.top`, `.center`, `.bottom` or `.stretch`, or lines texts up: `.firstBaseline` by their first line, `.lastBaseline` by their last.

```loom
HStack(spacing: 4, alignment: .firstBaseline) {
    Text("12").font(28)
    Text("messages")
}
```

### `ZStack`

```text
ZStack(alignment: Alignment = .center) { … }
```

Puts them on top of each other. The first is at the bottom. It is as large as its largest child, and `alignment:` is one of nine places, from `.topLeading` to `.bottomTrailing`.

```loom
ZStack(alignment: .bottomTrailing) {
    Image(.cat).frame(width: 120, height: 120)
    Text("0:12").padding(4).foreground(.white).background(#00000080)
}
```

**Leading is where reading starts**: the left in English, the right in Arabic. A page is written once, and turns around by itself.

## Room in a stack

What is left in a stack goes to the children that ask for it:

<!--
frame Name: 0 _ 360 _
frame 12:30: 360 _ 40 _
-->
```loom
HStack {
    Text("Name").grow()
    Text("12:30")
}
```

### `.grow`

```text
.grow(number = 1)
```

Gives a child a share of what is left. One with `.grow(2)` gets twice as much as one with `.grow()`.

### `Spacer`

```text
Spacer(min: length = 0)
```

Free space that grows. `min:` is the least that it takes.

<!--
frame Back: 12 _ _ _
frame Next: 356 _ _ _
-->
```loom
HStack {
    Button("Back")
    Spacer()
    Button("Next")
}
```

### `.justify`

```text
.justify(Justify)
```

Says where the children go along the stack when none of them grows. Without it, they begin at the start: a `VStack` at the top, and an `HStack` at the leading side. The others are `.center`, `.end`, and `.spaceBetween`, with the first at the start, the last at the end and the same room between them.

<!--
frame Rose: 184 _ 32 _
-->
```loom
VStack(alignment: .stretch) {
    Text("Flowers")
    HStack { Text("Tulip") }
    HStack { Text("Rose") }.justify(.center)
}
```

### `.priority`

```text
.priority(number)
```

Says who keeps their width in an `HStack` that is too narrow, and which of several lists in a `VStack` gets its height first. The highest number comes first, and `0` is what every child has. Here the name is cut, and the time stays whole:

```loom
VStack {
    HStack(spacing: 8) {
        Text("A name that is far too long for this row").lineLimit(1)
        Text("Yesterday").priority(1)
    }.frame(width: 200)
}
```

### `.alignSelf`

```text
.alignSelf(HorizontalAlignment | VerticalAlignment | Alignment)
```

Places one child on its own across the stack, whatever the stack says: `Text("12:30").alignSelf(.trailing)` in a `VStack`.

In a `ZStack` it can also be a corner. Here the number stands in the corner of the square:

<!--
frame 3: 40 28 8 20
-->
```loom
VStack {
    ZStack {
        Rectangle().fill(.accent).frame(width: 48, height: 48)
        Text("3").alignSelf(.bottomTrailing)
    }
}
```

In another stack a corner is an error, and so is a side along the stack:

| In | It takes |
| --- | --- |
| a `VStack` | `.leading`, `.center`, `.trailing`, `.stretch` |
| an `HStack`, a `Button`, a `Toggle`, a `CheckBox` or a `RadioButton` | `.top`, `.center`, `.bottom`, `.stretch` |

`.firstBaseline` and `.lastBaseline` line up all texts of [an `HStack`](#hstack). For one child they don't [work](../../instead.md#placing). To keep a child at the bottom of a `VStack` that has a height, put a [`Spacer()`](#spacer) before it.

### `Divider`

```text
Divider()
```

A thin line across the stack: from side to side in a `VStack`, upright in an `HStack`. `.foreground` gives it a color.

## Size

### `.frame`

```text
.frame(width?: length | percentage, height?: length | percentage, minWidth?: length | percentage, maxWidth?: length | percentage, minHeight?: length | percentage, maxHeight?: length | percentage)
```

Sets the size, or its limits. A side that you leave out follows the content.

<!--
frame Wraps when it gets wider than this: 0 96 160 _
-->
```loom
VStack(spacing: 8) {
    Rectangle().fill(.accent).frame(width: 120, height: 40)
    Rectangle().fill(.accent).frame(width: 50%, height: 40)
    Text("Wraps when it gets wider than this").frame(maxWidth: 160)
}
```

- `50%` is half of what the parent offers. It also goes into the limits.
- The `min` limits win over the `max` limits.
- **The frame includes the padding.** `.frame(width: 100).padding(10)` is 100 wide, and 80 are left for the content.

### `.fillWidth`

```text
.fillWidth()
```

Takes all the width that is offered, as a row does whose background should reach both sides.

### `.fillHeight`

```text
.fillHeight()
```

Takes all the height that is offered.

### `.aspect`

```text
.aspect(number)
```

Keeps width divided by height at a number. With one side known, it gives the other: `.frame(width: 160).aspect(16 / 9)` is 90 high.

**The outermost view of a page is as large as the page**, whatever its frame says. The app decides how large that is. For a card in the middle, put it into a `ZStack`:

<!--
frame Welcome: 50 290 _ _
-->
```loom
ZStack {
    VStack { Text("Welcome") }.frame(width: 300)
}
```

**A view without a size of its own**, such as a `Rectangle`, takes all that it is offered. Give it a frame, or an `.aspect`.

## Room around

### `.padding`

```text
.padding(length = 0, h?: length, v?: length, top?: length, bottom?: length, leading?: length, trailing?: length)
```

Room inside the frame. The background reaches under it, and a tap on it is a tap on the view.

### `.margin`

```text
.margin(length = 0, h?: length, v?: length, top?: length, bottom?: length, leading?: length, trailing?: length)
```

Room outside the frame, which the view doesn't draw on.

Both take the same: `8` is for all four sides, `h:` for leading and trailing, `v:` for top and bottom, and then each side by its name.

<!--
frame Saved: 0 8 _ _
-->
```loom
VStack {
    Text("Saved")
        .padding(h: 12, v: 6)
        .background(.card)
        .margin(top: 8)
}
```

A side is set once. `.padding(8, top: 4)` is right, and `.padding(8).padding(top: 4)` is a mistake:

```loom error
Text("Saved").padding(8).padding(top: 4)
```

```text
The top of `padding` is set twice on this view. Write one: `.padding(8, top: 4)`
```

**The order of modifiers doesn't matter**, for these and for all others.

## Several views

### `Group`

```text
Group { … }
```

Holds several views as if they stood there without it. It gives them a font, a color, `.disabled()` or `.hidden()` at once. It isn't a view of its own, so it takes no padding and no background.

<!--
hides London
-->
```loom
state showsMore = false

Text("Ann")
Group {
    Text("+44 20 7946 0000")
    Text("London")
}
.foreground(.secondary)
.hidden(!showsMore)
```

### `Grid`

```text
Grid(columns: int | [Column], spacing: length = 0, rowSpacing: length = 0) { … }
```

Puts views into rows of cells. `columns:` is their number, and each column is as wide as the others. Columns of different widths [don't work](../../instead.md#placing). `spacing:` is between the columns, and `rowSpacing:` between the rows. A row is as high as its highest cell.

<!--
frame 1: 0 _ 129 20
frame 2: 135 _ 129 20
-->
```loom
Grid(columns: 3, spacing: 6, rowSpacing: 6) {
    for n in range(1, 7) { Text("\(n)").background(.card) }
}
```

It builds all of its cells. For many, use a [`List` with columns](lists.md#list).

### `Wrap`

```text
Wrap(spacing: length = 0, rowSpacing: length = 0, alignment: HorizontalAlignment = .leading) { … }
```

Puts views side by side, and starts a new row when one is full, as for tags. Each keeps its own size. Give `rowSpacing:` the same number as `spacing:`, and leave out `alignment:`, since the others [don't work](../../instead.md#placing).

```loom
Wrap(spacing: 8, rowSpacing: 8) {
    for tag in ["Travel", "Food", "Music", "Books"] {
        Text(tag).padding(h: 10, v: 4).background(.card).cornerRadius(12)
    }
}
```

### `ViewThatFits`

```text
ViewThatFits { … }
```

Shows the first of its views that fits in the width without wrapping, and the last one if none does.

```loom
ViewThatFits {
    HStack(spacing: 8) {
        Button("Save the changes")
        Button("Throw them away")
    }
    HStack(spacing: 8) {
        Button("Save")
        Button("Discard")
    }
}
```

## Hidden and moved

### `.hidden`

```text
.hidden(bool = true)
```

`.hidden(condition)` takes a view out: it needs no room, isn't drawn and takes no tap. What it holds stays as it is. An `if` ends it instead, and starts it anew.

### `.align`

```text
.align(Alignment)
```

Says where the content goes in a frame that is larger. A `ZStack` takes all nine places. In a `VStack` it moves the content only sideways, and in an `HStack` only up and down: along the stack, [`.justify`](#justify) says it, and `.top` on a `VStack`, `.leading` on an `HStack` or a corner on either is an error. A text goes to one side or into the middle, and stays at the top: in a frame with a height, only the top places [work](../../instead.md#placing).

<!--
frame 9:41: 88 20 32 20
-->
```loom
VStack {
    ZStack { Text("9:41") }
        .align(.bottomTrailing)
        .frame(width: 120, height: 40)
        .background(.card)
}
```

### `.offset`

```text
.offset(x: length = 0, y: length = 0)
```

Draws the view somewhere else, in points. Nothing around it moves, since its place in the layout stays. Outside of the view that holds it, it takes no taps.

### `.scale`

```text
.scale(number, hover?: number, press?: number)
.scale(x: number = 1, y: number = 1, hover?: number, press?: number)
```

Draws it larger or smaller. `press:` is multiplied with it while the view is pressed. `hover:` [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

### `.rotation`

```text
.rotation(number)
```

Turns it, in degrees and clockwise.

### `.anchor`

```text
.anchor(Alignment)
```

The place that scale and rotation turn around. Without it, that is the center.

### `.transform`

```text
.transform([number])
```

Moves it by a matrix of 6 numbers, or of 16 for one in space.

```loom
Image(.star)
    .frame(width: 24, height: 24)
    .rotation(45)
    .scale(1.5)
    .offset(x: 4)
```

## Direction

### `.direction`

```text
.direction(Direction)
```

Sets the reading direction for what is inside: `.leftToRight` or `.rightToLeft`. A page follows the user's language without it. `env.rightToLeft` says which way it goes.

### `.mirrored`

```text
.mirrored()
```

Turns a picture around with the direction, as an arrow that points forward needs it.

```loom
HStack(spacing: 4) {
    Text("Next")
    Image(.search).frame(width: 12, height: 12).mirrored()
}
Text(env.rightToLeft ? "From the right" : "From the left")
```

## Measured and named

### `.geometry`

```text
.geometry($Frame)
```

Writes the place and the size of a view into a state, each time that they change. The place counts from the corner of the page. It takes a whole state, and [no part of one](../../instead.md#in-the-language).

<!--
shows Wide
-->
```loom
state frame = Frame()

VStack {
    Text(frame.width > 300 ? "Wide" : "Narrow")
}
.fillWidth()
.geometry($frame)
```

The page is laid out again with the new value at once, at most twice. Prefer `ViewThatFits`, `Wrap` and percentages where they do it.

### `.id`

```text
.id(string)
```

A name for the view. `scroll.to("top")` and `ui.focus("search")` find it by that name.
