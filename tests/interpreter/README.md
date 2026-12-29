# The interpreter's pages

`pages` has two pages of handlers with little on the screen, for the tests that change pages at random or walk through their functions.

`compiled` has 18 compiled pages, each beside the text that it was made from. They are in the old language, which has expressions that the new one can't write, such as a sum of a text and a list. `compiler/tests/interpreter.rs` reads the `.page` files, runs every expression with 11 sets of values on both interpreters, and compares the results with `answers`. Once the old compiler is gone, nothing can make these files again: then the text beside them only says what is in them.
