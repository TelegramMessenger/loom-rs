<!-- verified=68e82b7 sources=editor/server/src/project.rs -->
# loom.json

`loom.json` tells the editor's language server what a folder of pages uses: the app's prelude, its strings and its libraries. Without one, the server checks a page with Loom's own libraries only, and every component of the app's prelude is unknown.

## Where it is read

For each page, the server looks in the page's folder and then in each folder above it. In each folder it reads, in this order:

1. `loom.json`, if there is one.
2. Each `.csproj` file, in the order of their names, if it has a `<LoomPage …>` item or a `<LoomPrelude>` property. It reads `LoomPrelude`, `LoomStrings` and `LoomRoot` from it.

The first one found is the page's project. With none, the root is the page's own folder and nothing else is set.

## Fields

```json
{
  "prelude": "ui.prelude.loom",
  "strings": "strings.xml",
  "libraries": ["chats.json", "media.json"],
  "root": ".",
  "pixels": false
}
```

| Field | What it is | Default |
| --- | --- | --- |
| `prelude` | The app's prelude: components that every page can use. | None |
| `strings` | The app's strings, for completing and checking keys in `l10n("…")`. | None |
| `libraries` | The [manifests](library-manifest.md) of the app's libraries. | None |
| `root` | The folder that modules may come from. | The folder of `loom.json` |
| `pixels` | Whether pixel lengths such as `12px` compile. | `false` |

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

In an MSBuild project, the same settings are properties:

```xml
<PropertyGroup>
  <LoomPrelude>Pages\ui.prelude.loom</LoomPrelude>
  <LoomStrings>Strings\en\Resources.xml</LoomStrings>
  <LoomRoot>Pages</LoomRoot>
</PropertyGroup>
```

`$(MSBuildProjectDirectory)` and `$(MSBuildThisFileDirectory)` are read as the project's folder. A value with any other `$(…)` is ignored. Libraries and pixel lengths can't be set this way: use a `loom.json`.
