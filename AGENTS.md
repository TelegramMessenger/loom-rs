# Working on loom-rs

For anyone, person or agent, changing this repository. What Loom is and how to use it is in the [README](README.md) and the [manual](manual/README.md); this page is how to work on the engine itself.

## Where things are

| Path | What it is |
| --- | --- |
| `page/` | `loom-page`: values, the machine, items, layout, drawing, motion, the view. Everything the apps ship. |
| `compiler/` | `loom-compiler`: parser and compiler, translated from Swift Loom. Most of the tests live in `compiler/tests`. |
| `engine/` | `loom-engine`: the C functions of [`include/loom.h`](include/loom.h) and [`include/views/loom.h`](include/views/loom.h), over `loom-page`. |
| `command/` | `loom-compile`, which compiles pages while an app builds. |
| `convert/` | `loom-convert`, which writes pages of the old language in the new one, and says what a person has to do. |
| `bench/` | The benchmarks, `loom-bench` and `loom-runtime-bench`, and Swift Loom's side of them in `bench/swift`. |
| `windows/` | `loom-windows`: the compositor renderer, a Direct2D reference renderer, and `loom-window`, the test app that opens a page in a window. C++, built by its `build.rs`. Empty on other systems. |
| `windows/generator/` | The C# source generator that writes a page's half of its class from its contract and view model, and `Loom.targets`, the build step that runs `loom-compile`. Its tests are in `tests/generator`. |
| `editor/` | Loom in Visual Studio and VS Code ([how](docs/EDITOR.md)): the colors, a VS Code extension, and `loom-server`, which checks and completes pages. Besides the Rust tests there is `node tests/editor/grammar.js`. |
| `windows/presenter/` | `loom-presenter`: the XAML element that shows a page inside a WinUI page, with its C calls, and a C# test app in `app`. `LoomApp.exe --check`, `--controls` and `--access` check it in a window of their own, so run them in Windows Sandbox. |
| `windows/sandbox/` | `run.ps1`, which runs the test app's checks in Windows Sandbox ([how](docs/WINDOWS.md)), and the scripts that it starts there. |
| `tests/` | Pages, scenarios and Swift's answers: `compiler`, `interpreter`, `runtime`, `layout`, `motion`, `drawing`, `benchmarks`, `fonts`, a small font for the tests, and `abi`, which checks `loom.h` from C. |
| `tools/` | The oracles that rebuild Swift Loom's parser and compiler and rewrite their expected output. |
| `docs/` | The roadmap, the interface, the feature list, the builds, the editor, and a guide to the Windows code. |
| `manual/` | The manual for people and agents who write pages. Its test checks every sample and link. |

## Rules

- **No comments in code.** Say it with a name or a test name. The one exception is `loom.h`, whose comments are the interface's documentation.
- **Commit messages are one line**, at most 72 characters: what changed, and nothing else. No body and no trailers.
- **Every commit compiles and passes the tests that it can affect**; [Checks](#checks) says which. After a rebase that only moved commits, checking the last one is enough. All of them run once, right before the branch lands on `main`, one run at a time on a machine.
- **Talk about a change to what the engine does before making it**, in an issue. Such a change gets a commit of its own. That is `page/`, `compiler/`, `engine/` and the behaviour in `loom.h`, also when only Windows needs it.
- **`loom.h` is not frozen.** Extend it where a change needs it, and keep `tests/abi` and `docs/INTERFACE.md` in step.
- **Keep each file's line endings.** The sources are LF; some docs are CRLF.
- **CI runs the checks** on every push and pull request, on Windows, macOS and Linux. Run them yourself first.

## Swift Loom is the reference, not the spec

Swift Loom at commit `6ee56622` is what the engine is translated from and tested against: its answers are in each `tests/*/answers` folder. It has bugs, and the engine fixes them rather than copying them. When the engine and Swift disagree:

1. Find out which one is wrong before changing anything.
2. If Swift is, keep the engine's behaviour.
3. A known difference in a scenario's output goes in that suite's `differences` folder. `LOOM_LAYOUT_WRITE=1` and `LOOM_MOTION_WRITE=1` rewrite them from the current run; read the diff before committing it.

[`docs/FEATURES.md`](docs/FEATURES.md) lists every view, modifier and function with its status. `compiler/build.rs` parses it, so each modifier appears in one row only.

## Performance

Performance and memory come first. Measure before and after, keep a page that doesn't use a feature at the cost it had without it, and keep an update with nothing to do free of allocations (`bench/tests/allocation.rs` checks this).

## Checks

Before a commit, format and clippy for the crates it changes, and the tests that it can affect:

| What changed | What runs |
| --- | --- |
| Only a test | That test file |
| `page/`, `compiler/` or `engine/` | The tests of all three, not the drawing tests in `windows/` |
| `windows/` | The tests of `loom-windows` and `loom-presenter`, and the builds against WinUI |
| Another crate | Its tests |
| `manual/` | `cargo test -p loom-compiler --test manual` |
| Nothing, a rebase only moved the commits | The last one compiles, and the tests that the moved commits can affect run once, on it. A commit whose own diff changed in the move, such as by a conflict, counts as changed: `git range-diff` shows which |

Right before a branch lands on `main`, all of them run once, on its final version. If one fails, repair it and run what the repair can affect. Start again from the top only if the repair changes the engine or the renderer.

All of them, from the top of the repository:

```
cargo fmt --all --check
cargo +1.99.1 clippy -q --workspace --all-targets -- -D warnings
cargo +1.96.1 clippy -q --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --workspace --target i686-pc-windows-msvc
cargo test -q -p loom-engine --features compiler
LOOM_FUZZ_ITERATIONS=40000 cargo test -q --release -p loom-compiler --test mutated --test file --test interpreter --test items
```

On Windows, after a change to `windows/`, also build the renderer and the presenter against WinUI. Both need the Windows App SDK's `Microsoft.WindowsAppSDK.InteractiveExperiences` 2.7.0 in the NuGet cache, or `LOOM_WINAPPSDK` set to that package's folder. The presenter also needs `Microsoft.WindowsAppSDK.WinUI` 2.7.0, `Microsoft.WindowsAppSDK.Foundation` 2.7.0 and `Microsoft.Web.WebView2` 1.0.4129.50 in the cache:

```
cargo build -p loom-windows --features winui
cargo build -p loom-presenter --features winui
cargo build -p loom-presenter --no-default-features --features winui
```

The last two are what checks the presenter's C++. Without `winui`, `loom-presenter` builds none, so the tests and CI don't compile it, except for `Devices.cpp` and `Materials.cpp`, which `loom-windows` takes.

After a change to `windows/generator`, run `dotnet run --project tests/generator -c Release`, which needs `cargo build --release -p loom-compile`, and the test app's `--settings`.

The drawing tests in `windows/tests` compare the compositor's picture of every page in `tests/drawing/pages` with the reference's, and of every page in `tests/drawing/edges` within a pixel of it. After each of the fuzzer's changes to `tests/drawing/fuzz/fuzz.loom`, the compositor's tree must equal the one a new renderer builds. A picture that differs is saved in `target/loom-windows`, with the reference beside it; `LOOM_WINDOWS_PICTURES=1` saves them all. `cargo test -p loom-windows --release --test paths -- --ignored --nocapture --test-threads=1` measures the ways of drawing a path; `LOOM_WINDOWS_WAY` limits it to one and adds its memory. How the renderer and the presenter work is in [`docs/WINDOWS.md`](docs/WINDOWS.md).

1.96.1 is the oldest compiler the engine supports, and sets `rust-version`. The 32-bit run matters: sizes and the long-list limits differ there.

**Read the exit status, not only the test lines.** A stack overflow aborts `cargo test` before it prints a summary, so grepping for `test result: ok` can show only passes while a test binary crashed. `LOOM_TEST_STACK` sets the stack of the depth tests.

The fuzz tests (`items`, `mutated`, `file`) run more rounds with a larger `LOOM_FUZZ_ITERATIONS`. Run them long after any change to items, layout or drawing. The keyboard's, in `compiler/tests/keyboard/fuzz.rs`, take `LOOM_FUZZED_ROUNDS` and `LOOM_FUZZED_SEED` for random pages under any input, and `LOOM_CLICKED_ROUNDS` and `LOOM_CLICKED_SEED` for a click against a key. `LOOM_REPEATED_ROUNDS` and `LOOM_REPEATED_SEED` are for Return after a click, which must do the same again. Run them long after any change to focus, lists or `spoken`. `compiler/tests/mirror.rs` opens random pages in both directions, changes them, and compares each moment with its mirror; it takes `LOOM_MIRRORED_ROUNDS` and `LOOM_MIRRORED_SEED`. Its tests with `LOOM_MEASURED_ROUNDS` and `LOOM_MEASURED_SEED` compare a page that is measured before its updates with one that only updates. Run them long after any change to layout, motion or an update. About one page in 2,500 still differs there: a view that plays three animations of its x at once, or one in a hidden `Group` that leaves. The test names those of the first 40,000, and fails for any other. `compiler/tests/surrounded.rs` changes the environment of random pages, where only what has an animation of its own may move; it takes `LOOM_SURROUNDED_ROUNDS` and `LOOM_SURROUNDED_SEED`. Run it long after any change to the environment or motion. `random_lists_in_components_build_only_the_rows_near_the_screen` in `compiler/tests/output/lazy.rs` compares random lists inside components with the same lists on a page, and counts the rows they build; it takes `LOOM_LISTED_ROUNDS` and `LOOM_LISTED_SEED`. Run it long after any change to lists or to components with states. `two_ports_fly_what_one_page_with_both_flies` in `engine/tests/port.rs` compares matched views that go between two ports with one page that shows both; it takes `LOOM_FLOWN_ROUNDS` and `LOOM_FLOWN_SEED`. Run it long after any change to matched views, motion or the update of a root.

## Measuring

Measure on a quiet machine, Swift Loom and the engine in turn, and take the median of several runs of 5 rounds each. A laptop's timings vary too much to compare small changes.

- `loom-runtime-bench --rounds 5 . tests/benchmarks/<name>.scenario` runs one benchmark and prints its name, the time in nanoseconds for all the measured runs, and the hash of its final state, which must match the scenario's `check` line. `--still` runs it with animations off, to see what animating costs. `--written` also writes each update as the app reads it, and `--right-to-left` turns the page around.
- `bench/run.sh` compares the interpreter with Swift's and CPython's; it needs `LOOM_SWIFT`, a checkout of Swift Loom.
- `bench/runtime.sh` compares whole pages with Swift's, with the CPU time and peak memory of each, on macOS; it needs `LOOM_SWIFT` too. `NAMES` picks benchmarks.
- `bench/profile.sh <benchmark> [seconds] [engine|swift]` samples one benchmark on macOS and prints where the time goes, by function and with what each calls.
- `bench/tests/memory.rs` and `engine/tests/memory.rs` count what a view holds, and check that a view freed leaves nothing behind. Run them with `--nocapture` to see the numbers.
- `bench/swift/answers.sh` and `tools/*/refresh.sh` regenerate Swift's answers. They need macOS and Swift.

Compare a change against the commit before it, built the same way.

## Writing docs

The manual is for people and agents who write pages, and `docs/` for those who work on the engine. Write plain, short sentences that say what happens, with numbers. Say what Swift does where the engine differs. A doc's figures carry the date and machine they were measured on.
