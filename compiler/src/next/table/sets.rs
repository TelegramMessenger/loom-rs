use super::{Default, Holds, modifier};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Property<'a> {
    pub of: &'a str,
    pub part: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set<'a> {
    pub property: Property<'a>,
    pub by: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeats {
    Never,
    Always,
    With(&'static str),
}

type Parts = &'static [&'static str];

const SIDES: Parts = &["top", "bottom", "leading", "trailing"];
const CORNERS: Parts = &["topLeading", "topTrailing", "bottomLeading", "bottomTrailing"];

const SEVERAL: &[(&str, &str, &str, Parts)] = &[
    ("fillWidth", "", "frame", &["width"]),
    ("fillHeight", "", "frame", &["height"]),
    ("bold", "", "font", &["weight"]),
    ("italic", "", "font", &["italic"]),
    ("font", "name", "font", &["name"]),
    ("font", "size", "font", &["size"]),
    ("padding", "all", "padding", SIDES),
    ("padding", "h", "padding", &["leading", "trailing"]),
    ("padding", "v", "padding", &["top", "bottom"]),
    ("margin", "all", "margin", SIDES),
    ("margin", "h", "margin", &["leading", "trailing"]),
    ("margin", "v", "margin", &["top", "bottom"]),
    ("border", "width", "border", SIDES),
    ("scale", "s", "scale", &["x", "y"]),
    ("cornerRadius", "all", "cornerRadius", CORNERS),
    ("cornerRadius", "top", "cornerRadius", &["topLeading", "topTrailing"]),
    ("cornerRadius", "bottom", "cornerRadius", &["bottomLeading", "bottomTrailing"]),
];

const WHOLE: [&str; 6] = ["animation", "clip", "keyframes", "matchedGeometry", "reveal", "transition"];

const REPEATED: [(&str, Repeats); 3] =
    [("animation", Repeats::With("for")), ("onLoadMore", Repeats::With("end")), ("onKey", Repeats::Always)];

pub fn repeats(name: &str) -> Repeats {
    REPEATED.iter().find(|(repeated, _)| *repeated == name).map_or(Repeats::Never, |(_, how)| *how)
}

pub fn sets<'a>(name: &'a str, written: &[&'a str]) -> Vec<Set<'a>> {
    if is_whole(name) {
        return vec![Set { property: Property { of: name, part: "" }, by: None }];
    }
    let mut all: Vec<(Set, usize)> = Vec::new();
    let mut add = |argument: &'a str, by: Option<usize>| {
        let (of, parts) = parts(name, argument);
        let precision = parts.len();
        for part in parts {
            let property = Property { of, part };
            let set = (Set { property, by }, precision);
            match all.iter_mut().find(|(known, _)| known.property == property) {
                Some(known) if precision < known.1 => *known = set,
                Some(_) => {}
                None => all.push(set),
            }
        }
    };
    written.iter().enumerate().for_each(|(i, argument)| add(argument, Some(i)));
    if written.is_empty() {
        add(assumed(name).unwrap_or_default(), None);
    }
    all.into_iter().map(|(set, _)| set).collect()
}

fn is_whole(name: &str) -> bool {
    let has_actions = |name| modifier(name).and_then(|entry| entry.block()).is_some_and(|b| b.holds == Holds::Actions);
    WHOLE.contains(&name) || has_actions(name)
}

fn assumed(name: &str) -> Option<&'static str> {
    let first = modifier(name)?.forms.first()?.arguments.first()?;
    (!first.labelled && matches!(first.default, Default::Value(_))).then_some(first.name)
}

fn parts<'a>(name: &'a str, argument: &'a str) -> (&'a str, Vec<&'a str>) {
    if let Some((_, _, of, parts)) = SEVERAL.iter().find(|(of, by, ..)| *of == name && *by == argument) {
        return (of, parts.to_vec());
    }
    let mut forms = modifier(name).into_iter().flat_map(|entry| entry.forms);
    let is_named = forms.all(|form| form.argument(argument).is_none_or(|argument| argument.labelled));
    (name, vec![if is_named { argument } else { "" }])
}
