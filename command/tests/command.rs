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
    fs::write(folder.join("modules/math.loom"), "export func twice(x: int) -> int = x * 2\n").unwrap();
    let page = folder.join("page.loom");
    fs::write(&page, "import math from \"./modules/math.loom\"\nstate n = math.twice(2)\nText(\"\\(n)\")\n").unwrap();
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
    fs::write(&page, "title \"x\"\nstate n = 1\nButton(\"+\", n += )\n").unwrap();
    let (ok, _, stderr) = run(&[page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("broken.loom:3:15: error: "), "{stderr}");
    assert!(stderr.contains("3 | Button(\"+\", n += )\n  |               ^"), "{stderr}");
    assert!(!folder.join("broken.loomp").exists());
}

#[test]
fn keeps_modules_inside_the_source_folder() {
    let folder = folder("escape");
    fs::write(folder.join("outside.loom"), "export let a = 1\n").unwrap();
    let page = folder.join("modules/page.loom");
    fs::write(&page, "import x from \"../outside.loom\"\nText(\"a\")\n").unwrap();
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
    fs::write(&prelude, "component Box(title) {\n    VStack {\n        Text(titel)\n    }\n}\n").unwrap();
    fs::write(folder.join("modules/rows.loom"), "\n\nexport component Row(title) { Text(titel) }\n").unwrap();
    let page = folder.join("page.loom");
    fs::write(&page, "Box(title: \"a\")\n").unwrap();
    let (ok, _, stderr) = run(&["--prelude".as_ref(), prelude.as_os_str(), page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("shared.loom:3:14: error: "), "{stderr}");
    assert!(stderr.contains("3 |         Text(titel)"), "{stderr}");
    fs::write(&page, "import rows from \"./modules/rows.loom\"\nrows.Row(title: \"a\")\n").unwrap();
    let (ok, _, stderr) = run(&[page.as_os_str()]);
    assert!(!ok);
    assert!(stderr.contains("rows.loom:3:36: error: ") && !stderr.contains(r"\\?\"), "{stderr}");
}

#[test]
fn writes_the_contracts_of_several_pages() {
    let folder = folder("contracts");
    fs::create_dir_all(folder.join("pages")).unwrap();
    for name in ["a", "b"] {
        fs::write(folder.join(format!("pages/{name}.loom")), format!("state {name} = 1\nText(\"\\({name})\")\n"))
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
