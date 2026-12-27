# Loom in the editor

What Visual Studio and VS Code can do with a `.loom` file, and how to turn it on.

There are two languages. A file whose first line is `// converted` is in the new one, and any other in the old one. The editor goes by that line, for each file, so both can be open at once.

## Colors

[`editor/vscode`](../editor/vscode) is a VS Code extension, and [its grammar](../editor/vscode/syntaxes/loom.tmLanguage.json) is a TextMate one, which Visual Studio reads too. Nothing installs them by itself.

**Visual Studio 2026** takes the grammar from a folder, with no extension. From the top of the repository, in PowerShell:

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.vs\Extensions\Loom\Syntaxes"
Copy-Item editor\vscode\syntaxes\loom.tmLanguage.json "$env:USERPROFILE\.vs\Extensions\Loom\Syntaxes"
```

Then start Visual Studio again. It also suggests words that are already in the file. To take it away, delete the `Loom` folder.

**VS Code** takes a package, which [`editor/package.ps1`](../editor/package.ps1) makes for Windows on x64. It holds the extension and the [language server](#the-language-server), so there is nothing to set:

```powershell
editor\package.ps1
code --install-extension target\vscode\loom-0.1.0.vsix
```

Then start VS Code again. Make and install the package again when the extension or the language changes. To take it away, uninstall "Loom" from the Extensions panel. Linking the folder into `.vscode\extensions` doesn't work: VS Code ignores a folder that isn't in its own list.

## The language server

`loom-server`, in [`editor/server`](../editor/server), knows what a page means. It is one program that speaks the Language Server Protocol over its input and output, so any editor that does can start it. Build it with:

```
cargo build --release -p loom-server
```

| | |
| --- | --- |
| **Mistakes** | While you type, with the words of the build. Every mistake in the syntax is shown. Mistakes in the meaning, such as an unknown name, come one at a time and only when the syntax is right, because the compiler stops at the first. Its warnings are shown too. |
| **Completion** | Views, components and modifiers with their arguments and the values these take, states after `$`, names that are known at that place, fields of a typed record, types, functions of the libraries, and string keys inside `l10n("…")`. Colors are the ones that the page and the prelude already use: only the app knows them all. |
| **Hover** | What a name is: the type of a state, the arguments of a component, and whether the engine has a view or a modifier yet. |
| **Go to definition** | States, components, functions, types and names of a loop, also in the prelude and in modules. |

In a page of the new language:

| | |
| --- | --- |
| **Mistakes** | All of them at once, also the ones in the meaning, each with what to do about it. A second place that a mistake is about, such as where a modifier was set first, is a link below it. |
| **Completion** | What can stand at that place, and what fits it first: the names in reach, the arguments of a view, a modifier or a component, the values after a dot, fields, cases, slots, events, types, keys and ids, and the words of the language. It works in a page that is half written, and with most mistakes elsewhere. Colors, fonts and images are the ones that `extern` declares. |
| **Hover** | What a name is, with the comment above its declaration, or what the table of the language says about it. A name whose own line is only half written isn't explained. |
| **Go to definition** | Whatever a page declares, also in the shared file and in imported ones. |

What it doesn't do yet there:

- A line that ends in the middle, such as `let a =`, takes the line below it along. While the cursor is on that line, only what continues the first is offered.
- Below a line such as `} else iff on {`, or a `}` too many, nothing is offered in that component.
- A state below a view that has a mistake can be missing, because states stand above the views.
- Nothing is completed or explained in a `test`, since the checker doesn't read tests yet.
- A `let` or a `func` at the very start of its line in a component counts as a declaration of the file while the page has a mistake in its syntax.
- Half-written code such as `color b`, without its `extern`, is already colored as a declaration.
- After `Mod+` in `.onKey("Mod+")` the keys are offered, but choosing one replaces the `Mod+` too.
- In a declaration of some hundred kilobytes, such as one with a very long list, words such as `else` and `in` can be missing, because the time is limited. With a mistake elsewhere in it, nothing at all may be offered.
- More than 500 open brackets around the cursor are too many, and nothing is offered.

A mistake inside a component of the prelude is shown in the prelude, while a page that uses the component is open. The prelude alone, and a module with only exports, are checked for syntax.

**The project** tells it where the prelude and the strings are. It goes up from the page to the first `.csproj` that has pages, and reads `LoomPrelude`, `LoomStrings` and `LoomRoot`. Anywhere else, a `loom.json` beside or above the pages says the same, and more:

```json
{ "prelude": "ui.prelude.loom", "strings": "strings.xml", "libraries": ["app.json"], "root": ".", "pixels": false }
```

**In VS Code** the extension looks for the program beside itself, then in `target/release` of the open folder. The setting `loom.server` names another one. In a folder that VS Code doesn't trust, pages are only colored.

**Visual Studio** can't start it yet. That takes an extension of its own, which isn't written yet. Mistakes still show in Visual Studio's error list, because the build reports them.

How long it takes for a page of the new language, on a PC with Windows 11 on 25 December 2026. A check is the median of 21, a completion the median of 40 places in the page, and in brackets the slowest of them:

| Page | A check | A completion |
| --- | --- | --- |
| The pages of `tests/language`, 13 to 149 lines | 0.2 to 4 ms | 1 to 9 ms (31) |
| 968 lines, in 41 components | 12 ms | 21 ms (29) |
| 1,204 lines, all in one component | 21 ms | 50 ms (78) |

A completion tries many ways to make a half-written declaration readable. It tries them on the lines near the cursor, and reads the whole declaration only for the one that works, so in a long component a completion takes two to four times as long as a check. Asked through the server, with the page sent again each time, the last page took 54 to 88 ms, and one component of 5,000 lines 190 to 340 ms.

```
cargo test --release -p loom-server how_long -- --ignored --nocapture
```

### Changing it

For the new language there is nothing to keep up. Names, arguments, types and what they do come from the compiler's table and from its checker: [`ask.rs`](../compiler/src/next/check/ask.rs) checks the page and notes what it knows at one word. The server puts a word at the cursor in [`next.rs`](../editor/server/src/next.rs), and makes the page readable around it, in [`half.rs`](../editor/server/src/next/half.rs). The words of the language that can stand at a place are short lists in `ask.rs` and `next.rs`. Tests check that each of them can stand there, and that the grammar colors every type.

The rest is about the old language. The arguments of views and modifiers, and their values, are a table in [`words.rs`](../editor/server/src/words.rs). The compiler has no such table. A test compiles every one of them, so the table can't offer what the compiler refuses, and a view that is new in [FEATURES.md](FEATURES.md) fails the test until it is in the table. A new argument isn't noticed.

`cargo test -p loom-server` also plays a session as an editor would. [The test for VS Code](../tests/editor/vscode/index.js) runs inside it, with the extension, the server and the test app's folder:

```
code --extensionDevelopmentPath=<extension> --extensionTestsPath=<tests/editor/vscode> <folder>
```

It reads the app's folder from `LOOM_PAGES` and writes what it found to the file in `LOOM_REPORT`.

## Changing the grammar

The grammar doesn't list views or modifiers: it goes by their place, so a new one needs no change. A word of the language does. A word such as `key` or `title` is only a keyword where the language reads it as one, because pages use these as names too.

```
node tests/editor/grammar.js
```

The two languages have rules of their own in the one grammar, and the first line of a file chooses. The types of the new language are a list in it.

[The test](../tests/editor/grammar.js) colors the lines in [`grammar.txt`](../tests/editor/grammar.txt), and those of the new language in [`converted.txt`](../tests/editor/converted.txt), and checks the names they get, then colors every page in the repository and checks that no string, comment or bracket stays open. It uses the same library as VS Code and takes it from there, so VS Code has to be installed. `node tests/editor/grammar.js <page>` prints the colors of one page.

On 17 December 2026 the grammar was also compared with the compiler's own lexer on every page: 82,027 words, numbers, strings and signs, and no difference.
