use std::thread;

use loom_compiler::next::{Options, compile};

const LEVELS: usize = 100;
const STACK: usize = 1 << 20;
const START: &str = "type Pair { a: int, b: Pair? }
enum Way { up, down(int) }
extern func ask(x: int) -> bool
extern async func pick() -> int
let p = Pair(a: 1)
func f(x: int) -> int = x
component Box { VStack { content
slot side { Text(\"\") } } }
";

type Form = (&'static str, &'static str, &'static str, usize);

const EXPRESSIONS: [Form; 24] = [
    ("(", "n", ")", 1),
    ("[", "n", "]", 1),
    ("[\"a\": ", "n", "]", 1),
    ("!", "on", "", 1),
    ("- ", "n", "", 1),
    ("on ? ", "n", " : 2", 1),
    ("on ? 1 : ", "n", "", 1),
    ("f(", "n", ")", 1),
    ("max(1, ", "n", ")", 1),
    ("[1, ", "n", "][0]", 2),
    ("{ ...p, b: ", "nil", " }", 2),
    ("Pair(a: n, b: ", "nil", ")", 1),
    ("switch w { else: ", "n", " }", 2),
    ("switch w { case .up: 1 case .down(x): ", "x", " }", 2),
    ("", "n", " + 1", 1),
    ("", "words", ".trim()", 2),
    ("", "all", ".map(x => x + 1)", 2),
    ("all.map(x => ", "x", ")", 2),
    ("all.filter(x => ", "x > 0", ").isEmpty()", 4),
    ("\"\\(", "n", ")\"", 15),
    ("", "other", "?.b", 1),
    ("on && ", "on", "", 1),
    ("(p.b ?? ", "p", ")", 2),
    ("", "words", " + words", 1),
];
const VIEWS: [Form; 11] = [
    ("VStack { ", "Text(\"\")", " }.padding(1)", 1),
    ("if ask(n) { ", "Text(\"\")", " }", 1),
    ("if let q = p.b { ", "Text(\"\\(q.a)\")", " }", 1),
    ("if ask(n) { Text(\"\") } else { ", "Text(\"\")", " }", 1),
    ("if ask(n) { Text(\"\") } else ", "if on { Text(\"\") }", "", 1),
    ("for a in all { ", "Text(\"\\(a)\")", " }", 1),
    ("switch w { case .up: Text(\"\") else: ", "Text(\"\")", " }", 1),
    ("Box { ", "Text(\"\")", " }", 1),
    ("Box { side: { ", "Text(\"\")", " } }", 2),
    ("ScrollView { ", "Text(\"\")", " }.frame(height: 9)", 1),
    ("Button { ", "Text(\"\")", " }.onTap { n += 1 }", 1),
];
const ACTIONS: [Form; 9] = [
    ("after(1) { ", "n += 1", " }", 1),
    ("withAnimation(.ease) { ", "n += 1", " }", 1),
    ("try { let a = await pick(); n = a } catch error { ", "n += 1", " }", 1),
    ("if n > 1 { ", "n += 1", " }", 1),
    ("if n > 1 { n = 2 } else ", "if on { n = 3 }", "", 1),
    ("if n > 1 { await sleep(1); ", "n += 1", " }", 1),
    ("for a in all { ", "n += a", " }", 1),
    ("for a in all { await sleep(1); ", "n += a", " }", 1),
    ("switch w { case .up: n = 1 else: ", "n += 1", " }", 1),
];

fn nested((open, inner, close, levels): &Form, depth: usize) -> String {
    format!("{}{inner}{}", open.repeat(depth / levels), close.repeat(depth / levels))
}

fn pages(depth: usize) -> Vec<String> {
    let states =
        "state n = 0 state on = false state words = \"\" state all = [1] state w: Way = .up state other: Pair? = nil";
    let page = |views: String| format!("{START}component Main {{ {states}\n{views} }}\n");
    let mut all = Vec::new();
    for form in &EXPRESSIONS {
        let value = nested(form, depth);
        all.push(page(format!("let a = {value}\nText(\"\\([a].count())\")")));
        all.push(page(format!("Button(\"\").onTap {{ let a = {value}; n = [a].count() }}")));
    }
    all.extend(VIEWS.iter().map(|form| page(nested(form, depth))));
    all.extend(ACTIONS.iter().map(|form| page(format!("Button(\"\").onTap {{ {} }}", nested(form, depth)))));
    all
}

fn mixed() -> Vec<String> {
    let states =
        "state n = 0 state on = false state words = \"\" state all = [1] state w: Way = .up state other: Pair? = nil";
    let page = |views: String| format!("{START}component Main {{ {states}\n{views} }}\n");
    let mut all = Vec::new();
    for value in EXPRESSIONS.iter().map(|form| nested(form, 60)) {
        for &(open, _, close, levels) in &VIEWS {
            let text = format!("Text(\"\\([{value}].count())\")");
            let text = if open.ends_with("else ") { format!("if on {{ {text} }}") } else { text };
            all.push(page(nested(&(open, "@", close, levels), 56).replace('@', &text)));
        }
        for &(open, _, close, levels) in &ACTIONS {
            let last = format!("let last = {value}; n = [last].count()");
            let last = if open.ends_with("else ") { format!("if on {{ {last} }}") } else { last };
            let body = nested(&(open, "@", close, levels), 56).replace('@', &last);
            all.push(page(format!("Button(\"\").onTap {{ {body} }}")));
        }
    }
    all
}

fn compiled(page: String) -> Option<String> {
    let run = move || {
        let options = Options { component: Some("Main"), ..Options::default() };
        compile(&page, &options).err().map(|error| format!("{}:{} {}", error.line, error.column, error.message))
    };
    thread::Builder::new().stack_size(STACK).spawn(run).unwrap().join().unwrap()
}

#[test]
fn a_page_of_a_hundred_levels_fits_a_small_stack() {
    for page in [pages(LEVELS), mixed()].concat() {
        if let Some(why) = compiled(page.clone()) {
            assert!(why.contains("too much for one place") && !why.starts_with("1:1 "), "{why}\n{page}");
        }
    }
}
