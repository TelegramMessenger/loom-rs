use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile, next};
use loom_page::host::NoHost;
use loom_page::keys::Key;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, LEFT, MOUSE, Pointer, UP};
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

fn parse_on_stack(source: String, stack: usize) -> Result<(), String> {
    thread::Builder::new()
        .stack_size(stack)
        .spawn(move || loom_compiler::parse(&source).map(|_| ()).map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap()
}

fn stack() -> usize {
    std::env::var("LOOM_TEST_STACK").ok().and_then(|s| s.parse().ok()).unwrap_or(1024 * 1024)
}

#[test]
fn the_deepest_pages_fit_the_stack() {
    let edge = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/pages/edge");
    for entry in fs::read_dir(edge).unwrap() {
        let path = entry.unwrap().path();
        let source = fs::read_to_string(&path).unwrap();
        for line in source.lines() {
            let _ = parse_on_stack(line.to_owned(), stack());
        }
    }
}

#[test]
fn ternaries_count_as_nesting() {
    let source = format!("let x = {}1{}", "a ? ".repeat(200), " : 2".repeat(200));
    assert_eq!(parse_on_stack(source, stack()).unwrap_err(), "1:517: nesting deeper than 128 levels");
    let source = format!("let x = 1{}", " ? 1 : b".repeat(200));
    assert!(parse_on_stack(source, stack()).unwrap_err().ends_with("nesting deeper than 128 levels"));
}

struct Alone(Document);

unsafe impl Send for Alone {}

fn old_deep_page(components: usize, nesting: usize, (open, close): (&str, &str)) -> String {
    let mut page = String::from("title \"Deep\"\nstate taps = 0\nstate label = \"leaf\"\n");
    for c in 0..components {
        let inner = if c + 1 == components {
            "Text(label).frame(width: 40, height: 20).onTap { taps = taps + 1 }".to_string()
        } else {
            format!("Level{}()", c + 1)
        };
        page += &format!("component Level{c}() {{\n{}{inner}{}\n}}\n", open.repeat(nesting), close.repeat(nesting));
    }
    page + "Level0()\n"
}

fn deep_page(nesting: usize, (open, close): (&str, &str)) -> String {
    const LEAF: &str = "Text(label).frame(width: 40, height: 20).onTap { taps += 1 }";
    let mut page = String::from(
        "component Page {\n    state taps = 0\n    state label = \"leaf\"\n    Level0(label: label, $taps)\n}\n",
    );
    for level in 0..8 {
        let inner = if level == 7 { LEAF.to_string() } else { format!("Level{}(label: label, $taps)", level + 1) };
        let (open, close) = (open.repeat(nesting), close.repeat(nesting));
        page += &format!("component Level{level}(label: string, $taps: int) {{\n{open}{inner}{close}\n}}\n");
    }
    page
}

#[test]
fn the_deepest_views_lay_out_draw_and_take_the_pointer_without_recursing() {
    play_deep(deep_page(15, ("VStack { ", " }")), 119, 1);
    play_deep_old(old_deep_page(32, 100, ("VStack { ", " }")), 3_000, 1);
}

#[test]
fn the_deepest_lists_take_the_keyboard_without_recursing() {
    play_deep(deep_page(5, ("List { if taps >= 0 { ", " } }")), 40, 40);
    play_deep_old(old_deep_page(16, 40, ("List { if taps >= 0 { ", " } }")), 600, 600);
}

#[test]
fn the_deepest_groups_are_said_without_recursing() {
    play_deep(deep_page(15, ("VStack { ", " }.accessibility(role: .tabs)")), 119, 120);
    play_deep(deep_page(15, ("VStack { ", " }.accessibility(role: .button)")), 119, 2);
    play_deep_old(old_deep_page(16, 100, ("VStack { ", " }.accessibility(role: \"groupWithChildren\")")), 1_500, 1_500);
    play_deep_old(old_deep_page(16, 100, ("VStack { ", " }.accessibility(role: \"button\")")), 1_500, 2);
}

fn play_deep(source: String, least: usize, least_said: usize) {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let compiled = next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}"));
    play(Alone(compiled.document), least, least_said);
}

fn play_deep_old(source: String, least: usize, least_said: usize) {
    let compiled = thread::Builder::new()
        .stack_size(1 << 28)
        .spawn(move || {
            let libraries = Libraries::standard();
            let options = Options {
                prelude: None,
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            };
            Alone(compile(&source, &options).unwrap().document)
        })
        .unwrap()
        .join()
        .unwrap();
    play(compiled, least, least_said);
}

fn play(compiled: Alone, least: usize, least_said: usize) {
    let outcome = thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let alone = compiled;
            let document = alone.0;
            let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
            let mut theme = Theme { screen_reader: true, ..Theme::default() };
            theme.colors.insert("text".into(), 0xff00_0000);
            view.set_theme(theme);
            view.resize(400.0, 600.0, 1.0);
            view.update(1.0);
            let drawing = view.drawing().ok_or("nothing drawn")?;
            let leaf = drawing.entries().last().ok_or("no items")?.id;
            let depth = {
                let entries = drawing.entries();
                let mut depth = 0;
                let mut at = entries.len() - 1;
                while entries[at].parent != u32::MAX {
                    at = entries[at].parent as usize;
                    depth += 1;
                }
                depth
            };
            let corners = view.corners(leaf, f64::INFINITY).ok_or("no corners for the leaf")?;
            let (x, y) = ((corners[0].0 + corners[2].0) / 2.0, (corners[0].1 + corners[2].1) / 2.0);
            if view.item_at(x, y, f64::INFINITY) != leaf {
                return Err("the leaf isn't at its own center".to_string());
            }
            for name in ["tab", "down", "up", "home", "end", "pageDown"] {
                view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false })?;
                if view.focused().map(|s| s.id) != Some(leaf) {
                    return Err(format!("{name} left the leaf"));
                }
            }
            for action in [DOWN, UP] {
                view.pointer(&Pointer {
                    action,
                    kind: MOUSE,
                    button: LEFT,
                    clicks: 1,
                    x,
                    y,
                    time: 2.0,
                    ..Pointer::default()
                });
            }
            let label = view.slot("label").ok_or("no label")?;
            view.set(label, Value::string("a longer leaf"));
            view.update(2.0);
            let said = view.spoken().ok_or("nothing said")?;
            if said.entries().len() < least_said || &*said.entries().last().ok_or("no leaf")?.label != "a longer leaf" {
                return Err(format!("{} said, {:?} last", said.entries().len(), said.entries().last()));
            }
            let taps = view.slots()[view.slot("taps").ok_or("no taps")?].as_int();
            Ok((depth, taps))
        })
        .unwrap()
        .join()
        .unwrap_or_else(|_| Err("the stack overflowed".to_string()));
    let (depth, taps) = outcome.unwrap();
    assert!(depth > least, "only {depth} deep");
    assert_eq!(taps, Some(1));
}

#[test]
fn the_deepest_components_with_states_open_change_and_leave() {
    let levels = 26;
    let mut page = String::from("component Level0(n: int) { state own = 1 Text(\"\\(n + own)\") }\n");
    for level in 1..levels {
        let inner = level - 1;
        page += &format!("component Level{level}(n: int) {{ state own = 1 VStack {{ Level{inner}(n: n + own) }} }}\n");
    }
    page += &format!("component Main(n: int = 0) {{ VStack {{ Level{}(n: n) }} }}", levels - 1);
    let options = next::Options { component: Some("Main"), ..next::Options::default() };
    let compiled = Alone(next::compile(&page, &options).unwrap().document);
    let text = thread::Builder::new()
        .stack_size(stack() / 8)
        .spawn(move || {
            let alone = compiled;
            let document = alone.0;
            let mut view =
                View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
            view.resize(400.0, 600.0, 1.0);
            view.update(1.0);
            let n = view.slot("n").unwrap();
            view.set(n, Value::Int(5));
            view.update(2.0);
            let drawing = view.drawing().unwrap();
            let look = drawing.look(drawing.entries().last().unwrap());
            format!("{look:?}")
        })
        .unwrap()
        .join()
        .expect("the stack overflowed");
    assert!(text.contains("\"31\""), "{text}");
}
