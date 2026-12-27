use super::{
    ANY_OR_SPAN, Argument, EACH_FOR, Entry, FIELD, Form, HOLDS_VIEWS, Kind, PICTURE, SCROLLS, SHAPE, SPAN, TEXT,
    TEXT_OR_SPAN, TINTED, entry, form, label, takes,
};

const SWIPES: &[Argument] = &[
    label("leading", "[RevealAction]"),
    label("trailing", "[RevealAction]"),
    label("edge", "number").or("0"),
    label("trailingInset", "number").or("0"),
    label("style", "string"),
    label("surface", "color"),
    label("surfaceRadius", "number").or("14"),
    label("surfaceInset", "number").or("3"),
];
const POINTED: &[&str] = &["hover", "press"];

const fn modifier(section: u8, name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    entry(Kind::Modifier, section, name, forms, says)
}

pub static MODIFIERS: &[Entry] = &[
    modifier(
        18,
        "frame",
        &[form(&[
            label("width", "extent"),
            label("height", "extent"),
            label("minWidth", "extent"),
            label("maxWidth", "extent"),
            label("minHeight", "extent"),
            label("maxHeight", "extent"),
        ])],
        "The size, or its limits",
    ),
    modifier(18, "fillWidth", &[form(&[])], "All the width that is offered"),
    modifier(18, "fillHeight", &[form(&[])], "All the height that is offered"),
    modifier(18, "grow", &[form(&[takes("share", "number").or("1")])], "A share of what is left in a stack"),
    modifier(18, "priority", &[form(&[takes("n", "number")])], "Who keeps their width when there isn't enough"),
    modifier(18, "aspect", &[form(&[takes("ratio", "number")])], "Width divided by height"),
    modifier(
        18,
        "padding",
        &[form(&[
            takes("all", "length").or("0"),
            label("h", "length"),
            label("v", "length"),
            label("top", "length"),
            label("bottom", "length"),
            label("leading", "length"),
            label("trailing", "length"),
        ])],
        "Room inside the frame",
    ),
    modifier(
        18,
        "margin",
        &[form(&[
            takes("all", "length").or("0"),
            label("h", "length"),
            label("v", "length"),
            label("top", "length"),
            label("bottom", "length"),
            label("leading", "length"),
            label("trailing", "length"),
        ])],
        "Room outside the frame",
    ),
    modifier(18, "align", &[form(&[takes("place", "Alignment")])], "Where the content goes in the frame"),
    modifier(
        18,
        "alignSelf",
        &[form(&[takes("place", "HorizontalAlignment | VerticalAlignment | Alignment")])],
        "This child alone, against its stack",
    ),
    modifier(
        18,
        "justify",
        &[form(&[takes("place", "Justify")]).on(&["VStack", "HStack"])],
        "Children along the stack when none grows",
    ),
    modifier(18, "hidden", &[form(&[takes("condition", "bool").or("true")])], "Takes no room, and keeps its state"),
    modifier(
        18,
        "offset",
        &[form(&[label("x", "length").or("0"), label("y", "length").or("0")])],
        "Drawn somewhere else",
    ),
    modifier(
        18,
        "scale",
        &[form(&[takes("s", "number")]), form(&[label("x", "number").or("1"), label("y", "number").or("1")])],
        "Drawn larger or smaller",
    )
    .states(POINTED),
    modifier(18, "rotation", &[form(&[takes("degrees", "number")])], "Drawn turned"),
    modifier(18, "anchor", &[form(&[takes("place", "Alignment")])], "What scale and rotation turn around"),
    modifier(18, "transform", &[form(&[takes("matrix", "[number]")])], "A matrix of 6 or 16 numbers"),
    modifier(18, "direction", &[form(&[takes("direction", "Direction")])], "The direction for what is inside")
        .inherits(),
    modifier(18, "mirrored", &[form(&[]).on(PICTURE)], "A picture that turns around with the direction"),
    modifier(18, "geometry", &[form(&[takes("frame", "Frame").bound()])], "Writes its place and size into a state"),
    modifier(18, "id", &[form(&[takes("name", "string")])], "A name for scroll, ui.focus and tests"),
    modifier(
        19,
        "font",
        &[
            form(&[
                takes("name", "font").optional(),
                label("size", "number"),
                label("weight", "FontWeight | int"),
                label("italic", "bool"),
                label("design", "FontDesign"),
                label("digits", "Digits"),
            ])
            .on(ANY_OR_SPAN),
            form(&[
                takes("size", "number"),
                label("weight", "FontWeight | int"),
                label("italic", "bool"),
                label("design", "FontDesign"),
                label("digits", "Digits"),
            ])
            .on(ANY_OR_SPAN),
        ],
        "All about the font",
    )
    .inherits(),
    modifier(19, "bold", &[form(&[]).on(TEXT_OR_SPAN)], "Bold"),
    modifier(19, "italic", &[form(&[]).on(TEXT_OR_SPAN)], "Italic"),
    modifier(
        19,
        "foreground",
        &[form(&[takes("paint", "paint")]).on(ANY_OR_SPAN)],
        "The color of a text or an icon, or a gradient",
    )
    .states(POINTED)
    .inherits(),
    modifier(19, "underline", &[form(&[]).on(TEXT_OR_SPAN)], "A line under the text"),
    modifier(19, "strikethrough", &[form(&[]).on(TEXT_OR_SPAN)], "A line through the text"),
    modifier(19, "link", &[form(&[takes("target", "string")]).on(SPAN)], "A link, for onLink"),
    modifier(19, "spoiler", &[form(&[]).on(SPAN)], "Under dust until a tap"),
    modifier(19, "lineLimit", &[form(&[takes("n", "int")]).on(&["Text", "TextField"])], "The most lines"),
    modifier(
        19,
        "truncation",
        &[form(&[takes("where", "Truncation")]).on(TEXT)],
        "Where a text that is too long is cut",
    ),
    modifier(19, "textAlign", &[form(&[takes("align", "TextAlign")]).on(TEXT)], "How the lines line up"),
    modifier(
        19,
        "lineHeight",
        &[form(&[takes("height", "number | percent")])],
        "The height of a line, in points or of the font's size",
    )
    .inherits(),
    modifier(
        19,
        "revealsSpoilers",
        &[form(&[takes("condition", "bool").or("true")]).on(TEXT)],
        "Whether a tap on a spoiler shows it",
    ),
    modifier(
        19,
        "textTransition",
        &[form(&[takes("kind", "TextTransition")]).on(TEXT)],
        "How one text turns into the next",
    ),
    modifier(20, "background", &[form(&[takes("paint", "paint")])], "Behind the view, or behind a run of text")
        .states(POINTED),
    modifier(20, "fill", &[form(&[takes("paint", "paint")]).on(SHAPE)], "What a shape is filled with"),
    modifier(
        20,
        "stroke",
        &[form(&[
            takes("paint", "paint"),
            label("width", "number").or("1"),
            label("from", "number").or("0"),
            label("to", "number").or("1"),
            label("cap", "LineCap").or(".flat"),
            label("join", "LineJoin").or(".miter"),
            label("dash", "[number]"),
        ])
        .on(SHAPE)],
        "The line around a shape, or a part of it",
    ),
    modifier(
        20,
        "border",
        &[form(&[
            takes("paint", "paint"),
            takes("width", "length").or("1"),
            label("top", "length"),
            label("bottom", "length"),
            label("leading", "length"),
            label("trailing", "length"),
            label("background", "BorderBackground").or(".full"),
        ])],
        "A line inside the frame",
    )
    .states(POINTED),
    modifier(
        20,
        "cornerRadius",
        &[form(&[
            takes("all", "length | Corners").or("0"),
            label("top", "length"),
            label("bottom", "length"),
            label("topLeading", "length"),
            label("topTrailing", "length"),
            label("bottomLeading", "length"),
            label("bottomTrailing", "length"),
        ])],
        "Round corners",
    ),
    modifier(20, "clip", &[form(&[])], "To the frame and its corners, or that much less"),
    modifier(20, "opacity", &[form(&[takes("n", "number")])], "The view and all that is in it, as one").states(POINTED),
    modifier(
        20,
        "shadow",
        &[form(&[
            takes("color", "color"),
            label("radius", "number").needed(),
            label("x", "number").or("0"),
            label("y", "number").or("0"),
        ])],
        "A shadow behind the view",
    ),
    modifier(21, "fit", &[form(&[takes("how", "Fit")]).on(PICTURE)], "How a picture fills its frame"),
    modifier(
        22,
        "onLoadMore",
        &[form(&[
            takes("end", "ListEnd").or(".end"),
            label("within", "number").or("800"),
            label("when", "bool").or("true"),
        ])
        .on(SCROLLS)
        .runs(&[])],
        "Runs when that end is near, and again only after new rows came",
    ),
    modifier(
        22,
        "sticky",
        &[form(&[takes("edge", "StickyEdge").or(".top")])],
        "Stays in sight while its Group, or its list, does",
    ),
    modifier(
        22,
        "contentAnimation",
        &[form(&[takes("curve", "curve")]).on(HOLDS_VIEWS)],
        "Children that come, go, move or change size animate",
    ),
    modifier(
        22,
        "onMove",
        &[form(&[]).on(EACH_FOR).runs(&[("e", "Move<T>")])],
        "A row of this `for` was dragged to another place",
    ),
    modifier(22, "movable", &[form(&[takes("condition", "bool").or("true")])], "Whether this row can be dragged"),
    modifier(
        22,
        "moveHandle",
        &[form(&[takes("condition", "bool").or("true")])],
        "The place to drag a row by, which is then dragged only there",
    ),
    modifier(22, "reveal", &[form(SWIPES)], "Swipe actions that the app draws"),
    modifier(23, "tint", &[form(&[takes("color", "color")]).on(TINTED)], "The color of a control"),
    modifier(23, "compact", &[form(&[takes("condition", "bool").or("true")]).on(&["Segments"])], "A lower control"),
    modifier(22, "onReveal", &[form(&[]).runs(&[("action", "string")])], "One of them was chosen"),
    modifier(
        22,
        "contentInsets",
        &[form(&[label("top", "number").or("0"), label("bottom", "number").or("0")]).on(SCROLLS)],
        "Room before and after what scrolls",
    ),
    modifier(
        22,
        "scrollBar",
        &[form(&[
            takes("shown", "ScrollBarShown").or(".automatic"),
            label("top", "number").or("0"),
            label("bottom", "number").or("0"),
        ])
        .on(SCROLLS)],
        "Hides the scroll bar, or shortens it",
    ),
    modifier(
        22,
        "elastic",
        &[form(&[takes("condition", "bool").or("true")]).on(SCROLLS)],
        "Whether it can be pulled past its ends",
    ),
    modifier(23, "secure", &[form(&[]).on(FIELD)], "Hides what is typed"),
    modifier(23, "limit", &[form(&[takes("n", "int")]).on(FIELD)], "The most characters"),
    modifier(23, "onSubmit", &[form(&[]).on(FIELD).runs(&[])], "Return in a field"),
    modifier(25, "tooltip", &[form(&[takes("text", "string")])], "What shows when the pointer rests on it"),
    modifier(27, "onTap", &[form(&[]).runs(&[("e", "Tap")])], "Released over the view, or Enter or Space"),
    modifier(27, "onDoubleTap", &[form(&[]).runs(&[("e", "Tap")])], "Tapped twice"),
    modifier(27, "onLongPress", &[form(&[]).runs(&[("e", "Tap")])], "Held"),
    modifier(27, "onPress", &[form(&[]).runs(&[("e", "Press")])], "Pressed, and let go"),
    modifier(27, "onHover", &[form(&[]).runs(&[("e", "Hover")])], "The pointer came or went"),
    modifier(
        27,
        "onDrag",
        &[form(&[label("axis", "Axis")]).runs(&[("e", "Drag")])],
        "While it is dragged, and at the end",
    ),
    modifier(27, "onPinch", &[form(&[]).runs(&[("e", "Pinch")])], "For each step of a pinch"),
    modifier(27, "onRotate", &[form(&[]).runs(&[("e", "Rotate")])], "For each step of a turn"),
    modifier(27, "onMenu", &[form(&[]).runs(&[("e", "Tap")])], "Asks for a menu that the page places itself"),
    modifier(27, "onScroll", &[form(&[]).runs(&[("e", "Scroll")])], "For wheel and touchpad"),
    modifier(
        27,
        "onKey",
        &[form(&[takes("key", "string"), label("when", "bool").or("true")]).runs(&[("e", "Key")])],
        "A key, while the keyboard is inside the view or nowhere",
    ),
    modifier(27, "onFocus", &[form(&[]).runs(&[("e", "Focus")])], "Got or lost the keyboard"),
    modifier(27, "onLink", &[form(&[]).runs(&[("url", "string")])], "A link in the text"),
    modifier(
        27,
        "onChange",
        &[form(&[])
            .on(&["Pager", "Toggle", "CheckBox", "RadioButton", "Slider", "Segments", "ComboBox", "TextField"])
            .runs(&[("now", "T")])],
        "A control changed",
    ),
    modifier(27, "disabled", &[form(&[takes("condition", "bool").or("true")])], "Turns off everything inside")
        .inherits(),
    modifier(27, "focusable", &[form(&[takes("condition", "bool").or("true")])], "Whether Tab stops here"),
    modifier(27, "cursor", &[form(&[takes("shape", "Cursor")])], "The pointer's shape over it"),
    modifier(
        28,
        "animation",
        &[form(&[takes("curve", "curve"), label("for", "AnimationKind").needed()])],
        "How this view's changes of one kind move",
    ),
    modifier(
        28,
        "transition",
        &[form(&[takes("in", "Transition"), label("out", "Transition"), takes("curve", "curve").optional()])],
        "How it comes and goes",
    ),
    modifier(
        28,
        "keyframes",
        &[form(&[
            label("scale", "[number]"),
            label("opacity", "[number]"),
            label("rotation", "[number]"),
            label("x", "[number]"),
            label("y", "[number]"),
            label("background", "[color]"),
            label("foreground", "[color]"),
            label("times", "[number]"),
            label("duration", "number").needed(),
            label("curve", "curve").or(".linear"),
            label("repeat", "int | Repeat").or("1"),
            label("reverses", "bool").or("false"),
            label("restart", "T"),
        ])],
        "Plays by itself",
    ),
    modifier(
        28,
        "matchedGeometry",
        &[form(&[takes("name", "string")])],
        "One element in two places flies between them",
    ),
    modifier(
        29,
        "accessibility",
        &[form(&[
            takes("label", "string").optional(),
            label("role", "Role"),
            label("value", "string"),
            label("hint", "string"),
            label("selected", "bool"),
            label("hidden", "bool"),
        ])],
        "What a screen reader says",
    ),
    modifier(
        29,
        "onAccessibilityAction",
        &[form(&[takes("names", "[string]")]).runs(&[("i", "int")])],
        "More things it can do",
    ),
    modifier(29, "onAccessibilityPress", &[form(&[]).runs(&[])], "Instead of the tap, for a screen reader"),
];
