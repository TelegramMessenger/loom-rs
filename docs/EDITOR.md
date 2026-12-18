# Loom in the editor

What Visual Studio and VS Code can do with a `.loom` file, and how to turn it on.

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

A mistake inside a component of the prelude is shown in the prelude, while a page that uses the component is open. The prelude alone, and a module with only exports, are checked for syntax.

**The project** tells it where the prelude and the strings are. It goes up from the page to the first `.csproj` that has pages, and reads `LoomPrelude`, `LoomStrings` and `LoomRoot`. Anywhere else, a `loom.json` beside or above the pages says the same, and more:

```json
{ "prelude": "ui.prelude.loom", "strings": "strings.xml", "libraries": ["app.json"], "root": ".", "pixels": false }
```

**In VS Code** the extension looks for the program beside itself, then in `target/release` of the open folder. The setting `loom.server` names another one. In a folder that VS Code doesn't trust, pages are only colored.

**Visual Studio** can't start it yet. That takes an extension of its own, which isn't written yet. Mistakes still show in Visual Studio's error list, because the build reports them.

### Changing it

The arguments of views and modifiers, and their values, are a table in [`words.rs`](../editor/server/src/words.rs). The compiler has no such table. A test compiles every one of them, so the table can't offer what the compiler refuses, and a view that is new in [FEATURES.md](FEATURES.md) fails the test until it is in the table. A new argument isn't noticed.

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

[The test](../tests/editor/grammar.js) colors the lines in [`grammar.txt`](../tests/editor/grammar.txt) and checks the names they get, then colors every page in the repository and checks that no string, comment or bracket stays open. It uses the same library as VS Code and takes it from there, so VS Code has to be installed. `node tests/editor/grammar.js <page>` prints the colors of one page.

On 17 December 2026 the grammar was also compared with the compiler's own lexer on every page: 82,027 words, numbers, strings and signs, and no difference.
