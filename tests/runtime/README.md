# Scenarios

A scenario is a page and the things that happen to it, one per line. A test runs each one through the engine and compares the results with those in `answers`. Most came from Swift Loom, which can't read the pages of the new language: a change to them is checked by hand. A scenario whose name starts with `old-` has a compiled page of the old language, in [`tests/compiler/older/runtime`](../compiler/older/README.md), for what the new one can't say.

```
page tests/runtime/pages/await.loom
send load [1]
answer api.fetch 10
time 0.5
```

Paths are from the top of the repository. Values are JSON: a number with a point or an exponent is a double, any other number an int.

| Line | What happens |
| --- | --- |
| `page <path>` | The page, or a compiled one if it ends in `.page`. |
| `prelude <path>` | A prelude to compile it with. |
| `older <property> {"<id>": <value>, …}` | The items with these `.id`s have a property as older compiled pages have it, also in place of the page's own. `"$name"` is a binding to that state. |
| `unsaid <property> {"<kind>": [<value>, …], …}` | The views of a kind lose a property that has one of these values, as in older compiled pages, where the engine fills it in. |
| `size <width> <height>` | The size of the view. Before the first step it is the size the page starts with; after, the view is resized. |
| `returns <function> <value>` | What one of the app's functions that answer at once returns. Others return `null`. |
| `send <handler> [<arguments>]` | The app sends an event. |
| `tap <id>` | The user taps the item with that `.id`. |
| `move <id> <index>` | The row of a loop with `.onMove` that holds the item with that `.id` moves to that index, as a finished drag does: the rows reorder and the block runs with the key of the row and of the one it now stands before. |
| `set <state> <value>` | The app sets a state slot. |
| `time <seconds>` | Time passes: timers, `time.sleep` and the time sources run in the order they are due. |
| `wait <seconds>` | The same, for an `await` timeout. Swift's timeouts don't follow its clock, so its harness waits that long. |
| `deliver <function> <value>` | The app delivers a new value to the latest subscription to that source. |
| `answer <function> <value>` | The app answers the oldest call to that function that is waiting, or `<function>#<n>` for the call numbered `n`. |
| `fail <function> <value>` | The same, with an error. |

A benchmark in `tests/benchmarks` also has `check <hash>`, the hash of its state at the end. Everything after `measure` is timed, and repeated as many times as `runs` says.

The benchmarks in `tests/benchmarks/opening` time opening a page: their `open` step reads the page's file again and makes a new view with the theme, the size and the state the last one had, and the update after it is the view's first. Only the engine's harness knows `open`, so Swift's doesn't run that folder.

The ones in `tests/benchmarks/keys` press keys: `key <name>` presses one, updates until nothing is owed, and scrolls where the page asks. Swift's harness doesn't know `key` either.

The ones in `tests/benchmarks/drag` drag a row with the mouse: `down <x> <y>`, `drag <x> <y>` and `up <x> <y>` send the left button's press, a move and the release, and an update after each. `repeat <n> <step>` stands for the step written `n` times. Swift's harness knows none of them.

The ones in `tests/benchmarks/chat` are a chat of invented messages, which `python messages.py .` in that folder writes: 400 in `messages.json`, and 60 in `article.json`, of which one is an article of 14,000 characters. They time opening the chat, scrolling and throwing it, a message arriving, a change of width, and scrolling onto the article. Three things are only for them. `long <state> ["<file>", <count>]` gives a long list the first `count` rows of a JSON file. `append <state> <count>` adds rows at its end, one at a time. `scrollup <points>` scrolls up from where the list is. Swift's harness doesn't run that folder.

`--steps` prints a third line, `<name> steps`, with the time of one step in nanoseconds: the median, the 95th percentile and the longest, then which step was the longest, counted from 0. Each step's time is its median over the rounds.

`--drawn` plays a scenario of the `chat` folder on Windows with the real renderer, off screen and at 150%, and prints the same four numbers for each part of a step: `engine`; `apply`, the renderer taking the update, text included; `commit`, the UI thread's time to hand it all to the compositor; and `together`. `first` has the three parts for the first messages in a new window, and `visuals` the visuals and surfaces at the end. The harness has no long lists, so the messages are a list in the page's state, and `engine` is higher than without `--drawn`. Photos have no files and draw nothing. `--emoji <file>` takes the emoji from that font instead of Windows' own, which matters: Windows' emoji are vector drawings and cost far more than bitmaps.

`loom-runtime-bench` prints a second line for each benchmark, `<name> work`, with the work its timed part did: the items described, the items measured, the texts measured, the rows prepared and the rows of the app that it read. A row is prepared when it is made, and when an update goes into it. [`work.txt`](../benchmarks/work.txt) has those five counts for every benchmark and `cargo test -p loom-bench --test work` checks them, so a change that does more work fails on any machine. `LOOM_WORK_WRITE=1` rewrites the file from the current run; read the diff before committing it.

Every library in `tests/compiler/libraries` and `libraries` is declared. The app's functions don't do anything: the answers list each call to them.

## The answers

After loading and after each line, the page updates, and the answer lists:

- Calls to the app: `call`, `await` and `cancel` with the call's number, `subscribe` and `unsubscribe`, and `emit` for an event the page doesn't handle.
- Each state slot that changed.
- `animation` and its duration, if the update asked for one.
- The whole tree of items, when anything in it changed. Each item has its node, its kind, its key, and its properties evaluated at that moment. A `for` has a `row` for each item.

Doubles are written as their bits, so that they compare exactly. Swift's timer handles contain a random UUID, so its harness numbers them in the order they appear.

## Layout

The scenarios in `tests/layout` have a `size`, and their answers give every item's frame instead of its properties: `x y width height`, from the top left of the page, to three decimals. Both sides measure text the same way, so that the frames compare:

- A character, as a Unicode scalar, is half the font size wide, and a line is 1.2 times the font size tall. The font size is 16 unless the page gives one.
- Lines break at spaces and at `\n`. A word longer than a line is broken where the line ends, and a line holds at least one character.
- `lineLimit` drops the lines after the limit.
- The first baseline is the font size from the top.
- An image is 4 more than the font size on each side.

The runtime's answers are in `tests/runtime/answers`, and the layout's in `tests/layout/answers`.
