use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{BinaryOp, Comment, Name, TimerKind, UnaryOp};

#[derive(Clone, Debug, Default)]
pub struct File {
    pub items: Vec<Item>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Library(Name),
    Import { path: Name, alias: Option<Name>, place: Place },
    Title { text: Name, place: Place },
    Meta { name: Name, value: Expr, place: Place },
    Type(Type),
    State(State),
    Handler(Handler),
    Function(Function),
    Component(Component),
    Shader { name: Name, source: Name, place: Place },
    Asset { kind: Name, name: Name, arguments: Vec<Argument>, place: Place },
    View(View),
}

#[derive(Clone, Debug)]
pub struct Type {
    pub name: Name,
    pub shape: Shape,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Record(Vec<(Name, TypeName)>),
    Enum(Vec<(Name, Option<TypeName>)>),
}

#[derive(Clone, Debug)]
pub struct TypeName {
    pub kind: TypeKind,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum TypeKind {
    Named { file: Option<Name>, name: Name },
    List(Box<TypeName>),
    Dictionary(Box<TypeName>, Box<TypeName>),
    Optional(Box<TypeName>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    State,
    Let,
    Var,
}

#[derive(Clone, Debug)]
pub struct State {
    pub word: Word,
    pub name: Name,
    pub ty: Option<TypeName>,
    pub first: Expr,
    pub source: Option<Expr>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Handler {
    pub name: Name,
    pub names: Vec<Name>,
    pub body: Vec<Statement>,
    pub is_exclusive: bool,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: Name,
    pub ty: Option<TypeName>,
    pub default: Option<Expr>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Name,
    pub generics: Vec<Name>,
    pub parameters: Vec<Parameter>,
    pub result: Option<TypeName>,
    pub waits: bool,
    pub body: Body,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum Body {
    Value(Expr),
    Block { lets: Vec<Local>, value: Expr },
    Actions(Vec<Statement>),
}

#[derive(Clone, Debug)]
pub struct Local {
    pub word: Word,
    pub name: Name,
    pub ty: Option<TypeName>,
    pub value: Expr,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Component {
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub views: Vec<View>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum View {
    Call(ViewCall),
    If(If<View>),
    For(For),
    Let(Local),
    Content(Place),
    Slot(Slot),
}

#[derive(Clone, Debug)]
pub struct ViewCall {
    pub file: Option<Name>,
    pub name: Name,
    pub arguments: Vec<Argument>,
    pub views: Option<Vec<View>>,
    pub action: Option<Vec<Statement>>,
    pub modifiers: Vec<Modifier>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub name: Name,
    pub arguments: Vec<Expr>,
    pub views: Option<Vec<View>>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Modifier {
    pub name: Name,
    pub arguments: Vec<Argument>,
    pub views: Option<Vec<View>>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Argument {
    pub label: Option<Name>,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub enum Value {
    Expr(Expr),
    Actions(Vec<Statement>, Place),
}

#[derive(Clone, Debug)]
pub struct If<T> {
    pub condition: Expr,
    pub then: Vec<T>,
    pub otherwise: Option<Else<T>>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Else<T> {
    pub body: Vec<T>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct For {
    pub item: Name,
    pub index: Option<Name>,
    pub list: Expr,
    pub key: Option<Expr>,
    pub views: Vec<View>,
    pub modifiers: Vec<Modifier>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub name: Name,
    pub index: Option<Expr>,
    pub field: Option<Name>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum Change {
    Set(Expr),
    By(BinaryOp, Expr),
    Toggle,
    Append(Expr),
    Remove(Expr),
    Move(Expr, Expr),
}

#[derive(Clone, Debug)]
pub enum Statement {
    Change { target: Target, change: Change, place: Place },
    Cancel { name: Name, place: Place },
    Emit { name: Name, arguments: Vec<Expr>, place: Place },
    Animate { seconds: Option<f64>, body: Vec<Statement>, place: Place },
    Timer { into: Into, timer: Timer, place: Place },
    If(If<Statement>),
    Call(Expr),
    Local(Local),
    For { item: Name, index: Option<Name>, list: Expr, body: Vec<Statement>, place: Place },
    Try { body: Vec<Statement>, error: Option<Name>, catch: Vec<Statement>, catch_place: Place, place: Place },
    Return { value: Option<Expr>, place: Place },
}

#[derive(Clone, Debug)]
pub enum Into {
    Nothing,
    Local(Word, Name),
    State(Name),
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub kind: TimerKind,
    pub key: Option<Expr>,
    pub seconds: Expr,
    pub body: Vec<Statement>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Nil,
    Bool(bool),
    Infinity,
    Number(f64, bool),
    Percent(String),
    Pixels(f64),
    Text(String),
    Raw(String),
    Joined(Vec<Piece>),
    Name(String),
    Binding(Name),
    Case(Name, Option<Vec<Argument>>),
    List(Vec<Expr>),
    Record(Vec<Entry>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
    Field { of: Box<Expr>, name: Name, optional: bool },
    Index(Box<Expr>, Box<Expr>),
    Call { path: Vec<Name>, arguments: Vec<Argument> },
    Method { of: Box<Expr>, name: Name, arguments: Vec<Argument> },
    Lambda(Vec<Name>, Box<Expr>),
    Await { timeout: Option<Box<Expr>>, call: Box<Expr> },
}

#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Value(Expr),
}

#[derive(Clone, Debug)]
pub enum Entry {
    Field { name: Name, value: Expr },
    Spread(Expr),
}

impl Item {
    pub fn place(&self) -> Place {
        match self {
            Item::Library(name) => name.place,
            Item::Type(item) => item.place,
            Item::State(item) => item.place,
            Item::Handler(item) => item.place,
            Item::Function(item) => item.place,
            Item::Component(item) => item.place,
            Item::View(item) => item.place(),
            Item::Import { place, .. }
            | Item::Title { place, .. }
            | Item::Meta { place, .. }
            | Item::Shader { place, .. }
            | Item::Asset { place, .. } => *place,
        }
    }
}

impl View {
    pub fn place(&self) -> Place {
        match self {
            View::Call(view) => view.place,
            View::If(view) => view.place,
            View::For(view) => view.place,
            View::Let(view) => view.place,
            View::Slot(view) => view.place,
            View::Content(place) => *place,
        }
    }
}

impl Statement {
    pub fn place(&self) -> Place {
        match self {
            Statement::If(it) => it.place,
            Statement::Call(it) => it.place,
            Statement::Local(it) => it.place,
            Statement::Change { place, .. }
            | Statement::Cancel { place, .. }
            | Statement::Emit { place, .. }
            | Statement::Animate { place, .. }
            | Statement::Timer { place, .. }
            | Statement::For { place, .. }
            | Statement::Try { place, .. }
            | Statement::Return { place, .. } => *place,
        }
    }
}

impl Argument {
    pub fn expr(&self) -> Option<&Expr> {
        match &self.value {
            Value::Expr(value) => Some(value),
            Value::Actions(..) => None,
        }
    }

    pub fn is(&self, label: &str) -> bool {
        self.label.as_ref().is_some_and(|name| name.text == label)
    }
}

impl Expr {
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Name(name) => Some(name),
            _ => None,
        }
    }
}

impl State {
    pub fn is_clock(&self) -> bool {
        let Some(ExprKind::Call { path, .. }) = self.source.as_ref().map(|source| &source.kind) else { return false };
        matches!(&path[..], [library, name] if library.text == "time" && name.text == "now")
    }
}
