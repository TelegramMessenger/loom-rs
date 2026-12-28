use std::cell::RefCell;
use std::fs;
use std::path::Path;

use loom_compiler::dump::dump;
use loom_compiler::next::{self, Options};
use loom_compiler::{Compiled, ModuleSource};
use loom_page::file;

const PARTS: &str = "enum Kind { plain, secret }
let usual: Kind = .secret
extern library icons { func named(name: string) -> string }
extern action note(text: string, kind: Kind = usual)
component Part() { Text(icons.named(l10n(\"Part\"))) }
";

const PAGES: [&str; 5] = [
    "import \"./parts.loom\"\ncomponent Page { Part() }\n",
    "import \"./parts.loom\"\ncomponent Page { Part().onTap { note(\"a\") } }\n",
    "import \"./parts.loom\"\ncomponent Page { Text(\"a\") }\n",
    "import \"./parts.loom\"\ncomponent Page { let unused = 1\nPart()\nText(missing) }\n",
    "import \"./parts.loom\"\ncomponent Page { Part(\n",
];

fn written(compiled: &Compiled) -> (Vec<u8>, String) {
    (file::write(&compiled.document), format!("{:?}", compiled.warnings))
}

fn same_as_apart(source: &str, options: &Options) -> bool {
    let apart = next::compile_or_tell_all(source, options);
    match (next::compile_with_contract(source, options), apart) {
        (Ok((compiled, _)), Ok(apart)) => {
            assert_eq!(written(&compiled), written(&apart), "{source}");
            true
        }
        (Err(told), Err(apart)) => {
            assert_eq!(format!("{told:?}"), format!("{apart:?}"), "{source}");
            false
        }
        (told, _) => panic!("{source}: only one of the two compiles, with the contract: {}", told.is_ok()),
    }
}

#[test]
fn a_page_and_its_contract_need_each_file_once() {
    let asked = RefCell::new(Vec::new());
    let resolve = |path: &str, _: Option<&str>| {
        asked.borrow_mut().push(path.to_owned());
        Ok(ModuleSource { id: "parts.loom".into(), text: PARTS.into() })
    };
    let options = Options { id: Some("page.loom"), resolver: Some(&resolve), lints: true, ..Options::default() };
    for page in PAGES {
        asked.borrow_mut().clear();
        let _ = next::compile_with_contract(page, &options);
        assert_eq!(*asked.borrow(), ["./parts.loom"], "{page}");
    }
    let compiled = PAGES.map(|page| same_as_apart(page, &options));
    assert_eq!(compiled, [true, true, true, false, false]);
}

#[test]
fn a_page_keeps_out_what_only_its_contract_tells() {
    let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "parts.loom".into(), text: PARTS.into() });
    let options = Options { id: Some("page.loom"), resolver: Some(&resolve), ..Options::default() };
    let told = |page: &str| {
        let (compiled, contract) = next::compile_with_contract(page, &options).ok().unwrap();
        let written = dump(&compiled.document, &[]);
        let functions: Vec<_> =
            contract.functions.iter().map(|one| (one.name.clone(), one.is_used, written.contains(&one.name))).collect();
        (functions, contract.types.len())
    };
    let functions = |named: bool, note: bool| vec![("named".to_owned(), named, named), ("note".to_owned(), note, note)];
    assert_eq!(told(PAGES[0]), (functions(true, false), 1));
    assert_eq!(told(PAGES[1]), (functions(true, true), 1));
    assert_eq!(told(PAGES[2]), (functions(false, false), 1));
}

#[test]
fn a_function_that_only_the_contract_needs_changes_nothing_in_the_page() {
    let long = (0..40).map(|n| format!("\"{n}\\(n)\"")).collect::<Vec<_>>().join(" + ");
    let page = format!(
        "extern func gone(a: string = h(1)) -> int
let h2 = g(4) + g(5)
func h(a: int) -> string = h2 + g(a)
func g(n: int) -> string = {long}
component Page {{
    state s = \"\"
    state n = 1
    Text(s).onTap {{ s = g(n) }}
}}
"
    );
    assert!(same_as_apart(&page, &Options::default()));
}

#[test]
fn a_page_with_its_contract_tells_every_error_and_the_warnings_that_are_asked_for() {
    let warned = "component Page { let Unused = 1\nlet Other = 2\nText(\"a\") }\n";
    let warnings = |lints: bool| {
        let options = Options { lints, ..Options::default() };
        next::compile_with_contract(warned, &options).ok().unwrap().0.warnings.len()
    };
    assert_eq!((warnings(true), warnings(false)), (2, 0));
    let wrong = "component Page { Text(missing)\nText(lost) }\n";
    let errors = next::compile_with_contract(wrong, &Options::default()).err().unwrap();
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn a_contract_tells_the_texts_that_only_an_unused_function_needs() {
    let page = "extern func gone(k: string = l10n(\"Gone\")) -> string
component Page { Text(l10n(\"A\")); Part(); Text(l10n(\"Gone\")) }
component Part { Text(l10n(\"B\")) }
";
    let texts = |page: &str| {
        let options = Options { component: Some("Page"), ..Options::default() };
        let (_, contract) = next::compile_with_contract(page, &options).ok().unwrap();
        contract.texts.iter().map(|text| (text.key.clone(), text.at.line)).collect::<Vec<_>>()
    };
    let told = |all: [(&str, u32); 3]| all.map(|(key, line)| (key.to_owned(), line)).to_vec();
    assert_eq!(texts(page), told([("Gone", 1), ("A", 2), ("B", 3)]));
    assert_eq!(texts(&page.replace("; Text(l10n(\"Gone\"))", "")), told([("Gone", 1), ("A", 2), ("B", 3)]));
}

#[test]
fn the_pages_of_the_language_are_the_same_with_and_without_their_contracts() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/language");
    let resolve = |path: &str, _: Option<&str>| {
        let text = fs::read_to_string(folder.join(path)).map_err(|error| error.to_string())?;
        Ok(ModuleSource { id: path.into(), text })
    };
    let mut compiled = 0;
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "loom") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let named = source.lines().filter_map(|line| line.trim_start_matches("export ").strip_prefix("component "));
        for name in named.filter_map(|rest| rest.split(|c: char| !c.is_alphanumeric()).next()) {
            let options =
                Options { component: Some(name), resolver: Some(&resolve), lints: true, ..Options::default() };
            compiled += usize::from(same_as_apart(&source, &options));
        }
    }
    assert!(compiled >= 10, "{compiled}");
}
