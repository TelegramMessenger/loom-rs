<!-- verified=a38dac5 sources=compiler/src/libraries.rs compiler/src/codegen/mod.rs compiler/src/codegen/cps.rs compiler/libraries page/src/awaits.rs page/src/view.rs -->
# Library manifests

A library is how a page reaches the app's own code: its functions, its live data and its own modifiers. The app describes each library in a JSON manifest, and the compiler checks every call against it. This page is the manifest's format. How the app answers the calls is in [functions and views of the app's own](../how-to/app-functions-and-views.md).

## A manifest

```json
{
  "name": "chats",
  "summary": "The user's chats.",
  "functions": [
    { "name": "title", "parameters": ["id"] },
    { "name": "open", "parameters": ["id", "message"], "optional": 1, "kind": "action" },
    { "name": "unread", "parameters": ["id"], "kind": "source" },
    { "name": "search", "parameters": ["text", "limit"], "optional": 1, "kind": "async" },
    { "name": "pick", "parameters": [], "kind": "async", "timeout": null }
  ],
  "modifiers": [
    { "name": "ripple", "parameters": ["color"], "optional": 1 }
  ]
}
```

A page imports it by name, and calls its functions with the library's name in front:

<!-- fragment -->
```loom
import chats

state unread = 0 from chats.unread(chatId)

Text(chats.title(chatId)).ripple()
```

`loom-compile --library chats.json` declares it, and a [`loom.json`](loom-json.md) lists it for the editor.

## Fields

| Field | What it is |
| --- | --- |
| `name` | The library's name, which a page imports. Required. |
| `summary` | One line on what it is. Optional, and only for people. |
| `functions` | Its functions. Required, and may be empty. |
| `modifiers` | Its modifiers. Optional. |

### A function

| Field | What it is |
| --- | --- |
| `name` | The function's name. `"title"` and `"chats.title"` are the same. Required. |
| `parameters` | The names of its parameters, in order. Required. The names are for people and for the [contract](contract.md); a page passes arguments by position. |
| `optional` | How many of the last parameters a call may leave out. 0 if absent. |
| `kind` | `"pure"`, the default, `"action"`, `"source"` or `"async"`. See below. |
| `timeout` | Only for `async`: `null` means the page waits without a limit. Without it, a call the app hasn't answered fails after 60 seconds. |

Other fields, such as `access` or `examples`, are allowed and ignored.

### Kinds

| Kind | Where a page calls it | What the app gives back |
| --- | --- | --- |
| `pure` | Anywhere: in a view, a condition, a function | A value, at once. The engine may call it again whenever it re-evaluates what reads it, so it must not change anything. |
| `action` | Only in an action: `.onTap { chats.open(id) }` | Nothing. The call waits in the page's queue of events, in the order the page made it, until the app takes it. |
| `source` | Only after `from`, in a state: `state n = 0 from chats.unread(id)` | A first value, and a new one each time it changes, until the page closes or the arguments change. |
| `async` | Only with `await`, in an action: `let found = await chats.search(text)` | A value or an error, later. The action goes on after the `await` when it comes, and the rest of the page goes on meanwhile. |

Calling a function where its kind doesn't go is a mistake, and the message says where it goes, for example `chats.unread is a source; use it as `state x = initial from chats.unread(…)``. A call with too few or too many arguments is a mistake that gives the count: `chats.open(id, message?) takes 1…2 arguments`.

### A modifier

| Field | What it is |
| --- | --- |
| `name` | The modifier's name, used as `.name(…)`. It can't be one of the language's own modifiers. Required. |
| `parameters` | The names of its arguments. |
| `optional` | How many of the last arguments may be left out. |

The engine does nothing with an app's modifier. Each item gives the app the modifiers the page put on it, in the page's order, with their values, and the values follow the states they read like any other property. What a modifier does is the app's.

## The library `ui`

An app may declare a library named `ui`. It keeps Loom's own functions of `ui` (`ui.pass`, `ui.focus`, `ui.returnFocus`) and adds the app's: a manifest can't replace them.

## Loom's own libraries

`format`, `text`, `time`, `motion`, `scroll` and `ui` are always declared, and a page imports them like any other. They are in [functions](language/functions.md). Their manifests are in [`compiler/libraries`](../../compiler/libraries), in this format.

## Mistakes

| Message | Why |
| --- | --- |
| `add `import chats` to use chats.title` | The page calls a library it didn't import. |
| `unknown library chats` | The page imports a library that wasn't declared. |
| `unknown function chats.titel` | The library has no such function. |
| `.padding is a modifier of the language` | A manifest declares a modifier that Loom has. The manifest is refused. |
| `functions must be a list`, `parameters must be a list`, `parameters are text` | The manifest's JSON doesn't have this form. |
