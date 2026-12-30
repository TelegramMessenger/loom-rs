# Features

Everything that is built into the language. The compiler has the same list: a page that uses something else doesn't compile, and the message names it.

This page is made from the compiler's own table by `LOOM_MANUAL_WRITE=1 cargo test -p loom-compiler --test written_manual`, and a test compares the two. So change the table, and not this page. Another test compiles a small page for every form and every parameter. Some things that work alone don't work together. Then the message says so, and "But not" has those that pages meet most. The [manual](../manual/README.md) says how to use each thing, and [what to write instead](../manual/instead.md).

An **instance** is a component where it stands on the page: two rows are two instances.

## The language

| Word | What it does | But not |
| --- | --- | --- |
| state | A value that an instance keeps | |
| once | A first value that doesn't follow what it is made from | |
| public | A function of the page that the app calls | |
| on change of a source | After what a state follows changed | |
| exclusive | Ignores a new run while one is waiting | |
| latest | A new run ends the one that is waiting | |
| switch | One of several cases | |
| test | A test, which pages leave out | |
| environment | A value of the page's surroundings that the app sets | |
| extern func | A value that the app gives at once | |
| extern async func | An answer that comes later | |
| extern source | A value that changes by itself | |
| extern action | Something that the app does | |
| extern modifier | Something that the app's renderer does to a view | |
| extern color | Colors of the app's theme | |
| extern font | Fonts of the app's | |
| extern image | Pictures of the app's | |
| extern material | Materials of the app's | |
| extern string | Texts of the app's | |
| after | Once, later | into a part of a state |
| every | Again and again | into a part of a state |
| debounce | Once the calls stop | into a part of a state |
| throttle | At once, then not again for that long | into a part of a state |
| await | Waits for an answer | |
| all | Waits for several answers | |
| race | Waits for the first of several answers | |
| try | What to do when it fails | |
| withAnimation | What the block changes moves there | |

## Placing views

| View | What it does | But not |
| --- | --- | --- |
| `VStack` | Children from top to bottom | |
| `HStack` | Children from the leading to the trailing edge | |
| `ZStack` | Children on top of each other | |
| `Grid` | Rows of cells | columns of different widths |
| `Wrap` | Starts a new row when one is full | another `alignment:` than `.leading`, or two different spacings |
| `Group` | Several views as one, laid out by the parent | |
| `ViewThatFits` | The first child that fits | |
| `Spacer` | Free space in a stack | |
| `Divider` | A line across the stack | |

## Size and place

| Modifier | What it does | But not |
| --- | --- | --- |
| `.frame` | The size, or its limits | |
| `.fillWidth` | All the width that is offered | |
| `.fillHeight` | All the height that is offered | |
| `.grow` | A share of what is left in a stack | |
| `.priority` | Who keeps their width when there isn't enough | |
| `.aspect` | Width divided by height | |
| `.padding` | Room inside the frame | |
| `.margin` | Room outside the frame | |
| `.align` | Where the content goes in the frame | on a control with a label, up and down in a `Text`, or a place of a `Text` that is worked out |
| `.alignSelf` | This child alone, against its stack | `.firstBaseline` or `.lastBaseline` |
| `.justify` | Children along the stack when none grows | |
| `.hidden` | Takes no room, and keeps its state | |
| `.offset` | Drawn somewhere else | |
| `.scale` | Drawn larger or smaller | `hover:` |
| `.rotation` | Drawn turned | |
| `.anchor` | What scale and rotation turn around | |
| `.transform` | A matrix of 6 or 16 numbers | |
| `.direction` | The direction for what is inside | |
| `.mirrored` | A picture that turns around with the direction | |
| `.geometry` | Writes its place and size into a state | into a part of a state |
| `.id` | A name for scroll, ui.focus and tests | |

## Text

| View | What it does | But not |
| --- | --- | --- |
| `Text` | A text in one style, or in several | `font:` and `digits:` in `spans:`, or a `switch`, an `if let` or a `for` with more than one span among its spans |
| `Span` | A run of a text, or a picture in its line | |

| Modifier | What it does | But not |
| --- | --- | --- |
| `.font` | All about the font | `digits: .natural` with a design, or `name`, `digits:` and two of the designs on a `Span` |
| `.bold` | Bold | |
| `.italic` | Italic | |
| `.foreground` | The color of a text or an icon, or a gradient | a gradient or a material |
| `.underline` | A line under the text | |
| `.strikethrough` | A line through the text | |
| `.link` | A link, for onLink | |
| `.spoiler` | Under dust until a tap | |
| `.lineLimit` | The most lines | |
| `.truncation` | Where a text that is too long is cut | |
| `.textAlign` | How the lines line up | |
| `.lineHeight` | The height of a line, in points or of the font's size | |
| `.revealsSpoilers` | Whether a tap on a spoiler shows it | |
| `.textTransition` | How one text turns into the next | |

## Drawing

| View | What it does | But not |
| --- | --- | --- |
| `Rectangle` | A rectangle | |
| `Circle` | A circle | |
| `Path` | A shape from SVG path data | |

| Modifier | What it does | But not |
| --- | --- | --- |
| `.background` | Behind the view, or behind a run of text | a gradient or a material for `hover:` and `press:`, behind a `Path`, or beside `.fill` |
| `.fill` | What a shape is filled with | |
| `.stroke` | The line around a shape, or a part of it | a gradient or a material, a dash of more than two numbers, or a part of a `Rectangle` or `Circle` |
| `.border` | A line inside the frame | a gradient or a material, or beside `.stroke` |
| `.cornerRadius` | Round corners | |
| `.clip` | To the frame and its corners, or that much less | |
| `.opacity` | The view and all that is in it, as one | `hover:` |
| `.shadow` | A shadow behind the view | |

## Pictures and surfaces

| View | What it does | But not |
| --- | --- | --- |
| `Image` | A picture of the app's, by name | |
| `Surface` | What another engine draws | |
| `Port` | A control of the app's own | |

| Modifier | What it does | But not |
| --- | --- | --- |
| `.fit` | How a picture fills its frame | |

## Scrolling and lists

| View | What it does | But not |
| --- | --- | --- |
| `ScrollView` | Scrolls what is in it, and builds all of it | an axis that is worked out, `offset:` into a part of a state, or another around it that scrolls the same way |
| `List` | Scrolls, and builds only the rows near the screen | an axis that is worked out, a stack around a `for` without an end, or a row that is only an `if` without `else` or has `.hidden` |
| `Pager` | One page at a time, by its key | pages with an `.id`, an `if` among the pages, a `for` beside another page or in an `if`, or a `for` without an end whose page is only an `if` without `else`, has `.hidden`, or is several views |

| Modifier | What it does | But not |
| --- | --- | --- |
| `.onLoadMore` | Runs when that end is near, and again only after new rows came | `.start`, on a list that scrolls sideways or stands in a row, or for a `for` inside a `for` |
| `.sticky` | Stays in sight while its Group, or its list, does | |
| `.contentAnimation` | Children that come, go, move or change size animate | another curve than `.easeOut` with a fixed time, or on a view inside the page |
| `.onMove` | A row of this `for` was dragged to another place | |
| `.movable` | Whether this row can be dragged | |
| `.moveHandle` | The place to drag a row by, which is then dragged only there | |
| `.reveal` | Swipe actions that the app draws | |
| `.onReveal` | One of them was chosen | |
| `.contentInsets` | Room before and after what scrolls | on what scrolls sideways |
| `.scrollBar` | Hides the scroll bar, or shortens it | |
| `.elastic` | Whether it can be pulled past its ends | |

## Controls

| Control | What it does | But not |
| --- | --- | --- |
| `Button` | A button with a title, or with views of its own | |
| `Toggle` | A switch | |
| `CheckBox` | A check box | `mixed:` beside a label, where it only shows its state |
| `RadioButton` | On while the choice is its option | |
| `Slider` | A value between two ends | |
| `Progress` | How far something is | |
| `Spinner` | Something goes on | |
| `Segments` | One of a few choices, side by side | |
| `ComboBox` | One of many choices, in a list that opens | |
| `Option` | A choice of Segments or a ComboBox | anything but one plain `Text` in it, behind an `if let`, or two in one `for` |
| `TextField` | A text that the user types | |

| Modifier | What it does | But not |
| --- | --- | --- |
| `.tint` | The color of a control | |
| `.compact` | A lower control | |
| `.secure` | Hides what is typed | |
| `.limit` | The most characters | |
| `.onSubmit` | Return in a field | |

## Above the page

| Modifier | What it does | But not |
| --- | --- | --- |
| `.tooltip` | What shows when the pointer rests on it | |

## Input

| Modifier | What it does | But not |
| --- | --- | --- |
| `.onTap` | Released over the view, or Enter or Space | on a text field, or beside `.onChange` |
| `.onDoubleTap` | Tapped twice | `e.inPage` and `e.keys` |
| `.onLongPress` | Held | a name for what it gets |
| `.onPress` | Pressed, and let go | |
| `.onHover` | The pointer came, moved or went | |
| `.onDrag` | While it is dragged, and at the end | `axis:` |
| `.onPinch` | For each step of a pinch | |
| `.onRotate` | For each step of a turn | |
| `.onMenu` | Asks for a menu that the page places itself | |
| `.onScroll` | For wheel and touchpad | |
| `.onKey` | A key, while the keyboard is inside the view or nowhere | a letter or a sign without `Mod`, the key `Menu`, a key that is worked out, `e.repeated`, or on a view inside the page |
| `.onFocus` | Got or lost the keyboard | |
| `.onLink` | A link in the text | |
| `.onChange` | A control changed | |
| `.disabled` | Turns off everything inside | |
| `.environment` | Values of `env` for what is inside | |
| `.focusable` | Whether Tab stops here | |
| `.cursor` | The pointer's shape over it | |

## Motion

| Modifier | What it does | But not |
| --- | --- | --- |
| `.animation` | How this view's changes of one kind move | |
| `.transition` | How it comes and goes | `.ease`, `.bezier` and springs, a scale and a slide together, or an amount, a side or a time that is worked out |
| `.keyframes` | Plays by itself | a spring, or a curve that is worked out |
| `.matchedGeometry` | One element in two places flies between them | |

## Screen readers

| Modifier | What it does | But not |
| --- | --- | --- |
| `.accessibility` | What a screen reader says | `value:` and `role:` on a control with a label, or `selected:` as a check beside `value:` or on a view with a value of its own |
| `.onAccessibilityAction` | More things it can do | |
| `.onAccessibilityPress` | Instead of the tap, for a screen reader | on a control with a label |

## Functions

| Function | What it does | But not |
| --- | --- | --- |
| `count` | How many characters or items | |
| `isEmpty` | Whether there is nothing in it | |
| `contains` | Whether it holds that | |
| `startsWith` | Whether the text starts with it | |
| `endsWith` | Whether the text ends with it | |
| `indexOf` | Where it is, or -1 | |
| `substring` | The characters from one place up to another | |
| `split` | The parts between separators | |
| `replace` | The text with every old replaced | |
| `join` | The texts with a separator between them | |
| `trim` | Without white space at either end | |
| `upper` | In capitals | |
| `lower` | In small letters | |
| `padStart` | Filled up before it | |
| `padEnd` | Filled up after it | |
| `reverse` | The other way around | |
| `utf16` | The length in UTF-16 units | |
| `abs` | Without its sign | |
| `round` | The nearest whole number | |
| `floor` | The whole number below | |
| `ceil` | The whole number above | |
| `min` | The smallest | |
| `max` | The largest | |
| `clamp` | Held between two others | |
| `fixed` | A text with that many digits after the point | |
| `sin` | In radians | |
| `cos` | In radians | |
| `tan` | In radians | |
| `atan2` | The angle, in radians | |
| `sqrt` | The square root | |
| `pow` | A power | |
| `random` | The same for the same seed | |
| `mix` | Between two numbers or two colors | two colors |
| `isFinite` | Neither infinite nor undefined | |
| `int` | The whole number that a text writes | |
| `number` | The number that a text writes | |
| `first` | The first item | |
| `last` | The last item | |
| `at` | An item, or nil outside the list | |
| `slice` | The items from one place up to another | |
| `range` | Whole numbers up to one | |
| `sum` | Added up | |
| `sort` | From the smallest to the largest | |
| `unique` | The first of each value | |
| `zip` | Pairs, as many as the shorter list has | |
| `chunk` | Lists of that many items | |
| `map` | What a function makes of each item | |
| `filter` | The items for which it is true | |
| `any` | Whether it is true for one | |
| `all` | Whether it is true for every one | |
| `find` | The first for which it is true | |
| `findIndex` | Where that one is, or -1 | |
| `sortBy` | In the order of what a function gives | |
| `minBy` | The item for which it is smallest | |
| `maxBy` | The item for which it is largest | |
| `reduce` | One value made from all items | |
| `groupBy` | Lists by what a function gives | |
| `keys` | The keys, in order | |
| `values` | The values, in order | |
| `time.parts` | The year, the month and so on | |
| `time.seconds` | Seconds since 1970 | |
| `format.number` | A number | |
| `format.percent` | A fraction, as a percentage | |
| `format.currency` | An amount in the currency's smallest unit | |
| `format.date` | A date, a time or both | |
| `format.relativeDate` | A date, as seen from another | |
| `format.duration` | A number of seconds | |
| `format.fileSize` | A number of bytes | |
| `text.digits` | Only the digits, as 0 to 9 | |
| `text.number` | The whole number that those digits write | |
| `l10n` | The app's text for a key | |
| `color` | One color for each theme, or one from a hue | |
| `opacity` | The color, less opaque | |
| `delay` | The curve, after a wait | |

| Source | What it does | But not |
| --- | --- | --- |
| `time.now` | The moment | |
| `time.tick` | 0, 1, 2 and so on | |
| `time.frame` | The seconds since it started, for each frame | |

| Action | What it does | But not |
| --- | --- | --- |
| `sleep` | Goes on later | |
| `scroll.to` | Scrolls to an element, an end, a row or an offset | |
| `ui.focus` | Moves the keyboard to an element | |
| `ui.unfocus` | Gives the keyboard back | |
| `cancel` | Stops a timer | |

## Surroundings

| Value | What it says |
| --- | --- |
| `env.dark` | The theme is dark |
| `env.highContrast` | The theme has strong contrast |
| `env.rightToLeft` | The reading direction |
| `env.scale` | Pixels in a point |
| `env.textScale` | How much larger the user wants text |
| `env.reducedMotion` | The user wants less motion |
| `env.powerSaving` | The system saves power |
| `env.active` | The window is in front |
| `env.enabled` | False inside what `.disabled` turns off |
