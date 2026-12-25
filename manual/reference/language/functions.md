<!-- verified=68e82b7 sources=page/src/ops.rs page/src/builtins.rs page/src/standard.rs page/src/vm.rs page/src/machine.rs page/src/text.rs page/src/date.rs page/src/regex.rs page/src/json.rs page/src/color.rs page/src/library.rs page/src/time.rs page/src/view.rs page/src/host.rs compiler/src/codegen/exprs.rs compiler/src/parser.rs compiler/src/libraries.rs compiler/libraries docs/FEATURES.md include/loom.h -->
# Functions

Every function a page can call without writing it: the built-in functions, which need no import, and Loom's own libraries, which a page imports by name. Read it to find a function, its arguments, and what it gives back for input it doesn't expect.

## How to read this page

- A built-in function is called as `name(arguments)` or, with its first argument in front, as a method: `names.unique().join(", ")` is `join(unique(names), ", ")`.
- An argument with `?` may be left out.
- Built-in functions never stop a page. Input of the wrong kind gives `nil`, or the value the tables say. A text result longer than 1 MiB in UTF-8 is `nil`, and a list result has at most 100,000 items.
- Where a function takes a number, a string that holds one is read as that number: `round("3.6")` is 4.
- Values are true unless they are `nil`, `false`, `0`, `""`, `[]` or an empty record. `isEmpty` and the lambdas of `filter`, `any`, `all`, `count`, `find` and `findIndex` use this rule.
- A character is what the user sees as one: `count("😀a")` is 2. `count`, `substring`, `padStart`, `padEnd`, `indexOf` on text, `reverse` on text, `startsWith` and `endsWith` count in characters.

## Text

| Function | Other names | What it returns |
| --- | --- | --- |
| `count(text)` | `len` | The number of characters. |
| `utf16(text)` | `length` | The length in UTF-16 units, as an app counts a length limit: `utf16("😀a")` is 3. Not an index for `substring`. |
| `str(value)` | `string` | The value as text. `nil` is `""`, `true` is `"true"`, a list is `"[1, 2]"`, a record `"{a: 1}"`. |
| `upper(text)`, `lower(text)` | | The text in capitals or small letters, by Unicode's case mapping, the same in every language. Any other value is turned into text first. |
| `trim(text)` | | The text without white space at either end. |
| `isEmpty(value)` | | `true` when the value is not true by the rule above. |
| `contains(text, part)` | | `true` when the text holds `part`. `true` for `part` `""`. |
| `startsWith(text, part)`, `endsWith(text, part)` | | `true` when the text starts or ends with `part` on a character boundary: an `e` with an accent written after it doesn't start with `e`. `nil` when either isn't text. |
| `indexOf(text, part, from?)` | | The character index of the first `part` at or after `from` (default 0), or -1. `nil` when `part` isn't text, or the first argument is neither text nor a list. |
| `substring(text, from, to?)` | `substr` | The characters from `from` up to, not including, `to` (default the end). A negative `from` is 0, a `from` past the end gives `""`, a `to` before `from` gives `""`. |
| `padStart(text, width, pad?)`, `padEnd(text, width, pad?)` | | The text made `width` characters long by repeating `pad` (default a space) before or after it. Unchanged when it is already as long, or `pad` is `""`. |
| `split(text, separator)` | | A list of the parts between separators: `split("a,b,,c", ",")` is `["a", "b", "", "c"]`. `[text]` when there is no separator in it. `nil` for an empty separator or more than 100,000 parts. |
| `replace(text, old, new)` | | The text with every `old` replaced. Unchanged for an empty `old`. `nil` when any of the three isn't text. |
| `join(list, separator?)` | | The items as text, with the separator (default `", "`) between them. `""` when the first argument isn't a list. |
| `reverse(text)` | `reversed` | The characters in reverse order. |
| `format(template, values…)` | | The template filled in, as `l10n` fills a string the app doesn't know ([strings](#strings)). `nil` when the template isn't text. |
| `parseInt(value)` | | A whole number. A string is read after white space is trimmed, up to 32 characters, and must be a whole number: `parseInt("1.5")` is `nil`. A number is cut towards 0. |
| `parseDouble(value)` | | A number, from a string of up to 64 characters such as `"1e3"`, or from a number. `nil` for text that isn't a number, or a number that isn't finite. |

## Numbers

| Function | What it returns |
| --- | --- |
| `abs(n)` | The number without its sign. |
| `round(n)`, `floor(n)`, `ceil(n)` | The nearest whole number, the one below, the one above. `round` takes halves away from 0. |
| `min(a, b, …)`, `max(a, b, …)` | The smallest or largest argument. With one argument, a list, the smallest or largest item. `nil` for an empty list. |
| `clamp(n, low, high)` | `n` held between `low` and `high`. `nil` when `low` is above `high`, or with other than 3 arguments. |
| `fixed(n, digits)` | Text with exactly `digits` digits after the point, 0 to 10: `fixed(3.14159, 2)` is `"3.14"`. `"nan"`, `"inf"` and `"-inf"` for those numbers. |
| `compact(n)` | A short count: `"12.3K"` from 10,000, `"1.5M"` from a million, `"2.0B"` from a billion, one digit after the point. Below 10,000 the number itself. |
| `hex(n)` | The whole number in lower-case hexadecimal, `"-ff"` for -255. |
| `sin(x)`, `cos(x)`, `tan(x)` | In radians. |
| `atan2(y, x)` | The angle in radians. |
| `sqrt(x)` | `nil` below 0. |
| `pow(x, y)` | `x` to the power `y`. A whole number when both are whole, `y` isn't negative and the result is below 9 × 10^15. `nil` when the result isn't finite. |
| `random(seed, n?)` | A number from 0 up to, not including, 1, worked out from the whole number `seed`. With `n` above 0, a whole number from 0 to `n` - 1. The same seed gives the same number on every run and every machine, so a page can scatter or shuffle without a clock. |

## Lists

| Function | Other names | What it returns |
| --- | --- | --- |
| `count(list)` | `len` | The number of items. For a record, its number of fields. For anything else, 0. |
| `first(list)`, `last(list)` | | The first or last item. `nil` for an empty list or a value that isn't a list. |
| `contains(list, value)` | | `true` when an item equals the value. |
| `indexOf(list, value, from?)` | | The index of the first equal item at or after `from`, or -1. |
| `slice(list, from, to?)` | | The items from `from` up to, not including, `to`. Both are held inside the list. `nil` when the first argument isn't a list. |
| `range(n)`, `range(low, high)` | | `[0, 1, …, n - 1]`, or `low` up to `high` - 1. `[]` when the end isn't above the start. |
| `sum(list)`, `sum(list, "field")` | | The items added up, or their fields. 0 when the first argument isn't a list. |
| `sort(list)`, `sort(list, "field")` | `sorted` | A sorted copy: numbers and `true`/`false` by value, then text by its code points, then everything else in the order it came. With a field name, by that field. `sort(names, "lower")` sorts text ignoring case. `nil` when the first argument isn't a list. |
| `reverse(list)` | `reversed` | The items in reverse order. |
| `unique(list)` | | The first of each value: `unique([3, 1, 3.0])` is `[3, 1]`. `nil` when the argument isn't a list. |
| `zip(a, b)` | | Pairs, as long as the shorter list: `zip([1, 2], ["a"])` is `[[1, "a"]]`. `nil` when either isn't a list. |
| `chunk(list, size)` | | Lists of `size` items, the last one shorter: `chunk([1, 2, 3], 2)` is `[[1, 2], [3]]`. `nil` for a size below 1. |
| `filterEq(list, field, value)` | `where` | The records whose field equals the value. |
| `removeAt(list, index)` | | A copy without that item. The list unchanged for an index outside it. |
| `join(list, separator?)` | | See [Text](#text). |

## Records

| Function | What it returns |
| --- | --- |
| `keys(record)` | The field names, in the record's order. `[]` for anything else. |
| `count(record)` | The number of fields. |
| `contains(record, name)` | `true` when the record has a field of that name. |
| `mergeRecord(a, b, …)` | One record with the fields of all of them, 1 to 16; a later field wins. `nil` arguments are skipped. `nil` when an argument isn't a record, or the result has more than 256 fields. |

`{...a, b: 1}` spreads a record inside another ([expressions](expressions.md)).

## Functions that take a lambda

Each takes a list and a lambda, and calls the lambda for each item. The lambda gets the item and, if it names a second parameter, its index: `map(items, (x, i) => …)`. Given a record, they go through its fields as `{key, value}` records. Given anything else, they act as on an empty list. Instead of a lambda, a field name in quotes reads that field: `map(items, "title")` is `map(items, x => x.title)`.

| Function | Other names | What it returns |
| --- | --- | --- |
| `map(list, x => …)` | | A list of what the lambda returns. |
| `filter(list, x => …)` | | The items for which it returns a true value. |
| `count(list, x => …)` | `len` | How many items it is true for. |
| `sum(list, x => …)` | | What it returns, added up. |
| `any(list, x => …)` | | `true` when it is true for an item. `false` for an empty list. |
| `all(list, x => …)` | | `true` when it is true for every item. `true` for an empty list. |
| `find(list, x => …)` | `first` | The first item it is true for, or `nil`. |
| `findIndex(list, x => …)` | | The index of that item, or -1. |
| `sortBy(list, x => …)` | | The items sorted by what it returns, in the order `sort` uses. Items with equal keys keep their order. |
| `minBy(list, x => …)`, `maxBy(list, x => …)` | | The first item with the smallest or largest key. `nil` for an empty list. |
| `reduce(list, initial, (acc, x) => …)` | | `initial`, then what the lambda returns for each item from the one before. The lambda can name a third parameter, the index. |
| `groupBy(list, x => …)` | | A record of lists, one field for each key, in the order the keys first come. A key is used as text. `nil` when a key is `nil`, a list or a record. |

```loom
state people = [
    ["name": "Ann", "team": "Design", "age": 31],
    ["name": "Bob", "team": "Build", "age": 27],
    ["name": "Cid", "team": "Design", "age": 44]
]

VStack(spacing: 4) {
    Text(join(map(sortBy(people, p => p.name), "name"), ", "))
    Text("\(count(people, p => p.age > 30)) over 30")
    Text("Oldest: \(maxBy(people, p => p.age)?.name ?? "")")
    Text("Teams: \(join(keys(groupBy(people, p => p.team)), " and "))")
    Text("Years: \(reduce(people, 0, (total, p) => total + p.age))")
}
```

## Colors

A color is a string, so these return strings. How colors are written is in [colors](colors.md).

| Function | Other names | What it returns |
| --- | --- | --- |
| `color(c, opacity?)` | `colour` | The color with its opacity, held to 0 to 1, multiplied in: `color("#ff0000", 0.5)` is `"#ff000080"`, `color(.accent, 0.5)` is `"accent@0.5"`. |
| `color(light, dark, opacity?)` | `colour` | A color that is `light` in a light theme and `dark` in a dark one. |
| `hsl(h, s, l, a?)` | `hsla` | A color from a hue in degrees, saturation and lightness from 0 to 100, and an opacity from 0 to 1. `nil` with fewer than 3 arguments. |

`color` also takes its arguments by name: `color(light: "#1c1c1e", dark: "#f2f2f7", opacity: 0.5)`, with `alpha:` as another name for `opacity:`. It gives `nil` for a string that isn't a color.

## Strings

These ask the app. The app answers in the user's language, once for each key and set of arguments, until the language changes. How to use them in a text is in [text](text.md).

| Function | Other names | What it returns |
| --- | --- | --- |
| `l10n(key, values…)` | `tr` | The app's string for the key, with the values filled in. When the app has none, the key itself, filled in as below. |
| `l10nPlural(key, count, values…)` | | The app's string for `key_other`, asked with the count as the first value; the app picks the plural form of its language. When the app has none, the key as the page wrote it, filled in with the values. |
| `plural(n, one, other)` | | `one` when `n` is 1, else `other`, with every `#` replaced by `n`: `plural(3, "# file", "# files")` is `"3 files"`. With three or more forms, the first is for 1, 21, 31…, the second for 2 to 4, 22 to 24…, and the third for the rest. The engine picks the form itself; it doesn't ask the app. |

When the app has no string, the engine fills the key in one pass: `%1$@` and `%2$d` take the values by position, `%@` and `%d` take them in order, `{0}` takes one by index, and `%%` is `%`. A value put in is never read again for more. `format` fills a template the same way.

## Dates

A date is a record with one field, `seconds`, the seconds since 1970 in UTC. These work in UTC only.

| Function | What it returns |
| --- | --- |
| `dateParse(text)` | A date from `2026-11-24T12:00:00Z` or `2026-11-24T16:00:00+04:00`, with up to three digits after the seconds. `nil` for any other form, or a day that doesn't exist. Days before 15 October 1582 are read in the Julian calendar. |
| `dateFormat(date)` | The date as text in UTC: `"2024-02-29T11:00:00.500Z"`, with milliseconds only when there are some. Days before 15 October 1582 are written in the Julian calendar. `nil` with a time zone as a second argument. |
| `dateDayRange(date)` | Two dates: the start of the date's day in UTC and the start of the next one. `nil` with a time zone. |

For a time in the user's time zone, use [`time.dateParts`](#time) and [`format.date`](#format).

## JSON

| Function | What it returns |
| --- | --- |
| `jsonParse(text)` | The value the JSON describes. `nil` for text that isn't JSON, more than 65,536 bytes, more than 24 levels deep or more than 8,192 values. When a key comes twice, the first is kept. |
| `jsonEncode(value)` | JSON text, with each record's keys in ASCII order. `nil` past the same limits. |
| `jsonDecode(text, Type)` | The value, when it has the type `Type`; else `nil`. The result's type is `Type?`. Record types need their fields, may leave out optional ones, and can't have others. |

```loom
type Ticket { label: string, starts: string, notes: string? }
state input = "{\"label\":\"Review\",\"starts\":\"2026-11-24T12:00:00Z\"}"

VStack(spacing: 4) {
    let ticket = jsonDecode(input, Ticket)
    Text(ticket?.label ?? "Not a ticket")
    Text(dateFormat(dateParse(ticket?.starts ?? "")) ?? "Not a date")
}
```

## Regular expressions

| Function | What it returns |
| --- | --- |
| `regexMatches(text, pattern)` | `true` when the pattern matches somewhere in the text. |
| `regexExtract(text, pattern, group?)` | The first match, or the group of it with that number. `nil` when there is none, or the pattern has no such group. |
| `regexFindAll(text, pattern, limit?, group?)` | Every match, or every group of that number, up to `limit` (default 32, held to 1 to 64). Empty matches count: `regexFindAll("aaa", "a*")` is `["aaa", ""]`. `[]` when the pattern has no such group. |

A pattern is searched for anywhere in the text unless `^` or `$` anchors it. It can have characters, `.` (any but a line break), classes such as `[a-z0-9]` and `[^,]`, `\d`, `\w`, `\s` and their opposites `\D`, `\W`, `\S` (ASCII only), `\n`, `\r`, `\t`, an escaped sign such as `\.`, groups `( )`, `|`, and `?`, `*` and `+`. There are no counts such as `{2}` and no back references.

All three give `nil` for a pattern they can't read, a pattern over 128 bytes, a text over 4,096 bytes, or when (text length + 1) × (pattern length + 1) is over 65,536. Groups can be nested 16 deep, and groups 1 to 8 can be asked for. They run without backtracking, so no pattern takes long.

## Hashing and encoding

| Function | What it returns |
| --- | --- |
| `sha256(text)` | The SHA-256 of the text's UTF-8, as 64 lower-case hex digits. |
| `uuid(seed)` | A UUID worked out from the text: the same seed always gives the same one. |
| `base64(text)` | The text's UTF-8 in Base64. |
| `base64Decode(text)` | The text that Base64 holds. `nil` when it isn't Base64, or isn't UTF-8 once decoded. |

## Animation curves

`cubicBezier(x1, y1, x2, y2)` is a curve for an animation, from its four control numbers. It must have exactly four. How to use it is in [animation](animation.md).

## Not available yet

These names are in Loom, and not in this engine yet. `darker`, `lighter`, `mix`, `oklch`, `oklchToRGB` and `log` don't compile; for a darker or lighter theme color, write `"accent.darker"` ([colors](colors.md)).

`formatNumber`, `formatCurrency`, `formatDate`, `relativeDate`, `formatFileSize` and `formatDuration` are not built in. The error for each names the function of [`format`](#format) to use instead.

## Loom's libraries

A page imports a library by name, at the top: `import format`. Its functions are then `format.number(…)` and so on.

Each function is of one kind:

| Kind | How a page uses it |
| --- | --- |
| Plain | In any expression, like a built-in function. |
| Action | In a handler or an action block: `.onTap { scroll.to("list", "top") }`. |
| Source | After `from`, to keep a state up to date: `state now = 0 from time.now()`. The source starts again when one of its arguments changes. |
| Async | With `await`, in a handler: `await time.sleep(500)`. |

How each is used is in [state](state.md). The app adds libraries of its own, described in [library manifests](../library-manifest.md).

### format

Writes numbers, amounts, dates, sizes and durations in the user's language. Each one asks the app, which answers with a string the way it writes them everywhere else, so `format.number(1234.5)` can be `"1,234.5"` in English and `"1 234,5"` in French. The engine asks once for each function and set of arguments, until the language changes. When the app doesn't answer, or the arguments are wrong, the result is `nil`.

| Function | Kind | What the app is asked | `nil` when |
| --- | --- | --- | --- |
| `format.number(value, digits?)` | Plain | A number, with at most `digits` digits after the point, or the language's own. | `value` isn't a finite number, or `digits` isn't a whole number from 0 to 12. |
| `format.percent(fraction, digits?)` | Plain | A fraction as a percentage, 0.25 for 25%. | The same. |
| `format.currency(amount, code)` | Plain | An amount in the currency's smallest unit, cents for `"USD"`: `format.currency(1999, "USD")` can be `"$19.99"`. The code is put in capitals before the app is asked. | `amount` isn't a whole number, or `code` isn't 2 to 8 letters or digits. A code the app doesn't know gets no answer, which is `nil`. |
| `format.date(seconds, style?)` | Plain | A time, in seconds since 1970, in the user's time zone. The style is `"short"`, `"medium"` (the default), `"long"`, `"time"` (the time alone), `"dateTime"` (a medium date and a short time), or `"relative"`, which is `"dateTime"` with "Today" or "Yesterday" for a near date. | The time is before the year 1 or after 9999, or the style is another word. |
| `format.relativeDate(seconds, reference)` | Plain | A time said relative to another: "2 hours ago", "in 3 days". | Either time is out of that range. |
| `format.fileSize(bytes)` | Plain | A number of bytes as a size: "1.5 MB". | The size is negative. |
| `format.duration(seconds, style?)` | Plain | A number of seconds, with the units named, or with the style `"clock"` as a clock shows them, such as "1:05". The other style is `"units"`, the default. | The duration is negative, or the style is another word. |

A `"relative"` date is asked again when the user's day changes, so "Today" becomes "Yesterday" at midnight.

```loom
import format
import time

state price = 1999
state now = 0 from time.now(60000)

VStack(spacing: 4) {
    Text(format.currency(price, "USD") ?? "")
    Text(format.date(now, "relative") ?? "")
    Text(format.fileSize(1536000) ?? "")
    Text(format.duration(125, "clock") ?? "")
}
```

### text

Reads text the user typed. These don't ask the app.

| Function | Kind | What it returns |
| --- | --- | --- |
| `text.digits(text)` | Plain | Only the digits, written as 0 to 9: `text.digits("1,2a3")` is `"123"`. The digits of every script count, Arabic and full-width ones too. `""` for `nil`. |
| `text.number(text)` | Plain | The whole number those digits write: `text.number("1,234")` is 1234. `nil` when there are none, or the number is too big to hold. |
| `text.withoutEmoji(text)` | Plain | The text without the characters that are emoji, by Unicode's emoji properties: `text.withoutEmoji("Bot 🤖")` is `"Bot "`. |

### time

A clock for content that changes with time: countdowns, tickers, typewriters. For motion, use [animations and key frames](animation.md), which cost the page nothing while they play.

| Function | Kind | What it does |
| --- | --- | --- |
| `time.tick(intervalMs, limit?, restart?, running?)` | Source | Counts 0, 1, 2, … every `intervalMs`, at least 33. With `limit` above 0 it stops when it reaches `limit`. A new `restart` value starts again from 0. `running` `false` pauses it, and `true` goes on from the count. |
| `time.now(intervalMs?, running?)` | Source | The current time in seconds since 1970, every `intervalMs` (default 1000, at least 33), on whole multiples of it, so a clock changes on the second. `running` `false` stops it. |
| `time.frame(maxFps?, restart?, running?)` | Source | The milliseconds since it started, 60 times a second or `maxFps` times when that is lower. A step adds at most 250 ms, so a page that was held up doesn't jump. `restart` and `running` work as in `tick`. |
| `time.sleep(ms)` | Async | Waits `ms` milliseconds, held to 0 to 3,600,000, then gives `true`. It is cancelled when the `await`'s timeout comes first. |
| `time.cancelAwaits()` | Action | Cancels every `await` that is waiting in the view. |
| `time.tzOffset(seconds?)` | Plain | The user's offset from UTC in seconds at that time, or now. The app answers it. 0 when the app doesn't, or answers more than a day. `nil` for a time before the year 1 or after 9999. |
| `time.dateParts(seconds, utc?)` | Plain | A record `{year, month, day, hour, minute, second, weekday, tzOffset}` for that time, in the user's time zone, or in UTC when `utc` is true. `weekday` is 1 for Sunday to 7 for Saturday. The calendar is Gregorian all the way back. `nil` for a time that isn't a number, or 10^12 seconds or more away from 1970. |

```loom
import time

state seconds = 0 from time.tick(1000, 10)

VStack(spacing: 4) {
    Text(seconds < 10 ? "\(10 - seconds)" : "Go")
    let parts = time.dateParts(1750000000, true)
    Text("\(parts.year)-\(parts.month)-\(parts.day)")
}
```

### motion

| Function | Kind | What it does |
| --- | --- | --- |
| `motion.reduced()` | Source | `true` while the app's theme says the user wants less motion, and it changes when the theme does: `state still = false from motion.reduced()`. Use it to fade where the page would slide. |

### scroll

Scrolls from an action. The scroll happens after the action's changes are laid out, so a row that the action adds can be the target. How lists scroll is in [lists](lists.md).

| Function | Kind | What it does |
| --- | --- | --- |
| `scroll.to(id, anchor?, edge?, animated?)` | Action | When `id` names a `ScrollView`, scrolls it to `"top"` (the default) or `"bottom"`, `"leading"` or `"trailing"` for one that goes across. When `id` names a view inside one, scrolls the nearest until it shows: `"nearest"` (the default, only as far as needed), `"top"`, `"center"` or `"bottom"`. `"bottom"` also keeps a `ScrollView(anchor: .bottom)` at the bottom again. When `anchor` is a number and `id` names a `List` or `LazyGrid` over the app's long list, scrolls to that row; the third argument is then the edge, `"nearest"` (the default), `"top"`, `"center"` or `"bottom"`, or `animated` when it is `true` or `false`. `animated` is `true` unless it is given. A row that isn't built yet is built first. Nothing happens when no view has the id. |
| `scroll.toRow(id, key, edge?, animated?)` | Action | Scrolls to the row with that key, in the `List`, `LazyGrid` or other view with that id, or in any `for` below it. The key is what the row's `for` gives after `key`. `edge` is `"nearest"` (the default), `"top"`, `"center"` or `"bottom"`; the third argument is `animated` when it is `true` or `false`. `animated` is `true` unless it is given. Which row wins when several have the key is in [lists](lists.md). |
| `scroll.toOffset(id, offset, animated?)` | Action | Scrolls the `ScrollView` with that id to `offset` points from its top, or its leading edge when it goes across, held inside its content. When `id` names a view inside one, `offset` counts from the start of that view. `animated` is `true` unless it is given. |

With an id that no built view has, `scroll.to` and `scroll.toOffset` look through the rows of every list: 0.1 ms for 1,000 rows and 10 ms for 100,000 on a Mac mini (December 2026).

`scroll.toRow` takes 0.15 ms for a list of 1,000 rows in a state and 1 ms for 100,000. When the app holds the rows, it can say where the one with the key is, and only that row is read. When it doesn't say, the rows are read from the first on until one has the key, and at most 10,000 of them, in all lists together. A row further down isn't found. That takes about 1 ms for each 1,000 rows, in a test whose app makes them anew (a PC with Windows, December 2026), on every update that asks for a key. Each further key in the same update reads up to 10,000 more. How an app says it is in [embedding from C](../../how-to/embed-from-c.md) and [from C#](../../how-to/embed-from-csharp.md#a-long-list).

### ui

The keyboard. The app can add functions of its own to `ui`, but can't replace these. How focus works is in [input](input.md).

| Function | Kind | What it does |
| --- | --- | --- |
| `ui.pass()` | Action | In `on key`, `on keyUp` and `on fieldKey`: the page doesn't take the key. |
| `ui.focus(id, options?)` | Action | Gives the keyboard to the view with that id, or to the first thing inside it that takes it. `options` are the app's. |
| `ui.returnFocus()` | Action | Gives the keyboard back to the app. |

### Libraries not available

| Library | Status |
| --- | --- |
| `events` (`send`) and `journal` (`print`) | Not yet. A page can import them, and a call to their functions doesn't compile. |
| `g3d` | Not yet. 3D scenes are in [scenes](scenes.md). |
| `p2d`, `audio`, `haptic`, `effects` and `theme` | Not yet. |

The rest of what a page imports comes from the app.
