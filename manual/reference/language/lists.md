<!-- verified=68e82b7 sources=page/src/layout.rs page/src/items.rs page/src/heights.rs page/src/view.rs page/src/view/lists.rs page/src/drawing.rs page/src/pointer.rs compiler/src/codegen/views.rs compiler/src/codegen/modifiers.rs compiler/libraries/scroll.json include/loom.h -->
# Lists and scrolling

Scroll views, lists, grids, pagers, and long lists that the app gives. Read it before you show more rows than fit on screen, or when a list should build only the rows near what is on screen.

## Scroll views

`ScrollView { ... }` scrolls its content up and down, and `ScrollView(.horizontal) { ... }` sideways. The app does the scrolling, and tells the engine where each scroll view is.

```loom
ScrollView {
    VStack(spacing: 8) {
        for i in range(30) key i {
            Text("Row \(i)").frame(height: 32)
        }
    }
}
```

| Argument | What it does |
| --- | --- |
| `.horizontal` | Scrolls sideways. |
| `offset: $y` | The engine writes how far the view is scrolled into the state `y`, in points from the top, or from the leading edge when horizontal. Setting `y` doesn't scroll: use `scroll.toOffset`. |
| `anchor: .bottom` | Content shorter than the view sits at its bottom. The view starts at the bottom, and stays there as content grows, until the user scrolls up. For chats. |
| `reveal: id` | Horizontal only. Scrolls so that the view with that `.id` is shown, whenever `id` changes or the content's width does. |

A `.onChange` block on a scroll view runs as it scrolls. `.geometry($g)` on it writes a record with `x`, `y`, `contentWidth`, `contentHeight`, `fromBottom` and `fromTrailing`, besides the `width`, `height`, `rootX` and `rootY` every view has.

| Modifier | What it does |
| --- | --- |
| `contentInsets(top:, bottom:)` | Space before and after the content, inside the scrolled area. Vertical scroll views only. |
| `scrollerInsets(top:, bottom:)` | Shortens the scroll bar at each end. Vertical scroll views only. |
| `scrollIndicators(false)` | Hides the scroll bar. |
| `elastic(false)` | No bounce at either end. `elastic("none")` says the same; `elastic("top")` and `elastic("bottom")` leave the bounce at that end only. |

A wheel over a horizontal scroll view scrolls it only sideways, or with Shift. A vertical wheel there scrolls what is around it. See [input](input.md) for the wheel, `swallowsScroll` and `blocksPaging`.

## Lists

`List { ... }` lays its rows out one under the other, like a `VStack` with spacing 0. Inside a `ScrollView`, a `for` in a `List` is lazy: the engine builds only the rows near what is on screen. `List(.horizontal)` is the same sideways, in a `ScrollView(.horizontal)`.

```loom
type Chat { id: int, title: string }

state chats: [Chat] = []

ScrollView {
    List(spacing: 1) {
        for chat in chats key chat.id {
            Text(chat.title).padding(h: 16, v: 12).onTap { emit("open", chat.id) }
        }
    }
}
```

`List(spacing:)` sets the gap between rows. `LazyVStack` is another name for `List`, and `HList` and `LazyHStack` for `List(.horizontal)`.

### Which rows are built

A `for` builds a row for each item only where it isn't lazy. It is lazy when the nearest view around it that has a layout of its own is a `List`, a horizontal list or a `LazyGrid`. It doesn't matter where the items come from: a state, a source or the app.

| The `for` is | Rows built |
| --- | --- |
| In a `List` or `LazyGrid` inside a `ScrollView` | Those near the place the list will rest: from a screen and a half above it to two and a half below. Rows beyond two screens above and three below are dropped. |
| In a `LazyGrid`, or a `List` with `columns:`, with `.section` rows, over a list of the page's own | Every row. |
| In a `VStack` or anything else | Every row, up to 100,000. |

A row that isn't built takes the average height of the rows measured, or 44 points before any is. When rows above what is on screen change, what is on screen stays where it is.

The compiler warns about a `for` that builds every row from a list whose length it can't bound, outside a `List`. Put it in a `List`, or bound it with `slice(items, 0, 50)`.

Until the app gives the page its theme, every row is built, since there is no screen yet to build near.

### Keys

`for item in items key item.id` gives each row a key. The engine follows a row by its key when the list changes: a row that keeps its key keeps its views, its state and its height, and only the rows added, removed or moved are built and measured again. Without `key`, a row's key is its item's `id` or `key` field, or else its position, and a row inserted at the top then looks like a change to every row below it.

Keys in a list should be unique and stay the same for the same item. More than 32 separate changes in one update are taken as one change from the first to the last, and the rows between are measured again.

## Grids

`LazyGrid` lays its rows out in columns, and is lazy like a `List`. `LazyVGrid` is another name for it.

```loom
type Photo { id: int }

state photos: [Photo] = []

ScrollView {
    LazyGrid(minCellWidth: 96, spacing: 2, cellHeight: 96) {
        for p in photos key p.id {
            Rect().fill(.gray).onTap { emit("open", p.id) }
        }
    }
}
```

| Argument | What it does |
| --- | --- |
| `columns: n` | `n` columns, 1 to 64. The first argument without a label is `columns`. |
| `minCellWidth: w` | As many columns as fit cells at least `w` points wide, 1 to 64. |
| `spacing: s` | The gap between columns, and between rows unless `rowSpacing` is given. 8 when left out. |
| `rowSpacing: s` | The gap between rows. |
| `cellHeight: h` | Every cell is `h` points high. Without it, a row is as high as its tallest cell. |

A grid needs `columns:` or `minCellWidth:`.

## Sections and sticky headers

`.sticky(true)` on a row keeps it in sight at the top of the vertical scroll view around it, below the top inset, while the rows after it scroll under it. The next sticky row pushes it away, and so does the end of the list. `.sticky("fixed")` is never pushed away. A sticky row is above the rows beside it, for the eye and for a tap.

`.section(true)` marks a row as a section header. In a `LazyGrid`, a section or sticky row takes the whole width.

```loom
type Item { id: int, title: string, first: bool, day: string }

state items: [Item] = []

ScrollView {
    List {
        for item in items key item.id {
            VStack(spacing: 0) {
                if item.first {
                    Text(item.day).padding(8).sticky(true)
                }
                Text(item.title).padding(12)
            }
        }
    }
}
```

When the header above the top row isn't built, the engine reads up to 1,000 rows above it to find it, and builds only the header.

## Scrolling from the page

The `scroll` library scrolls a scroll view from an action. The scroll happens after the action's changes are laid out, so a row that the action adds can be the target. A row of a lazy list that isn't built yet is built first. Ids are `.id(...)` values, and a call with an id that no view has does nothing.

| Function | What it does |
| --- | --- |
| `scroll.to(id)` | When `id` names a `ScrollView`, scrolls to its top. When it names a view inside one, scrolls only as far as needed to show it. |
| `scroll.to(id, anchor)` | For a `ScrollView`: `"top"` or `"bottom"`, `"leading"` or `"trailing"` for a horizontal one. For a view inside one: `"nearest"`, `"top"`, `"center"` or `"bottom"`. |
| `scroll.to(id, row, edge)` | When `id` names a `List` or `LazyGrid` and `row` is a number: scrolls to that row. `edge` is `"nearest"` (the default), `"top"`, `"center"` or `"bottom"`. |
| `scroll.to(id, anchor, animated)` | The same, without animation when `animated` is false. After a row and an edge, `animated` is the fourth argument. |
| `scroll.toOffset(id, offset)` | Scrolls the `ScrollView` to `offset` points from its top, clamped to its content. When `id` names a view inside one, scrolls to `offset` points from the start of that view. |
| `scroll.toOffset(id, offset, animated)` | The same, without animation when `animated` is false. |
| `scroll.toRow(id, key, edge)` | Scrolls to the row with that key, in the view that `id` names or in any `for` below it. `edge` is as for a row's number. Does nothing without such a row. |
| `scroll.toRow(id, key, edge, animated)` | The same, without animation when `animated` is false. `scroll.toRow(id, key, false)` leaves out the edge. |

A scroll animates unless `animated` is false. `scroll.to(id, "bottom")` also pins a `ScrollView(anchor: .bottom)` to the bottom again.

The key for `scroll.toRow` is what the row's `for` gives after `key`. When rows of several `for`s have it, the first `for` in the page wins, and the rows of a `for` go before the rows inside them. In a list whose rows the app holds, a row that is built goes before one that isn't. Lists inside a row that isn't built aren't searched. A row that shows nothing is passed over, except in a `List`, `HList` or `LazyGrid`: there the page goes to where the row would be. In a list whose rows the app holds, a row that isn't built is found where the app says it is. When the app doesn't say, it's found only among the first 10,000 rows ([what it costs](functions.md#scroll)).

```loom
import scroll

type Message { id: int, text: string }

state messages: [Message] = []

VStack {
    ScrollView(anchor: .bottom) {
        List(spacing: 4) {
            for m in messages key m.id {
                Text(m.text).padding(8)
            }
        }
    }.id("chat")
    Button("Newest") { scroll.to("chat", "bottom") }
}
```

A scroll to a row of a long list aims at an estimate, builds the rows there, and corrects itself once they are measured.

## Loading more

`.loadMore(...)` on a vertical `ScrollView`, or on a view inside one, runs the page's `on loadMore(id)` when the end comes near. On the `ScrollView` that is the end of all that scrolls. On a view inside it, such as one of two lists, it is the end of that view, and nothing runs while that end is above what is visible.

| Label | Default | Meaning |
| --- | --- | --- |
| `id` | `"list"` | The name passed to `on loadMore`. |
| `threshold` | 1500 | How near the end, in points, it runs. |
| `hasMore` | `true` | `false` stops it. Set it to false when there is no more, or when loading fails and shouldn't be tried again at once. |
| `loading` | `false` | `true` while the page is loading. |
| `token` | none | A value that changes when the list does. |
| `enabled` | `true` | `false` stops it. |

It runs once, and runs again only after `loading` has gone from true to false, or after `token` has changed. Give it `loading`, or a `token` that changes with every load: `token: count(rows)` alone doesn't notice a refresh that brings as many rows as before.

The rows may also be there at once, so that the page sets `loading` to true and back before it is drawn. With `loading` and without a `token`, that counts too, when both of these are so:

- **A state that `.loadMore` reads** was set, and has the value again that it had when `.loadMore` ran. Only a boolean, a number, a string or `nil` counts, also through a `let`, not a field of a list that is a state: give a `loading: tab.busy` of such a list a `token`.
- **What the page shows** is no longer the same. So set the rows before `loading` goes back to false, or give a `token`.

After a failure at once it runs again only if the page then shows something else than when it ran, so a second failure with the same message ends it. A page that shows something that changes by itself, such as a clock or the number of tries, asks again after each failure at once: set `hasMore` to false when loading fails.

Each view counts for itself, so two lists without an `id` don't disturb each other; the page still needs an `id` to tell which one asks. It can stand on the last row alone, and runs again for each new last row. When many rows share one `loading`, each of them near the end runs it when `loading` ends, so put `.loadMore` on the list or on its last row.

A view that has gone and comes back runs again if another view with the same `id` ran in the meantime. That counts for a row that scrolls out of a `List` too: give each row an `id` of its own where it must run only once. That keeps about 135 bytes for each row until the page closes, or about 185 with `loading` and no `token`, and 16 more for each further state that `.loadMore` reads.

```loom
type Post { id: int, text: string }

state posts: [Post] = []
state loading = false

on loadMore(id) {
    loading = true
    emit("more", id)
}

ScrollView {
    List {
        for p in posts key p.id {
            Text(p.text).padding(12)
        }
    }
}.loadMore(id: "feed", threshold: 600, loading: loading)
```

The app sets `posts` and `loading` back to false when the rows arrive.

## Swipe actions

`.reveal(leading:, trailing:) { ... }` gives a row actions that a sideways swipe uncovers, such as Pin or Archive. The app draws them and tells the engine which one was chosen, and the block runs with `action`, the id of that one. On Windows they aren't drawn yet, from left to right or from right to left.

```loom
type Chat { id: int, title: string }

state chats: [Chat] = []

ScrollView {
    List {
        for chat in chats key chat.id {
            Text(chat.title).padding(16)
                .reveal(leading: [["id": "pin", "title": "Pin"]], trailing: [["id": "archive", "title": "Archive", "destructive": true]]) {
                    emit("swiped", chat.id, action)
                }
        }
    }
}
```

Each action is a record:

| Field | Meaning |
| --- | --- |
| `id` | What the block gets as `action`. |
| `title`, `icon` | What it shows. |
| `color`, `iconColor`, `textColor` | Its colors, by name. |
| `destructive` | The action at the edge, which stays apart from the others. |
| `fill` | Slides the row out, for an action that removes it. |

| Label | Meaning |
| --- | --- |
| `leading`, `trailing` | The actions on each side. |
| `edge` | A swipe must start this many points from the row's edge. 0, the default, is anywhere. |
| `trailingInset` | The trailing actions stop this many points short of the row's side. |
| `style` | `"pills"` makes every action as wide as the widest title. |
| `surface`, `surfaceRadius`, `surfaceInset` | A color behind the row as it slides, its corner radius (14 when left out) and its inset (3). |

A swipe all the way runs the first leading action or the last trailing one. A row has swipe actions only when it has a block. A field never does. `.onReveal { ... }` is the same block written as a modifier of its own.

## Pagers

`Pager` shows one page at a time, and a swipe turns to the next. Its children are the pages.

```loom
state page = 0

VStack {
    Pager(selection: $page) {
        Text("One")
        Text("Two")
        Text("Three")
    }.frame(height: 200)
    Text("Page \(page + 1) of 3")
}
```

`selection: $page` is the page shown. When a swipe settles on a page, `page` changes, and when the page sets it, the pager turns. `selection:` can also be a value, with `.onChange { ... }` reading `newValue`: then the pager turns back unless the page changes the value.

`.onPage { ... }` runs while the pager moves, with `position` the page it is at as a fraction and `animated` false, and once it settles, with the whole page and `animated` true.

Only the page on screen has Tab stops.

## Long lists from the app

A long list, such as all of a user's chats, stays with the app. The app gives the page only its length. The engine asks the app for the rows it needs, a range at a time, and the app says when rows are added, removed or moved. There is no limit but memory: 2^28 rows on a 32-bit system, 2^60 on a 64-bit one.

The page declares the state as any list, and the app sets it to its long list:

```loom
type Chat { id: int, title: string }

state chats: [Chat] = []

ScrollView {
    List {
        for chat in chats key chat.id {
            Text(chat.title).padding(12)
        }
    }.id("chats")
}
```

A page can loop over a long list and read its `count`, nothing else. It can't sort, filter or index it: the app does that. Keep its `for` in a `List` or `LazyGrid`: anywhere else it builds every row, up to 100,000.

A row removed and added in the same change with the same key keeps its views and its height. `scroll.to("chats", 500, "center")` scrolls to row 500.

## Reordering

`.onMove { ... }` on a `for` lets its rows move. The block runs with `from`, the row's index in the list before the move, and `to`, its index after it. It doesn't run when a row lands where it started.

```loom
type Folder { id: int, title: string, fixed: bool }

state folders: [Folder] = []

ScrollView {
    List {
        for folder in folders key folder.id {
            Text(folder.title).padding(12).moveDisabled(folder.fixed)
        }.onMove {
            folders.move(from: from, to: to)
        }
    }
}
```

- **The loop needs a key that follows its item**: `key folder.id`, or items with an `id` or `key` field. Without one the page doesn't compile.
- **The new order holds until the update after the block has finished**, awaits included. Then the list's own order shows, so the block sets the list, or tells the app to: a row the block didn't move slides back.
- **A row moves only within its run**: `.moveDisabled(cond)` on a row's top element keeps it in place, and so do `.section()` and `.sticky()` rows. No row moves into or across one. If the page fixes a row that the dragged row has passed, the slot goes back to before it; if it fixes the dragged row, the row goes back to where it started.
- **Only the loop's rows slide**, for 0.25 s on the default curve, whatever the page's `structuralAnimation`. With less motion they jump.
- **The list can change while a row lands.** Rows added, removed or changed elsewhere move `from` and `to` with them, and the row stays beside the same rows. If its own row goes away, the move ends.
- **A list the app holds, a long list included, is moved by the app**: `.onMove { emit("moveFolder", from, to) }`. The app sends the move back as one change in two parts, `{from, 1, 0}` and `{to, 0, 1}`, before the next update, and the engine takes it as the end of the move. It builds no row and reads one again, once for each drop: the row at `to`, since a new row in that place, or new content in the same one, looks no different to it. A long list is read once at the drop, for the rows between `from` and `to`, to find a row that can't move.

### Dragging a row

A row is dragged with the left mouse button, a finger or a pen, pressed anywhere on it but a control, a field, a link or a view with its own `onDrag`. An element of the app's own that takes the press, such as a slider, doesn't lift its row either; one that the app only draws, such as a sticker, does. Once the row lifts, the press doesn't tap, and the row loses its pressed look.

- **The mouse lifts the row by moving** the drag distance in any direction. That distance is 3 points, unless the app's theme gives another: on Windows it is the system's, normally 4.
- **A finger or a pen lifts it by holding still** for 0.35 s, unless the app's theme gives another time, and the row lifts before the finger moves. Until then the list scrolls with the finger as it does without `.onMove`: a finger that moves more than 10 points before the hold lifts nothing. The row stays where it is as it lifts, also under a finger that has moved a little, and follows the finger from there. After it, the list doesn't scroll with that finger until it is up, also when the drag has been cancelled.
- **A row with an `.onMenu`, its own or one around it, opens it when the finger or the pen goes up without having moved** the drag distance ([input](input.md)). Until it has moved that far, a finger near the end of a list doesn't make it scroll.

**`.moveHandle()` on a view inside a row makes it the place to lift the row by.** A row that has one is lifted only there, by the mouse too, and anywhere else on it a finger scrolls the list and a tap taps, as without `.onMove`. A finger or a pen on a handle never scrolls the list: it lifts the row by moving the drag distance, with no hold. Only a XAML `ScrollViewer` around the whole page still takes that finger. Use one for rows that are mostly controls and fields, such as the tasks of a checklist:

```loom
type Task { id: int, title: string }

state tasks: [Task] = []

ScrollView {
    List {
        for task in tasks key task.id {
            HStack {
                Text(task.title).grow(1)
                Image("handle").frame(width: 24, height: 24).moveHandle()
            }
        }.onMove {
            tasks.move(from: from, to: to)
        }
    }
}
```

A handle lifts the nearest row around it that belongs to a loop with `.onMove`. Resting on it first runs no `onLongPress` and opens no menu, and the row can still be lifted ([input](input.md)). A press on it that doesn't move is a tap, as anywhere else on the row. `.moveHandle(false)` is no handle. A hidden or disabled handle still is one, so a row with nothing but a hidden handle can't be lifted; `.moveDisabled(…)` says it better.

From the lift to the drop:

- **The lifted row follows the pointer up and down**, inside the list's frame and within the part of the list on screen. It is drawn above the list, sticky rows included, with a shadow that fades in over 0.15 s, and it doesn't grow. **It is solid**: its own colors lie on those of the views around the list, and those on the theme's color `background`, so the row looks as it does at rest and the rows under it don't show through. It follows those colors when they change. If a view around the list has a material, only its color counts, and of a gradient the average of its colors. A color that a view beside the list draws, such as a `Rect` under it in a `ZStack`, doesn't count: put it on a view around the list instead. A row with a material of its own keeps it, and an `opacity` of the page's still lets the rows through. Without an opaque color behind the list, from a view around it or the theme, the row keeps its own background, or takes the least translucent one around the list if it has none, and lets through what those let through. A row with no corners of its own takes those of the nearest view around it that clips. A 0.2 s spring makes up the drag distance, so the row doesn't jump at the lift. The app's own elements and text fields lie above everything the page draws, so a lifted row passes under them.
- **The slot moves when the row's centre reaches the middle of the row beside it.** Where the row touches the start or the end of the list itself, it takes the first or the last place at once, so a tall row gets there among low ones too. The edge of the screen doesn't count while the list can still glide. The other rows slide out of the way, and the slot shows what is behind the list. A row that draws nothing is passed together with the row beyond it.
- **Near either end of a list that scrolls, the list glides.** Each end has a zone a fifth of the part of the list on screen, at most 64 points. The deeper the pointer is in it, the faster the list moves: with the square of the depth, up to 1,500 points a second at the edge and past it. The list stops when the pointer leaves the zone, at the list's own start or end, when the slot reaches a row that can't move or the loop's last place with other views beyond, and at the drop. It goes no further than the end of the list: what comes after the list doesn't scroll into sight. The row stays under the pointer, and its slot follows the rows that pass under it. Another scroll of the list, by the wheel, a key or the page, plays to its end first; then the list glides on if the row is still held near an end.
- **At the drop the block runs**, if the slot is not where the row started, and the row moves from where it is drawn to its slot in 0.25 s while its shadow fades. It stays solid and above the other rows for those 0.25 s, also when the page moves it again on its way and it takes longer.
- **Escape, a cancelled pointer and another pointer's press cancel the drag**, Escape only while the page has the keyboard. The row goes back to where it started, and the block doesn't run. A view has one drag at a time.
- **Nothing else reacts while a row is lifted**: hover stays as it was, and the cursor is the arrow. After the drop both follow what is under the pointer again; after a finger's or a pen's, nothing is hovered.
- **With less motion** the rows jump to their places and the row lands at once. The shadow still shows.

`lifted` is true in the row being dragged and false in every other row, so a row can look different while it moves:

```loom
type Folder { id: int, title: string }

state folders: [Folder] = []

ScrollView {
    List {
        for folder in folders key folder.id {
            Text(folder.title).padding(12).opacity(lifted ? 0.9 : 1)
        }.onMove {
            folders.move(from: from, to: to)
        }
    }
}
```

It is known only in the rows of a loop with `.onMove`; a local named `lifted` hides it. A divider in a lifted row is hidden.

**Alt+Shift with an arrow key moves the row around the view that has the keyboard by one place**: Up and Down where the rows go down, Left and Right where they go across. Left and Right follow the screen, so from right to left Left moves a row later. Among loops inside one another, the nearest that goes along the key moves its row.

- **Each press is a whole move**: the block runs at once, the keyboard stays with the same view, and the list scrolls to keep it in view. A held key goes on moving the row. An app that changes the list later, not in the block, gets the same `from` and `to` again for a key pressed before it has.
- **A row stays where it is** when it is the loop's first or last, when it or the row beside it has `.moveDisabled(true)`, while a row is dragged, and while a block that awaits hasn't finished. `on key` doesn't get the key then either: along a loop with `.onMove` it is the engine's. It gets one that goes across the loop, and any in a view that is disabled.
- **A field keeps its keys**, so typing in a row moves nothing.
- **A row in which Tab stops at nothing takes the keyboard itself**, while it can be moved, so that the keys can reach it. A list of plain texts is a Tab stop with `.onMove`, and none without. Of several views at the top of a row, the first with a text or a label takes it, and never a control or a button there with `focusable(false)`. So Tab passes a row that is only such a view. Space and Return do what a click on such a row does, and so does a screen reader's press: they run the `.onTap` of the nearest view around it that has one or an `.onLongPress`. If there is none, or it has only `.onLongPress`, they do nothing, and the page gets the keys. On a row that is itself a control they do what they do on that control elsewhere, and run no `.onTap` around it: a `Toggle` flips or runs its own `.onTap`, a `ComboBox` opens, and a `Segments` without `.onChange` does nothing. A control that only shows a value, such as a `Progress` or a `Toggle` without a binding or an action, lets them through to the `.onTap` around it, like a text. A screen reader isn't offered the press on a disabled row, though a click there runs the outer `.onTap`.

A screen reader is told the same moves as actions of the row ([accessibility](accessibility.md)).

A pointer lifts a row only where the rows go down: in a `VStack`, a `ScrollView` or a vertical `List`, and the rows of a long list the app holds only in a vertical `List`. In a view with `.disabled(true)` it lifts none, and neither does a press that has run an `.onLongPress`, or one that began while the block of the move before still awaited. Anywhere else, such as in an `HStack`, a grid, a `Wrap` or a `List(.horizontal)`, a page with `.onMove` compiles without an error, but no pointer lifts its rows yet: a press on one does what it does without `.onMove`. In an `HStack` and a `List(.horizontal)` the keys and the actions move them; in a grid and a `Wrap` neither does yet. `list.move(from:, to:)` moves rows everywhere. The engine's scenarios move one with `move <id> <index>`.

## Not yet

These compile to an error that says they aren't supported yet: `hold`, `bendsBottom`, `rowHeight`. A `.section` row in a `LazyGrid` over a long list is not supported yet either; the compiler can't tell, since a list is known to be long only when the page runs.
