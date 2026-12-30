use loom_compiler::next::{Options, compile};

const START: &str = "enum Way { up, down }
let BY = 10
type Row { id: int, title: string, isOld: bool, parts: [int], way: Way }
extern func rows() -> [Row]
extern func next(row: Row) -> Row?
component Maybe(row: Row) { if row.isOld { Text(row.title) } }
component Nothing(row: Row) { let old = row.isOld }
component Always(row: Row) { if row.isOld { Text(\"old\") } else { Text(row.title) } }
component Panel { content }
component Framed { VStack { content } }
component Tall { VStack { content }.frame(height: 300) }
component Few(parts: [int]) { VStack { for part in parts { Text(\"\\(part)\") } } }
component Rows(all: [Row]) { List { for row in all key row.id { Text(row.title) } } }
component Along(all: [Row], axis: Axis) { ScrollView(axis) { Rows(all: all) } }
component Sided { slot side { Text(\"none\") } }
component Loop(all: [Row]) { for row in all key row.id { Text(row.title) } }
component Two(row: Row) { Text(row.title) Text(\"b\") }
";

fn why(tree: &str) -> Option<String> {
    let source =
        format!("{START}component Main {{ state all = rows() state few = [1] state n = 0 state page = 0\n{tree} }}");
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
fn a_scroller_in_another_along_the_same_axis_needs_a_height() {
    all_refused(
        "This ScrollView scrolls down inside what scrolls down too. Give it a height, as `.frame(height: 200)`",
        &[
            "ScrollView { ScrollView { Text(\"a\") } }",
            "ScrollView { VStack { Text(\"a\") ScrollView { Text(\"b\") }.grow() } }",
            "ScrollView { ScrollView { Text(\"a\") }.frame(width: 90) }",
            "ScrollView { ScrollView { Text(\"a\") }.frame(height: 50%) }",
            "ScrollView { ScrollView { Text(\"a\") }.frame(minHeight: 50) }",
            "ScrollView { ScrollView { Text(\"a\") }.aspect(2) }",
            "ScrollView { ScrollView { Text(\"a\") }.fillWidth() }",
            "List { ScrollView { Text(\"a\") } }",
            "ScrollView { Framed { ScrollView { Text(\"a\") } } }",
            "ScrollView { Sided { side: { ScrollView { Text(\"a\") } } } }",
            "ScrollView { ScrollView(.horizontal) { ScrollView { Text(\"a\") } } }",
            "ScrollView { if n == 1 { Text(\"a\") } else { ScrollView { Text(\"b\") } } }",
        ],
    );
    all_refused(
        "This List scrolls down inside what scrolls down too",
        &[
            "ScrollView { ScrollView(.horizontal) { HStack { Rows(all: all) } } }",
            "ScrollView { Along(all: all, axis: .horizontal) }",
        ],
    );
    all_refused(
        "This ScrollView scrolls sideways inside what scrolls sideways too. Give it a width, as `.frame(width: 200)`",
        &["ScrollView(.horizontal) { ScrollView(.horizontal) { Text(\"a\") } }"],
    );
    all_refused(
        "This List scrolls sideways inside what scrolls sideways too",
        &["ScrollView(.horizontal) { List { List(.horizontal) { Text(\"a\") } } }"],
    );
    all_refused(
        "This Pager scrolls sideways inside what scrolls sideways too",
        &["ScrollView(.horizontal) { Pager($page) { Text(\"a\") }.frame(height: 90) }"],
    );
    all_refused(
        "This ScrollView scrolls down inside what scrolls down too. Give it a height, as `.frame(height: 200)`",
        &[
            "ScrollView { Pager($page) { ScrollView { Text(\"a\") } } }",
            "List { VStack { Pager($page) { Text(\"a\") ScrollView { Text(\"b\") } } } }",
        ],
    );
    all_compile(&[
        "ScrollView { Text(\"a\") List { for row in all key row.id { Text(row.title) } } }",
        "ScrollView { Rows(all: all) Rows(all: all) }",
        "ScrollView { ScrollView { Text(\"a\") }.frame(height: 200) }",
        "ScrollView { ScrollView { Text(\"a\") }.frame(maxHeight: 200) }",
        "ScrollView { Tall { ScrollView { Text(\"a\") } } }",
        "ScrollView { ScrollView { Text(\"a\") }.fillWidth().aspect(2) }",
        "ScrollView { ScrollView { Text(\"a\") }.frame(width: 200).aspect(2) }",
        "ScrollView { VStack { ScrollView { Text(\"a\") } }.aspect(2).fillWidth() }",
        "ScrollView { VStack { ScrollView { Text(\"a\") } Text(\"b\") }.frame(height: n) }",
        "ScrollView { ScrollView(.horizontal) { Text(\"a\") } }",
        "ScrollView { Pager($page) { ScrollView { Text(\"a\") } }.frame(height: 200) }",
        "ScrollView { Pager($page) { ScrollView { Text(\"a\") } }.fillWidth().aspect(1.5) }",
        "ScrollView { Pager($page) { ScrollView { Text(\"a\") }.frame(height: 90) Text(\"b\") } }",
        "ScrollView { Pager($page) { Text(\"a\") } }",
        "List { VStack { Pager($page) { Text(\"a\") } } }",
        "Grid(columns: 2) { Pager($page) { Text(\"a\") } }",
        "Wrap { Pager($page) { Text(\"a\") } }",
        "HStack { Text(\"b\") Pager($page) { Text(\"a\") } }",
        "Pager($page) { ScrollView { Text(\"a\") } Rows(all: all) }",
        "VStack { ScrollView { Text(\"a\") } Rows(all: all) }",
    ]);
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
    all_refused(
        "A row of a List that has no view takes work and shows nothing. Leave such rows out",
        &[
            "List { for row in all key row.id { let old = row.isOld } }",
            "List { for row in all key row.id { Group { let old = row.isOld } } }",
            "List { for row in all key row.id { Nothing(row: row) } }",
            "List { for row in all key row.id { if row.isOld { Text(row.title) } else { Nothing(row: row) } } }",
            "List { for row in all key row.id { if row.isOld { let title = row.title } else { Text(row.title) } } }",
            "List { for row in all key row.id { Panel { let old = row.isOld } } }",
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
fn values_handed_on_through_many_places_are_worked_out_soon() {
    let axes: String =
        (1..30).map(|k| format!("component Turned{k}(axis: Axis) {{ Turned{}(axis: axis) }}\n", k - 1)).collect();
    let lets: String = (1..30).map(|k| format!("let l{k} = n == {k} ? l{0} : l{0} ", k - 1)).collect();
    let page = |tree: &str| {
        format!(
            "{START}component Turned0(axis: Axis) {{ ScrollView(axis) {{ Text(\"a\") }} }}\n{axes}
            component Main {{ state all = rows() state n = 0 {tree} }}"
        )
    };
    let options = Options { component: Some("Main"), ..Options::default() };
    let start = std::time::Instant::now();
    let turned = |axis: &str| {
        let r = compile(&page(&format!("ScrollView {{ Turned29(axis: {axis}) }}")), &options);
        if let Err(e) = &r {
            println!("WHY {}", e.message);
        }
        r.is_ok()
    };
    assert_eq!((turned(".vertical"), turned(".horizontal")), (false, true));
    let looped = |first: &str| {
        let tree = format!("List {{ VStack {{ let l0 = {first} {lets} for i in l29 {{ Text(\"\\(i)\") }} }} }}");
        compile(&page(&tree), &options).is_ok()
    };
    assert_eq!((looped("[1, 2]"), looped("range(n)")), (true, false));
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn a_page_that_would_make_a_pager_build_every_page_is_refused() {
    let all = |start: &str, end: &str, pages: &[&str]| {
        let message = format!("{start} makes a Pager build every page at once. {end}");
        let trees: Vec<_> = pages.iter().map(|pages| format!("Pager($page) {{ {pages} }}")).collect();
        all_refused(&message, &trees.iter().map(String::as_str).collect::<Vec<_>>());
    };
    let leave_out = "Leave such pages out of the list, as `for row in items.filter(row => …)`";
    all(
        "A page that is only an `if` without `else`",
        leave_out,
        &[
            "for row in all key row.id { if row.isOld { Text(row.title) } }",
            "for row in all key row.id { let old = row.isOld if old { Text(row.title) } }",
            "for row in all key row.id { if row.isOld { Text(\"a\") } else if row.id == 1 { Text(\"b\") } }",
            "for row in all key row.id { Group { if row.isOld { Text(row.title) } } }",
            "for row in all key row.id { Maybe(row: row) }",
            "for row in all key row.id { Panel { Maybe(row: row) } }",
            "for row in all key row.id { Sided { side: { Maybe(row: row) } } }",
            "Group { for row in all key row.id { Maybe(row: row) } }",
            "for row in all.slice(0, 51) key row.id { Maybe(row: row) }",
        ],
    );
    all(
        "A page that is only a `switch` with an empty case",
        leave_out,
        &["for row in all key row.id { switch row.way { case .up: Text(\"up\") else: } }"],
    );
    all(
        "A page without a view",
        leave_out,
        &[
            "for row in all key row.id { let old = row.isOld }",
            "for row in all key row.id { Nothing(row: row) }",
            "for row in all key row.id { if row.isOld { Text(row.title) } else { Nothing(row: row) } }",
            "for row in all key row.id { Panel { let old = row.isOld } }",
        ],
    );
    all(
        "A page that can be hidden",
        leave_out,
        &[
            "for row in all key row.id { Text(row.title).hidden(row.isOld) }",
            "for row in all key row.id { if row.isOld { Text(\"a\") } else { Text(\"b\").hidden(n == 1) } }",
        ],
    );
    all(
        "A page of several views",
        "Put them in a `VStack`",
        &[
            "for row in all key row.id { Text(row.title) Text(\"b\") }",
            "for row in all key row.id { Two(row: row) }",
            "for row in all key row.id { Group { Text(row.title) Text(\"b\") } }",
            "for row in all key row.id { if row.isOld { Text(\"a\") } else { Text(\"b\") Text(\"c\") } }",
        ],
    );
    all(
        "A `for` in the `for` of the pages",
        "Put it in a `VStack`, or go through one list of all the pages",
        &[
            "for row in all key row.id { for part in row.parts key part { Text(\"\\(part)\") } }",
            "for i in range(3) { for row in all key row.id { Text(row.title) } }",
            "for i in range(8) { for k in range(8) { Text(\"\\(i + k)\") } }",
            "for i in range(3) { if i == n { Loop(all: all) } else { Text(\"a\") } }",
        ],
    );
    all(
        "A `for` beside other pages",
        "Go through one list of all the pages",
        &[
            "Text(\"a\") Loop(all: all)",
            "Loop(all: all) Loop(all: all)",
            "Group { Text(\"a\") for row in all key row.id { Text(row.title) } }",
        ],
    );
    all(
        "A `for` in an `if` or a `switch`",
        "Put that around the Pager",
        &[
            "Group { if n == 1 { for row in all key row.id { Text(row.title) } } }",
            "Group { if n == 1 { Loop(all: all) } else { Loop(all: all) } }",
        ],
    );
    all(
        "A `for` with `.onMove`",
        "Leave the `.onMove` out",
        &["for row in all key row.id { Text(row.title) }.onMove { move => n = 1 }"],
    );
}

#[test]
fn pages_that_are_built_near_the_screen_or_are_few_compile() {
    all_compile(&[
        "Pager($page) { for row in all key row.id { Text(row.title) } }",
        "Pager($page) { for row in all key row.id { let title = row.title Text(title) } }",
        "Pager($page) { for row in all key row.id { Always(row: row) } }",
        "Pager($page) { for row in all key row.id { VStack { Maybe(row: row) Text(\"b\").hidden(row.isOld) } } }",
        "Pager($page) { for row in all key row.id { VStack { for part in row.parts { Text(\"\\(part)\") } } } }",
        "Pager($page) { for row in all key row.id { switch row.way { case .up: Text(\"up\") else: Text(\"down\") } } }",
        "Pager($page) { for row in all key row.id { Rows(all: all) } }",
        "Pager($page) { Loop(all: all) }",
        "Pager($page) { Group { Loop(all: all) } }",
        "Pager($page) { Panel { for row in all key row.id { Text(row.title) } } }",
        "Pager($page) { Text(\"a\") Text(\"b\").hidden(n == 1) }",
        "Pager($page) { Text(\"a\") Rows(all: all) VStack { Loop(all: all) } }",
        "Pager($page) { for row in all.slice(0, 50) key row.id { Maybe(row: row) } }",
        "Pager($page) { for row in all.slice(0, 50) key row.id { Two(row: row) } }",
        "Pager($page) { for i in range(5) { for k in range(BY) { Text(\"\\(i + k)\") } } }",
        "Pager($page) { Text(\"a\") Loop(all: all.slice(0, 9)) }",
    ]);
}
