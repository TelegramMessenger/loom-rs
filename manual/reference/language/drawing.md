# Colors, shapes and pictures

## Colors

| Written | Is |
| --- | --- |
| `.accent` | A color of the app's, [by name](app.md#names). It can differ between a light and a dark theme. |
| `#f80`, `#ff8800` | Red, green and blue |
| `#ff880080` | The same with an opacity, here about a half |
| `.white`, `.black`, `.clear` | Always there. `.clear` draws nothing. |
| `.accent.opacity(0.5)` | The color, half as opaque |

| Function | Gives |
| --- | --- |
| `color(light: color, dark: color) -> color`<br>`color(h: number, s: number, l: number) -> color` | One color for a light theme and one for a dark. Or a color from a hue in degrees, and its saturation and lightness from 0 to 1. |
| `opacity(color, number) -> color` | The color with its opacity multiplied |

<!--
shows Note
shows Quiet
-->
```loom
let note = color(light: #fff4c2, dark: #4a4220)

Text("Note").padding(8).background(note)
Text("Quiet").padding(8).background(.accent.opacity(0.12))
```

**A color has no quotes.** Prefer the app's names, since they follow the user's theme.

## Paints

A `paint` is a color, a gradient or a material.

| Written | Is |
| --- | --- |
| `.linear([.accent, #fff])` | From top to bottom. `angle: 0` goes from left to right, and `from:` and `to:` take two places instead. |
| `.radial([#fff, .accent])` | From the `center:` outward |
| `.conic([.accent, #fff, .accent])` | Around the middle. `start:` turns where it begins, in degrees. |
| `.material(.menu, else: .card)` | One of the app's materials, such as blurred glass, and the color to draw without it |

Only `.background` and `.fill` [take a gradient or a material](../../instead.md#drawing). The others take a color.

The color after `else:` is there when the app has no such material, and while the system draws none, as when the user turns transparency off or to save energy.

A material that blurs is drawn again whenever something moves behind it. So give one to a bar or a menu, and a color to the rows of a long list.

`stops:` says where each color stands, from 0 to 1. Without it, they stand at equal distances.

```loom
HStack(spacing: 8) {
    Rectangle().fill(.linear([.accent, #1e88e5], angle: 0)).frame(width: 60, height: 40)
    Circle().fill(.radial([#fff, .accent], center: .top)).frame(width: 40, height: 40)
    Text("Menu").padding(8).background(.material(.menu, else: .card))
}
```

## Behind and around a view

```loom
Text("Card")
    .padding(12)
    .background(.card)
    .border(.outline)
    .cornerRadius(12)
    .shadow(#00000030, radius: 6, y: 2)
```

### `.background`

```text
.background(paint, hover?: paint, press?: paint)
```

What is painted behind the view, up to its corners. The padding is inside it. `hover:` and `press:` take a color, and more [doesn't work](../../instead.md#drawing). A shape has either this or `.fill`.

### `.border`

```text
.border(paint, length = 1, top?: length, bottom?: length, leading?: length, trailing?: length, background: BorderBackground = .full, hover?: paint, press?: paint)
```

A line inside the frame, 1 point wide if you don't say. It takes no room, so give the view padding. `.border(.outline, bottom: 1)` draws one side only. With `background: .inner` the background ends where the border begins. It takes a color, and more [doesn't work](../../instead.md#drawing). A shape has either this or `.stroke`.

### `.cornerRadius`

```text
.cornerRadius(length | Corners = 0, top?: length, bottom?: length, topLeading?: length, topTrailing?: length, bottomLeading?: length, bottomTrailing?: length)
```

Rounds the corners, or some of them: `.cornerRadius(12, bottom: 0)` leaves the two at the bottom square. A very large number makes a capsule. A record goes in too: `.cornerRadius(corners)`, with `Corners(topLeading: 12)`.

### `.shadow`

```text
.shadow(color, radius: number, x: number = 0, y: number = 0)
```

A shadow behind the view. `radius:` is how soft it is, and `x:` and `y:` move it.

### `.opacity`

```text
.opacity(number, hover?: number, press?: number)
```

Makes the view and all that is in it see-through, as one picture: from 0, which can't be seen, to 1. It still takes taps and room, unlike with [`.hidden`](layout.md#hidden). `press:` is multiplied with it while the view is pressed. `hover:` [doesn't work](../../instead.md#the-pointer-and-the-keyboard).

### `.clip`

```text
.clip()
```

Cuts what is inside at the frame and its corners. Round corners alone round only the background and the border, so a round picture needs both:

```loom
Image(.cat)
    .fit(.cover)
    .frame(width: 48, height: 48)
    .cornerRadius(24)
    .clip()
```

## Shapes

### `Rectangle`

```text
Rectangle()
```

A rectangle, as large as its frame. `.cornerRadius` rounds it.

### `Circle`

```text
Circle()
```

A circle. In a frame that isn't square it is a capsule.

### `Path`

```text
Path(string, box?: Size, holes: bool = false)
```

A shape from the path data of an SVG picture. It is fitted into its frame and keeps its shape.

- `box:` is the size of the drawing that the data comes from. The path then keeps its place in it, as an icon should. Without it, the path itself fills the frame.
- `holes: true` leaves out what is inside another part.

```loom
HStack(spacing: 12) {
    Path("M4 9 L8 13 L14 5", box: Size(width: 18, height: 18))
        .stroke(.accent, width: 2, cap: .round, join: .round)
        .frame(width: 18, height: 18)
    Path("M0 0 H40 V40 H0 Z M10 10 V30 H30 V10 Z", holes: true)
        .fill(.accent)
        .frame(width: 40, height: 40)
}
```

The compiler checks data that is written out:

```loom error
Path("M4 9 K8").fill(.accent)
```

```text
This isn't a path: `K` can't stand at character 6
```

### `.fill`

```text
.fill(paint)
```

What a shape is filled with. Other views have a `.background`.

### `.stroke`

```text
.stroke(paint, width: number = 1, from: number = 0, to: number = 1, cap: LineCap = .flat, join: LineJoin = .miter, dash?: [number])
```

The line around a shape, or along a path. It takes a color, and [no gradient](../../instead.md#drawing).

- `dash: [4, 2]` draws 4 points and leaves out 2, and `dash: [4]` leaves out 4 as well. More numbers [don't work](../../instead.md#drawing).
- `cap:` is how the line ends, and `join:` how its corners look.
- `from:` and `to:` draw only a part, from 0 to 1 of the length. A path that is drawn bit by bit animates `to:`. On a `Circle` or a `Rectangle` they [don't work](../../instead.md#drawing).

## Pictures

### `Image`

```text
Image(image | string, hover?: image | string, press?: image | string)
```

One of the app's pictures, by name. It is as large as the app says, unless it has a frame. `hover:` and `press:` are the pictures to show instead [while the pointer is there](#under-the-pointer). `.foreground` colors an icon.

### `.fit`

```text
.fit(Fit)
```

How the picture fills its frame:

| Choice | Shows |
| --- | --- |
| `.contain` | All of it, as large as it fits. This is so without `.fit`. |
| `.cover` | As much as fills the frame. The rest is cut off. |
| `.stretch` | All of it, pulled to the frame's shape |
| `.center` | Its own size, in the middle |

```loom
Image(.cat).fit(.cover).frame(width: 60, height: 60)
Image(.star).frame(width: 16, height: 16).foreground(.accent)
```

### `Surface`

```text
Surface(string)
```

A place where the app draws by itself, such as a video or a camera. Its text says which one. Give it a frame.

### `Port`

```text
Port(string)
```

A place for one of the app's own controls, such as a map. Its text says which one.

```loom
Surface("camera").frame(height: 200)
Port("map").frame(height: 200)
```

## Under the pointer

A view can look different while the pointer is over it, and while it is pressed. Each modifier says so itself, with `hover:` and `press:`:

<!--
tap Keep
draws starFilled
-->
```loom
state count = 0

HStack(spacing: 6) {
    Image(.star, hover: .starFilled).frame(width: 16, height: 16)
    Text("Keep").foreground(.secondary, hover: .text)
}
.padding(8)
.background(.clear, hover: .cardOver, press: .cardPressed)
.cornerRadius(8)
.scale(1, press: 0.97)
.onTap { count += 1 }
```

- Without `press:`, a pressed view looks as under the pointer.
- Texts and pictures inside follow the view that takes the tap.
- A view with `.onTap` whose background, border and scale say nothing of this fades while it is pressed. `.opacity(1, press: 1)` stops that.
- A view that is [turned off](input.md#disabled) never changes.

### `.cursor`

```text
.cursor(Cursor)
```

The pointer's shape over the view: `.arrow`, `.hand`, `.text`, `.resizeH` for a border between left and right, `.resizeV` for one between above and below.

### `.tooltip`

```text
.tooltip(string)
```

A text that shows when the pointer rests on the view.

```loom
Image(.close)
    .frame(width: 16, height: 16)
    .tooltip("Close")
    .cursor(.hand)
```
