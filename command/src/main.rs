use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use loom_compiler::dump::dump;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile, contract};
use loom_page::file;

const USAGE: &str = "usage: loom-compile [--library manifest.json]... [--prelude prelude.loom] [--root folder] [--pixels] [--dump] [--contract] [--out folder | -o page.loomp] page.loom...";
const MODULE_BYTES: u64 = 1 << 20;

struct Arguments {
    libraries: Vec<PathBuf>,
    prelude: Option<PathBuf>,
    root: Option<PathBuf>,
    output: Option<PathBuf>,
    folder: Option<PathBuf>,
    contract: bool,
    dump: bool,
    pixels: bool,
    pages: Vec<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let mut parsed = Arguments {
        libraries: Vec::new(),
        prelude: None,
        root: None,
        output: None,
        folder: None,
        contract: false,
        dump: false,
        pixels: false,
        pages: Vec::new(),
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().map(PathBuf::from).ok_or(format!("{name} needs a path"));
        match arg.to_str() {
            Some("--library") => parsed.libraries.push(value("--library")?),
            Some("--prelude") => parsed.prelude = Some(value("--prelude")?),
            Some("--root") => parsed.root = Some(value("--root")?),
            Some("-o") => parsed.output = Some(value("-o")?),
            Some("--out") => parsed.folder = Some(value("--out")?),
            Some("--contract") => parsed.contract = true,
            Some("--dump") => parsed.dump = true,
            Some("--pixels") => parsed.pixels = true,
            Some("-h" | "--help") => return Err(String::new()),
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => parsed.pages.push(PathBuf::from(arg)),
        }
    }
    if parsed.pages.is_empty() {
        return Err("no page to compile".into());
    }
    if parsed.output.is_some() && parsed.pages.len() > 1 {
        return Err("-o takes one page".into());
    }
    if parsed.output.is_some() && parsed.folder.is_some() {
        return Err("-o and --out don't go together".into());
    }
    Ok(parsed)
}

fn plain(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").filter(|p| !p.starts_with("UNC")).map(str::to_owned).unwrap_or(text)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn report(kind: &str, error: &CompileError, path: &Path, prelude: Option<&Path>, source: &str) {
    let other = match (&error.file, prelude) {
        (Some(module), _) => Some(PathBuf::from(module)),
        (None, Some(prelude)) if error.in_prelude => Some(prelude.to_path_buf()),
        _ => None,
    };
    let file = plain(other.as_deref().unwrap_or(path));
    eprintln!("{file}:{}:{}: {kind}: {}", error.line, error.column, error.message);
    let text = match &other {
        Some(other) => fs::read_to_string(other).unwrap_or_default(),
        None => source.to_owned(),
    };
    if let Some(excerpt) = error.excerpt(&text, 96) {
        eprintln!("{excerpt}");
    }
}

fn resolve(root: &Path, path: &str, importer: Option<&str>) -> Result<ModuleSource, String> {
    let base = match importer {
        Some(importer) => Path::new(importer).parent().map(Path::to_path_buf).unwrap_or_else(|| root.to_path_buf()),
        None => root.to_path_buf(),
    };
    let file = fs::canonicalize(base.join(path)).map_err(|e| e.to_string())?;
    if !file.starts_with(root) {
        return Err("the module path leaves the source folder".into());
    }
    let metadata = fs::metadata(&file).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > MODULE_BYTES {
        return Err("a module must be a file of at most 1 MiB".into());
    }
    let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    Ok(ModuleSource { id: file.to_string_lossy().into_owned(), text })
}

fn compile_page(
    path: &Path,
    arguments: &Arguments,
    libraries: &Libraries,
    prelude: Option<&Prelude>,
) -> Result<(), String> {
    let source = read(path)?;
    let page = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = match &arguments.root {
        Some(root) => fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?,
        None => page.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let id = page.to_string_lossy().into_owned();
    let resolver = |p: &str, importer: Option<&str>| resolve(&root, p, importer);
    let options = Options {
        prelude,
        libraries,
        resolver: Some(&resolver),
        source_id: Some(&id),
        lints: true,
        pixels: arguments.pixels,
    };
    let compiled = match compile(&source, &options) {
        Ok(compiled) => compiled,
        Err(error) => {
            report("error", &error, path, arguments.prelude.as_deref(), &source);
            return Err(String::new());
        }
    };
    for warning in &compiled.warnings {
        report("warning", warning, path, arguments.prelude.as_deref(), &source);
    }
    let output = match (&arguments.output, &arguments.folder) {
        (Some(output), _) => output.clone(),
        (None, Some(folder)) => folder.join(page.strip_prefix(&root).unwrap_or(&page)).with_extension("loomp"),
        (None, None) => path.with_extension("loomp"),
    };
    let write = |path: &Path, bytes: &[u8]| {
        let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
        folder.and_then(|_| fs::write(path, bytes)).map_err(|e| format!("{}: {e}", path.display()))
    };
    if arguments.contract {
        let contract = contract(&source, &options).map_err(|e| format!("{}: {e}", path.display()))?;
        write(&output.with_extension("contract"), contract.json(&plain(&page)).as_bytes())?;
    }
    write(&output, &file::write(&compiled.document))?;
    if arguments.dump {
        println!("{}", dump(&compiled.document, &[]));
    }
    Ok(())
}

fn run() -> Result<bool, String> {
    let arguments = arguments()?;
    let mut libraries = Libraries::standard();
    for path in &arguments.libraries {
        libraries.declare(Library::from_json(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    let prelude = match &arguments.prelude {
        Some(path) => {
            let source = read(path)?;
            match Prelude::parse(&source) {
                Ok(prelude) => Some(prelude),
                Err(error) => {
                    report("error", &error, path, None, &source);
                    return Ok(false);
                }
            }
        }
        None => None,
    };
    let mut ok = true;
    for page in &arguments.pages {
        if let Err(error) = compile_page(page, &arguments, &libraries, prelude.as_ref()) {
            if !error.is_empty() {
                eprintln!("{error}");
            }
            ok = false;
        }
    }
    Ok(ok)
}

fn main() -> ExitCode {
    let worker = std::thread::Builder::new().stack_size(256 << 20).spawn(run);
    match worker.map(|w| w.join()) {
        Ok(Ok(Ok(true))) => ExitCode::SUCCESS,
        Ok(Ok(Ok(false))) => ExitCode::FAILURE,
        Ok(Ok(Err(error))) => {
            if !error.is_empty() {
                eprintln!("loom-compile: {error}");
            }
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        _ => ExitCode::FAILURE,
    }
}
