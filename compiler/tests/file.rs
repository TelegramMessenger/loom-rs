use std::fs;
use std::panic;
use std::path::{Path, PathBuf};

use loom_compiler::dump::{dump, value};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile, next};
use loom_page::machine::{Machine, Program};
use loom_page::{
    Action, ActionOp, Change, Document, Expr, Extra, FaultCode, FaultPlace, FirstValue, Instr, NodeKind, Overlap, Prop,
    PropKey, PropValue, Value, file, vm,
};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler")
}

fn compiled_pages() -> Vec<(String, Vec<u8>, String)> {
    let mut libraries = Libraries::standard();
    for entry in fs::read_dir(corpus().join("libraries")).unwrap() {
        let path = entry.unwrap().path();
        libraries.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
    }
    let mut pages = Vec::new();
    for folder in fs::read_dir(corpus().join("pages")).unwrap() {
        let folder = folder.unwrap().path();
        let prelude_path = folder.join("prelude.loom");
        let prelude =
            prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "loom") || path.ends_with("prelude.loom") {
                continue;
            }
            let options = Options {
                prelude: prelude.as_ref(),
                libraries: &libraries,
                resolver: None,
                source_id: path.to_str(),
                lints: false,
                pixels: false,
            };
            let source = fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = source.split('\n').collect();
            let variants = std::iter::once(source.clone()).chain((0..lines.len()).map(|n| {
                let mut rest = lines.clone();
                rest.remove(n);
                rest.join("\n")
            }));
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            for (n, variant) in variants.enumerate() {
                if let Ok(c) = compile(&variant, &options) {
                    pages.push((format!("{name}#{n}"), file::write(&c.document), dump(&c.document, &[])));
                }
            }
        }
    }
    pages.sort();
    pages
}

fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).unwrap().join().unwrap()
}

#[test]
fn round_trips() {
    on_big_stack(|| {
        let pages = compiled_pages();
        assert!(pages.len() > 200);
        for (name, bytes, expected) in pages {
            let document = file::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(dump(&document, &[]), expected, "{name}");
            assert_eq!(file::write(&document), bytes, "{name}");
        }
    });
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(bytes: &mut Vec<u8>, random: &mut Random) {
    for _ in 0..1 + random.below(4) {
        let at = random.below(bytes.len());
        match random.below(6) {
            0 => bytes[at] ^= 1 << random.below(8),
            1 => bytes[at] = random.next() as u8,
            2 => bytes[at] = [0, 1, 0x7f, 0x80, 0xff][random.below(5)],
            3 => {
                bytes.remove(at);
            }
            4 => bytes.insert(at, random.next() as u8),
            _ => {
                let end = (at + 1 + random.below(16)).min(bytes.len());
                bytes.drain(at..end);
            }
        }
        if bytes.is_empty() {
            bytes.push(0);
        }
    }
}

#[test]
fn survives_broken_files() {
    breaks_files(compiled_pages);
}

fn older_pages() -> Vec<(String, Vec<u8>, String)> {
    let folders = fs::read_dir(corpus().join("older")).unwrap().map(|entry| entry.unwrap().path());
    let files = folders.filter(|path| path.is_dir()).flat_map(|folder| fs::read_dir(folder).unwrap());
    let pages = files.map(|entry| entry.unwrap().path()).filter(|path| path.extension().is_some_and(|e| e == "page"));
    let mut pages: Vec<_> =
        pages.map(|path| (path.display().to_string(), fs::read(&path).unwrap(), String::new())).collect();
    pages.sort();
    pages
}

#[test]
fn survives_broken_files_of_older_pages() {
    breaks_files(older_pages);
}

#[test]
fn survives_broken_files_of_format_5() {
    breaks_files(|| vec![("format 5".into(), file::write(&extended()), String::new())]);
}

#[test]
fn survives_broken_files_of_format_7() {
    breaks_files(|| vec![("format 7".into(), file::write(&with_components()), String::new())]);
}

fn breaks_files(pages: impl FnOnce() -> Vec<(String, Vec<u8>, String)> + Send + 'static) {
    let iterations: usize = std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|n| n.parse().ok()).unwrap_or(20_000);
    on_big_stack(move || {
        let pages = pages();
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let mut loaded = 0;
        for i in 0..iterations {
            let (name, original, _) = &pages[i % pages.len()];
            let mut bytes = original.clone();
            mutate(&mut bytes, &mut random);
            let result = panic::catch_unwind(|| {
                file::read(&bytes).map(|d| {
                    let slots: Vec<_> = d.state.iter().map(|s| s.initial.clone()).collect();
                    let program = Program::prepare(&d.exprs);
                    let mut machine = Machine::new(&program);
                    let mut differ = Vec::new();
                    for (index, expr) in d.exprs.iter().enumerate() {
                        let mut expected_work = 0;
                        let expected = vm::eval(expr, &slots, &d.exprs, &mut expected_work);
                        let mut work = 0;
                        let actual = machine.eval(&program, &d.exprs, index, &slots, &[], &mut work);
                        if value(&expected) != value(&actual) || expected_work != work {
                            differ.push(index);
                        }
                    }
                    (file::write(&d), differ)
                })
            });
            match result {
                Ok(Ok((written, differ))) => {
                    loaded += 1;
                    if !differ.is_empty() {
                        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("differ-{i}.loomp"));
                        fs::write(&path, &bytes).unwrap();
                        panic!(
                            "{name}: expressions {differ:?} differ between the interpreters; saved as {}",
                            path.display()
                        );
                    }
                    assert!(file::read(&written).is_ok(), "{name}: a loaded page didn't reload");
                }
                Ok(Err(_)) => {}
                Err(_) => {
                    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("crash-{i}.loomp"));
                    fs::write(&path, &bytes).unwrap();
                    panic!("{name}: loading a broken file panicked; saved as {}", path.display());
                }
            }
        }
        assert!(loaded > 0);
    });
}

fn format() -> PathBuf {
    corpus().join("format")
}

fn compiled(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

fn with_nothing_extra(source: &str) -> Document {
    Document { extra: None, ..compiled(source) }
}

fn old_compiled(source: &str) -> Document {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).unwrap().document
}

#[test]
fn a_page_compiled_in_format_3_loads_and_is_written_back_byte_for_byte() {
    let bytes = fs::read(format().join("v3.page")).unwrap();
    assert_eq!(bytes[4..6], 3u16.to_le_bytes());
    let document = file::read(&bytes).unwrap();
    assert_eq!(file::write(&document), bytes);
    let source = fs::read_to_string(format().join("v3.loom")).unwrap().replace("\r\n", "\n");
    assert_eq!(file::write(&old_compiled(&source)), bytes);
}

fn with_one_key(key: PropKey) -> (Vec<u8>, usize) {
    let mut document = with_nothing_extra("component Page { Rectangle() }");
    let root = document.root as usize;
    document.nodes[root].props = vec![Prop { key, value: PropValue::Constant(Value::Int(7)) }];
    let bytes = file::write(&document);
    let found: Vec<usize> = (0..bytes.len() - 2).filter(|&i| bytes[i..i + 3] == [1, key as u8, 0]).collect();
    assert_eq!(found.len(), 1, "{bytes:?}");
    (bytes, found[0] + 2)
}

#[test]
fn a_key_beyond_the_first_byte_needs_format_4() {
    assert!(PropKey::ALL.len() <= file::ENCODABLE_KEYS);
    let (bytes, tag) = with_one_key(PropKey::LayoutDirection);
    assert_eq!(bytes[4..6], 3u16.to_le_bytes(), "a page without one stays in format 3");
    let mut wide = bytes.clone();
    wide[tag] |= 1 << file::VALUE_TAG_BITS;
    assert!(file::read(&wide).is_err(), "format 3 has no high key bits");
    wide[4..6].copy_from_slice(&4u16.to_le_bytes());
    assert!(file::read(&wide).is_err(), "no key is that high");
    let mut narrow = bytes.clone();
    narrow[4..6].copy_from_slice(&4u16.to_le_bytes());
    assert_eq!(file::write(&file::read(&narrow).unwrap()), bytes);
    for version in [2u16, 6] {
        narrow[4..6].copy_from_slice(&version.to_le_bytes());
        assert!(file::read(&narrow).is_err(), "format {version}");
    }
}

#[test]
fn a_page_with_a_key_beyond_the_first_byte_round_trips_in_format_4() {
    assert!(PropKey::FlipsForRightToLeft as usize > 255);
    let document = with_nothing_extra(
        "extern image arrow\ncomponent Page { Image(.arrow).frame(width: 16, height: 16).mirrored() }",
    );
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 4u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(dump(&read, &[]), dump(&document, &[]));
    assert_eq!(file::write(&read), bytes);
    let mut old = bytes.clone();
    old[4..6].copy_from_slice(&3u16.to_le_bytes());
    assert!(file::read(&old).is_err(), "format 3 can't hold it");
}

#[test]
fn a_page_written_in_format_5_loads_and_is_written_back_byte_for_byte() {
    let source = fs::read_to_string(format().join("v5.loom")).unwrap().replace("\r\n", "\n");
    let mut document = old_compiled(&source);
    document.extra = Some(Box::new(Extra { needed: [0].into(), ..Extra::default() }));
    let bytes = fs::read(format().join("v5.page")).unwrap();
    assert_eq!(bytes[4..6], 5u16.to_le_bytes());
    assert_eq!(file::write(&file::read(&bytes).unwrap()), bytes);
    assert_eq!(file::write(&document), bytes);
}

#[test]
fn a_page_written_in_format_6_loads_and_is_written_back_byte_for_byte() {
    let source = fs::read_to_string(format().join("v6.loom")).unwrap().replace("\r\n", "\n");
    let mut document = old_compiled(&source);
    let is_index = |i: &Instr| matches!(i, Instr::Index | Instr::LocalIndex(..));
    let ats = document.exprs.iter().map(|e| e.code.iter().position(is_index));
    let codes = ats.enumerate().filter_map(|(expr, at)| Some(FaultCode::Index { expr: expr as i32, at: at? as u32 }));
    let first = source.lines().position(|line| line.contains("rows[first]")).unwrap() as u32 + 1;
    let places: Vec<FaultPlace> = codes
        .zip(first..)
        .map(|(code, line)| FaultPlace { code, component: "Row".into(), file: "v6.loom".into(), line })
        .collect();
    assert_eq!(places.len(), 4);
    document.extra = Some(Box::new(Extra { places: places.into(), ..Extra::default() }));
    let bytes = fs::read(format().join("v6.page")).unwrap();
    assert_eq!(bytes[4..6], 6u16.to_le_bytes());
    assert_eq!(file::write(&file::read(&bytes).unwrap()), bytes);
    assert_eq!(file::write(&document), bytes);
}

#[test]
fn an_action_that_ends_its_earlier_run_needs_format_5() {
    let page = |overlap: &str| {
        with_nothing_extra(&format!("component Page {{ Text(\"x\").onTap({overlap}: true) {{ await sleep(1) }} }}"))
    };
    let mut document = page("exclusive");
    let action = document.actions.iter().position(|action| action.overlap == Overlap::Exclusive).unwrap();
    let exclusive = file::write(&document);
    assert_eq!(exclusive[4..6], 3u16.to_le_bytes());
    document.actions[action].overlap = Overlap::Latest;
    assert_eq!(document.actions, page("latest").actions);
    let latest = file::write(&document);
    assert_eq!(latest[4..6], 5u16.to_le_bytes());
    let read = file::read(&latest).unwrap();
    assert_eq!((read.actions[action].overlap, &read.extra), (Overlap::Latest, &None));
    assert_eq!(file::write(&read), latest);
    let mut old = exclusive.clone();
    let at = (6..old.len()).find(|&i| latest[i] != old[i]).unwrap();
    old[at] = 2;
    assert_eq!(file::read(&old).unwrap_err().message, "bad action", "format 3 can't hold it");
}

fn plain() -> Document {
    let mut document = with_nothing_extra(
        r#"extern source tick(every: number) -> number

component Page {
    state user = ""
    state title = ""
    state n = 0
    state ticks: number = 0 from tick(100)
    public func add(by: int) { withAnimation(.easeOut(0.3)) { n += by } }

    VStack { Text(user); Text(title).onTap { n = 0 } }
}"#,
    );
    assert!(sets_curve(&mut document, None));
    document
}

fn change(source: i32, action: i32) -> Change {
    Change { source, action, takes_values: false }
}

#[test]
fn a_curve_for_changes_needs_format_5() {
    let mut document = with_nothing_extra(
        "component Page { state n = 0; Text(\"x\").onTap { withAnimation(.easeOut(0.4)) { n = 1 } } }",
    );
    assert!(sets_curve(&mut document, None));
    let timed = file::write(&document);
    assert_eq!(timed[4..6], 3u16.to_le_bytes());
    assert!(sets_curve(&mut document, Some(0)));
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 5u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(read.actions, document.actions);
    assert_eq!(file::write(&read), bytes);
    let mut old = bytes.clone();
    old[4..6].copy_from_slice(&4u16.to_le_bytes());
    assert_eq!(file::read(&old).unwrap_err().message, "bad action op", "format 4 can't hold it");
    sets_curve(&mut document, Some(1000));
    let refused = file::read(&file::write(&document)).unwrap_err().message;
    assert!(refused.contains("index 1000 is out of range"), "{refused}");
}

fn sets_curve(document: &mut Document, expr: Option<i32>) -> bool {
    let mut found = false;
    for op in document.actions.iter_mut().flat_map(|a| &mut a.ops) {
        if let ActionOp::Animate { curve, .. } = op {
            *curve = expr;
            found = true;
        }
    }
    found
}

fn extended() -> Document {
    let mut document = plain();
    assert!(sets_curve(&mut document, Some(0)));
    for action in &mut document.actions {
        action.overlap = Overlap::Latest;
    }
    let changes = vec![change(0, 0), Change { takes_values: true, ..change(0, 1) }];
    document.handlers[0].name = ".link".into();
    document.extra = Some(Box::new(Extra {
        needed: [1, 0].into(),
        first: [FirstValue { slot: 2, expr: 0 }].into(),
        changes,
        own_names: true,
        time: Some(3),
        sleeps_give_nothing: true,
        ..Extra::default()
    }));
    document
}

#[test]
fn a_page_that_needs_states_round_trips_in_format_5() {
    let document = extended();
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 5u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(read.extra, document.extra);
    assert_eq!(dump(&read, &[]), dump(&document, &[]));
    assert_eq!(file::write(&read), bytes);
    for version in [3u16, 4] {
        let mut old = bytes.clone();
        old[4..6].copy_from_slice(&version.to_le_bytes());
        assert!(file::read(&old).is_err(), "format {version} can't hold it");
    }
    let mut newer = bytes.clone();
    newer[4..6].copy_from_slice(&8u16.to_le_bytes());
    assert_eq!(file::read(&newer).unwrap_err().to_string(), "version 8 isn't supported at byte 4");
}

fn place(code: FaultCode, line: u32) -> FaultPlace {
    FaultPlace { code, component: "Row".into(), file: "rows.loom".into(), line }
}

fn with_an_index() -> (Document, i32) {
    let mut document = extended();
    document.actions.swap(0, 1);
    let index = Expr::new(vec![Instr::Slot(0), Instr::Push(Value::Int(9)), Instr::Index]);
    document.exprs.push(index);
    let expr = document.exprs.len() as i32 - 1;
    let write = ActionOp::SetIndex { slot: 0, index: 0, expr: 0 };
    document.actions[0].ops = vec![ActionOp::IfElse {
        cond: 0,
        then: vec![write.clone(), ActionOp::Toggle { slot: 0 }],
        otherwise: vec![write],
    }];
    assert!(sets_curve(&mut document, Some(0)), "the file still has a curve");
    (document, expr)
}

#[test]
fn a_page_that_says_where_its_mistakes_can_be_needs_format_6() {
    let (mut document, expr) = with_an_index();
    let without = file::write(&document);
    assert_eq!(without[4..6], 5u16.to_le_bytes());
    document.extra.as_mut().unwrap().places = [
        place(FaultCode::Index { expr, at: 2 }, 12),
        place(FaultCode::Write { action: 0, op: 1 }, 1),
        FaultPlace { component: "".into(), ..place(FaultCode::Write { action: 0, op: 3 }, 90_000) },
        place(FaultCode::Loop { action: 1 }, 7),
    ]
    .into();
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 6u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(read.extra, document.extra);
    assert_eq!(file::write(&read), bytes);
    let dumped = dump(&read, &[]);
    assert!(dumped.contains(&format!("\nplace index {expr} 2 \"Row\" \"rows.loom\" 12\nplace write 0 1")), "{dumped}");
    assert!(dumped.ends_with("\nplace loop 1 \"Row\" \"rows.loom\" 7"), "{dumped}");
    let mut older = bytes.clone();
    older[4..6].copy_from_slice(&5u16.to_le_bytes());
    assert!(file::read(&older).is_err());

    document.extra.as_mut().unwrap().places = [].into();
    assert_eq!(file::write(&document), without);
}

#[test]
fn a_place_has_an_index_a_write_or_an_action() {
    let (mut document, expr) = with_an_index();
    let (exprs, actions) = (document.exprs.len() as i32, document.actions.len() as i32);
    for (code, why) in [
        (FaultCode::Index { expr, at: 1 }, "a place with no index or call"),
        (FaultCode::Index { expr, at: 3 }, "a place with no index or call"),
        (FaultCode::Index { expr: exprs, at: 0 }, "is out of range"),
        (FaultCode::Write { action: 0, op: 0 }, "a place with no write"),
        (FaultCode::Write { action: 0, op: 2 }, "a place with no write"),
        (FaultCode::Write { action: 0, op: 4 }, "a place with no write"),
        (FaultCode::Write { action: actions, op: 0 }, "is out of range"),
        (FaultCode::Loop { action: actions }, "is out of range"),
        (FaultCode::Expression { expr: exprs }, "is out of range"),
    ] {
        document.extra.as_mut().unwrap().places = [place(code, 1)].into();
        let refused = file::read(&file::write(&document)).unwrap_err().to_string();
        assert!(refused.contains(why), "{code:?}: {refused}");
    }
}

#[test]
fn a_mistake_has_one_place_and_a_line() {
    let (mut document, expr) = with_an_index();
    for code in [
        FaultCode::Index { expr, at: 2 },
        FaultCode::Write { action: 0, op: 1 },
        FaultCode::Loop { action: 1 },
        FaultCode::Expression { expr },
    ] {
        for (places, why) in [
            (vec![place(code, 0)], "a place with no line"),
            (vec![place(code, 1), place(code, 2)], "two places for one mistake"),
            (vec![place(code, 1), place(code, 1)], "two places for one mistake"),
        ] {
            document.extra.as_mut().unwrap().places = places.into();
            let refused = file::read(&file::write(&document)).unwrap_err().to_string();
            assert!(refused.contains(why), "{code:?}: {refused}");
        }
    }
}

#[test]
fn a_place_has_a_file_name_of_4_kilobytes_at_most() {
    let (mut document, expr) = with_an_index();
    let mut read = |bytes: usize| {
        let file = "é".repeat(bytes / 2) + &"a".repeat(bytes % 2);
        let place = FaultPlace { file: file.into(), ..place(FaultCode::Index { expr, at: 2 }, 1) };
        document.extra.as_mut().unwrap().places = [place].into();
        file::read(&file::write(&document))
    };
    assert_eq!(read(4096).unwrap().extra.unwrap().places[0].file.len(), 4096);
    let refused = read(4097).unwrap_err().to_string();
    assert!(refused.contains("a place in a file with too long a name"), "{refused}");
}

fn with_components() -> Document {
    let source = "// converted
environment gap: int = 4
component Inner(title: string) {
    event done(title: string)
    state n = once(title.count())
    state isOpen = false
    let both = \"\\(title) \\(n) \\(env.gap)\"
    HStack {
        Text(both).onTap { n = n + 1 }
        if isOpen { Text(both) } else { Text(title).onTap { withAnimation(.ease(0.3)) { isOpen = !isOpen } } }
        Text(\"done\").onTap { emit done(title) }
    }
}
component Outer(all: [int]) {
    state last = \"\"
    VStack { for i in all key i { Inner(title: \"\\(i)\\(last)\") } Text(\"all\").onTap { last = \"!\" } }
}
component Main(all: [int] = [1, 2]) {
    VStack { Outer(all: all) Inner(title: \"a\") }
}";
    let options = next::Options { component: Some("Main"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|error| panic!("{error}")).document
}

#[test]
fn a_page_with_components_round_trips_in_format_7() {
    let document = with_components();
    assert_eq!(document.components().len(), 2);
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 7u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(read.extra, document.extra);
    assert_eq!(dump(&read, &[]), dump(&document, &[]));
    assert_eq!(file::write(&read), bytes);
    let mut older = bytes.clone();
    older[4..6].copy_from_slice(&6u16.to_le_bytes());
    assert!(file::read(&older).is_err());
}

fn refused(change: impl FnOnce(&mut Document)) -> String {
    let mut document = with_components();
    change(&mut document);
    file::read(&file::write(&document)).err().map_or_else(|| "it loads".into(), |error| error.to_string())
}

fn uses(document: &Document) -> Vec<usize> {
    (0..document.nodes.len()).filter(|&n| document.nodes[n].kind == NodeKind::Component).collect()
}

fn root_of(document: &Document, component: usize) -> usize {
    document.components()[component].root as usize
}

fn with_an_op(document: &mut Document, op: ActionOp) {
    let n = root_of(document, 0);
    let action = document.actions.len() as i32;
    document.actions.push(Action { ops: vec![op], overlap: Overlap::Together });
    document.nodes[n].props.push(Prop::new(PropKey::OnTap, PropValue::Action(action)));
}

#[test]
fn a_component_holds_only_what_it_can_have() {
    type Change = fn(&mut Document);
    let changes: [(Change, &str); 10] = [
        (
            |d| {
                let used = uses(d)[0];
                d.nodes[used].props.pop();
            },
            "bad use of a component",
        ),
        (
            |d| {
                let used = uses(d)[0];
                d.nodes[used].props[0].value = PropValue::Constant(Value::Int(2));
            },
            "bad use of a component",
        ),
        (
            |d| {
                let inside = uses(d).into_iter().find(|&n| d.nodes[n].component() == Some(0)).unwrap();
                d.nodes[inside].props[0].value = PropValue::Constant(Value::Int(1));
            },
            "a component can't hold this view",
        ),
        (
            |d| {
                let n = root_of(d, 0);
                d.nodes[n].kind = NodeKind::ForEach;
            },
            "a component without a view of its own",
        ),
        (
            |d| {
                let n = root_of(d, 0);
                d.nodes[n].kind = NodeKind::List;
            },
            "a component can't hold this view",
        ),
        (
            |d| {
                let n = root_of(d, 0);
                d.nodes[n].props.push(Prop::new(PropKey::Binding, PropValue::Binding(1)));
            },
            "a component can't bind this",
        ),
        (
            |d| {
                let slot = d.components()[0].count() as i32;
                with_an_op(d, ActionOp::Toggle { slot });
            },
            "a state that isn't there",
        ),
        (|d| with_an_op(d, ActionOp::CancelTimer { expr: 0 }), "a component can't wait"),
        (
            |d| {
                with_an_op(d, ActionOp::Toggle { slot: 0 });
                d.actions.last_mut().unwrap().overlap = Overlap::Latest;
            },
            "a component can't wait",
        ),
        (
            |d| {
                d.exprs.push(Expr::new(vec![Instr::PageSlot(0)]));
                let (root, expr) = (d.root as usize, d.exprs.len() as i32 - 1);
                d.nodes[root].props.push(Prop::new(PropKey::Opacity, PropValue::Expr(expr)));
            },
            "the page reads its own state from outside",
        ),
    ];
    for (n, (change, why)) in changes.into_iter().enumerate() {
        let refused = refused(change);
        assert!(refused.contains(why), "{n}: {refused}, and not {why}");
    }
    assert_eq!(refused(|d| with_an_op(d, ActionOp::Toggle { slot: 1 })), "it loads");
}

#[test]
fn a_page_that_needs_nothing_stays_in_format_3() {
    let mut document = plain();
    let bytes = file::write(&document);
    assert_eq!(bytes[4..6], 3u16.to_le_bytes());
    document.extra = Some(Box::default());
    assert_eq!(file::write(&document), bytes);
    let mut longer = bytes.clone();
    longer[4..6].copy_from_slice(&5u16.to_le_bytes());
    longer.extend([0, 0, 0, 0, 0, 0]);
    assert_eq!(file::write(&file::read(&longer).unwrap()), bytes);
}

#[test]
fn a_page_with_names_of_its_own_needs_format_5() {
    let mut document = plain();
    document.extra = Some(Box::new(Extra { own_names: true, ..Extra::default() }));
    let mut bytes = file::write(&document);
    assert_eq!(bytes[4..6], 5u16.to_le_bytes());
    let read = file::read(&bytes).unwrap();
    assert_eq!(read.extra, document.extra);
    assert_eq!(file::write(&read), bytes);
    assert!(dump(&read, &[]).ends_with("\nown names"));
    let at = bytes.len() - 3;
    bytes[at] = 2;
    assert_eq!(file::read(&bytes).unwrap_err().message, "bad names");
}

#[test]
fn a_page_with_names_of_its_own_can_have_the_engine_s_handlers() {
    let own_names = Extra { own_names: true, ..Extra::default() };
    let silent = Extra { sleeps_give_nothing: true, ..Extra::default() };
    let named = |name: &str, extra: Option<&Extra>| {
        let mut document = plain();
        document.handlers[0].name = name.into();
        document.extra = extra.map(|e| Box::new(e.clone()));
        file::write(&document)
    };
    for name in [".change", ".link", ".loadMore", ".fieldKey", ".key", ".keyUp"] {
        let bytes = named(name, Some(&own_names));
        let read = file::read(&bytes).unwrap();
        assert_eq!(&*read.handlers[0].name, name);
        assert_eq!(file::write(&read), bytes);
        for (extra, version) in [(None, 3u16), (None, 4), (Some(&silent), 5)] {
            let mut bytes = named(name, extra);
            bytes[4..6].copy_from_slice(&version.to_le_bytes());
            assert_eq!(file::read(&bytes).unwrap_err().message, "bad handler name", "{name} in format {version}");
        }
    }
    for name in [".", "..link", ".link.", ".Link", ".load", "a.link", "link."] {
        let refused = file::read(&named(name, Some(&own_names))).unwrap_err();
        assert_eq!(refused.message, "bad handler name", "{name}");
    }
}

#[test]
fn the_state_with_the_time_has_no_other_value() {
    let mut document = plain();
    let first = vec![FirstValue { slot: 2, expr: 0 }];
    for (time, refused) in [
        (0, None),
        (4, Some("5 is over the limit of 4")),
        (1, Some("the state with the time has another value")),
        (2, Some("the state with the time has another value")),
    ] {
        let extra = Extra { needed: [1].into(), first: first.clone().into(), time: Some(time), ..Extra::default() };
        document.extra = Some(Box::new(extra));
        let bytes = file::write(&document);
        assert_eq!(bytes[4..6], 5u16.to_le_bytes());
        match (file::read(&bytes), refused) {
            (Ok(read), None) => assert_eq!(read.extra, document.extra),
            (Err(error), Some(why)) => assert_eq!(error.message, why),
            (read, _) => panic!("{time}: {:?}", read.err()),
        }
    }
}

#[test]
fn a_file_can_only_need_states_it_has() {
    let mut document = extended();
    let exprs = document.exprs.len() as i32;
    let first = |slot, expr| vec![FirstValue { slot, expr }];
    let actions = document.actions.len() as i32;
    for (needed, first, changes, why) in [
        (vec![4], vec![], vec![], "index 4 is out of range 4"),
        (vec![], first(4, 0), vec![], "index 4 is out of range 4"),
        (vec![], first(0, exprs), vec![], "is out of range"),
        (vec![1], first(1, 0), vec![], "a state the page needs has a first value"),
        (vec![], vec![], vec![change(1, 0)], "index 1 is out of range 1"),
        (vec![], vec![], vec![change(0, actions)], "is out of range"),
    ] {
        let (needed, first) = (needed.into(), first.into());
        document.extra = Some(Box::new(Extra { needed, first, changes, ..Extra::default() }));
        let refused = file::read(&file::write(&document)).unwrap_err().to_string();
        assert!(refused.contains(why), "{refused}");
    }
}
