<!-- verified=a38dac5 sources=editor/package.ps1 editor/vscode editor/server/src/main.rs editor/server/src/project.rs editor/server/src/words.rs -->
# Set up your editor

In this tutorial you install Loom's extension for VS Code, open the pages of [your first page](first-page.md), and see what the editor does with them: colors, mistakes while you type, completion, and the definition of a name. It takes ten minutes. At the end there is a shorter way for Visual Studio, which gets the colors only.

## What you need

- The repository, built once as in [your first page](first-page.md).
- **VS Code**, with its `code` command on the path.
- Windows on x64. The package that the script makes is for it; on another system, see [other editors](#other-editors).

## 1. Make the package and install it

From the top of the repository, in PowerShell:

```powershell
editor\package.ps1
code --install-extension target\vscode\loom-0.1.0.vsix
```

The script builds `loom-server`, the language server, and puts it in the package with the extension. Start VS Code again.

When the language or the extension changes, make and install the package again. To take it away, uninstall "Loom" from the Extensions panel.

## 2. Open your pages

Open the folder `pages` from the first tutorial, and `hello.loom` in it. If VS Code asks whether you trust the folder, say yes: in a folder that isn't trusted, the extension only colors pages.

The keywords, strings, numbers and names now have colors.

## 3. See a mistake as you type

Change `.padding(16)` to `.paddng(16)` again. A red line appears under it, and the Problems panel says what `loom-compile` said: `unknown modifier argument .paddng(_:)`. Hover over the line to read it there. Put the `i` back, and the line goes away.

Mistakes in syntax, such as a `}` too many, are all shown at once. Mistakes in meaning come one at a time, and only once the syntax is right, because the compiler stops at the first. Warnings are shown too, with a yellow line.

## 4. Complete a name

Put the cursor after `Text("Hello, Loom")`, type a `.` and wait, or press Ctrl+Space. The list has the modifiers, each with its arguments. Type `pad` and pick `padding`.

Completion knows:

- views, components and modifiers, with their arguments and the values those take;
- the states of the page after `$`;
- the names that are known where the cursor is, and the fields of a record that has a `type`;
- types, the functions of the libraries the page imports, and string keys inside `l10n("…")`;
- the colors that the page and the prelude already use. Only the app knows all its colors.

## 5. Look a name up

Hover over a name to see what it is: the type of a state, the arguments of a component, and whether a view or a modifier is available yet. Press F12 on a state, a component, a function, a type or a name of a loop to go to where it is declared, also when that is in the prelude or a module.

## 6. Tell it about your app

An app's pages use the app's prelude, strings and libraries, which the server can't guess. A `loom.json` beside the pages, or in a folder above them, names them:

```json
{ "prelude": "ui.prelude.loom", "strings": "strings.xml", "libraries": ["chats.json"] }
```

[`loom.json`](../reference/loom-json.md) has every field. In a C# project the server reads the same settings from the `.csproj`, so there is nothing to add.

## Visual Studio

Visual Studio 2026 reads the extension's grammar from a folder, with no extension. It gives colors, and completion of the words already in the file, but no mistakes while you type: the build reports them in the error list instead.

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.vs\Extensions\Loom\Syntaxes"
Copy-Item editor\vscode\syntaxes\loom.tmLanguage.json "$env:USERPROFILE\.vs\Extensions\Loom\Syntaxes"
```

Start Visual Studio again. To take it away, delete the `Loom` folder.

## Other editors

`loom-server` speaks the Language Server Protocol over its input and output, so any editor that does can start it. Build it with `cargo build --release -p loom-server`, and point the editor at `target/release/loom-server` for files ending in `.loom`. The grammar, [`loom.tmLanguage.json`](../../editor/vscode/syntaxes/loom.tmLanguage.json), is a TextMate grammar, which many editors read.

In VS Code, the extension looks for the server beside itself, then in `target/release` of the open folder. The setting `loom.server` names another one.
