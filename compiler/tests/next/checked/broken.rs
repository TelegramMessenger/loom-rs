use loom_compiler::next::checked::*;
use loom_compiler::next::contract::Contract;
use loom_compiler::next::files::Files;

use super::build::*;
use super::{counter, tasks, valid};

const TASK: Type = Type::Declared(TypeId(0));
const STEP: Type = Type::Declared(TypeId(1));

fn told(page: Page, change: impl FnOnce(&mut Page)) -> Vec<String> {
    let mut page = page;
    change(&mut page);
    valid::mistakes(&page)
}

fn first_stack(page: &mut Page, component: usize) -> &mut BuiltIn {
    let View::BuiltIn(stack) = &mut page.components[component].views[0] else { panic!() };
    stack
}

fn held(view: &mut BuiltIn) -> &mut Vec<View> {
    &mut view.block.as_mut().unwrap().views
}

fn state(page: &Page, name: &str) -> LocalId {
    let states = page.components[0].states.iter().map(|state| state.local);
    states.into_iter().find(|id| page.local(*id).name == name).unwrap()
}

fn done(change: impl FnOnce(&mut Page) -> Vec<Statement>) -> Vec<String> {
    told(tasks::page(), |page| {
        let statements = change(page);
        removing(page).body.extend(statements);
    })
}

fn row(page: &mut Page) -> &mut Use {
    let View::BuiltIn(list) = &mut held(first_stack(page, 0))[2] else { panic!() };
    let View::For { each, .. } = &mut held(list)[0] else { panic!() };
    let View::Component(row) = &mut each.body[0] else { panic!() };
    row
}

fn removing(page: &mut Page) -> &mut Action {
    &mut row(page).heard[0].action
}

fn shown(change: impl FnOnce(&mut Page) -> Expr) -> Vec<String> {
    told(tasks::page(), |page| {
        let text = change(page);
        held(first_stack(page, 0)).push(View::BuiltIn(view("Text", vec![given("text", text)])));
    })
}

pub fn function(page: &mut Page, name: &str, given: &[(&str, Type)], result: Type, body: FunctionBody) -> FunctionId {
    let parameter = |(name, ty): &(&str, Type)| {
        let local = local(page, LocalKind::Parameter, name, ty.clone());
        Parameter { local, default: None }
    };
    let parameters = given.iter().map(parameter).collect();
    let waits = false;
    let (name, of, is_public) = (name.into(), None, false);
    page.functions.push(Function { name, of, is_public, waits, parameters, result, body, place: NOWHERE });
    FunctionId(page.functions.len() as u32 - 1)
}

fn gives(result: Expr) -> FunctionBody {
    FunctionBody::Value { lets: vec![], result }
}

fn change(target: Target, how: Change) -> Statement {
    Statement::Change { target, how, place: NOWHERE }
}

fn field_of(local: LocalId, name: &str) -> Target {
    Target { local, steps: vec![Step::Index(int(0)), Step::Field(name.into())] }
}

fn at(list: Expr, ty: Type) -> Expr {
    expr(ty, ExprKind::Index { of: Box::new(list), at: Box::new(int(0)) })
}

#[test]
fn a_change_fits_what_it_changes() {
    let appended = done(|page| vec![change(target(state(page, "found")), Change::Append(int(1)))]);
    assert_eq!(appended, ["found is int, not Task"]);
    let unknown = done(|page| vec![change(field_of(state(page, "found"), "color"), Change::Set(int(1)))]);
    assert_eq!(unknown, ["found has no such part"]);
    let typed = done(|page| vec![change(field_of(state(page, "found"), "title"), Change::Set(int(1)))]);
    assert_eq!(typed, ["found is int, not string"]);
    let right = done(|page| vec![change(field_of(state(page, "found"), "title"), Change::Set(text("a")))]);
    assert_eq!(right, [""; 0]);
    let no_list = done(|page| vec![change(target(state(page, "draft")), Change::Remove { at: int(0) })]);
    assert_eq!(no_list, ["draft is no list"]);
    let shown = done(|page| vec![set(page.components[0].lets[0].local, nil())]);
    assert_eq!(shown, ["shown can't change", "shown is nil, not [Task]"]);
}

#[test]
fn a_change_does_not_reach_into_a_value_that_may_be_missing() {
    let changed = |steps: fn() -> Vec<Step>, how: Change| {
        told(tasks::page(), |page| {
            let of = Type::dictionary(TASK);
            let kept = local(page, LocalKind::State, "kept", of.clone());
            page.components[0].states.push(State {
                local: kept,
                first: expr(of, ExprKind::Dictionary(vec![])),
                source: None,
            });
            let target = Target { local: kept, steps: steps() };
            removing(page).body.push(change(target, how));
        })
    };
    let whole = changed(|| vec![Step::Key(text("a"))], Change::Set(int(1)));
    assert_eq!(whole, ["kept is int, not Task"]);
    let inside = changed(|| vec![Step::Key(text("a")), Step::Field("title".into())], Change::Set(text("b")));
    assert_eq!(inside, ["a value of kept that may be missing changes"]);
    let appended = told(tasks::page(), |page| {
        let of = Type::dictionary(Type::list(Type::Int));
        let lists = local(page, LocalKind::State, "lists", of.clone());
        let first = expr(of, ExprKind::Dictionary(vec![]));
        page.components[0].states.push(State { local: lists, first, source: None });
        let target = Target { local: lists, steps: vec![Step::Key(text("a"))] };
        removing(page).body.push(change(target, Change::Append(int(1))));
    });
    assert_eq!(appended, ["a list in lists that may be missing changes"]);
}

#[test]
fn a_field_that_does_not_exist_is_not_read() {
    let read = |name: &'static str| {
        shown(move |page| {
            let task = at(read(page, state(page, "found")), TASK);
            field(task, name, Type::String)
        })
    };
    assert_eq!(read("title"), [""; 0]);
    assert_eq!(read("color"), ["the field color of Task has no type"]);
    assert_eq!(read("id"), ["the field id of Task is int, and says string"]);
}

#[test]
fn a_binding_has_exactly_the_type_of_its_parameter() {
    let bound = |ty: Type| {
        told(tasks::page(), |page| {
            let first = if ty == Type::Int { int(0) } else { nil() };
            let count = local(page, LocalKind::State, "count", ty.clone());
            page.components[0].states.push(State { local: count, first, source: None });
            let View::Component(composer) = &mut held(first_stack(page, 0))[0] else { panic!() };
            composer.given[0] = Some(Value::Binding(target(count)));
        })
    };
    assert_eq!(bound(Type::Int), ["draft is $int, not $string"]);
    assert_eq!(bound(Type::optional(Type::String)), ["draft is $string?, not $string"]);
    let missing = told(tasks::page(), |page| {
        let of = Type::dictionary(Type::String);
        let drafts = local(page, LocalKind::State, "drafts", of.clone());
        let first = expr(of, ExprKind::Dictionary(vec![]));
        page.components[0].states.push(State { local: drafts, first, source: None });
        let View::Component(composer) = &mut held(first_stack(page, 0))[0] else { panic!() };
        composer.given[0] = Some(Value::Binding(Target { local: drafts, steps: vec![Step::Key(text("a"))] }));
    });
    assert_eq!(missing, ["draft may be missing"]);
    let value = told(tasks::page(), |page| {
        let View::Component(composer) = &mut held(first_stack(page, 0))[0] else { panic!() };
        composer.given[0] = Some(Value::Expr(text("a")));
    });
    assert_eq!(value, ["draft isn't given as it has to be"]);
}

#[test]
fn a_call_gives_what_is_needed() {
    let left = |given: Vec<Option<Expr>>| {
        shown(|_| join(vec![expr(Type::Int, ExprKind::Call { what: Called::Function(FunctionId(0)), given })]))
    };
    assert_eq!(left(vec![None]), ["left: list isn't given"]);
    assert_eq!(left(vec![]), ["left has other parameters"]);
    assert_eq!(left(vec![Some(int(1))]), ["left: list is int"]);
    let title = |name: &'static str| {
        told(tasks::page(), |page| {
            first_stack(page, 1)
                .modifiers
                .push(modifier("frame", vec![given("width", number(1.0)), given(name, number(2.0))]));
        })
    };
    assert_eq!(title("height"), [""; 0]);
    assert_eq!(title("width"), ["frame: width is there twice"]);
}

#[test]
fn what_waits_is_awaited() {
    let called = done(|page| {
        let given = vec![int(1), text("a")];
        let add = page.externs.iter().position(|external| external.name == "add").unwrap();
        vec![Statement::Call(call(TASK, Called::Extern(ExternId(add as u32)), given))]
    });
    assert_eq!(called, ["tasks.add is no action"]);
    let awaited = done(|_| {
        let what = Awaited::Extern { function: ExternId(2), given: vec![Some(int(1))] };
        vec![Statement::Await { what, timeout: None, into: None, place: NOWHERE }]
    });
    assert_eq!(awaited, ["tasks.remove is no async func"]);
    let silent = told(tasks::page(), |page| {
        let body =
            vec![Statement::Await { what: Awaited::Sleep(number(1.0)), timeout: None, into: None, place: NOWHERE }];
        function(page, "wait", &[], Type::Nil, FunctionBody::Actions(body));
    });
    assert_eq!(silent, ["wait waits, and doesn't say so"]);
}

#[test]
fn a_call_of_something_that_gives_a_value_may_stand_alone() {
    let alone = |kind: CodeKind| {
        told(tasks::page(), |page| {
            let size = external(page, kind, "size", &[], Some(Type::Int));
            let body = vec![Statement::Call(call(Type::Int, Called::Extern(size), vec![]))];
            function(page, "measure", &[], Type::Nil, FunctionBody::Actions(body));
        })
    };
    assert_eq!(alone(CodeKind::Function), [""; 0]);
    assert_eq!(alone(CodeKind::Source), ["size is no action"]);
}

#[test]
fn what_is_waited_for_together_is_the_apps_or_a_sleep() {
    let waits = |all: fn(ExternId, ExternId) -> Awaited, ty: &'static Type| {
        told(tasks::page(), |page| {
            let size = external(page, CodeKind::Async, "size", &[], Some(Type::Int));
            let name = external(page, CodeKind::Async, "name", &[], Some(Type::String));
            let into = local(page, LocalKind::Let, "answer", ty.clone());
            let into = Some(target(into));
            let timeout = Some(nil());
            let body = vec![Statement::Await { what: all(size, name), timeout, into, place: NOWHERE }];
            let id = function(page, "wait", &[], Type::Nil, FunctionBody::Actions(body));
            page.functions[id.0 as usize].waits = true;
        })
    };
    let maybe: &'static Type = Box::leak(Box::new(Type::optional(Type::Int)));
    let several: &'static Type = Box::leak(Box::new(Type::list(Type::optional(Type::Int))));
    fn asked(function: ExternId) -> Awaited {
        Awaited::Extern { function, given: vec![] }
    }
    fn sleep() -> Awaited {
        Awaited::Sleep(number(5.0))
    }
    assert_eq!(waits(|size, _| asked(size), &Type::Int), [""; 0]);
    assert_eq!(waits(|size, _| Awaited::Race(vec![asked(size), sleep()]), maybe), [""; 0]);
    assert_eq!(waits(|size, _| Awaited::All(vec![asked(size), sleep()]), several), [""; 0]);
    let types = waits(|size, name| Awaited::Race(vec![asked(size), asked(name)]), &Type::Int);
    assert!(types.contains(&"what is waited for together gives several types".into()), "{types:?}");
    let nested = |size, _| Awaited::Race(vec![sleep(), Awaited::All(vec![asked(size), asked(size)])]);
    let many = "only two to eight of the app's functions and sleeps are waited for together";
    assert!(waits(nested, maybe).contains(&many.into()));
    assert!(waits(|size, _| Awaited::All(vec![asked(size)]), several).contains(&many.into()));
}

#[test]
fn a_switch_names_every_case_once() {
    let switch = |change: fn(&mut Switch<Vec<View>>)| {
        told(tasks::page(), |page| {
            let View::Switch(switch) = &mut held(first_stack(page, 2))[0] else { panic!() };
            change(switch);
        })
    };
    let renamed = switch(|switch| switch.cases[0].patterns[0].case = "closed".into());
    assert_eq!(renamed, ["there is no case closed", "open is missing in a switch"]);
    assert_eq!(switch(|switch| drop(switch.cases.pop())), ["done is missing in a switch"]);
    assert_eq!(
        switch(|switch| {
            switch.cases.pop();
            switch.otherwise = Some(vec![]);
        }),
        [""; 0]
    );
    let twice = switch(|switch| switch.cases[2].patterns.push(Pattern { case: "open".into(), holds: None }));
    assert_eq!(twice, ["a switch: open is there twice"]);
    let held = switch(|switch| switch.cases[1].patterns[0].case = "done".into());
    assert!(held.contains(&"done gives no part".into()), "{held:?}");
}

#[test]
fn a_function_gives_its_result() {
    let given = |result: Type, body: FunctionBody| {
        told(tasks::page(), |page| {
            function(page, "size", &[], result, body);
        })
    };
    let returns = |value| FunctionBody::Actions(vec![Statement::Return { value, place: NOWHERE }]);
    assert_eq!(given(Type::Int, gives(int(1))), [""; 0]);
    assert_eq!(given(Type::Int, gives(text("a"))), ["the result is string, not int"]);
    assert_eq!(given(Type::Int, returns(Some(text("a")))), ["the result is string, not int"]);
    assert_eq!(given(Type::Int, returns(None)), ["a return with a value too many, or without one"]);
    assert_eq!(given(Type::Int, FunctionBody::Actions(vec![])), ["size can end without a result"]);
}

#[test]
fn an_operator_takes_two_values_of_its_types() {
    let operated = |ty: Type, op: BinaryOp, a: Expr, b: Expr| {
        told(tasks::page(), move |page| {
            function(page, "operated", &[], ty.clone(), gives(binary(ty, op, a, b)));
        })
    };
    let widened = expr(Type::Number, ExprKind::Widen(Box::new(int(1))));
    assert_eq!(operated(Type::Bool, BinaryOp::And, int(1), text("a")), ["int And string has no type"]);
    assert_eq!(operated(Type::Number, BinaryOp::Add, int(1), number(0.5)), ["int Add number has no type"]);
    assert_eq!(operated(Type::Number, BinaryOp::Add, widened, number(0.5)), [""; 0]);
    let max = |given: Vec<Expr>| {
        told(tasks::page(), move |page| {
            let max = Called::BuiltIn { name: "max", form: 1 };
            function(page, "largest", &[], Type::Number, gives(call(Type::Number, max, given)));
        })
    };
    assert_eq!(max(vec![int(1), number(0.5)]), ["max: values is int, not number"]);
    assert_eq!(max(vec![number(1.0), number(0.5)]), [""; 0]);
}

#[test]
fn a_local_is_used_only_where_it_is_known() {
    let used = shown(|page| {
        let note = page.locals.iter().position(|local| local.name == "note").unwrap();
        read(page, LocalId(note as u32))
    });
    assert_eq!(used, ["note isn't known here"]);
    let early = told(tasks::page(), |page| {
        let shown = page.components[0].lets[0].local;
        page.components[0].states[0].first = read(page, shown);
    });
    assert_eq!(early, ["shown isn't known here"]);
    let twice = told(tasks::page(), |page| {
        let one = page.components[0].lets[0].clone();
        page.components[0].lets.push(one);
    });
    assert_eq!(twice, ["task is declared twice", "shown is declared twice"]);
}

#[test]
fn a_function_inside_a_component_reads_its_states() {
    let inside = |of: Option<ComponentId>| {
        told(tasks::page(), |page| {
            let draft = state(page, "draft");
            let result = read(page, draft);
            let id = function(page, "title", &[], Type::String, gives(result));
            page.functions[id.0 as usize].of = of;
        })
    };
    assert_eq!(inside(Some(ComponentId(0))), [""; 0]);
    assert_eq!(inside(None), ["draft isn't known here"]);
}

#[test]
fn two_functions_of_the_app_may_share_a_name() {
    let removed = done(|page| {
        let remove = external(page, CodeKind::Action, "photos.remove", &[], None);
        vec![Statement::Call(call(Type::Nil, Called::Extern(remove), vec![]))]
    });
    assert_eq!(removed, [""; 0]);
}

#[test]
fn an_argument_is_one_that_the_table_has() {
    let changed = |change: fn(&mut BuiltIn)| told(counter::page(), |page| change(first_stack(page, 0)));
    let gap = changed(|stack| stack.given[0].name = "gap");
    assert_eq!(gap, ["no form of VStack takes what it is given"]);
    let unknown = changed(|stack| stack.modifiers.push(modifier("glow", vec![given("n", number(1.0))])));
    assert_eq!(unknown, ["VStack takes no glow"]);
    let fill = changed(|stack| stack.modifiers.push(modifier("fill", vec![])));
    assert_eq!(fill, ["VStack takes no fill"]);
    let default = told(counter::page(), |page| {
        page.components[0].parameters[2].default = Some(text("1"));
    });
    assert_eq!(default, ["a default is string, not int"]);
}

#[test]
fn a_type_is_settled() {
    let empty = told(tasks::page(), |page| {
        page.components[0].states[0].first.ty = Type::list(Type::Generic("T".into()));
    });
    assert_eq!(empty, ["an expression is of type [T]", "a state is [T], not [Task]"]);
    let case = done(|page| {
        let step = local(page, LocalKind::Let, "step", STEP);
        vec![Statement::Let(Let { local: step, value: case(&STEP, "running") })]
    });
    assert_eq!(case, ["running isn't written as it is declared"]);
}

fn widened(e: Expr) -> Expr {
    expr(Type::Number, ExprKind::Widen(Box::new(e)))
}

#[test]
fn a_whole_number_from_the_app_goes_where_a_number_is() {
    let from = |source: fn(Expr) -> Expr| {
        told(tasks::page(), |page| {
            let size = external(page, CodeKind::Source, "size", &[], Some(Type::Int));
            let n = local(page, LocalKind::State, "n", Type::Number);
            let source = Some(source(call(Type::Int, Called::Extern(size), vec![])));
            page.components[0].states.push(State { local: n, first: number(0.0), source });
        })
    };
    assert_eq!(from(widened), [""; 0]);
    assert_eq!(from(|size| size), ["a source is int, not number"]);
    assert_eq!(from(|_| number(1.0)), ["a state comes from no source"]);
    let answer = |is_apart: bool| {
        done(|page| {
            let size = external(page, CodeKind::Async, "size", &[], Some(Type::Int));
            let n = local(page, LocalKind::Let, "n", Type::Number);
            let whole = local(page, LocalKind::Let, "n", Type::Int);
            let into = Some(target(if is_apart { whole } else { n }));
            let what = Awaited::Extern { function: size, given: vec![] };
            let mut all = vec![Statement::Await { what, timeout: None, into, place: NOWHERE }];
            if is_apart {
                all.push(Statement::Let(Let { local: n, value: widened(read(page, whole)) }));
            }
            all
        })
    };
    assert_eq!(answer(true), [""; 0]);
    assert_eq!(answer(false), ["n can't keep int"]);
}

#[test]
fn a_component_that_is_only_itself_has_no_view_to_change() {
    let me = |modifiers: Vec<Modifier>| {
        told(tasks::page(), |page| {
            let id = ComponentId(page.components.len() as u32);
            let mut me = component("Me", &[]);
            me.views = vec![View::Component(Use { modifiers, ..used(id, vec![]) })];
            page.components.push(me);
        })
    };
    assert_eq!(me(vec![]), [""; 0]);
    let hidden = me(vec![modifier("hidden", vec![])]);
    assert_eq!(hidden, ["Me has no single view, and takes no modifiers"]);
}

#[test]
fn an_option_is_of_the_type_that_is_chosen() {
    let option = |value: Expr| {
        told(tasks::page(), |page| {
            let draft = state(page, "draft");
            let one = View::BuiltIn(view("Option", vec![given("value", value)]).holds(vec![]));
            let all =
                view("Segments", vec![bound("choice", draft)]).holds(vec![View::If(when(truth(true), vec![one]))]);
            held(first_stack(page, 0)).push(View::BuiltIn(all));
        })
    };
    assert_eq!(option(text("a")), [""; 0]);
    assert_eq!(option(int(1)), ["an Option is int, not string"]);
}

#[test]
fn a_key_is_a_text_a_number_or_a_case() {
    let key = |key: fn(Expr) -> Expr| {
        told(tasks::page(), |page| {
            let item = local(page, LocalKind::Item, "task", TASK);
            let (list, key) = (read(page, state(page, "found")), Some(key(read(page, item))));
            let each = For { item, index: None, list, key, body: vec![], place: NOWHERE };
            held(first_stack(page, 0)).push(View::For { each, on_move: None });
        })
    };
    assert_eq!(key(|task| field(task, "id", Type::Int)), [""; 0]);
    assert_eq!(key(|task| task), ["a key is Task"]);
    assert_eq!(key(|_| truth(true)), ["a key is bool"]);
}

#[test]
fn what_the_page_declares_has_settled_types() {
    let declared = |change: fn(&mut Page)| told(tasks::page(), change);
    let silent = declared(|page| _ = external(page, CodeKind::Source, "size", &[], None));
    assert_eq!(silent, ["size gives nothing"]);
    let generic = declared(|page| {
        external(page, CodeKind::Async, "all", &[], Some(Type::list(Type::Generic("T".into()))));
    });
    assert_eq!(generic, ["all is of type [T]"]);
    assert_eq!(declared(|page| _ = event(page, "gone", &[("id", Type::Wrong)])), ["id is of type ?"]);
    let twice = declared(|page| {
        let hears = Hears::Source(state(page, "found"));
        let handler = Handler { hears, action: action(vec![], vec![]), place: NOWHERE };
        page.components[0].handlers = vec![handler.clone(), handler];
    });
    assert_eq!(twice, ["Tasks hears one thing twice"]);
}

#[test]
fn an_event_is_heard_or_passed_on() {
    let changed = |change: fn(&mut Page)| told(tasks::page(), change);
    let unheard = changed(|page| row(page).heard.clear());
    assert_eq!(unheard, ["Tasks sends remove, and doesn't say so"]);
    let passed = changed(|page| {
        row(page).heard.clear();
        page.components[0].sends.push(EventId(2));
    });
    assert_eq!(passed, [""; 0]);
    let other = changed(|page| row(page).heard[0].event = EventId(0));
    assert_eq!(other, ["Row doesn't send open, or is heard twice", "Tasks sends remove, and doesn't say so"]);
    let twice = changed(|page| {
        let again = Heard { action: action(vec![], vec![]), ..row(page).heard[0].clone() };
        row(page).heard.push(again);
    });
    assert_eq!(twice, ["Row doesn't send remove, or is heard twice"]);
    let same = changed(|page| _ = event(page, "open", &[("id", Type::Int)]));
    assert_eq!(same, ["the event open is there twice"]);
    let one_name = changed(|page| {
        let open = event(page, "open", &[("id", Type::String)]);
        page.components[0].events.push(open);
        page.components[0].sends.push(open);
    });
    assert_eq!(one_name, ["Tasks: onOpen is there twice"]);
    let one_case = changed(|page| {
        let open = event(page, "Open", &[]);
        page.components[0].events.push(open);
        page.components[0].sends.push(open);
    });
    assert_eq!(one_case, ["Tasks: onOpen is there twice"]);
    let never = changed(|page| page.components[0].sends.push(EventId(1)));
    assert_eq!(never, ["Tasks never sends add"]);
    let undeclared = changed(|page| page.components[0].events.clear());
    assert_eq!(undeclared, ["open is sent, and not declared"]);
    let unused = changed(|page| {
        let gone = event(page, "gone", &[]);
        page.components[0].events.push(gone);
        page.components[0].sends.push(gone);
    });
    assert_eq!(unused, [""; 0]);
}

#[test]
fn only_the_page_declares_an_event_that_every_view_has() {
    let declares = |at: usize, name: &'static str| {
        move |page: &mut Page| {
            let id = event(page, name, &[]);
            page.components[at].events.push(id);
            page.components[at].sends.push(id);
            if at != 0 {
                row(page).heard.push(Heard { event: id, action: action(vec![], vec![]), place: NOWHERE });
            }
        }
    };
    for name in ["tap", "menu", "change"] {
        assert_eq!(told(tasks::page(), declares(0, name)), [""; 0]);
        let of_row = told(tasks::page(), declares(2, name));
        assert_eq!(of_row, [format!("Row isn't the page, and declares {name}")]);
        let imported = told(tasks::page(), |page| {
            declares(2, name)(page);
            page.components[2].place.file = 7;
        });
        assert_eq!(imported, [format!("Row declares {name}, and is used here")]);
    }
    assert_eq!(told(tasks::page(), declares(2, "picked")), [""; 0]);
    let mut page = tasks::page();
    declares(0, "tap")(&mut page);
    let contract = Contract::of(&page, &Files::default()).json();
    assert!(contract.contains("\"tap\""), "{contract}");
}

#[test]
fn an_event_link_gives_its_address() {
    let declares = |at: usize, parameters: &'static [(&'static str, Type)]| {
        told(tasks::page(), |page| {
            let id = event(page, "link", parameters);
            page.components[at].events.push(id);
            page.components[at].sends.push(id);
            if at != 0 {
                let names = parameters.iter().map(|(name, ty)| local(page, LocalKind::Given, name, ty.clone()));
                let names = names.collect();
                row(page).heard.push(Heard { event: id, action: action(names, vec![]), place: NOWHERE });
            }
        })
    };
    let other = ["the event link gives a url: string, and nothing else"];
    assert_eq!(declares(0, &[("url", Type::String)]), [""; 0]);
    assert_eq!(declares(0, &[]), other);
    assert_eq!(declares(0, &[("id", Type::String)]), other);
    assert_eq!(declares(0, &[("url", Type::Int)]), other);
    assert_eq!(declares(0, &[("url", Type::String), ("id", Type::Int)]), other);
    assert_eq!(declares(2, &[("url", Type::String)]), ["Row isn't the page, and declares link"]);
}

#[test]
fn the_time_is_a_value_only_where_it_is_asked_once() {
    let now = |form: usize| call(Type::Date, Called::BuiltIn { name: "time.now", form }, vec![]);
    let (every, once) = (|| now(0), || now(1));
    let kept = |first: Expr, source: Option<Expr>| {
        told(tasks::page(), |page| {
            let now = local(page, LocalKind::State, "now", Type::Date);
            page.components[0].states.push(State { local: now, first, source });
        })
    };
    assert_eq!(kept(once(), Some(every())), [""; 0]);
    assert_eq!(kept(every(), None), ["there is no time.now of form 0 here"]);
    assert_eq!(kept(once(), Some(once())), ["there is no time.now of form 1 here"]);

    let in_an_action = told(tasks::page(), |page| {
        let at = local(page, LocalKind::Let, "at", Type::Date);
        let body = vec![Statement::Let(Let { local: at, value: once() }), Statement::Call(once())];
        function(page, "stamp", &[], Type::Nil, FunctionBody::Actions(body));
    });
    assert_eq!(in_an_action, [""; 0]);

    let wrong = ["there is no time.now of form 1 here"];
    let in_a_let = told(tasks::page(), |page| {
        let at = local(page, LocalKind::Let, "at", Type::Date);
        page.components[0].lets.push(Let { local: at, value: once() });
    });
    assert_eq!(in_a_let, wrong);
    let in_a_function = told(tasks::page(), |page| {
        let body = FunctionBody::Value { lets: vec![], result: once() };
        function(page, "moment", &[], Type::Date, body);
    });
    assert_eq!(in_a_function, wrong);
    let in_a_default = told(tasks::page(), |page| {
        let since = local(page, LocalKind::Parameter, "since", Type::Date);
        page.components[0].parameters.push(Parameter { local: since, default: Some(once()) });
    });
    assert_eq!(in_a_default, wrong);
}

#[test]
fn a_first_value_reads_the_states_before_it() {
    let first = |of: &'static str| {
        told(tasks::page(), |page| {
            let draft = state(page, of);
            let copy = local(page, LocalKind::State, "copy", Type::String);
            let first = read(page, draft);
            page.components[0].states.insert(2, State { local: copy, first, source: None });
        })
    };
    assert_eq!(first("draft"), [""; 0]);
    assert_eq!(first("failure"), ["failure isn't known here", "a state is string?, not string"]);
    let sourced = told(tasks::page(), |page| {
        let found = state(page, "found");
        let ty = page.local(found).ty.clone();
        let copy = local(page, LocalKind::State, "copy", ty);
        let first = read(page, found);
        page.components[0].states.push(State { local: copy, first, source: None });
    });
    assert_eq!(sourced, ["found isn't known here"]);
    let through = |of: &'static str| {
        told(tasks::page(), |page| {
            let of = state(page, of);
            let ty = page.local(of).ty.clone();
            let result = read(page, of);
            let id = FunctionId(page.functions.len() as u32);
            page.functions.push(Function {
                of: Some(ComponentId(0)),
                name: "same".into(),
                parameters: Vec::new(),
                result: ty.clone(),
                body: FunctionBody::Value { lets: Vec::new(), result },
                ..page.functions[0].clone()
            });
            let copy = local(page, LocalKind::State, "copy", ty.clone());
            let first = call(ty, Called::Function(id), vec![]);
            page.components[0].states.push(State { local: copy, first, source: None });
        })
    };
    assert_eq!(through("draft"), [""; 0]);
    assert_eq!(through("found"), ["found isn't known here"]);
}

#[test]
fn a_change_names_both_values_or_none() {
    let hears = |count: usize| {
        told(tasks::page(), |page| {
            let found = state(page, "found");
            let names = (0..count).map(|_| local(page, LocalKind::Given, "value", Type::list(TASK))).collect();
            let handler = Handler { hears: Hears::Source(found), action: action(names, vec![]), place: NOWHERE };
            page.components[0].handlers.push(handler);
        })
    };
    assert_eq!((hears(0), hears(2)), (vec![], vec![]));
    assert_eq!(hears(1), ["a change of found names one of its two values"]);
}

#[test]
fn a_dragged_row_is_told_by_its_key() {
    let moved = |ty: Type| {
        told(tasks::page(), |page| {
            let e = local(page, LocalKind::Given, "e", ty);
            let View::BuiltIn(list) = &mut held(first_stack(page, 0))[2] else { panic!() };
            let View::For { on_move, .. } = &mut held(list)[0] else { panic!() };
            *on_move = Some(action(vec![e], vec![]));
        })
    };
    assert_eq!(moved(Type::BuiltInOf("Move", Box::new(Type::Int))), [""; 0]);
    assert_eq!(moved(Type::BuiltInOf("Move", Box::new(Type::String))), ["onMove gives no e: Move<string>"]);
}

#[test]
fn the_app_and_its_own_page_call_a_public_function() {
    let public = |result: Type, of: u32, is_called: bool| {
        told(tasks::page(), |page| {
            let body = if result == Type::Nil { FunctionBody::Actions(vec![]) } else { gives(int(1)) };
            let search = function(page, "search", &[], result, body);
            let function = &mut page.functions[search.0 as usize];
            (function.of, function.is_public) = (Some(ComponentId(of)), true);
            if is_called {
                removing(page).body.push(Statement::Call(call(Type::Nil, Called::Function(search), vec![])));
            }
        })
    };
    let beside = |event_name: &str| {
        told(tasks::page(), |page| {
            let sent = event(page, event_name, &[]);
            page.components[0].events.push(sent);
            page.components[0].sends.push(sent);
            removing(page).body.push(emit(sent, vec![]));
            let search = function(page, "search", &[], Type::Nil, FunctionBody::Actions(vec![]));
            let function = &mut page.functions[search.0 as usize];
            (function.of, function.is_public) = (Some(ComponentId(0)), true);
        })
    };
    assert_eq!(public(Type::Nil, 0, false), [""; 0]);
    assert_eq!(public(Type::Nil, 1, false), ["the app can't call search"]);
    assert_eq!(public(Type::Int, 0, false), ["the app can't call search"]);
    assert_eq!(public(Type::Nil, 0, true), [""; 0]);
    assert_eq!(public(Type::Nil, 1, true), ["search belongs to another component", "the app can't call search"]);
    assert_eq!(beside("searched"), [""; 0]);
    assert_eq!(beside("search"), ["the page sends search, and the app calls it"]);
}

#[test]
fn the_app_can_give_what_a_public_function_takes() {
    let takes = |kind: LocalKind, ty: Type| {
        told(tasks::page(), |page| {
            let given = local(page, kind, "given", ty);
            let search = function(page, "search", &[], Type::Nil, FunctionBody::Actions(vec![]));
            let function = &mut page.functions[search.0 as usize];
            (function.of, function.is_public) = (Some(ComponentId(0)), true);
            function.parameters.push(Parameter { local: given, default: None });
        })
    };
    assert_eq!(takes(LocalKind::Parameter, Type::list(TASK)), [""; 0]);
    let refused = ["the app can't give given"];
    assert_eq!(takes(LocalKind::Binding, Type::String), refused);
    assert_eq!(takes(LocalKind::Parameter, Type::list(Type::Generic("T".into()))), refused);
    let function = Type::Function(vec![Type::Int], Box::new(Type::Int));
    assert_eq!(takes(LocalKind::Parameter, Type::optional(function)), refused);
}

#[test]
fn a_page_has_each_function_once_and_no_slot_that_has_to_be_filled() {
    let twice = |second: Option<ComponentId>| {
        told(tasks::page(), |page| {
            for of in [None, second] {
                let id = function(page, "one", &[], Type::Int, gives(int(1)));
                page.functions[id.0 as usize].of = of;
            }
        })
    };
    assert_eq!(twice(None), ["the function one is there twice"]);
    assert_eq!(twice(Some(ComponentId(0))), [""; 0]);
    let slot = |needed: bool| {
        told(tasks::page(), |page| {
            page.components[0].slots.push(Slot { name: "side".into(), gives: vec![], needed });
        })
    };
    assert_eq!((slot(false), slot(true)), (vec![], vec!["nobody fills side of the page".to_owned()]));
}

#[test]
fn a_source_reads_what_is_worked_out() {
    let told = told(tasks::page(), |page| {
        let size = external(page, CodeKind::Source, "size", &[("of", Type::String)], Some(Type::Int));
        let shown = local(page, LocalKind::Let, "shown", Type::String);
        let sized = local(page, LocalKind::State, "sized", Type::Int);
        let source = Some(call(Type::Int, Called::Extern(size), vec![read(page, shown)]));
        let value = read(page, state(page, "draft"));
        page.components[0].lets.push(Let { local: shown, value });
        page.components[0].states.push(State { local: sized, first: int(0), source });
    });
    assert_eq!(told, [""; 0]);
}

#[test]
fn a_view_has_each_property_once() {
    let modified = |all: Vec<Modifier>| {
        told(tasks::page(), |page| {
            let text = BuiltIn { modifiers: all, ..view("Text", vec![given("text", text("a"))]) };
            held(first_stack(page, 0)).push(View::BuiltIn(text));
        })
    };
    let padding = |side: &'static str| modifier("padding", vec![given(side, number(8.0))]);
    assert_eq!(modified(vec![padding("top"), padding("h")]), [""; 0]);
    assert_eq!(modified(vec![padding("all"), padding("top")]), ["Text has padding top twice"]);
    let moves = |kind: &'static str| {
        let curve = make("curve", "spring", vec![]);
        modifier("animation", vec![given("curve", curve), given("for", make("AnimationKind", kind, vec![]))])
    };
    assert_eq!(modified(vec![moves("color"), moves("all")]), [""; 0]);
    assert_eq!(modified(vec![moves("color"), moves("color")]), ["Text has animation twice"]);
    let key = || Modifier::On {
        name: "onKey",
        given: vec![given("key", text("Mod+F"))],
        action: action(vec![], vec![]),
        place: NOWHERE,
    };
    assert_eq!(modified(vec![key(), key()]), [""; 0]);
    assert_eq!(modified(vec![on("onTap", vec![]), on("onTap", vec![])]), ["Text has onTap twice"]);
}

#[test]
fn a_page_keeps_the_forms_that_work() {
    let page = |shown: fn(&mut Page) -> BuiltIn| {
        told(tasks::page(), |page| {
            let shown = View::BuiltIn(shown(page));
            held(first_stack(page, 0)).push(shown);
        })
    };
    fn kept(page: &mut Page, name: &str, first: Expr) -> LocalId {
        let id = local(page, LocalKind::State, name, first.ty.clone());
        page.components[0].states.push(State { local: id, first, source: None });
        id
    }
    let scrolls = page(|page| {
        let at = kept(page, "at", number(0.0));
        let block = Some(Block { names: vec![], views: vec![] });
        let curve = make("curve", "easeOut", vec![]);
        let modifiers = vec![modifier("contentAnimation", vec![given("curve", curve)])];
        BuiltIn { block, modifiers, ..view("ScrollView", vec![bound("offset", at)]) }
    });
    assert_eq!(scrolls, [""; 0]);
    let written = page(|_| BuiltIn {
        block: Some(Block { names: vec![], views: vec![] }),
        ..view("ScrollView", vec![given("offset", number(0.0))])
    });
    assert_eq!(written, ["ScrollView: offset is a $ that it can't be, or isn't one"]);
    let pages = page(|page| {
        let shown = kept(page, "shown", text("first"));
        let (now, last) = (local(page, LocalKind::Given, "now", Type::String), kept(page, "last", text("")));
        let body = vec![set(last, read(page, now))];
        let changed = Modifier::On { name: "onChange", given: vec![], action: action(vec![now], body), place: NOWHERE };
        let block = Some(Block { names: vec![], views: vec![] });
        BuiltIn { block, modifiers: vec![changed], ..view("Pager", vec![bound("page", shown)]) }
    });
    assert_eq!(pages, [""; 0]);
    let pushed = |edge: &'static str| {
        let edge = given("edge", make("PushEdge", edge, vec![]));
        vec![modifier("textTransition", vec![given("kind", make("TextTransition", "push", vec![edge]))])]
    };
    let turned = |modifiers: Vec<Modifier>| {
        told(tasks::page(), |page| {
            let shown = BuiltIn { modifiers, ..view("Text", vec![given("text", text("a"))]) };
            held(first_stack(page, 0)).push(View::BuiltIn(shown));
        })
    };
    assert_eq!(turned(pushed("top")), [""; 0]);
    assert!(!turned(pushed("leading")).is_empty());
}

#[test]
fn a_component_used_in_both_branches_again_and_again_is_looked_at_once() {
    let chain = |last: Vec<View>| {
        told(tasks::page(), |page| {
            let start = page.components.len() as u32;
            for i in 0..40 {
                let next = || vec![View::Component(used(ComponentId(start + i + 1), vec![]))];
                let branch = If { otherwise: next(), ..when(truth(true), next()) };
                let views = vec![View::If(branch)];
                page.components.push(Component { views, ..component(&format!("A{i}"), &[]) });
            }
            page.components.push(Component { views: last.clone(), ..component("A40", &[]) });
            let first = Use { modifiers: vec![modifier("bold", vec![])], ..used(ComponentId(start), vec![]) };
            held(first_stack(page, 0)).push(View::Component(first));
        })
    };
    let shown = |name: &'static str| View::BuiltIn(view(name, vec![]));
    assert_eq!(chain(vec![View::BuiltIn(view("Text", vec![given("text", text("a"))]))]), [""; 0]);
    assert_eq!(chain(vec![shown("Spinner")]), ["Spinner takes no bold"]);
    assert_eq!(chain(vec![shown("Spinner"), shown("Spinner")]), ["A0 has no single view, and takes no modifiers"]);
}

#[test]
fn a_block_gets_one_type_from_the_views_of_every_branch() {
    let heard = |has_name: bool, views: [&'static str; 2]| {
        told(tasks::page(), |page| {
            let on = local(page, LocalKind::Binding, "on", Type::Bool);
            let words = local(page, LocalKind::Binding, "words", Type::String);
            let is_on = local(page, LocalKind::State, "isOn", Type::Bool);
            let written = local(page, LocalKind::State, "written", Type::String);
            page.components[0].states.extend([
                State { local: is_on, first: truth(false), source: None },
                State { local: written, first: text(""), source: None },
            ]);
            let shown = |name: &'static str| {
                let of = if name == "Toggle" { bound("on", on) } else { bound("text", words) };
                vec![View::BuiltIn(view(name, vec![of]))]
            };
            let branch = If { otherwise: shown(views[1]), ..when(truth(true), shown(views[0])) };
            let either = ComponentId(page.components.len() as u32);
            page.components.push(Component { views: vec![View::If(branch)], ..component("Either", &[on, words]) });
            let names = has_name.then(|| local(page, LocalKind::Given, "now", Type::Bool)).into_iter().collect();
            let action = action(names, vec![]);
            let given = [is_on, written].map(|state| Some(Value::Binding(target(state)))).into();
            let changed = Modifier::On { name: "onChange", given: vec![], action, place: NOWHERE };
            let used = Use { modifiers: vec![changed], ..used(either, given) };
            held(first_stack(page, 0)).push(View::Component(used));
        })
    };
    assert_eq!(heard(true, ["Toggle", "Toggle"]), [""; 0]);
    assert_eq!(heard(false, ["Toggle", "TextField"]), [""; 0]);
    assert_eq!(heard(true, ["Toggle", "TextField"]), ["onChange gives no now: bool"]);
}

#[test]
fn half_a_width_goes_beside_a_written_zero() {
    let pixels = |n: f64| expr(Type::Px, ExprKind::Pixels(n));
    let half = || binary(Type::PxPart, BinaryOp::Div, pixels(3.0), int(2));
    let chosen = choose(truth(true), half(), pixels(0.0));
    assert_eq!(chosen.ty, Type::PxPart);
    let is_wide = binary(Type::Bool, BinaryOp::Gt, chosen, pixels(1.0));
    assert_eq!(shown(|_| choose(is_wide, text("a"), text("b"))), [""; 0]);
}

#[test]
fn a_modifier_fits_the_view_of_every_branch() {
    let shown = |then: Vec<&'static str>, otherwise: Vec<&'static str>| {
        told(tasks::page(), |page| {
            let views = |names: Vec<&'static str>| names.into_iter().map(|name| View::BuiltIn(view(name, vec![])));
            let mut branch = when(truth(true), views(then).collect());
            branch.otherwise = views(otherwise).collect();
            let mut either = component("Either", &[]);
            either.views = vec![View::If(branch)];
            page.components.push(either);
            let fill = modifier("fill", vec![given("paint", color("card"))]);
            let used = Use { modifiers: vec![fill], ..used(ComponentId(3), vec![]) };
            held(first_stack(page, 0)).push(View::Component(used));
        })
    };
    assert_eq!(shown(vec!["Circle"], vec!["Rectangle"]), [""; 0]);
    assert_eq!(shown(vec!["Circle"], vec![]), [""; 0]);
    assert_eq!(shown(vec!["Circle"], vec!["Divider"]), ["Divider takes no fill"]);
    let several = "Either has no single view, and takes no modifiers";
    assert_eq!(shown(vec!["Circle", "Circle"], vec!["Circle"]), [several]);
}
