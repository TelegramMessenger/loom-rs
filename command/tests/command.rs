use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("modules")).unwrap();
    folder
}

fn run(args: &[&std::ffi::OsStr]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loom-compile")).args(args).output().unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn writes_a_page_that_loads() {
    let folder = folder("writes");
    fs::write(folder.join("modules/math.loom"), "// converted\nfunc twice(x: int) -> int = x * 2\n").unwrap();
    let page = folder.join("page.loom");
    fs::write(&page, "// converted\nimport \"./modules/math.loom\"\ncomponent Page {\n    state n = twice(2)\n    Text(\"\\(n)\")\n}\n").unwrap();
    let output = folder.join("out.loomp");
    let (ok, stdout, stderr) = run(&["--dump".as_ref(), page.as_os_str(), "-o".as_ref(), output.as_os_str()]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("state[0] \"n\" 4"), "{stdout}");
    let document = loom_page::file::read(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(document.state.len(), 1);
}

#[test]
fn points_at_the_error() {
    let folder = folder("broken");
    let page = folder.join("broken.loom");
    fs::write(&page, "// converted\ncomponent Page {\n    let n = 1 + )\n    Text(\"\\(n)\")\n}\n").unwrap();
    let (ok, _, stderr) = run(&[page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("broken.loom:3:17: error: "), "{stderr}");
    assert!(stderr.contains("3 |     let n = 1 + )\n  |                 ^"), "{stderr}");
    assert!(!folder.join("broken.loomp").exists());
}

#[test]
fn keeps_modules_inside_the_source_folder() {
    let folder = folder("escape");
    fs::write(folder.join("outside.loom"), "// converted\nlet Outside = 1\n").unwrap();
    let page = folder.join("modules/page.loom");
    fs::write(&page, "// converted\nimport \"../outside.loom\"\ncomponent Page { Text(\"\\(Outside)\") }\n").unwrap();
    let (ok, _, stderr) = run(&[page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("the module path leaves the source folder"), "{stderr}");
    let (ok, _, stderr) = run(&["--root".as_ref(), folder.as_os_str(), page.as_os_str()]);
    assert!(ok, "{stderr}");
}

#[test]
fn says_which_file_an_error_is_in() {
    let folder = folder("prelude");
    let prelude = folder.join("shared.loom");
    fs::write(&prelude, "// converted\ncomponent Box(title: string) {\n    VStack {\n        Text(titel)\n    }\n}\n")
        .unwrap();
    fs::write(folder.join("modules/rows.loom"), "// converted\n\ncomponent Row(title: string) { Text(titel) }\n")
        .unwrap();
    let page = folder.join("page.loom");
    fs::write(&page, "// converted\ncomponent Page { Box(title: \"a\") }\n").unwrap();
    let (ok, _, stderr) = run(&["--prelude".as_ref(), prelude.as_os_str(), page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("shared.loom:4:14: error: "), "{stderr}");
    assert!(stderr.contains("4 |         Text(titel)"), "{stderr}");
    fs::write(&page, "// converted\nimport \"./modules/rows.loom\"\ncomponent Page { Row(title: \"a\") }\n").unwrap();
    let (ok, _, stderr) = run(&[page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("rows.loom:3:37: error: ") && !stderr.contains(r"\\?\"), "{stderr}");
}

#[test]
fn writes_the_contracts_of_several_pages() {
    let folder = folder("contracts");
    fs::create_dir_all(folder.join("pages")).unwrap();
    for name in ["a", "b"] {
        fs::write(
            folder.join(format!("pages/{name}.loom")),
            format!("// converted\ncomponent Page({name}: int = 1) {{ Text(\"\\({name})\") }}\n"),
        )
        .unwrap();
    }
    let out = folder.join("out");
    let pages = [folder.join("pages/a.loom"), folder.join("pages/b.loom")];
    let (ok, _, stderr) = run(&[
        "--contract".as_ref(),
        "--root".as_ref(),
        folder.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
        pages[0].as_os_str(),
        pages[1].as_os_str(),
    ]);
    assert!(ok, "{stderr}");
    for name in ["a", "b"] {
        let contract = fs::read_to_string(out.join(format!("pages/{name}.contract"))).unwrap();
        assert!(contract.contains(&format!("\"name\":\"{name}\"")), "{contract}");
        assert!(out.join(format!("pages/{name}.loomp")).exists());
    }
}

#[test]
fn a_warning_of_a_shared_file_is_told_once() {
    let folder = folder("shared-warning");
    let shared = folder.join("shared.loom");
    fs::write(&shared, "// converted\nlet Greeting = \"Hello\"\n").unwrap();
    let pages = ["a.loom", "b.loom"].map(|name| folder.join(name));
    for page in &pages {
        fs::write(page, "// converted\ncomponent Page {\n    let Own = Greeting\n    Text(Own)\n}\n").unwrap();
    }
    let [a, b] = &pages;
    let (ok, _, stderr) = run(&["--prelude".as_ref(), shared.as_os_str(), a.as_os_str(), b.as_os_str()]);
    let told: Vec<&str> = stderr.lines().filter(|line| line.contains("warning:")).collect();
    let of = |name: &str| told.iter().filter(|line| line.contains(name)).count();
    assert!(ok && told.len() == 3, "{stderr}");
    assert_eq!((of("shared.loom:2:5"), of("a.loom:3:9"), of("b.loom:3:9")), (1, 1, 1), "{stderr}");
}

#[test]
fn a_function_of_the_app_is_named_after_its_file() {
    let folder = folder("one-name");
    fs::create_dir_all(folder.join("Parts")).unwrap();
    let title = "// converted\nextern func title(id: int) -> string\n";
    fs::write(folder.join("Parts/names.loom"), title).unwrap();
    let mine = "// converted\nextern func title(id: string) -> string\ncomponent Page { Text(title(\"a\")) }\n";
    let shared = "// converted\nimport \"./Parts/names.loom\"\ncomponent Page { Text(title(1)) }\n";
    let out = folder.join("out");
    let read = |file: &str| String::from_utf8_lossy(&fs::read(out.join(file)).unwrap()).into_owned();
    for (name, text) in [("mine", mine), ("a", shared), ("b", shared)] {
        let page = folder.join(format!("{name}.loom"));
        fs::write(&page, text).unwrap();
        let arguments = ["--contract".as_ref(), "--root".as_ref(), folder.as_os_str(), "--out".as_ref()];
        let (ok, _, stderr) = run(&[&arguments[..], &[out.as_os_str(), page.as_os_str()]].concat());
        assert!(ok, "{stderr}");
        let function = if name == "mine" { "mine.loom.title" } else { "Parts/names.loom.title" };
        assert!(read(&format!("{name}.loomp")).contains(function));
        let contract = read(&format!("{name}.contract")).replace("\\/", "/");
        assert!(contract.contains(&format!("\"path\":\"{function}\"")));
    }
}

#[test]
fn two_pages_do_not_contradict_each_other_about_a_name() {
    let folder = folder("one-advice");
    let parts = folder.join("parts.loom");
    fs::write(&parts, "// converted\nlet Size = 1\n").unwrap();
    let [a, b] = ["a.loom", "b.loom"].map(|name| folder.join(name));
    let page = |own: &str| {
        format!("// converted\nimport \"./parts.loom\"\ncomponent Page {{\n{own}    Text(\"\\(Size)\")\n}}\n")
    };
    fs::write(&a, page("    let size = 1\n")).unwrap();
    fs::write(&b, page("")).unwrap();
    for pages in [[&a, &b], [&b, &a]] {
        let (ok, _, stderr) = run(&pages.map(|page| page.as_os_str()));
        let told: Vec<&str> = stderr.lines().filter(|line| line.contains("warning:")).collect();
        assert!(ok && told.len() == 1 && told[0].ends_with("since `size` is taken"), "{stderr}");
    }
}

#[test]
fn a_converted_page_gets_its_shared_file_and_its_component() {
    let folder = folder("converted");
    let shared = folder.join("shared.loom");
    fs::write(&shared, "// converted\nlet = 1\n").unwrap();
    let page = folder.join("page.loom");
    fs::write(&page, "// converted\ncomponent Row { Text(greeting) }\n").unwrap();
    let all = |page: &std::path::Path| {
        run(&["--component".as_ref(), "Row".as_ref(), "--prelude".as_ref(), shared.as_os_str(), page.as_os_str()])
    };
    let (ok, _, stderr) = all(&page);
    assert!(!ok && stderr.contains("shared.loom:2:5: error: Expected a name"), "{stderr}");
    fs::write(&shared, "// converted\nlet greeting = \"Hello\"\n").unwrap();
    let (ok, _, stderr) = all(&page);
    assert!(ok, "{stderr}");
    fs::write(&page, "// converted\ncomponent Row { Text(greetings) }\n").unwrap();
    let (ok, _, stderr) = all(&page);
    assert!(!ok && stderr.contains("page.loom:2:22: error:"), "{stderr}");
    let told = |views: &str| {
        fs::write(&page, format!("// converted\ncomponent Row {{\n{views}}}\n")).unwrap();
        let (ok, _, stderr) = all(&page);
        assert!(!ok);
        let places = stderr.lines().filter_map(|line| line.split_once("page.loom:")?.1.split_once(": error: "));
        places.map(|(place, _)| place.to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(told("Text(greetings)\nText(greeting)\nTxt(greeting)\n"), ["3:6", "5:1"]);
    assert_eq!(told("Text(greeting 1)\nText(greeting)\nText(greeting 2)\n"), ["3:15", "5:15"]);
    fs::write(&page, "Text(\"a\")\n").unwrap();
    let (ok, _, stderr) = all(&page);
    assert!(!ok && stderr.contains("--component needs a converted page"), "{stderr}");
}
