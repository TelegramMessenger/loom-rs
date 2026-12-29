# Text

### `Text`

```text
Text(string)
Text { Span … }
Text(spans: [Span])
```

Shows a text. It wraps where its width ends, unless `.lineLimit` stops it. Values [go into it](files.md#written-values) with `\(…)`. In `spans:`, a `Span` takes [no `font:` and no `digits:`](../../instead.md#drawing).

<!--
shows 3 unread
-->
```loom
state unread = 3

Text("Inbox").font(.heading)
Text("\(unread) unread").foreground(.secondary)
```

## Several styles in one text

### `Span`

```text
Span(string)
Span(image: image | string)
```

A part of a `Text` with a style of its own. The parts wrap together, as one text. A span with `image:` shows a picture in the line, as high as the letters.

<!--
shows 2 new messages from Ann
-->
```loom
state count = 2

Text {
    Span("\(count)").bold()
    Span(" new messages from ")
    Span("Ann").foreground(.accent)
}
```

What a span doesn't say comes from its `Text`: the font, the color, the lines under and through. The block takes `if` too, and `for` with one span in it. An `if let` or a `switch` around a span [doesn't work](../../instead.md#drawing). Put spaces into the texts, since nothing is added between two spans.

**Spans can be data**, when the app gives them or a function makes them. The record `Span` has the same words as fields, but `font` and `digits` [don't work](../../instead.md#drawing):

<!--
shows Ann joined
-->
```loom
func parts(name: string) -> [Span] = [
    Span(text: name, bold: true),
    Span(text: " joined", foreground: .secondary)
]

Text(spans: parts("Ann"))
```

## The font

### `.font`

```text
.font(font?, size?: number, weight?: FontWeight | int, italic?: bool, design?: FontDesign, digits?: Digits)
.font(number, weight?: FontWeight | int, italic?: bool, design?: FontDesign, digits?: Digits)
```

The app names its fonts, and gives each its family, size and weight. A page picks one by name, and may change a part of it:

```loom
VStack(spacing: 4) {
    Text("Storage").font(.heading)
    Text("12:04:59").font(.caption, digits: .equal)
    Text("28 points").font(28, weight: .semibold)
    Text("let x = 1").font(design: .monospaced)
}
```

- `weight:` is a name from `.ultraLight` to `.black`, or a number from 100 to 900. `.regular` is 400 and `.bold` is 700.
- `digits: .equal` makes all digits equally wide, so that a number that counts doesn't shake.
- On a stack, it is for all the texts inside. A text that sets a font itself wins.
- A `Span` takes a size, a weight, `italic:` and the designs `.monospaced` and `.rounded`. The rest [doesn't work](../../instead.md#drawing).

### `.bold`

```text
.bold()
```

The same as `.font(weight: .bold)`.

### `.italic`

```text
.italic()
```

The same as `.font(italic: true)`.

### `.lineHeight`

```text
.lineHeight(number | percentage)
```

The height of a line: `20` in points, or `140%` of the font's size.

## The look

### `.foreground`

```text
.foreground(paint, hover?: paint, press?: paint)
```

The color of a text, of an icon, and of all texts and icons inside a stack. `hover:` and `press:` give [another while the pointer is there](drawing.md#under-the-pointer), but not on a `Span`. It takes a color, and [no gradient](../../instead.md#drawing).

```loom
VStack {
    Text("Late").foreground(.warning)
    Text("Three days ago")
}.foreground(.secondary)
```

### `.underline`

```text
.underline()
```

A line under the text.

### `.strikethrough`

```text
.strikethrough()
```

A line through the text.

## Lines

```loom
HStack {
    VStack(spacing: 6, alignment: .stretch) {
        Text("A long title that has to fit into one line").lineLimit(1)
        Text("photos/2026/summer/beach.jpg").lineLimit(1).truncation(.middle)
        Text("In the middle, on two lines at most").lineLimit(2).textAlign(.center)
    }.frame(width: 160)
}
```

### `.lineLimit`

```text
.lineLimit(int)
```

The most lines that a text takes. What doesn't fit is cut, with an ellipsis.

### `.truncation`

```text
.truncation(Truncation)
```

Where the text is cut: `.end` if you don't say, or `.start` or `.middle`.

### `.textAlign`

```text
.textAlign(TextAlign)
```

Where the lines stand in the text's own width: `.leading` if you don't say, `.center` or `.trailing`. With `.natural`, each paragraph goes to the side that its own language starts from. A text is only as wide as its longest line, so with one line this shows only when the text is made wider.

## Links and hidden parts

### `.link`

```text
.link(string)
```

Makes a span a link. It gets the app's color for links, unless you give it one.

### `.onLink`

```text
.onLink { url => … }
```

Runs when a link was tapped, with what `.link` was given. It can stand on the text or on any view around it. Without one, the app gets the link.

```loom
state opened = ""

Text {
    Span("Read the ")
    Span("terms").link("https://example.com/terms")
}.onLink { url => opened = url }
Text(opened)
```

### `.spoiler`

```text
.spoiler()
```

Hides a span under moving dust. A tap shows all the hidden spans of that text. A screen reader reads them.

### `.revealsSpoilers`

```text
.revealsSpoilers(bool = true)
```

With `false`, a tap doesn't show what is hidden, and goes to the view behind the text. This suits a row of a list.

```loom
Text {
    Span("The ending: ")
    Span("they were friends all along").spoiler()
}.revealsSpoilers(false)
```

## A text that changes

### `.textTransition`

```text
.textTransition(TextTransition)
```

How one text turns into the next: `.fade`, or `.push(.top)`, which pushes the old one out at the top and brings the new one in from below.

<!--
tap More
shows 4
-->
```loom
state count = 3

Text("\(count)").font(digits: .equal).textTransition(.push(.top))
Button("More").onTap { count += 1 }
```
