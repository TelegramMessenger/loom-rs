pub use loom_page::{BinaryOp, TimerKind, UnaryOp};

use super::place::Place;
pub use super::syntax::{AppName, CodeKind, Overlap};
pub use super::types::{Type, TypeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstantId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EnvironmentId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExternId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub opened: ComponentId,
    pub types: Vec<Declared>,
    pub constants: Vec<Constant>,
    pub environments: Vec<Environment>,
    pub changes_environment: bool,
    pub functions: Vec<Function>,
    pub components: Vec<Component>,
    pub externs: Vec<Extern>,
    pub events: Vec<Event>,
    pub texts: Vec<AppText>,
    pub locals: Vec<Local>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppText {
    pub key: String,
    pub values: usize,
    pub is_plural: bool,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub name: String,
    pub shape: Shape,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Record(Vec<Field>),
    Enum(Vec<EnumCase>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumCase {
    pub name: String,
    pub holds: Option<Type>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub name: String,
    pub ty: Type,
    pub kind: LocalKind,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    Parameter,
    Binding,
    State,
    Let,
    Var,
    Item,
    Index,
    Given,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: String,
    pub value: Expr,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Environment {
    pub name: String,
    pub ty: Type,
    pub default: Expr,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnvironmentName {
    Own(&'static str),
    Declared(EnvironmentId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub local: LocalId,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Let {
    pub local: LocalId,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub of: Option<ComponentId>,
    pub is_public: bool,
    pub waits: bool,
    pub parameters: Vec<Parameter>,
    pub result: Type,
    pub body: FunctionBody,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FunctionBody {
    Value { lets: Vec<Let>, result: Expr },
    Actions(Vec<Statement>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extern {
    pub kind: CodeKind,
    pub library: Option<String>,
    pub file: String,
    pub name: String,
    pub parameters: Vec<ExternParameter>,
    pub result: Option<Type>,
    pub place: Place,
    pub is_used: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExternParameter {
    pub name: String,
    pub ty: Type,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub parameters: Vec<(String, Type)>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub events: Vec<EventId>,
    pub sends: Vec<EventId>,
    pub slots: Vec<Slot>,
    pub states: Vec<State>,
    pub lets: Vec<Let>,
    pub handlers: Vec<Handler>,
    pub views: Vec<View>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: String,
    pub gives: Vec<Type>,
    pub needed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub local: LocalId,
    pub first: Expr,
    pub source: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub hears: Hears,
    pub action: Action,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    Source(LocalId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub names: Vec<LocalId>,
    pub overlap: Overlap,
    pub body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    BuiltIn(BuiltIn),
    Component(Use),
    If(If<View>),
    For { each: For<View>, on_move: Option<Action> },
    Switch(Switch<Vec<View>>),
    Let(Let),
    Slot { slot: usize, given: Vec<Expr>, otherwise: Vec<View>, place: Place },
    Content(Place),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltIn {
    pub name: &'static str,
    pub given: Vec<Given>,
    pub block: Option<Block>,
    pub modifiers: Vec<Modifier>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub component: ComponentId,
    pub given: Vec<Option<Value>>,
    pub content: Vec<View>,
    pub slots: Vec<Option<Block>>,
    pub modifiers: Vec<Modifier>,
    pub heard: Vec<Heard>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub event: EventId,
    pub action: Action,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Modifier {
    BuiltIn { name: &'static str, given: Vec<Given>, block: Option<Block>, place: Place },
    On { name: &'static str, given: Vec<Given>, action: Action, place: Place },
    Extern { modifier: ExternId, given: Vec<Option<Expr>>, place: Place },
    Environment { values: Vec<(EnvironmentName, Expr)>, place: Place },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub name: &'static str,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Expr(Expr),
    Binding(Target),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub names: Vec<LocalId>,
    pub views: Vec<View>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct If<T> {
    pub conditions: Vec<Condition>,
    pub then: Vec<T>,
    pub otherwise: Vec<T>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Is(Expr),
    Has(Let),
}

#[derive(Clone, Debug, PartialEq)]
pub struct For<T> {
    pub item: LocalId,
    pub index: Option<LocalId>,
    pub list: Expr,
    pub key: Option<Expr>,
    pub body: Vec<T>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch<B> {
    pub value: Expr,
    pub cases: Vec<Case<B>>,
    pub otherwise: Option<B>,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case<B> {
    pub patterns: Vec<Pattern>,
    pub body: B,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub case: String,
    pub holds: Option<LocalId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub local: LocalId,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Field(String),
    Index(Expr),
    Key(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Let(Let),
    Change { target: Target, how: Change, place: Place },
    Call(Expr),
    Emit { event: EventId, given: Vec<Expr>, place: Place },
    Animate { curve: Expr, body: Vec<Statement>, place: Place },
    Timer { kind: TimerKind, seconds: Expr, body: Vec<Statement>, into: Option<Target>, place: Place },
    Await { what: Awaited, timeout: Option<Expr>, into: Option<Target>, place: Place },
    If(If<Statement>),
    For(For<Statement>),
    Switch(Switch<Vec<Statement>>),
    Try { body: Vec<Statement>, error: Option<LocalId>, catch: Vec<Statement>, place: Place },
    Return { value: Option<Expr>, place: Place },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Set(Expr),
    Append(Expr),
    Insert { value: Expr, at: Expr },
    Remove { at: Expr },
    Move { from: Expr, before: Expr },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Awaited {
    Extern { function: ExternId, given: Vec<Option<Expr>> },
    Function { function: FunctionId, given: Vec<Option<Expr>> },
    Sleep(Expr),
    All(Vec<Awaited>),
    Race(Vec<Awaited>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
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
    Text(String),
    Join(Vec<Expr>),
    List(Vec<Expr>),
    Dictionary(Vec<(Expr, Expr)>),
    Record(Vec<Expr>),
    Copy { of: Box<Expr>, changes: Vec<(String, Expr)> },
    Case { name: String, holds: Option<Box<Expr>> },
    Cases,
    Make { choice: Option<&'static str>, given: Vec<Given> },
    App { kind: AppName, name: String },
    Local(LocalId),
    Constant(ConstantId),
    Environment(EnvironmentName),
    Field { of: Box<Expr>, name: String, optional: bool },
    Index { of: Box<Expr>, at: Box<Expr> },
    Key { of: Box<Expr>, at: Box<Expr> },
    Widen(Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Choose { condition: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr> },
    Switch(Box<Switch<Expr>>),
    Lambda { names: Vec<LocalId>, body: Box<Expr> },
    Call { what: Called, given: Vec<Option<Expr>> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    BuiltIn { name: &'static str, form: usize },
    Function(FunctionId),
    Extern(ExternId),
    Local(LocalId),
}

impl Page {
    pub fn local(&self, id: LocalId) -> &Local {
        &self.locals[id.0 as usize]
    }

    pub fn declared(&self, id: TypeId) -> &Declared {
        &self.types[id.0 as usize]
    }

    pub fn component(&self, id: ComponentId) -> &Component {
        &self.components[id.0 as usize]
    }

    pub fn function(&self, id: FunctionId) -> &Function {
        &self.functions[id.0 as usize]
    }

    pub fn external(&self, id: ExternId) -> &Extern {
        &self.externs[id.0 as usize]
    }

    pub fn event(&self, id: EventId) -> &Event {
        &self.events[id.0 as usize]
    }

    pub fn constant(&self, id: ConstantId) -> &Constant {
        &self.constants[id.0 as usize]
    }

    pub fn environment(&self, id: EnvironmentId) -> &Environment {
        &self.environments[id.0 as usize]
    }

    pub fn environment_name(&self, name: EnvironmentName) -> &str {
        match name {
            EnvironmentName::Own(name) => name,
            EnvironmentName::Declared(id) => &self.environment(id).name,
        }
    }

    pub fn written(&self, ty: &Type) -> String {
        ty.written(&|id| self.declared(id).name.clone())
    }
}

impl Extern {
    pub fn path(&self) -> String {
        match &self.library {
            Some(library) => format!("{library}.{}", self.name),
            None => self.name.clone(),
        }
    }

    pub fn app_name(&self) -> String {
        format!("{}.{}", self.library.as_ref().unwrap_or(&self.file), self.name)
    }
}
