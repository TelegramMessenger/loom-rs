use std::fs;
use std::path::Path;
use std::thread;

fn parse_on_stack(source: String, stack: usize) -> Result<(), String> {
    thread::Builder::new()
        .stack_size(stack)
        .spawn(move || loom_compiler::parse(&source).map(|_| ()).map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap()
}

fn stack() -> usize {
    std::env::var("LOOM_TEST_STACK").ok().and_then(|s| s.parse().ok()).unwrap_or(1024 * 1024)
}

#[test]
fn the_deepest_pages_fit_the_stack() {
    let edge = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/pages/edge");
    for entry in fs::read_dir(edge).unwrap() {
        let path = entry.unwrap().path();
        let source = fs::read_to_string(&path).unwrap();
        for line in source.lines() {
            let _ = parse_on_stack(line.to_owned(), stack());
        }
    }
}

#[test]
fn ternaries_count_as_nesting() {
    let source = format!("let x = {}1{}", "a ? ".repeat(200), " : 2".repeat(200));
    assert_eq!(parse_on_stack(source, stack()).unwrap_err(), "1:517: nesting deeper than 128 levels");
    let source = format!("let x = 1{}", " ? 1 : b".repeat(200));
    assert!(parse_on_stack(source, stack()).unwrap_err().ends_with("nesting deeper than 128 levels"));
}
