# The contract

The contract of a page says what the page and its app need from each other: the parameters, the events, the functions, the texts and all types. `loom-compile --contract` writes it as JSON beside the compiled page. The build of an app can then write code from it, and check that the app has everything. The [C# generator](../how-to/embed-from-csharp.md#4-write-the-class) works this way.

This page:

<!--
given id 7
given accounts [{"id": 1, "name": "Ann"}]
delivers 3
shows 3 unread
shows Ann
tap Ann
tells emit open[1]
-->
```loom
type Account { id: int, name: string }

extern library chats {
    source unread(id: int) -> int
}

component Settings(id: int, accounts: [Account], $sounds: bool) {
    event open(id: int)
    state unread = 0 from chats.unread(id)

    public func refresh(count: int) { unread = count }

    VStack(spacing: 8) {
        Text(l10n("Chats", count: 2))
        Text("\(unread) unread")
        Toggle($sounds)
        for account in accounts key account.id {
            Text(account.name).onTap { emit open(account.id) }
        }
    }
}
```

has this contract:

```json
{
  "version": 2,
  "component": "Settings",
  "parameters": [
    {"name":"id","type":"int"},
    {"name":"accounts","type":{"list":{"declared":"Account","file":"C:\\pages\\Settings.loom"}}},
    {"binding":true,"name":"sounds","type":"bool"}
  ],
  "events": [
    {"column":5,"file":"C:\\pages\\Settings.loom","line":8,"name":"open","parameters":[{"name":"id","type":"int"}]}
  ],
  "handlers": [
    {"column":5,"file":"C:\\pages\\Settings.loom","line":11,"name":"refresh","parameters":[{"name":"count","type":"int"}]}
  ],
  "types": [
    {"column":1,"fields":[{"name":"id","type":"int"},{"name":"name","type":"string"}],"file":"C:\\pages\\Settings.loom","line":1,"name":"Account"}
  ],
  "functions": [
    {"column":5,"file":"C:\\pages\\Settings.loom","kind":"source","library":"chats","line":4,"name":"unread","parameters":[{"name":"id","type":"int"}],"path":"chats.unread","result":"int"}
  ],
  "texts": [
    {"column":14,"file":"C:\\pages\\Settings.loom","key":"Chats","line":14,"plural":true,"values":0}
  ],
  "files": [
    "C:\\pages\\Settings.loom"
  ]
}
```

## What is in it

| Field | What it has |
| --- | --- |
| `version` | 2. It grows when the format changes. |
| `component` | The name of the component that is the page |
| `parameters` | What the app sets, [each with its type](#a-parameter) |
| `events` | What the page tells the app: each event by `name`, with its `parameters` |
| `handlers` | What the app can call: each `public func`, with its `parameters` |
| `types` | Each `type` with its `fields`, and each `enum` with its `cases`, of the page and all files that it sees. Behind them come the types of the language that are used here, such as `Edge`. |
| `functions` | [What the page declares with `extern`](#a-function) |
| `texts` | Each key that is written out in `l10n`, with how many `values` it gets, a `count:` not counted. `plural` is `true` if there is one. |
| `files` | The page, and after it every other file that it was made from. A build compiles again when one of them changes. |

What stands in a file has its `file`, `line` and `column`, so that a build can point at it. Types of the language have none.

**A key that comes from data** isn't in `texts`: `l10n(name)`.

## A parameter

Parameters of the page, of events and of functions, and the fields of a type, all look the same:

| Field | What it has |
| --- | --- |
| `name`, `type` | Its name, and [its type](#types) |
| `binding` | `true` for a `$` parameter, which the page can change too |
| `needed` | `false` if it has a default. Then it can be left out. |
| `default` | The default, if it is a fixed value. One that is worked out while the page runs isn't here, and `needed` is `false` all the same. |

`binding` and `needed` are only there with the values above.

A default is written as JSON. A color is a text, `"#2080f0ff"`, or `{"app": "accent"}` for a name of the app's. A case is `{"case": "small"}`, with `holds` beside it if it holds a value.

## A function

| Field | What it has |
| --- | --- |
| `kind` | `func`, `source`, `async`, `action` or `modifier` |
| `name` | The name in the page |
| `library` | The `extern library` that it stands in, if any |
| `path` | The name by which the engine asks the app: `chats.unread` in a library. Outside of one, it has the path of the file from the folder of all pages: `parts/bubble.loom.unread`. |
| `parameters`, `result` | What it takes and what it gives |
| `used` | `false` if it's declared, and nothing in the page uses it. The app needn't have it for this page. |

## Types

| In the page | In the contract |
| --- | --- |
| `int`, `string`, `color` and the others | The name: `"int"` |
| A `type` or an `enum` | `{"declared": "Account", "file": "…"}`. Two files can each have a type of one name. |
| `[T]` | `{"list": T}` |
| `[string: T]` | `{"dictionary": T}` |
| `T?` | `{"optional": T}` |
| One of several, in a type of the language | `{"any": [T, T]}` |

[Give the page its data](../how-to/embed-from-c.md#8-give-the-page-its-data) says how a value of each type looks to the engine.
