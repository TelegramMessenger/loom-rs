use loom_compiler::next::checked::{Value as Value_, *};
use loom_compiler::next::{Options, compile};
use loom_page::{Value, file};

use crate::build::*;
use crate::new;
use crate::shown::Shown;
use crate::told::told;
use crate::written::{document, whole, why_not_whole};

pub fn button(title: &str, body: Vec<Statement>) -> View {
    View::BuiltIn(view("Button", vec![given("title", text(title))]).with(on("onTap", body)))
}

pub fn times(page: &Page, local: LocalId, by: i64) -> Expr {
    binary(Type::Int, BinaryOp::Mul, read(page, local), int(by))
}

pub fn saves(save: ExternId, value: Expr) -> Statement {
    Statement::Call(call(Type::Nil, Called::Extern(save), vec![value]))
}

pub struct Counting {
    pub page: Page,
    pub save: ExternId,
    pub ask: ExternId,
    pub count: LocalId,
    pub main: Component,
}

pub fn counting() -> Counting {
    let mut page = page();
    let save = external(&mut page, CodeKind::Action, "save", &[("count", Type::Int)], None);
    let ask = external(&mut page, CodeKind::Async, "ask", &[], Some(Type::Int));
    let count = local(&mut page, LocalKind::State, "count", Type::Int);
    let mut main = component("Main", &[]);
    main.states.push(State { local: count, first: int(1), source: None });
    Counting { page, save, ask, count, main }
}

impl Counting {
    pub fn opened(self, others: Vec<Component>) -> Shown {
        let Counting { mut page, main, .. } = self;
        page.components.push(main);
        page.components.extend(others);
        Shown::open(new(&page), &[])
    }

    pub fn doubled(&mut self) -> LocalId {
        let doubled = local(&mut self.page, LocalKind::Let, "doubled", Type::Int);
        self.main.lets.push(Let { local: doubled, value: times(&self.page, self.count, 2) });
        doubled
    }
}

#[test]
fn a_let_follows_the_state_that_an_action_changes() {
    for times_shown in 0..3 {
        let mut c = counting();
        let doubled = c.doubled();
        let body = vec![
            saves(c.save, read(&c.page, doubled)),
            set(c.count, int(5)),
            saves(c.save, read(&c.page, doubled)),
            saves(c.save, read(&c.page, c.count)),
        ];
        for _ in 0..times_shown {
            let shown = join(vec![read(&c.page, doubled)]);
            c.main.views.push(View::BuiltIn(view("Text", vec![given("text", shown)])));
        }
        c.main.views.push(button("Go", body));
        let mut page = c.opened(vec![]);
        page.click("Go");
        assert_eq!(page.did(), "save[Int(2)]\nsave[Int(10)]\nsave[Int(5)]\n", "shown {times_shown} times");
        page.click("Go");
        assert_eq!(page.did(), "save[Int(10)]\nsave[Int(10)]\nsave[Int(5)]\n", "shown {times_shown} times");
    }
}

#[test]
fn a_let_follows_a_state_that_changes_while_an_action_waits() {
    let mut c = counting();
    let doubled = c.doubled();
    let answer = local(&mut c.page, LocalKind::Let, "answer", Type::Int);
    let body = vec![
        Statement::Await {
            what: Awaited::Extern { function: c.ask, given: vec![] },
            timeout: None,
            into: Some(target(answer)),
            place: NOWHERE,
        },
        saves(c.save, read(&c.page, doubled)),
        saves(c.save, read(&c.page, answer)),
        saves(c.save, read(&c.page, c.count)),
    ];
    c.main.views.push(button("Go", body));
    c.main.views.push(button("Change", vec![set(c.count, int(7))]));
    let mut page = c.opened(vec![]);
    page.click("Go");
    page.click("Change");
    page.did();
    page.answer(Ok(Value::Int(3)));
    assert_eq!(page.did(), "save[Int(14)]\nsave[Int(3)]\nsave[Int(7)]\n");
}

#[test]
fn an_answer_goes_into_a_state() {
    let mut c = counting();
    let body = vec![
        Statement::Await {
            what: Awaited::Extern { function: c.ask, given: vec![] },
            timeout: None,
            into: Some(target(c.count)),
            place: NOWHERE,
        },
        saves(c.save, times(&c.page, c.count, 10)),
    ];
    c.main.views.push(button("Go", body));
    let mut page = c.opened(vec![]);
    page.click("Go");
    page.answer(Ok(Value::Int(4)));
    assert_eq!(page.did(), "await ask[]\nsave[Int(40)]\n");
}

#[test]
fn a_loop_waits_for_each_item_in_turn() {
    let mut c = counting();
    let item = local(&mut c.page, LocalKind::Item, "n", Type::Int);
    let answer = local(&mut c.page, LocalKind::Let, "answer", Type::Int);
    let list = expr(Type::list(Type::Int), ExprKind::List(vec![int(10), int(20)]));
    let sum = binary(Type::Int, BinaryOp::Add, read(&c.page, item), read(&c.page, answer));
    let each = For {
        item,
        index: None,
        list,
        key: None,
        body: vec![
            Statement::Await {
                what: Awaited::Extern { function: c.ask, given: vec![] },
                timeout: None,
                into: Some(target(answer)),
                place: NOWHERE,
            },
            saves(c.save, sum),
        ],
        place: NOWHERE,
    };
    c.main.views.push(button("Go", vec![Statement::For(each), saves(c.save, int(0))]));
    let mut page = c.opened(vec![]);
    page.click("Go");
    page.answer(Ok(Value::Int(1)));
    page.answer(Ok(Value::Int(2)));
    assert_eq!(page.did(), "await ask[]\nsave[Int(11)]\nawait ask[]\nsave[Int(22)]\nsave[Int(0)]\n");
}

pub fn sender(c: &mut Counting, titles: &[&str]) -> (Component, EventId) {
    let id = local(&mut c.page, LocalKind::Parameter, "id", Type::Int);
    let picked = event(&mut c.page, "picked", &[("id", Type::Int)]);
    let mut sender = component("Sender", &[id]);
    sender.events.push(picked);
    sender.sends.push(picked);
    for title in titles {
        sender.views.push(button(title, vec![emit(picked, vec![read(&c.page, id)])]));
    }
    (sender, picked)
}

#[test]
fn an_event_gives_its_values_as_they_were_sent() {
    let mut c = counting();
    let (sender, picked) = sender(&mut c, &["Pick"]);
    let got = local(&mut c.page, LocalKind::Given, "got", Type::Int);
    let body = vec![set(c.count, int(50)), saves(c.save, read(&c.page, got)), saves(c.save, read(&c.page, c.count))];
    let count = Some(Value_::Expr(read(&c.page, c.count)));
    let used = Use { heard: vec![heard(picked, action(vec![got], body))], ..used(ComponentId(1), vec![count]) };
    c.main.views.push(View::Component(used));
    let mut page = c.opened(vec![sender]);
    page.click("Pick");
    assert_eq!(page.did(), "save[Int(1)]\nsave[Int(50)]\n");
}

#[test]
fn an_event_that_nobody_hears_goes_up_to_the_app() {
    let mut c = counting();
    let (sender, _) = sender(&mut c, &["Pick"]);
    let mut middle = component("Middle", &[]);
    middle.views.push(View::Component(used(ComponentId(1), vec![Some(Value_::Expr(int(8)))])));
    c.main.views.push(View::Component(used(ComponentId(2), vec![])));
    let mut page = c.opened(vec![sender, middle]);
    page.click("Pick");
    assert_eq!(page.did(), "emit picked[Int(8)]\n");
}

#[test]
fn an_exclusive_action_runs_once_whichever_view_sends_its_event() {
    let mut c = counting();
    let (sender, picked) = sender(&mut c, &["One", "Two"]);
    let got = local(&mut c.page, LocalKind::Given, "got", Type::Int);
    let waits = Statement::Await {
        what: Awaited::Extern { function: c.ask, given: vec![] },
        timeout: None,
        into: None,
        place: NOWHERE,
    };
    let body = vec![waits, saves(c.save, read(&c.page, got))];
    let waiting = Action { overlap: Overlap::Exclusive, ..action(vec![got], body) };
    let count = Some(Value_::Expr(read(&c.page, c.count)));
    let used = Use { heard: vec![heard(picked, waiting)], ..used(ComponentId(1), vec![count]) };
    c.main.views.push(View::Component(used));
    let mut page = c.opened(vec![sender]);
    page.click("One");
    page.click("Two");
    page.click("One");
    assert_eq!(page.did(), "await ask[]\n");
    page.answer(Ok(Value::Null));
    assert_eq!(page.did(), "save[Int(1)]\n");
    page.click("Two");
    assert_eq!(page.did(), "await ask[]\n");
}

#[test]
fn a_let_follows_the_change_of_the_control_whose_block_reads_it() {
    let controls = [
        ("Toggle($on)", "onChange"),
        ("Toggle($on)", "onTap"),
        ("Toggle($pair.on)", "onChange"),
        ("Toggle($pair.on)", "onTap"),
        ("CheckBox($on)", "onChange"),
        ("RadioButton($on, option: true)", "onChange"),
    ];
    for (control, heard) in controls {
        for (body, exclusive) in
            [("save(s)", ""), ("save(s)", "(exclusive: true)"), ("await sleep(0.1); save(s)", ""), ("save(t - 1)", "")]
        {
            for shown in 0..3 {
                let texts = "Text(\"\\(s) \\(t)\") ".repeat(shown);
                let page = format!(
                    "type Pair {{ on: bool }}
                    component Main {{
                        state on = false
                        state pair = Pair(on: false)
                        let s = on || pair.on ? 5 : 6
                        let t = s + 1
                        VStack {{ {texts} {control}.id(\"it\").{heard}{exclusive} {{ {body} }} }}
                    }}"
                );
                let mut page = whole(&page);
                page.change(0, Value::Bool(true));
                page.wait(0.2);
                assert_eq!(page.did(), "save[Int(5)]\n", "{control}.{heard}{exclusive} {{ {body} }} {shown}");
            }
        }
    }
}

#[test]
fn an_event_and_a_function_that_the_app_calls_cant_share_a_name() {
    let page = "component Main { event go(n: int) state n = 0 public func go(by: int) { n += by } Button(\"Go\").onTap { emit go(5) } }";
    let why = why_not_whole(page);
    assert!(why.contains("An event and a `public func` can't both be called `go`"), "{why}");
}

#[test]
fn a_row_s_item_stays_as_it_was_drawn_and_so_does_a_let_of_it() {
    for shown in 0..3 {
        let texts = "Text(\"\\(s) \\(t)\") ".repeat(shown);
        let page = format!(
            "type Item {{ id: int, on: bool }}
            component Main {{
                state items = [Item(id: 1, on: false), Item(id: 2, on: false)]
                VStack {{
                    for item, at in items key item.id {{
                        let s = item.on ? 5 : 6
                        let t = items[at].on ? 7 : 8
                        HStack {{ {texts} Toggle($items[at].on).onChange {{ now => save(s); save(item.on ? 1 : 0); save(t) }} }}
                    }}
                }}
            }}"
        );
        let mut page = whole(&page);
        page.change(1, Value::Bool(true));
        assert_eq!(page.did(), "save[Int(6)]\nsave[Double(0.0)]\nsave[Int(7)]\n", "{shown}");
    }
}

#[test]
fn a_long_chain_of_lets_is_refused_and_not_worked_at_for_ever() {
    let lets: String = (1..40).map(|n| format!("let z{n} = z{}.map(x => x + 1) + z{0}\n", n - 1)).collect();
    for button in ["Text(\"a\").onTap { save(z39.count()) }", "Toggle($on).onChange { save(z39.count()) }"] {
        let page = format!(
            "component Row(all: [int]) {{ state on = false let z0 = all\n{lets} {button} }}
            component Main {{ state all = [1] Row(all: all) }}"
        );
        let page = page.replace("state on = false let", "let").replace("$on", "$other");
        let page = page.replace("Row(all: [int])", "Row(all: [int], $other: bool)");
        let page =
            page.replace("state all = [1] Row(all: all)", "state all = [1] state on = false Row(all: all, other: $on)");
        let why = why_not_whole(&page);
        assert!(why.contains("too much for one place"), "{why}");
    }
}

#[test]
fn a_slot_reads_the_lets_beside_it() {
    let parts = "
        component Line(name: string) { VStack { Text(name) content slot trailing { Text(\"none\") } } }
        component Rows(all: [int]) { VStack { for one in all key one { slot row(one) } } }";
    for (inside, outside) in [
        (
            "Line(\"a\") { let sizes = [n, 2] trailing: { for size in sizes { Text(\"s\\(size)\") } } }",
            "Line(\"a\") { trailing: { let sizes = [n, 2] for size in sizes { Text(\"s\\(size)\") } } }",
        ),
        (
            "Line(\"a\") { let two = n * 2 let four = two * 2 let six = two * 3 trailing: { Text(\"s\\(four) \\(four)\") } }",
            "Line(\"a\") { trailing: { let two = n * 2 let four = two * 2 Text(\"s\\(four) \\(four)\") } }",
        ),
        (
            "Line(\"a\") { let two = n * 2 Text(\"\\(two)\") trailing: { Text(\"s\\(two)\").onTap { save(two) } } }",
            "let two = n * 2 Line(\"a\") { Text(\"\\(two)\") trailing: { Text(\"s\\(two)\").onTap { save(two) } } }",
        ),
        (
            "Rows([5, 6]) { let two = n * 2 row: { one => Text(\"s\\(one * two) \\(two)\").onTap { save(one * two) } } }",
            "let two = n * 2 Rows([5, 6]) { row: { one => Text(\"s\\(one * two) \\(two)\").onTap { save(one * two) } } }",
        ),
        (
            "Line(\"a\") { let two = n * 2 trailing: { Line(\"b\") { let four = two * 2 trailing: { Text(\"s\\(two) \\(four)\") } } } }",
            "let two = n * 2 let four = two * 2 Line(\"a\") { trailing: { Line(\"b\") { trailing: { Text(\"s\\(two) \\(four)\") } } } }",
        ),
    ] {
        let [mut inside, mut outside] = [inside, outside].map(|body| {
            whole(&format!(
                "{parts} component Main {{ state n = 3 VStack {{ Text(\"Go\").onTap {{ n += 1 }} {body} }} }}"
            ))
        });
        assert_eq!(inside.told(), outside.told());
        for text in ["Go", "s8", "s40 8"] {
            if inside.told().contains(&format!("{text:?}")) {
                inside.click(text);
                outside.click(text);
                assert_eq!((inside.told(), inside.did()), (outside.told(), outside.did()));
            }
        }
    }
}

#[test]
fn a_slot_that_reads_no_let_beside_it_costs_nothing_more() {
    let page = |body: &str| {
        let line = "component Line { VStack { content slot trailing { Text(\"none\") } } }";
        told(&document(&format!("{line} component Main {{ state n = 3 Line {{ {body} }} }}")))
    };
    let first = "let two = n * 2 Text(\"\\(two) \\(two)\")";
    let second = "trailing: { Text(\"\\(n)\") }";
    assert_eq!(page(&format!("{first} {second}")), page(&format!("{second} {first}")));
}

fn compiled_at(id: &str, source: &str) -> Result<Vec<String>, String> {
    let options = Options { component: Some("Main"), id: Some(id), root: Some("C:/shop"), ..Options::default() };
    let document = compile(&format!("// converted\n{source}"), &options).map_err(|error| error.to_string())?.document;
    let read = file::read(&file::write(&document)).unwrap_or_else(|error| panic!("{error:?}"));
    Ok(read.functions.iter().map(|name| name.to_string()).collect())
}

#[test]
fn a_function_whose_path_is_too_long_for_the_engine_is_refused_by_name() {
    for (kind, result, used) in [
        ("func", " -> int", "Text(\"\\(price())\")"),
        ("source", " -> int", "state n = 0 from price()\nText(\"\\(n)\")"),
        ("async func", " -> int", "Text(\"a\").onTap { let n = await price() }"),
        ("action", "", "Text(\"a\").onTap { price() }"),
    ] {
        let page = |body: &str| format!("extern {kind} price(){result}\ncomponent Main {{ {body} }}");
        let at = |bytes: usize| "a".repeat(bytes - ".loom.price".len()) + ".loom";
        let (longest, longer) = (at(4096), at(4097));
        assert_eq!(compiled_at(&format!("C:/shop/{longest}"), &page(used)).unwrap(), [format!("{longest}.price")]);
        let longer = format!("C:/shop/{longer}");
        let message = "`price` can't be compiled: with the path of its file, its name has more than 4096 bytes";
        let refused = compiled_at(&longer, &page(used)).unwrap_err();
        assert!(refused.contains(message) && refused.contains('2'), "{kind}: {refused}");
        assert_eq!(compiled_at(&longer, &page("Text(\"a\")")).unwrap(), [""; 0], "{kind}");
    }
}

#[test]
fn a_public_function_has_any_name_up_to_the_engine_s_limit() {
    let page =
        |name: &str| format!("component Main {{ state n = 0\npublic func {name}() {{ n += 1 }}\nText(\"\\(n)\") }}");
    for name in ["add", "हिन्दी", "cafe\u{301}", &"a".repeat(65), &"a".repeat(4096)] {
        compiled_at("C:/shop/Main.loom", &page(name)).unwrap();
    }
    let longer = "a".repeat(4097);
    let refused = compiled_at("C:/shop/Main.loom", &page(&longer)).unwrap_err();
    assert!(refused.contains(&format!("`{longer}` can't be compiled: its name has more than 4096 bytes")), "{refused}");
}
