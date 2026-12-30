# How a page is drawn on Windows

This is a guide to the code in [`windows/renderer`](../windows/renderer) and [`windows/presenter`](../windows/presenter): what happens between a press and the pixels, why it is done that way, and where to look when it goes wrong. It assumes that you know XAML and Windows.UI.Composition, and nothing about Loom.

Where this page and the code differ, the code is right.

Three names come back all the time:

- **The engine** is the Rust side. It runs the page, lays it out, and answers through the C functions of [`loom.h`](../include/loom.h). It draws nothing.
- **The renderer** is C++. It turns the engine's list of items into visuals.
- **The presenter** is C++ too. It is the XAML element that owns one page, its renderer and its port of the engine, and passes input and time between them. The pages of a window share a root of the engine, and all windows of a thread a context.

## 1. The whole picture

The engine answers each update with a flat list of items in drawing order. An item has an id, a parent, a frame in its parent, a style, and what it holds: a text, an image, a path, a list, a control. With the list comes what changed since the last update. The renderer only looks at the changed and the removed items.

```mermaid
sequenceDiagram
    participant X as XAML event or C# call
    participant P as Presenter (UI thread)
    participant E as Engine (UI thread)
    participant R as Renderer (UI thread)
    participant D as Compositor
    X->>P: press, key, resize, refresh
    P->>E: loom_port_pointer, loom_port_key, ...
    E-->>P: wake, if the page has to change
    P->>P: hook CompositionTarget.Rendering
    Note over P: next Rendering
    P->>E: loom_root_update(time of the next frame)
    E-->>P: a frame with the items, changes, removed, next
    P->>R: Renderer::Apply
    R->>D: visuals, brushes, animations
    P->>X: unhook Rendering
    Note over D: animations and scrolling go on without the UI thread
```

**Threads.** All our code runs on the UI thread: the engine, layout, DirectWrite, Direct2D, the compositor calls and the trackers' callbacks. The compositor runs the animations, the scrolling and the sticky headers. The one other thread is a thread pool wait for a lost graphics device, and it only queues a call to the UI thread.

So a busy UI thread stops new rows, new states and the answer to a press. It doesn't stop a fling or an animation that has started.

**One frame.** `WindowPart::Wake` marks the window dirty, and `WindowPart::Plan` hooks `Rendering`, once for all its pages. `WindowPart::Frame` then does, in this order:

1. For each page, repeats a held scroll arrow, shows a tooltip that is due, and tells the engine where each list is now, with `loom_port_scrolled` (`Presenter::Before`).
2. Passes the engine's events on, to the app or to a list.
3. Calls `WindowPart::Update` if the window is dirty, or if the time the engine asked for has come.
4. Decides whether to stay hooked.

`WindowPart::Update` calls `loom_root_update` with the time at which the next frame will be on the screen, then `WindowRenderer::Keep` for the clock, then `Presenter::Applies` for each page. A page that nothing changed in, and that asked for nothing, does no work there (`m_due`). If the app gave new materials, or Windows turned transparency on or off, `Renderer::Materials` comes before all of them.

**Inside the engine.** While the engine asks the app something, it takes no other call. `ContextPart` knows when that is (`Inside`), and keeps what the app does then, in order (`ContextPart::Later`), until the engine is free (`ContextPart::Settle`). Only `measure` is different: the engine then takes calls about other ports. While an update is applied, it takes calls too, but a page isn't closed before the end of it (`ContextPart::Applying`).

**Events.** The app gets one event at a time. While its callback for an input runs a message loop, as a modal dialog does, the page goes on: its frames run and it takes input. The events of that time wait in the engine, and the app gets them in order once the callback returns. A list that the page scrolls and a combo box that it opens wait with them.

**Idle.** `Frame` stays hooked only while the page is dirty, a list moved in this frame, or something is due within 1/30 second. Otherwise it unhooks. If the engine wants to be called later (`next`, for a timer or a delay), a `DispatcherTimer` hooks it again just before. With nothing due, nothing of ours runs. An animation doesn't keep `Rendering` hooked: the engine isn't called again until something changes.

## 2. The files

The renderer, in `windows/renderer`. It knows nothing about XAML:

| File | What it owns |
| --- | --- |
| [`WindowRenderer`](../windows/renderer/WindowRenderer.cpp) | What the pages of a window share: the graphics device, the scale, the clock, and the brushes, surfaces and animation controllers with who uses them. |
| [`Renderer`](../windows/renderer/Renderer.cpp) | A page: a `Node` for each item, and what an update changes. It has its own tree, lists and focus ring, and what comes from its theme: the materials, the scroll bars and the controls. |
| [`Tree.cpp`](../windows/renderer/Tree.cpp) | The part of `Renderer` that makes, places and removes the visuals. |
| [`Paint.cpp`](../windows/renderer/Paint.cpp) | The part of `Renderer` that paints boxes, borders and shadows. |
| [`Brushes.cpp`](../windows/renderer/Brushes.cpp) | Colors, materials, gradients and images, and the part of `WindowRenderer` that shares their brushes and surfaces. |
| [`Ink.cpp`](../windows/renderer/Ink.cpp) | The part of `Renderer` that draws texts and paths: a text into a surface, a path as a shape. |
| [`Graphics.cpp`](../windows/renderer/Graphics.cpp) | `Graphics`, the Direct3D and Direct2D devices, made here or given by the app. |
| [`Dump.cpp`](../windows/renderer/Dump.cpp) | `Renderer::Dump`, the visual tree as text. |
| [`RendererParts.h`](../windows/renderer/RendererParts.h) | The helpers that several of these files share. |
| [`Play.cpp`](../windows/renderer/Play.cpp) | The part of `Renderer` that turns the engine's animations into the compositor's. |
| [`Clock`](../windows/renderer/Clock.cpp) | The window's clock on the compositor, and `ClockProbe`, which measures it. |
| [`Motion`](../windows/renderer/Motion.cpp) | Copies of the engine's animation tracks, and their values at a given time. |
| [`Engine.h`](../windows/renderer/Engine.h) | `Engine` owns a page's context, root, port and last frame, and `EnginePort` is a copyable handle to the port. Every C++ call on them goes through these two, those of the presenter too. In C# it is [`LoomEngineView.cs`](../windows/presenter/app/Loom/LoomEngineView.cs). |
| [`Items.h`](../windows/renderer/Items.h) | The items of a frame: the parent and the end of each, and the one that a change is about. |
| [`Style`](../windows/renderer/Style.cpp) | An item as the renderer keeps it (`Look`), and `NeedsVisual`. |
| [`Box`](../windows/renderer/Box.cpp) | The outlines of boxes and borders. |
| [`Content`](../windows/renderer/Content.cpp) | Images and paths. |
| [`Text`](../windows/renderer/Text.cpp) | `Texts`: measuring, hit testing and drawing with DirectWrite. |
| [`Scroll`](../windows/renderer/Scroll.cpp) | `Scroller`: the trackers of one list. |
| [`Bar`](../windows/renderer/Bar.cpp) | The scroll bar of one list. |
| [`Pointer`](../windows/renderer/Pointer.cpp) | `Pointers`: who gets a press, the bar, a list, a control or the page. |
| [`Keyboard`](../windows/renderer/Keyboard.cpp) | Names of keys, and who has the keyboard. |
| [`Ring`](../windows/renderer/Ring.cpp) | The focus ring. |
| [`Dust`](../windows/renderer/Dust.cpp) | The dust over a spoiler. |
| [`Controls`](../windows/renderer/Controls.cpp) | The drawn controls. |
| [`UIFlavor.h`](../windows/renderer/UIFlavor.h) | The names that differ between `Windows.UI` and `Microsoft.UI`. With `WINUI3` defined, the same sources build for WinUI 3. Without it they build for Windows' own compositor, which the drawing tests, `loom-window` and `loom-cost` use. |

The pages of a window share one `WindowRenderer`. The surface of a text is kept under the id of its item, which no other page of the same context has.

The presenter, in `windows/presenter`:

| File | What it owns |
| --- | --- |
| [`ContextPart`](../windows/presenter/ContextPart.cpp) | What the windows of a thread share: the engine's context, the app's functions, the texts, the glyphs, the events, and the calls that wait for the engine. |
| [`WindowPart`](../windows/presenter/WindowPart.cpp) | What the pages of a window share: the engine's root and its settings, the frames and the update, and the `WindowRenderer`. |
| [`Presenter`](../windows/presenter/Presenter.cpp) | One page in XAML: size, input, focus, theme, tooltip. |
| [`Element.cpp`](../windows/presenter/Element.cpp) | The XAML `Panel`, its automation peer, and the exported C functions. |
| [`Overlay`](../windows/presenter/Overlay.cpp) | Where XAML elements go over the page. |
| [`Places`](../windows/presenter/Places.cpp) | Where an element is in its window, what above it clips, and putting it above another. |
| [`Contents`](../windows/presenter/Contents.cpp) | The elements and visuals that the app puts in a page. |
| [`Fields`](../windows/presenter/Fields.cpp) | The text fields, which are XAML's. |
| [`Speech`](../windows/presenter/Speech.cpp) | The page as UI Automation sees it: a peer for each entry of `spoken`, the events, and the menu of actions. |
| [`Devices`](../windows/presenter/Devices.cpp) | The graphics device that all pages of a thread share. |
| [`loom_presenter.h`](../windows/presenter/loom_presenter.h) | The C interface. |
| [`app`](../windows/presenter/app) | The C# test app. `Loom/` holds the wrappers an app would use. |

In a Debug build the test app shows a page as it is edited: [`LoomReload.cs`](../windows/presenter/app/Loom/LoomReload.cs) watches the `.loom` files and reloads the open views.

Around them: [`windows/harness`](../windows/harness) opens a page without XAML, in a plain window or a WinUI island, and measures. `windows/reference` draws the same items with Direct2D alone, and [`windows/tests`](../windows/tests) compares the two.

## 3. The visual tree

**Which items get a visual.** `NeedsVisual` decides. A group that only positions its children gets none: its children go into the nearest ancestor that has a visual, and its offset is added to theirs (`HostOf`, `BaseX`). When such a group later needs a visual, for example because it fades, the visual is made and the children move into it.

**What an item is made of.** `FormOf` picks one of three forms, and some kinds add to them:

| Item | Visuals |
| --- | --- |
| Most items | One `SpriteVisual`. |
| Clips and has a shadow | The sprite, and a `ContainerVisual` inside it (`inner`) that has the clip. A clip on the sprite would cut off its own shadow. |
| Blurred | A `LayerVisual` with a blur effect, with the sprite and `inner` inside it, larger by three times the blur on each side. |
| A list | Also an area, which takes the touch, and a content container, which moves. See [Scrolling](#6-scrolling). |
| Sticky or lifted | A container around all of it (`pin`), which a compositor expression moves. |
| A control | The container of its `ControlPicture`. |

What the item itself draws goes at the bottom of its sprite (`AddDecoration`). Its children go above.

**How a box is drawn.** `PlanOf` works out what the item needs, and `Paint` makes it:

- A plain rectangle is the sprite's own color brush.
- With corners or a border, it is one `ShapeVisual` with a fill and a stroke (`DecorateBox`). There is no surface of our pixels. Four corners with different radii, or four border widths, need a path geometry instead of a rounded rectangle. A dashed border is a stroke along its middle, always a path geometry, so its dashes start where the reference's do: after the top-left corner, going clockwise.
- A shadow is a `DropShadow`, and a clip is a `CompositionGeometricClip`. A shadow is drawn only outside its item, as WinUI's `ThemeShadow` and CSS do. That is this renderer's choice and no rule of the engine. An opaque item covers what is under it, so its shadow stays on its own sprite; any other has it on one more sprite, clipped to what is outside the item (`Look::Solid`). While an animation fades a shadow out, the item keeps it with an opacity of 0, so the cut stays until the end; then the engine reports the item without it.
- An image is a surface brush, and a path is a shape.
- Scale, rotation and tilt are one `TransformMatrix`, worked out about the item's anchor. `Scale` and `RotationAngle` aren't used.

**How an update is applied.** `Renderer::Apply`:

1. Copies the changed items into their nodes.
2. Frees the removed ones (`Erase`).
3. Makes or drops visuals where an item's form changed.
4. Puts the children of the touched visuals in order (`Place`). It finds the longest run of children that are already in order, and moves only the others.
5. Writes position, size, opacity and matrix (`Write`), paints (`Paint`), and starts the animations (`Bind`).
6. Puts sticky and lifted items and the focus ring in place.

`Paint` compares the new plan with the old one and does nothing if they are equal. If they differ, it drops everything the item drew and paints it again. So the unit of work is one item. Moving a row repaints nothing.

**What is shared.** All of these are counted, and freed with their last user, per page:

| Shared | By |
| --- | --- |
| Color brushes | color (`TakeColor`) |
| Image surfaces | image name |
| Glyph surfaces | image name |
| Image brushes | image, fit and tint |
| Gradients | their stops and size |
| Blur effect factories | amount |
| Progress expressions | their text; the parameters are set before each start |
| Animation controllers | start, duration, repeats and direction |

A text's surface is its own. So is the brush of a color that is animating.

The figures are from 14 December 2026, on Windows 11 x64 at 150%. 1,000 rows of three boxes have their first frame after 57 ms, against 349 ms for the same rows in XAML, and the process holds 22.2 MB for them against 86.8 MB. Drawing takes about 3 µs a visual. Sharing controllers took an arriving message from 4.8 ms of `Apply` to 1.4 ms.

`Renderer::Dump` prints the whole tree as text, with every object's name and its animations. Nothing in the presenter calls it, so call it from a debugger or add a line. The fuzz tests use it: after each change, the tree must equal the one that a new renderer builds.

### Materials

A theme color can name a material, such as an acrylic, and the engine gives each item whose background has that name the material with the color (`LoomStyle.material`). The renderer doesn't know what a material is. It takes a `MaterialTable`, from a name to a `Material` that says its shape, makes its brush and recolors one in place, and `Renderer::Materials` gives it a new one. A name with an entry is drawn with that brush in place of the color: on the item's own sprite when the box has no shape, and otherwise on a sprite clipped to the fill area, under the gradient and the border. Under an opaque border whose color doesn't animate, the sprite is clipped to the outer shape instead, and the border covers its edge: two antialiased edges on the same curve left a dark seam there. A shadow of an item whose material is on such a sprite comes from one more sprite right above it, clipped to what is outside the item: on the item's own sprite it would be behind the material, which would blur it and turn darker. A name without an entry draws its color, which is also what any other renderer draws.

There is one brush per name, counted in the page's `m_worn` under the name. A new entry of the same shape recolors that brush, so nothing is made and nothing is painted again, as long as the color of the name stays: a switch between light and dark changes that too, and paints the items of the name again; an entry of another shape makes one brush and puts it on every sprite that wore the old one; a name that gains or loses its entry paints only its own items again. A background that animates between a color and a material jumps, where XAML's `BrushTransition` would fade: into the material, the brush is there at once, and out of it the animation starts from the name's color. A page or a theme without materials makes nothing more than before.

The presenter's table is the acrylic and the blur of [Theme and tooltip](#theme-and-tooltip), in [`Materials.cpp`](../windows/presenter/Materials.cpp): one effect factory per shape and, for the acrylic, one noise surface, for each compositor. After a lost device only the noise is drawn again; the factories stay. While Windows says no to transparency, the table is empty and every item draws its color.

What it costs, counted by the test harness on 25 December 2026 on Windows 11 x64: a thousand rows of 300 by 20 points make 1,002 objects and 1,001 visuals when they are square and 4,002 and 2,001 when they are rounded, the same with an acrylic, a blur or a color. A rounded item with both a material and a shadow has one visual more, for the shadow. In each frame that changes behind an item, the backdrop is copied, blurred and blended again for it, in the same graph as XAML's brushes. A list of 300 rounded items of 200 by 30 points over a picture, about 75 of them on screen, took 50 to 55% of a processor while it scrolled with a blur, 53 to 59% with an acrylic, 61 to 65% as the same list in XAML, and 1% with a color. It drew 15 frames a second with the blur, 13 with the acrylic and in XAML, and 32 with the color; with about 25 items on screen, the blur drew 25. At rest, all of them took about nothing (Windows Sandbox, 25 December 2026, at 100%, on Intel UHD Graphics; the frames are from one run, on a computer that was also building).

What it looks like, in Windows Sandbox on 21 December 2026, Windows 11 x64 at 150% with the host's GPU: the test app's header equals XAML's own `AcrylicBrush` beside it within 2 for each channel, with Unigram's light and dark headers and with a blue test tint. Over the same colored rows, at three scroll positions, the header and a rounded panel with a shadow are within 2 of XAML's in each of 12 strips from top to bottom, and within 0.2 in the pictures of the run (23 December 2026, at 100%). The blur passes the same checks against a XAML brush with its effects, with a light and a dark tint at a saturation of 1.7, at 100% and at 150% (25 December 2026). One brush on several sprites blurs what is behind each of them. Under a faded ancestor the material fades with it. Inside a blurred item's `LayerVisual` it still sees everything behind the layer, and is blurred with the layer. Without a GPU (WARP) the compositor says effects are not fast, so the presenter draws the fallback, as XAML does.

The drawing tests give the harness test materials of their own, a plain blur and a tint with no noise, and the [reference](../windows/reference/Reference.cpp) draws them: it draws the page again up to the item, crops that to the item's box, mirrors its edges, blurs it and puts the tint over it. The compositor blurs a backdrop in points, scaled with the page, not in pixels. The pages in `tests/drawing/materials` are a bar over stripes, rounded corners, borders with the material inside, a material under opacity, a sticky header over a scrolled list, a material inside a material, and materials with shadows. At the four scales the compositor is within 8 of the reference, compared within a pixel as the other pages are: up to 8 along a bar's top and bottom edges, where the compositor's rows are flatter, and up to 4 elsewhere (22 December 2026, Windows 11 x64). Without a graphics card, 12 are allowed, as for the edges. Without the material, the same pages match their fallback within 2. The reference draws the fallback for a material on a tilted item. The presenter's own acrylic and blur have no reference: the reference blurs exactly, and Windows' fast blur of 30 points, which XAML's brushes use too, doesn't. `windows/tests/materials.rs` compiles `Materials.cpp` into the harness, draws both, and checks that they and the acrylic's noise are the same after a lost device. It also checks the recipes: the acrylic and the blur over plain colors against numbers worked out by hand, and over a black and a white half against a Gaussian of 30 points. Over stripes, the blur with a tint and a saturation must be within 2 of the plain blur's picture put through its recipe. With `lum` = 0.3 r + 0.59 g + 0.11 b, the luminosity color at its opacity gives what is behind its own `lum`, the tint at its opacity then takes the `lum` of that, and the noise, 128 on average, is 2% of the result. Over the test app's window, the numbers are within 0.3 of what XAML's `AcrylicBrush` drew there (23 December 2026).

## 4. Text

**Measuring.** The engine asks for the size of each text while it lays out (`Texts::Measure`). Each text gets one `IDWriteTextLayout`, kept for up to four widths. A text that isn't cut also answers for narrower widths that it still fits, and one on a single line for every wider width. The engine says when a text is gone (`Texts::Forget`). Faces are chosen as XAML chooses them.

A new line takes 9.3 µs to measure and a paragraph of 300 characters 44 µs. Asking again takes 0.01 µs (15 December 2026, Windows 11 x64).

**Where the last line ends.** `line_end` is how far the last line reaches from the side where the item's direction starts, for something that is to stand beside it, as a message's time does. `LineEndOf` in [`Text.cpp`](../windows/renderer/Text.cpp) works it out once for each layout. The end of one line is the text's width. DirectWrite's line metrics have no width, so with more lines it asks `HitTestTextRange` for the last one: without the spaces at its end, or all of it when it is cut, because the ellipsis comes after them. A line in the middle or at the other side has `INFINITY`, also when it is empty. That took 0.4 µs of the 55 µs of a new chat message, and 0.05 µs of the 25 µs of a new line (28 December 2026, Windows 11 x64, on a busy machine). Adding up the widths of the text's clusters took 2.5 µs for a message and 8.7 µs for a paragraph. What `measure` answers for controls, images and fields has 0 lines, so it counts as full. The engine doesn't read the value yet.

**What is cut away.** DirectWrite cuts a text at its end. For the start and the middle, `Texts::Make` searches how much has to go and puts an ellipsis there. A run that is cut away as a whole leaves nothing: its image isn't drawn, and the ellipsis isn't its link, underlined or hidden as its spoiler. At the start and in the middle, a run that is cut in part keeps the ellipsis. When the cut falls exactly between runs, the ellipsis belongs to none, and has the font and color of the text's first run.

**Which side, and which way.** Each text has its own direction, `LoomText.right_to_left`. A text reads as a whole in the direction of its first letter that has one, and without such a letter in its own. An emoji is no such letter, as in Unicode, but a flag is one from left to right. `LOOM_ALIGN_START` is the left of a text from left to right and the right of one from right to left, for every line, whatever it says: an Arabic text in a page from left to right stands on the left, as in a XAML `TextBlock` with the default `TextAlignment`. `LOOM_ALIGN_NATURAL` puts each text on the side of its first letter, as `DetectFromContent` does. `OnTheRight` in [`Text.cpp`](../windows/renderer/Text.cpp) decides both the side and DirectWrite's alignment.

**Fonts.** A family is a name, or several with commas between them, as in XAML: the first is used, and the others give the characters it doesn't have. Each name is looked for in the app's own files first, and then in Windows. The app gives its files before its first page, with `loom_presenter_fonts`, and `Fonts::Use` keeps them for the whole process.

- With `apple.ttf` among the files, "Segoe UI Emoji" is that font. But in a text in "Segoe UI" the emoji still come from Windows, so the family must name both.
- The files must be in the app's own folder, because a text field is a XAML control, and gets the same font as `ms-appx:///<file>#<name>` (`Texts::XamlFamilyOf`).
- Pages that are open keep the files they started with, until the app says with another `assets` in `loom_presenter_surroundings` that they are others. Every text is then measured and drawn again, every image asked for again, and a XAML text field takes its font anew.

**The text size.** Windows has a setting that makes text larger, up to 225%. `TextPoints` has XAML's formula: small text grows more than large text, so at 150% a text of 14 points is drawn at 19.4, and one of 24 at 28.7. `Texts` uses it to measure and to draw, so the engine and the page still say 14. The engine gets the setting as `text_scale` in the environment, and measures every text again when it changes. An image in the line and the line height grow as much as the text around them. XAML leaves the line height as it is, and large lines then overlap.

**The language.** DirectWrite gets a locale with each text, and picks shapes and fonts by it: the same Chinese character looks different in Japanese, and with English alone Windows takes a Japanese font for it. `Locales` reads the languages that the user added in Windows, once for the process: the first, and the first that is Chinese, Japanese or Korean.

- **Most users have no such language, or have it first.** Every text then takes the first language, and no text is looked at.
- **Otherwise** a text with a letter of these languages takes that language, and any other text the first. `HasEasternLetters` looks once for each layout that is built, and stops at the first such letter.

The renderer doesn't read the text's own `language`, which the engine gives for other renderers.

**Drawing.** `Renderer::PaintText` and `Renderer::Ink` draw the text into a surface of its own, as large as the ink and not as the frame. It is in device pixels, at the view's scale times the text's own scale, so a text with a scale of 2 is sharp. A text whose parent is scaled is stretched instead.

**Coverage and color.** There are two kinds of surface:

- **Coverage**, 8 bits a pixel, when the whole text has one color and has no color emoji and no images in the line. The surface holds how much of each pixel the text covers, and a mask brush gives it the color. This takes a quarter of the memory of a color surface. On 1,000 rows of text the process's GPU memory was 24.7 MB against 57.8 MB (15 December 2026, at 150%).
- **Color**, 32 bits a pixel, for the others.

Anti-aliasing is grayscale. Direct2D adjusts the coverage to the brightness of the color, so the coverage is drawn with the text's own color. That is why a new color draws the surface again (`Paint` sees a different plan), and not only the brush. While a color animates, only the brush changes.

**Spoilers.** A spoiler run is drawn with a transparent brush, so its glyphs leave nothing in either kind of surface. Over each of its lines (`Texts::Spoilers`) `Renderer::Sprinkle` puts a `Dust`: a sprite of its own surface, with dots in the run's color that the CPU draws as Unigram's XAML text draws them, at the device scale. The presenter's 30 fps timer calls `Renderer::Shake` while one is on screen (`Renderer::Shows`, which follows the lists' scrolling), and stops when none is. After a lost device the renderer tells the presenter through `Renderer::Recovers` that there are dots again.

**When surfaces are drawn again.** `Renderer::Repaint` draws all of them again after a new scale, a new text size or a new graphics device. Nothing has to be read back, because the node keeps the text.

## 5. Animations

There are two kinds, and they use different clocks:

| | The page's animations | What a control, a bar or a list starts itself |
| --- | --- | --- |
| Started by | The engine, in an update | The renderer, for a hover, a press, the bar |
| Code | `Renderer::Bind` in `Play.cpp` | `Controls.cpp`, `Bar.cpp`, `Scroller::Go` |
| Timed by | The window's clock | The compositor, from the frame in which it starts |
| If the UI thread is late | Starts in the middle, where it should be | Starts late, and plays in full |

### From the engine to the compositor

The engine doesn't send a value for each frame. It sends the item's final value, and beside it **tracks**. A track says: this property, from this time, for this long, through these key values, with this curve between them. From there the engine is not involved: it isn't called while the animation plays, nor when it ends.

`Renderer::Bind` turns the tracks of one item into compositor animations:

- **One track on a property** animates the visual's property directly: `Offset.X`, `Size.Y`, `Opacity`.
- **Several tracks on the same property** can't each animate it, for example an offset from a style and a move from a new layout. Their values go into a `CompositionPropertySet` of the item, and one expression adds them up (`Express`).
- **Scale, rotation and tilt** always go through that property set, and an expression builds the whole `TransformMatrix`. The order of scale and rotation about a moving anchor can't be had from the separate properties.
- **Colors, corners, border width, shadow, gradient and the ends of a stroke** animate the brush or the geometry of that item (`Renderer::BindLooks`). When the size moves, the shapes and the clip of the box move with it.
- **A width in a parent from right to left** animates the item's left edge as well, since its right edge stays. A text, a path, a control and the app's content have a place in the item that is counted from the left, so `Renderer::Hang` counts it from the right for as long as the tracks are bound, with `RelativeOffsetAdjustment`. A list is left out. So is a picture that `.mirrored()` turns over: it is mirrored across the width as it moves, and stays on the right by that. A text field over the page does the same as its item, in `Overlay::Trail`.

A moving frame is a difference: the value of the track is added to the item's final frame. So the resting value is always the one the engine laid out.

**Changing an animation.** When an item with animations changes, `Renderer::Loosen` stops all of them and writes the resting values, and `Bind` starts them all again. Nothing jumps, because the position comes from the clock and not from when the animation was started. All of it happens in one turn of the UI thread, so the compositor never shows what is in between. When the engine interrupts a move, it makes the new track start from where the item is.

### Key frames

`Renderer::Drive` makes a `ScalarKeyFrameAnimation` for all curves but a lone spring. Two things in it look odd:

- **Its duration is 1,000 seconds.** The number doesn't matter. The animation's `AnimationController` is paused, and its `Progress` is an expression of the window's clock (`WindowRenderer::Progress`). The track's start, duration, repeats and direction are in that expression.
- **The keys end just before 1, and one more key sits at 1** with the item's own value. Progress 1 means that the track is over, so the item rests on exactly the value the engine gave. A leaving item is the exception: its key at 1 holds where its track ends, so it stays faded out or slid away until the engine's next update removes it. That update comes a frame or more after the compositor reaches 1, and the item would otherwise show again for that frame. The reference does the same.

Animations with the same start, duration, repeats and direction share one controller (`WindowRenderer::Control`). In a list where 20 rows move at once, that is one progress expression and not 20. `CreateAnimationController` needs Windows build 20348. Before it, each animation has its own.

The controller must be paused after its first animation is on it. One that was paused before plays on its own clock.

### Springs

A track that is one spring between two values is no key frame animation. `Renderer::DriveSpring` writes the formula of the spring as an expression on the property itself, with a cosine and a power of e. There are two reasons:

- **Keys for a lively spring cost more.** 1,000 springs took the UI thread 28 to 41 ms to start and 2.2 to 2.5 MB as expressions. As 1,024 keys each, they took 405 to 415 ms and 337 MB.
- **An expression is exact in every frame**, also after the compositor drops one.

A spring between several keys, or on a color, is sampled into keys, with as many as the error allows (`SpringSteps`).

### The clock

The engine's times are seconds of `QueryPerformanceCounter`. The compositor has its own time, and the two differ:

- The compositor's time moves by a fixed amount per refresh. At 240 Hz it was measured 4% slow against real time.
- `StartAnimation` doesn't say in which frame the animation will begin.
- Key frame times are whole milliseconds.

With ordinary animations, two items started in two updates would drift apart, and the engine would be wrong about where an item is when it is pressed or interrupted.

So each window part has one `Clock`, a property set that all animations of its pages read. `t` is an animation that counts up on the compositor, and is never stopped. `k` and `c` map it to the engine's seconds: `t * k + c`. The engine's start time goes into the expression as it is. If an update is late by two frames, the animation shows in its first frame what it should show at that moment.

**Which time the engine gets.** `Clock::NextFrame` reads DirectComposition's frame statistics and returns when the next frame will be on the screen. `WindowPart::Update` gives that to the engine, so an animation that starts in this update is at its first value in the first frame that shows it. While nothing moves, the statistics stand still. `NextFrame` then counts on by whole refreshes until it is past the present. The engine also gets the time of day at that moment, from `Clock::Utc`.

**How `k` and `c` are found.** Nothing in the API says which value `t` had in which frame, so `Clock::Anchor` measures it:

1. A `ClockProbe` is an `InteractionTracker` whose position follows `t` and a number called `mark`. A tracker is the way to hear back from the compositor: it reports the values it used.
2. The clock writes a new `mark` and remembers which frame was being made. When the tracker reports that number, it also reports `t` in that frame.
3. After five marks, `Clock::Finish` has the step of `t` per frame, and the frame in which `t` was 0. It takes the median of both, so one late frame does no harm, and closes the tracker.
4. `Clock::Refine` sets `k` to the display's refresh period divided by that step, and `c` so that `t * k + c` is the time at which the current frame is shown. `Clock::RefreshPeriod` averages DWM's own count over many refreshes.

**The lead.** The compositor reads a controller's `Progress` one frame late. So `Progress` uses `t * k + c + d`, with `d` one refresh (`Clock::Ahead`). A spring's expression is on the property itself and isn't late, so it uses the plain time (`Clock::Time`).

**When it is corrected.** Only in an update, by `WindowRenderer::Keep`, which calls `Clock::Keep`:

- **Measured again** if it was never measured, or a second after the last time. A page that plays one long animation without updates isn't corrected meanwhile.
- **Started from 0 again** in the first update after 64 seconds. The compositor's numbers are 32 bit floats, which get coarse as they grow. All animated items are then started again against the new origin (`Renderer::Rebind`).

Until the first measurement ends, a few frames after the page opens, the clock runs with `k` 1 and `c` 0.

**How good it is.** On a 240 Hz display, every frame of a move matched the engine's own values within 0.0004 point, and the marks were within 0.06 ms of their frame's time. When the compositor drops a frame, key frames show the position of one refresh after the last frame, and are right again in the next one. Springs stay exact. Under load the marks were half a refresh off.

`WindowRenderer::Freeze` stops the clock and sets `t` by hand. That is how the drawing tests look at an animation at an exact moment.

### Animations that a path needs

A box with four different corner radii, a border of different widths or a dashed border is a path. When its size or corners move, `Renderer::DrivePath` makes 8 to 64 whole paths and a `PathKeyFrameAnimation` over them. Each of these leaves about 10 KB in DWM, which is not given back, not even when the process ends. A frame that only changes its place animates none of them, although the engine sends its size along. A box whose corners are the same moves a rounded rectangle and doesn't leak.

The clip around the shadow of an item that isn't opaque is a path as well, also when its corners are the same. When the size or the corners of such an item move, the clip is animated and leaks. A border whose width moves doesn't animate it.

A lifted row is the exception: it takes its final corners at once, because a lift paints the row again at every pointer move. The edge of the cut is a little off at the corners until the lift ends. Only a row whose size moves in the hand animates the clip, and one whose corners change at the drop animates it once. A row with a material is painted as before: in a card with round corners it animates the clip again at each pointer move while its corners go to 0, about 10 times in a lift.

### What the controls start themselves

A hover or a press isn't the engine's business, so there is no track for it. The controls start ordinary animations with the times and curves of WinUI's styles:

- `ControlPicture::Grip` grows and shrinks the knob of a switch and the dot of a slider.
- `ControlPicture::Slide` moves a switch or the segments' mark to a new value, in 0.367 s.
- The spinner has three endless animations, of 2 seconds each.

When the **page** animates a control's value, for example a progress bar in `withAnimation`, that is a track like any other. `Renderer::DriveControl` plays it on the window's clock. `Renderer::Loosen` then calls `ControlPicture::Rest`, so that a slide of the control's own doesn't go on under it. A check box, a radio button and a combo box have no part that slides, so the track moves nothing in them and `Loosen` leaves them alone: a check mark draws itself in its own time inside `withAnimation` too.

## 6. Scrolling

`Scroller` is one list. The engine gives it a range, `min` to `max`, and lays the rows out as if the list were scrolled to 0. The content visual's `Offset` follows the trackers by an expression (`Scroller::Follow`), so the compositor scrolls alone. A list that fits has no tracker.

**Why two trackers.** One takes the fingers and the touchpad, the other the mouse wheel. An `InteractionTracker` always goes 32 points for a notch, and a `ScrollViewer` 15% of its height. The second tracker counts only notches, and the expression scales it: the position is `touch + wheel * step` (`Scroller::Step`). The wheel's tracker is made the first time a mouse is over the list (`Scroller::TakeWheel`), but not for a pen: a new input source under a pen that is down takes the pen away, and a tap of more than about 50 ms was lost.

**Touch.** The area's `VisualInteractionSource` gets the finger only when the presenter hands it over with `TryRedirectForManipulation`. A finger is handed over on the press, after the engine has seen it. The wheel and the touchpad go to the trackers directly, and the page never sees them in the presenter.

**The ends.** They bounce as a `ScrollViewer`'s do, up to a tenth of the height, if the page allows it. The expression does it, not the tracker. A fling rests on a whole pixel, or on a page of a pager (`Scroller::Rests`). After the wheel, `Scroller::Align` moves the list to a whole pixel.

**Rows.** The engine keeps rows ready around what is seen. This is how it knows where to:

1. A tracker reports a new position, or where a fling will rest. `Scroller::Tell` hooks `Rendering`.
2. In the next frame the engine gets both in `loom_port_scrolled`, and builds rows for where the list is and where it is going.

The report is 2 to 3 frames old when it comes. Flings of up to 15,000 points a second never passed the ready rows on a free UI thread. If the UI thread stops for 50 ms again and again, a fling of 8,000 points a second shows an empty part (figures, 16 December 2026, 240 Hz).

**Jumps and moves.** `Scroller::Jump` puts the list somewhere. `Scroller::Go` is the page's own scroll: it animates at most one screen, and jumps first if the place is further. Each request to a tracker has an id, and what the tracker reports names the last one it took. `Entered` drops what comes from before the last request, and `Moved` only what comes from before the last jump, since that would undo the jump. A place from before a glide or a halt still counts: if the new animation changes nothing, as a halt doesn't on a list that stands on a whole pixel, no other report comes. When a jump and an animation reach the compositor in one frame, it names the animation once and then reports its places with the id 0, as it does for a finger. So the first report from the jump on, of whatever kind, ends the dropping.

**Sticky headers.** `Renderer::Stick` puts an expression on the header's `pin`, which reads the content's offset. The header stays and is pushed away by the compositor, with no update.

**A dragged row.** `Renderer::Lift` does the same for the items with a `lift`: their `pin` holds them where the engine says, and the content's offset is taken away, so they stay under the pointer while the list scrolls. `Collect` puts them after their siblings, sticky headers included, and keeps a dropped row there while it is marked `LOOM_IS_LANDING`. The presenter gives the engine Windows' drag distance, `SM_CXDRAG` and `SM_CYDRAG` at 96 DPI, when the app's theme leaves it 0. Windows has no setting for how long a press must be held, so `hold_time` stays the engine's unless the app gives one.

**Gliding.** While a row is held near the end of a list, the engine sends `LOOM_EVENT_GLIDE` with a speed. `Scroller::Glide` moves the list at that speed to `until`, where the end of the list, or its start, comes into sight, and not to the end of what scrolls. The compositor scrolls, and the engine hears of it only through the scroll reports, as after a fling: it builds rows as they come and moves the slot, 2 to 3 frames late. When the list gets longer or shorter, `until` changes, and the engine sends another glide. One expression runs on the tracker for the whole glide. In each frame it goes on from its own last place by the speed times the seconds since then, so a late frame loses nothing. `ticks`, an animation in the tracker's properties, counts the compositor's seconds from the glide's start. The Z of the position keeps the tick of the last place, and the axis that doesn't scroll keeps what the rounding to 32 bits took off, or a glide far down a list and slower than one step of its place in a frame would stand still. A new speed or a new end only writes the property `glide`; an animation that replaces another would lose a part of a frame each time, and a hand that moves on sends a new speed every few milliseconds. An expression never ends by itself, so the first report from `until` ends it. A list whose height changes moves by what the wheel's part has grown or shrunk (`Shift`), and that ends the expression too. Without a wheel's part there is nothing to shift, and the glide goes on. With one, the next `Glide` begins a new expression, so a list whose height changes in every frame hardly glides after a notch. On 29 December 2026, on an i9-13950HX with a 240 Hz screen, a hand that moved back and forth between 20 and 24 points from the end got 611 to 664 points a second with 1 to 10 refreshes a frame, where the speeds of the two places are 586 and 709. With an animation for each change it was 647 to 669 with one refresh a frame, and 340 to 396 with four. A jump, a page's scroll or a fling ends a glide, and once the list rests the engine sends another if the row is still held near an end. A wheel notch doesn't end it: it plays to its end besides, also while the hand moves on, and the list can then rest that much past `until`. A glide, like a fling or a page's scroll stopped by a press, stops with `Scroller::Halt`: a 1 ms animation to where the list is by then, on a whole pixel. Only the compositor can round that place, since the app hears of it 2 to 3 frames late. On 22 December 2026, at 60 Hz on the laptop, `loom-cost autoscroll`, still with an animation for each change, measured a held row gliding 1,453 points a second through 1,000 text rows at 29.0 ms a second of the UI thread, 265 µs an update, against 21.5 ms and 188 µs for the same glide with no row held: the difference is the slot following the list.

**Bars.** `Bar` draws WinUI's scroll bar, and is made when it first shows. The thumb follows the content by expressions. The times to widen and to hide are at the top of `Bar.cpp`. A page's own inner lists get bars in the same way. In a list from right to left the bar down the side is on the left, as a `ScrollViewer`'s is, and the pointer finds it there (`BarFrame::left`).

## 7. Input

`Presenter::Pointed` makes a `LoomPointer` of each XAML pointer event, and `Pointers::Take` decides who gets it. In this order:

1. **The bar that is held**, until it is let go.
2. **The bar under the mouse.** The page is told that the pointer left.
3. **A moving list.** A press on a list that still has 4 points or more to go stops it, and the page never hears of the press (`Pointers::Stop`).
4. **The page**, with `loom_port_pointer`. The engine finds the item, and knows about scrolling, transforms and running animations.

The engine's answer has flags. `USED` marks the XAML event handled. `FOCUSES` means that the page should take the keyboard: it comes on the press of the mouse or a pen, and for a finger on the tap, or when it drags a control. A finger that scrolls or holds never has it, so a field that is being edited keeps the keyboard and the touch keyboard stays. `Presenter::Point` then gives `m_keys` XAML's focus, and if they have it then, tells the engine with `LOOM_FOCUS_PRESSED`, which moves the page's focus to what was pressed. A combo box opens its titles only after that (`m_opens`), so that they have the keyboard last. If an app's `GettingFocus` cancels that or sends the focus elsewhere, the page's focus doesn't move. `KEEPS`, `KEEPS_ACROSS` and `KEEPS_DOWN` mean that the page wants the finger itself, for both directions or one.

**A finger can press and scroll, and so can a pen.** On its press, the page gets the press, and `Pointers::Scroll` also hands the finger to the innermost list of each direction, unless a flag keeps it. If the finger moves, the tracker takes over, XAML raises `PointerCaptureLost`, and the page gets a cancel instead of a release. So no button is clicked by a scroll. The mouse and the button of a pen scroll nothing. The list also takes them from an element of the app's that is dragged down, such as a vertical slider or a drawing, where XAML's `ScrollViewer` leaves the finger to the element.

**A list lets go of a finger that the page keeps.** While an update has `keeps_pointer`, because a row has been lifted or a menu opened by a hold, every list that got that finger lets go of it (`Pointers::Keeps`, `Scroller::LetGo`): its source is turned off and taken out of the tracker. When the finger is up or cancelled, the list takes both back (`Scroller::Take`). It needs both, as runs with injected touches in Windows Sandbox showed on 25 December 2026. With the source only turned off, the tracker can go on counting the list as held, a pen's from the start and a finger's after about half a second, and then it ignores the glide at the end of the list. With the source only taken out, the finger is lost as soon as it moves. Capturing the pointer at the hold doesn't keep it either. Every pointer is captured at its press, though, so a row can be carried out of the page and back. The mouse and a pen are let go at the release: XAML keeps a pen's capture until the pen leaves the range of the screen, and no other element could be pressed until then. They are also let go when the page is closed or leaves the window while they are down. XAML doesn't end the capture of an element that leaves during a frame, and without a scrolling list under the pen nothing else does: the next press would go to the page that is gone. A `ScrollViewer` around the page would still take the finger as soon as it moves, so the presenter calls `CancelDirectManipulations` at the hold. That does nothing at the press yet, so a `ScrollViewer` that can scroll still takes a finger from a `.moveHandle()` and from a view with `.onDrag`.

After 0.45 s the source is only turned off, because XAML's own hold begins at 0.5 s, and if the source goes after that, the next press can reach XAML half a second late, as a move without a press. The list then doesn't glide at its end. That happens when the app's thread is busy at the hold, or when the app sets a longer `hold_time`, so keep it at 0.4 s or less; 0 is the engine's 0.35 s. It also happens when another finger has rested on the list for that long: the list goes by the finger that it has had longest.

XAML asks for a context menu after a hold too, about 0.5 s for a finger and 0.66 s for a pen. While the page keeps the finger, the presenter marks `ContextRequested` as handled, so that the app doesn't open a menu of its own besides. The keyboard's request has no position and isn't held back. A `ContextFlyout` on the page's own element opens all the same, since XAML opens it before any handler of that element runs, so set it on an element around the page. The app's menu also opens for a finger that rests on a `.moveHandle()` or on a view with `.onDrag`, because that drag hasn't begun yet.

**A short tap stays a tap when the app is busy.** If the app's thread was busy while a finger went down and up, the next frame can come before XAML has handed over the release, and the update would take the press for a hold. So the first frame after a press has lasted the hold time does nothing (`Pointers::Ripens`), and what waits comes first. With 0.8 s of work in the middle of a tap, 1 of 4 taps opened a menu before, and none of 16 after (Windows Sandbox on a laptop, 25 December 2026).

**While a finger holds a list, its tracker ignores requests.** `Scroller::Ignored` then goes back to the place the tracker reported last, so that the page doesn't take a jump for done that the screen never showed. The same goes for the shift that keeps a list in place when its height changes after the wheel was used. A glide is not sent at all, and the engine sends another once the list rests.

**The keyboard.** `NameOfKey` turns a virtual key into the engine's name for it, for example `return` or a letter of the layout. `Keyboard::Press` sends it. The engine moves the focus, and scrolls the list to it with an event. Escape after a click goes to the app: the engine clears only a focus that came by the keyboard. Up and Down that nothing else uses scroll by 0.15 of the visible height in 0.25 s, slowing down evenly, and a held key adds a step with each repeat. Those are a `ScrollViewer`'s numbers (Windows App SDK 2.7.0, heights of 600 and 300, Windows Sandbox, 24 December 2026). WinUI's source doesn't have them, as it hands the keys to DirectManipulation. At the end of the page they go back to XAML, which can scroll what is around the page.

**The ring.** The update says which item is focused. While the page has the keyboard (`Keyboard::Have`), `Renderer::Encircle` puts the ring around it, as XAML does only when the focus came by the keyboard: a press hides it, and a key the page uses or focus arriving by Tab shows it again (`Keyboard::Shows`). When code gives the page the focus, the last input decides, as in XAML: a ring after a key, none after a click. When the window becomes active again, XAML gives the focus once more, with no old element, and the ring stays as it was. So what was clicked has the focus and no ring, and the ring comes with the first key. It is one visual of its own, the topmost one in the innermost list's content. Its `ParentForTransform` is the focused item, so the compositor moves it with the item during a scroll or an animation.

## 8. The drawn controls

A switch, a check box, a radio button, a slider, a progress bar, a spinner, segments and a combo box are drawn with visuals by [`Controls.cpp`](../windows/renderer/Controls.cpp). They are not XAML controls, because XAML's leaked. After a page with them was opened 300 times, XAML's left 166 MB and the drawn ones 4 MB (Windows Sandbox, 16 December 2026).

- `ControlPicture` is one control: its visuals, its state, and where its value is drawn.
- `ControlKit` is what all the controls of a page share: brushes, geometries, the segments' titles.
- `ControlLook::Light` and `ControlLook::Dark` hold the colors of WinUI 2.7's styles, as numbers. The accent is the theme's color named `accent`, or the system's.

**Input.** The press goes to the page first. Then `Pointers::Grab` gives the control the pointer, and `Pointers::Hold` follows it. The control keeps a finger that moves across, and the list around it can still take one that moves down. A slider reports each new value. One with a step reports each new step, while its thumb follows the pointer between them (`ControlPicture::Drag`) and goes to its step on release (`Renderer::Drop`), at once, as WinUI's does. After a cancel, a slider goes back to the value it had before the press; WinUI's stays at the last step. A switch and segments report on release.

**Who owns the value.** The page does. The control shows the new value at once (`Renderer::Expect`) and tells the engine (`loom_port_changed`). After the next update, `ControlPicture::Settle` compares it with the page's value. If the page refused it, the control slides back. A thumb dragged between steps does so when it is let go. An animation of the value that plays then no longer moves it (`Renderer::Drop`): only a later one does.

**Keys** go to the engine, which changes the value itself: Space for a switch, the arrows, Home and End for a slider and segments. The renderer sees only the new value.

**A slider's ticks** are one path of small rectangles, one pixel wide, above and below the track (`ControlKit::TickMarks`), in the places and colors of WinUI's outside `TickBar`. WinUI's go on past the track when they would be less than a point apart; Loom's end where the thumb does. `ControlPicture::Retick` makes it only for a slider with `ticks`, and again when its width or range changes.

**Check boxes and radio buttons** are the page's `CheckBox` and `RadioButton`. Both are 20 by 20 points, with WinUI's shapes, colors and times: the check mark draws itself in 317 ms, and the dot grows to its size in 250 ms.

**A combo box** is drawn closed: its box, the chosen title and WinUI's chevron, which sinks 1.9 points in 150 ms while it is pressed and springs back in 317 ms. A click released on it, like `LOOM_EVENT_CHOOSE` from a key or a screen reader, asks the presenter to open its titles (`Pointers::Choosing`).

They follow the row they are in. The engine marks only the row as hovered, pressed or disabled, so `Renderer::FollowRows` hands a row's state on to the controls inside it, after an update that changed one. A press on one that only shows a value goes to the row too.

A screen reader hears them through the page's description, as [Screen readers](#screen-readers) says.

## 9. The presenter

### The elements

```
Panel (the element the app gets)
├── Border        m_page, holds the page's visual
├── Canvas        m_over, holds XAML elements over the page; only when it has one
└── UserControl   m_keys, holds the keyboard focus
```

The page is one container visual, set with `ElementCompositionPreview::SetElementChildVisual` on the `Border`. The `Border` and the `UserControl` let the pointer through, so all the input outside a text field goes to the panel, which has a transparent background for it. Its `FlowDirection` is always left to right, since the engine mirrors the page itself. What goes over the page has the direction of its own item.

### Text fields

`Presenter::Reach` notes which items are fields, and `Fields::Apply` makes, updates and removes a `TextBox` or a `PasswordBox` for each. The page draws the background, and the box is inside the item's padding, in `bounds`.

`Overlay::Place` puts the box over its item:

- **Its place** is set with `Canvas.Left` and `Canvas.Top`.
- **Its `FlowDirection`** is that of its item. XAML mirrors such an element after its own transform, and its clip with it, so `Overlay` turns the clip over and mirrors the transform twice.
- **When the item or something around it turns, moves or fades**, an expression gives the box the same transform and opacity on the compositor. At rest, `Rest` sets the box's `TransformMatrix` to another value and then to the identity. XAML ignores the identity, its default, on an element that never had another value, and the box would keep the last value of the expression.
- **In a list**, the box goes in a lane: a `Canvas` as large as the list, which clips, with another inside whose `Translation` follows the list's tracker. A third around them moves with the list. The clipping one can't, because its visual listens for the wheel, and XAML doesn't let an element be moved by its `TransformMatrix` once `GetElementVisual` has given its visual away. The list's input moves to the lane, so that the wheel and a finger scroll it from over a box.
- **A finger on a box in a list** would stay with the `ScrollViewer` inside the box: the compositor then ignores `TryRedirectForManipulation`, without an error, also when neither can scroll. WinUI's own `ScrollView` has the same fault. So `Fields::Lend` makes that viewer invisible to hits, and the press goes to the box itself. Two boxes keep theirs, and a list can't be scrolled from them: one of several lines whose text doesn't fit, and the focused one of a single line whose text doesn't fit, which a finger pans across. A finger's press also makes the focused box ask to be brought into view a moment later. While a finger scrolls the list, or the list glides on from it, the presenter ignores that, as XAML's `ScrollViewer` does.
- **While a list moves fast**, its lane takes no clicks, as the rows take none.

The box doesn't cut a text to the field's `limit`. It sends the engine the whole text, and `Fields::Sync` shows what the engine kept, with the next update or once a composition has ended. A `TextBox` that is already full refuses by itself what would make it longer.

A text typed into a field goes by its content, as in any XAML text box: Latin starts on the left and Arabic on the right, whatever the direction of the page.

All fields are above the whole page, whatever the order of the items.

### The app's own content

`Contents::Apply` runs before `Fields::Apply`, and asks the app's `make` for each `Surface`, `Port` and field it hasn't seen. `Contents` keeps what comes back:

- **A XAML element** goes into a `Canvas` of its own, and `Overlay::Place` puts that over the page, inside the item's padding. `Overlay` moves, fades and clips the `Canvas` and keeps clicks from it while the item leaves. The element itself only gets the size and the direction of its item, and `Canvas.Left` and `Canvas.Top` of 0. It needs the `Canvas` because XAML refuses to animate the `TransformMatrix` of an element once its visual or its `RenderTransform` is in use, with an `UnauthorizedAccessException`. An app may use them, and 5 of 54 WinUI controls do so by themselves: `AnimatedVisualPlayer`, `AnimatedIcon`, `RatingControl`, `ScrollPresenter` and `NavigationViewItem` (Windows App SDK 2.7.0, 25 December 2026).
- **A compositor visual** goes into the item's own visual, with `Renderer::Give`. If the renderer makes the item's visuals again, it moves the app's along.

A field the app has replaced is skipped by `Fields`.

What the app gets, for each item it made something for (`LoomPresenterApp`, or `ILoomContents` in C#):

| Call | When |
| --- | --- |
| `make` | The item is new. It returns a reference the presenter then owns, such as `LoomView.ToNative(visual)`, or null for nothing. |
| `change` | The item's name, size, color or something else about it has changed. It returns whether what the app made can show the item now. If it can't, after a change of the name, the app gets `drop` and then `make`, and there is an empty moment. |
| `playable` | The item has come on screen, or left it. It is for what moves by itself: an animated sticker or a video. |
| `drop` | The item is gone. A `playable` with `false` doesn't come first. In an update, every `drop` comes before any `make`, so the app may give a new item the element it gave one that is gone, as a page does after a reload that numbers its items again. |

`Contents::Watch` decides what is playable, after each update and in each frame in which a list moves. It compares the item's place with what its list shows, with what the list around that one shows, and with the page. An item becomes playable when any of it is on screen, and stops when it is half a screen away, at least 200 points, so that scrolling back and forth doesn't stop and start it. Nothing is playable while the page is outside a window.

- An inactive window, an open popup or another page over this one change nothing. Those are the app's to know.
- An item in a sticky header counts as on screen for as long as the header's section is.
- A page with an infinite height, in a `ScrollViewer` of the app's, is all on screen.

An element of the page gets its place and its size from the page. If the page gives it no size, the app is asked for one with `ILoomContents.Measure`, and says with `LoomView.SizeChanged` that it would give another one now. Two things to know about `Measure`:

- It comes before `Make`, so the element may not be in a window yet.
- It also comes for the page's own controls and fields. Answer `false` for those, and they keep their size.

The size is a `LoomTextSize`, as the engine asks for it. `new LoomTextSize(width, height)` is for an element without text: its `Lines` are 0. With `Lines` set, both baselines and `LineEnd` count too. The engine reads only the width and the height today.

For XAML, the whole panel is one Tab stop (`TabFocusNavigation` is `Once`). `Presenter::Typing` sets it to `Local` only for a Tab that stays inside one of the app's elements, and XAML moves the focus there.

### Size

- **With a finite size**, the page takes all of it. `Presenter::Arrange` passes the real size to the engine.
- **With an infinite size in one direction**, as in a `StackPanel` or a `ScrollViewer`, the page takes the size of its content there. `Presenter::Measure` asks the engine for it with `loom_port_measure`, which runs no update, so XAML may ask as often as it likes, also from inside another page's `measure`. The update comes at the end of the layout, in `LayoutUpdated`: `WindowPart::Laid` updates all pages of the window that were measured, so their items are in the same picture as their size. It does so at most 8 times between two frames; what changes after that is drawn in the next one, so a page that changes with its own size can't repeat without an end. If an update in a frame changes the content's size, `Applies` calls `InvalidateMeasure`, and the measure that follows takes the size from that update.
- **A list makes such a page at most as high as the window.** `Presenter::Fit` gives the size of the `XamlRoot` to `WindowPart::Limit` before it measures, and that goes into the root's settings as `largest`. XAML measures nothing again in a `StackPanel` when only the window's height changes, so the presenter asks for it, in the `EffectiveViewportChanged` that `TrackPlace` listens to. A page with a size of its own does none of this. An element inside a `ScrollViewer` doesn't listen, so there a list takes the window's new height with the next change of the page. `LoomPresenter.Largest` sets another limit for one element, and `largest` in the settings of `loom_presenter_window_create` one for a window.

A new `RasterizationScale` arrives through `XamlRoot.Changed`, and `WindowRenderer::Rescale` draws the surfaces again.

### Rendering

`WindowPart::Plan` hooks `Rendering` once for all pages of the window, and only if one of them is loaded and hasn't failed. `Stop` unhooks it. `Unloaded` cancels what is still pressed on its page, since no release will come, hides the port and keeps the page, and `Loaded` shows it again. The other pages go on, and the frames stop with the last one (`Rest`). If a fault in the engine stops the page, the presenter doesn't update it again until it is opened anew (`m_failed`), and the last picture stays. A fault that stops the root stops every page of the window. The next page that opens there gets a new root (`WindowPart::Renew`), and the others have to be opened anew too. The app gets `update_failed` with the status and the error, `OnUpdateFailed` in C#, also when the fault was in a call for a click or a key. It gets the same call with `LOOM_NOT_READY` when the page needs states that the app hasn't set. That page isn't over: it goes on by itself once the app has set them all.

### Focus

- **When a page opens.** `m_keys` is a tab stop from `Open` on, so an app that moves the focus once, when its new page is loaded, finds it there. The page's first item then takes the focus (`Presenter::Arrive`), as the first control of a XAML page does, unless the page has asked for another with `ui.focus`, or something in it has had the focus or been clicked before. The page doesn't scroll to it: XAML scrolls only to what the keyboard gives the focus. The engine asks for that scroll when the item isn't in view, so `Presenter::Events` drops it (`Stays`) and reports where the list is. A scroll that the page has already begun goes on. An app may hide its old page before that, and then XAML itself moves the focus to the next one, after a click with `Pointer`. The first item takes it then too. If the focus comes before the first update, `Presenter::DrawFirst` runs that update at once, and while the page has no size yet, the entry waits for its first frame. A page that comes back scrolled, by `loom_presenter_scroll_to`, stays where it is: the first item that is whole in view, that nothing covers and that Tab doesn't pass takes the focus. A focus that the presenter gives itself, such as after a drop-down list, changes no item (`m_taking`). Shift+Tab goes out before the page, as long as nothing in it has had the focus or been clicked: the engine would go to the last item. XAML raises `GotFocus` later than it moves the focus, so `Presenter::Pressed` asks `m_keys` itself (`IsHeld`). A page opened in place of one that had the focus has it too.
- **In by Tab.** `Presenter::Arriving` sees in `GettingFocus` that the focus comes from outside, and from which side. The engine then gives the focus to the first or the last item. On a page where Tab passes everything, XAML would still go into a marked field or into the app's own content, which are elements of its own. `Arriving` then brings the focus to `m_keys`, and `PassOn` moves it on to what comes after the page, or before it. A page that gets the focus from another one's `PassOn` takes it as from Tab. If nothing else in the window takes the focus, it stops at `m_keys`: each page passes it on only once for one press (`m_passed`). XAML refuses to bring the focus to `m_keys` when Tab goes around the window's edge, on a page with items too. It then goes into a field or into the app's own content (a `Surface` or `Port` with `.focusable()`), and `Edited` brings it from there to `m_keys`, with the side that it came from (`m_strays`).
- **Inside.** XAML sees one tab stop, `m_keys`. The engine moves the focus between the items.
- **Out.** When Tab leaves the last item, the key is left unhandled, and XAML moves on.
- **In a text field.** The box has XAML's focus, and `m_editing` is its item. `Presenter::Typing` gives each key to the page first, from `PreviewKeyDown`, with the field in `LoomKey.field`. `LoomKey.sends` says whether Return sends the field's text (`Fields::Sends`). It does, except when it is held and repeats, and with Shift or Alt in a field of several lines, where it adds a line. A field that the app makes itself (`make`) isn't in `Fields`, so there `sends` is always false. The box gets what the page leaves. Tab is the engine's, which says what is next with `LOOM_EVENT_FOCUS`.

From the first update on, `Presenter::Reach` keeps `m_keys` a tab stop only if some item of the page can take the focus and isn't marked `LOOM_TAB_PASSES`. Otherwise Tab would stop at a page with nothing in it. A press on a marked item leaves the keyboard where it was, and one on a marked field gives the field the focus. If the page has the focus already, it keeps it, with the keys that scroll it, and stops being a tab stop when the focus leaves, unless a popup is open: XAML gives the focus back after a menu or a dialog only to a tab stop. A tooltip doesn't count, since it never takes the focus. The tab stop then goes with the page's next change, or once Tab has passed.

### Icons

An `Image` asks the app about its name twice: `glyph` first, then `image`. A glyph is a text of the app's icon font, with the font's family and a size in points (`LoomGlyph`), and `LoomView.Glyph` answers it in C#. `ContextPart::GlyphOf` asks once for each name, and again after a page has opened. Without a frame, the image is the glyph's size.

`Renderer::DrawGlyph` draws it as text into a square coverage surface at the window's scale and at the size the image shows it, so a glyph in a larger or smaller frame stays sharp, and the image's brush colors it as it does an image of that shape. A glyph's surface is kept by its name, color and size, and a still frame of another size draws it again; while a frame's size animates, the brush stretches the one it has. A glyph in a text's line, as a span's `image`, is drawn in the run's color by `Texts::Draw`, in both renderers. Without `foreground` it takes the theme's `text`, which `Renderer::GlyphColor` holds, and a new theme paints it again. It is laid out larger at a larger text size and drawn back to its own size, so the user's text size doesn't change it; `.center` draws it as `.fit`, since it has no pixels of its own. The test harness answers `glyph-` and a code point in hex, such as `glyph-e003`, with that point of its own icon font.

### Theme and tooltip

`loom_presenter_environment` gives the page its colors and fonts. `Presenter::SurroundingsNow` adds to them what Windows says: animations off, the text size, and right to left from the parent, for a page whose environment doesn't say it. `Presenter::Dress` gives the renderer the rest: bars that never hide and the accent. Both run when the page opens, on `Loaded`, on a new environment, and when the text size changes. On `Loaded` the engine gets the environment only if something in it differs, so a page that comes back isn't laid out again. A window's first page gives its environment to the root before its port is made (`WindowPart::Surround`), since the page asks all of the app's functions again with each environment that it gets. A page that opens beside it with an equal one gets none of its own. Any other gets its own right after its port is made, keeps one of its own until it closes, and asks the functions twice as it opens. A color or a font that its own doesn't name is the root's.

`loom_presenter_window_theme` gives all pages of a window their colors, fonts and materials. It is kept in `WindowPart`, with or without a page, and is the root's environment from the first page on, so a page without a theme of its own asks the app's functions once as it opens. What a page gets with `loom_presenter_environment` wins for that page, name by name. `WholeSurroundings` joins the two, since the renderer needs the whole list. An equal theme changes nothing, and only reads again what Windows says.

`loom_presenter_surroundings` is for all windows of a context: the number of the app's `assets` and whether power is saved, which follows Windows unless the app says on or off. `ContextPart` adds high contrast, and gives the context's environment again only if one of the three is another. It hears of the saver from `PowerManager` and of contrast from `UISettings.ColorValuesChanged`; both come on another thread, and are put into the thread's queue. The app's own answer about power is for pages (`env.powerSaving`): materials follow Windows' saver alone, as XAML's do.

`loom_presenter_window_values` gives the values that the app's pages declare with `environment`. The root gets them with its environment, and they stay when the theme changes. The settings of the root are the window's, from `loom_presenter_window_create`: `WindowPart` adds the drag distance, whether a screen reader runs, and whether the window is in front, from the `InputActivationListener` of the window that a loaded page is in. It listens while a page of it is loaded. `KeepUntilDestroyed` holds that window's `XamlRoot` until the window is gone. Once something has listened, `Microsoft.UI.Input` 2.7.0 ends the app when the window closes after its last `XamlRoot` was let go, such as when the page had been taken out before. An environment's own `text_scale` isn't read, and neither are the `values` in it. The presenter doesn't listen to the rest, so the app must give a new environment when the user changes it. The `scale` in the settings isn't read: it is the `XamlRoot`'s.

`loom_presenter_materials` gives each name a material. Its `kind` is `LOOM_PRESENTER_MATERIAL_ACRYLIC`, which is 0, or `LOOM_PRESENTER_MATERIAL_BLUR`, and [`Materials.cpp`](../windows/presenter/Materials.cpp) draws both. The call returns `LOOM_BAD_CALL`, and changes nothing, when a material has no name or an unknown kind, or when a blur has a saturation that is infinite or not a number.

**The acrylic** has a tint, a tint opacity, a luminosity opacity (negative for none) and a fallback, and is drawn as XAML's in-app acrylic is: the backdrop, blurred by 30 with hard edges, blended with the luminosity color (`D2D1_BLEND_MODE` 22) and the tint (23), with a 256×256 noise at 2% over it. On WinUI 3 the backdrop is drawn over the opaque fallback first, as WinUI 3's `AcrylicBrush` does; on the system compositor it is not, as WinUI 2.8's does. A tint that is opaque leaves out the backdrop.

**The blur** has a tint and a saturation, and doesn't read the other fields: the backdrop, blurred by 30 with hard edges and Direct2D's speed setting, then the saturation, then the tint over it with its own alpha. It has no noise, and nothing lies under the backdrop. Microsoft documents the saturation effect from 0 to 1, but the compositor takes up to 2, as WinUI's own source does: at 1.7, over a plain color, it draws the numbers of Direct2D's matrix. Both values are properties of the brush, so one effect factory serves every blur, and a new value changes the brush in place. A saturation of 0 is gray and 1 leaves the colors as they are; one below 0 or above 2 is held to that.

Every material gives way to the color of its name while transparency effects are off, energy saver is on or the compositor says effects are not fast, as XAML's acrylic does to its fallback. The color is drawn with its own alpha. A presenter that has materials listens to all three while it is loaded. The C# `Theme(...)` sends both calls: `LoomThemeColor.From` makes an acrylic of an `AcrylicBrush`, and `LoomMaterial.Blur(tint, saturation)` is a blur.

The tooltip is a XAML `ToolTip`, opened by us above the item (`Presenter::ShowTip`). Its `TextBlock` has the direction of the item, not the `ToolTip` itself: XAML would turn that one over without moving it back, and it would open its own width too far to the left.

### A combo box's titles

[`Choices`](../windows/presenter/Choices.cpp) shows them in a page of its own, [`Choices.loom`](../windows/presenter/Choices.loom), which `build.rs` compiles into the DLL. It opens in a second presenter inside a XAML `Popup` with light dismiss: the popup is only the surface, and Loom draws the list, its hover and press, the accent pill on the title chosen, the keys and what a screen reader says. `Place` puts the list where WinUI's does: as wide as the box or its widest title, the title chosen over the box, at most 15 titles and 7 on a side, at most 504 points high, inside the window. Under a box from right to left, the list is laid out from right to left, and it is placed by its right edge, so the chosen title lies over the box's there too. A title taken goes back to the page with `loom_port_changed`; Escape, F4 and Alt with Up or Down close it.

It opens and closes as WinUI's does. A clip grows from a band around the box to the whole list over 250 ms, eased (0, 0, 0, 1). Taking a title or Escape shrinks it back over 167 ms and fades it out over the last 83 ms; a click outside closes it at once. With animations off in Windows, it appears and goes at once. The list sits in a `Border` with 8-point corners and the fill, standing in for WinUI's `PopupBorder`: it carries the clip and casts the `ThemeShadow`. The shadow's depth is on the `Popup`, as in WinUI's `AutoSuggestBox`, never on the `Border`: when an element has both a visual asked for with `GetElementVisual` and a `Translation` with depth, XAML looks for the pointer at twice the element's offset, finds nothing in the list, and takes a click on a title for a click outside (Windows App SDK 2.7.0). WinUI 3 draws every `ThemeShadow` as a drop shadow, whose size follows the depth, 32 here; the `Border` is named `DropShadowFadeInTarget`, the name WinUI's own flyouts use, so XAML fades the shadow in from 250 ms to 750 ms, after the reveal. XAML skips that fade in an app that was started with animations off, so the `Popup` gets its depth only when the list is open. It gets its own `ThemeShadow` at the same time: a new depth alone doesn't redraw the shadow. The chosen title has focus, with a ring when the box was opened from the keyboard and none after a click, as WinUI's programmatic focus follows the last input. The list sits 5 points before the box, so the chosen title's text lies over the box's; both are rounded to the screen's pixels, so that holds at any scale.

The list is drawn on the acrylic's fallback color, also when the page draws its materials.

### Where the page is scrolled to

A XAML app usually finds the `ScrollViewer` of a page, to move its title with it and to come back to the same place. A page has none, so the presenter answers for its list: the first one that scrolls down (`Presenter::Reach`).

- `loom_presenter_scroll` gives a property set whose `Translation` is the one that `GetScrollViewerManipulationPropertySet` has. It is there from the start, and follows the list on the compositor (`Presenter::Track`).
- `loom_presenter_scroll_to` waits for the list to have rows, and puts it there in the frame that first shows it (`Presenter::Restore`). Call it after `loom_presenter_open`.

### Devices

Every graphics device takes about 15 MB, so `Devices::For` gives all the pages of a compositor the same one. It stays when the last page closes, until the UI thread ends, so an app that shows no page keeps those 15 MB. Opening a page takes 0.6 ms with it and 44.5 ms with a new one (Windows Sandbox, 16 December 2026). When the device is lost, `Devices` waits half a second before it makes another, because making one while the driver is still going down can crash inside the driver. If that fails, it tries again every half second. Each renderer then draws its surfaces again. A renderer makes no device itself: `WindowRenderer::Lose` only tells `Devices`. A change that comes before the new device is applied in full: what it would have drawn stays empty until then.

**An app that has a graphics device can give it to the pages**, so that the process has one less. It gives a function to `loom_presenter_graphics`, right after it made its first window. The function gets the compositor and returns a `CompositionGraphicsDevice` of that compositor, with a reference that the presenter releases, or null.

- **When it is called.** On the UI thread, when the first page of a compositor opens. If it returns null there, the pages make a device of their own, as without a function, and it isn't called again. If it returned a device and that is lost, or a drawing on it fails, it is called half a second later, and then every half second until the device works. What it returns then isn't read: only a new device in the first `CompositionGraphicsDevice` counts.
- **What it does after a loss.** The same `CompositionGraphicsDevice` stays for good. The app puts its new Direct2D device into it with `SetRenderingDevice`, in the function or anywhere else, on any thread, also in a function that the pages call while they update or draw. The function for a picture inside a text is called in the middle of a drawing. The new device ends that drawing, and `EndDraw` fails with `0x80131509`. `EndDraw` in `Graphics.cpp` takes this for a lost surface, so the text is empty until the turn that draws everything again. The pages never make a device for it, and never call `SetRenderingDevice` on it.
- **How the pages hear of it.** `Graphics` listens to `RenderingDeviceReplaced`, for its own device as for the app's. Microsoft doesn't say when it comes, or on which thread. We have seen it only in a later turn of the UI thread, with both compositors, also when another thread calls `SetRenderingDevice`. So `Graphics` relies on neither: it only queues a call to the UI thread. There it reads the devices again (`Graphics::Take`) and raises `replaced`, which draws every surface again, never in the middle of an update. What draws before that turn still has the old Direct3D device: `Fill` sees that the surface is on another one, leaves the surface empty and calls `Lose`, and the turn draws it.
- **Threads.** If the app draws on the device from another thread, its Direct2D factory has to be a multi-threaded one, as Win2D's is. The pages take that factory's lock around the one call that they make to Direct3D directly, in `Fill`. They keep a small Direct2D factory of their own for shapes and pictures, which belong to no device.

It has limits. A device of another compositor is refused, and so is one that draws with something else than Direct2D on Direct3D 11. The page then doesn't open, and `loom_presenter_error` says why. If the app has no device when the first page opens, the pages make their own at once and keep it until the thread ends, also when the app has one later. The app makes the `CompositionGraphicsDevice` for the pages alone and draws nothing on it itself: the compositor allows one open drawing at a time on each, and a page that draws meanwhile gets an error (`0x80131509`), so its update fails. A second `CompositionGraphicsDevice` on the same Direct2D device has no such limit. If the app keeps its lost device, what the pages draw meanwhile stays empty. Where Windows says nothing of a loss, as in Windows Sandbox, it is noticed only when a page next draws something. One function serves the windows of a context. With several contexts on a thread, the device is the one that the first gave, and after a loss the function of the first context that is still there is asked. When there is none, nobody is asked until a window opens its first page.

**What it costs.** Drawings on one Direct2D device wait for each other, also those of another thread. With a device of their own the pages don't wait for the app's drawings. With the app's device they do, whenever both draw at the same time. We measured it with a second thread that draws surfaces of 640 by 360 on the same device:

| The app draws | Update one page | Update ten lists | Open one page | Open ten lists |
| --- | --- | --- | --- | --- |
| Nothing | 4.0 → 4.1 ms | 54 → 52 ms | 7.8 → 7.8 ms | 142 → 124 ms |
| 300 a second | 4.2 → 4.2 ms | 50 → 55 ms | 8.3 → 11.6 ms | 145 → 209 ms |
| 900 a second | 4.8 → 5.0 ms | 56 → 60 ms | 9.4 → 9.2 ms | 163 → 148 ms |
| 900 a second, 30 at once | 4.2 → 4.4 ms | 55 → 68 ms | 6.7 → 7.7 ms | 133 → 143 ms |
| Without a pause, about 3,500 | 6.8 → 23.5 ms | 93 → 248 ms | 10.5 → 46 ms | 176 → 571 ms |

On the left is a device of the pages' own, on the right the app's. The first page of all opens in 11 ms instead of 65 ms, since no device has to be made. These are medians of three rounds in Windows Sandbox, on an Intel UHD with other work on the PC, 29 December 2026. One round can take twice as long as another where ten lists open, so only the last row is clear everywhere. There it is up to 4.4 times as much.

### Screen readers

A page is described to UI Automation from `spoken`, by [`Speech.cpp`](../windows/presenter/Speech.cpp).

- **When.** Nothing is described until a client asks the panel's peer for its children, its focus or a point, or while a screen reader runs when the page opens (`SPI_GETSCREENREADER`). `screen_reader` in the settings is then on until the page closes, and the presenter runs an update at once, so that the first answer isn't empty. A question that comes in during an update, or while a callback of the app waits, gets an empty answer: the client hears that the page's children changed as soon as they are described. Without a client, a page has no peers and costs what it did before.
- **Peers.** The panel's peer is `LoomPage`, and its children are the top entries. Each entry gets an `EntryPeer` the first time a client asks for it, by its item and part. Each answers `NavigateCore` itself, and calls `SetParent` on what it gives: XAML builds its parent links only from `GetChildrenCore`, and drops the events of a peer without them.
- **Fields and content.** A field is its box's own peer, named with the entry's label. The app's XAML element is its own peer, or a group peer of the presenter's if the element has none, so that what is inside it is found.
- **Where.** A rectangle is `loom_port_corners` through the panel's transform, in physical pixels of the window, with each edge rounded. It is off screen when the page and the lists around it cut all of it away. A point goes to `loom_port_at`, then down to the deepest entry whose visible part holds it.
- **Focus.** XAML's focus stays on `m_keys`, whose peer points at the engine's focused entry. A reader that sets focus sends `loom_port_focus`. A new focused entry raises the focus event, also when a click moved it there, as for a XAML control. While no item has the page's focus, UI Automation's is the page. Its name is the `AutomationProperties.Name` of the presenter's element, or else the first label in `spoken`.
- **Changes.** `spoken_changes` become property events, and a change of children a structure event on the parent. A peer whose entry is gone fails with `UIA_E_ELEMENTNOTAVAILABLE`. The last 64 are kept for that, as XAML gives empty answers for a freed peer.
- **Actions.** The menu key, Shift+F10 and a reader's menu command open a `MenuFlyout` with the entry's actions, when it has no `onMenu`. The one chosen goes to `loom_port_do`. That needs a screen reader or another client of UI Automation to be on: with the keyboard alone the actions don't open. On an element of the app's own, all three come to the presenter as XAML's `ContextRequested` without a position, after the element and whatever lies between it and the page. So a `ContextFlyout` there comes first, and so does a handler that marks the event as handled: the entry's actions aren't offered then. What is around the page gets the event after the page, so a `ContextFlyout` there no longer opens when the entry has actions. A text box always shows its own menu. A right click or a held finger on the element has a position and doesn't open the actions.

### Opening and closing

`loom_presenter_begin` makes the texts and the engine's context, once, with the app's functions, and a root for each window there is. `Presenter::Open` makes, in order: the `WindowRenderer` if it is the window's first page, the port, the visual, the renderer, the pointers and the keyboard, and then gives the port its environment, unless the root has the same. `Presenter::Close` frees them in reverse, and the window's last page takes the `WindowRenderer` with it. An app may close a page from inside one of its events. `m_opened` is how `Presenter::Events` notices.

A page is hidden (`loom_port_show`) while its element isn't in the window. It keeps its states, its rows and where it is scrolled, and its timers and animations stand still.

The window goes when its handle and its last presenter are gone, and the context with its last window. The app hears of that (`ended`) and can free what its functions used.

The app can drop its last reference to the panel on any thread, and C# does so on the finalizer's. `Element::final_release` then sends the panel to its own thread to be destroyed, because XAML may still call it.

### From one page to another

An item with `.matchedGeometry` flies from one page of a window to another. The engine asks where both are with `port_at`, and [`docs/INTERFACE.md`](INTERFACE.md#from-one-port-to-another) says when. `ContextPart::PlaceOf` answers:

- **Where a page is.** `Presenter::Place` asks XAML for the element's place in its window, in points. XAML can't say it any more when `Unloaded` comes, and that is when the page is hidden. So `TrackPlace` notes it at `Loaded` and at every `EffectiveViewportChanged`, which XAML raises when a layout has moved the element. A `RenderTransform` of the app's that changes alone isn't heard.
- **A page inside a `ScrollViewer` or a `ScrollView` of XAML,** also the one in the template of a `ContentDialog` or a `Flyout`, takes no part: the answer is no, whether the item comes or leaves. Its place isn't noted either, so scrolling costs nothing more.
- **What would cut the item.** The page that it comes to draws it, also outside of its own element. `ClipperOf` in [`Places.cpp`](../windows/presenter/Places.cpp) finds the nearest element above that page that clips: a `Clip`, round corners, an element that is larger than its place, or a popup with a window of its own. The app's elements stay as they are. If the page that the item leaves is inside that element too, the item can fly. For one that is already gone, all of its last place must be in the element's visible part. If not, the answer is no, and the item comes and goes as any other. `port_at` doesn't say which of the two pages it asks about, and the engine asks for the one that the item comes to first. So when several items fly in one update, one that comes into a page that clips can be cut, and another can fail to fly.
- **Which page is on top.** `WindowPart::Raise` puts the page that the item comes to above the other one until `flying_until`, with `Canvas.ZIndex` on the two elements' branches in the panel that holds both. It gives back what was there before.
- **Both in one update.** When an app takes one page out and puts another in, XAML raises `Loaded` of the new one, then a frame, and only then `Unloaded` of the old one. So `WindowPart::Miss` looks before each update for pages whose element is gone, and hides them. If an element is in the window and still waits for its `Loaded`, the first frame after a page has left makes no update.
- **Leaving without an arrival.** The engine keeps the place of a page that went until the window's next update. `WindowPart::Leaves` asks for one, also when the window has no page left. Otherwise a page that opens minutes later would fly from there.
- **An element that is only moved** gets `Unloaded` and `Loaded` in one tick. `IsInWindow` tells it from one that is gone, by whether the top of its tree is loaded, and its port stays shown. `XamlRoot` can't tell: an element that was taken out keeps it, and `TransformToVisual` then gives a wrong place without an error.

### What C# calls

`loom_presenter.dll` holds the engine and the presenter. [`Native.cs`](../windows/presenter/app/Loom/Native.cs) declares the functions:

| Function | What it does |
| --- | --- |
| `loom_presenter_error` | Why the last call on this thread failed in the presenter. Empty if it didn't, and then `loom_error` has the engine's reason. |
| `loom_presenter_fonts` | The app's font files, before the first page. Open pages take others with the next `assets`. |
| `loom_presenter_window_create`, `loom_presenter_window_free` | What the pages of a window share. It joins the context of another window, or makes one. |
| `loom_presenter_window_theme` | Colors, fonts, materials, and light or dark, for all pages of a window. |
| `loom_presenter_window_values` | The values that pages declare with `environment`, for all pages of a window. |
| `loom_presenter_surroundings` | Another set of images or fonts, and whether power is saved, for all windows. |
| `loom_presenter_begin` | Gives the context the app's functions, before the first page. |
| `loom_presenter_graphics` | The function that returns the app's graphics device, before the first page. Without it, the pages make their own ([how](#devices)). |
| `loom_presenter_state` | Whether the engine refuses a call about a port now, and whether an update is being applied. |
| `loom_presenter_ready` | Runs what was kept, if it can. True if a call about the port can go to the engine now without overtaking a kept one. |
| `loom_presenter_later` | Keeps a call until the engine is free. |
| `loom_presenter_create` | Makes the element, in a window. |
| `loom_presenter_open` | Shows a page, and returns the engine's root and port. `tag` comes back with each callback about the port, and isn't 0. |
| `loom_presenter_environment` | New colors and fonts, light or dark, for one page. |
| `loom_presenter_materials` | The acrylic or the blur of each color that names a material. |
| `loom_presenter_refresh` | Asks for an update. |
| `loom_presenter_scroll` | The property set that follows the page's list. |
| `loom_presenter_scrolled` | How far it is from the top, in points. |
| `loom_presenter_scroll_to` | Puts it there. |
| `loom_presenter_largest` | How large a list becomes at most in a page that takes the size of its content. 0 for the window's size. |
| `loom_presenter_close` | Frees the page. |
| `loom_presenter_spoken` | What the page last described to UI Automation, and its focused entry. For tests. |
| `loom_presenter_pretend_pointer` | A press, a move, a release, a leave or the wheel, of the mouse, a finger or a pen, handed to the presenter's own handlers as if XAML had sent it. For tests. |
| `loom_presenter_choosing` | The presenter of the open drop-down list, or null. For tests. |

For the rest, the app calls the engine's own functions on the port: `loom_port_set` for a value, `loom_port_send` for an event. It must call `loom_presenter_refresh` after them. Any of these calls can come while the engine waits for an answer of the app's, so ask `loom_presenter_ready` first, and give the call to `loom_presenter_later` if it says no. The presenter answers the engine's questions about text itself (`ContextPart::Wrapped`). Images, events and calls go to the app.

The wrappers in `app/Loom` are the example to copy: [`LoomPresenter.cs`](../windows/presenter/app/Loom/LoomPresenter.cs) and [`LoomPage.cs`](../windows/presenter/app/Loom/LoomPage.cs). Dispose the presenter: its handle keeps it alive until then.

## 10. When something is wrong

| What you see | Where to look |
| --- | --- |
| An item is missing or in the wrong place | `Renderer::Dump` first. Then `NeedsVisual`, `HostOf`, `BaseX`. |
| Items are in the wrong order | `Renderer::Place`. |
| A box, border or shadow looks wrong | `PlanOf`, `Paint` and `DecorateBox` in `Paint.cpp`. |
| A text is blurred, cut or has the wrong color | `Renderer::PaintText` and `Ink`, then `Texts::InkOf`, `Texts::Draw`. |
| A text has the wrong size | `Texts::Make`, `Texts::SizeOf`. With larger text in Windows, `TextPoints`. |
| A text has the wrong font | `Texts::FamiliesOf`: which of the names were found, and where. |
| One property doesn't animate, or jumps at the end | `Renderer::Bind` and `BindLooks`. `Dump` lists what plays. |
| All animations are early, late or uneven together | `Clock::Refine`: look at `k`, `c` and `d`, and at `Clock::NextFrame`. |
| Everything that moves is uneven on one monitor only | Probably Windows. With a 240 Hz and a 60 Hz monitor, a plain program without Loom was just as uneven on the 60 Hz one: 23% of the pictures stayed for two refreshes with WinUI's compositor, and 57% with the system's (16 December 2026, Windows 11 x64). |
| Only key frames are off, and springs are right | `WindowRenderer::Progress` and `Clock::Ahead`. |
| Only a control's hover or slide is off | `ControlPicture::Grip`, `ControlPicture::Slide`. Not the clock. |
| A list jumps or goes back | `Scroller::Moved`, `Scroller::Jump`, the request ids. |
| Empty rows in a fling | A busy UI thread. Then `Scroller::Heard` and step 1 of `WindowPart::Frame`. |
| The wheel does nothing or goes the wrong distance | `Pointers::Hover`, `Scroller::TakeWheel`, `Scroller::Step`. |
| A press does nothing | `Pointers::Route`: was it swallowed by a moving list or the bar? |
| A press works, a scroll by finger doesn't | `Pointers::Scroll`, and the `KEEPS` flags of the answer. |
| Tab stops in the wrong place | `Presenter::Arriving`, `Presenter::Reach`. |
| The page doesn't change after `loom_port_set` | A missing `loom_presenter_refresh`. Then `m_failed` and `m_due` in `Presenter::Applies`. |
| The app uses the CPU at rest | `WindowPart::Frame`: what is `until`, and who calls `Plan`? |
| Everything is blank after a driver reset | `Devices::Replace`, `Renderer::Repaint`. |
| A reader says nothing, or not what the page shows | `spoken` first: `loom_presenter_spoken`. Then `Speech::Children` and `EntryPeer`'s `Core` functions. |
| A reader's events don't arrive | `Speech::Heard`, and whether the peer has its parent: `Speech::Child`. |
| A reader points at the wrong place | `Speech::Client` and `Speech::Visible`. |

**The test app**, from the top of the repository:

```
cargo build --release -p loom-presenter --features winui
dotnet run --project windows/presenter/app -c Release -p:Platform=x64
```

Don't leave out `--features winui`: the build succeeds without it, and writes a DLL without the presenter's functions to where the test app takes its own from.

With `-- --check`, `-- --shared`, `-- --fitting`, `-- --flying`, `-- --losing`, `-- --controls`, `-- --entering`, `-- --lists`, `-- --turned`, `-- --touch`, `-- --swipes`, `-- --text`, `-- --access`, `-- --around`, `-- --materials`, `-- --faults` or `-- --open 1000` after it, the app tests itself. `--access` reads every page as UI Automation gives it and compares it with `spoken`, takes every action, reads down a list of 1,000 rows, and asks for a page and presses a button while a callback of the app waits. `--around` gives a window a theme, a page one of its own, and all of them other pictures and fonts, and looks at the colors on the screen. `--losing` gives the pages a Win2D device, removes it, and compares the screen after the app has put in a new one. A word after it says how: `late`, as without a word, `worker` for another thread, `throws` for an exception first, `none` for an app that has no device, `inside` for a device replaced while a page asks for its words or a picture, `sample` for the code in [C#](CSHARP.md#the-apps-graphics-device), or `refused` for a device of another compositor. After a check with injected touch, Windows refuses to put the window in front, so in Windows Sandbox it taps the window then, and opens and closes another one. Without that, `env.active` stays false, as XAML's own `Window.Activated` stays silent: Windows App SDK 2.7.0 doesn't hear of a window that was active already and only then comes to the front. `--touch` swipes, holds, moves rows and opens menus with an injected finger and pen, and reads on the screen where the list is, and it checks when either gives a text field the focus and asks for the keyboard; it runs only in Windows Sandbox, and a word after it, `finger` or `pen`, runs only that part. `--swipes` does it on the text fields of a list, taps into one and on a row, also slowly, and pans a long text, also only in Windows Sandbox. `--entering` opens pages from a button, by a click and by Return, moves the focus to them once they are loaded, and checks where Tab, Return and typing go then and what UI Automation says has the focus, in Windows Sandbox also with a screen reader announced. A pretended click is none for XAML, so in Windows Sandbox the check first turns off Windows' keyboard cues, and then XAML mostly takes the last input for no key until the first one, as after a click. Where it doesn't, the log says that this part is skipped: click a row that opens a page by hand, and see that nothing on the page has a ring. `--moving` drags a row by its text and by a drawing of the app's, tries it with a button of the app's, which must not move it, and takes the page out of the window while a held row glides the list, which must stop. It also closes the page from the handler of a click and from that of a drop. `--lists` fades, moves and widens lists with text fields or the app's buttons in them, scrolls each, and checks that what is in it stays in its row and takes a click there; a word after it, `fade`, `move`, `widen`, `content` or `plain`, runs only that part. Its wheel goes past the lane, which takes a real wheel and the touchpad, so try those by hand over a field in a list that has moved. `--measure loom reader` and `--measure xaml reader` measure the pages with a client reading them. `--shared` opens two pages in one window, and checks that they share a root, that one without a size doesn't stop the other, what an app may do inside a callback, and that a page that leaves the window comes back as it was. `--pages 1` and `--pages 2` measure one page in a window and two beside each other, a presenter each: the memory, the time to open and the time of an update. `--flying` lets an item fly between two pages in all the ways that an app can show them, and films the screen: the item must be whole in every picture. With `stacked` after the number they are below each other in a `StackPanel`, each as high as its content, and with `scrolled` that is in a `ScrollViewer`, and a frame of scrolling is measured too. `--text` compares a page with XAML's text beside it, and again each time the text size changes in Windows' settings, until a minute passes without a change. `--materials` puts XAML's own acrylic, and a XAML brush with the effects of a blur, beside a page's header, and over the same rows as the header and the panel, and compares what is on the screen, and in Windows Sandbox it also turns transparency off and on. `--bubbles` with `blur`, `acrylic`, `color` or `xaml` after it, or nothing for `blur`, scrolls 300 rounded items over a picture, in one column and in three, and writes when it did, for a tool that reads the counters of the graphics card; `xaml` is the same list in XAML. `--faults` makes each of the app's callbacks throw, checks what the page shows, that `LoomView.UnhandledException` hears of it, and that `LoomView.PageFault` hears of what a failed call, source or read stopped, and starts the app five more times for exceptions that nobody handles or that come from an `async void` method. As NativeAOT each must end it. On ordinary .NET only the last one must, within 3 s. It also checks that `LoomView.PageFault` hears of a page's own mistakes, and that a page stopped by one shows nothing, has the height 0 and is there again once the value is right. The check expects the handler to hear of each other one once, although one that passes through two callbacks, as when a row throws inside an event, can be heard twice there. With CsWinRT 3 the last one would go to `Application.UnhandledException`; the test app has CsWinRT 2. `--turned` shows the same fields, combo box and text from left to right and below from right to left, and measures that one is the mirror of the other, also while they move. Apart from `--touch` and `--swipes`, they inject no input. A click or the wheel goes to the presenter through `loom_presenter_pretend_pointer`, and a key or a letter is a message posted to the app's own window, which XAML takes as it takes a key. A click on one of XAML's own controls invokes it through UI Automation. In an open drop-down list, `--check` first asks XAML what is under the pointer: a press goes to the list's presenter when XAML finds the list there, and otherwise closes the list as XAML's light dismiss does. In Windows Sandbox it does this with animations on and with animations off. The Sandbox starts with them off, and [`guest.ps1`](../windows/sandbox/guest.ps1) turns them on for every check, as most people have them. `--access` uses only UI Automation, apart from Tab and the menu key. Run the checks in Windows Sandbox, so that the app doesn't open on your desktop: [`windows/sandbox/run.ps1`](../windows/sandbox/run.ps1) runs them through winapp, waits, and prints what went wrong: `pwsh -c "windows/sandbox/run.ps1 -Checks '--access', '--check'"`. The Sandbox shows its own window on the desktop until the checks end. `-Window` runs them without winapp. A check is stopped after 15 minutes, or after the seconds behind a bar, as in `'--check | 180'`, and the whole run after `-Minutes`, 30 unless you say otherwise. The script starts a Sandbox of its own and lets winapp use only that one; it waits up to 20 seconds for another that is still closing, and stops if it stays. If it can't start one, or winapp can't copy the app into it, it tries once more. Its exit code is 1 when a check went wrong, crashed or was stopped, and when the run ended early. `-Beside @{ before = '<folder>' }` takes another build of the app along, and `'before: --check'` runs a check in it. The logs and pictures come out when the last check has ended, into `target/sandbox/out`, and `runs.txt` there says how each check ended. With `-Window`, they come out during the run. Outside the Sandbox, they are in `check.txt` and `check-*.png`, beside the app.

### The folder for an app

An app in another repository takes Loom as one folder of built files:

```
pwsh windows/package.ps1 -Destination <folder>
```

It needs the Rust target `aarch64-pc-windows-msvc`. The folder it makes has:

| Path | What it is |
| --- | --- |
| `x64-windows`, `arm64-windows` | `loom_presenter.dll` and its symbols |
| `x64-windows/debug`, `arm64-windows/debug` | The same with the compiler in it, so that a Debug build can reload pages |
| `loom-compile.exe`, `Loom.Generator.dll` | What runs while the app builds |
| `Loom.targets`, `runtime` | What the app's project imports, and the C# shared parts |
| `VERSION` | The commit it was made from, and whether there were other changes |

The C++ runtime is inside the DLLs, so they need nothing but Windows. The two without the compiler, which ship, are built with thin LTO and one codegen unit: the engine then takes about 2% fewer instructions. The `debug` ones aren't, since after a change to the engine their build would take about 1.6 times as long with three jobs and 3.5 times with eight. On x64 the DLL that ships is 3.9 MB, and the `debug` one 6.1 (25 December 2026, Windows 11 x64). The script empties a folder it made before, and refuses any other that has files in it.

`-Only` takes folders from the table, `x64-windows\debug` for one, and builds only their presenters; `loom-compile`, the generator, `Loom.targets` and `runtime` are always made again. It starts from the folder's last package, and writes a `STALE` file, with that package's `VERSION`, beside each presenter it did not build. `Loom.targets` fails a build whose `loom_presenter.dll` has a `STALE` file beside it.

The C++ is compiled by `compile` in [`toolchain.rs`](../windows/toolchain.rs), in parallel, and only where it changed: each object is kept in the build script's output folder with the headers the compiler read for it, from `/sourceDependencies`, and compiled again when its flags change or the file or a header is newer. The WinUI projection is made again only when its inputs change. For the x64 debug presenter that is 36 seconds from nothing, 6 after a change to `Text.cpp`, 20 after `Presenter.cpp` and 32 after `Text.h`, against 176 for any of them before (20 December 2026, 32 cores, Windows 11 x64).

### Other tools

**A page without XAML**, to tell the renderer's faults from the presenter's:

```
cargo run -p loom-windows --bin loom-window -- windows/harness/trial.loom
cargo run -p loom-windows --features winui --bin loom-island -- --log windows/harness/trial.loom
```

The first uses the system compositor, the second WinUI's.

**The tests:**

```
cargo test -p loom-windows
cargo test -p loom-windows --release --test timing -- --ignored --nocapture --test-threads=1
```

The first draws every page in `tests/drawing` on the compositor and with Direct2D, and compares. A picture that differs is saved in `target/loom-windows`, with the other beside it. The second is the clock: it plays real animations and compares each frame with the engine's values. It is not in the normal run, because it needs a compositor that isn't dropping frames.

**A window's UI Automation tree**, as a reader gets it: `dotnet run --project windows/presenter/tree -c Release -- <part of the title>`. `--raw` prints the raw view, and `--bounds` the rectangles.

`loom-cost` measures: `cargo run --release -p loom-windows --bin loom-cost -- scroll 9 1000`. The checks to run before a commit are in [`AGENTS.md`](../AGENTS.md).

## 11. Limits and traps

**Not drawn yet:**

- Scenes and swipe actions. Only their box is drawn.
- An animated blur. The final one is drawn.
- High contrast colors, and the bubble with the value of a slider.

**Drawn differently from what you may expect:**

- The titles of `Segments` grow with the text size, and its height doesn't.
- Differing corners that move leak in DWM, about 10 KB for each move. See [above](#animations-that-a-path-needs).
- A text in a scaled parent is stretched, not drawn larger.
- A text with more than one color doesn't follow an animated color.
- A conic gradient and a control don't follow a size that is animating.
- A text surface larger than 16,384 pixels on a side is not drawn.
- An item moved out of its parent's frame can't be pressed. The engine looks for the pointer inside each parent first.

**Works differently from a XAML page:**

- **A page that comes back scrolled keeps its place when it gets the focus.** The first item in view takes it, not the page's first.

**Traps in the code:**

- **Finished animations stay on the item.** Nobody is told when an animation ends. Its progress stays at 1 until the item changes again. So "is it bound?" doesn't mean "is it moving?". This can cost CPU on every frame.
- **`Rebind` stops all the items before it starts any.** A shared controller takes its start time only when it is made, so it has to lose its last user first.
- **Don't write a property of a moving item directly.** `Renderer::Write` is safe only between `Loosen` and `Bind`.
- **A position from a tracker is old.** Code that asks for a jump and then reads the position must use what it asked for, as `Scroller::Send` does.
- **Cut a tracker's owner off before closing it.** The owners in `Clock.cpp` and `Scroll.cpp` hold a plain pointer, which is set to null first, so that a late callback finds nothing.
- **An app's callback may close the page.** After `m_owner.event`, nothing of the page may be touched before `m_opened` is checked.

**Not tried yet:** a new scale while a page is open in XAML, a device that a driver lost and not a test, and a real touchpad or pen.
