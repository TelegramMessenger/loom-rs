use loom_compiler::next::checked::*;

use super::build::*;

pub fn page() -> Page {
    let mut page = super::build::page();
    let save = external(&mut page, CodeKind::Action, "save", &[("count", Type::Int)], None);
    let title = local(&mut page, LocalKind::Parameter, "title", Type::String);
    let step = local(&mut page, LocalKind::Parameter, "step", Type::Int);
    let count = local(&mut page, LocalKind::State, "count", Type::Int);
    let count_now = read(&page, count);

    let shown = join(vec![read(&page, title), text(": "), count_now.clone()]);
    let adding = vec![
        set(count, binary(Type::Int, BinaryOp::Add, count_now.clone(), read(&page, step))),
        Statement::Call(call(Type::Nil, Called::Extern(save), vec![count_now])),
    ];
    let button = view("Button", vec![given("title", shown)])
        .with(on("onTap", adding))
        .with(modifier("padding", vec![given("all", number(24.0))]));

    let mut counter = component("Counter", &[title, step]);
    counter.parameters[1].default = Some(int(1));
    counter.states.push(State { local: count, first: int(0), source: None });
    counter.views.push(View::BuiltIn(button));
    page.components.push(counter);
    page
}
