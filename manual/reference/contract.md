<!-- verified=68e82b7 sources=compiler/src/contract.rs command/src/main.rs windows/generator/Contract.cs -->
# The contract

A page's contract says what the page needs from its app: the states the app sets, the events it hears, the handlers it can call, the strings, and the app's functions that the page calls. `loom-compile --contract` writes it as JSON, beside the compiled page, so that an app's build can generate code from it and check the app against the page. The C# generator reads it this way; see [embedding from C#](../how-to/embed-from-csharp.md).

## An example

This page:

<!-- fragment -->
```loom
import chats

title "Settings"

type Account { id: int, name: string }

state accounts: [Account] = []
state chatId = 0
state sounds = true
state unread = 0 from chats.unread(chatId)

on refresh(count) { unread = count }

VStack(spacing: 8) {
    Text(chats.title(chatId))
    Text(l10n("UnreadCount", unread))
    Toggle(isOn: $sounds)
    for account in slice(accounts, 0, 10) key account.id {
        Text(account.name).onTap { emit("open", account.id) }
    }
}
```

compiled with `loom-compile --library chats.json --contract settings.loom`, where `chats.json` declares `chats.title` and the source `chats.unread`, has this contract:

```json
{
  "version": 1,
  "page": "C:\\pages\\settings.loom",
  "title": "Settings",
  "states": [
    {"changedByPage":false,"column":7,"line":7,"name":"accounts","type":{"list":"Account"}},
    {"changedByPage":false,"column":7,"line":8,"name":"chatId","type":"int"},
    {"changedByPage":true,"column":7,"line":9,"name":"sounds","type":"bool"},
    {"changedByPage":true,"column":7,"line":10,"name":"unread","type":"int"}
  ],
  "types": [
    {"column":6,"fields":[{"name":"id","type":"int"},{"name":"name","type":"string"}],"line":5,"name":"Account"}
  ],
  "events": [
    {"arguments":["int"],"column":41,"line":19,"name":"open"}
  ],
  "handlers": [
    {"column":4,"line":12,"name":"refresh","parameters":["count"],"types":["int"]}
  ],
  "strings": [
    {"arguments":1,"column":10,"key":"UnreadCount","line":16}
  ],
  "functions": [
    {"arguments":["int"],"column":10,"kind":"pure","line":15,"name":"chats.title"},
    {"arguments":["int"],"column":23,"kind":"source","line":10,"name":"chats.unread","state":"unread"}
  ],
  "libraries": [
    "chats"
  ],
  "modules": []
}
```

## Fields

| Field | What it has |
| --- | --- |
| `version` | The contract's format: 1. |
| `page` | The page's full path. |
| `title` | The page's `title`, if it has one. |
| `states` | Every state: its `name`, its `type`, and `changedByPage`, which is true when the page itself can change it, with an action, a `$binding` or a source. |
| `types` | The page's `type` records with their `fields`, and its `enum`s with their `cases`. |
| `events` | Each name the page emits with `emit`, with the types of its `arguments`. A name emitted with another number of arguments is listed again. |
| `handlers` | Each `on name(…)`, with the names of its `parameters` and their `types`. |
| `strings` | Each key given to `l10n`, `tr` or `plural`, with the number of its `arguments`. A key that is only known while the page runs, such as `l10n(name)`, isn't listed. |
| `functions` | Each function of the app's libraries that the page calls: its `name`, its `kind` as the [manifest](library-manifest.md) has it, and the types of its `arguments`. A source also has the `state` it fills. A function called with another number of arguments is listed again. |
| `libraries` | The app's libraries that the page or its modules import. |
| `modules` | The `path` of each module the page itself imports. |

Everything has the `line` and `column` where it is in the page, so that a tool can point at it. What comes from the prelude has the line and column of the page's component that uses it.

Loom's own libraries, such as `format` and `scroll`, are in neither `functions` nor `libraries`. An app's own library named `ui` is, with only the functions that aren't Loom's.

## Types

A type is one of:

- a name: `"int"`, `"double"`, `"number"`, `"string"`, `"bool"`, a type of the page such as `"Account"`, `"record"` for a record without a type, or `"unknown"`;
- `{"list": type}`, `{"optional": type}` or `{"dictionary": type}`.

Where a state has no declared type, its first value says it: `state chatId = 0` is an `int`, and `state accounts = []` is a list of `unknown`. A handler's parameters have no types in Loom, so each gets the type of the state it is assigned or appended to, as `count` above gets `unread`'s, or `"unknown"`. An event's arguments have the types of what is sent: `contains`, `isEmpty`, `startsWith`, `endsWith` and `regexMatches` give a `bool`, the `modifiers` of `onTap`, `onMenu` and `onScroll` are a list of `string`, and the `x`, `y`, `rootX` and `rootY` of `onTap` and `onMenu` are a `double`.

**Declare what the app gives.** Without a type, a state whose value is a record is a `record`, and what is read from it is `unknown`:

<!-- fragment -->
```loom
type Emoji { id: int, icon: string }
type Emojis { rows: [Emoji], empty: bool }
state data: Emojis = ["rows": [], "empty": true] from emojiList.rows(8)
```

With the type, the contract has every field, the events that send a row's values have their types, and a misspelled field doesn't compile.
