mod literals;
mod pages;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use literals::{Literal, literals, written};
use loom_convert::app::App;
use loom_convert::old::read::read;
use loom_convert::old::tree::Item;
use loom_convert::project::{Page, Project};
use loom_convert::report::{Level, Note};
use loom_convert::verify::{self, UNSAID, verify};
use loom_convert::write::convert;
use pages::{Text, inside, is_a_piece, parameters, replaced, what_is};

const USAGE: &str = "usage: tests [options] test.rs...

Converts the old pages that stand as texts in a test. One that needs a person stays as it is, and is named: LEFT.
LOOK names what a person has to look at: also a part of a page, a page built with format!, and what
`.replace` looks for when no text says it. A `.replace`, `.contains`, `.find`, `.matches` or `.split` that
finds nothing in the new page any more is LEFT.
What it writes has no first line `// converted`: the test's own helper puts it there.

  --write                  write the converted pages into the test
  --out folder             put each page with its converted one there, also those that need a person
  --library manifest.json  a library of the test (repeat it)
  --around page.loom       what the test's helper puts around each text, with {} where the text goes
  --type name=type         what a name holds or a function gives, where no page says it (repeat it)
                           test/name=type says it for the pages in one test
  --only name              only the pages in this test (repeat it)";

const NAME: &str = "page.loom";
const MARK: &str = "// converted\n";
const REFUSED: &str = "something the new compiler refuses";
const OWN: &str = "a state that may come from the app";

#[derive(Default)]
struct Arguments {
    files: Vec<PathBuf>,
    out: Option<PathBuf>,
    libraries: Vec<String>,
    around: Option<String>,
    types: Vec<(String, String)>,
    only: BTreeSet<String>,
    is_written: bool,
}

struct New {
    text: String,
    asked: Vec<String>,
    told: Vec<String>,
}

fn arguments() -> Result<Arguments, String> {
    let mut parsed = Arguments::default();
    let mut args = std::env::args().skip(1);
    let text = |path: String| std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"));
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--write" => parsed.is_written = true,
            "--out" => parsed.out = Some(value()?.into()),
            "--library" => parsed.libraries.push(text(value()?)?),
            "--around" => parsed.around = Some(text(value()?)?.replace("\r\n", "\n")),
            "--type" => {
                let given = value()?;
                let (name, ty) = given.split_once('=').ok_or(format!("{given} isn't name=type"))?;
                parsed.types.push((name.into(), ty.into()));
            }
            "--only" => {
                parsed.only.insert(value()?);
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => parsed.files.push(arg.into()),
        }
    }
    if parsed.files.is_empty() { Err("no test to convert".into()) } else { Ok(parsed) }
}

fn named_by(code: &str, text: &str) -> Option<App> {
    let mut app = App::default();
    let does = |line: &&str| ["set(", "send("].iter().any(|call| line.contains(call));
    app.read(&code.lines().filter(does).collect::<Vec<_>>().join("\n"));
    let tree = read(text, 0).ok()?;
    let is_set = |item: &Item| matches!(item, Item::State(state) if app.has(NAME, &state.name.text));
    tree.items.iter().any(is_set).then_some(app)
}

fn with_types(text: &str, types: &[(&str, &str)]) -> String {
    let line = |line: &str| {
        let mut line = line.to_owned();
        for (name, ty) in types {
            let is_name = |line: &str, at: usize| !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            for before in [format!("{name}: "), format!("func {name}(")] {
                let Some(at) = line.match_indices(&before).map(|(at, _)| at).find(|at| is_name(&line, *at)) else {
                    continue;
                };
                let start = if before.ends_with('(') { line.find(" -> ").map(|arrow| arrow + 4) } else { None };
                let start = start.unwrap_or(at + before.len());
                let end = line[start..].find([' ', ',', ')', '{']).map_or(line.len(), |end| start + end);
                if line[start..end].contains("unknown") {
                    line.replace_range(start..end, ty);
                }
            }
        }
        line
    };
    let mut out = text.lines().map(line).collect::<Vec<_>>().join("\n");
    out.push('\n');
    out
}

fn new(text: &str, test: &str, code: &str, arguments: &Arguments) -> Result<New, String> {
    let types = arguments.types.iter().filter_map(|(name, ty)| match name.split_once('/') {
        Some((of, name)) => (of == test).then_some((name, ty.as_str())),
        None => Some((name.as_str(), ty.as_str())),
    });
    let types: Vec<_> = types.collect();
    let page = Page { name: NAME.into(), text: text.into(), is_shared: false };
    let project = Project::new(vec![page], &arguments.libraries, named_by(code, text))?;
    let done = catch_unwind(AssertUnwindSafe(|| convert(&project, None))).map_err(|_| "the converter stopped")?;
    let (_, text) = done.pages.into_iter().next().ok_or("the converter can't read it")?;
    let text = with_types(&text, &types);
    let is_given = |what: &str| types.iter().any(|(name, _)| what.contains(&format!(" {name} ")));
    let is_said = |note: &Note| {
        note.reason == REFUSED
            || note.reason == UNSAID && (!text.contains("unknown") || is_given(&note.what.replace('`', "")))
    };
    let mut asked = Vec::new();
    let mut told = Vec::new();
    for note in &done.notes {
        let what = format!("{}: {}", note.reason, note.what);
        match note.level {
            Level::Ask if !is_said(note) => asked.push(what),
            Level::Check if note.reason == OWN => {}
            Level::Check | Level::Info => told.push(what),
            Level::Ask => {}
        }
    }
    let component = done.components.get(NAME).map(String::as_str);
    let page = verify::Page { name: NAME, text: &text, component };
    if text.split(|c: char| !c.is_alphanumeric()).any(|word| word == "unknown") {
        asked.push("a type is still unknown".into());
    }
    asked.extend(verify(&[page], None, &done.notes).into_iter().map(|note| note.what));
    Ok(New { text, asked, told })
}

fn converted(literal: &Literal, code: &str, arguments: &Arguments) -> Result<(String, New), String> {
    let new = |text: &str| new(text, &literal.test, code, arguments);
    let Some(around) = &arguments.around else {
        let made = new(&literal.text)?;
        return Ok((made.text.trim_start_matches(MARK).trim_end().to_owned(), made));
    };
    let mut made = new(&around.replace("{}", &literal.text))?;
    let empty = new(&around.replace("{}", ""))?;
    let Some((text, more)) = inside(&made.text, &empty.text) else {
        made.asked.push("the new page isn't one component around its text".into());
        return Ok((String::new(), made));
    };
    if parameters(&made.text) != parameters(&empty.text) {
        made.asked.push("a state of the text became a parameter, which only the component around it can have".into());
    }
    if !more.is_empty() {
        made.told.push(format!("the test's helper has to declare\n{more}"));
    }
    Ok((text, made))
}

fn run(arguments: &Arguments) -> Result<bool, String> {
    let mut is_left = false;
    for path in &arguments.files {
        let was = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let code = was.replace("\r\n", "\n");
        let file = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut out = String::new();
        let (mut done, mut left, mut parts, mut built) = (0, 0, 0, 0);
        let mut copied = 0;
        let texts = literals(&code);
        let replaced = replaced(&code, &texts);
        let mut lost = BTreeSet::new();
        for literal in &texts {
            if !arguments.only.is_empty() && !arguments.only.contains(&literal.test) {
                continue;
            }
            let at = format!("{file}.rs:{} {}", literal.line, literal.test);
            let kind = if literal.is_format {
                what_is(&literal.text.replace("{{", "{").replace("}}", "}"), None)
            } else {
                what_is(&literal.text, arguments.around.as_deref())
            };
            let is_given = replaced.iter().any(|one| one.given.contains(&literal.at.start));
            if kind == Text::Other && !(is_given && is_a_piece(&literal.text)) {
                continue;
            }
            if literal.is_format {
                println!("{at}\n  LOOK built with format!");
                built += 1;
                continue;
            }
            if kind == Text::Part || is_given {
                println!("{at}\n  LOOK a part of a page");
                parts += 1;
                continue;
            }
            if let Text::Unread(why) = kind {
                println!("{at}\n  LEFT it can't be read: {why}");
                left += 1;
                continue;
            }
            let (text, new) = match converted(literal, &code, arguments) {
                Ok(done) => done,
                Err(why) => {
                    println!("{at}\n  LEFT {why}");
                    left += 1;
                    continue;
                }
            };
            if !new.asked.is_empty() || !new.told.is_empty() {
                println!("{at}");
            }
            for (word, notes) in [("LEFT", &new.asked), ("LOOK", &new.told)] {
                for note in notes {
                    println!("  {word} {}", note.replace('\n', "\n       "));
                }
            }
            if let Some(folder) = &arguments.out {
                show(folder, &format!("{file}.{}.{}", literal.line, literal.test), &literal.text, &new)?;
            }
            if new.asked.is_empty() {
                out += &code[copied..literal.at.start];
                out += &written(&text);
                copied = literal.at.end;
                let is_lost = |one: &&pages::Replaced| one.is_lost(&literal.text, &text);
                let of = |one: &pages::Replaced| (one.line, one.call, one.needle.unwrap_or_default().to_owned());
                lost.extend(replaced.iter().filter(is_lost).map(of));
                done += 1;
            } else {
                left += 1;
            }
        }
        for (line, call, needle) in &lost {
            println!("{file}.rs:{line}\n  LEFT `{call}` finds nothing in the new page: {needle:?}");
        }
        for one in replaced.iter().filter(|one| one.needle.is_none() && one.call.starts_with(".replace") && done > 0) {
            println!("{file}.rs:{}\n  LOOK does `.replace` still find something?", one.line);
        }
        println!("{file}.rs: {done} pages converted, {left} for a person, {parts} parts, {built} built with format!");
        is_left |= left > 0 || !lost.is_empty();
        if arguments.is_written && done > 0 {
            out += &code[copied..];
            let out = if was.contains("\r\n") { out.replace('\n', "\r\n") } else { out };
            std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(is_left)
}

fn show(folder: &Path, name: &str, old: &str, new: &New) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let notes = new.asked.iter().chain(&new.told).map(|note| format!("{note}\n")).collect::<String>();
    let text = format!("{old}\n=====\n{}=====\n{notes}", new.text);
    std::fs::write(folder.join(format!("{name}.txt")), text).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let done = arguments().and_then(|arguments| {
        std::panic::set_hook(Box::new(|_| {}));
        run(&arguments)
    });
    match done {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(2),
        Err(mistake) => {
            eprintln!("{mistake}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
