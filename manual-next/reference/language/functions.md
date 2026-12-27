# Functions

Every function that comes with the language. Each can be written in two ways: `count(names)` and `names.count()` are the same, so `names.unique().join(", ")` reads from left to right.

They change nothing. `names.sort()` gives a new list, and `names` stays as it was.

<!--
shows Ann, Ben
shows 2 over 30
shows Oldest: Cid
-->
```loom
type Person { name: string, age: int }

component People {
    let people = [
        Person(name: "Ben", age: 27),
        Person(name: "Ann", age: 31),
        Person(name: "Cid", age: 44)
    ]

    let names = people.map(person => person.name).sort()

    Text(names.slice(0, 2).join(", "))
    Text("\(people.count(person => person.age > 30)) over 30")
    Text("Oldest: \(people.maxBy(person => person.age)?.name ?? "nobody")")
}
```

- A place in a text or a list counts from 0, and "up to" leaves out the last one.
- A character is what the reader sees as one, so `"😀a".count()` is 2.
- A function that you pass, as in `people.map(person => person.name)`, may also take the item's place: `(person, n) => …`.

## Texts

| Function | Gives |
| --- | --- |
| `count(string) -> int`<br>`count([T]) -> int`<br>`count([string: T]) -> int`<br>`count([T], (T, int) => bool) -> int` | How many characters, items or keys there are. For a list, with a function, how many it is true for. |
| `isEmpty(string) -> bool`<br>`isEmpty([T]) -> bool`<br>`isEmpty([string: T]) -> bool` | Whether there are none |
| `contains(string, string) -> bool`<br>`contains([T], T) -> bool`<br>`contains([string: T], string) -> bool` | Whether the text, the list or the dictionary has it |
| `startsWith(string, string) -> bool` | Whether the text starts with it |
| `endsWith(string, string) -> bool` | Whether the text ends with it |
| `indexOf(string, string, int = 0) -> int`<br>`indexOf([T], T, int = 0) -> int` | Where it is first, or -1. The last argument is where to begin. |
| `substring(string, int, int?) -> string` | The characters from one place up to another: `"Monday".substring(0, 3)` is `Mon`. Without the second, up to the end. |
| `split(string, string) -> [string]` | The parts between separators: `"a,b".split(",")` |
| `join([string], string = ", ") -> string` | One text from many, with `", "` between them, or what you say |
| `replace(string, string, string) -> string` | The text with every place of one part replaced by another |
| `trim(string) -> string` | The text without white space at its ends |
| `upper(string) -> string` | The text in capitals |
| `lower(string) -> string` | The text in small letters |
| `padStart(string, int, string = " ") -> string` | The text filled up at the front to that length: `"7".padStart(2, "0")` is `07` |
| `padEnd(string, int, string = " ") -> string` | The same at the end |
| `reverse(string) -> string`<br>`reverse([T]) -> [T]` | The characters or the items the other way round |
| `utf16(string) -> int` | The length as many servers count it: an emoji is 2 or more |
| `int(string) -> int?` | The whole number that a text writes, or `nil` |
| `number(string) -> number?` | The number that a text writes, or `nil` |

What people type goes through these instead, which read the digits of every script and pass over the rest:

| Function | Gives |
| --- | --- |
| `text.digits(string) -> string` | The digits alone: `text.digits("(020) 79")` is `02079` |
| `text.number(string) -> int?` | The number that they write, or `nil` if there are none |

## Numbers

| Function | Gives |
| --- | --- |
| `abs(number) -> number` | The number without its sign |
| `round(number) -> int`<br>`round(px) -> px` | The nearest whole number |
| `floor(number) -> int`<br>`floor(px) -> px` | The whole number below |
| `ceil(number) -> int`<br>`ceil(px) -> px` | The whole number above |
| `min([number]) -> number?`<br>`min(number, …) -> number` | The smallest. Of an empty list, `nil`. |
| `max([number]) -> number?`<br>`max(number, …) -> number` | The largest. Of an empty list, `nil`. |
| `clamp(number, number, number) -> number` | The number, held between the second and the third |
| `mix(number, number, number) -> number`<br>`mix(color, color, number) -> color` | A number between two others: `mix(10, 20, 0.5)` is 15. With colors it [doesn't work](../../instead.md#drawing). |
| `fixed(number, int) -> string` | A text with exactly that many digits after the point: `fixed(1.5, 2)` is `1.50`. For people, use [`format.number`](#written-for-people). |
| `sqrt(number) -> number` | The square root |
| `pow(number, number) -> number` | A power: `pow(2, 8)` is 256 |
| `sin(number) -> number` | The sine of an angle in radians |
| `cos(number) -> number` | The cosine |
| `tan(number) -> number` | The tangent |
| `atan2(number, number) -> number` | The angle to a point, in radians. `y` comes first. |
| `isFinite(number) -> bool` | `false` for what a division by 0 gives |
| `random(int) -> number`<br>`random(int, int) -> int` | A number from 0 to 1 that depends only on the first argument, its seed. With a second, a whole number from 0 up to that. |

`random(5)` is the same each time, on every machine. For another one, change the seed, such as with a counter.

## Lists

| Function | Gives |
| --- | --- |
| `first([T]) -> T?` | The first item, or `nil` |
| `last([T]) -> T?` | The last item, or `nil` |
| `at([T], int) -> T?` | The item at that place, or `nil` |
| `slice([T], int, int?) -> [T]` | The items from one place up to another. Without the second, up to the end. |
| `range(int) -> [int]`<br>`range(int, int) -> [int]` | The whole numbers from 0 up to one, or between two: `range(1, 4)` is 1, 2, 3 |
| `map([T], (T, int) => R) -> [R]` | What a function makes of each item |
| `filter([T], (T, int) => bool) -> [T]` | The items for which it is true |
| `any([T], (T, int) => bool) -> bool` | Whether it is true for one of them |
| `all([T], (T, int) => bool) -> bool` | Whether it is true for all |
| `find([T], (T, int) => bool) -> T?` | The first item for which it is true, or `nil` |
| `findIndex([T], (T, int) => bool) -> int` | The place of that item, or -1 |
| `sort([T]) -> [T]` | The items from the smallest to the largest |
| `sortBy([T], (T, int) => T) -> [T]` | The items in the order of what a function gives. Equal ones keep their order. |
| `minBy([T], (T, int) => T) -> T?` | The item for which it is smallest, or `nil` |
| `maxBy([T], (T, int) => T) -> T?` | The item for which it is largest, or `nil` |
| `sum([int]) -> int`<br>`sum([number]) -> number`<br>`sum([T], (T, int) => int) -> int`<br>`sum([T], (T, int) => number) -> number` | The numbers added up, or what a function gives for each |
| `reduce([T], R, (R, T, int) => R) -> R` | One value from all: `sizes.reduce(0, (total, size) => total + size)` |
| `unique([T]) -> [T]` | The items without repeats |
| `groupBy([T], (T, int) => string) -> [string: [T]]` | A dictionary of lists, by the text that a function gives |
| `chunk([T], int) -> [[T]]` | Lists of that many items each. The last may be shorter. |
| `zip([T], [T]) -> [[T]]` | Pairs from two lists |

For a dictionary:

| Function | Gives |
| --- | --- |
| `keys([string: T]) -> [string]` | Its keys, in alphabetical order |
| `values([string: T]) -> [T]` | Its values, in the same order |

<!--
shows C: Cid
-->
```loom
let groups = ["Ann", "Alf", "Cid"].groupBy(name => name.substring(0, 1))

for letter in groups.keys() {
    Text("\(letter): \((groups[letter] ?? []).join(", "))")
}
```

## Dates

A `date` is a moment. [`time.now`](time.md#timenow) gives the present one.

| Function | Gives |
| --- | --- |
| `time.parts(date, utc: bool = false) -> DateParts` | The year, the month and so on, in the user's time zone, or in UTC with `utc: true` |
| `time.seconds(date) -> number` | The seconds since 1970. Two dates are compared and subtracted with it. |

## Written for people

The app writes these as the user's language does, so `format.number(1234.5)` is `1,234.5` for one user and `1 234,5` for another.

| Function | Writes |
| --- | --- |
| `format.number(number, int?) -> string` | A number, with at most that many digits after the point |
| `format.percent(number, int?) -> string` | `0.25` as 25% |
| `format.currency(int, string) -> string` | An amount in the smallest unit, such as cents: `format.currency(1999, "USD")` as $19.99 |
| `format.date(date, DateStyle = .medium) -> string` | A date, a time, or both |
| `format.relativeDate(date, date) -> string` | One date as seen from another: 2 hours ago |
| `format.duration(number, DurationStyle = .units) -> string` | A number of seconds: 2 min 5 s, or 2:05 with `.clock` |
| `format.fileSize(int) -> string` | A number of bytes: 1.5 MB |

```loom
state now = time.now() from time.now(every: 60)

Text(format.date(now, .dateTime))
Text(format.duration(125, .clock))
Text(format.fileSize(1536000))
```
