pub use loom_page::{BinaryOp, TimerKind, UnaryOp};

use super::place::Place;

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub text: String,
    pub place: Place,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub imports: Vec<Import>,
    pub declarations: Vec<Declaration>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub stands: Stands,
    pub beside: Place,
    pub text: String,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    Above,
    Before,
    After,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub alias: Option<Name>,
    pub path: String,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Declaration {
    Record(Record),
    Enum(Enum),
    Constant(Constant),
    Function(Function),
    Component(Component),
    Layout(Layout),
    Look(Look),
    Environment(Environment),
    Extern(Extern),
    Test(Test),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub name: Name,
    pub fields: Vec<Field>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: Name,
    pub ty: TypeName,
    pub default: Option<Expr>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enum {
    pub name: Name,
    pub cases: Vec<EnumCase>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumCase {
    pub name: Name,
    pub holds: Option<TypeName>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: Name,
    pub ty: Option<TypeName>,
    pub value: Expr,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub binding: bool,
    pub name: Name,
    pub ty: TypeName,
    pub default: Option<Expr>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub public: bool,
    pub waits: bool,
    pub name: Name,
    pub generics: Vec<Name>,
    pub parameters: Vec<Parameter>,
    pub result: Option<TypeName>,
    pub body: FunctionBody,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FunctionBody {
    Value(Expr),
    Actions(Vec<Statement>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub members: Vec<Member>,
    pub views: Vec<View>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    State(State),
    Let(Constant),
    Driven(Driven),
    Event(Event),
    On(Handler),
    Function(Function),
    Extern(Extern),
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub kept: bool,
    pub name: Name,
    pub ty: Option<TypeName>,
    pub once: bool,
    pub first: Expr,
    pub source: Option<Expr>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Driven {
    pub name: Name,
    pub value: Expr,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub overlap: Overlap,
    pub hears: Hears,
    pub body: Vec<Statement>,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overlap {
    #[default]
    Together,
    Exclusive,
    Latest,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hears {
    Start,
    Stop,
    Change { of: Expr, names: Option<[Name; 2]> },
    Event { name: Name, names: Vec<Name> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub slots: Vec<LayoutSlot>,
    pub lets: Vec<Constant>,
    pub size: SizeRule,
    pub placing: PlaceRule,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutSlot {
    pub name: Name,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SizeRule {
    pub given: Name,
    pub lets: Vec<Constant>,
    pub result: Expr,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceRule {
    pub given: Name,
    pub body: Vec<Statement>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub of: Name,
    pub name: Option<Name>,
    pub parameters: Vec<Parameter>,
    pub members: Vec<Member>,
    pub views: Vec<View>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Environment {
    pub name: Name,
    pub ty: TypeName,
    pub value: Expr,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Test {
    pub name: String,
    pub body: Vec<Statement>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Extern {
    Item(ExternItem),
    Library { name: Name, items: Vec<ExternItem>, place: Place },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExternItem {
    Code { kind: CodeKind, name: Name, parameters: Vec<Parameter>, result: Option<TypeName>, place: Place },
    Names { kind: AppName, names: Vec<Name>, place: Place },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CodeKind {
    Function,
    Async,
    Source,
    Action,
    Effect,
    Modifier,
    Drawing,
    Layout,
    Component,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppName {
    Color,
    Font,
    Image,
    Material,
    String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeName {
    pub kind: TypeKind,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    Named { library: Option<Name>, name: Name },
    List(Box<TypeName>),
    Dictionary(Box<TypeName>),
    Optional(Box<TypeName>),
    Function(Vec<TypeName>, Box<TypeName>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Call(ViewCall),
    If(If<View>),
    For(For<View>),
    Switch(Switch<Vec<View>>),
    Let(Constant),
    Slot(Slot),
    Fill(Fill),
    Content(Place),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewCall {
    pub library: Option<Name>,
    pub name: Name,
    pub arguments: Vec<Argument>,
    pub block: Option<Block>,
    pub modifiers: Vec<Modifier>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    pub name: Name,
    pub arguments: Vec<Argument>,
    pub block: Option<Block>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub names: Vec<Name>,
    pub body: BlockBody,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockBody {
    Views(Vec<View>),
    Actions(Vec<Statement>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: Name,
    pub arguments: Vec<Argument>,
    pub block: Option<Block>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub name: Name,
    pub block: Block,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct If<T> {
    pub conditions: Vec<Condition>,
    pub then: Vec<T>,
    pub otherwise: Option<Else<Vec<T>>>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Else<B> {
    pub body: B,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Is(Expr),
    Has { name: Name, value: Option<Expr> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct For<T> {
    pub item: Name,
    pub index: Option<Name>,
    pub list: Expr,
    pub key: Option<Expr>,
    pub body: Vec<T>,
    pub modifiers: Vec<Modifier>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch<B> {
    pub value: Expr,
    pub cases: Vec<Case<B>>,
    pub otherwise: Option<Else<B>>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case<B> {
    pub patterns: Vec<Pattern>,
    pub body: B,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub case: Name,
    pub holds: Option<Name>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Argument {
    pub label: Option<Name>,
    pub value: ArgumentValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArgumentValue {
    Value(Expr),
    Binding(Target),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: Name,
    pub steps: Vec<Step>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Field(Name),
    At(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Let(Constant),
    Var(Constant),
    Change { target: Target, how: Change, value: Expr, place: Place },
    Do(Expr),
    Emit { name: Name, arguments: Vec<Argument>, place: Place },
    Animate { curve: Expr, body: Vec<Statement>, place: Place },
    If(If<Statement>),
    For(For<Statement>),
    Switch(Switch<Vec<Statement>>),
    Try { body: Vec<Statement>, catch: Catch, place: Place },
    Return { value: Option<Expr>, place: Place },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Catch {
    pub error: Option<Name>,
    pub body: Vec<Statement>,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Set,
    Add,
    Subtract,
    Multiply,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Nil,
    Bool(bool),
    Int(i64),
    Number(f64),
    Percent(f64),
    Pixels(f64),
    Color(u32),
    Text(Vec<Piece>),
    Raw(String),
    List(Vec<Expr>),
    Dictionary(Vec<(Expr, Expr)>),
    Copy { of: Box<Expr>, changes: Vec<(Name, Expr)> },
    Name(String),
    Dot(String),
    Member { of: Box<Expr>, name: Name, optional: bool },
    Index { of: Box<Expr>, at: Box<Expr> },
    Call { of: Box<Expr>, arguments: Vec<Argument> },
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Choose { condition: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr> },
    Switch(Box<Switch<Expr>>),
    Lambda { names: Vec<Name>, body: Box<Expr> },
    Await { timeout: Option<Box<Expr>>, call: Box<Expr> },
    Timer { kind: TimerKind, seconds: Box<Expr>, body: Vec<Statement> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Value(Expr),
}

impl Argument {
    pub fn place(&self) -> Place {
        let value = match &self.value {
            ArgumentValue::Value(value) => value.place,
            ArgumentValue::Binding(target) => target.place,
        };
        self.label.as_ref().map_or(value, |label| label.place.to(value))
    }
}

impl Declaration {
    pub fn name(&self) -> Option<&Name> {
        match self {
            Declaration::Record(d) => Some(&d.name),
            Declaration::Enum(d) => Some(&d.name),
            Declaration::Constant(d) => Some(&d.name),
            Declaration::Function(d) => Some(&d.name),
            Declaration::Component(d) => Some(&d.name),
            Declaration::Layout(d) => Some(&d.name),
            Declaration::Environment(d) => Some(&d.name),
            Declaration::Look(_) | Declaration::Extern(_) | Declaration::Test(_) => None,
        }
    }

    pub fn place(&self) -> Place {
        match self {
            Declaration::Record(d) => d.place,
            Declaration::Enum(d) => d.place,
            Declaration::Constant(d) => d.place,
            Declaration::Function(d) => d.place,
            Declaration::Component(d) => d.place,
            Declaration::Layout(d) => d.place,
            Declaration::Look(d) => d.place,
            Declaration::Environment(d) => d.place,
            Declaration::Extern(d) => d.place(),
            Declaration::Test(d) => d.place,
        }
    }
}

impl Extern {
    pub fn items(&self) -> &[ExternItem] {
        match self {
            Extern::Item(item) => std::slice::from_ref(item),
            Extern::Library { items, .. } => items,
        }
    }

    pub fn place(&self) -> Place {
        match self {
            Extern::Item(item) => item.place(),
            Extern::Library { place, .. } => *place,
        }
    }
}

impl ExternItem {
    pub fn place(&self) -> Place {
        match self {
            ExternItem::Code { place, .. } | ExternItem::Names { place, .. } => *place,
        }
    }
}

impl Member {
    pub fn place(&self) -> Place {
        match self {
            Member::State(m) => m.place,
            Member::Let(m) => m.place,
            Member::Driven(m) => m.place,
            Member::Event(m) => m.place,
            Member::On(m) => m.place,
            Member::Function(m) => m.place,
            Member::Extern(m) => m.place(),
        }
    }
}

impl View {
    pub fn place(&self) -> Place {
        match self {
            View::Call(v) => v.place,
            View::If(v) => v.place,
            View::For(v) => v.place,
            View::Switch(v) => v.place,
            View::Let(v) => v.place,
            View::Slot(v) => v.place,
            View::Fill(v) => v.place,
            View::Content(place) => *place,
        }
    }
}

impl Statement {
    pub fn place(&self) -> Place {
        match self {
            Statement::Let(s) | Statement::Var(s) => s.place,
            Statement::Do(e) => e.place,
            Statement::If(s) => s.place,
            Statement::For(s) => s.place,
            Statement::Switch(s) => s.place,
            Statement::Change { place, .. }
            | Statement::Emit { place, .. }
            | Statement::Animate { place, .. }
            | Statement::Try { place, .. }
            | Statement::Return { place, .. } => *place,
        }
    }
}

impl CodeKind {
    pub fn word(self) -> &'static str {
        match self {
            CodeKind::Function => "func",
            CodeKind::Async => "async func",
            CodeKind::Source => "source",
            CodeKind::Action => "action",
            CodeKind::Effect => "effect",
            CodeKind::Modifier => "modifier",
            CodeKind::Drawing => "drawing",
            CodeKind::Layout => "layout",
            CodeKind::Component => "component",
        }
    }

    pub fn is_view(self) -> bool {
        matches!(self, CodeKind::Drawing | CodeKind::Layout | CodeKind::Component)
    }

    pub fn has_result(self) -> bool {
        matches!(self, CodeKind::Function | CodeKind::Async | CodeKind::Source)
    }
}

impl AppName {
    pub fn word(self) -> &'static str {
        match self {
            AppName::Color => "color",
            AppName::Font => "font",
            AppName::Image => "image",
            AppName::Material => "material",
            AppName::String => "string",
        }
    }

    pub fn named(word: &str) -> Option<AppName> {
        [AppName::Color, AppName::Font, AppName::Image, AppName::Material, AppName::String]
            .into_iter()
            .find(|kind| kind.word() == word)
    }
}
