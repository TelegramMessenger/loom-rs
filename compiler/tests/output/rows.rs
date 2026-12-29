use loom_compiler::next::{Options, compile};

const START: &str = "enum Way { up, down }
let BY = 10
type Row { id: int, title: string, isOld: bool, parts: [int], way: Way }
extern func rows() -> [Row]
extern func next(row: Row) -> Row?
component Maybe(row: Row) { if row.isOld { Text(row.title) } }
component Always(row: Row) { if row.isOld { Text(\"old\") } else { Text(row.title) } }
component Panel { content }
component Framed { VStack { content } }
component Few(parts: [int]) { VStack { for part in parts { Text(\"\\(part)\") } } }
component Sided { slot side { Text(\"none\") } }
";

fn why(tree: &str) -> Option<String> {
    let source = format!("{START}component Main {{ state all = rows() state few = [1] state n = 0\n{tree} }}");
    let options = Options { component: Some("Main"), ..Options::default() };
    compile(&source, &options).err().map(|error| error.message.to_string())
}

fn all_refused(message: &str, trees: &[&str]) {
    for tree in trees {
        let why = why(tree).unwrap_or_else(|| panic!("{tree} compiles"));
        assert!(why.starts_with(message), "{tree}: {why}");
    }
}

fn all_compile(trees: &[&str]) {
    for tree in trees {
        assert_eq!(why(tree), None, "{tree}");
    }
}

#[test]
fn a_stack_between_a_list_and_its_loop_needs_a_bounded_length() {
    let row = "Text(row.title)";
    all_refused(
        "This VStack between a List and its `for` builds every row at once. Put the `for` directly in the List",
        &[
            &format!("List {{ VStack {{ for row in all key row.id {{ {row} }} }} }}"),
            &format!("List {{ Framed {{ for row in all key row.id {{ {row} }} }} }}"),
            &format!("List {{ VStack {{ Text(\"a\") if n == 1 {{ for row in all key row.id {{ {row} }} }} }} }}"),
            &format!("List {{ VStack {{ HStack {{ for row in all key row.id {{ {row} }} }} }} }}"),
            &format!("List {{ Panel {{ Group {{ VStack {{ for row in all key row.id {{ {row} }} }} }} }} }}"),
            &format!("ScrollView {{ List {{ VStack {{ for row in all key row.id {{ {row} }} }} }} }}"),
            &format!("List {{ VStack {{ for row in all.slice(1) key row.id {{ {row} }} }} }}"),
            &format!("List {{ VStack {{ for row in all.slice(1, -1) key row.id {{ {row} }} }} }}"),
            &format!("List {{ VStack {{ for row in all.slice(0, 51) key row.id {{ {row} }} }} }}"),
            &format!("List {{ VStack {{ for row in all.slice(0, n) key row.id {{ {row} }} }} }}"),
            "List { VStack { for i in range(n) { Text(\"\\(i)\") } } }",
            "List { VStack { for i in range(51) { Text(\"\\(i)\") } } }",
            "List { VStack { for i in range(8) { for k in range(8) { Text(\"\\(i + k)\") } } } }",
            "List { Few(parts: few) Few(parts: [1, 2]) }",
        ],
    );
    all_compile(&[
        &format!("List {{ for row in all key row.id {{ {row} }} }}"),
        &format!(
            "List {{ Group {{ for row in all key row.id {{ {row} }} }} Panel {{ for row in all key row.id {{ {row} }} }} }}"
        ),
        &format!("VStack {{ for row in all key row.id {{ {row} }} }}"),
        &format!("ScrollView {{ VStack {{ for row in all key row.id {{ {row} }} }} }}"),
        "List { for row in all key row.id { VStack { for part in row.parts { Text(\"\\(part)\") } } } }",
        "List { for row in all key row.id { Few(parts: row.parts) } }",
        &format!("List {{ VStack {{ for row in all.slice(0, 50) key row.id {{ {row} }} }} }}"),
        &format!("List {{ VStack {{ for row in all.slice(-3) key row.id {{ {row} }} }} }}"),
        &format!("List {{ VStack {{ for row in all.filter(r => r.isOld).slice(0, 5) key row.id {{ {row} }} }} }}"),
        &format!("List {{ VStack {{ let top = all.slice(0, BY) for row in top key row.id {{ {row} }} }} }}"),
        "List { VStack { for i in range(5, 55) { Text(\"\\(i)\") } } }",
        "List { VStack { for i in range(5) { for k in range(BY) { Text(\"\\(i + k)\") } } } }",
        "List { VStack { for way in Way.allCases key way { Text(\"way\") } for i in [1, 2, 3].map(x => x + 1) { Text(\"\\(i)\") } } }",
        "List { Few(parts: [1]) Few(parts: [1, 2]) }",
    ]);
}

#[test]
fn a_loop_over_options_or_spans_makes_no_rows() {
    all_compile(&[
        "List { ComboBox($n) { for row in all key row.id { Option(row.id) { Text(row.title) } } } }",
        "List { HStack { Text(\"a\") ComboBox($n) { for row in all key row.id { Option(row.id) { Text(row.title) } } } } }",
        "List { Segments($n) { for row in all key row.id { Option(row.id) { Text(row.title) } } } }",
        "List { Text { for row in all key row.id { Span(row.title) } } }",
    ]);
}

#[test]
fn a_row_that_can_show_nothing_belongs_out_of_the_list() {
    let row = "Text(row.title)";
    all_refused(
        "A row of a List that is only an `if` without `else` can show nothing. Leave such rows out of the list, as \
         `for row in items.filter(row => …)`",
        &[
            &format!("List {{ for row in all key row.id {{ if row.isOld {{ {row} }} }} }}"),
            &format!("List {{ for row in all key row.id {{ let old = row.isOld if old {{ {row} }} }} }}"),
            "List { for row in all key row.id { if let next = next(row) { Text(next.title) } } }",
            &format!(
                "List {{ for row in all key row.id {{ if row.isOld {{ {row} }} else if row.id == 1 {{ {row} }} }} }}"
            ),
            &format!("List {{ for row in all key row.id {{ Group {{ if row.isOld {{ {row} }} }} }} }}"),
            "List { for row in all key row.id { Maybe(row: row) } }",
            "List { for row in all key row.id { Panel { Maybe(row: row) } } }",
            "List { for row in all key row.id { Panel { Panel { if row.isOld { Text(row.title) } } } } }",
            "List { for row in all key row.id { Sided { side: { if row.isOld { Text(row.title) } } } } }",
            &format!("List {{ if n == 1 {{ for row in all key row.id {{ if row.isOld {{ {row} }} }} }} }}"),
            &format!("ScrollView {{ List {{ for row in all key row.id {{ if row.isOld {{ {row} }} }} }} }}"),
        ],
    );
    all_refused(
        "A row of a List that is only an `if` without `else` can show nothing",
        &["List { for row in all key row.id { for part in row.parts { if part > 1 { Text(\"\\(part)\") } } } }"],
    );
    all_refused(
        "A row of a List that is only a `switch` with an empty case can show nothing",
        &[&format!("List {{ for row in all key row.id {{ switch row.way {{ case .up: {row} else: }} }} }}")],
    );
    all_refused(
        "A row of a List that can be hidden takes work and shows nothing",
        &[
            &format!("List {{ for row in all key row.id {{ {row}.hidden(row.isOld) }} }}"),
            &format!("List {{ for row in all key row.id {{ VStack {{ {row} }}.hidden(row.isOld) }} }}"),
            "List { for row in all key row.id { Always(row: row).hidden(row.isOld) } }",
            &format!(
                "List {{ for row in all key row.id {{ if row.isOld {{ {row} }} else {{ {row}.hidden(n == 1) }} }} }}"
            ),
        ],
    );
    all_compile(&[
        &format!("List {{ for row in all.filter(r => r.isOld) key row.id {{ {row} }} }}"),
        &format!("List {{ for row in all key row.id {{ if row.isOld {{ {row} }} else {{ Text(\"new\") }} }} }}"),
        &format!("List {{ for row in all key row.id {{ if row.isOld {{ Text(\"old\") }} {row} }} }}"),
        &format!("List {{ for row in all key row.id {{ {row} Text(\"more\").hidden(row.isOld) }} }}"),
        &format!(
            "List {{ for row in all key row.id {{ switch row.way {{ case .up: {row} else: Text(\"down\") }} }} }}"
        ),
        "List { for row in all key row.id { Always(row: row) } }",
        "List { if n == 1 { Text(\"head\") } Text(\"foot\").hidden(n == 2) }",
        &format!("VStack {{ for row in all key row.id {{ if row.isOld {{ {row} }} }} }}"),
        &format!("List {{ for row in all key row.id {{ {row} }} }}.hidden(n == 1)"),
    ]);
}

#[test]
fn a_page_with_many_components_in_each_other_is_checked_soon() {
    let levels: String = (1..13)
        .map(|k| {
            let inside = format!("Part{}(row: row)", k - 1);
            format!("component Part{k}(row: Row) {{ if row.isOld {{ {inside} }} else {{ {inside} }} }}\n")
        })
        .collect();
    let source = format!(
        "{START}component Part0(row: Row) {{ Text(row.title) }}\n{levels}
        component Main {{ state all = rows() List {{ for row in all key row.id {{ Part12(row: row) }} }} }}"
    );
    let start = std::time::Instant::now();
    let compiled = compile(&source, &Options { component: Some("Main"), ..Options::default() });
    assert!(compiled.is_ok(), "{:?}", compiled.err().map(|error| error.message.to_string()));
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn a_length_handed_on_through_many_lets_is_worked_out_soon() {
    let lets: String = (1..30).map(|k| format!("let l{k} = n == {k} ? l{0} : l{0} ", k - 1)).collect();
    let start = std::time::Instant::now();
    let looped = |first: &str| {
        let tree = format!("List {{ VStack {{ let l0 = {first} {lets} for i in l29 {{ Text(\"\\(i)\") }} }} }}");
        why(&tree).is_none()
    };
    assert_eq!((looped("[1, 2]"), looped("range(n)")), (true, false));
    assert!(start.elapsed().as_secs() < 5);
}
