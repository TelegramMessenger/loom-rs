# `loom-compile`

`loom-compile` turns pages into the files that an app loads. An app's build runs it for each page that changed. Run it by hand to check a page.

It is made by `cargo build --release -p loom-compile`, as `target/release/loom-compile`, and runs wherever Rust does.

```text
loom-compile [--prelude app.loom] [--root folder] [--component Name] [--dump] [--contract] [--out folder | -o page.loomp] page.loom...
```

| Option | What it does |
| --- | --- |
| `page.loom...` | The pages, at least one |
| `--prelude app.loom` | [The file that all pages share](language/app.md#names) |
| `--root folder` | The folder of all pages. A page imports only from this folder and those inside it. Without it, that is the page's own folder. |
| `--component Name` | Which component is the page, when the file has several and none has [the name of the file](language/files.md#what-a-file-holds). Only with one page. |
| `-o page.loomp` | Where the compiled page goes. Only with one page. |
| `--out folder` | A folder for all compiled pages, laid out as they are below `--root`. Not with `-o`. |
| `--contract` | Also writes [what the page needs from its app](contract.md), beside the compiled page: `page.contract` |
| `--dump` | Prints the compiled page as text |
| `-h`, `--help` | Prints the options |

Without `-o` and `--out`, `pages/hello.loom` becomes `pages/hello.loomp`.

## Mistakes and warnings

A mistake says the file, the line, the column, and what to write instead. Below it is the line, with a mark under the place:

```text
Hello.loom:4:19: error: There is no `.paddng`. Write `.padding`
4 |     Text("Hello").paddng(16)
  |                   ^
```

- **All mistakes of a page are told at once**, and none that only follows from another.
- A mistake in an imported file or in the shared one names that file.
- Lines and columns start at 1.

A warning looks the same, with `warning:`. The page still compiles. It names what is allowed and hardly meant, such as an event that is never sent. Aim for none.

## How it ends

| Status | Means |
| --- | --- |
| 0 | Every page compiled, maybe with warnings |
| 1 | A page has a mistake, or it couldn't be read or written. The other pages are compiled all the same. |
| 2 | The command itself is wrong, or the shared file couldn't be read. It prints its options. |

## The compiled page

A `.loomp` file has all of the page and of the files that it imports. What the app gives isn't in it: colors, texts, pictures, functions and data. It has no source text, only the names of the files, and the lines where [mistakes while it runs](language/files.md#mistakes-while-a-page-runs) can be.

**Compile with the version of Loom that the app has.** The file has a version. The engine also reads files of older versions, but none that is newer than itself.

An imported file can have at most 1 MiB.

An app can also compile while it runs, to show a page as it is edited: [from C](../how-to/embed-from-c.md#while-you-develop), or [in a Debug build of a C# app](../how-to/embed-from-csharp.md#while-you-develop).
