use loom_compiler::next::checked::*;
use loom_compiler::next::place::Place;

pub const NOWHERE: Place = Place { file: 0, start: 0, end: 0 };

pub fn page() -> Page {
    Page {
        opened: ComponentId(0),
        types: Vec::new(),
        constants: Vec::new(),
        environments: Vec::new(),
        changes_environment: false,
        functions: Vec::new(),
        components: Vec::new(),
        externs: Vec::new(),
        events: Vec::new(),
        texts: Vec::new(),
        locals: Vec::new(),
    }
}

pub fn local(page: &mut Page, kind: LocalKind, name: &str, ty: Type) -> LocalId {
    page.locals.push(Local { name: name.into(), ty, kind, place: NOWHERE });
    LocalId(page.locals.len() as u32 - 1)
}

pub fn event(page: &mut Page, name: &str, parameters: &[(&str, Type)]) -> EventId {
    let parameters = parameters.iter().map(|(name, ty)| ((*name).into(), ty.clone())).collect();
    page.events.push(Event { name: name.into(), parameters, place: NOWHERE });
    EventId(page.events.len() as u32 - 1)
}

pub fn external(
    page: &mut Page,
    kind: CodeKind,
    path: &str,
    parameters: &[(&str, Type)],
    result: Option<Type>,
) -> ExternId {
    let (library, name) = path.split_once('.').map_or((None, path), |(library, name)| (Some(library.into()), name));
    let parameters = parameters
        .iter()
        .map(|(name, ty)| ExternParameter { name: (*name).into(), ty: ty.clone(), default: None })
        .collect();
    page.externs.push(Extern {
        kind,
        library,
        file: "page.loom".into(),
        name: name.into(),
        parameters,
        result,
        place: NOWHERE,
        is_used: true,
    });
    ExternId(page.externs.len() as u32 - 1)
}

pub fn component(name: &str, parameters: &[LocalId]) -> Component {
    let parameters = parameters.iter().map(|local| Parameter { local: *local, default: None }).collect();
    Component {
        name: name.into(),
        parameters,
        events: Vec::new(),
        sends: Vec::new(),
        slots: Vec::new(),
        states: Vec::new(),
        lets: Vec::new(),
        handlers: Vec::new(),
        views: Vec::new(),
        place: NOWHERE,
    }
}

pub fn expr(ty: Type, kind: ExprKind) -> Expr {
    Expr { kind, ty, place: NOWHERE }
}

pub fn int(n: i64) -> Expr {
    expr(Type::Int, ExprKind::Int(n))
}

pub fn number(n: f64) -> Expr {
    expr(Type::Number, ExprKind::Number(n))
}

pub fn truth(b: bool) -> Expr {
    expr(Type::Bool, ExprKind::Bool(b))
}

pub fn text(text: &str) -> Expr {
    expr(Type::String, ExprKind::Text(text.into()))
}

pub fn join(pieces: Vec<Expr>) -> Expr {
    expr(Type::String, ExprKind::Join(pieces))
}

pub fn nil() -> Expr {
    expr(Type::Nil, ExprKind::Nil)
}

pub fn app(kind: AppName, name: &str) -> Expr {
    expr(Type::named(kind.word()).unwrap(), ExprKind::App { kind, name: name.into() })
}

pub fn color(name: &str) -> Expr {
    app(AppName::Color, name)
}

pub fn read(page: &Page, id: LocalId) -> Expr {
    expr(page.local(id).ty.clone(), ExprKind::Local(id))
}

pub fn field(of: Expr, name: &str, ty: Type) -> Expr {
    expr(ty, ExprKind::Field { of: Box::new(of), name: name.into(), optional: false })
}

pub fn case(ty: &Type, name: &str) -> Expr {
    expr(ty.clone(), ExprKind::Case { name: name.into(), holds: None })
}

pub fn make(ty: &str, choice: &'static str, given: Vec<Given>) -> Expr {
    expr(Type::named(ty).unwrap(), ExprKind::Make { choice: Some(choice), given })
}

pub fn binary(ty: Type, op: BinaryOp, a: Expr, b: Expr) -> Expr {
    expr(ty, ExprKind::Binary(op, Box::new(a), Box::new(b)))
}

pub fn choose(condition: Expr, then: Expr, otherwise: Expr) -> Expr {
    let ty = then.ty.clone();
    let (condition, then, otherwise) = (Box::new(condition), Box::new(then), Box::new(otherwise));
    expr(ty, ExprKind::Choose { condition, then, otherwise })
}

pub fn call(ty: Type, what: Called, given: Vec<Expr>) -> Expr {
    expr(ty, ExprKind::Call { what, given: given.into_iter().map(Some).collect() })
}

pub fn given(name: &'static str, value: Expr) -> Given {
    Given { name, value: Value::Expr(value) }
}

pub fn bound(name: &'static str, local: LocalId) -> Given {
    Given { name, value: Value::Binding(target(local)) }
}

pub fn target(local: LocalId) -> Target {
    Target { local, steps: Vec::new() }
}

pub fn set(local: LocalId, value: Expr) -> Statement {
    Statement::Change { target: target(local), how: Change::Set(value), place: NOWHERE }
}

pub fn emit(event: EventId, given: Vec<Expr>) -> Statement {
    Statement::Emit { event, given, place: NOWHERE }
}

pub fn view(name: &'static str, given: Vec<Given>) -> BuiltIn {
    BuiltIn { name, given, block: None, modifiers: Vec::new(), place: NOWHERE }
}

pub fn used(component: ComponentId, given: Vec<Option<Value>>) -> Use {
    Use {
        component,
        given,
        content: Vec::new(),
        slots: Vec::new(),
        modifiers: Vec::new(),
        heard: Vec::new(),
        place: NOWHERE,
    }
}

pub fn modifier(name: &'static str, given: Vec<Given>) -> Modifier {
    Modifier::BuiltIn { name, given, block: None, place: NOWHERE }
}

pub fn action(names: Vec<LocalId>, body: Vec<Statement>) -> Action {
    Action { names, overlap: Overlap::Together, body }
}

pub fn on(name: &'static str, body: Vec<Statement>) -> Modifier {
    Modifier::On { name, given: Vec::new(), action: action(Vec::new(), body), place: NOWHERE }
}

pub fn heard(event: EventId, action: Action) -> Heard {
    Heard { event, action, place: NOWHERE }
}

pub fn when<T>(condition: Expr, then: Vec<T>) -> If<T> {
    If { conditions: vec![Condition::Is(condition)], then, otherwise: Vec::new(), place: NOWHERE }
}

pub fn when_has<T>(local: LocalId, value: Expr, then: Vec<T>) -> If<T> {
    If { conditions: vec![Condition::Has(Let { local, value })], then, otherwise: Vec::new(), place: NOWHERE }
}

pub trait Built: Sized {
    fn holds(self, views: Vec<View>) -> Self;
    fn with(self, modifier: Modifier) -> Self;
}

impl Built for BuiltIn {
    fn holds(mut self, views: Vec<View>) -> BuiltIn {
        self.block = Some(Block { names: Vec::new(), views });
        self
    }

    fn with(mut self, modifier: Modifier) -> BuiltIn {
        self.modifiers.push(modifier);
        self
    }
}
