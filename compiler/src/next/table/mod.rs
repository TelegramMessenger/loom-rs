use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

mod functions;
mod guessed;
mod modifiers;
mod sets;
mod shapes;
mod views;
mod words;

pub use functions::FUNCTIONS;
pub use guessed::{GUESSES, Guess, Part, guessed};
pub use modifiers::MODIFIERS;
pub use sets::{Property, Repeats, Set, repeats, sets};
pub use shapes::SHAPES;
pub use views::{TITLED_BUTTON, VIEWS};
pub use words::{ENVIRONMENT, WORDS};

use super::types::Type;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    View,
    Control,
    Modifier,
    Function,
    Action,
    Async,
    Source,
}

#[derive(Debug)]
pub struct Entry {
    pub section: u8,
    pub kind: Kind,
    pub name: &'static str,
    pub forms: &'static [Form],
    pub says: &'static str,
    pub states: &'static [&'static str],
    pub inherits: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub on: &'static [&'static str],
    pub arguments: &'static [Argument],
    pub block: Option<Block>,
    pub result: &'static str,
    pub at_once: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Argument {
    pub name: &'static str,
    pub labelled: bool,
    pub types: &'static str,
    pub default: Default,
    pub binding: Binding,
    pub many: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Default {
    Needed,
    None,
    Value(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Never,
    Either,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub of: &'static str,
    pub modifier: &'static str,
    pub argument: &'static str,
    pub value: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub holds: Holds,
    pub needed: bool,
    pub gives: &'static [(&'static str, &'static str)],
    pub only: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Views,
    Actions,
}

#[derive(Debug)]
pub struct Shape {
    pub section: u8,
    pub name: &'static str,
    pub kind: ShapeKind,
    pub plain: Option<&'static str>,
    pub of: Option<&'static str>,
    pub says: &'static str,
}

#[derive(Debug)]
pub enum ShapeKind {
    Record(&'static [Argument]),
    Choice(&'static [Choice]),
    Handle,
}

#[derive(Debug)]
pub struct Choice {
    pub name: &'static str,
    pub arguments: &'static [Argument],
}

#[derive(Debug)]
pub struct Word {
    pub name: &'static str,
    pub says: &'static str,
}

#[derive(Debug)]
pub struct EnvironmentValue {
    pub name: &'static str,
    pub ty: &'static str,
    pub says: &'static str,
}

pub const COMPONENT: &str = "component";
pub const ANY: &[&str] = &["*"];
pub const EACH: &str = "for";
pub const EACH_FOR: &[&str] = &[EACH];
pub const ANY_OR_SPAN: &[&str] = &["*", "Span"];
pub const TEXT: &[&str] = &["Text"];
pub const TEXT_OR_SPAN: &[&str] = &["Text", "Span"];
pub const SPAN: &[&str] = &["Span"];
pub const SHAPE: &[&str] = &["Rectangle", "Circle", "Path"];
pub const PICTURE: &[&str] = &["Image"];
pub const SCROLLS: &[&str] = &["List", "ScrollView"];
pub static OVERLAP: &[Argument] = &[label("exclusive", "bool").or("false"), label("latest", "bool").or("false")];
pub const HOLDS_VIEWS: &[&str] = &["List", "VStack", "HStack", "ZStack", "Grid", "Wrap", "ScrollView", "Pager"];
pub const TINTED: &[&str] =
    &["Toggle", "CheckBox", "RadioButton", "Slider", "Progress", "Spinner", "Segments", "ComboBox"];
pub const FIELD: &[&str] = &["TextField"];
const WITHOUT_BOX: [&str; 4] = ["Span", "Group", "Option", EACH];

thread_local! {
    static READ: RefCell<HashMap<&'static str, Rc<[Type]>>> = RefCell::default();
}

const FORM: Form = Form { on: ANY, arguments: &[], block: None, result: "", at_once: false };
const BLOCK: Block = Block { holds: Holds::Views, needed: false, gives: &[], only: &[] };

const fn entry(kind: Kind, section: u8, name: &'static str, forms: &'static [Form], says: &'static str) -> Entry {
    Entry { section, kind, name, forms, says, states: &[], inherits: false }
}

const fn takes(name: &'static str, types: &'static str) -> Argument {
    Argument { name, labelled: false, types, default: Default::Needed, binding: Binding::Never, many: false }
}

const fn label(name: &'static str, types: &'static str) -> Argument {
    Argument { labelled: true, default: Default::None, ..takes(name, types) }
}

const fn form(arguments: &'static [Argument]) -> Form {
    Form { arguments, ..FORM }
}

const fn shape_of(section: u8, name: &'static str, kind: ShapeKind, says: &'static str) -> Shape {
    Shape { section, name, kind, plain: None, of: None, says }
}

const fn choice(name: &'static str) -> Choice {
    Choice { name, arguments: &[] }
}

const fn makes(name: &'static str, arguments: &'static [Argument]) -> Choice {
    Choice { name, arguments }
}

impl Entry {
    const fn states(mut self, states: &'static [&'static str]) -> Entry {
        self.states = states;
        self
    }

    const fn inherits(mut self) -> Entry {
        self.inherits = true;
        self
    }
}

impl Argument {
    const fn or(mut self, value: &'static str) -> Argument {
        self.default = Default::Value(value);
        self
    }

    const fn optional(mut self) -> Argument {
        self.default = Default::None;
        self
    }

    const fn needed(mut self) -> Argument {
        self.default = Default::Needed;
        self
    }

    const fn bound(mut self) -> Argument {
        self.binding = Binding::Always;
        self
    }

    const fn either(mut self) -> Argument {
        self.binding = Binding::Either;
        self
    }

    const fn many(mut self) -> Argument {
        self.many = true;
        self
    }

    pub fn accepts(&self) -> Rc<[Type]> {
        types(self.types)
    }
}

impl Form {
    const fn on(mut self, on: &'static [&'static str]) -> Form {
        self.on = on;
        self
    }

    const fn views(mut self) -> Form {
        self.block = Some(BLOCK);
        self
    }

    const fn only(mut self, only: &'static [&'static str]) -> Form {
        self.block = Some(Block { only, ..BLOCK });
        self
    }

    const fn runs(mut self, gives: &'static [(&'static str, &'static str)]) -> Form {
        self.block = Some(Block { holds: Holds::Actions, needed: true, gives, ..BLOCK });
        self
    }

    const fn gives(mut self, result: &'static str) -> Form {
        self.result = result;
        self
    }

    const fn at_once(mut self) -> Form {
        self.at_once = true;
        self
    }

    pub fn fits(&self, view: &str) -> bool {
        self.on.contains(&view) || self.on.contains(&"*") && !WITHOUT_BOX.contains(&view)
    }

    pub fn argument(&self, name: &str) -> Option<&'static Argument> {
        self.arguments.iter().find(|argument| argument.name == name)
    }
}

impl Entry {
    pub fn block(&self) -> Option<&'static Block> {
        self.forms.iter().find_map(|form| form.block.as_ref())
    }

    pub fn fits(&self, view: &str) -> bool {
        self.forms.iter().any(|form| form.fits(view)) || view == "Group" && (self.inherits || self.name == "hidden")
    }
}

impl Shape {
    const fn plain(mut self, choice: &'static str) -> Shape {
        self.plain = Some(choice);
        self
    }

    const fn of(mut self, letter: &'static str) -> Shape {
        self.of = Some(letter);
        self
    }

    pub fn fields(&self) -> &'static [Argument] {
        if let ShapeKind::Record(fields) = self.kind { fields } else { &[] }
    }

    pub fn choices(&self) -> &'static [Choice] {
        if let ShapeKind::Choice(choices) = self.kind { choices } else { &[] }
    }

    pub fn choice(&self, name: &str) -> Option<&'static Choice> {
        self.choices().iter().find(|choice| choice.name == name)
    }
}

pub fn view(name: &str) -> Option<&'static Entry> {
    VIEWS.iter().find(|entry| entry.name == name)
}

pub fn modifier(name: &str) -> Option<&'static Entry> {
    MODIFIERS.iter().find(|entry| entry.name == name)
}

pub fn modifier_of(event: &str) -> String {
    let mut letters = event.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    ["on"].into_iter().flat_map(str::chars).chain(first).chain(letters).collect()
}

pub fn function(name: &str) -> Option<&'static Entry> {
    FUNCTIONS.iter().find(|entry| entry.name == name)
}

pub fn shape(name: &str) -> Option<&'static Shape> {
    SHAPES.iter().find(|shape| shape.name == name)
}

pub fn environment(name: &str) -> Option<&'static EnvironmentValue> {
    ENVIRONMENT.iter().find(|value| value.name == name)
}

pub fn word(name: &str) -> Option<&'static Word> {
    WORDS.iter().find(|word| word.name == name)
}

pub fn types(text: &'static str) -> Rc<[Type]> {
    let read = || Type::alternatives(text).unwrap_or_default().into();
    READ.with_borrow_mut(|known| known.entry(text).or_insert_with(read).clone())
}

pub fn entries() -> impl Iterator<Item = &'static Entry> {
    VIEWS.iter().chain(MODIFIERS).chain(FUNCTIONS)
}

#[cfg(test)]
mod tests;
