use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loom_bench::folder;
use loom_bench::scenario::{Counts, Ways, libraries, script, time};
use loom_compiler::next;
use loom_page::drawing::Kind;
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Value, json};

fn root() -> PathBuf {
    folder().join("../..")
}

fn scenarios(folder: &Path, prefix: &str) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(folder)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "scenario"))
        .map(|p| (format!("{prefix}{}", p.file_stem().unwrap().to_string_lossy()), p))
        .collect();
    found.sort();
    found
}

fn line(name: &str, work: Counts) -> String {
    format!("{name} {} {} {} {} {}", work.described, work.measured, work.texts, work.rows, work.read)
}

#[test]
fn every_benchmark_does_the_work_it_did() {
    let root = root();
    let libraries = libraries(&root).unwrap();
    let mut all = scenarios(&folder(), "");
    all.extend(scenarios(&folder().join("opening"), "opening/"));
    all.extend(scenarios(&folder().join("keys"), "keys/"));
    all.extend(scenarios(&folder().join("chat"), "chat/"));
    all.extend(scenarios(&folder().join("drag"), "drag/"));
    all.extend(scenarios(&folder().join("settings"), "settings/"));
    all.extend(scenarios(&folder().join("instances"), "instances/"));
    all.extend(scenarios(&folder().join("one"), "one/"));
    let mut counted = BTreeMap::new();
    for (name, path) in all {
        let script = script(&path).unwrap();
        let outcome = time(&root, &libraries, &script, 0, Ways::default(), None).unwrap();
        if let Some(check) = &script.check {
            assert_eq!(*check, outcome.check, "{name} ends in another state");
        }
        counted.insert(name, outcome.work);
    }
    let written: String = counted.iter().map(|(name, work)| line(name, *work) + "\n").collect();
    let path = folder().join("work.txt");
    if std::env::var_os("LOOM_WORK_WRITE").is_some() {
        fs::write(&path, &written).unwrap();
    }
    let expected = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let differing: Vec<String> = expected
        .lines()
        .zip(written.lines())
        .filter(|(e, w)| e != w)
        .map(|(e, w)| format!("{w}, and it was {e}"))
        .collect();
    assert!(differing.is_empty(), "described, measured, texts, rows and read:\n{}", differing.join("\n"));
    assert_eq!(expected.lines().count(), written.lines().count(), "work.txt lists other benchmarks");
}

#[test]
fn a_button_of_one_message_costs_the_same_in_every_chat() {
    let root = root();
    let libraries = libraries(&root).unwrap();
    for way in ["own", "given"] {
        let work = [20, 200, 2000].map(|rows| {
            let script = script(&folder().join(format!("one/{way}-{rows}.scenario"))).unwrap();
            time(&root, &libraries, &script, 0, Ways::default(), None).unwrap().work
        });
        assert!(work[0].described > 0, "{way}: nothing changed");
        assert_eq!([work[0]; 3], work, "{way}");
    }
}

fn chat_page(name: &str, rows: &[Value]) -> [u64; 6] {
    let source = fs::read_to_string(folder().join(format!("instances/{name}.loom"))).unwrap();
    let component = if name == "all" { "All" } else { "None" };
    let options = next::Options { component: Some(component), ..next::Options::default() };
    let document = next::compile(&source, &options).unwrap().document;
    let mut view = View::drawn(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost), Theme::default());
    view.resize(700.0, 900.0, 1.0);
    let messages = view.slot("messages").unwrap();
    view.set(messages, Value::list(rows.to_vec()));
    view.update(1.0);
    let (work, items) = (view.work(), view.items());
    [work.described, work.measured, work.texts, work.rows, items.prepared(), items.len() as u64]
}

#[test]
fn a_page_of_instances_opens_with_the_work_of_the_page_without() {
    let messages = fs::read(folder().join("chat/messages.json")).unwrap();
    let messages = json::read(&messages, usize::MAX, 64, false).unwrap();
    let messages = messages.as_list().unwrap();
    for rows in [0..1, 0..5, 0..31, 269..300] {
        assert_eq!(chat_page("all", &messages[rows.clone()]), chat_page("none", &messages[rows.clone()]), "{rows:?}");
    }
}

fn page(rows: usize) -> String {
    format!(
        r#"
type Person {{ id: int, name: string }}

component Page(picked: int = 0) {{
    state people = range({rows}).map(i => Person(id: i, name: "Person \(i)"))

    ScrollView {{
        VStack(spacing: 8, alignment: .center) {{
            for p in people key p.id {{
                HStack(spacing: 8) {{
                    Text(p.name)
                    if p.id == picked {{ Text("picked") }}
                }}
            }}
        }}
    }}
}}
"#
    )
}

fn settled(rows: usize) -> View {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(&page(rows), &options).unwrap().document;
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(NoHost));
    view.set_theme(Theme::default());
    view.resize(400.0, 800.0, 1.0);
    for _ in 0..3 {
        view.update(1.0);
    }
    assert!(view.drawing().unwrap().entries().len() > rows);
    view
}

#[test]
fn a_page_that_opens_measures_each_text_once_at_every_scale() {
    let source = r#"
component Page {
    List {
        VStack {
            for i in range(20) { Text("Setting \(i)") }
        }
        for i in range(50_000) {
            Text("Row \(i)").frame(height: 40)
        }
    }
}
"#;
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(source, &options).unwrap().document;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document.clone(), Box::new(NoHost));
        view.set_theme(Theme::default());
        view.resize(400.0, 800.0, scale);
        view.update(1.0);
        let drawing = view.drawing().unwrap();
        let texts = drawing.entries().iter().filter(|e| drawing.look(e).kind == Kind::Text).count() as u64;
        assert!((30..100).contains(&texts), "{texts} texts at {scale}");
        assert_eq!(view.work().texts, texts, "at {scale}");
    }
}

#[test]
fn a_wider_page_keeps_the_natural_sizes_of_its_items() {
    let source = r#"
component Page {
    ScrollView {
        VStack(spacing: 8) {
            for i in range(20) {
                HStack(spacing: 8) {
                    VStack(spacing: 2) {
                        Text("Setting \(i)")
                        Text("What it does")
                    }
                    Spacer()
                    HStack(spacing: 4) {
                        Text("On")
                        Text("›")
                    }
                }
            }
        }
    }
}
"#;
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    let document = next::compile(source, &options).unwrap().document;
    for scale in [1.0, 1.5] {
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document.clone(), Box::new(NoHost));
        view.set_theme(Theme::default());
        view.resize(400.0, 800.0, scale);
        view.update(1.0);
        let steps: Vec<u64> = (1..=12)
            .map(|step| {
                let before = view.work();
                view.resize(400.0 + f64::from(step) / scale, 800.0, scale);
                view.update(1.0);
                assert_eq!(view.work().texts, before.texts, "step {step} at {scale}");
                view.work().measured - before.measured
            })
            .collect();
        assert_eq!(steps[1..], [164; 11], "at {scale}");
    }
}

#[test]
fn an_update_with_nothing_to_do_does_no_work_whatever_the_page() {
    for rows in [10, 1000] {
        let mut view = settled(rows);
        let before = view.work();
        assert!(!view.needs_update(), "{rows} rows");
        view.update(2.0);
        assert_eq!(view.work(), before, "{rows} rows");
    }
}

#[test]
fn one_row_changed_describes_what_changed_whatever_the_page() {
    let mut done = Vec::new();
    for rows in [10, 1000] {
        let mut view = settled(rows);
        let before = view.work();
        let picked = view.slot("picked").unwrap();
        view.set(picked, loom_page::Value::Int(5));
        view.update(2.0);
        let after = view.work();
        done.push((after.described - before.described, after.texts - before.texts));
    }
    assert_eq!(done[0], done[1], "described and texts measured, for 10 rows and for 1,000");
}
