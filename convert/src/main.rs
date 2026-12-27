use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use loom_convert::app::App;
use loom_convert::project::{Page, Project};
use loom_convert::report::{Level, Paper};
use loom_convert::write::convert;

const USAGE: &str = "usage: loom-convert [options] page.loom|folder...

Writes pages of the old language in the new one, and says what a person has to do.
Without --write or --out nothing is written: one page is shown, and many only get their report.
A page with something left to do isn't written either, unless --unfinished says so. The --shared page
always is, since the app's names go there.

  --shared page.loom       the page that every page of the old language sees
  --names page.loom        where the app's names go when there is no --shared
  --with page.loom|folder  pages that are read and not converted: those that use these (repeat it)
                           what a page imports is read in any case
  --app file|folder        the app's code, which says what the app sets and calls (repeat it)
  --library manifest.json  a library of the app (repeat it)
  --root folder            what the pages' names start from
  --out folder             write the new pages there
  --write                  write each new page over the old one
  --unfinished             write the pages with something left to do too
  --all                    list every note of the report

It ends with 0 when every page is converted, 2 when something is left to do, and 1 when it can't run.";

const MARK: &str = "\u{feff}";
const LEFT: u8 = 2;
const STACK: usize = 64 << 20;
const CODE: &[&str] = &["cs", "cpp", "cc", "cxx", "c", "h", "hpp", "mm", "m", "swift", "rs"];

#[derive(Default)]
struct Arguments {
    shared: Option<PathBuf>,
    names: Option<String>,
    app: Vec<PathBuf>,
    libraries: Vec<PathBuf>,
    root: Option<PathBuf>,
    out: Option<PathBuf>,
    is_written: bool,
    is_unfinished: bool,
    is_all: bool,
    with: Vec<PathBuf>,
    pages: Vec<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let mut parsed = Arguments::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            let given = args.next().filter(|given| !given.to_string_lossy().starts_with("--"));
            given.map(PathBuf::from).ok_or(format!("{name} needs a value"))
        };
        match arg.to_str() {
            Some("--shared") => parsed.shared = Some(value("--shared")?),
            Some("--names") => parsed.names = Some(name(&value("--names")?)),
            Some("--with") => parsed.with.push(value("--with")?),
            Some("--app") => parsed.app.push(value("--app")?),
            Some("--library") => parsed.libraries.push(value("--library")?),
            Some("--root") => parsed.root = Some(value("--root")?),
            Some("--out") => parsed.out = Some(value("--out")?),
            Some("--write") => parsed.is_written = true,
            Some("--unfinished") => parsed.is_unfinished = true,
            Some("--all") => parsed.is_all = true,
            Some("-h" | "--help") => return Err(String::new()),
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => parsed.pages.push(PathBuf::from(arg)),
        }
    }
    if parsed.pages.is_empty() && parsed.shared.is_none() {
        return Err("no page to convert".into());
    }
    if parsed.is_written && parsed.out.is_some() {
        return Err("--write and --out don't go together".into());
    }
    if parsed.shared.is_some() && parsed.names.is_some() {
        return Err("the app's names go into the --shared page: leave --names out".into());
    }
    Ok(parsed)
}

fn name(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn collect(path: &Path, kinds: &[&str], found: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !path.is_dir() {
        found.insert(path.to_path_buf());
        return Ok(());
    }
    for entry in fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let is_wanted = path.extension().is_some_and(|kind| kinds.iter().any(|known| kind == *known));
        if path.is_dir() || is_wanted {
            collect(&path, kinds, found)?;
        }
    }
    Ok(())
}

fn run(arguments: &Arguments) -> Result<bool, String> {
    let mut paths = BTreeSet::new();
    for path in arguments.pages.iter().chain(&arguments.shared) {
        collect(path, &["loom"], &mut paths)?;
    }
    let root = arguments.root.as_deref().map(tidy);
    let root = root.as_deref();
    let named = |path: &Path| match root {
        Some(root) => {
            let path = tidy(path);
            let inside = path.strip_prefix(root);
            inside.map(name).map_err(|_| format!("{} isn't in {}", path.display(), root.display()))
        }
        None => Ok(name(&tidy(path))),
    };
    let mut wanted = BTreeSet::new();
    for path in &paths {
        wanted.insert(named(path)?);
    }
    let mut around = BTreeSet::new();
    for path in &arguments.with {
        collect(path, &["loom"], &mut around)?;
    }
    let shared = arguments.shared.as_deref().map(named).transpose()?;
    let mut looks = BTreeMap::new();
    let mut pages: Vec<Page> = Vec::new();
    let mut waiting: Vec<(PathBuf, bool)> = around.into_iter().chain(paths).map(|path| (path, true)).collect();
    while let Some((path, is_needed)) = waiting.pop() {
        let name = match named(&path) {
            Ok(name) => name,
            Err(_) if !is_needed => continue,
            Err(mistake) => return Err(mistake),
        };
        if looks.contains_key(&name) || !is_needed && !path.is_file() {
            continue;
        }
        let text = read(&path)?;
        let has_mark = text.starts_with(MARK);
        looks.insert(name.clone(), (has_mark, text.contains("\r\n")));
        let is_shared = shared.as_ref() == Some(&name);
        let page = Page { name, text: text.trim_start_matches(MARK).replace("\r\n", "\n"), is_shared };
        let folder = path.parent().unwrap_or(Path::new(""));
        waiting.extend(page.imports().into_iter().map(|import| (tidy(&folder.join(import)), false)));
        pages.push(page);
    }
    pages.sort_by(|a, b| a.name.cmp(&b.name));
    let mut code = BTreeSet::new();
    for path in &arguments.app {
        collect(path, CODE, &mut code)?;
    }
    let mut app = App::default();
    for path in &code {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        app.read(&String::from_utf8_lossy(&bytes));
    }
    let mut libraries = Vec::new();
    for path in &arguments.libraries {
        libraries.push(read(path)?);
    }
    let project = Project::new(pages, &libraries, (!code.is_empty()).then_some(app))?;
    let mut converted = convert(&project, arguments.names.as_deref());
    wanted.extend(arguments.names.clone());
    converted.notes.retain(|note| wanted.contains(&note.file));
    converted.pages.retain(|(name, _)| wanted.contains(name));
    let count = wanted.len() - usize::from(arguments.names.is_some());
    let is_open = |name: &str| converted.notes.iter().any(|note| note.file == name && note.level == Level::Ask);
    let folder = arguments.out.as_deref().or(root.filter(|_| arguments.is_written));
    let is_shown = !arguments.is_written && arguments.out.is_none();
    if !is_shown {
        for name in &wanted {
            target(folder, name)?;
        }
        if let Some(names) = &arguments.names
            && target(folder, names)?.exists()
        {
            return Err(format!("{names} is there already: name another file for the app's names"));
        }
    }
    let known = project.sources.iter().filter(|source| source.converted.is_some() && wanted.contains(&source.name));
    let known: Vec<(String, String)> = known.map(|source| (source.name.clone(), source.text.clone())).collect();
    let mut left = 0;
    for (name, text) in converted.pages.iter().chain(known.iter().filter(|_| arguments.out.is_some())) {
        if is_shown {
            if count == 1 {
                println!("{text}");
            }
            continue;
        }
        if is_open(name) && !arguments.is_unfinished && shared.as_ref() != Some(name) {
            left += 1;
            continue;
        }
        let (has_mark, is_crlf) = looks.get(name).copied().unwrap_or_default();
        let mark = if has_mark { MARK } else { "" };
        let text = format!("{mark}{text}");
        write(folder, name, &if is_crlf { text.replace('\n', "\r\n") } else { text })?;
    }
    let paper = Paper { notes: &converted.notes, pages: count, known: known.len() };
    print!("{}", if count == 1 { paper.one(arguments.is_all) } else { paper.many(arguments.is_all) });
    if left > 0 {
        println!("\nNot written, since something is left to do: {left}. --unfinished writes them too.");
    }
    if !converted.is_checked {
        println!("\nThe new compiler can't check pages yet, so what only it would find isn't named here.");
    }
    Ok(wanted.iter().any(|name| is_open(name)))
}

fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

fn target(folder: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    let is_outside = Path::new(name).is_absolute() || name.split('/').any(|part| part == "..");
    if folder.is_some() && is_outside {
        return Err(format!("{name} would be written outside the folder: say --root"));
    }
    Ok(folder.map_or_else(|| PathBuf::from(name), |folder| folder.join(name)))
}

fn write(folder: Option<&Path>, name: &str, text: &str) -> Result<(), String> {
    let path = target(folder, name)?;
    let told = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(told)?;
    }
    fs::write(&path, text).map_err(told)
}

fn main() -> ExitCode {
    let done = match arguments() {
        Ok(arguments) => {
            let running = std::thread::Builder::new().stack_size(STACK).spawn(move || run(&arguments));
            running.map_err(|e| e.to_string()).and_then(|run| run.join().unwrap_or(Err("it stopped".into())))
        }
        Err(mistake) => {
            if mistake.is_empty() {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Err(format!("{mistake}\n{USAGE}"))
        }
    };
    match done {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(LEFT),
        Err(mistake) => {
            eprintln!("loom-convert: {mistake}");
            ExitCode::FAILURE
        }
    }
}
