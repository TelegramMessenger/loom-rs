use std::time::Instant;

use loom_compiler::next::is_converted;

use super::*;

const PARTS: &str = "// converted
type Person { id: int, name: string }
component Row(title: string, wide: bool = false) {
    Text(title)
}
";
const HEAD: &str = "// converted
import parts from \"./parts.loom\"
type Task { id: int, title: string }
extern string Hello
extern library app { action remove(id: int) }
// How many are left.
func left(tasks: [Task]) -> int = tasks.count()
";
const TAIL: &str = "
component Last(size: number) {
    Text(\"a\")
}
";

fn files() -> Files {
    let mut files = Files::default();
    files.open.insert(PathBuf::from("parts.loom"), PARTS.to_owned());
    files
}

fn with<T>(page: &str, f: impl FnOnce(Around, u64) -> T) -> T {
    let at = page.find('|').expect("a place is asked about");
    let source = page.replacen('|', "", 1);
    let (files, project) = (files(), Project::default());
    let around = Around::new(&files, Path::new("page.loom"), &source, &project);
    f(around, units(&source, at))
}

fn labels(page: &str) -> Vec<String> {
    with(&format!("{HEAD}{page}"), |around, at| around.complete(at).1).into_iter().map(|item| item.label).collect()
}

#[track_caller]
fn offers(page: &str, wanted: &[&str], others: &[&str]) {
    for page in [page.to_owned(), format!("{page}{TAIL}")] {
        let labels = labels(&page);
        for label in wanted {
            assert!(labels.iter().any(|known| known == label), "{page:?} doesn't offer {label}: {labels:?}");
        }
        for label in others {
            assert!(!labels.iter().any(|known| known == label), "{page:?} offers {label}");
        }
    }
}

#[test]
fn a_half_written_page_is_completed() {
    let page = "component Page {\n    state tasks: [Task] = []\n    state on = false\n";
    let offers = |views: &str, wanted: &[&str], others: &[&str]| offers(&format!("{page}{views}"), wanted, others);
    offers("    |", &["Text", "state", "parts"], &["left"]);
    offers("    Te|", &["Text", "state"], &["left"]);
    offers("    VStack {\n        |\n    }\n}", &["Text", "if"], &["state"]);
    offers("    VStack {\n        Te|", &["Text", "if"], &["state"]);
    offers("    Text(|", &["tasks", "left", "spans"], &["Row"]);
    offers("    VStack(spacing: 1, |\n    Text(\"b\")\n}", &["alignment"], &["spacing", "Row"]);
    offers("    Text(\"\\(le|", &["left", "tasks"], &["Row"]);
    offers("    Text(\"\\(tasks.|)\")\n}", &["count", "left"], &["title"]);
    offers("    Text(\"a\").|", &["font", "onTap"], &["count"]);
    offers("    Text(\"a\")\n        .fo|\n    Text(\"b\")\n}", &["font", "foreground"], &["count"]);
    offers("    Text(\"a\").font(weight: .|", &["bold"], &["accent"]);
    offers("    if |", &["on", "tasks"], &["Text"]);
    offers("    if left(|", &["on", "left"], &["Text"]);
    offers("    if left(|)", &["on", "left"], &["Text"]);
    offers("    if left(|\n    Text(\"b\")\n}", &["on", "left"], &["Text"]);
    offers("    for task in left(|\n    Text(\"b\")\n}", &["tasks"], &["Text"]);
    offers("    Text(\"a\").onTap { if left(|\n    Text(\"b\")\n}", &["tasks"], &["Text"]);
    offers("    Text((|))\n}", &["on", "left"], &["Row"]);
    offers("    if on && |\n    Text(\"a\")\n}", &["on", "left"], &["Text"]);
    offers("    for task in |", &["tasks"], &["Text"]);
    offers("    for task in tasks key task.|", &["id", "title"], &["count"]);
    offers("    for task in tasks key task.id {\n        Text(task.|", &["id", "title"], &["remove"]);
    offers("    Text(\"a\").onTap { |", &["tasks", "app", "emit"], &["Text"]);
    offers("    Text(\"a\").onTap { app.|", &["remove"], &["count"]);
    offers("    Text(\"a\").onTap {\n        let a = le|\n        on = true\n    }\n}", &["left"], &["Text"]);
    offers("    Text(\"a\").onTap { tasks.|\n        on = true }\n}", &["append", "move"], &["toggle"]);
    offers("    TextField($|", &["on"], &["left"]);
    offers("    parts.|", &["Row"], &["Text"]);
    offers("    parts.Row(|", &["title", "wide"], &["Text"]);
    offers("    Text(l10n(\"|", &["Hello"], &["left"]);
    offers("    Text(l10n(\"He|\"))\n}", &["Hello"], &["left"]);
}

#[test]
fn a_mistake_elsewhere_does_not_stop_it() {
    let broken = "component Broken {\n    Text(\"a\" \"b\")\n    VStack {\n";
    offers(&format!("{broken}component Page {{\n    Text(|)\n}}"), &["left"], &[]);
    offers("component Page {\n    state a = = 1\n    state b = 2\n    Text(|", &["b", "left"], &["a"]);
    offers("func helper(\ncomponent Page {\n    Text(|)\n}", &["left"], &["helper"]);
    offers("let one = left(|", &["left"], &["Text"]);
    offers("component Page {\n    state a = 1\n    Text(|)\n    Text(\"a\" \"b\")\n}", &["a"], &[]);
}

#[test]
fn a_declaration_with_a_mistake_is_still_known() {
    let broken =
        "component Broken(title: string) {\n    Text(\"a\" \"b\")\n}\ntype Half { id: int, one two, name: string }\n";
    let labels = |views: &str| labels(&format!("{broken}{PAGE}    {views}\n}}"));
    assert!(labels("|").contains(&"Broken".to_owned()));
    assert!(labels("Broken(|)").contains(&"title".to_owned()));
    assert!(labels("Text(|)").contains(&"Half".to_owned()));
    let open =
        format!("component Open(title: string) {{\n    VStack {{\n        Text(title)\n\n\n{PAGE}    Open(|)\n}}");
    offers(&open, &["title"], &[]);
}

#[test]
fn members_and_declarations_are_completed() {
    offers("|", &["component", "extern", "type"], &["Text", "state"]);
    offers("com|\n", &["component", "import"], &["Text"]);
    offers("extern |", &["color", "async func", "library"], &["effect", "Text"]);
    offers("extern library more {\n    |\n}", &["source", "action"], &["color", "library"]);
    offers("type Row { a: |", &["int", "Task", "parts"], &["left", "Row2"]);
    offers("type Row { a: parts.|", &["Person"], &["int"]);
    offers("func one(a: |", &["int", "Task"], &["left"]);
    offers("func one(a: |\ncomponent A {\n    Text(\"a\")\n}", &["int", "Task"], &["left"]);
    offers("extern func title(id: |", &["int", "Task"], &["left"]);
    offers("extern library more {\n    source all(list: |\n    action one()\n}", &["int"], &["left"]);
    offers("component Page {\n    func one(a: |\n    Text(\"a\")\n}", &["int", "Task"], &["left"]);
    offers("component Page {\n    state one = 1\n    on change(of: |", &["one", "left"], &["Text"]);
    offers("component Page {\n    state one = |", &["once", "left"], &["Text"]);
    offers("component Page {\n    let one = |", &["left"], &["once"]);
    offers("func one(a: int) -> |", &["int", "Task"], &["left"]);
    offers("func one(a: int) -> int = a + |", &["a", "left"], &["Text"]);
    offers("let one = |", &["left"], &["Text"]);
    offers("component Page {\n    state a: |", &["int", "Task"], &["left"]);
    offers("component Page {\n    state a = |\n    state b = 1\n    Text(\"a\")\n}", &["left"], &["Text"]);
    offers("component Page {\n    state a = 1\n    |\n    state b = 1\n    Text(\"a\")\n}", &["state", "event"], &[]);
    let waits = "component Page {\n    func one() {\n        try {\n            |";
    offers(waits, &["app", "left", "await"], &["Text"]);
    let event = "component Page {\n    event picked(id: int)\n    Text(\"a\").onTap { emit |";
    offers(event, &["picked"], &["Text"]);
}

#[test]
fn a_word_that_only_fits_there_is_offered() {
    let page = "component Page {\n    state tasks: [Task] = []\n";
    let offers = |views: &str, words: [&str; 1]| {
        for page in [format!("{page}{views}"), format!("{page}{views}{TAIL}")] {
            assert!(labels(&page).starts_with(&words.map(str::to_owned)), "{views}: {:?}", labels(&page));
        }
    };
    offers("    state a = 1 fr|", ["from"]);
    offers("    for task |", ["in"]);
    offers("    for task in tasks k|", ["key"]);
    offers("    for task in tasks k| { Text(task.title) }\n}", ["key"]);
    offers("    if tasks.isEmpty() { Text(\"a\") } |", ["else"]);
    offers("    Text(\"a\").onTap { if tasks.isEmpty() { return } e| }\n}", ["else"]);
    offers("    Text(\"a\").onTap { try { return } c|", ["catch"]);
    offers("    switch tasks.isEmpty() {\n        |\n    }\n}", ["case"]);
    offers("    switch tasks.isEmpty() {\n        case .a: Text(\"a\")\n        |", ["case"]);
    offers("    Text(\"a\").onTap {\n        switch tasks.isEmpty() {\n            |", ["case"]);
}

const PAGE: &str = "component Page {\n    state tasks: [Task] = []\n    state on = false\n";

#[track_caller]
fn offers_only(views: &str, wanted: &[&str]) {
    assert_eq!(labels(&format!("{PAGE}{views}")), wanted, "{views:?}");
}

#[test]
fn only_what_a_value_has_is_offered_after_a_dot() {
    let words = ["else", "catch", "in", "key", "from"];
    let offers = |views: &str, wanted: &str| offers(&format!("{PAGE}{views}"), &[wanted], &words);
    offers("    Text(\"a\").|\n}", "font");
    offers("    Text(\"a\").gl|\n}", "font");
    offers("    HStack {\n        Text(\"a\")\n    }\n    .|\n}", "padding");
    offers("    if tasks.|", "count");
    offers("    for task in tasks.|", "count");
    offers_only("    for task in tasks key task.id { Text(\"a\") }.|\n}", &["onMove"]);
}

#[test]
fn what_limits_a_run_is_offered_before_the_block_is_written() {
    let limits = ["exclusive", "latest"];
    let row = "component Row(title: string) {\n    event picked(id: int)\n    Text(title)\n}\n";
    for views in ["Text(\"a\").onTap(|)", "Text(\"a\").onTap(|", "Text(\"a\").onTap(ex|)", "Text(\"a\").onTap(|) { }"] {
        offers_only(&format!("    {views}\n}}"), &limits);
    }
    offers_only("    Text(\"a\").onKey(\"Escape\", |)\n}", &["exclusive", "latest", "when"]);
    offers_only("    Text(\"a\").onTap(exclusive: |)\n}", &["true"]);
    offers(&format!("{PAGE}    Text(\"a\").onKey(\"|\")\n}}"), &["Escape"], &[]);
    for event in [".onPicked(|)", ".onPicked(|", ".onPicked(|) { id => on = true }", ".onPicked(ex|: true) { }"] {
        assert_eq!(labels(&format!("{row}{PAGE}    Row(\"a\"){event}\n}}")), limits, "{event}");
    }
}

#[test]
fn only_what_goes_on_the_line_is_offered_after_a_word() {
    for words in ["public |", "async |", "exclusive |", "foo |", "emit |", "return |", "Text(\"a\" \"b\") |"] {
        let labels = labels(&format!("{PAGE}    {words}\n}}"));
        assert!(labels.len() < 3 && !labels.iter().any(|label| label == "Text"), "{words}: {labels:?}");
    }
    offers_only("    public |\n    Text(\"a\")\n}", &["func", "async"]);
    offers_only("    public async |\n    Text(\"a\")\n}", &["func"]);
    offers_only("    exclusive |\n    Text(\"a\")\n}", &["on"]);
    assert_eq!(labels("extern library more {\n    async |\n}"), ["func"]);
}

#[test]
fn what_goes_on_after_a_block_is_offered_on_the_next_line_too() {
    offers(&format!("{PAGE}    if on {{\n        Text(\"a\")\n    }}\n    e|\n}}"), &["else", "Text"], &["catch"]);
    offers(&format!("{PAGE}    if on {{\n        Text(\"a\")\n    }}\n    |\n}}"), &["else", "Text"], &["catch"]);
    offers(&format!("{PAGE}    Text(\"a\")\n    |\n}}"), &["Text"], &["catch", "else", "in"]);
    offers_only(
        "    Text(\"a\").onTap {\n        try {\n            return\n        }\n        c|\n    }\n}",
        &["catch"],
    );
    offers_only("    if on {\n        Text(\"a\")\n    } else i|\n}", &["if"]);
    offers_only("    Text(\"a\").onTap { if on { return } else |\n}", &["if"]);
}

#[test]
fn a_mistake_earlier_in_the_component_takes_nothing_away() {
    for wrong in [
        "Text(\"a\" \"b\")",
        "let a = = 1",
        "let a =",
        "Text(\"a\" \"b\").font(size: 1)",
        "if on on {\n        Text(\"b\")\n    }",
        "VStack(1 2) {\n        Text(\"b\")\n    }",
        "Text(\"\\(on on)\")",
    ] {
        let offers = |views: &str, wanted: &[&str], others: &[&str]| {
            offers(&format!("{PAGE}    {wrong}\n    VStack {{ Text(\"a\" \"b\")\n{views}"), wanted, others);
        };
        offers("    Text(|", &["on", "left"], &["Row"]);
        offers("    for task |", &["in"], &["Text"]);
        offers("    if on { Text(\"a\") } |", &["else"], &["in"]);
        offers("    switch on {\n        |\n    }\n}", &["case", "else"], &["Text"]);
    }
}

#[test]
fn a_wrong_line_may_end_in_any_character() {
    for end in ["é", "〇", "😀", "e\u{301}", "\u{200b}"] {
        offers(&format!("{PAGE}    let a = 1 {end}\n    = 2\n    Text(|)\n}}"), &["on", "left"], &["Row"]);
        offers(&format!("{PAGE}    Text(|)\n    let a = 1 {end}\n    = 2\n}}"), &["on", "left"], &["Row"]);
    }
}

#[test]
fn a_bracket_too_many_takes_nothing_away() {
    for wrong in [
        "Text(\"a\") )",
        "Text(\"a\"))",
        "Text(\"a\") ]",
        "Text(\"a\").font(.heading))",
        "Text(\n        \"a\"\n    ))",
        "Button(\"a\").onTap { on = left(tasks)) == 1 }",
    ] {
        let page = format!("{PAGE}    {wrong}\n    VStack {{\n");
        offers(&format!("{page}        Text(|)\n    }}\n}}"), &["on", "left"], &["Row"]);
        offers(&format!("{page}        Text(\"b\").|\n    }}\n}}"), &["font", "onTap"], &["onMove"]);
        offers(&format!("{PAGE}    Text(|)\n    {wrong}\n}}"), &["on", "left"], &["Row"]);
    }
}

#[test]
fn a_member_that_ends_too_early_takes_nothing_away() {
    for wrong in ["event done)", "event done", "func go("] {
        offers(&format!("{PAGE}    {wrong}\n    Text(|)\n}}"), &["on", "left"], &["Row"]);
        offers(&format!("{PAGE}    {wrong}\n    Text(\"a\").|\n}}"), &["font"], &["onMove"]);
    }
}

#[test]
fn what_is_declared_below_an_open_bracket_is_offered() {
    let below = "\n    func helper(a: int) -> int = a\n    Text(\"a\").id(\"top\")\n}";
    for line in ["let a = max(1, |", "let a = [|", "let a = \"\\(|", "func go() { on = |", "func go() { if |"] {
        offers(&format!("{PAGE}    {line}{below}"), &["helper", "on", "left"], &["Row"]);
    }
    let views = "\n    Text(\"b\").id(\"top\")\n}";
    offers(&format!("{PAGE}    Text(\"a\").onTap {{ scroll.to(\"|{views}"), &["top"], &[]);
    let rows = "    Text(\"b\").onTap { on = true }\n".repeat(60);
    for line in ["Text(\"a\").onTap { scroll.to(\"|", "Text(\"a\").onTap { if on { scroll.to(\"|", "let a = max(1, |"] {
        let long =
            format!("{PAGE}{rows}    {line}\n{rows}    Text(\"a\" \"b\")\n    Text(\"a\").id(\"top\")\n{rows}}}");
        offers(&long, if line.starts_with("let") { &["on"] } else { &["top"] }, &[]);
    }
    let block = format!("{PAGE}    Text(\"a\").onTap {{ scroll.to(\"|{below}");
    offers(&block, &["top"], &[]);
    let wrong = format!("{below}\n").replace("\n}", "\n    Text(\"a\" \"b\")\n}");
    offers(&format!("{PAGE}    let a = max(1, |{wrong}"), &["helper", "on"], &["Row"]);
}

#[test]
fn a_long_list_does_not_hold_the_server_up() {
    let numbers = "1234567, ".repeat(10_000);
    let lines = "        1234567,\n".repeat(10_000);
    for page in [
        format!("{PAGE}    let all = [{numbers}|]\n    Text(\"a\")\n}}"),
        format!("{PAGE}    let all = [\n{lines}|    ]\n    Text(\"a\")\n}}"),
        format!("{PAGE}    let all = [\n{lines}    ]\n    for task |\n}}"),
    ] {
        let start = Instant::now();
        labels(&page);
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }
    let short = "        1234567,\n".repeat(4_000);
    offers(&format!("{PAGE}    let all = [\n{short}    ]\n    for task |\n}}"), &["in"], &[]);
}

#[test]
fn many_wrong_lines_take_nothing_away() {
    let wrong = [
        "Text(\"a\" \"b\")",
        "foo bar baz",
        "let = 3",
        "Text(\"x\").padding(",
        "Text(count +)",
        "Text(\"c\").onTap { c. }",
    ];
    let lines = |has_wrong: bool| -> String {
        let line = |i: usize| match i % 20 {
            0 if has_wrong => format!("    {}\n", wrong[i / 20 % wrong.len()]),
            1 => format!("    if count == {i} {{\n"),
            4 => "    }\n".to_owned(),
            _ => format!("        Text(\"row {i}\").padding(8)\n"),
        };
        (0..1200).map(line).collect()
    };
    let head = "component Page {\n    state count = 1\n    state other = 2\n";
    for (above, below) in [(true, false), (false, true), (true, true)] {
        let page = format!("{head}{}    Text(\"\\(co|\n{}}}\n", lines(above), lines(below));
        let all = labels(&page);
        assert!(all.iter().any(|label| label == "count"), "above {above}, below {below}: {all:?}");
    }
}

#[test]
fn the_inside_of_an_unknown_view_is_completed() {
    offers(&format!("{PAGE}    Txt {{ Text(|) }}\n}}"), &["on", "left"], &["Row"]);
    offers(&format!("{PAGE}    Txt {{ | }}\n}}"), &["Text", "if"], &["on"]);
    offers(&format!("{PAGE}    Text(\"a\").onTapp {{ on = | }}\n}}"), &["on", "left"], &["Text"]);
    offers(&format!("{PAGE}    Text(\"a\").foo(|)\n}}"), &["on", "left"], &["Text"]);
}

#[test]
fn the_cases_of_an_enum_are_offered_with_their_dot() {
    let page = "enum Step { open, done }\ncomponent Page {\n    state step: Step = .open\n";
    let switch = format!("{page}    switch step {{\n        case |\n    }}\n}}");
    offers(&switch, &[".open", ".done"], &["step"]);
    for line in
        ["let a = [Step.open, .|]", "let a = [step, .|", "let a = on ? Step.open : .|", "let a: Step = on ? .open : .|"]
    {
        let page = format!("{page}    state on = true\n    {line}\n    Text(\"\")\n}}");
        offers(&page, &["open", "done"], &["step"]);
    }
    assert!(labels(&format!("{page}    if step == |")).starts_with(&[".open".to_owned(), ".done".to_owned()]));
}

#[test]
fn a_long_component_keeps_every_word() {
    let rows: String = (0..1500).map(|i| format!("    Text(\"{i}\")\n")).collect();
    let ends = |views: &str| labels(&format!("{PAGE}{rows}{views}\n{rows}}}"));
    assert_eq!(ends("    for task |")[0], "in");
    assert_eq!(ends("    if on { Text(\"a\") } |")[0], "else");
    assert_eq!(ends("    Text(\"a\").onTap { try { return } |")[0], "catch");
}

#[test]
fn nothing_is_offered_where_nothing_can_stand() {
    for page in ["// a |", "/* | */", "component |", "let |", "let a = 1|", "let a = #f|", "let a = \"b|\"", "import |"]
    {
        assert_eq!(labels(page), [""; 0], "{page:?}");
    }
}

#[test]
fn every_word_that_begins_a_declaration_does() {
    let rest = [
        "A { Text(\"a\") }",
        "A { a: int }",
        "A { a }",
        "a() -> int = 1",
        "a = 1",
        "a from \"./a\"",
        "color a",
        "a: int = 1",
    ];
    assert_eq!(rest.len(), DECLARATIONS.len());
    for (word, rest) in DECLARATIONS.iter().zip(rest) {
        assert_eq!(first_mistake(&format!("{word} {rest}")), None, "{word}");
    }
}

#[test]
fn a_word_is_explained() {
    let hover = |page: &str| with(&format!("{HEAD}{page}"), |around, at| around.hover(at));
    let (words, start, end) = hover("component Page { Text(\"\\(le|ft([]))\") }").unwrap();
    assert_eq!(words, "```loom\nfunc left(tasks: [Task]) -> int\n```\n\nHow many are left.");
    let at = units(HEAD, HEAD.len()) + 25;
    assert_eq!((start, end), (at, at + 4));
    let half = hover("component Page {\n    Text(\"\\(le|ft(").unwrap().0;
    assert_eq!(half, words);
    assert_eq!(hover("component Page { Text(\"a |b\") }"), None);
    assert_eq!(hover("component Page {   |   Text(\"a\") }"), None);
}

#[test]
fn a_modifier_is_offered_and_explained_however_much_of_it_is_written() {
    let page = |modifier: &str| format!("component Page {{\n    ScrollView {{ Text(\"a\") }}{modifier}\n}}");
    for modifier in [".|", ".onLo|", ".onLoadMore|", ".onLoad|More { }", ".onLoadMore| { }"] {
        let all = labels(&page(modifier));
        assert!(all.iter().any(|label| label == "padding"), "{modifier}: {all:?}");
        assert!(all.iter().any(|label| label == "onLoadMore"), "{modifier}: {all:?}");
    }
    let hovered = with(&page(".onLoad|More { }"), |around, at| around.hover(at));
    let words = hovered.unwrap().0;
    assert!(words.contains("Runs when that end is near"), "{words}");
}

#[test]
fn a_mistake_further_down_changes_no_type() {
    let row = "component Row(title: string, wide: bool = false) { Text(title) }\n";
    let page = "component Page(name: string) {\n    event picked(id: int)\n    state tasks: [Task] = []\n    \
                state draft: string = \"\"\n    let half = 0.5\n    func add(title: string) { draft = title }\n";
    let told = [
        ("Page(", "component Page(name: string)"),
        ("name", "name: string"),
        ("picked", "event picked(id: int)"),
        ("tasks:", "state tasks: [Task]"),
        ("draft:", "state draft: string"),
        ("half", "let half: number"),
        ("add", "func add(title: string)"),
        ("title: string) {", "title: string"),
    ];
    for end in [
        "Text(\"a\")\n}",
        "Text(\"a\" \"b\")\n}",
        "Text(\"a\").onTap {\n}",
        "Text(\"a\").onTap {\n    draft = ",
        "VStack(",
    ] {
        for (word, wanted) in told {
            let at = page.find(word).unwrap() + 1;
            let source = format!("{HEAD}{row}{}|{}    {end}", &page[..at], &page[at..]);
            let (words, ..) = with(&source, |around, at| around.hover(at)).unwrap_or_else(|| panic!("{word}, {end:?}"));
            assert_eq!(words, format!("```loom\n{wanted}\n```"), "{end:?}");
        }
    }
    let half = |page: &str| with(&format!("{HEAD}{page}"), |around, at| around.hover(at));
    assert_eq!(half("component Page {\n    state dra|ft"), None);
    assert_eq!(half("component Page {\n    state left = = 1\n    Text(le|ft)\n}"), None);
}

#[test]
fn a_text_that_names_something_is_explained() {
    let hover = |page: &str| with(&format!("{HEAD}{page}"), |around, at| around.hover(at));
    let (words, start, end) = hover("component Page { Text(l10n(\"Hel|lo\")) }").unwrap();
    assert_eq!((words.as_str(), end - start), ("```loom\nextern string Hello\n```", 5));
    assert_eq!(hover("component Page { Text(\"Hel|lo\") }"), None);
}

#[test]
fn a_member_at_the_start_of_its_line_is_one_of_the_component() {
    let page = "component Page {\nlet size = 12\nfunc add() { }\n    Text(\"a\").font(size: si|ze)\n}";
    let (words, ..) = with(&format!("{HEAD}{page}"), |around, at| around.hover(at)).unwrap();
    assert_eq!(words, "```loom\nlet size: int\n```");
}

#[test]
fn a_word_leads_to_where_it_is_declared() {
    let found = |page: &str| {
        let page = format!("{HEAD}// 😀\n{page}{TAIL}");
        let (path, start, end) = with(&page, |around, at| around.definition(at))?;
        let text = if path == Path::new("page.loom") { page.replacen('|', "", 1) } else { PARTS.to_owned() };
        let text: Vec<u16> = text.encode_utf16().collect();
        let line = text[..start as usize].iter().filter(|unit| **unit == u16::from(b'\n')).count();
        let word = String::from_utf16(&text[start as usize..end as usize]).unwrap();
        Some((path.display().to_string(), line, word))
    };
    let at = |file: &str, line: usize, word: &str| Some((file.to_owned(), line, word.to_owned()));
    assert_eq!(found("component Page { Text(\"\\(le|ft([]))\") }"), at("page.loom", 6, "left"));
    assert_eq!(found("component Page { parts.R|ow(\"a\") }"), at("parts.loom", 2, "Row"));
    assert_eq!(found("component Page { La|st(1) }"), at("page.loom", 9, "Last"));
    assert_eq!(found("component Page {\n    La|st(1).onTap { left( }"), at("page.loom", 10, "Last"));
    let same = "component Page {\n    func one() { tw|o( }\n    func two() { }\n    Text(\"a\")\n}";
    assert_eq!(found(same), at("page.loom", 10, "two"));
    assert_eq!(found("component Page {\n    La|st(1)\n    Text(\"é\" \"\")\n}"), at("page.loom", 12, "Last"));
    assert_eq!(found("component Page { parts.Row(\"a\", wi|de: true) }"), at("parts.loom", 2, "wide"));
    assert_eq!(found("component Page { Te|xt(\"a\") }"), None);
    assert_eq!(found("component Page { Text(l10n(\"Hel|lo\")) }"), at("page.loom", 3, "Hello"));
    let ids = "component Page {\n    List { Text(\"a\").id(\"last\") }.onTap { scroll.to(\"la|st\") }\n}";
    assert_eq!(found(ids), at("page.loom", 9, "\"last\""));
    let later = "component Page {\n    Text(\"\\(si|ze)\").onTap { left( }\n    Text(\"a\" \"b\")\n}\nlet size = 1";
    assert_eq!(found(later), at("page.loom", 12, "size"));
}

#[test]
fn line_ends_and_a_mark_at_the_start_change_nothing() {
    let page = format!("{HEAD}component Page {{\n    // 😀\n    Text(\"\\(le|ft(\n    Text(\"b\")\n}}\n{TAIL}");
    let other = format!("\u{feff}{}", page.replace('\n', "\r\n"));
    let names = |page: &str| with(page, |around, at| around.complete(at).1);
    assert_eq!(names(&page), names(&other));
    let explained = |page: &str| with(page, |around, at| around.hover(at)).unwrap().0;
    assert_eq!(explained(&page), explained(&other));
    let (path, start, _) = with(&other, |around, at| around.definition(at)).unwrap();
    let declared = other.find("left(tasks: [Task])").unwrap();
    assert_eq!((path, start), (PathBuf::from("page.loom"), units(&other, declared)));
}

#[test]
fn a_text_is_replaced_from_its_start() {
    let page = "// converted\ncomponent Page {\n    List { Text(\"a\").id(\"last-message\") }\n        \
                .onTap { scroll.to(\"last-m|\") }\n}";
    let (start, items) = with(page, |around, at| around.complete(at));
    assert_eq!(items.iter().map(|item| item.label.as_str()).collect::<Vec<_>>(), ["last-message"]);
    assert_eq!(start, units(page, page.find("last-m|").unwrap()));
}

fn pages() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/language");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|end| end == "loom") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            all.push((name, if is_converted(&text) { text } else { format!("// converted\n{text}") }));
        }
    }
    all.sort();
    assert!(all.len() > 5);
    all
}

#[test]
fn a_page_cut_anywhere_is_completed() {
    let pages = pages();
    let mut files = Files::default();
    files.open.extend(pages.iter().map(|(name, text)| (PathBuf::from(name), text.clone())));
    let (files, project) = (&files, &Project::default());
    std::thread::scope(|scope| {
        for (name, text) in &pages {
            scope.spawn(move || {
                let (mut asked, mut answered) = (0, 0);
                for at in (0..text.len()).step_by(61).filter(|at| text.is_char_boundary(*at)) {
                    for source in [&text[..at], text] {
                        let around = Around::new(files, Path::new(name), source, project);
                        let offset = units(source, at);
                        asked += 1;
                        let items = around.complete(offset).1;
                        answered += usize::from(!items.is_empty());
                        for item in &items {
                            let shown = [&item.label, &item.detail, &item.notes];
                            assert!(!shown.iter().any(|text| text.contains(MARKER)), "{name} at {at}: {item:?}");
                        }
                        around.hover(offset);
                    }
                }
                println!("{name}: {answered} of {asked}");
                assert!(answered * 4 > asked, "{name}: {answered} of {asked}");
            });
        }
    });
}

#[test]
#[ignore = "measures"]
fn how_long_it_takes() {
    let large: String = (0..40)
        .map(|i| {
            format!(
                "component Part{i}(title: string, size: number = {i}) {{\n    state open = false\n    \
                 let twice = size * 2\n    event picked(id: int)\n\n    VStack(spacing: 4) {{\n        \
                 Text(title).font(size: twice).onTap {{ open = !open }}\n        if open {{\n            \
                 for i in range(0, 3) key i {{\n                HStack {{\n                    \
                 Text(\"\\(i) of \\(size)\").foreground(.white)\n                    Spacer()\n                    \
                 Text(\"pick\").onTap {{ emit picked(i) }}\n                }}\n                \
                 .padding(h: 8, v: 4)\n            }}\n        }}\n    }}\n    .padding(8)\n    \
                 .background(#112233)\n    .cornerRadius(6)\n    .opacity(open ? 1 : 0.5)\n}}\n\n"
            )
        })
        .collect();
    let end = "component Page {\n    state on = false\n    VStack {\n        Part1(\"a\")\n        \
               Text(on ? \"a\" : \"b\")\n    }\n}\n";
    let mut pages = pages();
    pages.push(("large.loom".into(), format!("// converted\n{large}{end}")));
    let mut files = Files::default();
    files.open.extend(pages.iter().map(|(name, text)| (PathBuf::from(name), text.clone())));
    let project = Project::default();
    let rows: String = (0..240)
        .map(|i| {
            format!(
                "    HStack(spacing: 4) {{\n        Text(\"\\(on) {i}\").foreground(.white).onTap {{ on = !on }}\n        \
                 Spacer()\n    }}\n    .padding(h: 8, v: 4)\n"
            )
        })
        .collect();
    let long = format!("// converted\ncomponent Page {{\n    state on = false\n{rows}}}\n");
    pages.push(("long.loom".into(), long.clone()));
    files.open.insert(PathBuf::from("long.loom"), long);
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        (times[times.len() / 2], times[times.len() - 1])
    };
    for (name, text) in &pages {
        let path = Path::new(name);
        let timed = |f: &dyn Fn()| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        };
        let check =
            median((0..21).map(|_| timed(&|| drop(crate::check::check(&files, &project, path, text)))).collect());
        let places: Vec<usize> =
            (1..=40).map(|i| text.len() * i / 41).filter(|at| text.is_char_boundary(*at)).collect();
        let asked = |cut: bool| {
            let times = places.iter().map(|at| {
                let source = if cut { &text[..*at] } else { text };
                let around = Around::new(&files, path, source, &project);
                let offset = units(source, *at);
                timed(&|| drop(around.complete(offset)))
            });
            median(times.collect())
        };
        let (whole, cut) = (asked(false), asked(true));
        println!(
            "{name} {} lines: check {:.2} ms, completion {:.2} (at most {:.2}), in a cut page {:.2} (at most {:.2})",
            text.lines().count(),
            check.0,
            whole.0,
            whole.1,
            cut.0,
            cut.1
        );
    }
}
