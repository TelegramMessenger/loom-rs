<!-- verified=68e82b7 sources=compiler/src/codegen/views.rs compiler/src/codegen/modifiers.rs page/src/document.rs page/src/look.rs page/src/drawing.rs page/src/builtins.rs page/src/standard.rs page/src/pointer.rs page/src/view.rs docs/FEATURES.md include/loom.h -->
# Text

How a page shows text: `Text`, spans of text in more than one style, the text modifiers, the fonts the app names, the app's strings, and links. Read it when a page shows anything written.

## Text and spans

`Text("…")` shows one text in one style. The text can hold values with `\( )`, and can come from any expression.

```loom
state unread = 3

VStack(spacing: 4) {
    Text("Inbox")
    Text("\(unread) unread").foreground(.secondary)
}
```

`Text { … }` shows spans, each in its own style, in one text that wraps as a whole. It takes only `Span("…")` children, at most 256. Each span takes these modifiers:

| Span modifier | What it does |
| --- | --- |
| `bold()` | Weight `bold`. |
| `fontWeight(w)`, `weight(w)` | A weight, as in [Weights](#weights). |
| `fontSize(n)`, `size(n)` | A size in points, held to 1 to 200. |
| `font(size:, weight:)` | Both at once. It takes no font name. |
| `italic()`, `italic(false)` | Italic, or not, against the text's own. |
| `monospaced()`, `mono()` | The monospaced font. |
| `rounded()` | The app's rounded family. |
| `color(c)`, `foreground(c)` | A color of its own, which also takes `opacity:` ([colors](colors.md)). |
| `underline()`, `strikethrough()` | A line under or through the span. |
| `link(target)` | A link; see [Links](#links). |
| `image(name)` | One of the app's images, in the line, as tall and wide as the font size. |
| `spoiler()` | Hidden under moving dust until a tap; see [Spoilers](#spoilers). |

A span takes the rest of its style from its `Text`: the font, the color, and the text's own underline or strikethrough.

```loom
state count = 2

Text {
    Span("\(count)").bold()
    Span(" new messages from ")
    Span("Ann").foreground(.accent)
}.font(.body)
```

`Text(spans: list)` takes the spans as data: a list of records with the fields `text`, `weight`, `size`, `italic`, `mono`, `rounded`, `strike`, `underline`, `color`, `link`, `image` and `spoiler`. Use it when the spans come from the app or are built by the page.

```loom
state parts = [
    ["text": "Saved", "weight": "semibold"],
    ["text": " to "],
    ["text": "Downloads", "link": "files://downloads"]
]

Text(spans: parts)
```

## Text modifiers

These go on a `Text`, or on any view to give the text inside it a default. A font, size, weight, design, italic, line height or color set on a stack reaches every text in it that doesn't set its own.

| Modifier | Other names | What it does |
| --- | --- | --- |
| `font(.name)` | | One of the app's fonts, by name ([Fonts](#fonts-the-app-names)). |
| `font(n)` | | A size in points. |
| `font(size:, weight:, design:)` | | Any of the three. With `.name` first, as `font(.caption, weight: .bold)`, they change that font. |
| `fontSize(n)` | `size` | The size in points, held to 0 to 1,000. |
| `fontWeight(w)` | `weight` | The weight ([Weights](#weights)). |
| `bold()` | | Weight `bold`. |
| `fontDesign(d)` | `design` | `.monospaced` (or `.mono`), `.rounded` or `.serif`. Any other is ignored. |
| `italic()`, `italic(false)` | | Italic for the whole text, or not. |
| `monospaced()`, `monospaced(false)` | | The monospaced font, or not. |
| `monospaced("digits")` | | Digits that are all as wide as each other, in the text's own font, so numbers that change don't move. |
| `lineHeight(m)`, `lineHeight(multiple: m)` | | The line height as a multiple of the size. |
| `lineHeight(points: n)` | | The line height in points. |
| `lineLimit(n)` | `lines` | At most `n` lines. 0, or none, is any number. |
| `truncation(t)` | `lineBreak` | Where a text too long for its lines is cut: `.tail` (the default), `.middle`, or `.head` (also `.start`). Any other word is the end. `.middle` and `.head` with no `lineLimit` make the text one line. |
| `textAlign(a)` | | How the lines line up across the text's width: `.leading` (the default), `.center`, or `.trailing` (also `.end`). From right to left, `.leading` is the right ([right to left](layout.md#right-to-left)). `.natural` puts each paragraph on the side it starts from: Latin on the left and Arabic on the right. On Windows, a text of several paragraphs goes to the side of its first letter as a whole. |
| `underline()`, `underline(false)` | | A line under the whole text. It isn't passed to the text inside a stack. |
| `strikethrough()`, `strikethrough(false)` | | A line through the whole text. It isn't passed to the text inside a stack either. |
| `foreground(c)` | `color` | The text's color ([colors](colors.md)). |
| `revealsSpoilers(false)` | | A tap doesn't show the text's spoilers, and goes on to the views under it ([Spoilers](#spoilers)). |

A text with no color of its own, here or on a view around it, takes the theme's `text` color. Inside a `Button` or a view with `onTap`, `pressTint` and `hoverTint` change it while that view is pressed or under the pointer ([colors](colors.md#hover-and-press)).

The text is centred down the height of its frame, and its lines line up across the width. A text wraps at its width unless `lineLimit` stops it.

```loom
VStack(alignment: .leading, spacing: 6) {
    Text("A long title that has to fit in one line").lineLimit(1).truncation(.middle)
    Text("12:04:59").font(.body).monospaced("digits")
    Text("Section").font(.caption, weight: .semibold).foreground(.secondary)
    Text("Centred text that can wrap onto a second line").lineLimit(2).textAlign(.center)
}.frame(width: 200)
```

## Fonts the app names

A page doesn't name a font family. It names one of the app's fonts, such as `.font(.body)` or `.font(.headline)`, and the app gives each name in its theme: a family, a size, a weight from 100 to 900, italic or monospaced, and a line height. Which names there are is up to the app; how to give them is in [the theme, fonts and strings](../../how-to/theme-fonts-and-strings.md).

- A text with no `font` takes the app's `body` font. A name the app doesn't give is `body` too. With no `body`, it is 13 points at weight 400 in the app's own family.
- `fontSize`, `fontWeight`, `italic` and `monospaced` change the named font. `.rounded` and `.serif` ask the app for the family of that name.
- A text that names a font drops the size and weight it would take from a view around it, and takes the font's.
- The named font's line height is used when the text has no size of its own or from a view around it. A text with a size uses the font's natural line height, unless it has a `lineHeight` too.

## Weights

| Name | Weight |
| --- | --- |
| `.ultraLight` | 100 |
| `.thin` | 200 |
| `.light` | 300 |
| `.regular` | 400 |
| `.medium` | 500 |
| `.semibold` | 600 |
| `.bold` | 700 |
| `.heavy` | 800 |
| `.black` | 900 |

A number is a weight too, rounded and held to 100 to 900: `fontWeight(650)`. Any other name is ignored.

## The app's strings

A page asks the app for its strings by key, so the app answers in the user's language. How the app answers is in [the theme, fonts and strings](../../how-to/theme-fonts-and-strings.md).

| Function | What it returns |
| --- | --- |
| `l10n(key, values…)`, `tr(key, values…)` | The app's string for the key, with the values filled in. |
| `l10nPlural(key, count, values…)` | The app's string for `key_other`, asked with the count before the other values. The app picks the form its language needs for that count. |
| `plural(n, one, other)` | `one` when `n` is 1, else `other`, with `#` replaced by `n`. The engine picks the form itself; it doesn't ask the app. With three forms or more, the first is for 1, 21, 31…, the second for 2 to 4, 22 to 24…, and the third for the rest. |

The app is asked once for each key and set of values, until the user changes language; then every string is asked again.

When the app has no string for a key, the key is the string, filled in with the values: `%@` and `%d` take them in order, `%1$@` and `%2$d` by position, `{0}` by index, and `%%` is `%`. So a page can be written with English keys and still read well with no strings at all. `l10nPlural` shows its key as the page wrote it, and the count is the first value.

```loom
state count = 3

VStack(spacing: 4) {
    Text(l10n("Settings"))
    Text(tr("%@ chats selected", count))
    Text(plural(count, "# file", "# files"))
}
```

## Links

`Span(…).link(target)` makes a span a link. It is drawn in the theme's `link` color, or `accent` when there is no `link`, unless the span has a color of its own. Several spans in a row with the same target are one link.

An empty target is no link: a span with `link("")`, or `"link": ""` in `Text(spans:)`, is text like any other. A page whose span records are typed gives every span a `link`, and `""` to those that aren't links.

```loom
type Part { text: string, link: string }

state parts: [Part] = [
    ["text": "Read the ", "link": ""],
    ["text": "terms", "link": "https://example.com/terms"]
]

Text(spans: parts)
```

A click on a link, pressed and let go on the same link, goes to the first of these that is there:

1. `onLink { … }` on the text or a view around it, the nearest first. Inside the block, `url` is the target.
2. `on link(url) { … }`, the page's handler.
3. The app, which gets the named event `link` with the target.

```loom
state opened = ""

VStack(spacing: 4) {
    Text {
        Span("Read the ")
        Span("terms").link("https://example.com/terms")
        Span(" and the ")
        Span("privacy policy").link("https://example.com/privacy")
    }.onLink { opened = url }
    Text(opened)
}
```

## Spoilers

`Span(…).spoiler()`, or `"spoiler": true` in `Text(spans:)`, hides a span. The app draws its glyphs clear and covers each of its lines with moving dust in the span's color.

A tap on a spoiler shows every spoiler of that `Text` at once, and does nothing else: a row under it isn't tapped. The text stays shown while its item lives; a list row that is made again hides it again. `.revealsSpoilers(false)` keeps them hidden, and the tap goes to the views under the text, as on a text without spoilers. A screen reader reads the text, hidden or not.

```loom
VStack(alignment: .leading, spacing: 4) {
    Text {
        Span("The ending: ")
        Span("they were friends all along").spoiler()
    }
    HStack {
        Text("Email")
        Spacer()
        Text { Span("a"); Span("da@example.co").spoiler(); Span("m") }.revealsSpoilers(false)
    }.onTap { }
}
```

## Icons

## Not available yet

| Name | Status |
| --- | --- |
| `Span.background`, `Span.fill`, `Span.badge`, `Span.code`, `Span.emoji`, `Span.kerning` | Not yet. |
| `markdown`, `selectable`, `firstLineIndent`, `secretText` | Not yet. |
| `counter`, `roll`, `counterCount`, `counterKerned`, `counterReversed` | Not yet. |
| `fontFeatures` | Not yet. |
| `kerning`, `glyphRange` | Not yet. |
| `smoothFonts`, `strikeStyle` | Not yet. |

Each of these is an error that says so.
