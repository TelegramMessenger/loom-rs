<!-- verified=68e82b7 sources=editor/package.ps1 editor/vscode editor/server/src/main.rs editor/server/src/project.rs -->
# Set up your editor

In this tutorial you install Loom's extension for VS Code, open the page of [your first page](../../manual-next/tutorials/first-page.md), and see what the editor does with them: colors, mistakes while you type, completion, and the definition of a name. It takes ten minutes. At the end there is a shorter way for Visual Studio, which gets the colors only.

## What you need

- The repository, built once as in [your first page](../../manual-next/tutorials/first-page.md).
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

## 2. Open your page

Put `Shopping.loom` from the first tutorial and `app.loom` into a folder of their own, and a file `loom.json` beside them. It names the file with the app's fonts and colors:

```json
{ "prelude": "app.loom" }
```

Open that folder in VS Code, and `Shopping.loom` in it. If VS Code asks whether you trust the folder, say yes: in a folder that isn't trusted, the extension only colors pages.

The keywords, strings, numbers and names now have colors.

## 3. See a mistake as you type

Change `.padding(16)` to `.paddng(16)`. A red line appears under it, and the Problems panel says what `loom-compile` says: that there is no `.paddng`, and to write `.padding`. Hover over the line to read it there. Put the `i` back, and the line goes away.

All mistakes are shown at once, each with what to do about it. Warnings are shown too, with a yellow line.

## 4. Complete a name

Put the cursor after `Text("Bread")`, type a `.` and wait, or press Ctrl+Space. The list has the modifiers that a `Text` takes, each with its arguments. Type `pad` and pick `padding`.

Completion offers what can stand at the cursor, and what fits there first: views, components, modifiers and their arguments, the names in reach, fields, cases, types, and the words of the language. The colors, fonts and images are the ones that `extern` declares.

## 5. Look a name up

Hover over a name to see what it is: the type of a state, the arguments of a component, or what a view or a modifier does. Press F12 on a name that a page declares to go to its declaration, also when that is in the prelude or in an imported file.

## 6. Tell it about your app

An app also has strings, whose keys the editor completes inside `l10n("…")`. The `loom.json` beside the pages, or in a folder above them, names both files:

```json
{ "prelude": "ui.prelude.loom", "strings": "strings.xml" }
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
