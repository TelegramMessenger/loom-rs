<!-- verified=68e82b7 sources=docs/FEATURES.md compiler/src/features.rs compiler/src/codegen/views.rs page/src/document.rs page/src/layout.rs page/src/drawing.rs page/src/view/spoken.rs include/loom.h -->
# Views

Every view in Loom, available or not, with what it is and the page that covers it, and then `Media`, the box the app fills. Read it to find the view for a job, or to see whether a view is available yet.

## Writing a view

A view is a name with arguments in brackets, children in braces, and modifiers after it:

```loom
VStack(spacing: 12) {
    Text("Hello").font(.title)
    Button("Continue") {}.id("continue")
}.padding(16)
```

- The argument without a label is the view's main one, such as the text of a `Text` or the spacing of a stack. The others have labels. The tables on each view's page list them.
- A `$name` argument binds a state to the view: the view shows it, and changes it when the user does ([state](state.md)).
- A name that isn't a view is a component of the page's, or an error ([components](components.md)).

## Available

| View | What it is | Page |
| --- | --- | --- |
| `VStack`, `HStack`, `ZStack` | Children from top to bottom, from leading to trailing, or on top of each other. | [Layout](layout.md#stacks) |
| `Grid` | Children in rows of a number of equal columns. | [Layout](layout.md#grid) |
| `Wrap` | Children in a row that starts a new row when it is full. | [Layout](layout.md#wrap) |
| `Group` | Children laid out by the parent, with modifiers given to all of them. | [Layout](layout.md#group) |
| `ViewThatFits` | The first child that fits in the width. | [Layout](layout.md#viewthatfits) |
| `Spacer` | The free space in a stack. | [Layout](layout.md#spacer-and-divider) |
| `Divider` | A line 1 point thick, across its stack. | [Layout](layout.md#spacer-and-divider) |
| `Text` | Text in the app's fonts, wrapped and cut short as asked. | [Text](text.md) |
| `Span` | A run of text with its own style, inside `Text { … }`. | [Text](text.md) |
| `Image` | One of the app's images or icons, by name. | [Colors](colors.md) |
| `Rect`, `Circle` | A rectangle or a circle, filled, bordered, with rounded corners. | [Colors](colors.md) |
| `Path` | A shape from path data. | [Colors](colors.md) |
| `ScrollView` | Content that scrolls, down or across. | [Lists](lists.md) |
| `Pager` | Pages side by side that scroll one at a time. | [Lists](lists.md) |
| `List` | Rows that are built only while they are on screen, from the page's list or the app's. | [Lists](lists.md) |
| `HList` | A `List` that runs across. | [Lists](lists.md) |
| `LazyGrid` | A grid whose rows are built only while they are on screen. | [Lists](lists.md) |
| `Button` | Something to press, with a title or with views in it. | [Controls](controls.md#button) |
| `Toggle` | A switch. | [Controls](controls.md#toggle) |
| `CheckBox`, `RadioButton` | A check box and a radio button. | [Controls](controls.md#checkbox-and-radiobutton) |
| `Slider` | A value chosen along a track. | [Controls](controls.md#slider) |
| `Progress` | A bar that fills to a value. | [Controls](controls.md#progress-and-spinner) |
| `Spinner` | Something is happening, with no value. | [Controls](controls.md#progress-and-spinner) |
| `Segments` | One of a few titles. | [Controls](controls.md#segments) |
| `TextField`, `SearchField` | A text field of the app's own. | [Controls](controls.md#textfield-and-searchfield) |
| `Media` | A box the app fills by name: its own drawing, a video, a map, or one of its own controls. | [Below](#media) |
| `Scene3D`, `Model`, `Mesh`, `Light` | A 3D scene, and the things in it. | [Scenes](scenes.md) |

Some views have a second name, for readers who know it from elsewhere: `Rectangle` is `Rect`, `Scroll` is `ScrollView`, `LazyVStack` is `List`, `LazyVGrid` is `LazyGrid`, `LazyHStack` is `HList`, `Flow` is `Wrap`, `ProgressBar` is `Progress` and `SegmentedControl` is `Segments`.

## Not yet

A page with one of these doesn't compile, and the error says it is planned.

| View | What it will be |
| --- | --- |
| `StepSlider` | A slider whose value is one of a list of titled steps. |
| `TimePicker`, `ColorPicker` | A time of day and a color, chosen in a picker. |
| `KeyEntry` | An invisible text field whose text the page draws itself. |
| `TokenField`, `CodeField` | Text fields of the app's own, like `TextField`: one that holds tokens, one for a code. |
| `Svg` | A drawing from SVG. |
| `Particles` | Particles from an emitter. |
| `RadialProgress`, `InfiniteProgress`, `VoiceBlob`, `Waveform`, `StoryRing`, `FireTimer` | Indicators that the app draws, like the controls. |
| `Chart`, `PieChart`, `ChartPreview`, `ChartLegend` | Charts. |
| `Panel3D` | Views on a surface in a 3D scene. |

## Not in Loom

A page with one of these doesn't compile, and the error says why.

| View | Why |
| --- | --- |
| `MetalView` | Drawing that the engine can't describe is a `Media`, which the app draws. |
| `Physics` | Loom has no physics. |
| `Voxels`, `Terrain`, `GlyphGrass`, `Particles3D`, `NavGrid` | Loom has no game worlds. |

## `Media`

`Media(name)` is a box that the app fills. The page lays it out, styles it, clips it, moves it and animates it like any other view; the app puts its own content inside, such as a video, a map, a Direct3D surface or one of its own controls. The name says what goes there. It is any string the page and the app agree on, and it can change: the app is told, and shows the new content.

```loom
state playing = false

VStack(spacing: 12) {
    Media(playing ? "video:intro:play" : "video:intro:still")
        .frame(width: 100%).aspect(16 / 9).cornerRadius(12).clip()
        .accessibility("Intro video", value: playing ? "Playing" : "Paused")
        .onTap { playing.toggle() }.id("video")
    Text(playing ? "Tap to pause" : "Tap to play").color(.secondary)
}.padding(16)
```

What the app gets with the item:

| Field | From |
| --- | --- |
| `name` | The argument of `Media`. |
| `tint` | `.tint`, or else the view's `.foreground` (`.color`), as the app's color. |
| `bounds` | The box inside the item's padding, where the content goes. |
| `modifiers` | The values of the app's own modifiers on it, when its library declares any ([app functions and views](../../how-to/app-functions-and-views.md)). |

**Size.** Give a `Media` its size: a `width` and a `height`, or a `width` and an `.aspect`. When the page gives it no size, the engine asks the app to measure it. An app that doesn't answer leaves it 0 by 0, and one given only a height gets the app's width, or 0. When the content would like another size, the app tells the engine, and the next update measures it again.

**Input.** `.onTap`, `.onMenu` and the other input modifiers work on a `Media` as on any view, and `.takesFocus(true)` lets Tab reach it ([input](input.md)). What happens inside one of the app's own controls is the app's.

**Screen readers.** A `Media` is said as content the app describes. `.accessibilityLabel` and `.accessibilityValue` give it a name and a value; one with `.onTap` can be pressed ([accessibility](accessibility.md)).

**Above the page.** The app may draw what it puts in a `Media` above the whole page: with the presenter for XAML, a XAML element goes over the page, inside the item's padding, so the page's own items can't cover it. A compositor visual goes into the item's own place. How the presenter starts and stops a video as it scrolls on and off screen is in [app functions and views](../../how-to/app-functions-and-views.md).
