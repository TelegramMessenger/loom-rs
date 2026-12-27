use super::{Entry, Form, Kind, entry, form, label, takes};

const fn function(section: u8, name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::Function, section, name, forms, says)
}

const fn action(section: u8, name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::Action, section, name, forms, says)
}

const fn source(name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::Source, 30, name, forms, says)
}

const ROUNDED: &[Form] = &[form(&[takes("n", "number")]).gives("int"), form(&[takes("n", "px | pxPart")]).gives("px")];

pub static FUNCTIONS: &[Entry] = &[
    function(
        30,
        "count",
        &[
            form(&[takes("text", "string")]).gives("int"),
            form(&[takes("list", "[T]")]).gives("int"),
            form(&[takes("dictionary", "[string: T]")]).gives("int"),
            form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("int"),
        ],
        "How many characters or items",
    ),
    function(
        30,
        "isEmpty",
        &[
            form(&[takes("text", "string")]).gives("bool"),
            form(&[takes("list", "[T]")]).gives("bool"),
            form(&[takes("dictionary", "[string: T]")]).gives("bool"),
        ],
        "Whether there is nothing in it",
    ),
    function(
        30,
        "contains",
        &[
            form(&[takes("text", "string"), takes("part", "string")]).gives("bool"),
            form(&[takes("list", "[T]"), takes("item", "T")]).gives("bool"),
            form(&[takes("dictionary", "[string: T]"), takes("key", "string")]).gives("bool"),
        ],
        "Whether it holds that",
    ),
    function(
        30,
        "startsWith",
        &[form(&[takes("text", "string"), takes("part", "string")]).gives("bool")],
        "Whether the text starts with it",
    ),
    function(
        30,
        "endsWith",
        &[form(&[takes("text", "string"), takes("part", "string")]).gives("bool")],
        "Whether the text ends with it",
    ),
    function(
        30,
        "indexOf",
        &[
            form(&[takes("text", "string"), takes("part", "string"), takes("from", "int").or("0")]).gives("int"),
            form(&[takes("list", "[T]"), takes("item", "T"), takes("from", "int").or("0")]).gives("int"),
        ],
        "Where it is, or -1",
    ),
    function(
        30,
        "substring",
        &[form(&[takes("text", "string"), takes("from", "int"), takes("to", "int").optional()]).gives("string")],
        "The characters from one place up to another",
    ),
    function(
        30,
        "split",
        &[form(&[takes("text", "string"), takes("separator", "string")]).gives("[string]")],
        "The parts between separators",
    ),
    function(
        30,
        "replace",
        &[form(&[takes("text", "string"), takes("old", "string"), takes("new", "string")]).gives("string")],
        "The text with every old replaced",
    ),
    function(
        30,
        "join",
        &[form(&[takes("list", "[string]"), takes("separator", "string").or("\", \"")]).gives("string")],
        "The texts with a separator between them",
    ),
    function(30, "trim", &[form(&[takes("text", "string")]).gives("string")], "Without white space at either end"),
    function(30, "upper", &[form(&[takes("text", "string")]).gives("string")], "In capitals"),
    function(30, "lower", &[form(&[takes("text", "string")]).gives("string")], "In small letters"),
    function(
        30,
        "padStart",
        &[form(&[takes("text", "string"), takes("width", "int"), takes("pad", "string").or("\" \"")]).gives("string")],
        "Filled up before it",
    ),
    function(
        30,
        "padEnd",
        &[form(&[takes("text", "string"), takes("width", "int"), takes("pad", "string").or("\" \"")]).gives("string")],
        "Filled up after it",
    ),
    function(
        30,
        "reverse",
        &[form(&[takes("text", "string")]).gives("string"), form(&[takes("list", "[T]")]).gives("[T]")],
        "The other way around",
    ),
    function(30, "utf16", &[form(&[takes("text", "string")]).gives("int")], "The length in UTF-16 units"),
    function(30, "abs", &[form(&[takes("n", "numeric")]).gives("numeric")], "Without its sign"),
    function(30, "round", ROUNDED, "The nearest whole number"),
    function(30, "floor", ROUNDED, "The whole number below"),
    function(30, "ceil", ROUNDED, "The whole number above"),
    function(
        30,
        "min",
        &[
            form(&[takes("list", "[numeric]")]).gives("numeric?"),
            form(&[takes("values", "numeric").many()]).gives("numeric"),
        ],
        "The smallest",
    ),
    function(
        30,
        "max",
        &[
            form(&[takes("list", "[numeric]")]).gives("numeric?"),
            form(&[takes("values", "numeric").many()]).gives("numeric"),
        ],
        "The largest",
    ),
    function(
        30,
        "clamp",
        &[form(&[takes("n", "numeric"), takes("low", "numeric"), takes("high", "numeric")]).gives("numeric")],
        "Held between two others",
    ),
    function(
        30,
        "fixed",
        &[form(&[takes("n", "number"), takes("digits", "int")]).gives("string")],
        "A text with that many digits after the point",
    ),
    function(30, "sin", &[form(&[takes("x", "number")]).gives("number")], "In radians"),
    function(30, "cos", &[form(&[takes("x", "number")]).gives("number")], "In radians"),
    function(30, "tan", &[form(&[takes("x", "number")]).gives("number")], "In radians"),
    function(
        30,
        "atan2",
        &[form(&[takes("y", "number"), takes("x", "number")]).gives("number")],
        "The angle, in radians",
    ),
    function(30, "sqrt", &[form(&[takes("x", "number")]).gives("number")], "The square root"),
    function(30, "pow", &[form(&[takes("x", "number"), takes("y", "number")]).gives("number")], "A power"),
    function(
        30,
        "random",
        &[
            form(&[takes("seed", "int")]).gives("number"),
            form(&[takes("seed", "int"), takes("below", "int")]).gives("int"),
        ],
        "The same for the same seed",
    ),
    function(
        30,
        "mix",
        &[
            form(&[takes("a", "number"), takes("b", "number"), takes("t", "number")]).gives("number"),
            form(&[takes("a", "color"), takes("b", "color"), takes("t", "number")]).gives("color"),
        ],
        "Between two numbers or two colors",
    ),
    function(30, "log", &[form(&[takes("x", "number")]).gives("number")], "The natural logarithm"),
    function(30, "isFinite", &[form(&[takes("x", "number")]).gives("bool")], "Neither infinite nor undefined"),
    function(30, "int", &[form(&[takes("text", "string")]).gives("int?")], "The whole number that a text writes"),
    function(30, "number", &[form(&[takes("text", "string")]).gives("number?")], "The number that a text writes"),
    function(30, "first", &[form(&[takes("list", "[T]")]).gives("T?")], "The first item"),
    function(30, "last", &[form(&[takes("list", "[T]")]).gives("T?")], "The last item"),
    function(
        30,
        "at",
        &[form(&[takes("list", "[T]"), takes("index", "int")]).gives("T?")],
        "An item, or nil outside the list",
    ),
    function(
        30,
        "slice",
        &[form(&[takes("list", "[T]"), takes("from", "int"), takes("to", "int").optional()]).gives("[T]")],
        "The items from one place up to another",
    ),
    function(
        30,
        "range",
        &[form(&[takes("n", "int")]).gives("[int]"), form(&[takes("low", "int"), takes("high", "int")]).gives("[int]")],
        "Whole numbers up to one",
    ),
    function(
        30,
        "sum",
        &[
            form(&[takes("list", "[int]")]).gives("int"),
            form(&[takes("list", "[number]")]).gives("number"),
            form(&[takes("list", "[T]"), takes("of", "(T, int) => int")]).gives("int"),
            form(&[takes("list", "[T]"), takes("of", "(T, int) => number")]).gives("number"),
        ],
        "Added up",
    ),
    function(30, "sort", &[form(&[takes("list", "[ordered]")]).gives("[ordered]")], "From the smallest to the largest"),
    function(30, "unique", &[form(&[takes("list", "[T]")]).gives("[T]")], "The first of each value"),
    function(
        30,
        "zip",
        &[form(&[takes("a", "[T]"), takes("b", "[T]")]).gives("[[T]]")],
        "Pairs, as many as the shorter list has",
    ),
    function(
        30,
        "chunk",
        &[form(&[takes("list", "[T]"), takes("size", "int")]).gives("[[T]]")],
        "Lists of that many items",
    ),
    function(
        30,
        "map",
        &[form(&[takes("list", "[T]"), takes("to", "(T, int) => R")]).gives("[R]")],
        "What a function makes of each item",
    ),
    function(
        30,
        "filter",
        &[form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("[T]")],
        "The items for which it is true",
    ),
    function(
        30,
        "any",
        &[form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("bool")],
        "Whether it is true for one",
    ),
    function(
        30,
        "all",
        &[form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("bool")],
        "Whether it is true for every one",
    ),
    function(
        30,
        "find",
        &[form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("T?")],
        "The first for which it is true",
    ),
    function(
        30,
        "findIndex",
        &[form(&[takes("list", "[T]"), takes("where", "(T, int) => bool")]).gives("int")],
        "Where that one is, or -1",
    ),
    function(
        30,
        "sortBy",
        &[form(&[takes("list", "[T]"), takes("by", "(T, int) => ordered")]).gives("[T]")],
        "In the order of what a function gives",
    ),
    function(
        30,
        "minBy",
        &[form(&[takes("list", "[T]"), takes("by", "(T, int) => ordered")]).gives("T?")],
        "The item for which it is smallest",
    ),
    function(
        30,
        "maxBy",
        &[form(&[takes("list", "[T]"), takes("by", "(T, int) => ordered")]).gives("T?")],
        "The item for which it is largest",
    ),
    function(
        30,
        "reduce",
        &[form(&[takes("list", "[T]"), takes("first", "R"), takes("with", "(R, T, int) => R")]).gives("R")],
        "One value made from all items",
    ),
    function(
        30,
        "groupBy",
        &[form(&[takes("list", "[T]"), takes("by", "(T, int) => string")]).gives("[string: [T]]")],
        "Lists by what a function gives",
    ),
    function(30, "keys", &[form(&[takes("dictionary", "[string: T]")]).gives("[string]")], "The keys, in order"),
    function(30, "values", &[form(&[takes("dictionary", "[string: T]")]).gives("[T]")], "The values, in order"),
    source(
        "time.now",
        &[
            form(&[label("every", "number").or("1"), label("running", "bool").or("true")]).gives("date"),
            form(&[]).gives("date").at_once(),
        ],
        "The moment",
    ),
    source(
        "time.tick",
        &[form(&[
            label("every", "number").needed(),
            label("limit", "int"),
            label("restart", "T"),
            label("running", "bool").or("true"),
        ])
        .gives("int")],
        "0, 1, 2 and so on",
    ),
    source(
        "time.frame",
        &[form(&[label("rate", "number").or("60"), label("restart", "T"), label("running", "bool").or("true")])
            .gives("number")],
        "The seconds since it started, for each frame",
    ),
    function(
        30,
        "time.parts",
        &[form(&[takes("date", "date"), label("utc", "bool").or("false")]).gives("DateParts")],
        "The year, the month and so on",
    ),
    function(30, "time.seconds", &[form(&[takes("date", "date")]).gives("number")], "Seconds since 1970"),
    entry(Kind::Async, 30, "sleep", &[form(&[takes("seconds", "number")])], "Goes on later"),
    function(
        30,
        "format.number",
        &[form(&[takes("n", "number"), takes("digits", "int").optional()]).gives("string")],
        "A number",
    ),
    function(
        30,
        "format.percent",
        &[form(&[takes("fraction", "number"), takes("digits", "int").optional()]).gives("string")],
        "A fraction, as a percentage",
    ),
    function(
        30,
        "format.currency",
        &[form(&[takes("amount", "int"), takes("code", "string")]).gives("string")],
        "An amount in the currency's smallest unit",
    ),
    function(
        30,
        "format.date",
        &[form(&[takes("date", "date"), takes("style", "DateStyle").or(".medium")]).gives("string")],
        "A date, a time or both",
    ),
    function(
        30,
        "format.relativeDate",
        &[form(&[takes("date", "date"), takes("to", "date")]).gives("string")],
        "A date, as seen from another",
    ),
    function(
        30,
        "format.duration",
        &[form(&[takes("seconds", "number"), takes("style", "DurationStyle").or(".units")]).gives("string")],
        "A number of seconds",
    ),
    function(30, "format.fileSize", &[form(&[takes("bytes", "int")]).gives("string")], "A number of bytes"),
    function(30, "format.compact", &[form(&[takes("n", "number")]).gives("string")], "A short number"),
    function(30, "text.digits", &[form(&[takes("text", "string")]).gives("string")], "Only the digits, as 0 to 9"),
    function(
        30,
        "text.number",
        &[form(&[takes("text", "string")]).gives("int?")],
        "The whole number that those digits write",
    ),
    function(
        19,
        "l10n",
        &[form(&[takes("key", "string"), label("count", "int"), takes("values", "string | number").optional().many()])
            .gives("string")],
        "The app's text for a key",
    ),
    function(
        20,
        "color",
        &[
            form(&[label("light", "color").needed(), label("dark", "color").needed()]).gives("color"),
            form(&[label("h", "number").needed(), label("s", "number").needed(), label("l", "number").needed()])
                .gives("color"),
        ],
        "One color for each theme, or one from a hue",
    ),
    function(
        20,
        "opacity",
        &[form(&[takes("color", "color"), takes("n", "number")]).gives("color")],
        "The color, less opaque",
    ),
    function(
        28,
        "delay",
        &[form(&[takes("curve", "curve"), takes("seconds", "number")]).gives("curve")],
        "The curve, after a wait",
    ),
    action(
        22,
        "scroll.to",
        &[
            form(&[
                takes("id", "string"),
                takes("place", "ScrollPlace").or(".nearest"),
                label("animated", "bool").or("true"),
            ]),
            form(&[
                takes("id", "string"),
                label("row", "T").needed(),
                takes("place", "ScrollPlace").or(".nearest"),
                label("animated", "bool").or("true"),
            ]),
            form(&[takes("id", "string"), label("offset", "number").needed(), label("animated", "bool").or("true")]),
        ],
        "Scrolls to an element, an end, a row or an offset",
    ),
    action(27, "ui.focus", &[form(&[takes("id", "string")])], "Moves the keyboard to an element"),
    action(27, "ui.unfocus", &[form(&[])], "Gives the keyboard back"),
    action(31, "cancel", &[form(&[takes("timer", "Timer")])], "Stops a timer"),
];
