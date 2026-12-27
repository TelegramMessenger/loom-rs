use loom_compiler::next::checked::*;

use super::build::*;

const TASK: Type = Type::Declared(TypeId(0));
const STEP: Type = Type::Declared(TypeId(1));
const COMPOSER: ComponentId = ComponentId(1);
const ROW: ComponentId = ComponentId(2);

pub fn page() -> Page {
    let mut page = super::build::page();
    page.types = types();
    let tasks = || Type::list(TASK);
    let all = external(&mut page, CodeKind::Source, "tasks.all", &[("list", Type::Int)], Some(tasks()));
    let request = [("list", Type::Int), ("title", Type::String)];
    let add = external(&mut page, CodeKind::Async, "tasks.add", &request, Some(TASK));
    let remove = external(&mut page, CodeKind::Action, "tasks.remove", &[("id", Type::Int)], None);
    let events = Events {
        open: event(&mut page, "open", &[("id", Type::Int)]),
        add: event(&mut page, "add", &[]),
        remove: event(&mut page, "remove", &[("id", Type::Int)]),
    };
    page.constants.push(Constant {
        name: "quick".into(),
        value: make("curve", "easeOut", vec![given("seconds", number(0.2))]),
        place: NOWHERE,
    });
    let left = left(&mut page);
    let main = main(&mut page, &events, left, [all, add, remove]);
    let composer = composer(&mut page, &events);
    let row = row(&mut page, &events);
    page.components = vec![main, composer, row];
    page.texts.push(AppText { key: "TasksLeft".into(), values: 0, is_plural: true, place: NOWHERE });
    page
}

struct Events {
    open: EventId,
    add: EventId,
    remove: EventId,
}

fn types() -> Vec<Declared> {
    let field = |name: &str, ty, default| Field { name: name.into(), ty, default };
    let task = vec![
        field("id", Type::Int, None),
        field("title", Type::String, None),
        field("step", STEP, Some(case(&STEP, "open"))),
        field("note", Type::optional(Type::String), Some(nil())),
    ];
    let step = [("open", None), ("running", Some(Type::Number)), ("done", None)];
    let step = step.map(|(name, holds)| EnumCase { name: name.into(), holds });
    vec![
        Declared { name: "Task".into(), shape: Shape::Record(task), place: NOWHERE },
        Declared { name: "Step".into(), shape: Shape::Enum(step.into()), place: NOWHERE },
    ]
}

fn is_left(page: &mut Page) -> Expr {
    let task = local(page, LocalKind::Parameter, "task", TASK);
    let step = field(read(page, task), "step", STEP);
    let body = Box::new(binary(Type::Bool, BinaryOp::Ne, step, case(&STEP, "done")));
    let ty = Type::Function(vec![TASK], Box::new(Type::Bool));
    expr(ty, ExprKind::Lambda { names: vec![task], body })
}

fn left(page: &mut Page) -> FunctionId {
    let list = local(page, LocalKind::Parameter, "list", Type::list(TASK));
    let is_left = is_left(page);
    let count = Called::BuiltIn { name: "count", form: 3 };
    page.functions.push(Function {
        name: "left".into(),
        of: None,
        is_public: false,
        waits: false,
        parameters: vec![Parameter { local: list, default: None }],
        result: Type::Int,
        body: FunctionBody::Value { lets: vec![], result: call(Type::Int, count, vec![read(page, list), is_left]) },
        place: NOWHERE,
    });
    FunctionId(0)
}

fn main(page: &mut Page, events: &Events, left: FunctionId, [all, add, remove]: [ExternId; 3]) -> Component {
    let tasks = || Type::list(TASK);
    let list = local(page, LocalKind::Parameter, "list", Type::Int);
    let found = local(page, LocalKind::State, "found", tasks());
    let draft = local(page, LocalKind::State, "draft", Type::String);
    let failure = local(page, LocalKind::State, "failure", Type::optional(Type::String));
    let hides_done = local(page, LocalKind::State, "hidesDone", Type::Bool);
    let shown = local(page, LocalKind::Let, "shown", tasks());

    let mut main = component("Tasks", &[list]);
    let state = |local, first| State { local, first, source: None };
    main.states = vec![
        State {
            local: found,
            first: expr(tasks(), ExprKind::List(vec![])),
            source: Some(call(tasks(), Called::Extern(all), vec![read(page, list)])),
        },
        state(draft, text("")),
        state(failure, nil()),
        state(hides_done, truth(false)),
    ];
    let is_left = is_left(page);
    let filter = Called::BuiltIn { name: "filter", form: 0 };
    let filtered = call(tasks(), filter, vec![read(page, found), is_left]);
    let value = choose(read(page, hides_done), filtered, read(page, found));
    main.lets.push(Let { local: shown, value });
    main.events.push(events.open);
    main.sends.push(events.open);
    let adding = Action { overlap: Overlap::Exclusive, ..adding(page, add, [list, found, draft, failure]) };
    let composer =
        Use { heard: vec![heard(events.add, adding)], ..used(COMPOSER, vec![Some(Value::Binding(target(draft)))]) };

    let message = local(page, LocalKind::Let, "message", Type::String);
    let warning = view("Text", vec![given("text", read(page, message))])
        .with(modifier("foreground", vec![given("paint", color("warning"))]))
        .with(modifier("transition", vec![given("in", make("Transition", "fade", vec![]))]));
    let rows = View::For { each: rows(page, events, shown, remove), on_move: None };
    let rows = view("List", vec![given("spacing", number(1.0))]).holds(vec![rows]).with(modifier("grow", vec![]));
    let l10n = Called::BuiltIn { name: "l10n", form: 0 };
    let count = call(Type::Int, Called::Function(left), vec![read(page, found)]);
    let hide = view("Toggle", vec![bound("on", hides_done)])
        .holds(vec![View::BuiltIn(view("Text", vec![given("text", text("Hide what is done"))]))]);
    let bar = view("HStack", vec![])
        .holds(vec![
            View::BuiltIn(view("Text", vec![given("text", call(Type::String, l10n, vec![text("TasksLeft"), count]))])),
            View::BuiltIn(view("Spacer", vec![])),
            View::BuiltIn(hide),
        ])
        .with(modifier("padding", vec![given("all", number(16.0))]));
    let stretch = make("HorizontalAlignment", "stretch", vec![]);
    let stack = view("VStack", vec![given("alignment", stretch)]).holds(vec![
        View::Component(composer),
        View::If(when_has(message, read(page, failure), vec![View::BuiltIn(warning)])),
        View::BuiltIn(rows),
        View::BuiltIn(bar),
    ]);
    main.views.push(View::BuiltIn(stack));
    main
}

fn adding(page: &mut Page, add: ExternId, [list, found, draft, failure]: [LocalId; 4]) -> Action {
    let task = local(page, LocalKind::Let, "task", TASK);
    let error = local(page, LocalKind::Given, "error", Type::String);
    let trim = Called::BuiltIn { name: "trim", form: 0 };
    let title = call(Type::String, trim, vec![read(page, draft)]);
    let append = Change::Append(read(page, task));
    let body = Statement::Try {
        body: vec![
            Statement::Await {
                what: Awaited::Extern { function: add, given: vec![Some(read(page, list)), Some(title)] },
                timeout: None,
                into: Some(target(task)),
                place: NOWHERE,
            },
            Statement::Animate {
                curve: expr(Type::Curve, ExprKind::Constant(ConstantId(0))),
                body: vec![Statement::Change { target: target(found), how: append, place: NOWHERE }],
                place: NOWHERE,
            },
            set(draft, text("")),
        ],
        error: Some(error),
        catch: vec![
            set(failure, read(page, error)),
            Statement::Timer {
                kind: TimerKind::After,
                seconds: number(3.0),
                body: vec![set(failure, nil())],
                into: None,
                place: NOWHERE,
            },
        ],
        place: NOWHERE,
    };
    action(vec![], vec![body])
}

fn removing(page: &mut Page, remove: ExternId) -> Action {
    let id = local(page, LocalKind::Given, "id", Type::Int);
    let call = call(Type::Nil, Called::Extern(remove), vec![read(page, id)]);
    action(vec![id], vec![Statement::Call(call)])
}

fn rows(page: &mut Page, events: &Events, shown: LocalId, remove: ExternId) -> For<View> {
    let task = local(page, LocalKind::Item, "task", TASK);
    let index = local(page, LocalKind::Index, "i", Type::Int);
    let place = join(vec![binary(Type::Int, BinaryOp::Add, read(page, index), int(1))]);
    let id = field(read(page, task), "id", Type::Int);
    let row = Use {
        content: vec![View::BuiltIn(
            view("Text", vec![given("text", place)])
                .with(modifier("foreground", vec![given("paint", color("secondary"))])),
        )],
        slots: vec![None],
        modifiers: vec![on("onTap", vec![emit(events.open, vec![id.clone()])])],
        heard: vec![heard(events.remove, removing(page, remove))],
        ..used(ROW, vec![Some(Value::Expr(read(page, task)))])
    };
    For {
        item: task,
        index: Some(index),
        list: read(page, shown),
        key: Some(id),
        body: vec![View::Component(row)],
        place: NOWHERE,
    }
}

fn composer(page: &mut Page, events: &Events) -> Component {
    let draft = local(page, LocalKind::Binding, "draft", Type::String);
    let is_empty = Called::BuiltIn { name: "isEmpty", form: 0 };
    let is_empty = call(Type::Bool, is_empty, vec![read(page, draft)]);
    let field = view("TextField", vec![bound("text", draft), given("placeholder", text("New task"))])
        .with(on("onSubmit", vec![emit(events.add, vec![])]))
        .with(modifier("grow", vec![]));
    let button = view("Button", vec![given("title", text("Add"))])
        .with(on("onTap", vec![emit(events.add, vec![])]))
        .with(modifier("disabled", vec![given("condition", is_empty)]));
    let stack = view("HStack", vec![given("spacing", number(8.0))])
        .holds(vec![View::BuiltIn(field), View::BuiltIn(button)])
        .with(modifier("padding", vec![given("h", number(16.0)), given("v", number(8.0))]));
    let mut composer = component("Composer", &[draft]);
    composer.events.push(events.add);
    composer.sends.push(events.add);
    composer.views.push(View::BuiltIn(stack));
    composer
}

fn row(page: &mut Page, events: &Events) -> Component {
    let task = local(page, LocalKind::Parameter, "task", TASK);
    let part = local(page, LocalKind::Let, "part", Type::Number);
    let note = local(page, LocalKind::Let, "note", Type::String);
    let of_task = |page: &Page, name: &str, ty| field(read(page, task), name, ty);
    let square = || modifier("frame", vec![given("width", number(16.0)), given("height", number(16.0))]);

    let circle = view("Circle", vec![])
        .with(modifier("stroke", vec![given("paint", color("outline")), given("width", number(2.0))]))
        .with(square());
    let progress = view("Progress", vec![given("value", read(page, part))])
        .with(modifier("frame", vec![given("width", number(16.0))]));
    let check = view("Image", vec![given("name", app(AppName::Image, "check"))]).with(square());
    let case = |case: &str, holds, view| Case {
        patterns: vec![Pattern { case: case.into(), holds }],
        body: vec![View::BuiltIn(view)],
    };
    let step = Switch {
        value: of_task(page, "step", STEP),
        cases: vec![case("open", None, circle), case("running", Some(part), progress), case("done", None, check)],
        otherwise: None,
        place: NOWHERE,
    };
    let title = view("Text", vec![given("text", of_task(page, "title", Type::String))])
        .with(modifier("lineLimit", vec![given("n", int(1))]))
        .with(modifier("foreground", vec![given("paint", color("text"))]));
    let below = view("Text", vec![given("text", read(page, note))])
        .with(modifier("foreground", vec![given("paint", color("secondary"))]));
    let has_note = when_has(note, of_task(page, "note", Type::optional(Type::String)), vec![View::BuiltIn(below)]);
    let texts = view("VStack", vec![given("spacing", number(2.0))])
        .holds(vec![View::BuiltIn(title), View::If(has_note)])
        .with(modifier("grow", vec![]));
    let remove = view("Button", vec![given("title", text("Remove"))])
        .with(on("onTap", vec![emit(events.remove, vec![of_task(page, "id", Type::Int)])]));
    let stack = view("HStack", vec![given("spacing", number(12.0))])
        .holds(vec![
            View::Switch(step),
            View::BuiltIn(texts),
            View::Content(NOWHERE),
            View::Slot { slot: 0, given: vec![], otherwise: vec![View::BuiltIn(remove)], place: NOWHERE },
        ])
        .with(modifier("padding", vec![given("h", number(16.0)), given("v", number(8.0))]))
        .with(modifier("background", vec![given("paint", color("card")), given("hover", color("cardHover"))]));
    let mut row = component("Row", &[task]);
    row.events.push(events.remove);
    row.sends.push(events.remove);
    row.slots.push(Slot { name: "trailing".into(), gives: vec![], needed: false });
    row.views.push(View::BuiltIn(stack));
    row
}
