# Types that come with it

[Types and expressions](values.md) says how types work. These are there without a declaration.

**A choice needs only its dot**, since the place says which type it is: `alignment: .center`.

## Places

| Type | Has | For |
| --- | --- | --- |
| `HorizontalAlignment` | `.leading`, `.center`, `.trailing`, `.stretch` | Across a `VStack` |
| `VerticalAlignment` | `.top`, `.center`, `.bottom`, `.firstBaseline`, `.lastBaseline`, `.stretch` | Across an `HStack` |
| `Alignment` | `.topLeading`, `.top`, `.topTrailing`, `.leading`, `.center`, `.trailing`, `.bottomLeading`, `.bottom`, `.bottomTrailing` | One of nine places in a frame |
| `Justify` | `.start`, `.center`, `.end`, `.spaceBetween` | Along a stack |
| `Edge` | `.top`, `.bottom`, `.leading`, `.trailing` | A side |
| `Direction` | `.leftToRight`, `.rightToLeft` | The way of reading |
| `Axis` | `.vertical`, `.horizontal` | Up and down, or sideways |
| `Column` | `.auto`, `.fill`, `.width(length)` | How wide a column of a `Grid` is |
| `Columns` | `.fit(number)` | As many columns of a `List` as fit |

## Sizes

| Type | Has | For |
| --- | --- | --- |
| `Size` | `width: number`, `height: number`, `baseline?: number?`, `lastBaseline?: number?`, `lineEnd?: number?` | What `Path` was drawn in. It needs only the first two. |
| `Point` | `x: number`, `y: number` | A place, in a view or in the page |
| `Frame` | `x: number = 0`, `y: number = 0`, `width: number = 0`, `height: number = 0` | What `.geometry` writes |
| `Corners` | `topLeading: number = 0`, `topTrailing: number = 0`, `bottomLeading: number = 0`, `bottomTrailing: number = 0` | How round each corner is |

They are records, so `Point(x: 4, y: 8)` makes one.

## Texts

| Type | Has | For |
| --- | --- | --- |
| `FontWeight` | `.ultraLight`, `.thin`, `.light`, `.regular`, `.medium`, `.semibold`, `.bold`, `.heavy`, `.black` | How bold |
| `FontDesign` | `.standard`, `.monospaced`, `.rounded`, `.serif` | The kind of letters |
| `Digits` | `.natural`, `.equal` | How wide digits are |
| `TextAlign` | `.leading`, `.center`, `.trailing`, `.natural` | Where the lines stand |
| `Truncation` | `.start`, `.middle`, `.end` | Where a text is cut |
| `TextTransition` | `.push(PushEdge = .bottom)`, `.fade` | How a text turns into the next |
| `PushEdge` | `.top`, `.bottom` | Where the old text goes |
| `Span` | `text: string`, `font?: font?`, `size?: number?`, `weight?: FontWeight? \| int?`, `bold: bool = false`, `italic: bool = false`, `design?: FontDesign?`, `digits?: Digits?`, `foreground?: paint?`, `underline: bool = false`, `strikethrough: bool = false`, `link?: string?`, `spoiler: bool = false`, `image?: string?` | A part of a text, as data |
| `DateStyle` | `.short`, `.medium`, `.long`, `.time`, `.dateTime`, `.relative` | How a date is written |
| `DurationStyle` | `.units`, `.clock` | How a duration is written |
| `DateParts` | `year: int`, `month: int`, `day: int`, `hour: int`, `minute: int`, `second: int`, `weekday: int`, `offset: int` | A moment, as a calendar shows it. `weekday` is 1 on Sunday, and `offset` is how far the time zone is from UTC, in seconds. |

## Drawing

| Type | Has | For |
| --- | --- | --- |
| `color` | `.clear`, `.white`, `.black` | Besides the app's own and `#ff8800` |
| `paint` | `.linear([color], angle?: number, stops?: [number], from?: Alignment \| Point, to?: Alignment \| Point)`, `.radial([color], center: Alignment \| Point = .center, stops?: [number])`, `.conic([color], start: number = 0, stops?: [number])`, `.material(material \| string, else: paint)` | Besides every color |
| `Fit` | `.contain`, `.cover`, `.stretch`, `.center` | How a picture fills its frame |
| `LineCap` | `.flat`, `.round`, `.square` | How a line ends |
| `LineJoin` | `.miter`, `.round`, `.bevel` | How a line's corners look |
| `BorderBackground` | `.full`, `.inner` | Whether the background goes under the border |
| `Cursor` | `.arrow`, `.hand`, `.text`, `.resizeH`, `.resizeV` | The pointer's shape |

## Lists

| Type | Has | For |
| --- | --- | --- |
| `ListEnd` | `.start`, `.end` | One of the two ends |
| `ScrollPlace` | `.nearest`, `.start`, `.center`, `.end` | Where a view comes to stand |
| `ScrollBarShown` | `.automatic`, `.hidden` | Whether there is a scroll bar |
| `StickyEdge` | `.top` | Where a header stays |
| `RevealAction` | `id: string`, `title: string = ""`, `icon: string = ""`, `color?: color?`, `iconColor?: color?`, `textColor?: color?`, `destructive: bool = false`, `fill: bool = false` | A swipe action |

## Motion

| Type | Has | For |
| --- | --- | --- |
| `curve` | `.linear(number = 0.25)`, `.ease(number = 0.25)`, `.easeIn(number = 0.25)`, `.easeOut(number = 0.25)`, `.easeInOut(number = 0.25)`, `.bezier(number, number, number, number, number = 0.25)`, `.spring(duration: number = 0.5, bounce: number = 0)` | How a change moves |
| `Transition` | `.none`, `.fade`, `.scale(from: number = 0.6)`, `.slide(Edge, by?: number)` | How a view comes and goes |
| `AnimationKind` | `.all`, `.color` | Which changes |
| `Repeat` | `.forever` | Without an end |

## What a block gets

| Type | Has | Of |
| --- | --- | --- |
| `Tap` | `x: number`, `y: number`, `inPage: Point`, `keys: Keys` | `.onTap`, `.onDoubleTap`, `.onLongPress`, `.onMenu` |
| `Keys` | `shift: bool = false`, `mod: bool = false`, `alt: bool = false` | The `keys` of a tap and of the wheel |
| `Press` | `down: bool`, `x: number`, `y: number` | `.onPress` |
| `Hover` | `inside: bool`, `x: number`, `y: number` | `.onHover` |
| `Drag` | `dx: number`, `dy: number`, `x: number`, `y: number`, `ended: bool` | `.onDrag` |
| `Pinch` | `scale: number`, `x: number`, `y: number`, `ended: bool` | `.onPinch` |
| `Rotate` | `degrees: number`, `x: number`, `y: number`, `ended: bool` | `.onRotate` |
| `Scroll` | `dx: number`, `dy: number`, `keys: Keys`, `precise: bool`, `ended: bool` | `.onScroll` |
| `Key` | `repeated: bool` | `.onKey` |
| `Focus` | `focused: bool` | `.onFocus` |
| `Move` | `key: T`, `before?: T?` | `.onMove` |

Of a `Tap`, `.onDoubleTap` gives only `x` and `y`, and `.onLongPress` nothing. That and `repeated` [don't work](../../instead.md#the-pointer-and-the-keyboard).

## Others

| Type | Has | For |
| --- | --- | --- |
| `Role` | `.button`, `.menuButton`, `.menuItem`, `.checkBox`, `.switch`, `.radioButton`, `.text`, `.heading`, `.link`, `.image`, `.slider`, `.comboBox`, `.progress`, `.group`, `.tabs` | What a screen reader takes a view for |

`Timer` is a timer that runs. [`after` and `every`](time.md#timers) give one, and this stops it:

| Function | Does |
| --- | --- |
| `cancel(Timer)` | Stops the timer. One that is over already is no mistake. |
