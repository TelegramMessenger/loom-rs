use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use loom_compiler::dump::{dump, value as print};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile, next};
use loom_page::machine::{Machine, Program};
use loom_page::{Document, Record, Value, vm};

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

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

struct Page {
    path: PathBuf,
    source: String,
    prelude: Option<Prelude>,
    corpus: bool,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn loom_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "loom") && !p.ends_with("prelude.loom"))
        .collect();
    files.sort();
    files
}

fn pages() -> Vec<Page> {
    let mut pages = Vec::new();
    let mut folders: Vec<PathBuf> =
        fs::read_dir(root().join("compiler/pages")).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    for folder in folders {
        let prelude_path = folder.join("prelude.loom");
        for path in loom_files(&folder) {
            let prelude =
                prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
            let source = fs::read_to_string(&path).unwrap();
            pages.push(Page { path, source, prelude, corpus: true });
        }
    }
    for folder in [root().join("interpreter/pages"), root().join("benchmarks")] {
        for path in loom_files(&folder) {
            let source = fs::read_to_string(&path).unwrap();
            pages.push(Page { path, source, prelude: None, corpus: false });
        }
    }
    pages
}

const NUMBERS: [&str; 10] = ["0", "1", "-1", "2", "0.5", "-0.0", "1e300", "9223372036854775807", "100000", "33"];
const OPERATORS: [&str; 14] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "&&", "||", "??"];

fn tokens(source: &str) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let start = i;
        if c.is_ascii_alphanumeric() || c == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.') {
                i += 1;
            }
        } else if b"+-*/%<>=!&|?.".contains(&c) {
            while i < bytes.len() && b"+-*/%<>=!&|?.".contains(&bytes[i]) {
                i += 1;
            }
        } else {
            i += 1;
            continue;
        }
        spans.push((start, i));
    }
    spans
}

fn mutate(source: &str, random: &mut Random) -> String {
    let mut text = source.to_string();
    for _ in 0..1 + random.below(2) {
        let spans = tokens(&text);
        if spans.is_empty() {
            break;
        }
        let (start, end) = *random.pick(&spans);
        let token = text[start..end].to_string();
        let first = token.as_bytes()[0];
        let alike: Vec<(usize, usize)> = spans
            .iter()
            .copied()
            .filter(|(s, _)| text.as_bytes()[*s].is_ascii_digit() == first.is_ascii_digit())
            .collect();
        let replacement = if first.is_ascii_digit() {
            match random.below(2) {
                0 => random.pick(&NUMBERS).to_string(),
                _ => {
                    let (s, e) = *random.pick(&alike);
                    text[s..e].to_string()
                }
            }
        } else if !first.is_ascii_alphanumeric() && first != b'_' {
            random.pick(&OPERATORS).to_string()
        } else {
            match random.below(10) {
                0 => {
                    let lines: Vec<&str> = text.split('\n').collect();
                    let at = random.below(lines.len());
                    let mut rest = lines.clone();
                    rest.remove(at);
                    text = rest.join("\n");
                    continue;
                }
                _ => {
                    let (s, e) = *random.pick(&alike);
                    text[s..e].to_string()
                }
            }
        };
        text.replace_range(start..end, &replacement);
    }
    text
}

fn value(random: &mut Random, depth: usize) -> Value {
    match random.below(if depth == 0 { 7 } else { 9 }) {
        0 => Value::Null,
        1 => Value::Bool(random.below(2) == 0),
        2 => Value::Int(*random.pick(&[0, 1, -1, 2, 7, 400, i64::MAX, i64::MIN])),
        3 => Value::Double(*random.pick(&[0.5, -0.0, 1.5, f64::NAN, f64::INFINITY, 1e300, 1.0 / 60.0])),
        4 => Value::string(random.pick(&["", "a", "Ann Lee", "4", "b", "héllo wörld"])),
        5 => Value::Int(random.below(20) as i64),
        6 => Value::string(&"ab".repeat(random.below(200))),
        7 => Value::List(Rc::new((0..random.below(6)).map(|_| value(random, depth - 1)).collect())),
        _ => {
            let names = ["x", "y", "id", "name", "text", "count", "k", "a"];
            let pairs: Vec<(Rc<str>, Value)> =
                (0..random.below(5)).map(|_| (Rc::from(*random.pick(&names)), value(random, depth - 1))).collect();
            Value::Record(Record::from_pairs(pairs))
        }
    }
}

fn options<'a>(page: &'a Page, corpus: &'a Libraries, standard: &'a Libraries) -> Options<'a> {
    Options {
        prelude: page.prelude.as_ref(),
        libraries: if page.corpus { corpus } else { standard },
        resolver: None,
        source_id: page.path.to_str(),
        lints: false,
        pixels: false,
    }
}

fn run(iterations: usize) -> (usize, usize, usize) {
    let mut corpus = Libraries::standard();
    for entry in fs::read_dir(root().join("compiler/libraries")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "json") {
            corpus.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
        }
    }
    let standard = Libraries::standard();
    let compiles = |page: &Page| match compile(&page.source, &options(page, &corpus, &standard)) {
        Ok(_) => true,
        Err(e) if next::is_converted(&page.source) => panic!("{}: {e}", page.path.display()),
        Err(_) => false,
    };
    let pages: Vec<Page> = pages().into_iter().filter(compiles).collect();
    assert!(pages.len() > 20, "only {} pages compile", pages.len());
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut compiled = 0;
    let mut converted = 0;
    let mut compared = 0;
    let mut stack = Vec::new();
    for iteration in 0..iterations * 4 {
        if compiled == iterations / 3 {
            break;
        }
        let page = random.pick(&pages);
        let source = mutate(&page.source, &mut random);
        let Ok(result) = compile(&source, &options(page, &corpus, &standard)) else { continue };
        let document = result.document;
        compiled += 1;
        converted += usize::from(next::is_converted(&page.source));
        let program = Program::prepare(&document.exprs);
        let mut machine = Machine::new(&program);
        let initial: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
        for index in 0..document.exprs.len() {
            for round in 0..2 {
                let slots: Vec<Value> =
                    if round == 0 { initial.clone() } else { initial.iter().map(|_| value(&mut random, 2)).collect() };
                let locals: Vec<Value> = (0..random.below(8)).map(|_| value(&mut random, 2)).collect();
                let mut expected_work = 0;
                let expected = vm::eval_in(
                    &document.exprs[index],
                    &slots,
                    &locals,
                    &document.exprs,
                    &mut expected_work,
                    &mut stack,
                );
                let mut work = 0;
                let actual = machine.eval(&program, &document.exprs, index, &slots, &locals, &mut work);
                compared += 1;
                assert!(
                    shown(&expected) == shown(&actual) && expected_work == work,
                    "iteration {iteration}, expression {index}: expected {} in {expected_work}, got {} in {work}\nslots {slots:?}\nlocals {locals:?}\n{}",
                    print(&expected),
                    print(&actual),
                    dump(&document, &[])
                );
            }
        }
    }
    (compiled, converted, compared)
}

fn shown(value: &Value) -> String {
    print(value).replace("dfff8000000000000", "d7ff8000000000000")
}

#[test]
fn mutated_pages_run_the_same_on_both_interpreters() {
    let iterations: usize = std::env::var("LOOM_FUZZ_ITERATIONS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(if cfg!(debug_assertions) { 1_500 } else { 6_000 });
    let (compiled, converted, compared) =
        std::thread::Builder::new().stack_size(256 << 20).spawn(move || run(iterations)).unwrap().join().unwrap();
    assert!(compiled == iterations / 3, "only {compiled} of {} mutated pages compiled", iterations * 4);
    assert!(converted > compiled / 4, "only {converted} of {compiled} were in the new language");
    assert!(compared > compiled * 10, "only {compared} expressions compared");
}

fn written(source: &str) -> Document {
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

#[test]
fn integer_arithmetic_stays_integer_on_both_interpreters() {
    let document = written(
        r#"component Page {
            state n = 3
            func gap() -> int { return n + 5 - 15 + 14 }
            Text("x").frame(width: gap(), height: n * 2 - 1 + n)
        }"#,
    );
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let slots = [Value::Int(3)];
    let mut stack = Vec::new();
    let mut answers = Vec::new();
    for index in 0..document.exprs.len() {
        let (mut a, mut b) = (0, 0);
        let expected = vm::eval_in(&document.exprs[index], &slots, &[], &document.exprs, &mut a, &mut stack);
        let actual = machine.eval(&program, &document.exprs, index, &slots, &[], &mut b);
        assert_eq!(print(&expected), print(&actual), "expression {index}");
        answers.push(print(&actual));
    }
    assert!(answers.contains(&"7".to_string()) && answers.contains(&"8".to_string()), "{answers:?}");
}

fn stops_together(functions: &str, call: &str) {
    let document = written(&format!(
        "type Row {{ y: int }}
        type One {{ u: int }}
        type Two {{ u: int, w: int }}
        component Page {{
            state out = 0
            {functions}
            public func step() {{ out = range(100000).reduce(0, (s, i) => s + {call}) }}
            Text(\"x\")
        }}"
    ));
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let mut stack = Vec::new();
    let slots = [Value::Int(0)];
    for allowance in vm::STEP_LIMIT..vm::STEP_LIMIT + 40 {
        machine.allow(allowance);
        for index in 0..document.exprs.len() {
            let (mut a, mut b) = (0, 0);
            let expected = vm::eval_allowing(
                &document.exprs[index],
                &slots,
                &[],
                &document.exprs,
                &mut a,
                &mut stack,
                allowance,
                &mut loom_page::host::NoHost,
            );
            let actual = machine.eval(&program, &document.exprs, index, &slots, &[], &mut b);
            assert_eq!(
                (print(&expected), a),
                (print(&actual), b),
                "allowance {allowance}, expression {index}\n{}",
                dump(&document, &[])
            );
        }
    }
}

#[test]
fn the_step_limit_stops_both_interpreters_after_a_field_read_in_arithmetic() {
    stops_together("func f(e: Row) -> int { let q = One(u: e.y); return q.u * 2 }", "f(Row(y: i))");
}

#[test]
fn the_step_limit_stops_both_interpreters_inside_arithmetic_on_fields() {
    stops_together("func f(e: Row) -> int { let q = Two(u: 0, w: e.y); return q.u * 2 + q.w }", "f(Row(y: i))");
}
