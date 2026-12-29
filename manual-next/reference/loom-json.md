# loom.json

`loom.json` tells [the editor](../tutorials/editor.md) what a folder of pages uses: the app's shared file and its texts. Without it, the editor doesn't know the app's colors, fonts and pictures, nor the components that all pages use.

## Where it is read

For each page, the server looks in the page's folder and then in each folder above it. In each folder it reads, in this order:

1. `loom.json`, if there is one.
2. Each `.csproj` file, in the order of their names, if it has a `<LoomPage …>` item or a `<LoomPrelude>` property. It reads `LoomPrelude`, `LoomStrings` and `LoomRoot` from it.

The first one found is the page's project. With none, the root is the page's own folder and nothing else is set.

## Fields

```json
{
  "prelude": "app.loom",
  "strings": "strings.xml",
  "root": "."
}
```

| Field | What it is | Default |
| --- | --- | --- |
| `prelude` | The app's shared file, which every page sees without an import. | None |
| `strings` | The app's texts, for completing keys in `l10n("…")`. | None |
| `root` | The folder that imported files may come from. | The folder of `loom.json` |

Paths are relative to the folder of `loom.json`. Every field may be left out. A `loom.json` that isn't a JSON object is skipped, as if it weren't there.

## The strings file

The strings file is XML with one `<string>` element for each key:

```xml
<resources>
    <string name="InAppSounds">In-app sounds</string>
    <string name="InAppPreview">In-app preview</string>
</resources>
```

The server reads each element's `name` and its text. Nothing else in the file matters to it.

## In a project file

In [a C# project](../how-to/embed-from-csharp.md#2-add-it-to-the-project), the same settings are properties:

```xml
<PropertyGroup>
  <LoomPrelude>Pages\app.loom</LoomPrelude>
  <LoomStrings>Strings\en\Resources.xml</LoomStrings>
  <LoomRoot>Pages</LoomRoot>
</PropertyGroup>
```

`$(MSBuildProjectDirectory)` and `$(MSBuildThisFileDirectory)` are read as the project's folder. A value with any other `$(…)` is ignored.
