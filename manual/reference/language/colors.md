<!-- verified=68e82b7 sources=page/src/color.rs page/src/look.rs page/src/drawing.rs page/src/path.rs page/src/pointer.rs page/src/builtins.rs page/src/document.rs compiler/src/codegen/modifiers.rs compiler/src/codegen/lint.rs compiler/src/parser.rs docs/FEATURES.md include/loom.h -->
# Colors, shapes and images

How a page colors and draws: how a color is written, the names the app gives, gradients, borders, corners and shadows, the shapes `Rect`, `Circle` and `Path`, images, transforms, and how a view looks under the pointer and while it is pressed. Read it to style a view.

## How a color is written

A color is a string. These are the forms:

| Form | Example | What it is |
| --- | --- | --- |
| `#rgb` | `"#f80"` | Red, green and blue, one hex digit each. |
| `#rrggbb` | `"#ff8800"` | Two digits each. |
| `#rrggbbaa` | `"#ff880080"` | With the opacity last, `00` to `ff`. |
| `.name` | `.accent` | One of the app's colors, by name. `.accent` is the string `"accent"`. |
| `name.darker`, `name.lighter` | `"accent.darker"` | The app's color at 85% or 115% of its brightness. |
| `color@opacity` | `"accent@0.5"`, `"#000@0.1"` | A color with its opacity multiplied by a number from 0 to 1. |
| `light\|dark` | `"#1c1c1e\|#f2f2f7"` | One color in a light theme and the other in a dark one. |
| `"clear"` | `.clear` | No color: nothing is drawn, and a color under it shows through. |

A color is at most 64 characters. A `#` with other than 3, 6 or 8 hex digits is a warning: `malformed colour "#12345": write a theme token such as .accent, or #rgb, #rrggbb or #rrggbbaa`. Any other string is taken as a name, and a name the app doesn't give is no color: nothing is drawn for it, and text takes the `text` color.

Every modifier that takes a color also takes `opacity:` (or `alpha:`), and `light:` with `dark:` in place of the color:

```loom
VStack(spacing: 8) {
    Rect().fill(.accent, opacity: 0.12).frame(width: 120, height: 24)
    Rect().fill(light: "#ffffff", dark: "#1c1c1e").border(.separator, 1).frame(width: 120, height: 24)
    Rect().fill("accent.darker").frame(width: 120, height: 24)
}
```

The functions `color` and `hsl` make colors in an expression: `color(.accent, 0.5)` is `"accent@0.5"`, `color(light: "#000", dark: "#fff")` is `"#000000ff|#ffffffff"`, and `hsl(210, 80, 50)` is a color from a hue in degrees and a saturation and lightness from 0 to 100. See [functions](functions.md#colors).

## The names the app gives

The app gives its colors by name in its theme, as `0xAARRGGBB` values, and gives the whole theme again when the user changes it; every view that uses a name changes. It also says whether the theme is dark, which picks the side of a `light|dark` color. How the app gives them is in [the theme, fonts and strings](../../how-to/theme-fonts-and-strings.md).

**A name can carry a material**, such as an acrylic or a blur of what is behind it. The app says so in its theme, and draws it. A background, a shape's fill, `hoverColor` and `pressColor` of that name draw the material, and the color is what is drawn where the material can't be. `.darker`, `.lighter` and `@opacity` draw the color, and so do text, borders, dividers and shadows. A page writes nothing more for it, and the same page draws the plain color with a theme that has no material. A color that animates into or out of a material jumps: into it, the material is there at once, and out of it the animation starts from the color.

The engine itself uses these names:

| Name | Where |
| --- | --- |
| `text` | Text with no color of its own. The app must give it: a theme without `text` is refused. |
| `separator` | A border with no color, and a `Divider` with no color. |
| `surface` | The background of a `TextField` or `SearchField` that sets none. |
| `link` | A link in a text; `accent` when there is no `link`. |
| `accent`, `accentText` | The background and the title of `Button("Title")`. |

Every other name is the page's choice and the app's to give. A page and its app agree on them, for example `secondary` or `destructive`.

## Surfaces

These draw behind and around a view's content, inside its frame.

| Modifier | Other names | What it does |
| --- | --- | --- |
| `background(c)` | `fill(c)` | The color behind the view. `.fill()` with no color is a layout modifier ([layout](layout.md)). |
| `foreground(c)` | `color(c)` | The color of text, of an image that takes a color, and of a shape with no background. On a stack, it reaches the text and images inside. |
| `tint(c)` | | The color of a control ([controls](controls.md)). |
| `gradient(…)` | | A gradient over the background; see [Gradients](#gradients). |
| `border(c, width)` | | A line of that color and width inside the frame. `border()` alone is 1 point of `separator`; with no color it is `separator`. |
| `border(c, width, dash: [dash, gap])` | | A dashed line. The gap is the dash when it is left out. The dashes start after the top left corner and run clockwise, from right to left too. |
| `border(c, top:, bottom:, leading:, trailing:)` | | A line on some sides only, each with its own width; `left:` and `right:` are `leading:` and `trailing:`. |
| `border(c, width, background: .inner)` | | The background, and its gradient, stop at the border and don't go under it. `.outer`, the default, goes under. |
| `borderColor(c)`, `borderWidth(n)` | | The border's color and width alone. |
| `cornerRadius(r)` | `radius`, `corner` | Rounds every corner. A radius is held to half the shorter side. |
| `cornerRadius(topLeading:, topTrailing:, bottomLeading:, bottomTrailing:)` | | Rounds some corners; the rest take the radius from `cornerRadius(r)`, or `all:`. |
| `cornerRadius(r, curve: "continuous")` | | Corners with a smooth curve into the sides. |
| `clip()` | | Cuts what is inside to the frame and its corners. |
| `opacity(x)` | | The view and everything in it, as one picture, from 0 to 1. |
| `shadow()`, `shadow(r)` | | A black shadow with a blur of `r` points (6 for `shadow()`), at 18% opacity, `r` / 3 points down. |
| `shadow(color:, radius:, x:, y:, opacity:)` | | A shadow with its own color, blur, offset and opacity. The ones left out are as above. |
| `backdrop(material: name)` | | The material of the app's color `name`, with the color as the background when the view has none of its own. The other arguments of Swift's `backdrop` aren't supported yet. |

Border widths, in points, are rounded to whole pixels. When the app gives a gradient for a color's name, a border of that name draws the gradient; anything else draws the color.

```loom
HStack(spacing: 12) {
    Text("Card").padding(12).background(.surface).cornerRadius(12).shadow(4)
    Text("Note").padding(12).border(.accent, 1, dash: [4, 2]).cornerRadius(6)
    Text("Row").padding(12).border(.separator, top: 1, bottom: 1)
    Text("Tab").padding(12).background(.accent, opacity: 0.12)
        .cornerRadius(10).cornerRadius(bottomLeading: 0, bottomTrailing: 0)
}
```

## Gradients

`gradient` takes its options by name:

| Option | What it is |
| --- | --- |
| `colors:` | The colors, at least one. A name the app doesn't give is clear. |
| `stops:` or `locations:` | Where each color is, from 0 to 1. Even steps by default. |
| `type:` | `"linear"` (the default), `"radial"` or `"conic"`. |
| `angle:` | For a linear gradient, the direction in degrees: 0 runs left to right, 90 (the default) top to bottom. |
| `start:`, `end:` | For a linear gradient, the two points it runs between, as `[x, y]` fractions of the frame, in place of `angle:`. |
| `center:` | For a radial or conic gradient, the middle as `[x, y]`; `[0.5, 0.5]` by default. A radial gradient reaches half the frame out from it. |
| `startAngle:` | For a conic gradient, where it starts, in degrees from the right, clockwise. |

```loom
HStack(spacing: 10) {
    Rect().frame(width: 60, height: 40).gradient(colors: ["#e53935", "#1e88e5"], angle: 0).cornerRadius(8)
    Rect().frame(width: 60, height: 40).gradient(colors: ["#fdd835", "#43a047"], start: [0, 0], end: [1, 1])
    Rect().frame(width: 40, height: 40).gradient(type: "radial", colors: ["#ffffff", "#e53935"])
    Circle().frame(width: 40, height: 40).gradient(type: "conic", colors: [.accent, "#fdd835", .accent], startAngle: -90)
}
```

## Shapes

| View | Other names | What it draws |
| --- | --- | --- |
| `Rect()` | `Rectangle()` | A rectangle as big as its frame, with the surfaces above. |
| `Circle()` | | A circle as big as its frame. In a frame that isn't square, a capsule: its corners are half the shorter side. |
| `Path("data")` | | A path from SVG path data. |

`Rect` and `Circle` fill with their `background`, or their `foreground` when there is no background.

A `Path` takes the commands of SVG path data: `M`, `L`, `H`, `V`, `C`, `S`, `Q`, `T`, `A` and `Z`, in capitals for absolute points and small letters for relative ones, with spaces or commas between numbers. It has at most 100,000 steps. The path is scaled to fit its frame, keeping its shape, and centred in it: the box around all of its points, the control points of curves too, fills the frame across its width or its height. Path data that can't be read draws nothing, and empty path data draws the view as a rectangle.

| Modifier | What it does |
| --- | --- |
| `fill(c)` | The inside of the path; the `foreground` when it is left out. |
| `border(c, width)` | The line along the path. With no width there is no line; with no color it is `separator`. |
| `stroke(to)`, `stroke(start:, end:)` | The part of the line that is drawn, from 0 to 1 of its length, so a line can be drawn as it animates. |
| `dash([dash, gap])` | A dashed line; the gap is the dash when it is left out. `dash(["pattern": [dash, gap], "phase": p])` starts the dashes `p` points in. |
| `lineCap(c)` | The ends of the line: `.round`, `.square` or `.butt` (the default). |
| `lineJoin(j)` | The corners of the line: `.round`, `.bevel` or `.miter` (the default). |
| `fillRule(.evenOdd)` | Shapes inside shapes are holes. The default fills them. |

`Rect().pathData("…")` is the same as `Path("…")`.

```loom
HStack(spacing: 12) {
    Path("M0 0 L10 0 L5 8 Z").fill(.accent).frame(width: 20, height: 16)
    Path("M2 12 L9 19 L22 4").border(.accent, 3).lineCap(.round).lineJoin(.round).frame(width: 24, height: 24)
    Path("M0 0 H40 V40 H0 Z M10 10 V30 H30 V10 Z").fill(.accent).fillRule(.evenOdd).frame(width: 40, height: 40)
}
```

## Images

`Image("name")` shows one of the app's images by name. The app has the image, measures it and draws it; a page doesn't load files.

| Modifier | What it does |
| --- | --- |
| `contentMode(m)` | How the image fills its frame: `.fit` (the default) shows all of it, as large as it fits; `.fill` (also `.aspectFill`) covers the frame and is cut; `.stretch` (also `.resize`) fills the frame and changes shape; `.center` keeps its size, in the middle. Any other word is `.fit`; names that start with `slice`, `nine` or `viewport` are `.stretch`. |
| `foreground(c)` | The color of an image that takes one, such as an icon. |
| `hoverImage("name")`, `pressImage("name")` | Another image while the view that takes the click is under the pointer or pressed; see [Hover and press](#hover-and-press). |

```loom
HStack(spacing: 8) {
    Image("photo").frame(width: 60, height: 60).contentMode(.fill).cornerRadius(30).clip()
    Image("icon").frame(width: 24, height: 24).foreground(.accent)
}
```

**An icon of the app's font.** The app can answer a name with a glyph of its icon font rather than with pixels. The image is then drawn as text: as large as its frame, in the color of `foreground`, or the theme's `text` without one. Without a frame it is the size the app gives. A glyph has no pixels of its own, so `.center` draws it as `.fit`, and the user's text size doesn't change it.

## Transforms

Transforms change how a view is drawn, and where it takes clicks, but not its place in the layout.

| Modifier | What it does |
| --- | --- |
| `offset(x:, y:)` | Moves it, in points. |
| `scale(s)`, `scale(x:, y:)`, `scaleX(s)`, `scaleY(s)` | Makes it bigger or smaller. `scale` multiplies `scaleX` and `scaleY`. |
| `rotation(degrees)` | Turns it, clockwise. |
| `anchor(a)` | The point it turns and scales about: `.center` (the default), `.top`, `.bottom`, `.leading` (also `.left`), `.trailing` (also `.right`), `.topLeading`, `.topTrailing`, `.bottomLeading`, `.bottomTrailing` (also `.topLeft` and so on), or `anchor(x:, y:)` as fractions of the frame. |
| `transform([a, b, c, d, tx, ty])` | A 2D matrix. 16 numbers are a 3D one, row by row; `transform(matrix: […])` is the same. |

A point goes through them in this order, measured from the anchor: the `transform` matrix, the rotation, the scale, then the offset.

```loom
HStack(spacing: 24) {
    Rect().fill(.accent).frame(width: 30, height: 30).rotation(45)
    Rect().fill(.accent).frame(width: 30, height: 30).anchor(.bottomLeading).scale(0.5)
    Text("Skewed").transform([1, 0, -0.3, 1, 0, 0])
}.padding(20)
```

## Hover and press

A view is under the pointer, or hovered, when the pointer is over it and it has `hoverColor` or `hoverBorder`, or it takes clicks: a `Button`, a control, a field, or a view with `onTap` or `onLongPress`. The innermost such view is hovered; the app can choose to have the hoverable views around it hovered too. The view that takes the click is pressed while the mouse button or a finger that went down on it is down and still on it.

| Modifier | What it does |
| --- | --- |
| `hoverColor(c)` | The background while the view is hovered or pressed. |
| `pressColor(c)` | The background while it is pressed. |
| `hoverBorder(c)`, `pressBorder(c)` | The border's color while it is hovered or pressed. It needs a border width, from `border`. |
| `pressScale(s)` | The scale while it is pressed, about its anchor, such as 0.97. |
| `pressOpacity(x)` | The opacity while it is pressed. |
| `hoverTint(c)`, `pressTint(c)` | The color of a text or an image while the view that takes the click, itself or one around it, is hovered or pressed. `hoverTint` also holds while it is pressed, when there is no `pressTint`. |
| `hoverImage("name")`, `pressImage("name")` | The image of an `Image` while that view is hovered or pressed. |
| `cursor(name)` | The mouse pointer over the view: `.pointingHand` (also `.pointer`), `.iBeam` (also `.text`), `.resizeLeftRight` or `.resizeUpDown`. Any other name is the arrow. |

A pressed view with none of `pressColor`, `hoverColor`, `pressBorder`, `hoverBorder` and `pressScale` fades to `pressOpacity`, 0.6 unless it says otherwise. Write `pressOpacity(1)` to keep it as it is. A `disabled` view is never hovered.

`Button("Title")` comes with a look of its own: 13 points at weight `medium` in `accentText`, on `accent`, padding of 12 across and 6 down, corners of 8, `pressScale(0.97)` and the pointing hand. Its own modifiers go after these and win.

```loom
state count = 0

VStack(spacing: 8) {
    Text("Row \(count)").padding(10)
        .hoverColor(.accent, opacity: 0.08)
        .pressColor(.accent, opacity: 0.16)
        .cornerRadius(8)
        .onTap { count += 1 }
    Text("Card").padding(10).border(.separator, 1).hoverBorder(.accent).cornerRadius(8)
    HStack(spacing: 4) {
        Image("star").frame(width: 16, height: 16).foreground(.secondary).pressTint(.accent)
        Text("Favourite").foreground(.secondary).pressTint(.accent)
    }.cursor(.pointingHand).onTap { count += 1 }
}
```

## Not available yet

| Name | Status |
| --- | --- |
| `blur`, `mask`, `blend`, `rotation3D`, `backface`, `cube`, `particles`, `replicate`, `hardEdges` | Not yet. |
| `backdrop` with `blur:`, `saturation:`, `brightness:`, `tint:`, `appearance:`, `followsWindow:`, `fade:` or `edgeSize:` | Not yet. Only `material:` is. |
| `crossfade`, `svg`, `Svg`, `rasterize` | Not yet. |
| `darker`, `lighter`, `mix`, `oklch`, `oklchToRGB` as functions | Not yet. `"name.darker"` and `"name.lighter"` work on the app's colors. |
| `holdsFirst`, `grayscale`, `renderingMode`, `symbol` | Not yet. |
| `mixColors`, `luma` as functions | Not yet. |
| `glass`, `glassGroup`, `shader`, `animated`, `alphaMorphology`, `sampling`, `preventsCapture` | Not yet. |
