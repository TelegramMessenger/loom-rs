# Lists and scrolling

## A list

### `List`

```text
List(Axis = .vertical, spacing: length = 0, columns: int | Columns = 1, anchor: ListEnd = .start) { … }
```

Shows rows that scroll, and builds only those near the screen. So it is as quick with 100,000 rows as with 100. An axis that is worked out [doesn't work](../../instead.md#lists).

<!--
shows Ann
tap Ann
tells emit open[1]
-->
```loom
type Chat { id: int, title: string }

component Chats {
    event open(id: int)

    state chats = [Chat(id: 1, title: "Ann"), Chat(id: 2, title: "Ben")]

    List {
        for chat in chats key chat.id {
            Text(chat.title)
                .padding(h: 16, v: 12)
                .onTap { emit open(chat.id) }
        }
    }
}
```

- **A `key` follows a row**: when the list changes, the row with the same key keeps what it was. Take what never changes and is there once, such as an id. [Blocks of views](components.md#what-a-block-of-views-holds) say more.
- `spacing:` is the room between the rows, and `.horizontal` makes a list that goes sideways.
- `columns: 3` puts the rows into equal columns. `columns: .fit(96)` makes as many as fit, each at least 96 wide.
- With `anchor: .end` a short list stands at its end, and the list stays there when rows come, until the user scrolls away. That is what a chat needs.
- In a list that goes down, rows that come or go above the screen don't move what is on it, if their `key` follows them. New rows push the others down only where their place can be seen: at the very top, or under a heading that is still on screen.

<!--
frame Row 0: _ 40 _ _
tap Add
frame Row 0: _ 80 _ _
scroll 1000
frame Row 30: _ 1280 _ _
tap Add
frame Row 30: _ 1280 _ _
tap Remove
frame Row 30: _ 1280 _ _
-->
```loom
state rows = range(500)

VStack {
    HStack {
        Button("Add").onTap { rows = [rows.count()] + rows }
        Button("Remove").onTap { rows = rows.slice(1) }
    }.frame(height: 40)
    List {
        for n in rows key n { Text("Row \(n)").frame(height: 40) }
    }.grow()
}.fillHeight()
```

<!--
given photos [{"id": 1, "picture": "cat"}]
draws "cat"
-->
```loom
type Photo { id: int, picture: image }

component Photos(photos: [Photo]) {
    List(columns: .fit(96), spacing: 2) {
        for photo in photos key photo.id {
            Image(photo.picture).fit(.cover).frame(height: 96)
        }
    }
}
```

**A list between other views is as high as its rows, and at most as high as the room that the others leave.** Then it scrolls. Several of them share the room, and a short one leaves the others what it doesn't need. With `.grow()` a list always takes all the room that is left, also with two rows:

<!--
shows Chat 5
hides Chat 500
frame Write: _ 560 _ _
-->
```loom
VStack {
    Text("Chats").padding(12)
    List {
        for n in range(1000) { Text("Chat \(n)") }
    }
    Text("Write").frame(height: 40)
}
```

A list that stands in a `ScrollView` scrolls with it, and still builds only what is near. Where the app leaves the page's height open, as in a popup, the page is as high as what is in it, but its lists make it at most as high as the window in an app that shows its pages in XAML, and 2,000 high in others, unless the app gives another limit. So a long list leaves room for what stands above and below it, and scrolls. In a `Grid` or a `Wrap` it doesn't: there the list alone can be as high as the window.

**What would build every row doesn't compile**, and the message says what to write:

- **A stack between a `List` and its `for`**, unless the loop has at most 50 rounds, as over `chats.slice(0, 20)`. A component or a `Group` around the `for` is no stack.
- **A row that is only an `if` without `else`, or a `switch` with an empty case, or that has `.hidden()` or no view at all.** Leave such rows out before: `for chat in chats.filter(chat => chat.isOpen) key chat.id`. An `if` beside other views in the row is fine.
- **A `ScrollView` in something else that scrolls the same way**, unless it or a view between them has a height. A list in a `Pager` counts too: a `Pager` in what scrolls down needs a height if one of its pages scrolls.

## A page that scrolls

### `ScrollView`

```text
ScrollView(Axis = .vertical, anchor: ListEnd = .start, offset?: $number) { … }
```

Scrolls what is in it, and builds all of it. Use it for a page of settings or a long text. It takes `.horizontal` and `anchor:` as a list does, and [no axis that is worked out](../../instead.md#lists).

`offset:` writes how far it is scrolled into a state, and not into a part of one. The other way, use [`scroll.to`](#scrollto).

<!--
hides Line by line
scroll 100
shows Line by line
-->
```loom
state offset = 0.0

ZStack(alignment: .top) {
    ScrollView(offset: $offset) {
        for n in range(50) { Text("Line \(n)").padding(8) }
    }
    if offset > 0 { Text("Line by line").background(.card) }
}
```

## Headers

### `.sticky`

```text
.sticky(StickyEdge = .top)
```

A view that stays at the top while the rows after it scroll away under it. It goes when the next sticky row comes, or when the list ends.

<!--
given days [{"name": "Monday", "notes": ["Bread", "Salt"]}, {"name": "Tuesday", "notes": ["Milk"]}]
shows Monday
shows Milk
-->
```loom
type Day { name: string, notes: [string] }

component Notes(days: [Day]) {
    List {
        for day in days key day.name {
            Text(day.name).padding(8).background(.card).sticky()
            for note in day.notes { Text(note).padding(8) }
        }
    }
}
```

## More rows

### `.onLoadMore`

```text
.onLoadMore(ListEnd = .end, within: number = 800, when: bool = true) { … }
```

Runs when the end of a list comes near: `within:` says how near, in points. `when:` turns it off, for a list that has no more. `.start` [doesn't work](../../instead.md#lists).

- **On a `List`,** it runs again when the number of rows has changed, or when `when:` was `false` and is `true` again. A `false` that is over before the page is drawn doesn't count. The list's own end counts, also in a `ScrollView` with more below the list. The rows come from a `for` that stands in the list itself, or in an `if` there. A `for` in another `for`, as for days with their notes, [doesn't work](../../instead.md#lists).
- **On a `ScrollView`,** `when:` can't be left out. It says that there is more and that nothing is on its way, as in `when: hasMore && !isLoading`. The block runs again when that was `false` and is `true` again. So the app sets `isLoading` to `true` when it's asked, and to `false` after the answer, also after one without rows.

<!--
given posts [{"id": 1, "text": "Hello"}]
given hasMore true
tells emit more[]
-->
```loom
type Post { id: int, text: string }

component Feed(posts: [Post], hasMore: bool) {
    event more()

    List {
        for post in posts key post.id { Text(post.text).padding(12) }
    }.onLoadMore(within: 600, when: hasMore) { emit more() }
}
```

Several lists in one `ScrollView`, loaded one after the other:

<!--
given hasMore true
tells emit more[]
-->
```loom
component People(friends: [string], others: [string], hasMore: bool, isLoading: bool) {
    event more()

    ScrollView {
        Text("Friends").bold()
        for name in friends key name { Text(name).padding(8) }
        Text("Others").bold()
        for name in others key name { Text(name).padding(8) }
    }.onLoadMore(when: hasMore && !isLoading) { emit more() }
}
```

Three things to know about `when:` on a `ScrollView`:

- **It has to become `false` when there is no more,** and also when loading fails and shouldn't be tried again at once. Otherwise the block runs again as soon as `isLoading` is `false`.
- **An answer that is there at once counts too.** The app may set `isLoading` to `true` and back before the page is drawn. Then something else that the page shows has to change as well, as new rows do. If nothing has, such as after a second failure with the same message, the block waits for the next answer.
- **For such an answer, `when:` has to read a `bool`, a number, a `string` or `nil`.** A list or a record doesn't count, and neither does a field in one: write `isLoading`, and not `feed.isLoading`.

## Rows that move

### `.contentAnimation`

```text
.contentAnimation(curve)
```

Views that come, go, or move inside make room for each other, rather than jump. It stands on the outermost view of the page, with [`.easeOut`](motion.md#curves) and a time that is written out. Elsewhere, and with another curve, it [doesn't work](../../instead.md#lists).

### `.onMove`

```text
.onMove { e => … }
```

Goes on a `for` whose rows stand below each other, and lets the user drag them to another place, with the mouse, or with a finger or a pen that has held the row for a moment. It gets keys: `e.key` is the row that was dragged, and `e.before` the one that it now stands before, or `nil` at the end. The list itself hasn't changed yet, so the block does that:

<!--
drag 10 20 0 60
wait 1
frame Salt: _ 0 _ _
frame Bread: _ 44 _ _
-->
```loom
type Task { id: int, title: string }

component Tasks {
    state tasks = [Task(id: 1, title: "Bread"), Task(id: 2, title: "Salt")]

    func place(id: int?) -> int = id == nil ? tasks.count() : tasks.findIndex(task => task.id == id)

    List {
        for task in tasks key task.id {
            Text(task.title).padding(12)
        }.onMove { e =>
            tasks.move(from: place(e.key), before: place(e.before))
        }
    }.contentAnimation(.easeOut(0.2))
}
```

### `.movable`

```text
.movable(bool = true)
```

With `false` on a row, that row can't be dragged.

### `.moveHandle`

```text
.moveHandle(bool = true)
```

Goes on a view inside a row of a `for` with `.onMove`, and makes it the place to drag the row by. A row that has one is lifted only there. A finger or a pen on it lifts the row as soon as it moves, without holding it first. Anywhere else on the row a finger scrolls the list, as without `.onMove`. So a handle suits rows that are mostly controls:

<!--
drag 10 20 0 60
wait 1
frame Bread: _ 12 _ _
drag 384 20 0 60
wait 1
frame Salt: _ 12 _ _
frame Bread: _ 56 _ _
-->
```loom
type Task { id: int, title: string }

component Tasks {
    state tasks = [Task(id: 1, title: "Bread"), Task(id: 2, title: "Salt")]

    func place(id: int?) -> int = id == nil ? tasks.count() : tasks.findIndex(task => task.id == id)

    List {
        for task in tasks key task.id {
            HStack {
                Text(task.title).grow()
                Text("=").moveHandle()
            }.padding(12)
        }.onMove { e =>
            tasks.move(from: place(e.key), before: place(e.before))
        }
    }
}
```

- With `false` it is no handle. A row without one is dragged by any part of it.
- It can stand in a component that the row uses, and belongs to the nearest row around it whose `for` has `.onMove`.
- Outside of such a row it does nothing, and you get no error.
- Put it on a picture or a text, not on a control: `Button("Move")`, `CheckBox($isOn)`, a `TextField` or a `Slider` as the handle lifts nothing. A `Spacer()` lifts nothing either.
- A hidden handle still counts: a row that has only that one can't be dragged. A disabled one still lifts it. To keep a row in place, write [`.movable(false)`](#movable).

## Swipe actions

### `.reveal`

```text
.reveal(leading?: [RevealAction], trailing?: [RevealAction], edge: number = 0, trailingInset: number = 0, style?: string, surface?: color, surfaceRadius: number = 14, surfaceInset: number = 3)
```

Actions that show when a row is pulled sideways, before it and after it. The app draws them. Each is a `RevealAction`: an `id`, a `title` or an `icon`, and its colors. `destructive: true` sets one apart, and `fill: true` slides the row away.

- `edge:` is how near to the side of the row the pull has to begin. `0` is anywhere.
- `trailingInset:` leaves that much room after the last action.
- `style: "pills"` makes all as wide as the widest title.
- `surface:`, `surfaceRadius:` and `surfaceInset:` are the color, the corners and the margin of what lies behind the row.

### `.onReveal`

```text
.onReveal { action => … }
```

Runs with the `id` of the one that was chosen.

<!--
given chats [{"id": 1, "title": "Ann"}]
shows Ann
draws Archive
-->
```loom
type Chat { id: int, title: string }

component Chats(chats: [Chat]) {
    event archive(id: int)

    List {
        for chat in chats key chat.id {
            Text(chat.title)
                .padding(16)
                .reveal(trailing: [RevealAction(id: "archive", title: "Archive")])
                .onReveal { action =>
                    if action == "archive" { emit archive(chat.id) }
                }
        }
    }
}
```

## Pages to swipe

### `Pager`

```text
Pager($string | int | T) { … }
```

Shows one of its views at a time, and a swipe turns to the next. The state holds the key of the page, as its `for` says, or its number, from 0, when the pages stand there one by one. Pages with an `.id`, an `if` among them, or a `for` beside another page [don't work](../../instead.md#placing).

Without a height of its own, it is as high as the page it shows, up to the space that is left. While it turns, its height goes from that of one page to that of the other, and what stands below moves along. Where the pages should all have the same room, or it should fill its place, give it a `.frame(height:)` or `.grow()`.

Without a width, as in an `HStack`, it takes the width that the others leave. The width doesn't follow the page as the height does, because then the text would wrap anew in every frame of a turn. Where the app gives none either, as in a popup, it gets as wide as the window in an app that shows its pages in XAML, and 2,000 in others. So give a `Pager` in a popup a width. Give one in a `ViewThatFits` a width too: without one it asks for the whole window's, and doesn't fit in anything narrower.

Of the pages of a `for` it builds only those near the one it shows: that page and the next one on each side. Pages written one by one are all built.

**What would build every page of a `for` doesn't compile**, unless the loop has at most 50 rounds, as over `photos.slice(0, 20)`:

- **A page that is only an `if` without `else`, or a `switch` with an empty case, or that has `.hidden()` or no view at all.** Leave such pages out before, as in a list.
- **A page of several views, or a `for` in the `for`.** Put a `VStack` around what belongs on one page.
- **A `for` beside other pages or in an `if`**, as a `Group` or a component can bring it. Go through one list of all the pages, or put the `if` around the `Pager`.

<!--
shows Page 1 of 2
scroll 400
shows Page 2 of 2
-->
```loom
state page = 0

VStack {
    Pager($page) {
        Text("Welcome")
        Text("Choose a name")
    }.frame(height: 200)
    Text("Page \(page + 1) of 2")
}
```

## Scrolling from an action

### `scroll.to`

```text
scroll.to(string, ScrollPlace = .nearest, animated: bool = true)
scroll.to(string, row: T, ScrollPlace = .nearest, animated: bool = true)
scroll.to(string, offset: number, animated: bool = true)
```

Scrolls to the view with that [`.id`](layout.md#id), once the action's changes are on the page. The place is where it comes to stand: `.nearest` scrolls only as far as needed. For a list or a scroll view, `.start` and `.end` are its ends, and `offset:` is a number of points from its start. `row:` is the key of a row in it, as the row's `for` gives it.

<!--
tap Jump
tells scroll 400
tap Middle
tells scroll 9726
shows Line 500
-->
```loom
VStack {
    List {
        for n in range(1000) key n * 10 { Text("Line \(n)") }
    }.id("lines").grow()
    HStack(spacing: 8) {
        Button("Top").onTap { scroll.to("lines", .start) }
        Button("Jump").onTap { scroll.to("lines", offset: 400, animated: false) }
        Button("Middle").onTap { scroll.to("lines", row: 5000, .center, animated: false) }
    }
}
```

- `row:` takes the key, not the place in the list: `5000` is line 500 here. It finds a row that isn't on the screen yet, too. The rows need no `.id`. The id in front is that of the list, or of any view around the `for`.
- A `for` without a `key` has its items as the keys: `for name in names` is scrolled with `row: "Ann"`.
- If several `for`s in it have the key, the first one counts. If none has it, nothing happens, and you get no error.
- A key that no row has makes it look through the whole list. In a long list of the app's, it reads 10,000 rows at most, unless the app says where the row is. So a row further down isn't found.

**A `for` inside a row of a `List`** is searched only when that row is near the screen, since the others aren't built. So the notes of a day further down aren't found. Make one flat list, in which some rows are headings. Or scroll to the outer row first, wait until it is there, and then go to the inner one:

<!--
hides Note 615
tap Go to it
wait 1
shows Note 615
-->
```loom
VStack {
    List {
        for day in range(40) key "day \(day)" {
            Text("Day \(day)").padding(8)
            for n in range(20) key day * 20 + n { Text("Note \(day * 20 + n)").padding(40) }
        }
    }.id("notes").grow()
    Button("Go to it").onTap {
        scroll.to("notes", row: "day 30", .start, animated: false)
        await sleep(0.1)
        scroll.to("notes", row: 615, .start, animated: false)
    }
}.fillHeight()
```

## The edges

### `.contentInsets`

```text
.contentInsets(top: number = 0, bottom: number = 0)
```

Room before and after what scrolls, inside of it, as under a bar that lies on top. On what scrolls sideways it [doesn't work](../../instead.md#lists).

### `.scrollBar`

```text
.scrollBar(ScrollBarShown = .automatic, top: number = 0, bottom: number = 0)
```

`.scrollBar(.hidden)` leaves it out. `top:` and `bottom:` make it shorter at that end.

### `.elastic`

```text
.elastic(bool = true)
```

With `false`, it can't be pulled past its ends.

```loom
List {
    for n in range(100) { Text("Line \(n)") }
}
.contentInsets(top: 48)
.scrollBar(top: 48)
.elastic(false)
```
