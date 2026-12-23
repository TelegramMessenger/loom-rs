use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, ModuleSource, Options, compile};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false },
    )
}

#[test]
fn a_block_in_a_color_is_an_error_at_its_modifier() {
    for (name, arguments) in [
        ("background", ".accent, opacity: {}"),
        ("color", ".text, alpha: {}"),
        ("tint", "light: {}, dark: .accent"),
        ("border", "light: .text, dark: {}, width: 1"),
    ] {
        let error = compiled(&format!("VStack {{\n    Rect().{name}({arguments})\n}}")).err().unwrap();
        assert!(error.message.starts_with(&format!("unknown action modifier .{name}")), "{}", error.message);
        assert_eq!((error.line, error.column), (2, 12));
    }
    assert!(compiled("VStack {\n    Rect().background(.accent, opacity: 0.5)\n}").is_ok());
}

#[test]
fn either_branch_can_be_nil_for_an_optional_type() {
    let page = |value: &str| {
        format!(
            "type Row {{ title: string, footer: string? }}\n\
             component Cell(row: Row) {{ Text(row.footer ?? row.title) }}\n\
             state on = true\n\
             VStack {{\n    let a: string? = {value}\n    Text(a ?? \"\")\n    Cell(row: [\"title\": \"a\", \"footer\": {value}])\n}}"
        )
    };
    for value in ["on ? \"x\" : nil", "on ? nil : \"x\"", "on ? nil : on ? \"x\" : nil", "on ? \"x\" : \"y\"", "nil"] {
        assert!(compiled(&page(value)).is_ok(), "{value}");
    }
    let error = compiled(&page("on ? 3 : nil")).err().unwrap();
    assert_eq!(error.message, "expected string, got int");
}

#[test]
fn a_module_that_waits_imports_its_libraries_itself() {
    let outcome = |module: &str, page: &str| {
        let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "parts.loom".into(), text: module.into() });
        let options = Options {
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: Some(&resolve),
            source_id: Some("page.loom"),
            lints: false,
            pixels: false,
        };
        compile(page, &options).map(|_| ()).map_err(|e| (e.file, e.message))
    };
    let go = "component Go() { Text(\"\").onTap { await time.sleep(1); scroll.to(\"list\", \"bottom\") } }";
    assert_eq!(outcome(&format!("import scroll\nimport time\n{go}"), "import \"./parts.loom\"\nGo()"), Ok(()));
    assert_eq!(
        outcome(&format!("import scroll\n{go}"), "import time\nimport \"./parts.loom\"\nGo()"),
        Err((Some("parts.loom".into()), "add `import time` to use time.sleep".into()))
    );
}

#[test]
fn a_method_call_needs_its_commas_as_a_call_does() {
    for call in ["join(names, \"a\" \"b\")", "names.join(\"a\" \"b\")"] {
        let error = compiled(&format!("state names = [\"\"]\nText({call})")).err().unwrap();
        assert_eq!(error.message, "expected ',' or ')'", "{call}");
    }
    assert!(compiled("state names = [\"\"]\nText(names.join(\", \",))").is_ok());
}

#[test]
fn items_and_fields_do_not_mix() {
    for value in ["[1, \"a\": 2]", "[\"a\": 1, 2]"] {
        let error = compiled(&format!("state x = {value}\nText(\"\")")).err().unwrap();
        assert_eq!(error.message, "key: value entries cannot mix with list items", "{value}");
    }
}
