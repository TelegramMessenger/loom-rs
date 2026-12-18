<!-- verified=a38dac5 sources=command/src/main.rs compiler/src/lib.rs compiler/src/error.rs compiler/src/codegen/lint.rs -->
# loom-compile

`loom-compile` compiles pages into the files an app loads. An app's build runs it on every page that changed, and you can run it by hand to check a page.

## Usage

```text
loom-compile [--library manifest.json]... [--prelude prelude.loom] [--root folder] [--pixels] [--dump] [--contract] [--out folder | -o page.loomp] page.loom...
```

Build it with `cargo build --release -p loom-compile`. It is `target\release\loom-compile.exe`, and it runs on every system Rust does.

| Option | What it does |
| --- | --- |
| `page.loom...` | The pages to compile. At least one. |
| `--library manifest.json` | Declares one of the app's libraries, from its [manifest](library-manifest.md). Repeat it for each library. Loom's own libraries are always there. |
| `--prelude prelude.loom` | The app's [prelude](language/components.md): components that every page can use without importing them. |
| `--root folder` | The folder that modules may come from. Without it, the folder of each page. |
| `--pixels` | Turns on pixel lengths such as `12px`. Without it they don't compile. See [pages](language/pages.md). |
| `--contract` | Also writes the page's [contract](contract.md), `page.contract`, beside the compiled page. |
| `--dump` | Prints the compiled page as text, on standard output. |
| `-o page.loomp` | Where to write the compiled page. Only with one page. |
| `--out folder` | Writes the compiled pages into this folder, laid out as they are below `--root`. Not with `-o`. |
| `-h`, `--help` | Prints the usage. |

Without `-o` or `--out`, each compiled page is written next to its source, with the extension `.loomp`: `pages\hello.loom` becomes `pages\hello.loomp`. With `--contract`, `page.contract` goes beside it.

## Mistakes and warnings

A mistake names the file, the line and the column, and shows the line with a caret under the column:

```text
pages\hello.loom:22:3: error: unknown modifier argument .paddng(_:)
22 | }.paddng(16)
   |   ^
```

- The compiler stops at the first mistake in each page. Fix it and compile again.
- A mistake inside a component of the prelude names the prelude, and one inside a module names the module.
- Lines and columns count from 1.
- A feature that isn't available yet is a mistake that says so: `` `markdown` is planned for later and isn't supported yet ``. One that Loom doesn't have says that.
- A name from another library or another version of Loom gets a hint: `unknown function formatDate. Use format.date(seconds, style), after `import format``.

Warnings have the same form, with `warning:` in place of `error:`. They don't stop the page from compiling. For example, a `for` outside a list over a collection whose size the compiler can't bound:

```text
page.loom:15:5: warning: This for loop builds every row at once and its collection has no compile-time bound. Use a List in a ScrollView (or HList, LazyGrid) for long data, or bound it with slice(items, 0, 50) using the largest count the design allows, not the length of your mock data
```

Aim for a page with no warnings: each one points at something that costs time or memory, or will surprise a user.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | Every page compiled. There may have been warnings. |
| 1 | At least one page has a mistake, or a file couldn't be read or written. The other pages were still compiled. |
| 2 | The command line is wrong. The usage is printed. |

## Modules

A page imports a module with `import name from "./file.loom"`. The path is relative to the file that imports it. The module must be inside the root, which is `--root` or the page's own folder, and be a file of at most 1 MiB. A path that leaves the root is a mistake: `the module path leaves the source folder`.

## What a compiled page is

A `.loomp` file is the page in a binary form that the engine loads with `loom_page_load`. It holds everything the page needs except what the app gives while it runs: its theme, strings, images, functions and data. It doesn't hold the source, so mistakes are found here, and not when the page opens.

The format is the engine's own and has a version number, which changes when the format does. Compile pages with the `loom-compile` of the same version as the engine that loads them: an engine refuses a file of another version, and `loom_page_load` fails.

## Pages at run time

An app can also compile pages while it runs, with `loom_page_compile`, so that a page reloads while it is edited. That needs the engine built with its `compiler` feature, which a release build leaves out. See [embedding from C](../how-to/embed-from-c.md).
