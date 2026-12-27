use loom_compiler::next::checked::*;

use super::build::*;

pub fn page() -> Page {
    let mut page = super::build::page();
    let save = external(&mut page, CodeKind::Action, "save", &[("count", Type::Int)], None);
    let done = event(&mut page, "done", &[]);

    let title = local(&mut page, LocalKind::Parameter, "title", Type::String);
    let count = local(&mut page, LocalKind::Binding, "count", Type::Int);
    let step = local(&mut page, LocalKind::Parameter, "step", Type::Int);
    let written = local(&mut page, LocalKind::Let, "text", Type::String);
    let count_now = read(&page, count);

    let heading = view("Text", vec![given("text", read(&page, title))])
        .with(modifier("font", vec![given("name", app(AppName::Font, "heading"))]))
        .with(modifier("accessibility", vec![given("role", make("Role", "heading", vec![]))]));
    let is_past = binary(Type::Bool, BinaryOp::Gt, count_now.clone(), int(10));
    let line = view("Text", vec![given("text", read(&page, written))])
        .with(modifier("foreground", vec![given("paint", choose(is_past, color("warning"), color("secondary")))]));
    let adding = vec![
        set(count, binary(Type::Int, BinaryOp::Add, count_now.clone(), read(&page, step))),
        Statement::Call(call(Type::Nil, Called::Extern(save), vec![count_now.clone()])),
    ];
    let add = view("Button", vec![given("title", text("Add"))]).with(on("onTap", adding));
    let finish = view("Button", vec![given("title", text("Done"))]).with(on("onTap", vec![emit(done, vec![])]));
    let is_enough = binary(Type::Bool, BinaryOp::Ge, count_now.clone(), int(10));
    let stack = view(
        "VStack",
        vec![given("spacing", number(12.0)), given("alignment", make("HorizontalAlignment", "center", vec![]))],
    )
    .holds(vec![
        View::BuiltIn(heading),
        View::BuiltIn(line),
        View::BuiltIn(add),
        View::If(when(is_enough, vec![View::BuiltIn(finish)])),
    ])
    .with(modifier("padding", vec![given("all", number(24.0))]));

    let mut counter = component("Counter", &[title, count, step]);
    counter.parameters[2].default = Some(int(1));
    counter.events.push(done);
    counter.sends.push(done);
    counter.lets.push(Let { local: written, value: join(vec![count_now, text(" of 10")]) });
    counter.views.push(View::BuiltIn(stack));
    page.components.push(counter);
    page
}
