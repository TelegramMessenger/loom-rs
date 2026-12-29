# Builds

How the engine is built, and how it gets into each app.

## How it reaches an app

The engine is a plain Rust crate, `loom-engine` in `engine/`, with the functions of [`loom.h`](../include/loom.h). Each app already builds all its Rust code into one combined library: `tdesktop_rust` in TDesktop, `Telegram.Rust` in Unigram. There can only be one, because each Rust library carries its own copy of the standard library. The engine becomes one more crate in it, built with the app's own compiler and settings.

Whether it ships inside that library or as a DLL of its own is up to each app. The builds here make both, so either works.

The engine depends only on `loom-page`, in `page/`, and adds nothing else to either app. With the cargo feature `compiler` it also takes `loom-compiler`, so that `loom_page_compile` works during development, with a prelude and modules as `loom-compile` takes them; a release leaves it out.

On macOS and iOS, the combined library makes `loom_engine::Allocator` its global allocator, unless it already has one of its own:

```rust
#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;
```

Apple's allocator keeps the memory of a large block that grew in place after the block is freed. A view of 1,000 rows, built and freed again and again, took 5.5 MB more each time on macOS 26 without leaking anything. The engine's allocator moves a block of 256 KB or more when it grows, and leaves everything else, on every system, to the system's. `ci/umbrella` installs it, as an app would.

## Compiling pages

Apps ship pages compiled. `loom-compile`, in `command/`, compiles them while an app builds:

```
loom-compile [--prelude prelude.loom] [--root folder] [--component Name] [--dump] [--contract] [--out folder | -o page.loomp] page.loom...
```

Without `-o`, each page is written next to its source as `.loomp`. A page may import modules from its own folder, or from `--root` and below. `--dump` prints the compiled page as text. An error names the file, line and column, and shows the line with a caret under the column; the command then exits with 1, or with 2 for a wrong command line. `--out` writes the pages into a folder of their own, laid out as they are below `--root`.

The options, the errors and the exit codes are in [the manual's page on `loom-compile`](../manual-next/reference/loom-compile.md).

`--contract` also writes `page.contract`, which says what the page needs from its app, so that an app's build can make code from it. What is in it is in [the manual's page on the contract](../manual-next/reference/contract.md).

## What every change is checked on

| Build | Compiler | Targets | Tests run on |
| --- | --- | --- | --- |
| TDesktop, Windows x64 | 1.96.1 | `x86_64-win7-windows-msvc` | `x86_64-pc-windows-msvc` |
| TDesktop, Windows x86 | 1.96.1 | `i686-win7-windows-msvc` | `i686-pc-windows-msvc` |
| TDesktop, Windows ARM64 | 1.96.1 | `aarch64-pc-windows-msvc` | the same |
| TDesktop, macOS | 1.96.1 | `aarch64-apple-darwin`, `x86_64-apple-darwin`, for macOS 10.13 | the same |
| TDesktop, Linux x64 | 1.96.1 | `x86_64-unknown-linux-gnu`, in Rocky Linux 8 | the same |
| Unigram, Windows x64 | 1.99.1 | `x86_64-pc-windows-msvc` | the same |
| Unigram, Windows ARM64 | 1.99.1 | `aarch64-pc-windows-msvc` | the same |

Each build:

1. Runs the tests, with warnings as errors.
2. Builds the engine into a combined library and a DLL, with the apps' release settings: `opt-level` 3, thin LTO, one codegen unit, and unwinding panics. TDesktop builds with 3 rather than `z`: its scrolling took twice as long with `z`, for a DLL 1 MB smaller.

The Windows 7 targets build Rust's standard library from source, on the stable compiler, as TDesktop does: `RUSTC_BOOTSTRAP=1` and `-Z build-std=std,panic_abort`. Their tests run on the ordinary Windows targets of the same processor, which lay out memory the same way.

A separate build checks formatting and Clippy's warnings.

[`ci/build.sh`](../ci/build.sh) does all of this, so a build can be repeated on any computer.

## The tests

`tests/abi` reads `loom.h` and `views/loom.h` and generates both sides of a comparison, so nothing the headers declare can be missed:

- **Sizes, alignments, offsets and constants**, as the system's C compiler sees them, against Rust's.
- **Types.** Every field, every callback and every function must have the type in Rust that the header gives it, or the test doesn't compile.
- **Names.** C calls every function by name, so a function the engine doesn't export fails to link.
- **A view, driven from C.** `c/view.c` compiles a page and runs it as an app would: the app's values, strings and formats, a source and its deliveries, `loom_view_set`, `loom_view_send`, an `await` answered and one failed, `loom_view_locale`, and freeing the view.
- **Items, read from C.** `c/drawing.c` gives a view a theme and reads its items: their kinds, places, text runs and colors, an item added and removed, a color changed without changing the text's layout, an update with nothing in it, and a theme that isn't valid.
- **The headers themselves** compile as C11 and C++17, with all warnings as errors, and declare the same thing in the same way, but for a list in the test.

## What these builds don't check

- **That the libraries run on Windows 7 or macOS 10.13.** TDesktop's own checks test the finished app, which will contain the engine. The x64 Windows 7 DLL was checked by hand: it imports only from the kernel and the C runtime.
- **Linux on ARM64.** TDesktop doesn't ship it, but distributions build TDesktop for it from source, so the engine has to compile there. It was checked by hand on 14 December 2026: Clippy passes for `aarch64-unknown-linux-gnu`, where `char` is unsigned.

## Keeping up with the apps

The engine must build with the older of the two compilers, so `rust-version` is TDesktop's, 1.96. When either app changes its compiler or its settings, the table above and `.github/workflows/build.yml` change with it.
