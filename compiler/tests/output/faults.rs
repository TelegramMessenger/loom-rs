use loom_compiler::ModuleSource;
use loom_compiler::next::{Options, compile};
use loom_page::{Document, FaultCode, Value, file};

use crate::shown::Shown;
use crate::stopped::texts;
use crate::written::document;

const PAGE: &str = "C:/apps/shop/pages/Main.loom";

fn with_files(source: &str, files: &[(&str, &str, &str)]) -> Document {
    with_files_at(PAGE, source, files)
}

fn with_files_at(page: &str, source: &str, files: &[(&str, &str, &str)]) -> Document {
    let resolver = |path: &str, _: Option<&str>| {
        let found = files.iter().find(|(written, ..)| *written == path).ok_or("not there")?;
        Ok(ModuleSource { id: found.1.to_owned(), text: format!("// converted\n{}", found.2) })
    };
    let options = Options { component: Some("Main"), resolver: Some(&resolver), id: Some(page), ..Options::default() };
    let source = format!("// converted\n{source}");
    let compiled = compile(&source, &options).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let bytes = file::write(&compiled.document);
    let read = file::read(&bytes).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(read.extra, compiled.document.extra);
    read
}

fn told(source: &str) -> Vec<String> {
    Shown::open(with_files(source, &[]), &[]).faults()
}

fn told_by_a_click(states: &str, action: &str) -> Vec<String> {
    let source = format!(
        "type Row {{ n: int, is_on: bool = false, all: [int] = [1, 2] }}
extern action save(value: int)
extern async func pick() -> int
component Main {{
{states}
VStack {{ Text(\"Go\").onTap {{
{action}
}} }} }}"
    );
    let mut page = Shown::open(with_files(&source.replace("is_on", "isOn"), &[]), &[]);
    assert_eq!(page.faults(), [""; 0]);
    page.click("Go");
    page.faults()
}

fn places(document: &Document) -> Vec<(FaultCode, u32)> {
    document.extra.iter().flat_map(|extra| extra.places.iter()).map(|place| (place.code, place.line)).collect()
}

#[test]
fn an_index_outside_a_list_says_its_component_and_line() {
    let page = "component Main {
state rows = [3, 5]
VStack {
Text(\"\\(rows[1])\")
Card(rows: rows)
} }
component Card(rows: [int]) {
Text(\"\\(rows[2])\")
}";
    assert_eq!(told(page), ["index Card Main.loom:9 index 2, 2 items"]);
}

#[test]
fn a_function_outside_a_component_names_none() {
    let page = "func third(rows: [int]) -> int =
rows[2]
component Main {
state rows = [3, 5]
func fourth() -> int = rows[3]
VStack { Text(\"\\(third(rows)) \\(third(rows))\") Text(\"\\(fourth()) \\(fourth())\") }
}";
    assert_eq!(told(page), ["index  Main.loom:3 index 2, 2 items", "index Main Main.loom:6 index 3, 2 items"]);
}

#[test]
fn a_file_is_named_from_the_folder_of_the_page() {
    let card = "component Card(rows: [int]) { Text(\"\\(rows[2])\") }";
    let main = "import \"./Card.loom\"\ncomponent Main { Card(rows: [1]) }";
    for (page, id, name) in [
        (PAGE, "C:/apps/shop/pages/Card.loom", "Card.loom"),
        (PAGE, "C:/apps/shop/pages/parts/Card.loom", "parts/Card.loom"),
        (PAGE, "C:/apps/shop/Card.loom", "../Card.loom"),
        (PAGE, "C:\\apps\\shared\\Card.loom", "../../shared/Card.loom"),
        (PAGE, "C:/other/Card.loom", "Card.loom"),
        (PAGE, "D:/apps/shop/Card.loom", "Card.loom"),
        (PAGE, "/home/me/Card.loom", "Card.loom"),
        ("C:/Main.loom", "C:/parts/Card.loom", "parts/Card.loom"),
        ("//?/C:/apps/Main.loom", "//?/C:/apps/parts/Card.loom", "parts/Card.loom"),
        ("//?/C:/apps/Main.loom", "//?/C:/Users/me/Card.loom", "Card.loom"),
        ("//?/C:/apps/Main.loom", "//?/D:/Users/me/Card.loom", "Card.loom"),
        ("//?/UNC/one/share/apps/Main.loom", "//?/UNC/one/share/apps/parts/Card.loom", "parts/Card.loom"),
        ("//?/UNC/one/share/apps/Main.loom", "//?/UNC/two/share/apps/Card.loom", "Card.loom"),
        ("//one/share/apps/Main.loom", "//one/share/apps/parts/Card.loom", "parts/Card.loom"),
        ("//one/share/apps/Main.loom", "//two/secret/Card.loom", "Card.loom"),
        ("file:///C:/a/Main.loom", "file:///D:/b/Card.loom", "Card.loom"),
        ("/home/me/app/Main.loom", "/home/me/shared/Card.loom", "../shared/Card.loom"),
        ("/home/me/app/Main.loom", "/opt/shared/Card.loom", "Card.loom"),
        ("pages/Main.loom", "shared/Card.loom", "../shared/Card.loom"),
        ("pages/Main.loom", "/home/me/Card.loom", "Card.loom"),
        ("", "C:/apps/Card.loom", "Card.loom"),
    ] {
        let mut page = Shown::open(with_files_at(page, main, &[("./Card.loom", id, card)]), &[]);
        assert_eq!(page.faults(), [format!("index Card {name}:2 index 2, 1 item")], "{id}");
    }
}

#[test]
fn equal_indexes_on_two_lines_are_told_apart() {
    let page = "component Main {
state rows = [3]
VStack {
Text(\"\\(rows[1])\") Text(\"\\(rows[1])\")
Text(\"\\(rows[1])\")
} }";
    assert_eq!(told(page), ["index Main Main.loom:5 index 1, 1 item", "index Main Main.loom:6 index 1, 1 item"]);
    assert_eq!(places(&with_files(page, &[])).len(), 2);
}

#[test]
fn an_index_that_is_known_while_compiling_is_told_too() {
    let page = "let sizes = [5, 8]
func third(all: [int]) -> int = all[2]
component Main { VStack {
Text(\"\\(sizes[1])\")
Text(\"\\(sizes[2])\")
Text(\"\\([1, 2][-1] + 1)\")
Text(\"\\(third([1]))\")
} }";
    let lines = ["6 index 2, 2 items", "7 index -1, 2 items"].map(|line| format!("index Main Main.loom:{line}"));
    let mut all = lines.to_vec();
    all.push("index  Main.loom:3 index 2, 1 item".into());
    assert_eq!(told(page), all);
}

#[test]
fn a_side_that_isnt_reached_tells_nothing() {
    for (shown, answer) in [
        ("n < rows.count() && rows[n].isOn", "false"),
        ("n >= rows.count() || rows[n].isOn", "true"),
        ("n < rows.count() ? rows[n].isOn : false", "false"),
        ("there ?? rows[n].isOn", "true"),
    ] {
        let page = format!(
            "type Row {{ isOn: bool }}
component Main {{
state rows = [Row(isOn: true)]
state n = 1
state there: bool? = true
let isShown = {shown}
VStack {{ Text(\"\\({shown})\") Text(isShown ? \"yes\" : \"no\") }}
}}"
        );
        let mut page = Shown::open(with_files(&page, &[]), &[]);
        assert_eq!(page.faults(), [""; 0], "{shown}");
        assert_eq!(page.places_of(answer).count(), 1, "{shown}");
        assert_eq!(page.places_of(if answer == "true" { "yes" } else { "no" }).count(), 1, "{shown}");
    }
}

#[test]
fn a_condition_that_isnt_reached_tells_nothing() {
    let page = "extern action save(value: int)
component Main {
state rows = [true]
state n = 1
state there: int? = nil
VStack {
if let there && rows[there + 1] { Text(\"on\") } else { Text(\"none\") }
if n < rows.count() && rows[n] { Text(\"on\") } else { Text(\"off\") }
Text(\"Go\").onTap { if n < rows.count() && rows[n] { save(1) } else { save(2) } }
} }";
    let mut page = Shown::open(with_files(page, &[]), &[]);
    page.click("Go");
    assert_eq!(page.did(), "save[Int(2)]\n");
    assert_eq!((page.places_of("off").count(), page.places_of("none").count()), (1, 1));
    assert_eq!(page.faults(), [""; 0]);
}

#[test]
fn a_write_outside_a_list_is_told_once() {
    let rows = "state rows = [Row(n: 1)]\nstate grid = [[1]]\nstate i = 1";
    for (action, index) in [
        ("rows[i] = Row(n: 2)", "1, 1 item"),
        ("rows[i].n = 2", "1, 1 item"),
        ("rows[i].n += 2", "1, 1 item"),
        ("rows[i].all[0] = 2", "1, 1 item"),
        ("rows[0].all[2] = 5", "2, 2 items"),
        ("rows[0].all[2] += 5", "2, 2 items"),
        ("rows[i].all.append(3)", "1, 1 item"),
        ("grid[0][4] = 5", "4, 1 item"),
        ("grid[4][0] = 5", "4, 1 item"),
        ("var all = [1, 2]; all[i + 1] = 3; save(all.count())", "2, 2 items"),
        ("withAnimation(.spring) { rows[i].n = 2 }", "1, 1 item"),
        ("if i == 1 { save(1); rows[i].n = 2 }", "1, 1 item"),
        ("if i == 0 { save(1) } else { rows[i] = Row(n: 2) }", "1, 1 item"),
    ] {
        assert_eq!(told_by_a_click(rows, action), [format!("index Main Main.loom:10 index {index}")], "{action}");
    }
}

#[test]
fn a_write_inside_a_list_tells_nothing_and_works() {
    let states = "state rows = [Row(n: 1), Row(n: 2)]\nstate i = 1";
    let action = "rows[i].n += 5; rows[i].all[1] = 9; var all = rows[i].all; all[0] = 4
save(rows[i].n * 1000 + rows[i].all[1] * 100 + all[0] * 10 + all.count())";
    let source = format!(
        "type Row {{ n: int, all: [int] = [1, 2] }}
extern action save(value: int)
component Main {{ {states}
VStack {{ Text(\"Go\").onTap {{ {action} }} }} }}"
    );
    let mut page = Shown::open(with_files(&source, &[]), &[]);
    page.click("Go");
    assert_eq!((page.did(), page.faults()), ("save[Int(7942)]\n".into(), Vec::new()));
}

#[test]
fn asking_for_what_may_be_missing_has_no_place() {
    let page = document(
        "component Main {
        state rows = [3] state ages = [\"Ann\": 31]
        VStack {
            Text(\"\\(rows.at(4) ?? 0) \\(ages[\"Cleo\"] ?? 0)\")
            for row, i in rows { Text(\"\\(i)\\(row)\") }
            Text(\"Go\").onTap { rows.remove(at: 7); ages[\"Ben\"] = 3; for row in rows { save(row) } }
        } }",
    );
    let codes: Vec<_> = places(&page).into_iter().map(|(code, _)| code).collect();
    assert!(matches!(codes[..], [FaultCode::Loop { .. }]), "{codes:?}");
}

#[test]
fn a_loop_past_its_limit_says_its_line() {
    let action = "var sum = 0
for b in [1, 2, 3] { sum += b }
for a in range(60000) { sum += a }
save(sum)";
    let told = told_by_a_click("", action);
    assert_eq!(told, ["steps Main Main.loom:10 100000 steps"]);
}

#[test]
fn a_row_that_is_gone_after_a_wait_tells_nothing() {
    for line in [
        "Line($rows[i].isOn, id: row.id)",
        "Shown(rows[i].isOn, id: row.id)",
        "Numbered($rows, at: order[i], id: row.id)",
        "let at = i * 1 Text(\"\\(at) \\(at)\") Line($rows[at].isOn, id: row.id)",
        "Around($rows[i], id: row.id)",
        "Numbered($rows, at: i, id: row.id)",
        "Numbered($rows, at: i + 0, id: row.id)",
    ] {
        for action in ["isOn = true", "isOn.toggle()", "if isOn { say(\"on\") }"] {
            let page = format!(
                "type Row {{ id: int, isOn: bool = false }}
extern async func pick() -> int
extern action say(text: string)
component Main {{
state rows = [Row(id: 1), Row(id: 2)]
state order = [0, 1]
VStack {{
for row, i in rows key row.id {{ {line} }}
Text(\"Drop\").onTap {{ rows.remove(at: 1); order.remove(at: 1) }}
}} }}
component Numbered($rows: [Row], at: int, id: int) {{ Line($rows[at].isOn, id: id) }}
component Around($row: Row, id: int) {{ Line($row.isOn, id: id) }}
component Shown(isOn: bool, id: int) {{ Text(\"Wait \\(id)\").onTap {{ await pick(); if isOn {{ say(\"on\") }} }} }}
component Line($isOn: bool, id: int) {{ Text(\"Wait \\(id)\").onTap {{ await pick(); {action} }} }}"
            );
            let mut page = Shown::open(with_files(&page, &[]), &[]);
            page.click("Wait 2");
            page.click("Drop");
            page.wait(1.0);
            page.answer(Ok(1.into()));
            assert_eq!(page.faults(), [""; 0], "{line}, {action}");
        }
    }
}

#[test]
fn a_place_stays_with_code_that_is_taken_into_other_code() {
    let page = "component Main {
state all = [true]
VStack {
CheckBox(all[0]) { Text(\"a\") }
.accessibility(hidden: all[3])
Button(\"b\")
.disabled(all[2])
} }";
    assert_eq!(told(page), ["index Main Main.loom:6 index 3, 1 item", "index Main Main.loom:8 index 2, 1 item"]);
}

#[test]
fn a_long_value_stays_named_where_its_code_is_taken_into_other_code() {
    let page = "component Main {
state all = [true] state isOn = false
VStack {
Toggle(isOn) { Text(\"a\") }
.accessibility(hidden: all.any(one => one))
} }";
    assert_eq!(lines(&with_files(page, &[]), whole), [6, 6]);
}

#[test]
fn a_size_that_is_never_a_number_has_a_place() {
    let page = "let far = 1000000.0 * 1000000.0
let further = far * far * far * far * far * far * far
component Main {
Text(\"a\").frame(width: (further * further * further * further) * 0)
}";
    assert_eq!(lines(&with_files(page, &[]), whole), [5]);
}

#[test]
fn a_choice_before_an_index_gives_a_view_what_it_gave_before() {
    let page = "func deep(n: int, all: [int]) -> int = n == 0 ? (all.at(7) ?? all[0]) : deep(n - 1, all: all) + 1
component Main { state flags = [true, false] state all = [5] state n = 30
let far = flags[9]
VStack {
Text(\"\\(flags[9] && flags[0])\")
Text(\"\\(flags[1] && flags[0])\")
Text(\"\\(flags[0] || flags[9])\")
Text(\"\\(all.at(4) ?? all[0])\")
Text(\"\\(deep(n, all: all))\")
Text(\"\\(far && flags[0])\\(far && flags[1])\")
Text(\"\\(flags[9] && flags[0] && flags[0] && flags[0] && flags[0])\")
Text(\"\\(flags[0] && flags[0] && flags[0] && flags[0] && flags[1])\")
} }";
    let mut page = Shown::open(with_files(page, &[]), &[]);
    assert_eq!(texts(&page), ["", "false", "true", "5", "35", "", "", "false"]);
    page.set("n", Value::Int(31));
    assert_eq!(texts(&page)[4], "36");
}

#[test]
fn a_write_has_no_more_places_than_it_needs() {
    for (action, count) in [
        ("rows[i] = Row(n: 2)", 1),
        ("rows[i].n = 2", 1),
        ("rows[i].n += 2", 1),
        ("rows[i].inner.n = 2", 1),
        ("rows[i].all.append(3)", 1),
        ("rows[i].all[0] = 2", 2),
        ("rows[i].inner.all[0] = 2", 2),
    ] {
        let page = document(&format!(
            "type Inner {{ n: int = 0, all: [int] = [1, 2] }}
            type Row {{ n: int, all: [int] = [1, 2], inner: Inner = Inner() }}
            component Main {{ state rows = [Row(n: 1)] state i = 0 Text(\"Go\").onTap {{ {action} }} }}"
        ));
        assert_eq!(places(&page).len(), count, "{action}");
    }
}

#[test]
fn a_key_that_is_worked_out_again_has_no_place_there() {
    for (moved, then) in [(".onMove { e => say(e.key) }", ""), ("", "await pick(); isOn = true")] {
        let page = document(
            &format!(
                "component Main {{
                state names = [\"a\", \"b\"] state rows = [0, 1] state all = [false, false]
                VStack {{ for row, i in rows key names[row] {{ Line($isOn: all[i]) }}{moved} }}
            }}
            component Line($isOn: bool) {{ Text(\"Go\").onTap {{ {then} }} }}"
            )
            .replace("$isOn: all[i]", "$all[i]"),
        );
        let indexes = places(&page).into_iter().filter(|(code, _)| matches!(code, FaultCode::Index { .. })).count();
        assert_eq!(indexes, 1, "{moved}{then}");
    }
}

#[test]
fn a_key_that_an_action_keeps_from_its_start_has_no_place() {
    let page = document(
        "component Main {
            state names = [\"a\", \"b\"] state words = \"\"
            VStack { for i in range(names.count()) key names[i] { Form($words) } }
        }
        component Form($words: string) { VStack {
            TextField($words).id(\"field\")
            Text(\"Go\").onTap { await pick(); ui.focus(\"field\") } } }",
    );
    assert_eq!(places(&page).len(), 1);
}

fn lines(document: &Document, kind: fn(&FaultCode) -> bool) -> Vec<u32> {
    let mut lines: Vec<u32> = places(document).iter().filter(|(code, _)| kind(code)).map(|(_, line)| *line).collect();
    lines.sort_unstable();
    lines
}

fn whole(code: &FaultCode) -> bool {
    matches!(code, FaultCode::Expression { .. })
}

fn part(code: &FaultCode) -> bool {
    matches!(code, FaultCode::Index { .. })
}

#[test]
fn only_a_size_that_may_be_no_number_has_a_place() {
    for (size, count) in [
        ("w", 1),
        ("w * 2", 1),
        ("isBig ? w : 4", 1),
        ("abs(w)", 1),
        ("n", 0),
        ("n * 2", 0),
        ("40", 0),
        ("half", 0),
        ("isBig ? 40 : 12.5", 0),
        ("isBig ? n : half", 0),
    ] {
        for modifier in [format!(".frame(width: {size})"), format!(".padding({size})")] {
            let page = format!(
                "let half = 20.5
component Main {{ state w = 1.5 state n = 2 state isBig = false
Text(\"a\"){modifier}
}}"
            );
            assert_eq!(lines(&with_files(&page, &[]), whole).len(), count, "{modifier}");
        }
    }
}

#[test]
fn a_size_a_component_is_given_is_looked_at_where_it_comes_from() {
    let page = "component Main { state w = 1.5 state isBig = false VStack {
Card(wide: isBig ? 40 : 12.5)
Card(wide: w)
} }
component Card(wide: number) {
Text(\"a\").frame(width: wide)
}";
    assert_eq!(lines(&with_files(page, &[]), whole), [7]);
}

#[test]
fn equal_sizes_on_two_lines_are_two_and_on_one_line_one() {
    let page = "component Main { state w = 1.5 VStack(spacing: w) {
Text(\"a\").frame(width: w, height: w).padding(h: w)
Text(\"b\").frame(minWidth: w)
List(spacing: w) { Text(\"c\").opacity(w) }
} }";
    assert_eq!(lines(&with_files(page, &[]), whole), [2, 3, 4, 5]);
}

#[test]
fn an_expression_with_a_loop_or_a_function_that_calls_itself_has_a_place() {
    let page = "func deep(n: int) -> int = n == 0 ? 0 : 1 + deep(n - 1)
func total(all: [int]) -> int = all.map(n => n * 2 + all.count() + n * 3).sum() + all.count() * all.count()
component Main { state all = [1, 2] state n = 0 VStack {
Text(\"\\(all.count())\\(all.sum())\\(n + 1)\")
Text(\"\\(all.filter(a => a > n).count())\")
Text(\"\\(all.filter(a => a > n).count())\").onTap { n = deep(n) }
Text(\"\\(deep(n))\")
Text(\"\\(total(all))\")
} }";
    let page = with_files(page, &[]);
    assert_eq!(lines(&page, whole), [3, 6, 7, 7, 8]);
    assert_eq!(lines(&page, part), [2]);
}

#[test]
fn a_call_of_the_app_has_a_place_on_each_line() {
    let page = "extern func look(at: int) -> int
component Main { state n = 0 VStack {
Text(\"\\(look(n))\")
Text(\"\\(look(n))\").onTap { n = look(n) + format.number(n).count() }
} }";
    assert_eq!(lines(&with_files(page, &[]), part), [4, 5, 5]);
}

#[test]
fn a_view_tells_nothing_of_a_size_a_call_or_a_key_without_a_row() {
    let page = "func deep(n: int) -> int = n == 0 ? 0 : 1 + deep(n - 1)
component Main { state ids = [5, 6] state w = 1.5 state n = 0 VStack {
for r in [0, 1] key ids[r] { Text(\"\\(deep(n))\").frame(width: w) }
} }";
    let mut page = Shown::open(with_files(page, &[]), &[]);
    page.set("n", Value::Int(1000));
    page.set("w", Value::Double(f64::NAN));
    page.set("ids", Value::list(vec![Value::Int(7), Value::Int(8)]));
    assert_eq!(page.faults(), [""; 0]);
    page.set("ids", Value::list(vec![Value::Int(7)]));
    assert_eq!(page.faults(), ["index Main Main.loom:4 index 1, 1 item"]);
}

#[test]
fn equal_gaps_on_two_lines_are_still_equal() {
    for gap in ["w", "all[0] * 1.5", "all.filter(a => a > all[1]).count() * w"] {
        let page = format!(
            "component Main {{ state w = 1.5 state all = [1, 2]
Wrap(
spacing: {gap},
rowSpacing: {gap}) {{ Text(\"a\") }}
}}"
        );
        assert_eq!(lines(&with_files(&page, &[]), whole)[0], 4, "{gap}");
    }
}
