use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CLEAN: &str =
    "import parts from \"../parts/row.loom\"\r\n\r\nVStack(spacing: 0) { parts.Row(title: \"One\") }\r\n";
const OPEN: &str = "import tasks\n\nText(\"One\").onTap { missing() }\n";
const ROW: &str = "component Row(title) { Text(title) }\n";

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tool").join(name);
    let _ = fs::remove_dir_all(&folder);
    for (page, text) in [("pages/clean.loom", CLEAN), ("pages/open.loom", OPEN), ("parts/row.loom", ROW)] {
        let path = folder.join(page);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    folder
}

fn run(folder: &PathBuf, arguments: &[&str]) -> (Output, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loom-convert")).current_dir(folder).args(arguments).output().unwrap();
    let told = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    (output, told)
}

fn is_as_it_was(folder: &Path, page: &str, was: &str) -> bool {
    fs::read_to_string(folder.join(page)).unwrap() == was
}

#[test]
fn nothing_is_written_unless_one_says_so() {
    let folder = folder("shown");
    let (output, told) = run(&folder, &["pages/clean.loom"]);
    assert!(output.status.success() && told.contains("component Clean {"), "{told}");
    let (output, told) = run(&folder, &["pages"]);
    assert!(output.status.code() == Some(2) && told.contains("2 pages: 1 converted, 1 for a person."), "{told}");
    assert!(is_as_it_was(&folder, "pages/clean.loom", CLEAN) && is_as_it_was(&folder, "pages/open.loom", OPEN));
}

#[test]
fn what_many_pages_share_is_told_once() {
    let folder = folder("alike");
    for name in ["a", "b", "c", "d", "e", "f"] {
        fs::write(folder.join(format!("pages/{name}.loom")), "Media(\"photo\")\n").unwrap();
    }
    let (_, told) = run(&folder, &["--all", "pages"]);
    assert_eq!(told.matches("Surface shows what Media did").count(), 1, "{told}");
    assert!(told.contains("pages/a.loom:1, pages/b.loom:1") && told.contains("pages/f.loom:1)"), "{told}");
}

#[test]
fn a_page_with_something_left_to_do_stays_old_unless_one_says_so() {
    let folder = folder("unfinished");
    let (_, told) = run(&folder, &["--write", "pages"]);
    assert!(told.contains("Not written, since something is left to do: 1."), "{told}");
    let clean = fs::read_to_string(folder.join("pages/clean.loom")).unwrap();
    assert!(clean.starts_with("// converted\r\n") && !clean.replace("\r\n", "").contains('\n'), "{clean:?}");
    assert!(is_as_it_was(&folder, "pages/open.loom", OPEN) && is_as_it_was(&folder, "parts/row.loom", ROW));
    run(&folder, &["--write", "--unfinished", "pages"]);
    let open = fs::read_to_string(folder.join("pages/open.loom")).unwrap();
    assert!(open.starts_with("// converted\n"), "{open}");
}

#[test]
fn new_pages_go_into_the_folder_that_one_names() {
    let folder = folder("out");
    let (_, told) = run(&folder, &["--out", "new", "--with", "parts", "pages/clean.loom"]);
    assert!(folder.join("new/pages/clean.loom").is_file() && !folder.join("new/parts").exists(), "{told}");
    let (output, told) = run(&folder.join("pages"), &["--out", "new", "../parts/row.loom"]);
    assert!(!output.status.success() && told.contains("say --root"), "{told}");
    let (output, _) = run(&folder.join("pages"), &["--out", "new", "--root", "..", "../parts/row.loom"]);
    assert!(output.status.success() && folder.join("pages/new/parts/row.loom").is_file());
}

#[test]
fn pages_that_were_converted_before_go_along_as_they_are() {
    let folder = folder("before");
    run(&folder, &["--write", "parts"]);
    let row = fs::read_to_string(folder.join("parts/row.loom")).unwrap();
    let (output, told) = run(&folder, &["--out", "new", "pages/clean.loom", "parts"]);
    assert!(output.status.success() && told.contains("Converted before, and left as they are: 1."), "{told}");
    assert_eq!(fs::read_to_string(folder.join("new/parts/row.loom")).unwrap(), row);
}

#[test]
fn a_file_that_is_there_already_never_gets_the_names() {
    let folder = folder("names");
    let named = "// converted\nextern color accent\n";
    fs::write(folder.join("names.loom"), named).unwrap();
    let (output, told) = run(&folder, &["--write", "--names", "names.loom", "pages/clean.loom"]);
    assert!(output.status.code() == Some(1) && told.contains("names.loom is there already"), "{told}");
    assert!(is_as_it_was(&folder, "names.loom", named) && is_as_it_was(&folder, "pages/clean.loom", CLEAN));
}

#[test]
fn a_page_keeps_its_line_ends_also_in_comments_and_texts() {
    let folder = folder("ends");
    let page = "/* one\n   two */\nText(\"\"\"\n    a\n    b\n    \"\"\") // three\n";
    fs::write(folder.join("lf.loom"), page).unwrap();
    fs::write(folder.join("crlf.loom"), page.replace('\n', "\r\n")).unwrap();
    let (_, told) = run(&folder, &["--write", "lf.loom", "crlf.loom"]);
    let (lf, crlf) = ["lf.loom", "crlf.loom"].map(|name| fs::read_to_string(folder.join(name)).unwrap()).into();
    assert!(lf.contains("// three") && !lf.contains('\r'), "{told}{lf}");
    assert_eq!(lf.replace("Lf", "Crlf").replace('\n', "\r\n"), crlf);
}

#[test]
fn the_shared_page_is_one_page_however_one_names_it() {
    let folder = folder("shared");
    let (_, told) = run(&folder, &["--shared", "./parts/row.loom", "parts"]);
    assert!(told.starts_with("// converted\ncomponent Row(title: "), "{told}");
}

#[test]
fn arguments_that_make_no_sense_are_refused() {
    let folder = folder("refused");
    let wrong: [&[&str]; 7] = [
        &[],
        &["--what", "pages"],
        &["--out"],
        &["--out", "--write", "pages"],
        &["--write", "--out", "new", "pages"],
        &["--write", "--root", "parts", "parts", "pages"],
        &["missing.loom"],
    ];
    for arguments in wrong {
        let (output, told) = run(&folder, arguments);
        assert!(!output.status.success() && told.starts_with("loom-convert: "), "{arguments:?}: {told}");
    }
    assert!(is_as_it_was(&folder, "pages/clean.loom", CLEAN));
}
