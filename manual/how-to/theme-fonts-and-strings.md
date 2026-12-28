<!-- verified=68e82b7 sources=include/loom.h engine/src/lib.rs page/src/look.rs page/src/builtins.rs page/src/standard.rs windows/presenter/app/Loom/LoomPresenter.cs windows/presenter/app/Loom/LoomView.cs windows/presenter/app/Views/Look.cs -->
# Give a page the app's theme, fonts and strings

A page names colors, fonts and strings, and the app says what each name is. This guide shows what the app gives, from C and from C#, and what a page sees when the app gives nothing.

## Colors

A page writes a color as a string, `"#2080f0"`, or by name, `.accent`, which is the string `"accent"`. The app gives the names in its theme. When the user changes the theme, the app gives the whole theme again, and every item that uses a name changes; nothing else does.

From C:

```c
static LoomNamedColor const colors[] = {
    { { "text", 4 }, 0xff111111u, NULL },
    { { "secondary", 9 }, 0xff666666u, NULL },
    { { "accent", 6 }, 0xff2080f0u, NULL },
};
LoomTheme theme = {0};
theme.colors = colors;
theme.color_count = 3;
theme.dark = false;
loom_view_theme(view, &theme);
```

From C#, `presenter.Theme(dark, colors, fonts)`, where a color is a name and a value:

```csharp
LoomThemeColor[] colors =
[
    ("text", dark ? 0xffffffff : 0xff111111),
    ("secondary", dark ? 0xff9d9d9d : 0xff666666),
    ("accent", 0xff2080f0),
];
```

A theme for all pages of a window goes to the window, before or after its pages open:

```csharp
var window = new LoomWindow();
window.Theme(dark, colors, fonts);
var presenter = new LoomPresenter(window);
```

A page can still have a theme of its own. What `presenter.Theme` names wins for that page, and every other color and font is the window's. `dark` and `rightToLeft` are always the page's own then.

`LoomThemeColor.From(name, brush)` reads a XAML brush: a solid color, or a linear gradient from one edge towards the other.

The rules:

- **`text` is required.** Text without a color of its own takes it. A theme without it is refused: `the theme has no `text` color`.
- **`background` is the color behind the page**, for a page that draws none of its own: the window's color, or the plain one that stands in for its material. A row dragged in a list is drawn on it ([lists](../reference/language/lists.md#dragging-a-row)). Without it, a translucent row stays translucent while it is dragged.
- Colors are `0xAARRGGBB`, in sRGB, not premultiplied.
- **A name the theme doesn't have is no color**: a background with it isn't drawn, and a text with it takes `text`.
- A page can write `.accent.darker` and `.accent.lighter`: the app's color 15% darker or lighter. It can write `"accent@0.5"` for the color at half its opacity, and `"text|accent"` for one color in a light theme and another in a dark one. The app gives only the plain names.
- `dark` is whether the theme is dark. It decides which half of `"light|dark"` a page gets, and the look of the controls the app draws.

### A gradient for a border

A color can carry a gradient, which a border with that name draws instead of the color, so that a page can have the lines of the app's own cards. Everything else with the name draws the plain color. The gradient runs from one edge towards the one across, with stops along a length in points or as a fraction of the way:

```c
static LoomStop const stops[] = { { 0.33, 0x29000000u }, { 1.0, 0x0f000000u } };
static LoomEdgeGradient const line = { LOOM_EDGE_BOTTOM, false, 3, stops, 2 };
/* { { "cardLine", 8 }, 0x0f000000u, &line } */
```

### A material for a background

A color can name a material, such as an acrylic, which the app draws. A background of that name, a shape's fill, `hoverColor` and `pressColor` get the material's name in `LoomStyle.material`, and the color stays in `background`: draw the material in place of the color, or the color when the material can't be drawn. Everything else with the name draws the color, and so do `.darker`, `.lighter` and `@opacity`. The engine doesn't know what a material looks like; the name is the app's.

```c
/* { { "header", 6 }, 0xff2c2c2cu, NULL, { "acrylic", 7 } } */
```

A theme with no material draws the same pages with their colors. A new theme that adds or removes one restyles the items of its name.

The presenter for XAML draws two materials itself, and from C# a color takes one of them:

```csharp
LoomThemeColor[] colors =
[
    new("header", 0xfff9f9f9, material: new LoomMaterial(0xfffcfcfc, tintOpacity: 0, luminosityOpacity: 1)),
    new("bubble", 0x667a8a96, material: LoomMaterial.Blur(0x34000000, saturation: 1.7)),
];
```

- **`new LoomMaterial(tint, tintOpacity, luminosityOpacity)`** is XAML's in-app acrylic. `LoomThemeColor.From(name, brush)` makes it of an `AcrylicBrush`.
- **`LoomMaterial.Blur(tint, saturation)`** is what is behind the item, blurred by 30 points, with the tint over it. The alpha of the tint is how much of it covers. The saturation is 0 for gray, 1, the default, for the colors as they are, and 2 at most; a value outside that is held to it.

The color of the name is drawn instead while Windows has transparency off, saves energy or can't draw effects fast. It can be translucent.

A blurred background costs the processor something for each item on screen while it moves, so a long list of them is better off with a color.

## Fonts

A page picks a font by style, `.font(.caption)`, and may change its size, weight and design. The app gives each style a family, a size, a weight and a line height:

```c
static LoomNamedFont const fonts[] = {
    { { "body", 4 }, { { "Segoe UI Variable Text", 22 }, 14, 400, 0 }, 0 },
    { { "caption", 7 }, { { "Segoe UI Variable Small", 23 }, 12, 400, 0 }, 0 },
    { { "icon", 4 }, { { "Segoe Fluent Icons", 18 }, 24, 400, 0 }, 0 },
};
theme.fonts = fonts;
theme.font_count = 3;
```

```csharp
LoomTextStyle[] fonts =
[
    new("body", "Segoe UI Variable Text", 14),
    new("subtitle", "Segoe UI Variable Text", 14, 600),
    new("caption", "Segoe UI Variable Small", 12),
    new("icon", "Segoe Fluent Icons", 24),
];
```

- **Text without a style takes `body`.** A style the theme doesn't have takes `body` too. Without `body`, it is the app's own font at 13 points, weight 400.
- An empty family is the app's own font. A family can be a list, `"Loom Icons, Segoe UI"`, which the app's text code reads.
- The weight is 100 to 900. A size must be above 0, or the theme is refused.
- The line height is in points, 0 for the font's own. A page that sets its own size drops the style's line height.

The app measures and draws every text, in `measure_text`, so a family is whatever the app's text code can find. In C#, `LoomPages.UseFonts(files)` gives the presenter font files of the app's own, before the first page.

For other files under the same names, such as another set of emoji, call `UseFonts` again and then `LoomView.AssetsChanged()`. Open pages draw their texts with them.

## Strings

A page writes user-visible text by key: `l10n("InAppSounds")`. The engine asks the app for each key once, in the user's language, and again only after `loom_view_locale`, which the app calls when the user changes the language.

| The page writes | The app's `string` gets | Notes |
| --- | --- | --- |
| `l10n("Key")` | `Key`, no arguments | `tr` is the same function. |
| `l10n("Key", a, b)` | `Key`, with `a` and `b` | The app puts them into its string. |
| `l10nPlural("Key", n)` | `Key_other`, with `n` first | The app picks the plural form for `n` in the user's language. A key that already ends in `_other` is passed as it is. |

With no answer, the page gets the key itself, with the arguments put in place of each `%@`: `l10n("hi %@", 5)` is `"hi 5"`. A page that runs with no app around it is readable this way, if its keys are.

From C, the `string` callback:

```c
static void string(void* context, LoomString key, const LoomValue* arguments, size_t count, LoomAnswer* answer)
{
    LoomString text;
    if (lookup(context, key, arguments, count, &text)) {
        LoomValue value = { .kind = LOOM_VALUE_STRING, .as.string = text };
        loom_answer(answer, &value);
    }
}
```

From C#, `LoomView.Localize`, a function from a key and a count, for a plural, to the string:

```csharp
LoomView.Localize = (key, count) => count is long n ? Strings.GetPlural(key, n) : Strings.Get(key);
```

The engine asks for four strings of its own the same way, when a screen reader runs and the page has rows that can be moved ([lists](../reference/language/lists.md)). Their keys are the English texts, so an app that doesn't answer has them in English:

| Key | Where it is said |
| --- | --- |
| `Move up`, `Move down` | The actions of a row that moves up and down. |
| `Move earlier`, `Move later` | The actions of a row that moves across. |

The [contract](../reference/contract.md) lists every key a page uses with a constant, so that an app's build can check that it has them all. The C# build does: `LOOM0010` is a key that isn't in `LoomStrings`.

## Icons

A page shows an icon of the app's font as an image, `Image("MusicNote2")`. On Windows the presenter asks the app's `glyph` function about each name, once while the page is open, before it asks for pixels. The answer is the text that draws the icon, the font's family and the size in points:

```c
static bool glyph(void* context, LoomString name, LoomGlyph* glyph)
{
    LoomString text;
    if (!icon_named(context, name, &text)) {
        return false;
    }
    glyph->text = text;
    glyph->family = (LoomString){ "Segoe Fluent Icons", 18 };
    glyph->size = 24;
    return true;
}
```

The strings must last until the presenter asks again. From C#, `LoomView.Glyph`, a function from a name to a `LoomGlyph`, or null for a name that isn't an icon:

```csharp
LoomView.Glyph = name => Icons.Glyph(name) is string text ? new LoomGlyph(text, "Segoe Fluent Icons", 24) : null;
```

When a name stands for another icon or picture than before, call `LoomView.AssetsChanged()`: every open page asks again for all of its pictures.

The page colors it with `foreground`, as any image, and gives it a frame for another size. See [images](../reference/language/colors.md#images).

## Numbers, dates and sizes

`format.number`, `format.date` and the rest of the [`format` library](../reference/language/functions.md) ask the app's `format` callback, with a `LoomFormat` that says which and its arguments. The app answers with a string in the user's language, region and time zone. Each is asked once for each format and arguments, until `loom_view_locale`, except two:

- `LOOM_FORMAT_UTC_OFFSET`, the user's offset from UTC in seconds, is asked each time.
- A date with "Today" or "Yesterday" is asked again when the user's day changes.

With no answer, the page gets none, and an offset of 0.

From C#, the runtime answers them itself, in `LoomView.Culture` and `LoomView.TimeZone`, the user's own while they are null. `LoomView.Formatter` is what answers, and an app can replace any of its methods; see [embedding from C#](embed-from-csharp.md#numbers-dates-and-sizes).

## Everything else in the theme

| Field | What it does | Default |
| --- | --- | --- |
| `right_to_left` | Lays the page out from right to left, and makes `env.rtl` true ([right to left](../reference/language/layout.md#right-to-left)). From C#, `Theme(…, rightToLeft: true)`. | Off |
| `less_motion` | The user asked for less motion: `motion.reduced()` is true. | Off |
| `screen_reader` | A screen reader runs: each update describes the page in `spoken`. | Off |
| `hold_time` | Seconds a press must last to become a hold: a long press, and a finger or a pen that lifts a row or opens a menu. In the presenter for XAML keep it at 0.4 or less: XAML's own hold begins at 0.5, and a list doesn't glide under a row that was lifted that late. | 0.35 |
| `drag_distance` | Points a press must move to become a drag. | 3 |
| `hover_keeps_press` | What is pressed stays hovered until the release, wherever the pointer goes. | Off |
| `hover_includes_parents` | Every hoverable item that the hovered one is inside is hovered too. Off, only the topmost is. | Off |
| `halves_up` | A length of half a pixel rounds up, as XAML rounds, and not down. | Off |

0 for `hold_time` or `drag_distance` keeps the engine's own. Give the theme again whenever any of it changes. The presenter for XAML fills in the text size, less motion, the drag distance, the accent and the direction of text from Windows itself, and rounds halves up.

## What a page of the new language reads

A page whose first line is `// converted` reads its surroundings as `env.dark`, `env.textScale` and so on. In a view, only these follow the app:

| Value | Comes from |
| --- | --- |
| `env.dark` | `dark` in the theme |
| `env.rightToLeft` | `right_to_left` in the theme |
| `env.scale` | The scale that the view was resized with |
| `env.reducedMotion` | `less_motion` in the theme |

The others keep their defaults, whatever the app does: `env.textScale` is 1, and `env.highContrast`, `env.powerSaving` and `env.active` are `false`. A value that a page declares with `environment` keeps its default too, apart from what the page itself sets with `.environment`. A port has all of them, from [its environment](../../docs/INTERFACE.md#the-environment).
