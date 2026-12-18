<!-- verified=a38dac5 sources=docs/FEATURES.md compiler/src/features.rs compiler/build.rs -->
# The language

Every part of the Loom language, sorted by topic. Start with [pages](pages.md) for the shape of a page and its syntax, then look up what you need.

## Pages

| Page | What it covers |
| --- | --- |
| [Pages](pages.md) | The structure of a page, its syntax, top-level declarations, lengths |
| [State](state.md) | States, bindings, actions, assignment, functions, handlers, events, timers, sources |
| [Expressions](expressions.md) | Types, operators, strings, lists, records, optionals, enums, `match`, lambdas, generics, `await` |
| [Components](components.md) | Components, content, slots, modules, the prelude, importing libraries |
| [Functions](functions.md) | The built-in functions and Loom's libraries: `format`, `text`, `time`, `motion`, `scroll`, `ui` |
| [Views](views.md) | Every view |
| [Layout](layout.md) | Stacks, frames, alignment, grids, geometry, overlays |
| [Text](text.md) | Text, spans, fonts, strings by key |
| [Colors and shapes](colors.md) | Colors, the theme's names, surfaces, shapes, images, transforms |
| [Controls](controls.md) | Buttons, switches, check boxes, sliders, text fields, the app's own content |
| [Input](input.md) | Taps, gestures, hover, keys, focus |
| [Lists](lists.md) | Scrolling, lists, grids, pagers, long lists that the app gives |
| [Animation](animation.md) | Animations, transitions, key frames |
| [Accessibility](accessibility.md) | Labels, roles, values and actions for screen readers |
| [Scenes](scenes.md) | 3D scenes |

## Not yet

These names are planned. A page that uses one doesn't compile: the compiler says that it is planned for later and isn't supported yet.

| Topic | Names |
| --- | --- |
| Language | `inline for` |
| Views | `StepSlider`, `TimePicker`, `ColorPicker`, `KeyEntry`, `TokenField`, `CodeField`, `Svg`, `Particles`, `RadialProgress`, `InfiniteProgress`, `VoiceBlob`, `Waveform`, `StoryRing`, `FireTimer`, `Chart`, `PieChart`, `ChartPreview`, `ChartLegend`, `Panel3D` |
| Layout | `pixelCenter`, `ceilShares`, `alignsOverflow` |
| Text | The span looks `Span.background`, `Span.badge`, `Span.code`, `Span.emoji` and `Span.spoiler`; `markdown`, `selectable`, `firstLineIndent`, `secretText`, `counter`, `roll`, `counterCount`, `counterKerned`, `counterReversed`, `fontFeatures` |
| Drawing | `blur`, `backdrop`, `mask`, `blend`, `rotation3D`, `backface`, `cube`, `particles`, `replicate`, `hardEdges`, `crossfade`, `svg`, `rasterize` |
| Animation | `speed`, `timeOffset`, `beginTime`, `scrub`; `keyframes` with `offset:`, `settle:` or `phase:`; `contentTransition("stream", …)` and `contentTransition("pushNumeric", …)` |
| Input | `onSwipe`, `onScrub`, `onDrop`, `onDropHover`, `dropKinds`, `hitThrough`, `aboveNatives`, `belowNatives`, `focusable`, `busy`, `dragThreshold`, `onTextAction` |
| Accessibility | `accessibilityUnclippedFrame`, `accessibilityAdjustable` |
| Lists | `onMove`, `moveDisabled`, `hold`, `bendsBottom`; `section` in a `LazyGrid` over a long list |
| Controls | `secretField`, `rich`, `onRemove`; the slider styles `knob`, `vertical`, `linear`, `markers`; `progress`, `lineWidth`, `twist`, `clockwise`, `cancelIcon`, `iconOffset`, `inset`, `cutout`, `badge`, `force`; `blobs`, `peaks`, `bars`, `storyRing`; `series`, `axisX`, `chartType`, `chartRange`, `chartVisible`, `chartOptions`, `onZoom`, `onZoomOut`; `playback` |
| Scenes | `attach`, `mix`, `hoverable`, `tag`, `events`, `meshes`, `materialColors`, `part` |
| Libraries | `events.send`, `journal.print`, and from `g3d`: `pick`, `position`, `play`, `stop`, `setSpeed`, `setTime`, `clips`, `setCamera` |

The functions `darker`, `lighter`, `mix`, `oklch`, `oklchToRGB` and `log` are planned too, but the compiler calls them unknown functions.

A long list in a `LazyGrid` is known to be long only when the page runs, so the compiler can't refuse a `section` in one.

Two things a page can't ask for yet: that an update from the app animates, and that a resize of the page animates. An item with its own `.animation` animates when its size or place changes, but what it pushes away jumps unless it has an `.animation` too, and a page resized by the app jumps to its new size.

## Not in Loom

These names won't be in Loom. A page that uses one gets an error that says so.

| Topic | Names | Why |
| --- | --- | --- |
| Language | Trust levels `user` and `untrusted` | Every page runs with the app's trust. |
| Language | `shader`, `voxels`, `pixels`, `tilemap`, `spritesheet` | GPU shaders and game assets. |
| Views | `MetalView` | Drawing the engine can't describe is a `Media`, which the app draws. |
| Views | `Physics`, `Voxels`, `Terrain`, `GlyphGrass`, `Particles3D`, `NavGrid` | Physics and games. |
| Layout | `pixelSnap` | The engine always lays out in whole pixels. |
| Layout | `layoutDirection`, `flipsForRightToLeft` | Pages are laid out left to right. |
| Text | `smoothFonts`, `strikeStyle` | |
| Drawing | `glass`, `glassGroup` | Each app draws its own materials, from the item's style. |
| Drawing | `shader`, `animated`, `alphaMorphology`, `sampling` | GPU shaders. |
| Drawing | `preventsCapture` | Windows protects whole windows from screen capture, not parts of one. |
| Input | `onLook`, `pointerTransform` | |
| Scenes | `footIK`, `lookAt`, `springBones`, `locomotion`, `ascii`, `sway`, `origin` | Characters and games. |
| Physics and audio | `body`, `body3d`, `joint`, `joint3d`, `letters`, `game`, `audio`, `sound` | |
| Libraries | `p2d`, `audio`, `haptic`, and the physics, vehicles, walking and terrain of `g3d` | |

## The app's own names

A page can also use views, modifiers and functions that the app declares in its library manifests. They compile like Loom's own, and the compiler checks their arguments against the manifest. See [library manifests](../library-manifest.md) and [giving a page the app's functions and views](../../how-to/app-functions-and-views.md).
