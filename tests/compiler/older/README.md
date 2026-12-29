# Pages that only the old language can say

The engine reads compiled pages of older versions, and some of what they hold can't be written in the new language. These pages keep the tests of that. Each has its text beside it, in the old language.

A folder is named after the test file that uses it, and a page after its test, with a number if the test has several. The folders that start with `drawing` belong to `windows/tests`: the tests that draw all pages of `tests/drawing/edges`, `materials` and `motion` also draw those of `drawing_edges`, `drawing_materials` and `drawing_motion`.

The other tests give the text and get the compiled page, by the `older/mod.rs` in `compiler/tests`, `engine/tests` and `windows/tests`. A text that has no page here fails, except in `direction.rs`, `only_old.rs` and `keyboard`: there the old compiler takes it. Four tests need that, and they go with that compiler.

- **When the engine loses a feature,** its test, its page and its text go together.
- **To change or add a page,** use the compiler of `46fbcfac`, the last commit before the pages moved to the new language. Change the text in the test and here, then run this from the top of that commit:

```
cargo run --release -p loom-compile -- --library tests/runtime/libraries/api.json -o <name>.page <name>.loom
```

`engine/forever` and `engine/ripples` need `--library app.json` instead, and `host/the_app_s_own_modifiers_reach_the_look` needs `--library look.json`. Both are in this folder.

- **What can't be here:** a page that the reader of compiled files refuses, such as one with more than 128 views inside each other or a view with more than 64 properties.
