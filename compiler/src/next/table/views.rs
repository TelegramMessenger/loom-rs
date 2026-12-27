use super::{Entry, Form, Kind, Preset, entry, form, label, takes};

const fn view(section: u8, name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::View, section, name, forms, says)
}

const fn control(name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::Control, 23, name, forms, says)
}

const fn preset(of: &'static str, modifier: &'static str, argument: &'static str, value: &'static str) -> Preset {
    Preset { of, modifier, argument, value }
}

pub static TITLED_BUTTON: &[Preset] = &[
    preset("Button", "font", "size", "13"),
    preset("Button", "font", "weight", ".medium"),
    preset("Button", "foreground", "paint", ".accentText"),
    preset("Button", "padding", "h", "12"),
    preset("Button", "padding", "v", "6"),
    preset("Button", "background", "paint", ".accent"),
    preset("Button", "cornerRadius", "all", "8"),
    preset("Button", "scale", "press", "0.97"),
    preset("Button", "cursor", "shape", ".hand"),
    preset("Button", "opacity", "disabled", "0.5"),
    preset("Text", "lineLimit", "n", "1"),
];

pub static VIEWS: &[Entry] = &[
    view(
        17,
        "VStack",
        &[form(&[label("spacing", "length").or("0"), label("alignment", "HorizontalAlignment").or(".leading")])
            .views()],
        "Children from top to bottom",
    ),
    view(
        17,
        "HStack",
        &[form(&[label("spacing", "length").or("0"), label("alignment", "VerticalAlignment").or(".center")]).views()],
        "Children from the leading to the trailing edge",
    ),
    view(
        17,
        "ZStack",
        &[form(&[label("alignment", "Alignment").or(".center")]).views()],
        "Children on top of each other",
    ),
    view(
        17,
        "Grid",
        &[form(&[
            label("columns", "int | [Column]").needed(),
            label("spacing", "length").or("0"),
            label("rowSpacing", "length").or("0"),
        ])
        .views()],
        "Rows of cells",
    ),
    view(
        17,
        "Wrap",
        &[form(&[
            label("spacing", "length").or("0"),
            label("rowSpacing", "length").or("0"),
            label("alignment", "HorizontalAlignment").or(".leading"),
        ])
        .views()],
        "Starts a new row when one is full",
    ),
    view(17, "Group", &[form(&[]).views()], "Several views as one, laid out by the parent"),
    view(17, "ViewThatFits", &[form(&[]).views()], "The first child that fits"),
    view(17, "Spacer", &[form(&[label("min", "length").or("0")])], "Free space in a stack"),
    view(17, "Divider", &[form(&[])], "A line across the stack"),
    view(
        19,
        "Text",
        &[form(&[takes("text", "string")]), form(&[]).only(&["Span"]), form(&[label("spans", "[Span]").needed()])],
        "A text in one style, or in several",
    ),
    view(
        19,
        "Span",
        &[form(&[takes("text", "string")]), form(&[label("image", "image | string").needed()])],
        "A run of a text, or a picture in its line",
    ),
    view(20, "Rectangle", &[form(&[])], "A rectangle"),
    view(20, "Circle", &[form(&[])], "A circle"),
    view(
        20,
        "Path",
        &[form(&[takes("data", "string"), label("box", "Size"), label("holes", "bool").or("false")])],
        "A shape from SVG path data",
    ),
    view(
        21,
        "Image",
        &[form(&[takes("name", "image | string"), label("hover", "image | string"), label("press", "image | string")])],
        "A picture of the app's, by name",
    ),
    view(21, "Surface", &[form(&[takes("name", "string")])], "What another engine draws"),
    view(21, "Port", &[form(&[takes("name", "string")])], "A control of the app's own"),
    view(
        22,
        "ScrollView",
        &[form(&[
            takes("axis", "Axis").or(".vertical"),
            label("anchor", "ListEnd").or(".start"),
            label("offset", "number").bound(),
        ])
        .views()],
        "Scrolls what is in it, and builds all of it",
    ),
    view(
        22,
        "List",
        &[form(&[
            takes("axis", "Axis").or(".vertical"),
            label("spacing", "length").or("0"),
            label("columns", "int | Columns").or("1"),
            label("anchor", "ListEnd").or(".start"),
        ])
        .views()],
        "Scrolls, and builds only the rows near the screen",
    ),
    view(22, "Pager", &[form(&[takes("page", "string | int | T").bound()]).views()], "One page at a time, by its key"),
    control(
        "Button",
        &[form(&[takes("title", "string")]), form(&[]).views()],
        "A button with a title, or with views of its own",
    ),
    control("Toggle", &[form(&[takes("on", "bool").either()]).views()], "A switch"),
    control(
        "CheckBox",
        &[form(&[takes("on", "bool").either(), label("mixed", "bool").or("false")]).views()],
        "A check box",
    ),
    control(
        "RadioButton",
        &[form(&[takes("choice", "T").either(), takes("option", "T")]).views()],
        "On while the choice is its option",
    ),
    control(
        "Slider",
        &[form(&[
            takes("value", "number").either(),
            label("min", "number").or("0"),
            label("max", "number").or("1"),
            label("step", "number"),
            label("ticks", "number").or("0"),
        ])],
        "A value between two ends",
    ),
    control(
        "Progress",
        &[form(&[takes("value", "number"), label("min", "number").or("0"), label("max", "number").or("1")])],
        "How far something is",
    ),
    control("Spinner", &[form(&[])], "Something goes on"),
    control(
        "Segments",
        &[form(&[takes("choice", "T").either()]).only(&["Option"])],
        "One of a few choices, side by side",
    ),
    control(
        "ComboBox",
        &[form(&[takes("choice", "T").either()]).only(&["Option"])],
        "One of many choices, in a list that opens",
    ),
    control("Option", &[form(&[takes("value", "T")]).views()], "A choice of Segments or a ComboBox"),
    control(
        "TextField",
        &[form(&[takes("text", "string").either(), label("placeholder", "string").or("\"\"")])],
        "A text that the user types",
    ),
];
