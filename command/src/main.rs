use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use loom_compiler::dump::dump;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{CompileError, ModuleSource, Options, Prelude, compile, contract, next};
use loom_page::file;

const USAGE: &str = "usage: loom-compile [--library manifest.json]... [--prelude prelude.loom] [--root folder] [--component Name] [--pixels] [--dump] [--contract] [--out folder | -o page.loomp] page.loom...";
const MODULE_BYTES: u64 = 1 << 20;

struct Arguments {
    libraries: Vec<PathBuf>,
    prelude: Option<PathBuf>,
    root: Option<PathBuf>,
    component: Option<String>,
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
        component: None,
        output: None,
        folder: None,
        contract: false,
        dump: false,
        pixels: false,
        pages: Vec::new(),
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().map(PathBuf::from).ok_or(format!("{name} needs a value"));
        match arg.to_str() {
            Some("--library") => parsed.libraries.push(value("--library")?),
            Some("--prelude") => parsed.prelude = Some(value("--prelude")?),
            Some("--root") => parsed.root = Some(value("--root")?),
            Some("--component") => parsed.component = Some(value("--component")?.to_string_lossy().into_owned()),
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
    if parsed.component.is_some() && parsed.pages.len() > 1 {
        return Err("--component takes one page".into());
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

struct Shown<'a> {
    path: &'a Path,
    prelude: Option<&'a Path>,
    source: &'a str,
}

impl Shown<'_> {
    fn other(&self, error: &CompileError) -> Option<PathBuf> {
        match (&error.file, self.prelude) {
            (Some(module), _) => Some(PathBuf::from(module)),
            (None, Some(prelude)) if error.in_prelude => Some(prelude.to_path_buf()),
            _ => None,
        }
    }

    fn place(&self, error: &CompileError) -> String {
        let other = self.other(error);
        format!("{}:{}:{}", plain(other.as_deref().unwrap_or(self.path)), error.line, error.column)
    }

    fn told(&self, error: &CompileError) -> String {
        told("error", &self.place(error), &error.message, self.excerpt(error).as_deref())
    }

    fn excerpt(&self, error: &CompileError) -> Option<String> {
        match self.other(error) {
            Some(other) => error.excerpt(&fs::read_to_string(other).unwrap_or_default(), 96),
            None => error.excerpt(self.source, 96),
        }
    }
}

struct Warning {
    place: String,
    message: String,
    excerpt: Option<String>,
}

#[derive(Default)]
struct Warnings {
    all: Vec<Warning>,
    at: HashMap<String, Vec<usize>>,
}

impl Warnings {
    fn add(&mut self, error: &CompileError, shown: &Shown) {
        let place = shown.place(error);
        let here = self.at.entry(place.clone()).or_default();
        for known in here.iter() {
            let known = &mut self.all[*known].message;
            if let Some(kept) = next::check::told_once(known, &error.message).map(str::to_owned) {
                *known = kept;
                return;
            }
        }
        here.push(self.all.len());
        self.all.push(Warning { place, message: error.message.clone(), excerpt: shown.excerpt(error) });
    }

    fn told(&self) -> String {
        self.all.iter().map(|one| told("warning", &one.place, &one.message, one.excerpt.as_deref())).collect()
    }
}

fn told(kind: &str, place: &str, message: &str, excerpt: Option<&str>) -> String {
    let excerpt = excerpt.map(|text| format!("{text}\n")).unwrap_or_default();
    format!("{place}: {kind}: {message}\n{excerpt}")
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
    warnings: &mut Warnings,
) -> Result<(), String> {
    let source = read(path)?;
    let page = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = match &arguments.root {
        Some(root) => fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?,
        None => page.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let is_converted = next::is_converted(&source);
    if arguments.component.is_some() && !is_converted {
        return Err(format!("{}: --component needs a converted page", path.display()));
    }
    let id = if is_converted { plain(&page) } else { page.to_string_lossy().into_owned() };
    let resolver = |p: &str, importer: Option<&str>| {
        let found = resolve(&root, p, importer)?;
        Ok(if is_converted { ModuleSource { id: plain(Path::new(&found.id)), ..found } } else { found })
    };
    let options = Options {
        prelude,
        libraries,
        resolver: Some(&resolver),
        source_id: Some(&id),
        lints: true,
        pixels: arguments.pixels,
    };
    let plain_root = plain(&root);
    let new_options = || {
        let new = next::Options::of(&options, arguments.component.as_deref()).map_err(|error| vec![error])?;
        Ok(next::Options { root: Some(&plain_root), ..new })
    };
    let compiled = if !is_converted {
        compile(&source, &options).map(|compiled| (compiled, None)).map_err(|error| vec![error])
    } else if arguments.contract {
        new_options()
            .and_then(|options| next::compile_with_contract(&source, &options))
            .map(|(compiled, contract)| (compiled, Some(contract)))
    } else {
        new_options().and_then(|options| next::compile_or_tell_all(&source, &options)).map(|compiled| (compiled, None))
    };
    let shown = Shown { path, prelude: arguments.prelude.as_deref(), source: &source };
    let (compiled, new_contract) = match compiled {
        Ok(compiled) => compiled,
        Err(errors) => {
            for error in &errors {
                eprint!("{}", shown.told(error));
            }
            return Err(String::new());
        }
    };
    compiled.warnings.iter().for_each(|warning| warnings.add(warning, &shown));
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
        let contract = match new_contract {
            Some(contract) => contract.json(),
            None => contract(&source, &options)
                .map(|contract| contract.json(&plain(&page)))
                .map_err(|e| format!("{}: {e}", path.display()))?,
        };
        write(&output.with_extension("contract"), contract.as_bytes())?;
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
            let id = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
            match Prelude::named(&plain(&id), &source) {
                Ok(prelude) => Some(prelude),
                Err(error) => {
                    let shown = Shown { path, prelude: None, source: &source };
                    eprint!("{}", shown.told(&error));
                    return Ok(false);
                }
            }
        }
        None => None,
    };
    let mut ok = true;
    let mut warnings = Warnings::default();
    for page in &arguments.pages {
        if let Err(error) = compile_page(page, &arguments, &libraries, prelude.as_ref(), &mut warnings) {
            if !error.is_empty() {
                eprintln!("{error}");
            }
            ok = false;
        }
    }
    eprint!("{}", warnings.told());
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
