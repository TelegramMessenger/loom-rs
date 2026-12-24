use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use loom_bench::folder;
use loom_bench::scenario::{Counts, Ways, libraries, script, time};
use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::host::NoHost;
use loom_page::look::Theme;
use loom_page::view::{Logic, View};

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
    format!("{name} {} {} {} {}", work.described, work.measured, work.texts, work.rows)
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
    assert!(differing.is_empty(), "described, measured, texts and rows:\n{}", differing.join("\n"));
    assert_eq!(expected.lines().count(), written.lines().count(), "work.txt lists other benchmarks");
}

fn page(rows: usize) -> String {
    format!(
        "title \"Idle\"\nstate people = map(range({rows}), i => [id: i, name: \"Person \\(i)\"])\nstate picked = 0\n\
         ScrollView {{\n    VStack {{\n        for p in people key p.id {{\n            HStack {{\n                \
         Text(p.name)\n                if p.id == picked {{ Text(\"picked\") }}\n            }}\n        }}\n    }}\n}}\n"
    )
}

fn settled(rows: usize) -> View {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let document = compile(&page(rows), &options).unwrap().document;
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
