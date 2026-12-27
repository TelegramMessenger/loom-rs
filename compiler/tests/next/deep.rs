use loom_compiler::next::parser::parse;
use loom_compiler::next::print::print;

use crate::pages::without_places;

const EXPRESSIONS: [(&str, &str, &str); 16] = [
    ("(", "a", ")"),
    ("[", "a", "]"),
    ("[\"a\": ", "a", "]"),
    ("!", "a", ""),
    ("- ", "a", ""),
    ("x => ", "a", ""),
    ("a ? ", "a", " : b"),
    ("a ? b : ", "a", ""),
    ("f(", "a", ")"),
    ("a[", "a", "]"),
    ("f($a[", "a", "])"),
    ("await(timeout: ", "a", ") b()"),
    ("{ ...a, b: ", "a", " }"),
    ("switch a { else: ", "a", " }"),
    ("", "a", ".b"),
    ("", "a", " + b"),
];
const READER_STACK: usize = 850_000;
const VIEWS: [(&str, &str, &str); 7] = [
    ("VStack { ", "Text(a)", " }"),
    ("if a { ", "Text(a)", " }"),
    ("A { a: { ", "Text(a)", " } }"),
    ("if a { } else ", "if a { }", ""),
    ("for a in b { ", "Text(a)", " }"),
    ("A().padding { ", "Text(a)", " }"),
    ("switch a { case .a: ", "Text(a)", " }"),
];
const ACTIONS: [(&str, &str, &str); 5] = [
    ("let a = after(1) { ", "a()", " }"),
    ("after(1) { ", "a()", " }"),
    ("withAnimation(a) { ", "a()", " }"),
    ("try { } catch { ", "a()", " }"),
    ("if a { ", "a()", " }"),
];
const TYPES: [(&str, &str, &str); 3] = [("[", "a", "]"), ("a => ", "a", ""), ("[string: ", "a", "]")];

fn pages(depth: usize) -> Vec<String> {
    let nested = |(open, inner, close): &(&str, &str, &str)| {
        let levels =
            if open.contains("{ else: ") || open.contains('$') || open.contains("timeout") || open.contains("a: {") {
                2
            } else {
                1
            };
        format!("{}{inner}{}", open.repeat(depth / levels), close.repeat(depth / levels))
    };
    let mut all: Vec<String> = Vec::new();
    all.extend(EXPRESSIONS.iter().map(|form| format!("let a = {}\n", nested(form))));
    all.extend(VIEWS.iter().map(|form| format!("component A {{ {} }}\n", nested(form))));
    all.extend(ACTIONS.iter().map(|form| format!("func a() {{ {} }}\n", nested(form))));
    all.extend(TYPES.iter().map(|form| format!("let a: {} = b\n", nested(form))));
    all
}

fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    with_stack(std::env::var("LOOM_TEST_STACK").ok().and_then(|s| s.parse().ok()).unwrap_or(1024 * 1024), run);
}

fn with_stack(stack: usize, run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(stack).spawn(run).unwrap().join().unwrap();
}

#[test]
fn reading_alone_leaves_a_part_of_the_stack_free() {
    with_stack(READER_STACK, || {
        for page in pages(120) {
            let (_, mistakes) = parse(&page, 0);
            assert!(mistakes.is_empty(), "{mistakes:?}\n{page}");
        }
    });
}

#[test]
fn deep_pages_are_read_and_written_on_a_small_stack() {
    on_small_stack(|| {
        for page in pages(120) {
            let (file, mistakes) = parse(&page, 0);
            assert!(mistakes.is_empty(), "{mistakes:?}\n{page}");
            let (again, mistakes) = parse(&print(&file), 0);
            assert!(mistakes.is_empty(), "{mistakes:?}\n{page}");
            assert!(without_places(&file) == without_places(&again), "{page}");
        }
    });
}

#[test]
fn only_a_name_a_field_or_an_item_is_given_to_change_however_deep() {
    on_small_stack(|| {
        for (open, message) in [("f($", "Only a name, a field or an item"), ("f($a[f(", "This is nested deeper")] {
            for depth in [40, 1_000, 100_000] {
                let (_, mistakes) = parse(&format!("let a = {}a", open.repeat(depth)), 0);
                assert_eq!(mistakes.len(), 1, "{open} {depth}");
                assert!(depth == 40 || mistakes[0].message.starts_with("This is nested deeper"), "{mistakes:?}");
            }
            let close = if open.contains('[') { ")])" } else { ")" };
            let (_, mistakes) = parse(&format!("let a = {}a{}", open.repeat(50), close.repeat(50)), 0);
            assert!(mistakes[0].message.starts_with(message), "{mistakes:?}");
        }
    });
}

#[test]
fn pages_that_are_too_deep_are_refused() {
    on_small_stack(|| {
        for page in pages(5_000) {
            let (_, mistakes) = parse(&page, 0);
            assert_eq!(mistakes.len(), 1, "{}", &page[..60]);
            assert_eq!(mistakes[0].message, "This is nested deeper than 128 levels", "{}", &page[..60]);
        }
    });
}

#[test]
fn both_kinds_of_nesting_together_fit_a_small_stack() {
    on_small_stack(|| {
        let expression = format!("{}a{}", "f(".repeat(25), " + b)".repeat(25));
        let views = format!("{}Text({expression}){}", "VStack { ".repeat(60), " }".repeat(60));
        let (file, mistakes) = parse(&format!("component A {{ {views} }}\n"), 0);
        assert!(mistakes.is_empty(), "{mistakes:?}");
        assert!(!print(&file).is_empty());
        let chain = "a".to_owned() + &" + b".repeat(120);
        let views = format!("{}Text({chain}){}", "VStack { ".repeat(120), " }".repeat(120));
        let (file, _) = parse(&format!("component A {{ {views} }}\n"), 0);
        assert!(!format!("{file:?}{}", print(&file)).is_empty());
    });
}
