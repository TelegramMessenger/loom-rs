pub struct Argument<'a> {
    pub label: &'a str,
    pub values: Vec<&'a str>,
}

pub const KEYWORDS: &[(&str, &str)] = &[
    ("title", "title \"Name\""),
    ("state", "state name: type = value"),
    ("let", "let name = value"),
    ("component", "component Name(argument: type = value) { views }"),
    ("func", "func name(argument: type) -> type = value"),
    ("async", "async func name(argument) { statements }"),
    ("on", "on event(argument) { statements }"),
    ("type", "type Name { field: type }"),
    ("enum", "enum Name { case, case(type) }"),
    ("import", "import library, import name from \"./file.loom\""),
    ("export", "export component, func, type, enum or let"),
    ("meta", "meta name = value"),
];

pub const VIEW_KEYWORDS: &[(&str, &str)] = &[
    ("if", "if condition { views } else { views }"),
    ("for", "for item in items key item.id { views }"),
    ("match", "match value { case => views }"),
    ("slot", "slot name { views }"),
];

pub const ACTION_KEYWORDS: &[(&str, &str)] = &[
    ("if", "if condition { statements } else { statements }"),
    ("for", "for item in items { statements }"),
    ("let", "let name = value"),
    ("var", "var name = value"),
    ("emit", "emit(\"event\", arguments)"),
    ("return", "return value"),
    ("withAnimation", "withAnimation(duration, curve) { statements }"),
    ("after", "after(seconds) { statements }"),
    ("every", "every(seconds) { statements }"),
    ("debounce", "debounce(\"name\", seconds) { statements }"),
    ("throttle", "throttle(\"name\", seconds) { statements }"),
    ("cancel", "cancel(\"name\")"),
    ("await", "await library.function(arguments)"),
    ("try", "try { statements } catch { statements }"),
];

pub const VIEWS: &[(&str, &str)] = &[
    ("Button", "(title, action: ) { statements }"),
    ("CheckBox", "(isOn: $state)"),
    ("Circle", "()"),
    ("ComboBox", "(titles: , binding: $state)"),
    ("Divider", "()"),
    ("Grid", "(columns: , spacing: , rowSpacing: ) { views }"),
    ("Group", " { views }"),
    ("HStack", "(spacing: , alignment: .top|.center|.bottom|.stretch) { views }"),
    ("Image", "(name)"),
    ("LazyGrid", "(columns: , minCellWidth: , cellHeight: , spacing: , rowSpacing: ) { views }"),
    ("Light", "(.ambient|.directional|.point, color: , intensity: , direction: , range: , shadow: )"),
    ("List", "(.vertical|.horizontal, spacing: , anchor: .top|.bottom) { views }"),
    ("Media", "(name)"),
    ("Mesh", "(.box|.sphere|.cylinder|.plane, size: , color: , material: )"),
    ("Model", "(name)"),
    ("Pager", "(selection: $state) { views }"),
    ("Path", "(data)"),
    ("Progress", "(value: )"),
    ("RadioButton", "(isOn: $state)"),
    ("Rect", "(data)"),
    ("Scene3D", "(camera: .perspective|.ortho|.follow) { views }"),
    (
        "ScrollView",
        "(.vertical|.horizontal, reveal: , offset: $state, anchor: .top|.bottom, wheel: \"horizontal\") { views }",
    ),
    ("SearchField", "(placeholder, text: $state)"),
    ("Segments", "(titles: , binding: $state)"),
    ("Slider", "(value: $state, minValue: , maxValue: , step: , ticks: )"),
    ("Spacer", "()"),
    ("Span", "(text)"),
    ("Spinner", "()"),
    ("Text", "(text)"),
    ("TextField", "(placeholder, text: $state)"),
    ("Toggle", "(title, isOn: $state)"),
    ("VStack", "(spacing: , alignment: .leading|.center|.trailing|.stretch) { views }"),
    ("ViewThatFits", " { views }"),
    ("Wrap", "(spacing: , rowSpacing: ) { views }"),
    (
        "ZStack",
        "(alignment: .center|.leading|.trailing|.top|.bottom|.topLeading|.topTrailing|.bottomLeading|.bottomTrailing) { views }",
    ),
];

const COLOR: &str = "(colour, opacity: , light: , dark: )";
const SIDES: &str = "(all, h: , v: , top: , bottom: , leading: , trailing: )";
const LENGTH: &str = "(length)";
const FLAG: &str = "(bool)";
const ROLES: &str = "(\"button\"|\"checkBox\"|\"radioButton\"|\"switch\"|\"heading\"|\"staticText\"|\"link\"|\"image\"|\"slider\"|\"progressIndicator\"|\"group\"|\"groupWithChildren\"|\"buttonWithChildren\"|\"tabGroup\"|\"none\")";

pub const MODIFIERS: &[(&str, &str)] = &[
    (
        "accessibility",
        "(label, role: \"button\"|\"checkBox\"|\"radioButton\"|\"switch\"|\"heading\"|\"staticText\"|\"link\"|\"image\"|\"slider\"|\"progressIndicator\"|\"group\"|\"groupWithChildren\"|\"buttonWithChildren\"|\"tabGroup\"|\"none\", value: , help: , selected: )",
    ),
    ("accessibilityAction", "(name) { statements }"),
    ("accessibilityHelp", "(text)"),
    ("accessibilityLabel", "(text)"),
    ("accessibilityRole", ROLES),
    ("accessibilitySelected", FLAG),
    ("accessibilityValue", "(value)"),
    ("alignSelf", "(.leading|.center|.trailing|.top|.bottom|.stretch)"),
    ("allow", "(\"[0-9]\")"),
    ("anchor", "(x: , y: )"),
    (
        "animation",
        "(seconds, duration: , curve: \"spring\"|\"bouncy\"|\"smooth\"|\"snappy\"|\"interactive\"|\"easeIn\"|\"easeOut\"|\"easeInOut\"|\"linear\", delay: )",
    ),
    ("aspect", "(ratio)"),
    ("backdrop", "(material: )"),
    ("background", COLOR),
    ("blocksPaging", "()"),
    ("bold", "()"),
    ("border", "(colour, width: , dash: , background: , top: , bottom: , leading: , trailing: )"),
    ("borderColor", COLOR),
    ("castShadow", FLAG),
    ("clip", "()"),
    ("color", COLOR),
    ("colorAnimation", "(seconds, duration: , curve: \"easeIn\"|\"easeOut\"|\"easeInOut\"|\"linear\", delay: )"),
    ("columns", "(count)"),
    ("contentInsets", "(top: , bottom: )"),
    ("contentMode", "(\"fit\"|\"fill\"|\"stretch\"|\"center\")"),
    ("contentTransition", "(\"push\"|\"pushUp\"|\"pushDown\"|\"fade\"|\"textMorph\")"),
    ("cornerRadius", "(radius, topLeading: , topTrailing: , bottomLeading: , bottomTrailing: , curve: , clamp: )"),
    ("cursor", "(\"arrow\"|\"pointingHand\"|\"iBeam\"|\"resizeLeftRight\"|\"resizeUpDown\")"),
    ("dash", "([on, off])"),
    ("disabled", FLAG),
    ("disabledTint", "(colour)"),
    ("elastic", FLAG),
    ("fill", COLOR),
    ("fillHeight", "()"),
    ("fillRule", "(\"evenOdd\"|\"nonZero\")"),
    ("fillWidth", "()"),
    ("focusable", FLAG),
    ("font", "(style, size: , weight: .light|.regular|.medium|.semibold|.bold|.heavy)"),
    ("fontDesign", "(.default|.rounded|.serif|.monospaced)"),
    ("fontSize", LENGTH),
    ("fontWeight", "(.light|.regular|.medium|.semibold|.bold|.heavy)"),
    ("foreground", COLOR),
    ("frame", "(width: , height: , minWidth: , maxWidth: , minHeight: , maxHeight: )"),
    ("geometry", "($state)"),
    ("gradient", "(type: \"linear\"|\"radial\"|\"conic\", colors: , angle: , stops: )"),
    ("grow", "(share)"),
    ("height", LENGTH),
    ("hidden", FLAG),
    ("hoverBorder", COLOR),
    ("hoverColor", COLOR),
    ("hoverImage", "(name)"),
    ("hoverTint", COLOR),
    ("id", "(name)"),
    ("italic", FLAG),
    ("justify", "(.start|.center|.end|.spaceBetween)"),
    ("keyframes", "(x: , y: , scale: , rotation: , opacity: , duration: , curve: , repeat: )"),
    ("limit", "(count)"),
    ("lineBreak", "(\"word\"|\"char\")"),
    ("lineCap", "(\"butt\"|\"round\"|\"square\")"),
    ("lineHeight", "(multiple, points: )"),
    ("lineJoin", "(\"miter\"|\"round\"|\"bevel\")"),
    ("lineLimit", "(count)"),
    ("loadMore", "(id: , threshold: , hasMore: , loading: , token: , enabled: )"),
    ("margin", SIDES),
    ("matchedGeometry", "(name)"),
    ("material", "(.pbr|.unlit)"),
    ("maxHeight", LENGTH),
    ("maxWidth", LENGTH),
    ("minHeight", LENGTH),
    ("minWidth", LENGTH),
    ("monospaced", "()"),
    ("move", "(velocity, wrap: )"),
    ("offTint", "(colour)"),
    ("offset", "(x: , y: )"),
    ("onChange", " { newValue }"),
    ("onDoubleTap", " { x, y }"),
    ("onDrag", " { dx, dy, ended, x, y }"),
    ("onFocus", " { focused }"),
    ("onHover", " { hovering }"),
    ("onLink", " { url }"),
    ("onLongPress", " { }"),
    ("onMagnify", " { magnification, ended, x, y, cancelled }"),
    ("onMenu", " { x, y }"),
    ("onPage", " { position, animated }"),
    ("onPress", " { pressed, x, y }"),
    ("onReveal", " { action }"),
    ("onRotate", " { degrees, ended, x, y, cancelled }"),
    ("onScroll", " { dx, dy, phase, momentum, x, y, t, precise, modifiers }"),
    ("onTap", " { x, y }"),
    ("opacity", "(0…1)"),
    ("padding", SIDES),
    ("placeholder", "(text)"),
    ("placeholderLines", "(count)"),
    ("play", "(clip)"),
    ("position", "(point)"),
    ("prefix", "(text)"),
    ("pressBorder", COLOR),
    ("pressColor", COLOR),
    ("pressImage", "(name)"),
    ("pressOpacity", "(0…1)"),
    ("pressScale", "(scale)"),
    ("pressTint", COLOR),
    ("priority", "(number)"),
    ("receiveShadow", FLAG),
    (
        "reveal",
        "(leading: , trailing: , trailingInset: , style: , surface: , surfaceRadius: , surfaceInset: , edge: , drag: ) { action }",
    ),
    ("revealsSpoilers", FLAG),
    ("rotation", "(degrees)"),
    ("rowSpacing", LENGTH),
    ("scale", "(scale, x: , y: )"),
    ("scrollIndicators", FLAG),
    ("scrollerInsets", "(top: , bottom: )"),
    ("section", FLAG),
    ("secure", FLAG),
    ("shadow", "(radius, radius: , color: , opacity: , x: , y: )"),
    ("size", "(size)"),
    ("spacing", LENGTH),
    ("spin", "(velocity)"),
    ("sticky", FLAG),
    ("strikethrough", "()"),
    ("stroke", "(amount, start: , end: )"),
    ("suffix", "(text)"),
    ("swallowsScroll", FLAG),
    ("takesFocus", FLAG),
    ("tapOnPress", FLAG),
    ("textAlign", "(.start|.leading|.center|.trailing|.end)"),
    ("tint", COLOR),
    ("tooltip", "(text)"),
    ("transform", "([a, b, c, d, x, y])"),
    ("transition", "(.fade|.pop|.slide|.slideLeading|.bounce|.grow|.springGrow|.softGrow)"),
    ("truncation", "(\"start\"|\"middle\"|\"end\")"),
    ("underline", "()"),
    ("visible", FLAG),
    ("width", LENGTH),
    ("yieldsToControls", FLAG),
    ("zIndex", "(number)"),
];

pub const FUNCTIONS: &[(&str, &str)] = &[
    ("abs", "(number)"),
    ("all", "(list, item => bool)"),
    ("any", "(list, item => bool)"),
    ("atan2", "(y, x)"),
    ("base64", "(text)"),
    ("base64Decode", "(text)"),
    ("ceil", "(number)"),
    ("chunk", "(list, size)"),
    ("clamp", "(number, min, max)"),
    ("color", "(.token, opacity: )"),
    ("compact", "(number)"),
    ("contains", "(list or text, value)"),
    ("cos", "(radians)"),
    ("count", "(list or text)"),
    ("cubicBezier", "(x1, y1, x2, y2)"),
    ("endsWith", "(text, end)"),
    ("filter", "(list, item => bool)"),
    ("filterEq", "(list, field, value)"),
    ("find", "(list, item => bool)"),
    ("findIndex", "(list, item => bool)"),
    ("first", "(list)"),
    ("fixed", "(number, digits)"),
    ("floor", "(number)"),
    ("groupBy", "(list, item => key)"),
    ("hex", "(number)"),
    ("hsl", "(hue, saturation, lightness, alpha)"),
    ("indexOf", "(list, value)"),
    ("isEmpty", "(list or text)"),
    ("join", "(list, separator)"),
    ("jsonDecode", "(text)"),
    ("jsonEncode", "(value)"),
    ("jsonParse", "(text)"),
    ("keys", "(record)"),
    ("l10n", "(key, arguments)"),
    ("l10nPlural", "(key, count)"),
    ("last", "(list)"),
    ("lower", "(text)"),
    ("map", "(list, item => value)"),
    ("max", "(a, b)"),
    ("maxBy", "(list, item => number)"),
    ("mergeRecord", "(record, record)"),
    ("min", "(a, b)"),
    ("minBy", "(list, item => number)"),
    ("padEnd", "(text, length, with)"),
    ("padStart", "(text, length, with)"),
    ("parseDouble", "(text)"),
    ("parseInt", "(text)"),
    ("plural", "(count, one, other)"),
    ("pow", "(base, exponent)"),
    ("random", "(min, max)"),
    ("range", "(from, to)"),
    ("reduce", "(list, first, (total, item) => value)"),
    ("regexExtract", "(text, pattern)"),
    ("regexFindAll", "(text, pattern)"),
    ("regexMatches", "(text, pattern)"),
    ("removeAt", "(list, index)"),
    ("replace", "(text, what, with)"),
    ("reverse", "(list)"),
    ("round", "(number)"),
    ("sha256", "(text)"),
    ("sin", "(radians)"),
    ("slice", "(list, from, to)"),
    ("sort", "(list)"),
    ("sortBy", "(list, item => key)"),
    ("split", "(text, separator)"),
    ("sqrt", "(number)"),
    ("startsWith", "(text, start)"),
    ("str", "(value)"),
    ("substring", "(text, from, to)"),
    ("sum", "(list)"),
    ("tan", "(radians)"),
    ("trim", "(text)"),
    ("unique", "(list)"),
    ("upper", "(text)"),
    ("uuid", "()"),
    ("zip", "(list, list)"),
];

pub fn find(table: &'static [(&str, &str)], name: &str) -> Option<&'static str> {
    table.iter().find(|w| w.0 == name).map(|w| w.1)
}

pub fn arguments(signature: &str) -> Vec<Argument<'_>> {
    let Some(inside) = signature.strip_prefix('(') else { return Vec::new() };
    let mut depth = 0;
    let mut quoted = false;
    let mut start = 0;
    let mut out = Vec::new();
    for (i, c) in inside.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' | '(' => depth += 1,
            ',' | ')' if depth == 0 => {
                out.push(argument(inside[start..i].trim()));
                start = i + 1;
                if c == ')' {
                    break;
                }
            }
            ']' | ')' => depth -= 1,
            _ => {}
        }
    }
    out
}

fn argument(text: &str) -> Argument<'_> {
    let label = text.split_once(':').filter(|(l, _)| l.chars().all(char::is_alphanumeric));
    let (label, values) = label.unwrap_or(("", text));
    let values = values.split('|').map(str::trim).filter(|v| v.starts_with(['.', '"'])).collect();
    Argument { label, values }
}

pub fn block_names(modifier: &str) -> Vec<&'static str> {
    let Some((_, block)) = find(MODIFIERS, modifier).and_then(|s| s.split_once('{')) else { return Vec::new() };
    if !modifier.starts_with("on") && modifier != "reveal" {
        return Vec::new();
    }
    block.trim_end_matches('}').split(',').map(str::trim).filter(|n| !n.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use loom_compiler::features::{self, Kind, Status};
    use loom_compiler::libraries::Libraries;
    use loom_compiler::{Options, compile};

    use super::*;

    fn error(page: &str) -> String {
        let libraries = Libraries::standard();
        let options = Options {
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        compile(page, &options).map(|_| String::new()).unwrap_or_else(|e| e.message)
    }

    #[test]
    fn every_view_and_function_is_known() {
        for (table, kind) in [(VIEWS, Kind::View), (FUNCTIONS, Kind::Function)] {
            let names: Vec<&str> =
                features::all(kind).iter().filter(|f| f.status <= Status::Partly).map(|f| f.name).collect();
            for (name, _) in table {
                assert!(names.contains(name), "{name} isn't in FEATURES.md");
            }
            if kind == Kind::View {
                for name in names {
                    assert!(find(table, name).is_some(), "{name} isn't in the server's table");
                }
            }
        }
        for table in [KEYWORDS, VIEWS, MODIFIERS, FUNCTIONS] {
            if table.as_ptr() != KEYWORDS.as_ptr() {
                assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
            }
        }
    }

    #[test]
    fn the_compiler_takes_every_argument() {
        let mut wrong = Vec::new();
        let mut check = |what: String, page: String| {
            let message = error(&page);
            if message.contains("unknown") || message.contains(" takes ") || message.contains("undefined") {
                wrong.push(format!("{what}: {message}"));
            }
        };
        let calls = |signature: &'static str| {
            let given = arguments(signature);
            let first = given.first().filter(|a| a.label.is_empty() && signature != "()");
            let first = first.map(|a| a.values.last().map_or("1", |v| v).to_owned() + ", ").unwrap_or_default();
            let mut calls = Vec::new();
            for a in given {
                let bound = signature.contains(&format!("{}: $", a.label));
                let plain = if bound { "$s" } else { "1" };
                let values = if a.values.is_empty() { vec![plain] } else { a.values };
                calls.extend(values.into_iter().filter(|_| signature != "()").map(|v| match a.label {
                    "" if bound || signature == "($state)" => "$s".to_owned(),
                    "" => v.to_owned(),
                    "light" | "dark" => format!("{}: {v}", a.label),
                    label => format!("{first}{label}: {v}"),
                }));
            }
            if calls.is_empty() { vec![String::new()] } else { calls }
        };
        for (name, signature) in VIEWS {
            for call in calls(signature) {
                let view = format!("{name}({call})");
                let inside = matches!(*name, "Mesh" | "Light" | "Model");
                let page = match *name {
                    "Span" => format!("Text {{ {view} }}"),
                    _ if inside => format!("Scene3D {{ {view} }}"),
                    _ => format!("state s = 0\n{view}"),
                };
                check(view, page);
            }
        }
        for (name, signature) in MODIFIERS {
            let solid = matches!(
                *name,
                "move" | "spin" | "play" | "material" | "size" | "visible" | "castShadow" | "receiveShadow"
            );
            for call in calls(signature) {
                let used = format!(".{name}({call})");
                let page = if solid {
                    format!("Scene3D {{ Mesh(.box){used} }}")
                } else {
                    format!("state s = 0\nText(\"a\"){used}")
                };
                if !signature.contains('{') {
                    check(used, page);
                }
            }
            if signature.contains('{') {
                let uses = block_names(name).iter().map(|n| format!("s = {n}\n")).collect::<String>();
                check(format!(".{name} {{ }}"), format!("state s = 0\nText(\"a\").{name} {{\n{uses}}}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_signature_is_read() {
        let arguments = arguments("(style, size: , weight: .light|.bold, wheel: \"a, b\"|\"c\")");
        let read: Vec<(&str, Vec<&str>)> = arguments.into_iter().map(|a| (a.label, a.values)).collect();
        assert_eq!(
            read,
            [("", vec![]), ("size", vec![]), ("weight", vec![".light", ".bold"]), ("wheel", vec!["\"a, b\"", "\"c\""])]
        );
        assert_eq!(block_names("onPress"), ["pressed", "x", "y"]);
    }
}
