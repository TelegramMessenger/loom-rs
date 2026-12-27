use loom_compiler::next::checked::*;
use loom_page::{NodeKind, PropKey, PropValue};

use crate::build::*;
use crate::new;
use crate::shown::Shown;

fn padding(name: &'static str, n: f64) -> Modifier {
    modifier("padding", vec![given(name, number(n))])
}

fn shown_by(views: Vec<View>, modifiers: Vec<Modifier>) -> loom_page::Document {
    let mut page = page();
    let mut tag = component("Tag", &[]);
    tag.views = views;
    let mut main = component("Main", &[]);
    main.views.push(View::Component(Use { modifiers, ..used(ComponentId(1), vec![]) }));
    page.components = vec![main, tag];
    new(&page)
}

fn props(document: &loom_page::Document, kind: NodeKind) -> Vec<(PropKey, String)> {
    let node = document.nodes.iter().find(|node| node.kind == kind).unwrap();
    let mut props: Vec<_> = node
        .props
        .iter()
        .filter(|prop| !matches!(prop.key, PropKey::Text | PropKey::Spacing | PropKey::Align))
        .map(|prop| {
            let value = match &prop.value {
                PropValue::Constant(value) => value.text().to_string(),
                other => format!("{other:?}"),
            };
            (prop.key, value)
        })
        .collect();
    props.sort_by_key(|(key, _)| format!("{key:?}"));
    props
}

fn word(title: &str) -> BuiltIn {
    view("Text", vec![given("text", text(title))])
}

#[test]
fn the_page_overrides_a_component_one_property_at_a_time() {
    let tag = word("tag")
        .with(padding("all", 4.0))
        .with(modifier("background", vec![given("paint", color("card")), given("hover", color("cardHover"))]));
    let over = vec![padding("h", 10.0), modifier("background", vec![given("paint", color("accent"))])];
    let document = shown_by(vec![View::BuiltIn(tag)], over);
    assert_eq!(
        props(&document, NodeKind::Text),
        [
            (PropKey::Background, "accent".to_owned()),
            (PropKey::HoverColor, "cardHover".into()),
            (PropKey::Padding, "4".into()),
            (PropKey::PaddingH, "10".into()),
        ]
    );
}

#[test]
fn a_wider_property_of_the_page_removes_the_narrower_ones() {
    let tag = word("tag").with(padding("leading", 4.0)).with(padding("top", 3.0));
    let document = shown_by(vec![View::BuiltIn(tag)], vec![padding("h", 10.0)]);
    let expected = [(PropKey::PaddingH, "10".to_owned()), (PropKey::PaddingTop, "3".into())];
    assert_eq!(props(&document, NodeKind::Text), expected);
}

#[test]
fn a_modifier_goes_to_the_view_of_each_branch() {
    let branch =
        If { otherwise: vec![View::BuiltIn(word("no"))], ..when(is_unknown(), vec![View::BuiltIn(word("yes"))]) };
    let document = shown_by(vec![View::If(branch)], vec![padding("all", 9.0)]);
    let texts: Vec<_> = document.nodes.iter().filter(|node| node.kind == NodeKind::Text).collect();
    assert_eq!(texts.len(), 2);
    for text in texts {
        assert!(text.prop(PropKey::Padding).is_some());
    }
}

fn is_unknown() -> Expr {
    let is_empty = Called::BuiltIn { name: "isEmpty", form: 0 };
    call(Type::Bool, is_empty, vec![expr(Type::String, ExprKind::App { kind: AppName::String, name: "Name".into() })])
}

#[test]
fn a_component_of_several_views_takes_a_modifier_as_one() {
    let views = vec![View::BuiltIn(word("one")), View::BuiltIn(word("two"))];
    let document = shown_by(views, vec![padding("all", 9.0)]);
    let expected = [(PropKey::Justify, "start".to_owned()), (PropKey::Padding, "9".into())];
    assert_eq!(props(&document, NodeKind::Vstack), expected);
}

#[test]
fn the_page_s_tap_replaces_the_component_s() {
    let mut page = page();
    let save = external(&mut page, CodeKind::Action, "save", &[("n", Type::Int)], None);
    let saves = |n| vec![Statement::Call(call(Type::Nil, Called::Extern(save), vec![int(n)]))];
    let mut tag = component("Tag", &[]);
    tag.views.push(View::BuiltIn(word("tag").with(on("onTap", saves(1)))));
    let mut main = component("Main", &[]);
    main.views.push(View::Component(used(ComponentId(1), vec![])));
    let over = vec![on("onTap", saves(2))];
    main.views.push(View::Component(Use { modifiers: over, ..used(ComponentId(2), vec![]) }));
    let mut other = component("Other", &[]);
    other.views.push(View::BuiltIn(word("other").with(on("onTap", saves(1)))));
    page.components = vec![main, tag, other];
    let mut page = Shown::open(new(&page), &[]);
    page.click("tag");
    page.click("other");
    assert_eq!(page.did(), "save[Int(1)]\nsave[Int(2)]\n");
}

#[test]
fn the_page_s_app_modifier_replaces_the_component_s() {
    let mut page = page();
    let ripple = external(&mut page, CodeKind::Modifier, "ripple", &[("n", Type::Int)], None);
    let with = |n| Modifier::Extern { modifier: ripple, given: vec![Some(int(n))], place: NOWHERE };
    let mut tag = component("Tag", &[]);
    tag.views.push(View::BuiltIn(word("tag").with(with(1))));
    let mut main = component("Main", &[]);
    main.views.push(View::Component(Use { modifiers: vec![with(2)], ..used(ComponentId(1), vec![]) }));
    page.components = vec![main, tag];
    let document = new(&page);
    let set = props(&document, NodeKind::Text);
    assert_eq!(set.len(), 1);
    assert!(set[0].1.contains('2'), "{set:?}");
}

#[test]
fn a_page_with_names_above_its_view_looks_as_one_without() {
    let shown = |is_named: bool, how: usize| {
        let mut page = page();
        let count = local(&mut page, LocalKind::State, "count", Type::Int);
        let named = local(&mut page, LocalKind::Let, "named", Type::Int);
        let sum = binary(Type::Int, BinaryOp::Add, read(&page, count), int(1));
        let mut main = component("Main", &[]);
        main.states.push(State { local: count, first: int(1), source: None });
        let value = if is_named { read(&page, named) } else { sum.clone() };
        main.lets.extend(is_named.then_some(Let { local: named, value: sum }));
        let text = || View::BuiltIn(view("Text", vec![given("text", join(vec![value.clone()]))]));
        let mut stack = view("VStack", vec![given("alignment", make("HorizontalAlignment", "center", vec![]))]);
        stack = stack.holds(vec![text(), text(), View::BuiltIn(word("A longer one"))]);
        for modifier in match how {
            0 => vec![],
            1 => vec![modifier("fillWidth", vec![]), modifier("fillHeight", vec![])],
            2 => vec![modifier("frame", vec![given("width", number(150.0)), given("height", number(90.0))])],
            _ => vec![modifier("frame", vec![given("maxWidth", number(150.0)), given("maxHeight", number(90.0))])],
        } {
            stack = stack.with(modifier);
        }
        main.views.push(View::BuiltIn(stack.with(modifier("background", vec![given("paint", color("card"))]))));
        page.components.push(main);
        let page = Shown::open(new(&page), &[]);
        let told = page.told();
        let frames = told.lines().map(|line| line.split_once("Look").unwrap().0.split_once(' ').unwrap().1.to_owned());
        let frames: Vec<String> = frames.collect();
        (page.place_of("2"), page.place_of("A longer one"), frames)
    };
    for how in 0..4 {
        let (named, plain) = (shown(true, how), shown(false, how));
        assert_eq!((named.0, named.1), (plain.0, plain.1), "{how}");
        assert!(named.2.ends_with(&plain.2), "{how} {:#?}\n{:#?}", named.2, plain.2);
    }
}
