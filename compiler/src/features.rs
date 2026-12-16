//! The names and statuses in `docs/FEATURES.md`, read while the crate builds.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Supported,
    Stage2,
    Later,
    LeftOut,
}

#[derive(Debug)]
pub struct Feature {
    pub name: &'static str,
    pub status: Status,
    pub notes: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Language,
    View,
    Modifier,
    Function,
}

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn search(table: &'static [Feature], name: &str) -> Option<&'static Feature> {
    table.binary_search_by(|f| f.name.cmp(name)).ok().map(|i| &table[i])
}

pub fn all(kind: Kind) -> &'static [Feature] {
    match kind {
        Kind::Language => LANGUAGE,
        Kind::View => VIEWS,
        Kind::Modifier => MODIFIERS,
        Kind::Function => FUNCTIONS,
    }
}

pub fn find(kind: Kind, name: &str) -> Option<&'static Feature> {
    search(all(kind), name)
}

pub fn library(library: &str, function: &str) -> Option<&'static Feature> {
    search(LIBRARIES, &format!("{library}.{function}")).or_else(|| search(LIBRARIES, &format!("{library}.*")))
}

pub fn is_library(name: &str) -> bool {
    LIBRARIES.iter().any(|f| f.name.split_once('.').is_some_and(|(library, _)| library == name))
}

/// Why a page that uses `feature` doesn't compile when the engine accepts up to `accepted`, or `None` when it does.
pub fn refusal(feature: &Feature, accepted: Status) -> Option<String> {
    let name = feature.name.trim_end_matches(".*");
    let notes = if feature.notes.is_empty() { String::new() } else { format!(": {}", feature.notes) };
    if feature.status <= accepted {
        return None;
    }
    match feature.status {
        Status::Supported => None,
        Status::Stage2 => Some(format!("`{name}` comes in stage 2 and isn't supported yet")),
        Status::Later => Some(format!("`{name}` is planned for later and isn't supported yet")),
        Status::LeftOut => Some(format!("`{name}` is left out of this engine{notes}")),
    }
}

#[cfg(test)]
mod tests {
    use loom_page::{Builtin, EachOp};

    use super::*;

    #[test]
    fn tables_are_sorted_and_filled() {
        for table in [LANGUAGE, VIEWS, MODIFIERS, FUNCTIONS, LIBRARIES] {
            assert!(table.len() > 3);
            assert!(table.windows(2).all(|w| w[0].name < w[1].name));
        }
    }

    #[test]
    fn every_built_in_is_listed() {
        let aliases = ["len", "string", "tr", "sorted", "reversed", "where", "length", "colour", "hsla", "substr"];
        let names = Builtin::ALL.iter().map(|b| b.name()).filter(|n| !n.starts_with('#')).chain(aliases);
        let missing: Vec<&str> = names.filter(|n| find(Kind::Function, n).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        let each = ["map", "filter", "sum", "sortBy", "any", "all", "count", "find", "first", "findIndex"];
        let each = each.into_iter().chain(["minBy", "maxBy", "reduce", "groupBy", "len"]);
        assert!(each.clone().all(|n| EachOp::named(n).is_some() && find(Kind::Function, n).is_some()));
    }

    #[test]
    fn statuses_and_messages() {
        let metal = find(Kind::View, "MetalView").unwrap();
        assert_eq!(metal.status, Status::LeftOut);
        assert_eq!(
            refusal(metal, Status::Later).unwrap(),
            "`MetalView` is left out of this engine: Metal. Drawing that the engine can't describe is a `Media`."
        );
        let svg = find(Kind::View, "Svg").unwrap();
        assert_eq!(refusal(svg, Status::Later), None);
        assert_eq!(refusal(svg, Status::Stage2).unwrap(), "`Svg` is planned for later and isn't supported yet");
        assert_eq!(find(Kind::Modifier, "position").unwrap().status, Status::Stage2);
        assert_eq!(find(Kind::Language, "slot").unwrap().status, Status::Stage2);
        assert_eq!(find(Kind::Language, "shader").unwrap().status, Status::LeftOut);
        assert_eq!(find(Kind::Language, "user").unwrap().status, Status::LeftOut);
        assert!(find(Kind::Language, "app").is_none());
        assert_eq!(library("g3d", "pick").unwrap().status, Status::Later);
        assert_eq!(library("g3d", "raycast").unwrap().status, Status::LeftOut);
        assert_eq!(
            refusal(library("p2d", "jump").unwrap(), Status::Later).unwrap(),
            "`p2d` is left out of this engine: Physics."
        );
        assert_eq!(library("ui", "menu").map(|f| f.name), None);
        assert_eq!(library("ui", "pass").unwrap().status, Status::Stage2);
        assert!(is_library("time") && is_library("ui") && !is_library("app"));
    }
}
