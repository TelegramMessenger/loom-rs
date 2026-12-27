use loom_compiler::libraries::Libraries;
use loom_compiler::next::files::Files;
use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::{self, Options};
use loom_compiler::{ModuleSource, Prelude, compile, contract};

const FILES: [(&str, &str); 6] = [
    ("./a.loom", "// converted\nimport \"./b.loom\"\nimport c from \"./c.loom\"\n"),
    ("./b.loom", "// converted\nimport \"./c.loom\"\n"),
    ("./c.loom", "// converted\nlet c = 1\n"),
    ("./circle.loom", "// converted\nimport \"./round.loom\"\n"),
    ("./round.loom", "// converted\nimport \"./circle.loom\"\n"),
    ("./old.loom", "let c = 1\n"),
];

fn find(path: &str, _: Option<&str>) -> Result<ModuleSource, String> {
    let found = FILES.iter().find(|(name, _)| *name == path);
    let (id, text) = found.ok_or_else(|| format!("There is no {path}"))?;
    Ok(ModuleSource { id: (*id).into(), text: (*text).into() })
}

fn load(text: &str) -> (Files, Vec<Mistake>) {
    let mut mistakes = Vec::new();
    let options = Options { resolver: Some(&find), id: Some("page"), ..Options::default() };
    (Files::load(text, &options, &mut mistakes), mistakes)
}

fn options(libraries: &Libraries) -> loom_compiler::Options<'_> {
    loom_compiler::Options {
        prelude: None,
        libraries,
        resolver: Some(&find),
        source_id: None,
        lints: false,
        pixels: false,
    }
}

fn messages(text: &str) -> Vec<String> {
    let (files, mistakes) = load(text);
    mistakes.iter().map(|mistake| format!("{}: {}", files.error(mistake), files.id(mistake.place.file))).collect()
}

#[test]
fn a_file_is_read_once_and_known_by_each_that_imports_it() {
    let (files, mistakes) = load("// converted\nimport \"./a.loom\"\n");
    assert_eq!(mistakes, []);
    let ids: Vec<&str> = files.all.iter().map(|file| file.id.as_str()).collect();
    assert_eq!(ids, ["page", "./a.loom", "./b.loom", "./c.loom"]);
    let imports = |file: usize| -> Vec<(Option<&str>, u32)> {
        files.all[file].imports.iter().map(|import| (import.alias.as_deref(), import.file)).collect()
    };
    assert_eq!(imports(0), [(None, 1)]);
    assert_eq!(imports(1), [(None, 2), (Some("c"), 3)]);
    assert_eq!(imports(2), [(None, 3)]);
}

#[test]
fn what_cannot_be_imported_is_told_where_it_is_written() {
    let import = |path: &str| messages(&format!("// converted\n\nimport \"{path}\"\n"));
    assert_eq!(import("./none.loom"), ["3:1: There is no ./none.loom: page"]);
    assert_eq!(import("none.loom"), ["3:1: A path starts with `./` or `../`, and uses `/`: page"]);
    assert_eq!(import("./old.loom"), ["3:1: `./old.loom` isn't converted: its first line isn't `// converted`: page"]);
    let circle = "2:1: `./round.loom` and `./circle.loom` import each other in a circle: ./round.loom";
    assert_eq!(import("./circle.loom"), [circle]);
}

#[test]
fn a_shared_file_is_loaded_with_the_page() {
    let shared = ModuleSource { id: "shared".into(), text: "// converted\nlet a = 1\n".into() };
    let mut mistakes = Vec::new();
    let files = Files::load("// converted\n", &Options { shared: Some(&shared), ..Options::default() }, &mut mistakes);
    assert_eq!((files.shared, files.all.len(), mistakes.len()), (Some(1), 2, 0));
}

#[test]
fn a_new_page_gets_every_option_that_the_build_gives() {
    let standard = Libraries::standard();
    let shared = Prelude::named("shared.loom", "// converted\nlet a = 1\n").unwrap();
    let old = loom_compiler::Options {
        prelude: Some(&shared),
        source_id: Some("page.loom"),
        lints: true,
        ..options(&standard)
    };
    let new = Options::of(&old, Some("Row")).ok().unwrap();
    assert_eq!((new.component, new.id, new.lints), (Some("Row"), Some("page.loom"), true));
    assert_eq!(new.shared.map(|shared| shared.id.as_str()), Some("shared.loom"));
    assert!(new.resolver.is_some());
}

#[test]
fn a_page_and_the_shared_file_are_both_converted_or_neither() {
    let standard = Libraries::standard();
    let told = |shared: &str, page: &str| {
        let shared = Prelude::parse(shared).unwrap();
        let options = loom_compiler::Options { prelude: Some(&shared), ..options(&standard) };
        let error = compile(page, &options).err().unwrap();
        assert!(contract(page, &options).is_err());
        (error.message, error.in_prelude)
    };
    let (old, new) = ("let a = 1\n", "// converted\nlet a = 1\n");
    assert_eq!(told(new, "Text(\"a\")\n"), ("The app's shared file is converted, and this page isn't".into(), false));
    assert_eq!(told(old, new), ("This page is converted, and the app's shared file isn't".into(), false));
    assert_eq!(told("// converted\nlet = 1\n", new), ("Expected a name, and found `=`".into(), true));
}

#[test]
fn a_file_is_named_by_its_path_from_the_root() {
    let name = |page: &str, root: Option<&str>, file: &str| {
        let shared = ModuleSource { id: file.into(), text: "// converted\n".into() };
        let options = Options { id: Some(page), root, shared: Some(&shared), ..Options::default() };
        Files::load("// converted\n", &options, &mut Vec::new()).name(1)
    };
    assert_eq!(name("C:\\app\\Views\\a.loom", Some("C:\\app"), "C:\\app\\Views\\Parts\\b.loom"), "Views/Parts/b.loom");
    assert_eq!(name("/app/Views/a.loom", Some("/app/"), "/app/b.loom"), "b.loom");
    assert_eq!(name("/app/Views/a.loom", None, "/app/Views/Parts/b.loom"), "Parts/b.loom");
    assert_eq!(name("/app/Views/a.loom", Some("/app/Views"), "/other/b.loom"), "b.loom");
    assert_eq!(name("/app/a.loom", Some("/app"), "/application/b.loom"), "b.loom");
    assert_eq!(name("a.loom", None, "./Parts/b.loom"), "Parts/b.loom");
    assert_eq!(name("a.loom", None, "/secret/Parts/b.loom"), "b.loom");
}

#[test]
fn a_page_without_the_comment_reads_files_without_it() {
    let (files, mistakes) = load("import \"./old.loom\"\nimport \"./c.loom\"\n");
    assert_eq!((files.all.len(), mistakes.len()), (3, 0));
}

#[test]
fn the_first_line_decides_which_compiler_reads_a_file() {
    for new in ["// converted", "// converted\n", "\u{feff}// converted\r\nlet a = 1"] {
        assert!(next::is_converted(new), "{new:?}");
    }
    for old in [
        "",
        "\n// converted",
        " // converted",
        "//converted",
        "// Converted",
        "// converted ",
        "// converted by hand",
        "/* converted */",
        "let a = 1 // converted",
        "edition 1",
        "Text(\"\")",
    ] {
        assert!(!next::is_converted(old), "{old:?}");
    }
    let standard = Libraries::standard();
    let options = options(&standard);
    let old = "title \"A\"\nText(\"a\")\n";
    assert!(compile(old, &options).is_ok() && contract(old, &options).is_ok());
    let told = |source: &str| compile(source, &options).err().unwrap().to_string();
    assert_eq!(told("// converted\nlet = 1\n"), "2:5: Expected a name, and found `=`");
    assert!(compile("// converted\nlet a = 1\n", &options).is_err());
    assert!(contract("// converted\n", &options).is_err());
}

#[test]
fn an_old_page_cannot_import_a_converted_file() {
    let standard = Libraries::standard();
    let options = options(&standard);
    assert!(compile("import \"./old.loom\"\nText(\"a\")\n", &options).is_ok());
    let page = "import \"./c.loom\"\nText(\"a\")\n";
    let wanted = "`./c.loom` is converted, and this file isn't";
    let told = [compile(page, &options).err().unwrap(), contract(page, &options).err().unwrap()];
    assert!(told.iter().all(|error| error.to_string().ends_with(wanted)), "{told:?}");
}

#[test]
fn edition_is_an_ordinary_name() {
    let (files, mistakes) = load("let edition = 1\nfunc next(edition: int) = edition + 1\n");
    assert_eq!((files.all[0].tree.declarations.len(), mistakes.len()), (2, 0));
}
