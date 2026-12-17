use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, Options, compile};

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
