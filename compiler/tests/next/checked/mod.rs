mod broken;
pub mod build;
pub mod counter;
pub mod first;
pub mod tasks;
pub mod valid;

use std::path::Path;

use loom_compiler::ModuleSource;
use loom_compiler::next::checked::*;
use loom_compiler::next::contract::{Contract, Members, Message, Told};
use loom_compiler::next::files::Files;
use loom_compiler::next::place::Place;
use loom_compiler::next::{Options, show};

pub fn pages() -> [(&'static str, Page); 3] {
    [("first", first::page()), ("counter", counter::page()), ("tasks", tasks::page())]
}

#[test]
fn a_checked_page_is_written_as_its_text_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/language/checked");
    for (name, page) in pages() {
        compare(&folder.join(name).with_extension("txt"), &show::page(&page));
        compare(&folder.join(name).with_extension("json"), &Contract::of(&page, &Files::default()).json());
    }
}

#[test]
fn a_checked_page_keeps_the_rules_of_the_table() {
    for (name, page) in pages() {
        assert_eq!(valid::mistakes(&page), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn two_types_of_one_name_are_told_apart() {
    let shared = ModuleSource { id: "b.loom".into(), text: String::new() };
    let options = Options { id: Some("a.loom"), shared: Some(&shared), ..Options::default() };
    let files = Files::load("", &options, &mut Vec::new());
    let mut page = tasks::page();
    let place = Place { file: 1, start: 0, end: 0 };
    page.types.push(Declared { name: "Task".into(), shape: Shape::Record(vec![]), place });
    let given = [("first", Type::Declared(TypeId(0))), ("others", Type::list(Type::Declared(TypeId(2))))];
    build::external(&mut page, CodeKind::Action, "compare", &given, None);
    let contract = Contract::of(&page, &files);
    let task = |file: &str| Told::Declared { name: "Task".into(), file: file.into() };
    let parameters = &contract.functions.last().unwrap().parameters;
    assert_eq!(parameters[0].ty, task("a.loom"));
    assert_eq!(parameters[1].ty, Told::List(Box::new(task("b.loom"))));
    assert_eq!([0, 2].map(|one: usize| contract.types[one].at.as_ref().unwrap().file.as_str()), ["a.loom", "b.loom"]);
}

#[test]
fn the_app_is_told_what_it_can_call_and_what_it_can_hear() {
    let mut page = tasks::page();
    let body = || FunctionBody::Actions(vec![]);
    for (name, of) in [("search", ComponentId(0)), ("clear", ComponentId(1)), ("find", ComponentId(0))] {
        let id = broken::function(&mut page, name, &[("text", Type::String)], Type::Nil, body());
        let function = &mut page.functions[id.0 as usize];
        (function.of, function.is_public) = (Some(of), name != "find");
    }
    let contract = Contract::of(&page, &Files::default());
    let names = |all: &[Message]| all.iter().map(|message| message.name.clone()).collect::<Vec<_>>();
    assert_eq!((names(&contract.handlers), names(&contract.events)), (vec!["search".into()], vec!["open".into()]));
    assert_eq!(contract.handlers[0].parameters[0].ty, Told::Name("string".into()));
}

#[test]
fn a_default_is_told_if_it_is_constant() {
    let with = |default: Expr| {
        let mut page = tasks::page();
        let Shape::Record(fields) = &mut page.types[0].shape else { panic!() };
        fields[1].default = Some(default);
        let contract = Contract::of(&page, &Files::default());
        let Members::Fields(fields) = &contract.types[0].members else { panic!() };
        (fields[1].needed, contract.json().lines().find(|line| line.contains("\"Task\"")).unwrap().to_owned())
    };
    let negative = build::expr(Type::Int, ExprKind::Unary(UnaryOp::Neg, Box::new(build::int(1))));
    let running = |holds| ExprKind::Case { name: "running".into(), holds: Some(Box::new(holds)) };
    let running = build::expr(Type::Declared(TypeId(1)), running(build::number(0.5)));
    let pixels = build::expr(Type::Px, ExprKind::Pixels(2.0));
    let items = vec![(build::text("a"), build::int(1))];
    let dictionary = build::expr(Type::dictionary(Type::Int), ExprKind::Dictionary(items));
    let open = build::case(&Type::Declared(TypeId(1)), "open");
    let fields = vec![build::int(1), build::text("New"), open, build::nil()];
    let task = build::expr(Type::Declared(TypeId(0)), ExprKind::Record(fields));
    let spring = "{\"case\":\"spring\",\"holds\":{\"duration\":0.5}}";
    let trim = Called::BuiltIn { name: "trim", form: 0 };
    for (default, told) in [
        (build::text("New"), Some("\"New\"")),
        (negative, Some("-1")),
        (running, Some("{\"case\":\"running\",\"holds\":0.5}")),
        (build::expr(Type::Color, ExprKind::Color(0x11223380)), Some("\"#11223380\"")),
        (build::color("accent"), Some("{\"app\":\"accent\"}")),
        (build::expr(Type::Px, ExprKind::Unary(UnaryOp::Neg, Box::new(pixels))), Some("\"-2px\"")),
        (dictionary, Some("{\"a\":1}")),
        (build::field(task.clone(), "title", Type::String), Some("\"New\"")),
        (task, Some("{\"id\":1,\"note\":null,\"step\":{\"case\":\"open\"},\"title\":\"New\"}")),
        (build::make("curve", "spring", vec![build::given("duration", build::number(0.5))]), Some(spring)),
        (build::call(Type::String, trim, vec![build::text(" ")]), None),
    ] {
        let (needed, json) = with(default);
        let title = json.split("{\"").find(|field| field.contains("title")).unwrap_or_default().to_owned();
        assert!(!needed);
        match told {
            Some(told) => assert!(json.contains(&format!("{{\"default\":{told},\"name\":\"title\"")), "{json}"),
            None => assert!(!title.contains("default"), "{json}"),
        }
    }
}

fn compare(path: &Path, found: &str) {
    if std::env::var_os("LOOM_LANGUAGE_WRITE").is_some() {
        std::fs::write(path, found).unwrap();
    }
    let expected = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert!(found == expected, "{} isn't what was found:\n{found}", path.display());
}
