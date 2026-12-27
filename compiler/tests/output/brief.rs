use loom_page::drawing::{
    Align, Border, Content, Control, ControlKind, Field, Gradient, IS_DISABLED, IS_FOCUSED, IS_HOVERED, IS_LANDING,
    IS_PRESSED, IS_REVEALED, IS_RIGHT_TO_LEFT, Kind, LineEnd, LineJoin, Look, PathLook, RUN_LINK, RUN_SPOILER,
    RUN_STARTS_LINK, RUN_STRIKETHROUGH, RUN_UNDERLINE, Run, SCROLL_ACROSS, SCROLL_BOUNCES_END, SCROLL_BOUNCES_START,
    SCROLL_HIDES_BAR, SCROLL_PAGES, Scroll, Shadow, Style, Swipe, SwipeAction, TAKES_FOCUS, Text, Truncation,
};
use loom_page::look::{EVEN_DIGITS, EdgeGradient, Font, ITALIC, MONOSPACED, Wording};

use crate::shown::Shown;

const NO_COLOR: u32 = 0;
const DIGITS_THAT_EACH_SYSTEM_GIVES: usize = 12;

macro_rules! unlike {
    ($out:ident, $kind:ident, $given:expr, $plain:expr, {$($value:ident)*} {$($color:ident)*} {$($rest:ident)*}) => {
        let $kind { $($value,)* $($color,)* $($rest,)* } = $given;
        let plain: &$kind = $plain;
        $(if *$value != plain.$value {
            $out.push(format!("{} {:?}", stringify!($value).replace('_', " "), $value));
        })*
        $(if *$color != plain.$color {
            $out.push(format!("{} {}", stringify!($color).replace('_', " "), color_of(*$color)));
        })*
    };
}

fn color_of(color: u32) -> String {
    format!("#{color:08x}")
}

fn flags_of(flags: u32, names: &[(u32, &str)]) -> Vec<String> {
    let known = names.iter().fold(0, |known, (flag, _)| known | flag);
    let mut all: Vec<String> =
        names.iter().filter(|(flag, _)| flags & flag != 0).map(|(_, name)| (*name).to_owned()).collect();
    if flags & !known != 0 {
        all.push(format!("flags {}", flags & !known));
    }
    all
}

fn stops_of(stops: &[(f64, u32)]) -> String {
    stops.iter().map(|(at, color)| format!("{} at {at}", color_of(*color))).collect::<Vec<_>>().join(" to ")
}

fn font_of(font: &Font) -> Vec<String> {
    let mut out = Vec::new();
    unlike!(out, Font, font, &Font::body(), {family size weight} {} {flags});
    out.extend(flags_of(*flags, &[(ITALIC, "italic"), (MONOSPACED, "monospaced"), (EVEN_DIGITS, "even digits")]));
    out
}

fn border_of(border: &Border) -> String {
    let plain = Border {
        color: NO_COLOR,
        widths: [0.0; 4],
        dash: 0.0,
        gap: 0.0,
        dash_start: 0.0,
        background_inside: false,
        gradient: None,
        at_once: false,
    };
    let mut out = Vec::new();
    unlike!(out, Border, border, &plain, {widths dash gap dash_start background_inside at_once} {color} {gradient});
    if let Some(gradient) = gradient {
        let EdgeGradient { from, length, share, stops } = &**gradient;
        out.push(format!("gradient from {from:?} length {length} share {share} {}", stops_of(stops)));
    }
    out.join(" ")
}

fn style_of(style: &Style) -> Vec<String> {
    let mut out = Vec::new();
    unlike!(
        out,
        Style,
        style,
        &Style::default(),
        {
            opacity fade anchor offset shift scale grow tilt rotation perspective matrix at_once material corners round
            smooth_corners clips hides_back mirrored blur
        }
        {background}
        {gradient border shadow}
    );
    if let Some(gradient) = gradient {
        let Gradient { kind, start, end, stops } = &**gradient;
        out.push(format!("{kind:?} gradient from {start:?} to {end:?} {}", stops_of(stops)));
    }
    if let Some(border) = border {
        out.push(format!("border {}", border_of(border)));
    }
    if let Some(shadow) = shadow {
        let Shadow { color, opacity, radius, x, y } = &**shadow;
        out.push(format!("shadow {} opacity {opacity} radius {radius} x {x} y {y}", color_of(*color)));
    }
    out
}

fn run_of(run: &Run) -> String {
    let plain = Run {
        text: "".into(),
        image: "".into(),
        image_size: (0.0, 0.0),
        font: Font::body(),
        color: NO_COLOR,
        flags: 0,
        link: "".into(),
    };
    let mut out = Vec::new();
    unlike!(out, Run, run, &plain, {image image_size link} {color} {text font flags});
    out.insert(0, format!("{text:?}"));
    out.extend(font_of(font));
    out.extend(flags_of(
        *flags,
        &[
            (RUN_UNDERLINE, "underline"),
            (RUN_STRIKETHROUGH, "strikethrough"),
            (RUN_LINK, "in a link"),
            (RUN_STARTS_LINK, "starts a link"),
            (RUN_SPOILER, "spoiler"),
        ],
    ));
    out.join(" ")
}

fn text_of(text: &Text) -> Vec<String> {
    let plain = Text {
        layout: 0,
        runs: Vec::new(),
        align: Align::Start,
        truncation: Truncation::End,
        max_lines: 0,
        line_height: 0.0,
        right_to_left: false,
        wording: Wording::default(),
    };
    let mut out = Vec::new();
    unlike!(out, Text, text, &plain, {align truncation max_lines line_height right_to_left wording} {} {layout runs});
    let _ = layout;
    out.insert(0, runs.iter().map(run_of).collect::<Vec<_>>().join(" + "));
    out
}

fn path_of(path: &PathLook) -> Vec<String> {
    let plain = PathLook {
        shape: Default::default(),
        even_odd: false,
        fill: NO_COLOR,
        line: NO_COLOR,
        line_width: 0.0,
        line_end: LineEnd::Flat,
        line_join: LineJoin::Sharp,
        line_from: 0.0,
        line_to: 1.0,
        dash: 0.0,
        gap: 0.0,
        dash_start: 0.0,
    };
    let mut out = Vec::new();
    unlike!(
        out,
        PathLook,
        path,
        &plain,
        {even_odd line_width line_end line_join line_from line_to dash gap dash_start}
        {fill line}
        {shape}
    );
    out.insert(0, format!("steps {:?} points {:?}", shape.steps, shape.points));
    out
}

fn control_of(control: &Control) -> Vec<String> {
    let plain = Control {
        kind: ControlKind::Switch,
        look: "".into(),
        value: 0.0,
        mixed: false,
        min: 0.0,
        max: 1.0,
        step: 0.0,
        ticks: 0.0,
        titles: Vec::new(),
        tint: NO_COLOR,
        wording: Wording::default(),
    };
    let mut out = Vec::new();
    unlike!(out, Control, control, &plain, {look value mixed min max step ticks titles wording} {tint} {kind});
    out.insert(0, format!("{kind:?}"));
    out
}

fn field_of(field: &Field) -> Vec<String> {
    let plain = Field {
        text: "".into(),
        placeholder: "".into(),
        searches: false,
        font: Font::body(),
        color: NO_COLOR,
        max_lines: 0,
        max_length: 0,
        secret: false,
        wording: Wording::default(),
    };
    let mut out = Vec::new();
    unlike!(out, Field, field, &plain, {placeholder searches max_lines max_length secret wording} {color} {text font});
    out.insert(0, format!("{text:?}"));
    out.extend(font_of(font));
    out
}

fn scroll_of(scroll: &Scroll) -> Vec<String> {
    let mut out = Vec::new();
    unlike!(out, Scroll, scroll, &Scroll { flags: 0, bar: (0.0, 0.0), look: "".into() }, {bar look} {} {flags});
    out.extend(flags_of(
        *flags,
        &[
            (SCROLL_ACROSS, "across"),
            (SCROLL_HIDES_BAR, "hides its bar"),
            (SCROLL_BOUNCES_START, "bounces at the start"),
            (SCROLL_BOUNCES_END, "bounces at the end"),
            (SCROLL_PAGES, "by pages"),
        ],
    ));
    out
}

fn content_of(content: &Content) -> Vec<String> {
    match content {
        Content::None => vec!["no content".into()],
        Content::Text(text) => text_of(text),
        Content::Image { name, fit, tint } => vec![format!("{name:?} {fit:?} tint {}", color_of(*tint))],
        Content::Path(path) => path_of(path),
        Content::Control(control) => control_of(control),
        Content::Field(field) => field_of(field),
        Content::Content { name, tint, wording } => {
            assert_eq!(*wording, Wording::default());
            vec![format!("{name:?} tint {}", color_of(*tint))]
        }
        Content::Scroll(scroll) => scroll_of(scroll),
    }
}

fn swiped(action: &SwipeAction) -> String {
    let plain = SwipeAction {
        id: "".into(),
        title: "".into(),
        icon: "".into(),
        color: NO_COLOR,
        icon_color: NO_COLOR,
        text_color: NO_COLOR,
        destructive: false,
        fill: false,
    };
    let mut out = Vec::new();
    unlike!(out, SwipeAction, action, &plain, {id title icon destructive fill} {color icon_color text_color} {});
    out.join(" ")
}

fn swipe_of(swipe: &Swipe) -> Vec<String> {
    let plain = Swipe {
        leading: Vec::new(),
        trailing: Vec::new(),
        edge: 0.0,
        trailing_inset: 0.0,
        pills: false,
        surface: NO_COLOR,
        surface_radius: 0.0,
        surface_inset: 0.0,
    };
    let mut out = Vec::new();
    unlike!(
        out,
        Swipe,
        swipe,
        &plain,
        {edge trailing_inset pills surface_radius surface_inset}
        {surface}
        {leading trailing}
    );
    out.extend(leading.iter().map(|action| format!("swiped forward {}", swiped(action))));
    out.extend(trailing.iter().map(|action| format!("swiped back {}", swiped(action))));
    out
}

fn look_of(look: &Look) -> String {
    let Look { kind, flags, name, style, content, swipe, app } = look;
    let mut out = match (kind, content) {
        (Kind::Group, Content::None) => Vec::new(),
        _ => content_of(content),
    };
    out.extend(flags_of(
        *flags,
        &[
            (IS_DISABLED, "disabled"),
            (IS_HOVERED, "hovered"),
            (IS_PRESSED, "pressed"),
            (IS_FOCUSED, "focused"),
            (TAKES_FOCUS, "takes focus"),
            (IS_REVEALED, "revealed"),
            (IS_RIGHT_TO_LEFT, "right to left"),
            (IS_LANDING, "landing"),
        ],
    ));
    if !name.is_empty() {
        out.push(format!("name {name:?}"));
    }
    if let Some(style) = style {
        let unlike = style_of(style);
        out.extend(if unlike.is_empty() { vec!["a style like none".into()] } else { unlike });
    }
    if let Some(swipe) = swipe {
        out.push("swipe".into());
        out.extend(swipe_of(swipe));
    }
    if let Some(app) = app {
        out.push(format!("app {app:?}"));
    }
    if out.is_empty() { format!("{kind:?}") } else { format!("{kind:?}: {}", out.join(", ")) }
}

fn with_digits_that_each_system_gives(told: &str) -> String {
    let mut out = String::new();
    let mut rest = told;
    while let Some(at) = rest.find('.') {
        let (before, after) = rest.split_at(at + 1);
        let digits = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
        let whole = before[..at].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |last| last + 1);
        rest = &after[digits..];
        if digits <= DIGITS_THAT_EACH_SYSTEM_GIVES || whole == at {
            out += before;
            out += &after[..digits];
            continue;
        }
        let number: f64 = format!("{}{}", &before[whole..], &after[..digits]).parse().unwrap();
        let rounded = format!("{number:.DIGITS_THAT_EACH_SYSTEM_GIVES$}");
        out += &before[..whole];
        out += rounded.trim_end_matches('0').trim_end_matches('.');
    }
    out + rest
}

pub fn brief(page: &Shown) -> String {
    let drawing = page.view.drawing().unwrap();
    let layout = page.view.layout().unwrap();
    let mut around: Vec<u32> = Vec::new();
    let mut out = String::new();
    for (position, entry) in drawing.entries().iter().enumerate() {
        let depth = around.iter().rposition(|&open| open == entry.parent).map_or(0, |parent| parent + 1);
        assert!(depth > 0 || entry.parent == u32::MAX, "an entry comes before the one around it");
        around.truncate(depth);
        around.push(position as u32);
        let frame = layout.frame(entry.item);
        let place = format!("{} {}, {} x {}", frame.x, frame.y, frame.width, frame.height);
        out.push_str(&format!("{}{place} {}\n", "  ".repeat(depth), look_of(drawing.look(entry))));
    }
    with_digits_that_each_system_gives(&out)
}
