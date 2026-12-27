use loom_compiler::next::{CONVERTED, Options, compile};
use loom_page::{Document, PropKey, PropValue, Value, file};

use crate::brief::brief;
use crate::kept::{Kept, none_of};
use crate::shown::Shown;
use crate::told::told;

const NAMES: &str = "
extern color accent, accentText, text, secondary, warning, outline, card, cardHover, separator
extern image cat, dog
extern material glass
extern font heading
extern action save(value: number)
extern action say(text: string)
extern async func pick() -> int
extern source rows() -> [int]
";

pub const STATES: &str = "
    state on = false
    state words = \"Cats\"
    state n = 1
    state part = 0.25
    state all = [3, 5, 8]
";

fn compiled(source: &str) -> Result<Document, String> {
    match compile(source, &Options { component: Some("Main"), ..Options::default() }) {
        Ok(compiled) => Ok(loaded(compiled.document)),
        Err(error) => Err(format!("{}:{} {}", error.line, error.column, error.message)),
    }
}

fn loaded(document: Document) -> Document {
    let read = file::read(&file::write(&document)).unwrap_or_else(|error| panic!("{error:?}\n{}", told(&document)));
    assert_eq!(told(&read), told(&document));
    read
}

pub fn document(source: &str) -> Document {
    let source = format!("{CONVERTED}\n{NAMES}{source}");
    compiled(&source).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

pub fn whole(source: &str) -> Shown {
    Shown::open(document(source), &[])
}

pub fn try_document(source: &str) -> Result<Document, String> {
    compiled(&format!("{CONVERTED}\n{NAMES}{source}"))
}

fn try_page(body: &str) -> Result<Document, String> {
    compiled(&format!("{CONVERTED}\n{NAMES}component Main {{{STATES}{body}\n}}\n"))
}

pub fn page(body: &str) -> Document {
    try_page(body).unwrap_or_else(|error| panic!("{error}\n{body}"))
}

pub fn why_not(body: &str) -> String {
    try_page(body).err().unwrap_or_else(|| panic!("{body} compiles"))
}

pub fn why_not_whole(source: &str) -> String {
    let source = format!("{CONVERTED}\n{NAMES}{source}");
    compiled(&source).err().unwrap_or_else(|| panic!("{source} compiles"))
}

const TOLD_STATES: &str = "state on = Bool(false)
state words = String(\"Cats\")
state n = Int(1)
state part = Double(0.25)
state all = List([Int(3), Int(5), Int(8)])
";

pub fn documented(document: &Document) -> String {
    let told = told(document);
    told.strip_prefix(TOLD_STATES).map_or_else(|| format!("other states\n{told}"), str::to_owned)
}

pub fn drawn(document: Document) -> String {
    brief(&Shown::open(document, &[]))
}

pub fn moved(document: Document) -> String {
    format!("{}{}", moving(&document), drawn(document))
}

pub fn line_of(line: &str) -> String {
    format!("Text(\"\\({line})\")")
}

pub fn document_case(page: &str) -> String {
    format!("the document of {page}")
}

pub fn drawing_case(page: &str) -> String {
    format!("the drawing of {page}")
}

pub fn movement_case(page: &str) -> String {
    format!("the movement of {page}")
}

fn unlike(body: &str, compare: impl FnOnce(Document) -> Option<String>) -> Option<String> {
    match try_page(body) {
        Ok(page) => compare(page),
        Err(error) => Some(format!("{body}: {error}")),
    }
}

fn moving(document: &Document) -> String {
    let moves = [
        PropKey::Transition,
        PropKey::MatchedGeometry,
        PropKey::Animation,
        PropKey::ColorAnimation,
        PropKey::Keyframes,
    ];
    let props = document.nodes.iter().flat_map(|node| &node.props).filter(|prop| moves.contains(&prop.key));
    let told = props.map(|prop| match &prop.value {
        PropValue::Constant(Value::Record(record)) => {
            let mut fields: Vec<_> = record.iter().map(|(name, value)| format!("{name}: {value:?}")).collect();
            fields.sort();
            format!("{:?} {}\n", prop.key, fields.join(", "))
        }
        PropValue::Expr(expr) => format!("{:?} {:?}\n", prop.key, document.exprs[*expr as usize].code),
        value => format!("{:?} {value:?}\n", prop.key),
    });
    told.collect()
}

impl Kept {
    pub fn same_documents(&mut self, pages: &[&str]) {
        none_of(
            pages.iter().map(|body| {
                unlike(body, |page| self.unlike_or_larger(&document_case(body), &page, &documented(&page)))
            }),
        );
    }

    pub fn same_modifiers(&mut self, on: &str, modifiers: &[&str]) {
        let plain = told(&page(on));
        none_of(modifiers.iter().map(|modifier| {
            let body = format!("{on}{modifier}");
            unlike(&body, |page| {
                let is_plain = told(&page) == plain;
                let unlike = self.unlike_or_larger(&document_case(&body), &page, &documented(&page));
                unlike.or_else(|| is_plain.then(|| format!("{modifier} changes nothing")))
            })
        }));
    }

    pub fn same_movements(&mut self, pages: &[&str]) {
        none_of(pages.iter().map(|body| {
            unlike(body, |page| {
                if moving(&page).is_empty() {
                    return Some(format!("{body} doesn't move"));
                }
                self.unlike(&movement_case(body), &moved(page))
            })
        }));
    }

    pub fn same_drawings(&mut self, pages: &[&str]) {
        none_of(pages.iter().map(|body| unlike(body, |page| self.unlike(&drawing_case(body), &drawn(page)))));
    }

    pub fn same_lines(&mut self, lines: &[&str]) {
        none_of(
            lines
                .iter()
                .map(|line| unlike(&line_of(line), |page| self.unlike_or_larger(line, &page, &drawn(page.clone())))),
        );
    }
}

pub fn shown(body: &str) -> Shown {
    Shown::open(page(body), &[])
}

pub fn state(page: &Shown, name: &str) -> Value {
    page.view.slots()[page.view.slot(name).unwrap()].clone()
}
