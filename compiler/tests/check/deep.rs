use loom_compiler::next::Options;
use loom_compiler::next::check::check;
use loom_compiler::next::files::Files;

use crate::quick::quick;

const CHECKER_STACK: usize = 800_000;
const START: &str = "type Pair { a: int, b: Pair? }
enum Way { up, down(int) }
extern func ask(x: int) -> bool
let p = Pair(a: 1)
let w: Way = .up
func f(x: int) -> int = x
component Box { VStack { content
slot side { Text(\"\") } } }
";

const EXPRESSIONS: [(&str, &str, &str, usize); 30] = [
    ("(", "1", ")", 1),
    ("[", "1", "]", 1),
    ("[\"a\": ", "1", "]", 1),
    ("!", "true", "", 1),
    ("- ", "1", "", 1),
    ("true ? ", "1", " : 2", 1),
    ("true ? 1 : ", "2", "", 1),
    ("f(", "1", ")", 1),
    ("max(1, ", "1", ")", 1),
    ("max(", "1.5", ", 1)", 1),
    ("[1, ", "1", "][0]", 2),
    ("{ ...p, b: ", "nil", " }", 2),
    ("Pair(a: 1, b: ", "nil", ")", 1),
    ("switch w { else: ", "1", " }", 2),
    ("switch w { case .up: 1 case .down(x): ", "x", " }", 2),
    ("", "1", " + 1", 1),
    ("", "1", " + 1.5", 1),
    ("", "\"a\"", ".trim()", 2),
    ("", "[1]", ".map(x => x + 1)", 2),
    ("[1].map(x => ", "x", ")", 2),
    ("[1].filter(x => ", "x > 0", ").isEmpty()", 4),
    ("\"\\(", "1", ")\"", 15),
    ("", "p", ".b", 1),
    ("", "p", "?.b", 1),
    ("missing(", "1", ")", 1),
    ("f(x: ", "missing", ")", 1),
    ("f(y: ", "1", ")", 1),
    ("[missing, ", "1", "]", 1),
    ("x => ", "1", "", 1),
    ("true && ", "true", "", 1),
];
const VIEWS: [(&str, &str, &str, usize); 12] = [
    ("VStack { ", "Text(\"\")", " }.padding(1)", 1),
    ("ScrollView { ", "Text(\"\")", " }", 1),
    ("VStack { ", "Text(\"\")", " }", 1),
    ("if ask(1) { ", "Text(\"\")", " }", 1),
    ("if let q = p.b { ", "Text(\"\\(q.a)\")", " }", 1),
    ("if ask(1) { } else { ", "Text(\"\")", " }", 1),
    ("for a in [1, 2] { ", "Text(\"\\(a)\")", " }", 1),
    ("switch w { else: ", "Text(\"\")", " }", 1),
    ("Box { ", "Text(\"\")", " }", 1),
    ("Box { side: { ", "Text(\"\")", " } }", 2),
    ("Bxo { ", "Text(\"\")", " }", 1),
    ("slot side { ", "Text(\"\")", " }", 1),
];
const ACTIONS: [(&str, &str, &str, usize); 7] = [
    ("after(1) { ", "n += 1", " }", 1),
    ("withAnimation(.ease) { ", "n += 1", " }", 1),
    ("try { } catch error { ", "n += 1", " }", 1),
    ("if n > 1 { ", "n += 1", " }", 1),
    ("for a in [1] { ", "n += a", " }", 1),
    ("switch w { else: ", "n += 1", " }", 1),
    ("let a = 1; if a > 0 { ", "n = missing", " }", 1),
];

fn nested((open, inner, close, levels): &(&str, &str, &str, usize), depth: usize) -> String {
    format!("{}{inner}{}", open.repeat(depth / levels), close.repeat(depth / levels))
}

fn pages(depth: usize) -> Vec<String> {
    let page = |members: &str, views: &str| format!("{START}component Page {{ state n = 0\n{members}\n{views} }}\n");
    let mut all = Vec::new();
    for form in &EXPRESSIONS {
        let value = nested(form, depth);
        all.push(format!("{START}let a = {value}\ncomponent Page {{ Text(\"\") }}\n"));
        all.push(page(&format!("let a = {value}"), "Text(\"\\(n)\")"));
        all.push(page("", &format!("Button(\"\").onTap {{ let a = {value} }}")));
        all.push(page("", &format!("Text(\"\").padding({value})")));
    }
    all.extend(VIEWS.iter().map(|form| page("", &nested(form, depth))));
    for form in &ACTIONS {
        all.push(page("", &format!("Button(\"\").onTap {{ {} }}", nested(form, depth))));
        all.push(page(&format!("func go() {{ {} }}", nested(form, depth)), "Button(\"\").onTap { go() }"));
    }
    let awaited = nested(&("all(sleep(1), ", "sleep(1)", ")", 1), depth);
    all.push(page("", &format!("Button(\"\").onTap {{ await {awaited} }}")));
    for (open, close) in [("[", "]"), ("int => ", ""), ("[string: ", "]")] {
        let ty = format!("{}int{}", open.repeat(depth), close.repeat(depth));
        all.push(format!("func a(x: {ty}) -> int = 1\n{START}component Page {{ Text(\"\") }}\n"));
        all.push(format!("type A {{ x: {ty} }}\n{START}component Page(a: A?) {{ Text(\"\") }}\n"));
    }
    for view in &VIEWS {
        for form in &EXPRESSIONS {
            let text = format!("Text(\"\").padding({})", nested(form, 60));
            all.push(page("", &nested(&(view.0, &text, view.2, view.3), 56)));
        }
    }
    for action in &ACTIONS {
        for form in &EXPRESSIONS {
            let text = format!("let b = {}", nested(form, 60));
            let body = nested(&(action.0, &text, action.2, action.3), 56);
            all.push(page("", &format!("Button(\"\").onTap {{ {body} }}")));
        }
    }
    all
}

fn chains(count: usize) -> Vec<String> {
    let all = |first: &str, line: &dyn Fn(usize) -> String| {
        let lines: String = (0..count).rev().map(line).collect();
        format!("{first}\n{lines}component Page {{ Text(\"\\(a0)\") }}\n")
    };
    let end = count;
    vec![
        all(&format!("let a{end} = 1"), &|i| format!("let a{i} = a{} + 1\n", i + 1)),
        all("let a0 = f0(1)", &|i| format!("func f{i}(x: int) = f{}(x)\n", (i + 1) % count)),
        all(&format!("let a0 = f0(1)\nfunc f{end}(x: int) = x"), &|i| {
            format!("func f{i}(x: int) = f{}(x) + 1\n", i + 1)
        }),
        all(&format!("let a0 = 1\nfunc g(x: T0) = x\ntype T{end} {{ x: int = 1 }}"), &|i| {
            format!("type T{i} {{ x: T{0} = T{0}() }}\n", i + 1)
        }),
        all("let a0 = 1", &|i| format!("type T{i} {{ x: T{} }}\n", (i + 1) % count)),
        all(&format!("let a0 = 1\ncomponent C{end} {{ Text(\"\") }}"), &|i| {
            format!("component C{i} {{ C{}().padding(1) }}\n", i + 1)
        }),
        all("let a0 = 1", &|i| format!("component C{i} {{ C{}() }}\n", (i + 1) % count)),
        all(&format!("let a0 = 1\nlet a{end} = 1"), &|i| match i {
            0 => String::new(),
            _ => format!("let a{i}: int = f{i}()\nfunc f{i}() -> int = a{}\n", i + 1),
        }),
    ]
}

fn events_passed_on(count: usize) -> String {
    let of =
        |i: usize| format!("component C{i} {{ event e{i}()\nButton(\"\").onTap {{ emit e{i}() }}\nC{}() }}\n", i + 1);
    let lines: String = (0..count).map(of).collect();
    format!("{lines}component C{count} {{ Text(\"\") }}\ncomponent Page {{ C0() }}\n")
}

fn with_stack<T: Send + 'static>(stack: usize, run: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(stack).spawn(run).unwrap().join().unwrap()
}

fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    with_stack(std::env::var("LOOM_TEST_STACK").ok().and_then(|s| s.parse().ok()).unwrap_or(1024 * 1024), run);
}

fn read(text: &str) -> Files {
    let options = Options { component: Some("Page"), id: Some("page.loom"), ..Options::default() };
    let mut mistakes = Vec::new();
    let files = Files::load(text, &options, &mut mistakes);
    assert_eq!(mistakes, [], "{text}");
    files
}

fn check_one(text: &str, files: &Files) {
    let (page, mistakes) = quick(text, || {
        let mut mistakes = Vec::new();
        (check(files, Some("Page"), &mut mistakes), mistakes)
    });
    assert_eq!(page.is_none(), mistakes.iter().any(|mistake| mistake.is_error()), "{text}");
}

fn check_all(pages: Vec<String>) {
    pages.iter().for_each(|text| check_one(text, &read(text)));
}

#[test]
fn deep_pages_are_checked_on_a_small_stack() {
    on_small_stack(|| check_all(pages(122)));
}

#[test]
fn the_checker_alone_leaves_a_part_of_the_stack_free() {
    let read_before = || pages(122).into_iter().map(|text| (read(&text), text)).collect::<Vec<_>>();
    let all = with_stack(8 * 1024 * 1024, read_before);
    let all = with_stack(CHECKER_STACK, move || {
        all.iter().for_each(|(files, text)| check_one(text, files));
        all
    });
    with_stack(8 * 1024 * 1024, move || drop(all));
}

#[test]
fn long_chains_of_names_are_checked_on_a_small_stack() {
    on_small_stack(|| {
        check_all(chains(2_000));
        check_all(vec![events_passed_on(500)]);
    });
}
