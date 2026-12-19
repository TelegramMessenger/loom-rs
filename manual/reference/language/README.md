<!-- verified=68e82b7 sources=docs/FEATURES.md compiler/src/features.rs compiler/build.rs -->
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

Some of what Swift Loom has isn't in loom-rs yet. A page that uses one of those names doesn't compile: the compiler says that it isn't supported yet. [The feature list](../../../docs/FEATURES.md) has every one, and each topic above ends with its own.

A few compile and have no effect yet. They are in the topics, and marked **Partly** in the feature list.

A long list in a `LazyGrid` is known to be long only when the page runs, so the compiler can't refuse a `section` in one.

Two things a page can't ask for yet: that an update from the app animates, and that a resize of the page animates. An item with its own `.animation` animates when its size or place changes, but what it pushes away jumps unless it has an `.animation` too, and a page resized by the app jumps to its new size.

## The app's own names

A page can also use views, modifiers and functions that the app declares in its library manifests. They compile like Loom's own, and the compiler checks their arguments against the manifest. See [library manifests](../library-manifest.md) and [giving a page the app's functions and views](../../how-to/app-functions-and-views.md).
