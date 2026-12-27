use std::collections::{BTreeMap, BTreeSet};

use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{AppName, Declaration, Expr, ExprKind, Extern, ExternItem};
use loom_compiler::next::table::{self, ShapeKind};
use loom_page::ColorRef;

use super::Writer;
use super::make::{self, made};
use super::types::capital;
use crate::report::Level;

const CASES: &[(&str, &str, &str)] = &[
    ("FontWeight", "normal", "regular"),
    ("FontDesign", "default", "standard"),
    ("FontDesign", "monospace", "monospaced"),
    ("FontDesign", "mono", "monospaced"),
    ("HorizontalAlignment", "left", "leading"),
    ("HorizontalAlignment", "start", "leading"),
    ("HorizontalAlignment", "right", "trailing"),
    ("HorizontalAlignment", "end", "trailing"),
    ("HorizontalAlignment", "fill", "stretch"),
    ("HorizontalAlignment", "middle", "center"),
    ("HorizontalAlignment", "topLeading", "leading"),
    ("HorizontalAlignment", "topTrailing", "trailing"),
    ("HorizontalAlignment", "bottomLeading", "leading"),
    ("HorizontalAlignment", "bottomTrailing", "trailing"),
    ("HorizontalAlignment", "top", "center"),
    ("HorizontalAlignment", "bottom", "center"),
    ("HorizontalAlignment", "firstBaseline", "center"),
    ("HorizontalAlignment", "lastBaseline", "center"),
    ("HorizontalAlignment", "baseline", "center"),
    ("VerticalAlignment", "baseline", "firstBaseline"),
    ("VerticalAlignment", "fill", "stretch"),
    ("VerticalAlignment", "middle", "center"),
    ("VerticalAlignment", "leading", "center"),
    ("VerticalAlignment", "trailing", "center"),
    ("VerticalAlignment", "left", "center"),
    ("VerticalAlignment", "right", "center"),
    ("VerticalAlignment", "start", "top"),
    ("VerticalAlignment", "end", "bottom"),
    ("VerticalAlignment", "topLeading", "top"),
    ("VerticalAlignment", "topTrailing", "top"),
    ("VerticalAlignment", "bottomLeading", "bottom"),
    ("VerticalAlignment", "bottomTrailing", "bottom"),
    ("Alignment", "left", "leading"),
    ("Alignment", "right", "trailing"),
    ("Alignment", "middle", "center"),
    ("Alignment", "topLeft", "topLeading"),
    ("Alignment", "topRight", "topTrailing"),
    ("Alignment", "bottomLeft", "bottomLeading"),
    ("Alignment", "bottomRight", "bottomTrailing"),
    ("Justify", "top", "start"),
    ("Justify", "leading", "start"),
    ("Justify", "bottom", "end"),
    ("Justify", "trailing", "end"),
    ("Truncation", "head", "start"),
    ("Truncation", "tail", "end"),
    ("TextAlign", "left", "leading"),
    ("TextAlign", "start", "leading"),
    ("TextAlign", "right", "trailing"),
    ("TextAlign", "end", "trailing"),
    ("Fit", "fit", "contain"),
    ("Fit", "aspectFit", "contain"),
    ("Fit", "fill", "cover"),
    ("Fit", "aspectFill", "cover"),
    ("Fit", "resize", "stretch"),
    ("LineCap", "butt", "flat"),
    ("BorderBackground", "outer", "full"),
    ("Cursor", "pointingHand", "hand"),
    ("Cursor", "pointer", "hand"),
    ("Cursor", "iBeam", "text"),
    ("Cursor", "resizeLeftRight", "resizeH"),
    ("Cursor", "resizeLeft", "resizeH"),
    ("Cursor", "resizeRight", "resizeH"),
    ("Cursor", "resizeUpDown", "resizeV"),
    ("Cursor", "resizeUp", "resizeV"),
    ("Cursor", "resizeDown", "resizeV"),
    ("Cursor", "default", "arrow"),
    ("Cursor", "", "arrow"),
    ("Role", "buttonWithChildren", "button"),
    ("Role", "checkbox", "checkBox"),
    ("Role", "radio", "radioButton"),
    ("Role", "staticText", "text"),
    ("Role", "staticTextValue", "text"),
    ("Role", "popUpButton", "comboBox"),
    ("Role", "levelIndicator", "progress"),
    ("Role", "progressIndicator", "progress"),
    ("Role", "groupWithChildren", "group"),
    ("Role", "tabGroup", "tabs"),
    ("Direction", "ltr", "leftToRight"),
    ("Direction", "rtl", "rightToLeft"),
];

const IGNORED: &[(&str, &str, &str)] = &[
    ("TextAlign", "right", "leading"),
    ("VerticalAlignment", "start", "center"),
    ("VerticalAlignment", "end", "center"),
    ("Fit", "cover", "contain"),
    ("FontDesign", "monospace", "standard"),
];

#[derive(Default)]
pub struct Externs {
    names: BTreeMap<AppName, BTreeSet<String>>,
}

impl Externs {
    pub fn add(&mut self, kind: AppName, name: &str) {
        self.names.entry(kind).or_default().insert(name.into());
    }

    pub fn without(&self, other: &Externs) -> Externs {
        let left = self.names.iter().map(|(kind, names)| {
            let known = other.names.get(kind);
            (*kind, names.iter().filter(|name| known.is_none_or(|all| !all.contains(*name))).cloned().collect())
        });
        Externs { names: left.filter(|(_, names): &(_, BTreeSet<String>)| !names.is_empty()).collect() }
    }

    pub fn take(&mut self, other: &Externs) {
        for (kind, names) in &other.names {
            self.names.entry(*kind).or_default().extend(names.iter().cloned());
        }
    }

    pub fn read(declarations: &[Declaration]) -> Externs {
        let mut all = Externs::default();
        for declaration in declarations {
            let Declaration::Extern(Extern::Item(ExternItem::Names { kind, names, .. })) = declaration else {
                continue;
            };
            for name in names {
                all.add(*kind, &name.text);
            }
        }
        all
    }

    pub fn declarations(&self) -> Vec<Declaration> {
        let item = |(kind, names): (&AppName, &BTreeSet<String>)| {
            let names = names.iter().map(|name| make::name(name)).collect();
            Declaration::Extern(Extern::Item(ExternItem::Names { kind: *kind, names, place: Place::default() }))
        };
        self.names.iter().map(item).collect()
    }
}

pub fn joined_name(text: &str) -> String {
    let name = capital(text);
    let mut letters = name.chars();
    let first = letters.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
    let name = first + letters.as_str();
    if is_name(&name) { name } else { format!("{name}Sent") }
}

pub fn is_name(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && letters.all(|c| c.is_alphanumeric() || c == '_')
        && !WORDS.contains(&text)
}

const WORDS: &[&str] = &[
    "true", "false", "nil", "if", "else", "for", "in", "switch", "case", "let", "var", "return", "await", "try",
    "catch", "emit", "func",
];

#[derive(Clone)]
pub enum Holder<'a> {
    Stack(&'a str, Option<Expr>),
    Unknown,
    Other,
}

const CORNERS: [&str; 4] = ["topLeading", "topTrailing", "bottomLeading", "bottomTrailing"];
const MIDDLE: [&str; 2] = ["center", "middle"];

impl Writer<'_> {
    pub fn chosen(&mut self, kind: &str, text: &str, place: Place) -> Expr {
        if kind == "alignSelf" {
            if matches!(text, "firstBaseline" | "lastBaseline" | "baseline") {
                let what = format!(".{text} left it in the middle: write a side if you meant one");
                self.look(place, "a side that did nothing", &what);
                return make::dot("center");
            }
            let corner = CORNERS.into_iter().find(|corner| *corner == text);
            match (&self.holder, corner) {
                (Holder::Stack(stack, _), _) if *stack != "ZStack" => {
                    let (kind, article, sides) = match *stack {
                        "VStack" => ("HorizontalAlignment", "a", ".leading or .trailing"),
                        "HStack" => ("VerticalAlignment", "an", ".top or .bottom"),
                        _ => ("VerticalAlignment", "a", ".top or .bottom"),
                    };
                    let is_ignored = IGNORED.iter().any(|(of, word, _)| *of == kind && *word == text);
                    if case(kind, text) == Some("center") && !MIDDLE.contains(&text) && !is_ignored {
                        let what = format!(
                            ".{text} left it in the middle of {article} {stack}: write {sides} if you meant that"
                        );
                        self.look(place, "a side that did nothing", &what);
                    }
                    return self.chosen(kind, text, place);
                }
                (Holder::Other, Some(_)) => {
                    let what = "alignSelf takes a corner only in a ZStack: write .top or .bottom in an HStack, \
                                .leading or .trailing in a VStack";
                    self.ask(place, "a corner for one child", what);
                }
                (_, Some(corner)) => return make::dot(corner),
                (_, None) => {}
            }
            let known = |kind| case(kind, text);
            let is_upright = matches!(text, "top" | "bottom");
            let found = if is_upright { known("VerticalAlignment") } else { known("HorizontalAlignment") };
            return match found.or_else(|| known("VerticalAlignment")) {
                Some(case) => make::dot(case),
                None => self.unknown_case("alignment", text, place),
            };
        }
        if let Some((.., drew)) = IGNORED.iter().find(|(of, word, _)| *of == kind && *word == text) {
            let meant = case(kind, text).unwrap_or(drew);
            let what =
                format!("the old language doesn't know .{text} here and drew .{drew}: write .{meant} if you meant it");
            self.look(place, "a word that did nothing", &what);
            return make::dot(drew);
        }
        match case(kind, text) {
            Some(case) => make::dot(case),
            None => self.unknown_case(kind, text, place),
        }
    }

    fn unknown_case(&mut self, kind: &str, text: &str, place: Place) -> Expr {
        self.ask(place, "a word that the new language doesn't have", &format!("{kind} has no \"{text}\""));
        if is_name(text) { make::dot(text) } else { make::text(text) }
    }

    pub fn image(&mut self, text: &str) -> Expr {
        self.app_name(AppName::Image, text)
    }

    pub fn font(&mut self, text: &str) -> Expr {
        self.app_name(AppName::Font, text)
    }

    fn app_name(&mut self, kind: AppName, text: &str) -> Expr {
        if !is_name(text) {
            return make::text(text);
        }
        self.externs.add(kind, text);
        make::dot(text)
    }

    pub fn color_text(&mut self, text: &str, place: Place) -> Expr {
        if matches!(text, "" | "clear" | "none") {
            return make::dot("clear");
        }
        match ColorRef::parse(text) {
            Some(color) => self.color(&color, place),
            None => {
                self.ask(place, "a color that can't be read", &format!("\"{text}\" is no color: it drew nothing"));
                make::dot("clear")
            }
        }
    }

    fn color(&mut self, color: &ColorRef, place: Place) -> Expr {
        match color {
            ColorRef::Token(name) if matches!(name.as_str(), "clear" | "none") => make::dot("clear"),
            ColorRef::Token(name) if is_name(name) => {
                if !matches!(name.as_str(), "white" | "black") {
                    self.externs.add(AppName::Color, name);
                }
                make::dot(name)
            }
            ColorRef::Token(name) if name.ends_with(".darker") || name.ends_with(".lighter") => {
                let (base, way) = name.rsplit_once('.').unwrap_or((name, ""));
                let share = if way == "darker" { "85%" } else { "115%" };
                let to = if way == "darker" { "black" } else { "white" };
                let what = format!(
                    "\"{name}\" was .{base} at {share} of its brightness: write mix(.{base}, .{to}, 0.15), or have the \
                     app give the color"
                );
                self.ask(place, "a color made from a text", &what);
                make::text(name)
            }
            ColorRef::Token(name) => {
                self.ask(
                    place,
                    "a color name that can't be written",
                    &format!("\"{name}\" can't be a name: rename it"),
                );
                make::text(name)
            }
            ColorRef::Rgba(value) => made(ExprKind::Color(*value)),
            ColorRef::Themed(light, dark) => {
                let (light, dark) = (self.color(light, place), self.color(dark, place));
                make::call(make::named("color"), vec![make::labelled("light", light), make::labelled("dark", dark)])
            }
            ColorRef::Alpha(base, opacity) => {
                let base = self.color(base, place);
                make::method(base, "opacity", vec![make::number(*opacity)])
            }
        }
    }

    pub fn is_shown_once(&mut self, place: Place, reason: &'static str, what: &str) {
        self.tell(place, Level::Info, reason, what);
    }
}

fn case(kind: &str, text: &str) -> Option<&'static str> {
    let written = CASES.iter().find(|(of, old, _)| *of == kind && *old == text).map(|(_, _, new)| *new);
    written.or_else(|| {
        let ShapeKind::Choice(cases) = &table::shape(kind)?.kind else { return None };
        cases.iter().find(|case| case.name == text).map(|case| case.name)
    })
}
