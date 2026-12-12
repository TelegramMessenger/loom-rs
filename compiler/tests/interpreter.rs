use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use loom_compiler::dump::{fnv, value as print};
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, Prelude, compile};
use loom_page::machine::{Machine, Program};
use loom_page::{Expr, Instr, Record, Value, vm};

const LOCALE: [&str; 8] = [
    "formatNumber",
    "formatCurrency",
    "formatDate",
    "relativeDate",
    "formatFileSize",
    "formatDuration",
    "dateFormat",
    "dateDayRange",
];

const MATHS: [&str; 5] = ["sin", "cos", "tan", "atan2", "pow"];

const REFUSED: [&str; 6] = [
    "bubble-letters",
    "demos-games-mossling",
    "demos-games-pebblemill",
    "message-finder",
    "recipes-chat.recipe",
    "recipes-profile.recipe",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn inputs() -> Vec<Vec<Value>> {
    let record =
        |pairs: Vec<(&str, Value)>| Value::Record(Record::from_pairs(pairs.into_iter().map(|(k, v)| (Rc::from(k), v))));
    let list = |items: Vec<Value>| Value::List(Rc::new(items));
    vec![
        vec![Value::Int(2), Value::Int(3)],
        vec![Value::Double(0.5), Value::Double(-1.25)],
        vec![Value::Int(i64::MAX), Value::Int(2)],
        vec![Value::Null, Value::Bool(true)],
        vec![Value::string("4"), Value::Int(0)],
        vec![Value::Double(f64::NAN), Value::Int(1)],
        vec![list(vec![Value::Int(1)]), record(vec![("k", Value::Int(1))])],
        vec![Value::Int(-3), Value::Double(7.5)],
        vec![Value::Double(1.0 / 60.0), Value::Int(400)],
        vec![
            record(vec![
                ("x", Value::Double(1.5)),
                ("y", Value::Int(2)),
                ("id", Value::Int(7)),
                ("name", Value::string("Ann Lee")),
                ("text", Value::string("Hi there")),
            ]),
            Value::Int(4),
        ],
        vec![list(vec![Value::string("a"), Value::string("b"), Value::string("c")]), Value::string("b")],
    ]
}

fn reaches(i: usize, names: &[&str], exprs: &[Expr], seen: &mut HashSet<usize>) -> bool {
    if i >= exprs.len() || !seen.insert(i) {
        return false;
    }
    exprs[i].code.iter().any(|instr| match instr {
        Instr::Call(b, _) => names.contains(&b.name()),
        Instr::Apply(f, _) | Instr::Each(_, f, _) => reaches(*f as usize, names, exprs, seen),
        _ => false,
    })
}

fn shown(v: &Value) -> String {
    let text = print(v);
    if text.len() <= 160 { text } else { format!("#{}/{}", fnv(&text), text.len()) }
}

struct Answers {
    text: String,
    machine: String,
    prepared: usize,
    total: usize,
    maths: HashSet<String>,
}

fn answers(source: &str, prelude: Option<&Prelude>, libraries: &Libraries) -> Option<Answers> {
    let options = Options { prelude, libraries, resolver: None, source_id: None, lints: false };
    let document = compile(source, &options).ok()?.document;
    let initial: Vec<Value> = document.state.iter().map(|s| s.initial.clone()).collect();
    let mut out = Vec::new();
    let mut machine_out = Vec::new();
    let mut maths = HashSet::new();
    let mut stack = Vec::new();
    let program = Program::prepare(&document.exprs);
    let mut machine = Machine::new(&program);
    let prepared = (0..document.exprs.len()).filter(|&i| program.is_prepared(i)).count();
    for (i, expr) in document.exprs.iter().enumerate() {
        if reaches(i, &MATHS, &document.exprs, &mut HashSet::new()) {
            maths.insert(i.to_string());
        }
        if reaches(i, &LOCALE, &document.exprs, &mut HashSet::new()) {
            out.push(format!("{i}: locale"));
            machine_out.push(format!("{i}: locale"));
            continue;
        }
        for (j, input) in inputs().iter().enumerate() {
            let locals: Vec<Value> = (0..8).map(|n| input[n % input.len()].clone()).collect();
            let replaced: Vec<Value> = (0..initial.len()).map(|n| input[n % input.len()].clone()).collect();
            for (k, slots) in [&initial, &replaced].into_iter().enumerate() {
                let mut work = 0;
                let value = vm::eval_in(expr, slots, &locals, &document.exprs, &mut work, &mut stack);
                out.push(format!("{i} {}: {} {work}", j * 2 + k, shown(&value)));
                let mut work = 0;
                let value = machine.eval(&program, &document.exprs, i, slots, &locals, &mut work);
                machine_out.push(format!("{i} {}: {} {work}", j * 2 + k, shown(&value)));
            }
        }
    }
    Some(Answers {
        text: out.join("\n") + "\n",
        machine: machine_out.join("\n") + "\n",
        prepared,
        total: document.exprs.len(),
        maths,
    })
}

fn page(folder: &str, name: &str) -> PathBuf {
    match folder {
        "benchmarks" => root().join("benchmarks").join(format!("{name}.loom")),
        "pages" => root().join("interpreter/pages").join(format!("{name}.loom")),
        _ => root().join("compiler/pages").join(folder).join(format!("{name}.loom")),
    }
}

fn run() -> (Vec<String>, usize, usize) {
    let mut corpus = Libraries::standard();
    let mut manifests: Vec<PathBuf> = fs::read_dir(root().join("compiler/libraries"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    manifests.sort();
    for path in manifests {
        corpus.declare(Library::from_json(&fs::read_to_string(&path).unwrap()).unwrap());
    }
    let standard = Libraries::standard();
    let written = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("answers");
    let mut failures = Vec::new();
    let mut compared = 0;
    let mut prepared = 0;
    let mut total = 0;
    let mut folders: Vec<PathBuf> =
        fs::read_dir(root().join("interpreter/answers")).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    for folder in folders {
        let folder_name = folder.file_name().unwrap().to_string_lossy().into_owned();
        let mut files: Vec<PathBuf> = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for file in files {
            let name = file.file_stem().unwrap().to_string_lossy().into_owned();
            let path = page(&folder_name, &name);
            let source = fs::read_to_string(&path).unwrap();
            let prelude_path = path.parent().unwrap().join("prelude.loom");
            let prelude =
                prelude_path.exists().then(|| Prelude::parse(&fs::read_to_string(&prelude_path).unwrap()).unwrap());
            let libraries = if path.starts_with(root().join("compiler")) { &corpus } else { &standard };
            let Some(actual) = answers(&source, prelude.as_ref(), libraries) else {
                if !REFUSED.contains(&name.as_str()) {
                    failures.push(format!("{folder_name}/{name}: doesn't compile"));
                }
                continue;
            };
            fs::create_dir_all(written.join(&folder_name)).unwrap();
            fs::write(written.join(&folder_name).join(format!("{name}.txt")), &actual.text).unwrap();
            let expected = fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
            prepared += actual.prepared;
            total += actual.total;
            for (engine, text) in [("vm.rs", &actual.text), ("machine", &actual.machine)] {
                for (a, e) in text.lines().zip(expected.lines()) {
                    compared += 1;
                    let expr = a.split([' ', ':']).next().unwrap_or("");
                    if a != e
                        && (cfg!(all(target_vendor = "apple", target_arch = "aarch64")) || !actual.maths.contains(expr))
                    {
                        failures.push(format!("{folder_name}/{name}, {engine}: expected `{e}`, got `{a}`"));
                    }
                }
                if text.lines().count() != expected.lines().count() {
                    failures.push(format!("{folder_name}/{name}, {engine}: a different number of lines"));
                }
            }
        }
    }
    assert!(compared > 20_000, "only {compared} answers compared");
    (failures, prepared, total)
}

#[test]
fn both_interpreters_give_swifts_answers() {
    let (failures, prepared, total) =
        std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
    assert!(total > 500 && prepared == total, "only {prepared} of {total} expressions run on the machine");
    assert!(
        failures.is_empty(),
        "{} differ:\n{}",
        failures.len(),
        failures.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
