use loom_compiler::ModuleSource;
use loom_compiler::next::Options;
use loom_compiler::next::check::{Answer, Offer, What, ask, look};
use loom_compiler::next::files::Files;
use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::types::Type;

use crate::support::example;

const DECLARED: &str = "type Task { id: int, title: string, note: string?, step: Step = .open }
enum Step { open, running(number), done }
extern color accent, warning
extern string Hello, Bye
extern library app { action remove(id: int)  source all(list: int) -> [Task]  async func add(title: string) -> Task }
extern modifier glow(radius: number)
// How many are left.
func left(tasks: [Task]) -> int = tasks.count()
component Card(title: string, wide: bool = false) {
    event picked(id: int)
    VStack { Text(title).onTap { emit picked(1) } slot row(1) { Text(\"a\") } content }
}
";

fn parts(path: &str, _: Option<&str>) -> Result<ModuleSource, String> {
    match path {
        "./parts.loom" => Ok(ModuleSource { id: "parts.loom".into(), text: example("parts") }),
        _ => Err(format!("There is no {path}")),
    }
}

fn asked(text: &str) -> (Files, Answer) {
    let text = format!("{DECLARED}{text}");
    let start = text.find('«').expect("a word is asked about");
    let end = text.find('»').expect("the word ends") - '«'.len_utf8();
    let options = Options { resolver: Some(&parts), id: Some("page.loom"), ..Options::default() };
    ask(&text.replace(['«', '»'], ""), &options, start as u32, end as u32)
}

fn names(text: &str) -> Vec<String> {
    asked(text).1.items.into_iter().map(|item| item.name).collect()
}

fn page(members: &str, views: &str) -> String {
    format!("component Page(list: int, $on: bool) {{\n{members}\n{views}\n}}\n")
}

#[track_caller]
fn has(text: &str, wanted: &[&str], others: &[&str]) {
    let names = names(text);
    for name in wanted {
        assert!(names.iter().any(|known| known == name), "{name} is missing in {names:?}");
    }
    for name in others {
        assert!(!names.iter().any(|known| known == name), "{name} is in {names:?}");
    }
}

#[track_caller]
fn starts(text: &str, wanted: &[&str]) {
    let names = names(text);
    assert_eq!(names[..wanted.len().min(names.len())], *wanted, "{names:?}");
}

#[track_caller]
fn about(text: &str) -> (Files, Offer) {
    let start = text.find('«').unwrap() + '«'.len_utf8();
    let word = &text[start..text.find('»').unwrap()];
    let (files, answer) = asked(text);
    let offer = answer.about(word).unwrap_or_else(|| panic!("nothing about {word}: {answer:?}")).clone();
    (files, offer)
}

#[test]
fn names_stand_nearest_first_and_fitting_ones_before_others() {
    let views = "for item in [\"a\"] { let size = 3\n Text(«x») }";
    let text = page("state name = \"\"\nstate count = 1", views);
    has(&text, &["name", "count", "size", "item", "left", "list", "round", "text", "app", "true"], &["remove", "add"]);
    starts(&text, &["item", "name"]);
    has(&page("", "Text(\"\\(«x»)\")"), &["list", "left"], &[]);
}

#[test]
fn labels_and_choices_stand_before_names() {
    has(&page("", "VStack(«x») { Text(\"a\") }"), &["spacing", "alignment"], &[]);
    has(&page("", "VStack(spacing: 1, «x») { Text(\"a\") }"), &["alignment"], &["spacing"]);
    starts(&page("", "Card(\"a\", «x»)"), &["on", "wide"]);
    assert_eq!(names(&page("", "Card(\"a\", «wi»: true)")), ["wide"]);
    has(&page("", "Text(\"a\").foreground(«x»)"), &[".accent", ".warning", ".white"], &[]);
}

#[test]
fn an_action_is_offered_the_functions_whose_value_it_may_use() {
    let members = "state n = 1\nfunc add(by: int) -> int { n += by; return n }\nfunc go() { n = 2 }\n\
                   async func slow() -> int { await sleep(1); return n }\nfunc twice(of: int) -> int = of * 2";
    has(&page(members, "Text(\"a\").onTap { n = «x» }"), &["add", "twice"], &["go", "slow"]);
    has(&page(members, "Text(\"a\").onTap { n = [1].map(a => «x»).count() }"), &["twice"], &["add", "go", "slow"]);
    has(&page(members, "Text(\"\\(«x»)\")"), &["twice"], &["add", "go", "slow"]);
}

#[test]
fn a_dot_offers_what_the_place_takes() {
    has(&page("", "Text(\"a\").foreground(.«x»)"), &["accent", "white", "linear"], &["open"]);
    has(&page("", "Text(\"a\").font(weight: .«x»)"), &["bold", "medium"], &["accent"]);
    has(&page("", "let a: Step = .«x»\nText(\"a\")"), &["open", "running", "done"], &[]);
    has(&page("", "Text(\"a\").foreground(on ? .«x» : .accent)"), &["warning"], &[]);
    has(&page("state step: Step = .open", "if step == .«x» { Text(\"a\") }"), &["open", "done"], &[]);
    let switch = "switch step { case .«x»: Text(\"a\")\n else: Text(\"b\") }";
    has(&page("state step: Step = .open", switch), &["open", "running", "done"], &[]);
}

#[test]
fn a_modifier_is_offered_where_it_fits() {
    has(&page("", "List { Text(\"a\") }.«x»()"), &["onLoadMore", "padding"], &[]);
    has(&page("", "ScrollView { Text(\"a\") }.«x»()"), &["onLoadMore", "padding"], &[]);
    has(&page("", "VStack { Text(\"a\") }.«x»()"), &["padding"], &["onLoadMore"]);
    assert_eq!(about(&page("", "ScrollView { Text(\"a\") }.«onLoadMore» { }")).1.what, What::Modifier);
}

#[test]
fn a_corner_is_offered_to_a_child_of_a_z_stack() {
    let inside = |stack: &str| page("", &stack.replace('#', "Text(\"a\").alignSelf(.«x»)"));
    has(&inside("ZStack { Group { # } }"), &["leading", "top", "topTrailing"], &[]);
    has(&inside("#"), &["leading", "top", "topTrailing"], &[]);
    has(&inside("VStack { # }"), &["leading", "center", "stretch"], &["top", "firstBaseline", "topTrailing"]);
    has(&inside("HStack { # }"), &["top", "center", "stretch"], &["leading", "firstBaseline", "topTrailing"]);
    has(&page("", "HStack(alignment: .«x») { Text(\"a\") }"), &["top", "firstBaseline", "lastBaseline"], &[]);
    let align = |stack: &str| page("", &format!("{stack} {{ Text(\"a\") }}.align(.«x»)"));
    has(&align("VStack"), &["leading", "center"], &["top", "bottom", "topLeading"]);
    has(&align("HStack"), &["top", "center"], &["leading", "trailing", "topLeading"]);
    has(&align("ZStack"), &["top", "leading", "topLeading"], &[]);
    let chosen = |value: &str| page("", &format!("ZStack {{ Text(\"a\").alignSelf({value}) }}"));
    has(&chosen("true ? .«x» : .top"), &["leading", "top", "topTrailing"], &[]);
    has(&chosen("true ? .top : .«x»"), &["leading", "top", "topTrailing"], &[]);
    let step = "ZStack { Text(\"a\").alignSelf(switch step { case .open: .«x»\nelse: .top }) }";
    has(&page("let step: Step = .open", step), &["leading", "top", "topTrailing"], &[]);
}

#[test]
fn a_dot_beside_a_case_offers_the_cases() {
    let steps = &["open", "running", "done"];
    for value in [
        "[Step.open, .«x»]",
        "[.«x», Step.open]",
        "on ? Step.open : .«x»",
        "on ? .«x» : Step.open",
        "[\"a\": Step.open, \"b\": .«x»]",
        "switch step { case .open: Step.open else: .«x» }",
        "[[Step.open], [.«x»]]",
        "[step, .«x»]",
        "on ? step : .«x»",
    ] {
        has(&page("state step: Step = .open", &format!("let a = {value}\nText(\"a\")")), steps, &["accent"]);
    }
}

#[test]
fn a_member_is_offered_by_the_type_before_it() {
    let state = "state tasks: [Task] = []\nstate task: Task? = nil";
    let text = page(state, "for task in tasks key task.«x» { Text(task.title) }");
    has(&text, &["id", "title", "step"], &["accent", "append"]);
    let text = page(state, "Text(\"\\(tasks.filter(task => task.«x» == 1).count())\")");
    has(&text, &["id", "title"], &[]);
    has(&page(state, "Text(\"\\(tasks.«x»())\")"), &["count", "left", "filter"], &["append", "id", "round"]);
    has(&page(state, "Text(task?.«x» ?? \"\")"), &["title"], &[]);
    has(&page("", "Text(«x».date(1))"), &["format"], &["Card"]);
    has(&page("", "Text(\"a\").foreground(.accent.«x»(1))"), &["opacity"], &["bold", "round"]);
    has(&page("", "Text(spans: [«x»])"), &["Span"], &["scroll"]);
    has(&page("", "Text(format.«x»(1))"), &["date"], &["remove"]);
    has(&page("", "Text(\"\\(env.«x»)\")"), &["dark", "textScale", "reducedMotion"], &["rtl"]);
    let declared = "// Between two bubbles.\nenvironment bubbleGap: number = 4\n";
    has(&format!("{declared}component Page {{ Text(\"\\(env.«x»)\") }}"), &["dark", "bubbleGap"], &["rtl"]);
    let set = |modifier: &str| format!("{declared}component Page {{ VStack {{ Text(\"\") }}{modifier} }}");
    has(&set(".«x»"), &["environment", "padding"], &[]);
    has(&set(".«environment»(bubbleGap: 1)"), &["environment", "padding"], &[]);
    let used = "component Two { VStack { Text(\"\") } } component Page { Two().«environment»(bubbleGap: 1) }";
    has(&format!("{declared}{used}"), &["environment", "padding"], &[]);
    has(&set(".environment(«x»: 1)"), &["bubbleGap"], &["dark"]);
    has(&set(".environment(«x»)"), &["bubbleGap"], &["dark"]);
    assert_eq!(names(&page("", "Text(\"\\(Step.«x»)\")")), [""; 0]);
    let copy = "Text(\"a\").onTap { tasks[0] = {...tasks[0], «x»: 1} }";
    has(&page(state, copy), &["id", "title", "note"], &[]);
}

#[test]
fn actions_offer_what_does_something() {
    let state = "state tasks: [Task] = []\nstate task: Task? = nil\nlet fixed = 1";
    let tap = |action: &str| page(state, &format!("Text(\"a\").onTap {{ {action} }}"));
    has(&tap("«x»"), &["tasks", "app", "scroll", "emit", "withAnimation", "left"], &["true", "slot"]);
    has(&tap("tasks.«x»"), &["append", "insert", "remove", "move"], &["toggle"]);
    has(&tap("on.«x»()"), &["toggle"], &["append"]);
    has(&tap("app.«x»(1)"), &["remove"], &["add", "all"]);
    has(&tap("scroll.«x»(\"a\")"), &["to"], &[]);
    has(&tap("let a = await app.«x»(\"a\")"), &["add"], &["remove", "all"]);
    has(&tap("await «x»(1)"), &["sleep", "app", "race"], &["left"]);
    has(&tap("«x» = 1"), &["tasks", "on"], &["fixed", "list"]);
    has(&page("event chosen(id: int)", "Text(\"a\").onTap { emit «x»(1) }"), &["chosen"], &["picked"]);
}

#[test]
fn a_binding_offers_what_can_change() {
    let text = page("state name = \"\"\nlet fixed = \"\"", "TextField($«x»)");
    has(&text, &["name", "on"], &["fixed", "list"]);
    starts(&text, &["name"]);
}

#[test]
fn a_source_stands_after_from() {
    has(&page("state tasks: [Task] = [] from app.«x»(list: 1)", "Text(\"a\")"), &["all"], &["remove"]);
    has(&page("state tasks: [Task] = [] from «x»", "Text(\"a\")"), &["app", "time"], &["left", "format"]);
}

#[test]
fn views_components_and_slots_stand_in_a_block() {
    let text = page("state a = 1", "«X»");
    has(&text, &["Text", "Card", "VStack", "if", "slot", "state"], &["Span", "Page", "Option", "left"]);
    has(&page("", "VStack { «X» }"), &["Text", "for"], &["state", "row"]);
    starts(&page("", "Card(\"a\") { «X» }"), &["row"]);
    has(&page("", "Text { «X»(\"a\") }"), &["Span"], &["VStack", "Card"]);
}

#[test]
fn a_file_offers_what_is_in_it() {
    let file = format!("import parts from \"./parts.loom\"\n{}", page("", "parts.«X»"));
    let names = names(&file);
    assert!(!names.is_empty() && names.iter().all(|name| name.starts_with(char::is_uppercase)), "{names:?}");
}

#[test]
fn modifiers_fit_the_view() {
    has(&page("", "Text(\"a\").«x»"), &["lineLimit", "onTap", "foreground", "glow"], &["resizable", "onMove"]);
    has(&page("", "VStack { Text(\"a\") }.«x»"), &["padding"], &["lineLimit"]);
    has(&page("", "Card(\"a\").«x»"), &["onPicked", "padding"], &["lineLimit"]);
    starts(&page("", "Card(\"a\").«x»"), &["onPicked"]);
}

#[test]
fn a_type_is_offered_by_name() {
    let text = page("state a: «x» = 1", "Text(\"a\")");
    has(&text, &["int", "string", "color", "Task", "Step", "font"], &["left", "Card"]);
    has("func first<T>(list: [«x»]) -> int = 1", &["T", "Task"], &[]);
    for item in asked(&text).1.items {
        let is_known = Type::named(&item.name).is_some() || ["Task", "Step"].contains(&item.name.as_str());
        assert!(is_known, "{}", item.name);
    }
}

#[test]
fn a_text_with_a_meaning_offers_what_it_can_be() {
    let (_, answer) = asked(&page("", "Text(l10n(«\"\"»))"));
    assert!(answer.is_app_text);
    assert_eq!(answer.items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Bye", "Hello"]);
    let scrolls =
        |rest: &str| page("", &format!("List {{ Text(\"a\").id(\"end\") }}.onTap {{ scroll.to(\"end\", {rest}) }}"));
    has(&scrolls("«x»"), &["row", "offset", "animated"], &[]);
    has(&scrolls("row: 3, «x»"), &["animated"], &["row", "offset"]);
    has(&scrolls("offset: 3, «x»"), &["animated"], &["row", "offset"]);
    let ids = "List { Text(\"a\").id(\"end\") }.onTap { scroll.to(«\"\"») }";
    assert_eq!(names(&page("", ids)), ["end"]);
    has(&page("", "Text(\"a\").onKey(«\"\"») { }"), &["Escape", "Ctrl+"], &[]);
    assert_eq!(names(&page("", "Text(«\"\"»)")), [""; 0]);
}

#[test]
fn a_word_is_explained_and_found() {
    let explained = |text: &str, signature: &str, says: &str| {
        let (files, offer) = about(text);
        assert_eq!((offer.signature.as_str(), offer.says.as_str()), (signature, says), "{text}");
        offer.place.map(|place| files.written(place).to_owned())
    };
    let own = "state tasks: [Task] = []";
    let use_of = page(own, "Text(\"\\(«left»(tasks))\")");
    let name = |text: &str| Some(text.to_owned());
    assert_eq!(explained(&use_of, "func left(tasks: [Task]) -> int", "How many are left."), name("left"));
    let card = "component Card(title: string, wide: bool = false)";
    assert_eq!(explained(&page("", "«Card»(\"a\")"), card, ""), name("Card"));
    let heard = page("", "Card(\"a\").«onPicked» { id => }");
    assert_eq!(explained(&heard, "event picked(id: int)", ""), name("picked"));
    assert_eq!(explained(&page("", "Text(\"\\(«list»)\")"), "list: int", ""), name("list"));
    assert_eq!(explained(&page("// All.\nstate «a» = 1", "Text(\"a\")"), "state a: int", "All."), name("a"));
    let word = page("", "Text(\"a\").onTap { «await» time.sleep(1) }");
    assert_eq!(explained(&word, "", "Waits for an answer"), None);
    let theme = about("extern «color» red\ncomponent Page() { Text(\"a\") }").1;
    assert_eq!(theme.says, "Colors of the app's theme");
    let removed = page("", "Text(\"a\").onTap { app.«remove»(1) }");
    assert_eq!(explained(&removed, "extern action app.remove(id: int)", ""), name("remove"));
    let (_, spacer) = about(&page("", "«VStack» { Text(\"a\") }"));
    assert_eq!((spacer.what, spacer.place), (What::View, None));
    assert!(spacer.signature.starts_with("VStack(spacing: length = 0, alignment: "), "{spacer:?}");
    let labelled = about(&page("", "Card(\"a\", «wide»: true)")).1;
    assert_eq!((labelled.what, labelled.signature.as_str()), (What::Argument, "wide: bool"));
}

fn known_words(name: &str) -> (usize, usize, Vec<String>) {
    let text = example(name);
    let options = Options { resolver: Some(&parts), id: Some("page.loom"), ..Options::default() };
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let (mut asked, mut known, mut others) = (0, 0, Vec::new());
    let mut at = 0;
    while let Some(start) = text[at..].find(is_part).map(|start| at + start) {
        at = text[start..].find(|c| !is_part(c)).map_or(text.len(), |end| start + end);
        let (_, answer) = ask(&text, &options, start as u32, at as u32);
        asked += 1;
        match answer.about(&text[start..at]) {
            Some(_) => known += 1,
            None => others.push(text[start..at].to_owned()),
        }
    }
    (known, asked, others)
}

#[test]
fn most_words_of_the_examples_are_known() {
    let names = ["first", "counter", "tasks", "settings", "people", "recipes", "weather", "parts"];
    std::thread::scope(|scope| {
        let all = names.map(|name| (name, scope.spawn(move || known_words(name))));
        for (name, words) in all {
            let (known, asked, others) = words.join().expect("no word stops the checker");
            assert!(known * 2 > asked, "{name}: {known} of {asked}, without {others:?}");
            println!("{name}: {known} of {asked}, without {}", others.join(" "));
        }
    });
}

#[test]
fn every_word_that_is_offered_can_stand_there() {
    let value =
        [("true", "true"), ("false", "false"), ("nil", "nil"), ("switch", "switch on { case .a: 2\n else: 3 }")];
    let action = [
        ("let", "let a = 1"),
        ("var", "var a = 1"),
        ("if", "if on { }"),
        ("for", "for i in [1] { }"),
        ("switch", "switch on { case .a: }"),
        ("emit", "emit chosen()"),
        ("return", "return"),
        ("try", "try { } catch { }"),
        ("await", "await sleep(1)"),
        ("after", "after(1) { }"),
        ("every", "every(1) { }"),
        ("debounce", "debounce(1) { }"),
        ("throttle", "throttle(1) { }"),
        ("withAnimation", "withAnimation(.spring) { }"),
    ];
    let view = [
        ("if", "if on { Text(\"\") }"),
        ("for", "for i in [1] key i { Text(\"\") }"),
        ("switch", "switch on { case .a: Text(\"\") }"),
        ("let", "let a = 1\nText(\"\")"),
        ("slot", "slot top"),
        ("content", "content"),
        ("state", "state a = 1\nText(\"\")"),
        ("event", "event chosen()\nText(\"\")"),
        ("func", "func a() { }\nText(\"\")"),
        ("public", "public func a() { }\nText(\"\")"),
        ("on", "on chosen() { }\nText(\"\")"),
        ("exclusive", "exclusive on back() { }\nText(\"\")"),
        ("latest", "latest on back() { }\nText(\"\")"),
    ];
    type Words<'a> = &'a [(&'a str, &'a str)];
    let places: [(&str, &str, Words); 3] =
        [("let a = ", "\nText(\"\")", &value), ("Text(\"\").onTap { ", " }", &action), ("", "", &view)];
    for (before, after, known) in places {
        let items = asked(&page("", &format!("{before}«〇»{after}"))).1.items;
        let offered: Vec<&str> =
            items.iter().filter(|item| item.what == What::Word).map(|item| item.name.as_str()).collect();
        assert_eq!(offered, known.iter().map(|(word, _)| *word).collect::<Vec<_>>());
        for (word, written) in known {
            let text = page("", &format!("{before}{written}{after}"));
            let (_, mistakes) = loom_compiler::next::parser::parse(&text, 0);
            assert!(mistakes.is_empty(), "{word}: {mistakes:?}");
            let (_, mistakes) = look(&format!("{DECLARED}{text}"), &Options::default(), true);
            let is_refused = |mistake: &Mistake| mistake.message.contains("isn't in the language");
            assert!(!mistakes.iter().any(is_refused), "{word}: {mistakes:?}");
        }
    }
}

#[test]
fn brackets_around_a_word_change_nothing() {
    has(&page("", "Text((«x»))"), &["list", "left"], &[]);
    has(&page("", "Text(\"a\").foreground((.«x»))"), &["accent", "white"], &[]);
    has(&page("", "if (on && («x»)) { Text(\"a\") }"), &["on"], &[]);
}

#[test]
fn a_name_is_not_taken_for_another() {
    let page = "component Page(accent: color, bold: bool) { Text(\"a\").foreground(«accent») }";
    assert_eq!(about(page).1.signature, "accent: color");
    let first = "// converted\ncomponent «Page» { Text(\"a\") }";
    let options = Options::default();
    let start = first.find('«').unwrap();
    let (_, answer) = ask(&first.replace(['«', '»'], ""), &options, start as u32, start as u32 + 4);
    assert_eq!(answer.about("Page").unwrap().says, "");
    let around = "// The big ones.\nlet big = [1].filter(«one» => one > 1)";
    assert_eq!(about(&format!("component Page {{ {around}\nText(\"a\") }}")).1.says, "");
}

#[test]
fn a_part_of_a_declaration_is_explained() {
    let signature = |text: &str| about(text).1.signature;
    assert_eq!(signature("type A { «state»: string = \"a\" }"), "state: string = \"a\"");
    assert_eq!(signature("enum A { b, «all»(int) }"), "all(int)");
    assert_eq!(signature("extern func a(«every»: int) -> int"), "every: int");
    assert_eq!(signature(&page("event b(«latest»: int)", "Text(\"a\")")), "latest: int");
    assert_eq!(signature(&page("", "slot «after»")), "slot after");
}

#[test]
fn what_is_declared_has_its_own_place() {
    let place = |text: &str| {
        let (files, offer) = about(text);
        let place = offer.place.unwrap();
        (files.line_and_column(place).0, files.written(place).to_owned())
    };
    assert_eq!(place(&page("let a: Step = .«done»", "Text(\"a\")")), (2, "done".to_owned()));
    assert_eq!(place(&page("", "Card(\"a\") { «row»: { i => Text(\"a\") } }")), (11, "row".to_owned()));
    assert_eq!(place(&page("", "Card(\"a\", «wide»: true)")), (9, "wide".to_owned()));
}

#[test]
fn a_run_of_an_action_can_be_limited() {
    has(&page("", "Text(\"a\").onTap(«x») { }"), &["exclusive", "latest"], &[]);
    has(&page("", "Text(\"a\").onTap(«ex»: true) { }"), &["exclusive", "latest"], &["on"]);
    has(&page("", "Text(\"a\").font(«x»)"), &["on"], &["exclusive", "latest"]);
    has(&page("", "Text(\"a\").onTap { let a = await race(«x») }"), &["app", "sleep"], &["left"]);
    let slow = page("async func slow() -> int { await sleep(1); return 1 }", "Text(\"a\").onTap { let a = await # }");
    has(&slow.replace('#', "«x»"), &["app", "sleep", "slow", "race"], &[]);
    has(&slow.replace('#', "race(«x»)"), &["app", "sleep"], &["slow", "race"]);
}

#[test]
fn a_name_hides_what_is_declared_outside() {
    let told = |text: &str| about(text).1.signature;
    let top = |views: &str| format!("func label(n: int) -> string = \"a\"\nlet size = 12\n{}", page("", views));
    assert_eq!(told(&top("for label in [1, 2] { Text(\"\\(«label»)\") }")), "label: int");
    assert_eq!(told(&top("for label in [1, 2] { Text(«label») }")), "label: int");
    assert_eq!(told(&top("for label in [1, 2] { Text(«label»(1)) }")), "func label(n: int) -> string");
    assert_eq!(told(&top("for size in [\"a\"] { Text(\"a\").font(size: «size») }")), "size: string");
    assert_eq!(told(&top("for left in [1] { Text(\"\\(«left»)\") }")), "left: int");
    assert_eq!(told(&top("for count in [1] { Text(\"\\(«count»)\") }")), "count: int");
    let own = "func label(n: int) -> int = 1\n";
    let text = format!("func label(n: int) -> string = \"a\"\n{}", page(own, "Text(«label»(1))"));
    assert_eq!(told(&text), "func label(n: int) -> int");
}

#[test]
fn a_name_is_not_offered_for_its_own_value() {
    has(&page("let one = «x»\nlet two = 1", "Text(\"\")"), &["two", "list"], &["one"]);
    has(&page("state one = «x»", "Text(\"\")"), &["list"], &["one"]);
}

#[test]
fn only_labels_are_offered_where_only_a_label_can_stand() {
    assert_eq!(names(&page("", "VStack(spacing: 1, «x») { Text(\"a\") }")), ["alignment"]);
    has(&page("", "Card(«x»)"), &["title", "wide", "list"], &[]);
    has(&page("", "Text(\"\\(min(1, 2, «x»))\")"), &["list"], &[]);
}

#[test]
fn a_name_is_explained_where_no_value_can_stand() {
    for view in [
        "Text(\"a\", «list»)",
        "VStack(spacing: 1, «list») { Text(\"a\") }",
        "Text(\"a\").onTap(«list») { on = true }",
        "Text(\"a\").onTap { go(«list») }",
    ] {
        let offer = about(&page("func go() { on = true }", view)).1;
        assert_eq!((offer.signature.as_str(), offer.place.is_some()), ("list: int", true), "{view}");
    }
}

#[test]
fn what_the_app_gives_is_explained_where_it_is_declared() {
    let told = |text: &str| {
        let offer = about(text).1;
        (offer.signature, offer.place.is_some())
    };
    let page = page("", "Text(\"\")");
    assert_eq!(told(&format!("extern color accent2, «tint»\n{page}")), ("extern color tint".to_owned(), true));
    assert_eq!(
        told(&format!("extern library «more» {{ action a() }}\n{page}")),
        ("extern library more".to_owned(), true)
    );
    let import = format!("import «parts» from \"./parts.loom\"\n{page}");
    assert_eq!(told(&import), ("import parts from \"./parts.loom\"".to_owned(), true));
}

#[test]
fn a_view_inside_another_offers_only_what_it_holds() {
    has(&page("", "Text { «X»(\"a\") }"), &["Span", "if"], &["slot", "content"]);
    let file = format!("import parts from \"./parts.loom\"\n{}", page("", "Text(parts.«x»)"));
    has(&file, &["Person", "quick"], &["Avatar", "Section"]);
}

#[test]
fn the_editor_colors_every_type_that_is_offered() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../editor/vscode/syntaxes/loom.tmLanguage.json");
    let grammar = std::fs::read_to_string(path).unwrap();
    let start = grammar.find("string|bool|int").expect("the grammar lists the types");
    let end = grammar[start..].find(|c: char| !c.is_alphanumeric() && c != '|').unwrap();
    let mut colored: Vec<&str> = grammar[start..start + end].split('|').collect();
    let items = asked(&page("state a: «x» = 1", "Text(\"\")")).1.items;
    let mut offered: Vec<&str> =
        items.iter().map(|item| item.name.as_str()).filter(|name| name.starts_with(char::is_lowercase)).collect();
    colored.sort_unstable();
    offered.sort_unstable();
    assert_eq!(offered, colored);
}
