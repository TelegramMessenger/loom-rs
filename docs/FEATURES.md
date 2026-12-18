# Features

Every Loom view, modifier, function and statement, and what the engine does with it.

The list is of Loom at commit `6ee56622`, 12 December 2026. That is the fixed version we start from: later changes to Loom aren't in it, except for names that Swift has gained since, which say "newer Loom" in their notes. They are here so that a page that uses one of the views or modifiers gets an error with its status.

## Statuses

| Status | Meaning |
| --- | --- |
| **Supported** | It has a conformance test and passes it. Nothing is supported yet. |
| **Stage 2** | Planned, and built in stage 2: the engine needs it for the test page and the first two screens, or the prototype already does it. |
| **Later** | Planned, and built when a screen needs it. |
| **Left out** | Not planned. A page that uses it gets an error that says so. |

A page that uses anything that isn't supported doesn't compile, and the error names the feature and its status. A left-out feature can become planned: it changes here first, and the compiler follows.

Why a feature is left out:

- **The roadmap doesn't plan it:** games, physics, audio and plugins.
- **It needs Apple's frameworks:** Metal, Core Text, Force Touch and Liquid Glass.
- **The engine does it another way.** The reason is in the notes.

## Language

| Feature | Status | Notes |
| --- | --- | --- |
| `title`, `meta`, `state`, `let`, `var`, `component`, `content`, `func`, `on`, `type`, `enum`, `import` of a library | Stage 2 | |
| `if`, `else`, `for`, `in`, `key`, `from`, `return`, `emit`, `withAnimation`, `true`, `false`, `nil` | Stage 2 | |
| Expressions: operators, `?.`, `??`, interpolated and raw strings, lists, records and their spreads | Stage 2 | |
| Types: `string`, `int`, `double`, `number`, `bool`, `record`, `value`, `any`, lists, dictionaries and optionals | Stage 2 | |
| Lambdas, closures in a `let`, and `fn` parameters | Stage 2 | |
| Timers: `after`, `every`, `debounce`, `throttle` and `cancel` | Stage 2 | |
| `slot` | Stage 2 | The prototype refuses named slots. |
| File modules: `import name from "./file.loom"`, and `export` | Stage 2 | The prototype refuses them. |
| `async`, `await`, `all`, `race`, `try`, `catch` and `exclusive` | Stage 2 | The prototype refuses them. |
| Generic functions, enum payloads and `match` | Stage 2 | The prototype refuses them. |
| Page tests: `*.test.loom` and `*.mock.loom` | Stage 2 |  |
| Modifiers of the app's own, declared in its library next to its functions | Stage 2 | Not in Swift Loom. The compiler checks them and the item carries their values to the app, as INTERFACE.md says. |
| Pixel lengths, 12px, behind a compiler switch | Stage 2 | Not in Swift Loom. Off by default; INTERFACE.md says what they are. |
| `inline for …` | Later | Newer Loom. It repeats a block while compiling, for each item of a literal list. Only Swift's kits for settings pages and forms need it. |
| Trust levels `user` and `untrusted` | Left out | Pages compile as `app`: both apps run only their own pages. |
| `shader` | Left out | Metal. |
| `voxels`, `pixels`, `tilemap`, `spritesheet` | Left out | Game assets. |

The whole language is in stage 2. It costs little next to views, and a page that compiles in Swift Loom should compile here.

## Views

| Views | Status | Notes |
| --- | --- | --- |
| `VStack`, `HStack`, `ZStack`, `Grid`, `Wrap`, `Group`, `ViewThatFits`, `Spacer`, `Divider` | Stage 2 | |
| `Text`, `Span`, `Image` | Stage 2 | The prototype refuses spans. |
| `Rect`, `Circle`, `Path` | Stage 2 | The prototype draws a `Path` as a rectangle. |
| `ScrollView`, `Pager`, `List`, `LazyGrid` | Stage 2 | |
| `Button`, `Toggle`, `Slider`, `Progress`, `Spinner`, `Segments` | Stage 2 | The app draws them in its own look. The prototype lays out `Slider` and `Progress` but doesn't draw them. |
| `CheckBox`, `RadioButton` | Stage 2 | Not in Swift Loom. The app draws them in its own look, and its pages read as check boxes and radio buttons to a screen reader. |
| `ComboBox` | Stage 2 | Not in Swift Loom. The app draws the box, and shows its titles when the user opens it. |
| `TextField`, `SearchField` | Stage 2 | The app's own text field goes there. |
| `Media` | Stage 2 | A box the app fills, by name: its own drawing, such as a Direct2D or Direct3D surface, or one of its own controls. |
| `Scene3D`, `Model`, `Mesh`, `Light` | Stage 2 |  |
| `StepSlider`, `TimePicker`, `ColorPicker` | Later | |
| `KeyEntry` | Later | Newer Loom. An invisible text field whose text the page draws itself. |
| `TokenField`, `CodeField` | Later | The app's own text field, like `TextField`. |
| `Svg` | Later | |
| `Particles` | Later | |
| `RadialProgress`, `InfiniteProgress`, `VoiceBlob`, `Waveform`, `StoryRing`, `FireTimer` | Later | The app draws them, like the controls. |
| `Chart`, `PieChart`, `ChartPreview`, `ChartLegend` | Later | |
| `Panel3D` | Later | Views on a surface in a 3D scene. |
| `MetalView` | Left out | Metal. Drawing that the engine can't describe is a `Media`. |
| `Physics` | Left out | Physics. |
| `Voxels`, `Terrain`, `GlyphGrass`, `Particles3D`, `NavGrid` | Left out | Games. |

## Modifiers

Grouped as in Loom's documentation. Some names are properties that the compiler makes from another form, never written in a page. They follow that form, which the notes name.

### Layout

| Modifiers | Status | Notes |
| --- | --- | --- |
| `padding`, `paddingH`, `paddingV`, `paddingTop`, `paddingBottom`, `paddingLeading`, `paddingTrailing` | Stage 2 | |
| `margin`, `marginH`, `marginV`, `marginTop`, `marginBottom`, `marginLeading`, `marginTrailing` | Stage 2 | |
| `frame`, `width`, `height`, `minWidth`, `maxWidth`, `minHeight`, `maxHeight`, `fillWidth`, `fillHeight`, `grow`, `aspect`, `priority` | Stage 2 | |
| `align`, `alignSelf`, `justify`, `spacing`, `hidden`, `offset`, `offsetX`, `offsetY`, `zIndex`, `id` | Stage 2 | |
| `geometryBinding` | Stage 2 | Made from `.geometry($size)`. |
| `pixelCenter`, `ceilShares` | Later | They choose which pixel a centred child or a flexible child's share lands on, to match another renderer pixel for pixel. The engine's own rounding to whole pixels comes after them. |
| `alignsOverflow` | Later | Newer Loom. It aligns a child that is larger than its stack. |
| `pixelSnap` | Left out | Newer Loom. It turns rounding to whole pixels off, and the engine lays out in whole pixels. |
| `layoutDirection`, `flipsForRightToLeft` | Left out | Newer Loom. Neither app lays its pages out from right to left. |

### Text

| Modifiers | Status | Notes |
| --- | --- | --- |
| `font`, `fontSize`, `fontWeight`, `fontDesign`, `bold`, `italic`, `monospaced` | Stage 2 | |
| `lineLimit`, `lineHeight`, `lineBreak`, `truncation`, `textAlign`, `strikethrough`, `underline` | Stage 2 | |
| `text`, `spans`, `lineHeightPoints` | Stage 2 | Made from `Text(…)`, its spans and `lineHeight(points:)`. |
| `Span.spoiler`, `revealsSpoilers` | Stage 2 | A spoiler run is drawn under dust and revealed by a tap. `revealsSpoilers(false)` keeps it hidden and lets the tap through. |
| `Span.background`, `Span.badge`, `Span.code`, `Span.emoji` | Later | A span's own look, which `loom.h` has no place for yet. |
| `markdown`, `selectable`, `firstLineIndent`, `secretText` | Later | |
| `counter`, `roll`, `counterCount`, `counterKerned`, `counterReversed` | Later | |
| `smoothFonts`, `strikeStyle` | Left out | Core Text. |
| `fontFeatures` | Later | Newer Loom. OpenType features. |

### Surfaces and colours

| Modifiers | Status | Notes |
| --- | --- | --- |
| `background`, `foreground`, `fill`, `color`, `tint` | Stage 2 | |
| `cornerRadius`, `corners`, `border`, `borderColor`, `borderWidth`, `borderSides`, `clip`, `opacity`, `shadow`, `shadowStyle`, `gradient` | Stage 2 | `border` also takes `background: .inner`, for a background that stops at the border. |
| `pathData`, `stroke`, `dash`, `lineCap`, `lineJoin`, `fillRule` | Stage 2 | |
| `scale`, `scaleX`, `scaleY`, `rotation`, `anchor`, `transform` | Stage 2 | |
| `image`, `contentMode` | Stage 2 | `image` is made from `Image(…)`. `contentMode` is `fit`, `fill`, `stretch` or `center`; the slices, nine-grids and viewports Swift also takes are stretched. |
| `blur`, `backdrop`, `mask`, `blend`, `rotation3D`, `backface`, `cube`, `particles`, `replicate`, `hardEdges` | Later | |
| `crossfade` | Later | |
| `svg`, `rasterize` | Later | `svg` is made from `Svg(…)`. |
| `glass`, `glassGroup` | Left out | Liquid Glass. Each app draws its own materials, from the item's style. |
| `shader`, `animated` | Left out | Metal. |
| `alphaMorphology`, `sampling` | Left out | Newer Loom. Metal and Core Animation. |
| `preventsCapture` | Left out | Windows protects whole windows from screen capture, not parts of one. |

### Animation

| Modifiers | Status | Notes |
| --- | --- | --- |
| `animation`, `transition`, `keyframes`, `matchedGeometry`, `colorAnimation`, `contentTransition` | Stage 2 | `contentTransition` plays on a `Text`: `push`, `pushDown` and `pushUp` slide, and the rest fade, `textMorph` included. On a container it comes later. |
| `speed`, `timeOffset`, `beginTime`, `scrub` | Later | |
| `keyframes(offset: …)`, `keyframes(settle: …)`, `keyframes(phase: …)` | Later | Newer Loom. They start partway in, ease back when stopped, and play in step with every other item. |
| `contentTransition("stream", …)`, `contentTransition("pushNumeric", …)` | Later | Newer Loom. They reveal a changed text bit by bit, and slide a number up or down as it grows or shrinks. |
| An update from the app that animates | Later | Not in Swift Loom either. An item with its own `.animation` already animates when its size or place changes, so a message bubble can grow. But what it pushes away jumps, unless it has an `.animation` too: `withAnimation` is only for the page's own actions, and `meta structuralAnimation` only for rows that come, go or move. The app needs a way to say that an update animates, such as a message being edited. |
| A resize of the page that animates | Later | Today the whole page jumps to its new size, also what has its own `.animation`. That is right while a window is dragged. But when the app changes the page's size at once, as when a side panel opens, it needs a way to say that this resize animates. |

### Input

| Modifiers | Status | Notes |
| --- | --- | --- |
| `onTap`, `onDoubleTap`, `onLongPress`, `onPress`, `onHover`, `onMenu`, `onDrag`, `onScroll`, `onMagnify`, `onRotate`, `onChange`, `onFocus`, `onLink` | Stage 2 | |
| `tapPoint`, `menuPoint` | Stage 2 | Made from `onTap` and `onMenu` blocks that read `x` and `y`. |
| `disabled`, `takesFocus`, `tapOnPress`, `yieldsToControls`, `swallowsScroll`, `blocksPaging` | Stage 2 | |
| `hoverColor`, `pressColor`, `hoverBorder`, `pressBorder`, `pressOpacity`, `pressScale`, `hoverImage`, `pressImage`, `hoverTint`, `pressTint`, `cursor`, `tooltip` | Stage 2 | |
| `onSwipe`, `onScrub`, `onDrop`, `onDropHover`, `dropKinds` | Later | |
| `hitThrough`, `aboveNatives`, `belowNatives` | Later | They depend on how each app puts its own controls in a page. |
| `focusable`, `busy` | Later | Newer Loom. `focusable(false)` keeps an item out of the Tab order. A `busy` control takes no clicks and keys without looking disabled. |
| `dragThreshold`, `onTextAction` | Later | Newer Loom. How far the mouse goes before a drag starts, for one item, and clicks on parts of a text that the app drew. |
| `onLook` | Left out | Pointer lock, for games. |
| `pointerTransform` | Left out | Newer Loom. Core Animation. |

### Accessibility

| Modifiers | Status | Notes |
| --- | --- | --- |
| `accessibility`, `accessibilityLabel`, `accessibilityRole`, `accessibilityValue`, `accessibilityHelp`, `accessibilitySelected` | Stage 2 | |
| `accessibilityAction`, `onAccessibilityAction`, `onAccessibilityPress` | Stage 2 | |
| `accessibilityUnclippedFrame` | Later | |
| `accessibilityAdjustable` | Later | Newer Loom. A screen reader can raise and lower the value of any item, as it does a slider's. |

### Lists and scrolling

| Modifiers | Status | Notes |
| --- | --- | --- |
| `columns`, `rowSpacing`, `minCellWidth`, `cellHeight`, `sticky`, `section` | Stage 2 | `section` in a `LazyGrid` over a long list is Later. Whether a list is long is known only when the page runs, so the compiler can't refuse it. |
| `reveal`, `onReveal`, `loadMore`, `loading`, `onPage` | Stage 2 | |
| `scrollIndicators`, `elastic`, `contentInsets`, `scrollerInsets` | Stage 2 | |
| `pager`, `scrollBinding`, `stripWheel` | Stage 2 | Made from `Pager`, `ScrollView(offset:)` and `ScrollView(wheel:)`. |
| `onMove`, `moveDisabled`, `hold`, `bendsBottom` | Later | |

### Controls

| Modifiers | Status | Notes |
| --- | --- | --- |
| `value`, `minValue`, `maxValue`, `step`, `steps`, `position`, `overlapping`, `compact`, `checkmark` | Stage 2 | |
| `offTint`, `disabledTint`, `controlled` | Stage 2 | |
| `placeholder`, `placeholderLines`, `secure`, `limit`, `allow`, `prefix`, `suffix` | Stage 2 | For the app's text field, which applies them. |
| `secretField`, `rich`, `onRemove` | Later | With `CodeField` and `TokenField`. |
| `knob`, `vertical`, `linear`, `markers` | Later | Slider styles. |

### Specialised views

| Modifiers | Status | Notes |
| --- | --- | --- |
| `progress`, `lineWidth`, `twist`, `clockwise`, `cancelIcon`, `iconOffset`, `inset`, `cutout`, `badge`, `force` | Later | With `RadialProgress` and `InfiniteProgress`. |
| `blobs`, `peaks`, `bars`, `storyRing` | Later | With `VoiceBlob`, `Waveform` and `StoryRing`. |
| `series`, `axisX`, `chartType`, `chartRange`, `chartVisible`, `chartOptions`, `onZoom`, `onZoomOut` | Later | With the charts. |
| `playback` | Later | Media scrubbers. |

### 3D

| Modifiers | Status | Notes |
| --- | --- | --- |
| `position`, `size`, `material`, `visible`, `castShadow`, `receiveShadow` | Stage 2 | `position` is also a control's. |
| `spin`, `move`, `play`, `stop`, `time` | Stage 2 | |
| `attach`, `mix`, `hoverable`, `tag`, `events`, `meshes`, `materialColors`, `part` | Later | |
| `footIK`, `lookAt`, `springBones`, `locomotion` | Left out | Characters, for games. |
| `ascii`, `sway` | Left out | Glyph looks, for games. |
| `origin` | Left out | `NavGrid`. |

`position` appears in two tables because Loom uses it for both. It counts once.

### Physics, games and audio

| Modifiers | Status | Notes |
| --- | --- | --- |
| `body`, `body3d`, `joint`, `joint3d`, `letters`, `game` | Left out | Physics and games. |
| `audio`, `sound` | Left out | Audio. |

## Functions

| Functions | Status | Notes |
| --- | --- | --- |
| Every built-in function, with its other names: `count` (`len`), `str` (`string`), `upper`, `lower`, `min`, `max`, `abs`, `round`, `floor`, `ceil`, `fixed`, `clamp`, `contains`, `join`, `l10n` (`tr`), `l10nPlural`, `plural`, `range`, `first`, `last`, `sum`, `sort` (`sorted`), `reverse` (`reversed`), `slice`, `filterEq` (`where`), `keys`, `trim`, `isEmpty`, `hex`, `compact`, `utf16` (`length`), `color` (`colour`), `hsl` (`hsla`), `substring` (`substr`), `padStart`, `padEnd`, `sin`, `cos`, `tan`, `atan2`, `pow`, `sqrt`, `random`, `unique`, `zip`, `chunk`, `split`, `replace`, `startsWith`, `endsWith`, `format`, `mergeRecord`, `parseInt`, `parseDouble`, `removeAt`, `indexOf`, `regexMatches`, `regexExtract`, `regexFindAll`, `sha256`, `uuid`, `base64`, `base64Decode`, `jsonParse`, `jsonEncode`, `jsonDecode`, `dateParse`, `dateFormat`, `dateDayRange`, `cubicBezier` | Stage 2 | The prototype refuses `cubicBezier`, the regular expressions, JSON, dates, `sha256`, `uuid`, `base64`, `base64Decode` and the `format…` functions. |
| The functions that take a lambda: `map`, `filter`, `sortBy`, `any`, `all`, `find` (`first`), `findIndex`, `minBy`, `maxBy`, `reduce`, `groupBy` | Stage 2 | The prototype has `map`, `filter`, `sortBy`, `any`, `all` and `find`. |
| `darker`, `lighter`, `mix`, `oklch`, `oklchToRGB`, `log` | Later | Newer Loom. Colors made from other colors, and the logarithm. |

### Loom's libraries

| Library | Functions | Status | Notes |
| --- | --- | --- | --- |
| `format` | `number`, `percent`, `currency`, `date`, `relativeDate`, `fileSize`, `duration` | Stage 2 | They take the place of Swift's `formatNumber`, `formatCurrency`, `formatDate`, `relativeDate`, `formatFileSize` and `formatDuration` built-ins and its `format.bytes`, `format.time` and `format.dateTime`, which don't compile here. |
| `text` | `digits`, `number`, `withoutEmoji` | Stage 2 | |
| `time` | `tick`, `now`, `frame`, `sleep`, `cancelAwaits`, `tzOffset`, `dateParts` | Stage 2 | |
| `motion` | `reduced` | Stage 2 | |
| `scroll` | `to`, `toOffset` | Stage 2 | |
| `ui` | `pass`, `focus`, `returnFocus` | Stage 2 | The app can add its own functions to `ui`, but not replace these. |
| `events` | `send` | Later | Messages between pages. |
| `journal` | `print` | Later | |
| `g3d` | `pick`, `position`, `play`, `stop`, `setSpeed`, `setTime`, `clips`, `setCamera` | Later | |
| `g3d` | The other 45: physics, vehicles, walking and terrain | Left out | Physics and games. |
| `p2d` | All 37 | Left out | Physics. |
| `audio` | All 16 | Left out | Audio. |
| `haptic` | `tap`, `pattern` | Left out | Force Touch. |

The rest of what a page imports, such as the rest of `ui` or the chats, comes from the app.

## What the prototype does today

The prototype compiles most of what stage 2 needs, but not all of it works:

- **It refuses:** named slots, file modules, `async` functions, `await`, `try` and `catch`, `exclusive` handlers, generic functions, `match`, spans, mask content views, shaders and game assets.
- **It compiles, and nothing reads them:** `truncation`, `minValue`, `maxValue`, `borderSides`, `dash`, `blur`, `tint`, `rotation`, `pathData`, `stroke`, `lineWidth`, `lineCap`, `lineJoin`, `fillRule`, `strikethrough`, `underline`, `crossfade`, `hardEdges`, `hoverTint`, `pressTint`, `cursor`, `zIndex`, `aboveNatives`, `belowNatives`, `bendsBottom`, `smoothFonts`, `offTint`, `disabledTint`, `progress`, `inset`, `markdown`, `selectable`, `secure`, `prefix`, `suffix`, `placeholderLines`, `checkmark`, `badge`, `onDoubleTap`, `onDrag`, `onMove`, `hold`, `onPress`, `onMagnify`, `onRotate`, `onSwipe`, `onLink`, `onRemove`, `onScrub`, `onDrop`, `onDropHover`, `onLook`, `onZoom`, `onZoomOut`, `onAccessibilityAction`, `onAccessibilityPress`, `tapOnPress`, `hitThrough`, `blocksPaging`, `takesFocus`, `yieldsToControls`, `moveDisabled`, `loadMore`, `loading`, `limit`, `tooltip`, every `accessibility` modifier, `elastic`, `stripWheel`, `controlled`, `secretField`, `secretText`, `spans`, `rich`, `step`, `allow` and `linear`.
- **It doesn't know** the other views and modifiers, so a page that uses them doesn't compile.

This is what the roadmap means by features that compile and do nothing. Here, each of them will be an error until it is supported.
