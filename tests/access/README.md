# Keyboard and screen reader scenarios

Pages and what a user does to them with keys, clicks and a screen reader. `answers` has what Swift Loom did with each step, on the same pages in the old language. `differences` has where the engine does otherwise, or where the page can't say the same any more, with only the lines that differ, and `compiler/tests/keyboard` plays the scenarios and checks that nothing else differs. `LOOM_ACCESS_WRITE=1` writes the differences again. The format is the one of [`tests/runtime`](../runtime/README.md), with these lines:

| Line | What happens |
| --- | --- |
| `shortcuts` | The page also gets Tab, and letters and digits with Control or Command, as Swift's `routesShortcutKeys` gives them. |
| `key <name> [held]` | A key goes down, `shift+`, `ctrl+`, `cmd+` or `option+` before its name. `held` is a repeat of a key that stays down. |
| `up <name>` | A key is let go. |
| `click <id> [left or right]` | A click in the middle of an item, or 3 points from one of its sides. |
| `focus <id>` | The app focuses an item; with no id, nothing. |
| `do press`, `menu`, `more`, `less` or `show <id>` | A screen reader presses an item, opens its menu, moves a slider a step or goes to it. |
| `do child <id> <n>` | It presses a child of it, such as a link. |
| `do action <id> <n>` | It runs one of its named actions. |

## The answers

After loading and after each line:

- The calls, events and states of `tests/runtime`. `unused key` is a key that nothing used, which goes back to the app, and `not done` is an action the item refused.
- `focus` when it changed: the item, whether it has a ring, and what has the keyboard.
- `scroll` and the new position of a list that moved.
- What VoiceOver is given, when it changed: for each element its role, label, value, help, state and, in brackets, what can be done to it.

In `rows`, Tab goes past `quiet` now, which only a click left alone before, so the steps after it are one stop ahead of the answers. Its last two steps, `focus bare` and `key space`, came later: their answers are the engine's own. In `links`, each link is an element of its own that takes the keyboard. In `roles`, the group no longer says the texts in it. In `fields`, the page isn't told of a Tab that moves the keyboard.

The log in `keys` and `shortcuts` is written as the page writes it now: a key by its name, and nothing for a key that is let go or while `pass` is on.

VoiceOver itself isn't running, so `role: "sensitive"` and `secretText` are left out, as Swift does without it.
