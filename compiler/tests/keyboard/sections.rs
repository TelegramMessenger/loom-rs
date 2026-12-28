use std::collections::HashMap;

use loom_page::json;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, MOVE, Pointer, UP};
use loom_page::view::{Act, Role, To, WHOLE};

use crate::page::Page;
use crate::spoken::{Random, setting};

const SIZE: (f64, f64) = (300.0, 400.0);

fn numbers(page: &Page) -> Vec<String> {
    let list = page.view.spoken().unwrap().entries();
    let top = list.iter().position(|s| s.role == Role::List).unwrap() as u32;
    let rows = list.iter().filter(|s| s.parent == top);
    rows.map(|s| match (s.role, s.places) {
        (Role::Heading, 0) => format!("# {}", s.label),
        (_, 0) => s.label.to_string(),
        _ => format!("{} {}/{}", s.label, s.place, s.places),
    })
    .collect()
}

#[track_caller]
fn counts(source: &str, expected: &[&str]) {
    assert_eq!(numbers(&Page::open(&format!("component Page {{ {source} }}"), SIZE)), expected);
}

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

#[test]
fn each_heading_starts_a_new_count() {
    counts(
        r#"List {
        for i in range(7) {
            if i == 2 || i == 5 {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }"#,
        &["0 1/2", "1 2/2", "# 2", "3 1/2", "4 2/2", "# 5", "6 1/1"],
    );
    counts(
        r#"List {
        for i in range(4) {
            if i == 0 {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }"#,
        &["# 0", "1 1/3", "2 2/3", "3 3/3"],
    );
}

#[test]
fn a_section_can_be_empty() {
    counts(
        r#"List {
        for i in range(6) {
            if i == 1 || i == 2 || i == 5 {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }"#,
        &["0 1/1", "# 1", "# 2", "3 1/2", "4 2/2", "# 5"],
    );
    counts(r#"List { for i in range(2) { Text("\(i)").sticky() } }"#, &["# 0", "# 1"]);
}

#[test]
fn a_list_without_headings_counts_all_its_rows() {
    counts(
        r#"List {
        for i in range(3) {
            if i == 3 {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
        for i in range(2) {
            Text("b\(i)")
        }
    }"#,
        &["0 1/5", "1 2/5", "2 3/5", "b0 4/5", "b1 5/5"],
    );
    counts(r#"List { for i in range(4) { if i != 1 { Text("\(i)") } } }"#, &["0 1/4", "2 3/4", "3 4/4"]);
}

#[test]
fn a_section_goes_on_through_the_loops_of_a_list() {
    counts(
        r#"List {
        for i in range(3) {
            if i == 1 {
                Text("a\(i)").sticky()
            } else {
                Text("a\(i)")
            }
        }
        for i in range(2) {
            Text("b\(i)")
        }
        for i in range(3) {
            if i == 1 {
                Text("c\(i)").sticky()
            } else {
                Text("c\(i)")
            }
        }
    }"#,
        &["a0 1/1", "# a1", "a2 1/4", "b0 2/4", "b1 3/4", "c0 4/4", "# c1", "c2 1/1"],
    );
}

#[test]
fn a_heading_beside_the_loops_starts_no_count_yet() {
    counts(
        r#"state shown = true
    List {
        Text("Friends").sticky()
        for i in range(2) { Text("f\(i)") }
        Text("Just a text")
        for i in range(1) { Text("m\(i)") }
        if shown { Text("Groups").sticky() }
        for i in range(3) { Text("g\(i)") }
    }"#,
        &["Friends", "f0 1/6", "f1 2/6", "Just a text", "m0 3/6", "Groups", "g0 4/6", "g1 5/6", "g2 6/6"],
    );
}

#[test]
fn a_heading_and_a_row_can_come_from_one_turn_of_the_loop() {
    counts(
        r#"List { for i in range(5) { if i == 0 || i == 3 { Text("h\(i)").sticky() } Text("\(i)") } }"#,
        &["# h0", "0 1/3", "1 2/3", "2 3/3", "# h3", "3 1/2", "4 2/2"],
    );
    counts(
        r#"List { for i in range(4) { Text("\(i)") if i == 1 { Text("h\(i)").sticky() } } }"#,
        &["0 1/2", "1 2/2", "# h1", "2 1/2", "3 2/2"],
    );
    counts(
        r#"List { for i in range(3) { Text("a\(i)") if i == 1 { Text("h").sticky() Text("b") } } }"#,
        &["a0 1/2", "a1 2/2", "# h", "b 1/2", "a2 2/2"],
    );
    counts(r#"List { for i in range(2) { Text("a\(i)") Text("b\(i)") } }"#, &["a0 1/2", "b0 1/2", "a1 2/2", "b1 2/2"]);
}

#[test]
fn a_role_makes_a_heading_and_takes_none_away() {
    counts(
        r#"List { for i in range(4) { Text("\(i)").accessibility(role: i == 1 ? .heading : .group) } }"#,
        &["0 1/1", "# 1", "2 1/2", "3 2/2"],
    );
    counts(
        r#"List {
        for i in range(3) {
            if i == 1 {
                Text("\(i)").accessibility(role: .button).sticky()
            } else {
                Text("\(i)").accessibility(role: .button)
            }
        }
    }"#,
        &["0 1/1", "1", "2 1/1"],
    );
}

#[test]
fn a_heading_that_isn_t_said_still_starts_a_new_count() {
    counts(
        r#"List {
        for i in range(4) {
            if i == 1 {
                Text("\(i)").accessibility(role: .group, hidden: i == 1).sticky()
            } else {
                Text("\(i)").accessibility(role: .group, hidden: i == 1)
            }
        }
    }"#,
        &["0 1/1", "2 1/2", "3 2/2"],
    );
}

#[test]
fn a_heading_deeper_in_a_row_starts_nothing() {
    counts(
        r#"List { for i in range(3) { VStack(spacing: 8, alignment: .center) { if i == 1 { Text("h").sticky() } Text("\(i)") } } }"#,
        &["0 1/3", "h 2/3", "2 3/3"],
    );
}

#[test]
fn a_grid_and_a_list_across_count_by_sections() {
    let cells = r#"for i in range(5) { if i == 0 || i == 3 { Text("\(i)").sticky() } else { Text("\(i)") } }"#;
    let expected = ["# 0", "1 1/2", "2 2/2", "# 3", "4 1/1"];
    counts(&format!("ScrollView {{ List(spacing: 8, columns: 2) {{ {cells} }} }}"), &expected);
    counts(&format!("ScrollView(.horizontal) {{ List(.horizontal) {{ {cells} }} }}"), &expected);
}

#[test]
fn rows_of_a_loop_inside_a_row_have_no_number() {
    counts(
        r#"List { for g in range(2) { Text("g\(g)").sticky() for i in range(2) { Text("\(g)\(i)") } } }"#,
        &["# g0", "00", "01", "# g1", "10", "11"],
    );
}

#[test]
fn a_row_that_becomes_a_heading_starts_a_new_count() {
    let mut page = Page::open(
        r#"component Page(at: int = -1) {
    List {
        for i in range(4) {
            if i == at {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }
}"#,
        SIZE,
    );
    assert_eq!(numbers(&page), ["0 1/4", "1 2/4", "2 3/4", "3 4/4"]);
    set(&mut page, "at", "1");
    assert_eq!(numbers(&page), ["0 1/1", "# 1", "2 1/2", "3 2/2"]);
    set(&mut page, "at", "2");
    assert_eq!(numbers(&page), ["0 1/2", "1 2/2", "# 2", "3 1/1"]);
}

#[test]
fn a_row_moves_within_its_section_and_its_number_follows() {
    let mut page = Page::open(
        r#"component Page {
    state rows = [1, 2, 3, 4, 5]

    List {
        for r in rows {
            if r == 3 {
                Text("\(r)").onTap { }.id("r\(r)").sticky()
            } else {
                Text("\(r)").onTap { }.id("r\(r)")
            }
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(r => r == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(r => r == e.before)
            )
        }
    }
}"#,
        SIZE,
    );
    assert_eq!(numbers(&page), ["1 1/2", "2 2/2", "# 3", "4 1/2", "5 2/2"]);
    let id = page.id("r1");
    page.view.focus(To::Item(id, WHOLE));
    page.update();
    page.key("option+shift+down");
    assert_eq!(numbers(&page), ["2 1/2", "1 2/2", "# 3", "4 1/2", "5 2/2"]);
    page.key("option+shift+down");
    assert_eq!(numbers(&page), ["2 1/2", "1 2/2", "# 3", "4 1/2", "5 2/2"], "no row goes past a section's heading");
}

#[test]
fn a_row_that_moves_past_a_heading_is_counted_where_it_goes() {
    let mut page = Page::open(
        r#"component Page {
    state rows = [1, 2, 3, 4, 5]

    List {
        for r in rows {
            Text("\(r)").accessibility(role: r == 3 ? .heading : .button).onTap { }.id("r\(r)")
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(r => r == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(r => r == e.before)
            )
        }
    }
}"#,
        SIZE,
    );
    assert_eq!(numbers(&page), ["1 1/2", "2 2/2", "# 3", "4 1/2", "5 2/2"]);
    let id = page.id("r2");
    let said = page.view.spoken().unwrap().entries().iter().find(|s| s.id == id).unwrap();
    let down = said.actions.iter().position(|a| &**a == "Move down").unwrap() as u32;
    page.view.act(id, WHOLE, Act::Other(down));
    page.update();
    assert_eq!(numbers(&page), ["1 1/1", "# 3", "2 1/3", "4 2/3", "5 3/3"]);
    page.view.focus(To::Item(id, WHOLE));
    page.update();
    page.key("option+shift+up");
    assert_eq!(numbers(&page), ["1 1/2", "2 2/2", "# 3", "4 1/2", "5 2/2"]);
}

#[derive(Clone, Copy, PartialEq)]
enum Said {
    Heading,
    Row(i64),
}

fn said_by(rows: &[i64], shift: i64, every: i64) -> Vec<Vec<Said>> {
    let turn = |&r: &i64| match (r + shift) % every {
        0 => vec![Said::Heading],
        1 => vec![Said::Heading, Said::Row(r)],
        2 => vec![Said::Row(r), Said::Heading],
        _ => vec![Said::Row(r)],
    };
    rows.iter().map(turn).collect()
}

fn count_all(turns: &[Vec<Said>]) -> HashMap<i64, (u64, u64)> {
    let mut sections = vec![Vec::new()];
    for said in turns.iter().flatten() {
        match said {
            Said::Heading => sections.push(Vec::new()),
            Said::Row(r) => sections.last_mut().unwrap().push(*r),
        }
    }
    let count = |rows: &Vec<i64>| {
        let all = rows.len() as u64;
        rows.iter().enumerate().map(move |(k, &r)| (r, (k as u64 + 1, all))).collect::<Vec<_>>()
    };
    sections.iter().flat_map(count).collect()
}

fn list(rows: &[i64]) -> String {
    format!("[{}]", rows.iter().map(i64::to_string).collect::<Vec<_>>().join(","))
}

struct Long {
    page: Page,
    rows: Vec<i64>,
    heads: fn(i64) -> bool,
}

impl Long {
    fn open(rows: Vec<i64>, heading: &str, heads: fn(i64) -> bool) -> Long {
        let row = format!(r#"Text("\(r)").accessibility(role: {heading} ? .heading : .group).frame(height: 40)"#);
        let source = format!(
            r#"component Page(rows: [int] = []) {{
    ScrollView {{ List {{ for r in rows key r {{ {row} }} }} }}
}}"#
        );
        let mut page = Page::open(&source, SIZE);
        set(&mut page, "rows", &list(&rows));
        Long { page, rows, heads }
    }

    fn by_hundreds(rows: Vec<i64>) -> Long {
        Long::open(rows, r#"l10n("\(r % 100)") == "0""#, |r| r % 100 == 0)
    }

    fn scroll(&mut self, row: usize) {
        scroll(&mut self.page, row as f64 * 40.0);
    }

    fn edit(&mut self, at: usize, removed: usize, added: &[i64]) {
        self.rows.splice(at..at + removed, added.iter().copied());
        set(&mut self.page, "rows", &list(&self.rows));
    }

    fn read(&mut self, screen_reader: bool) {
        self.page.view.set_theme(Theme { screen_reader, ..Theme::default() });
        self.page.update();
    }

    #[track_caller]
    fn check(&self) -> Vec<i64> {
        let turns: Vec<_> =
            self.rows.iter().map(|&r| vec![if (self.heads)(r) { Said::Heading } else { Said::Row(r) }]).collect();
        let expected = count_all(&turns);
        let said = self.page.view.spoken().unwrap().entries().iter().filter(|s| s.role != Role::List);
        said.map(|said| {
            let row = said.label.parse().unwrap();
            let number = expected.get(&row).copied().unwrap_or_default();
            assert_eq!((said.place, said.places), number, "row {row}");
            row
        })
        .collect()
    }
}

fn scroll(page: &mut Page, to: f64) {
    let id = page.view.drawing().unwrap().entries()[0].id;
    page.view.scrolled(id, to, to);
    page.update();
}

#[test]
fn a_long_list_counts_sections_whose_headings_are_out_of_sight() {
    let mut long = Long::by_hundreds((50..2000).collect());
    for row in [0, 990, 995, 1020, 1949, 1000, 0] {
        long.scroll(row);
        let said = long.check();
        assert!(said.len() < 60 && said.contains(&(row as i64 + 50)), "{said:?}");
    }
}

#[test]
fn a_change_above_or_below_the_screen_is_counted() {
    let mut long = Long::by_hundreds((0..2000).collect());
    long.scroll(1040);
    assert!(long.check().contains(&1040));
    let mut fresh = 5001;
    for (at, removed, added) in
        [(1005, 0, 3), (1005, 4, 0), (1090, 2, 5), (3, 0, 2), (3, 2, 0), (1900, 9, 1), (1100, 1, 0)]
    {
        let added: Vec<i64> = (0..added).map(|i| fresh + i).collect();
        fresh += added.len() as i64;
        long.edit(at, removed, &added);
        long.check();
    }
    long.edit(1020, 0, &[9000]);
    assert!(!long.check().is_empty());
    long.edit(1020, 1, &[]);
    long.edit(1000, 1, &[]);
    long.check();
    long.edit(0, long.rows.len() - 5, &[]);
    assert_eq!(long.check().len(), 5);
}

#[test]
fn a_heading_is_looked_for_once() {
    let mut long = Long::by_hundreds((0..2000).collect());
    long.scroll(1050);
    long.check();
    long.page.strings_asked();
    long.page.update();
    assert_eq!(long.page.strings_asked(), 0);
    long.scroll(1051);
    long.check();
    assert!(long.page.strings_asked() < 10);
    long.edit(1010, 1, &[5001, 5002]);
    long.check();
    assert!(long.page.strings_asked() < 10);
    long.scroll(1500);
    long.scroll(1050);
    long.page.strings_asked();
    let rows = long.page.view.work().rows;
    for row in [1500, 1050] {
        long.scroll(row);
        long.check();
    }
    assert_eq!(long.page.strings_asked(), long.page.view.work().rows - rows);
    let mut long = Long::open((0..2000).collect(), r#"l10n("\(r)") == "0""#, |r| r == 0);
    long.scroll(1050);
    long.check();
    assert!((2000..2200).contains(&long.page.strings_asked()));
    long.scroll(1700);
    long.check();
    assert!(long.page.strings_asked() < 100);
}

#[test]
fn a_screen_reader_can_come_and_go() {
    let mut long = Long::by_hundreds((0..2000).collect());
    long.read(false);
    long.scroll(1050);
    long.edit(1010, 2, &[]);
    long.page.strings_asked();
    long.read(true);
    assert!(!long.check().is_empty());
    assert!(long.page.strings_asked() > 0);
    long.read(false);
    long.edit(1010, 0, &[5001, 5002, 5100]);
    long.scroll(1055);
    long.read(true);
    assert!(!long.check().is_empty());
}

#[test]
fn no_row_is_looked_at_for_its_section_without_a_screen_reader() {
    let mut long = Long::by_hundreds((0..2000).collect());
    long.read(false);
    long.page.strings_asked();
    for row in [500, 501, 1500, 0] {
        let rows = long.page.view.work().rows;
        long.scroll(row);
        assert_eq!(long.page.strings_asked(), long.page.view.work().rows - rows);
    }
    long.edit(300, 5, &[5001]);
    assert_eq!(long.page.strings_asked(), 0);
}

#[test]
fn a_heading_can_depend_on_what_is_around_the_loop_and_on_the_place_of_the_row() {
    let mut page = Page::open(
        r#"component Page(shift: int = 0, rows: [int] = []) {
    VStack(spacing: 8, alignment: .center) {
        for g in range(1) {
            let every = 40 + shift
            ScrollView {
                List {
                    for r, i in rows key r {
                        if (i + g) % every == 0 {
                            Text("\(r)").frame(height: 40).sticky()
                        } else {
                            Text("\(r)").frame(height: 40)
                        }
                    }
                }
            }.frame(height: 400)
        }
    }
}"#,
        SIZE,
    );
    let mut rows: Vec<i64> = (0..300).collect();
    set(&mut page, "rows", &list(&rows));
    let numbers = |page: &Page| {
        let entries = page.view.spoken().unwrap().entries();
        let said = entries.iter().find(|s| s.label.parse::<i64>().is_ok_and(|r| r > 0 && s.role == Role::Row)).unwrap();
        format!("{} {}/{}", said.label, said.place, said.places)
    };
    assert_eq!(numbers(&page), "1 1/39");
    set(&mut page, "shift", "10");
    assert_eq!(numbers(&page), "1 1/49");
    rows.insert(200, 1000);
    rows.remove(2);
    set(&mut page, "rows", &list(&rows));
    assert_eq!(numbers(&page), "1 1/49");
}

#[test]
fn a_heading_can_depend_on_the_language() {
    let source = r#"component Page {
    List {
        for i in range(4) {
            if l10n("\(i)") == "2" {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(numbers(&page), ["0 1/2", "1 2/2", "# 2", "3 1/1"]);
    page.names("it ");
    page.view.locale();
    page.update();
    assert_eq!(numbers(&page), ["0 1/4", "1 2/4", "2 3/4", "3 4/4"]);
}

#[test]
fn a_row_that_is_dragged_past_a_heading_is_counted_where_it_is() {
    let mut page = Page::open(
        r#"component Page {
    state rows: [int] = []

    ScrollView {
        List {
            for r in rows {
                Text("\(r)").accessibility(role: r % 5 == 4 ? .heading : .group).frame(height: 40)
            }
            .onMove { e =>
                rows.move(
                    from: rows.findIndex(r => r == e.key),
                    before: e.before == nil ? rows.count() : rows.findIndex(r => r == e.before)
                )
            }
        }
    }
}"#,
        SIZE,
    );
    let mut rows: Vec<i64> = (0..300).collect();
    set(&mut page, "rows", &list(&rows));
    let check = |page: &Page, rows: &[i64]| {
        let turns: Vec<_> = rows.iter().map(|&r| vec![if r % 5 == 4 { Said::Heading } else { Said::Row(r) }]).collect();
        let expected = count_all(&turns);
        let said = page.view.spoken().unwrap().entries().iter().filter(|s| s.places > 0);
        let said: Vec<_> = said.map(|s| (s.label.parse().unwrap(), (s.place, s.places))).collect();
        assert!(said.len() > 5);
        for (row, number) in said {
            assert_eq!(number, expected[&row], "row {row}");
        }
    };
    check(&page, &rows);
    let point = |page: &mut Page, action, y| {
        page.now += 0.5;
        page.view.pointer(&Pointer { action, clicks: 1, x: 20.0, y, time: page.now, ..Pointer::default() });
        page.update();
    };
    point(&mut page, DOWN, 60.0);
    point(&mut page, MOVE, 80.0);
    let mut at = 1;
    for (y, to) in [(260.0, 6), (340.0, 8), (20.0, 0), (220.0, 5)] {
        point(&mut page, MOVE, y);
        let row = rows.remove(at);
        rows.insert(to, row);
        at = to;
        check(&page, &rows);
    }
    point(&mut page, UP, 220.0);
    check(&page, &rows);
    assert_eq!(page.get("rows").replace(' ', ","), list(&rows));
}

#[test]
fn a_list_the_app_holds_counts_all_its_rows_as_one() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = []) {
    List {
        for r in rows key r {
            if r % 3 == 0 {
                Text("\(r)").frame(height: 40).sticky()
            } else {
                Text("\(r)").frame(height: 40)
            }
        }
        for i in range(2) {
            if i == 0 {
                Text("\(i)").sticky()
            } else {
                Text("\(i)")
            }
        }
    }
}"#,
        SIZE,
    );
    page.give_rows("rows", (0..100).collect());
    assert_eq!(numbers(&page)[..5], ["# 0", "1 2/102", "2 3/102", "# 3", "4 5/102"]);
    page.edit_rows(0, 2, &[]);
    page.update();
    assert_eq!(numbers(&page)[..4], ["2 1/100", "# 3", "4 3/100", "5 4/100"]);
}

const ROWS: &str = r#"    let turn = (r + shift) % every
    if turn < 2 { Text("h\(r)").sticky().frame(height: 40) }
    if turn != 0 { Text("\(r)").frame(height: 40) }
    if (r + shift) % every == 2 { Text("e\(r)").sticky().frame(height: 40) }"#;

fn random_sections(seed: u64, steps: usize) {
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let source = format!(
        r#"component Page(
    rows: [int] = [],
    more: [int] = [],
    shift: int = 0,
    every: int = 9,
    between: bool = false
) {{
    ScrollView {{
        List {{
            for r in rows key r % 10000 {{
{ROWS}
            }}
            if between {{ Text("between").sticky() }}
            for r in more key r {{
{ROWS}
            }}
        }}
    }}
}}"#
    );
    let mut page = Page::open(&source, SIZE);
    let (mut shift, mut every, mut between) = (0, 9, false);
    let mut next = 0;
    let mut fresh = |n: usize| {
        next += n as i64;
        (next - n as i64..next).collect::<Vec<i64>>()
    };
    let mut more = fresh(random.below(40));
    let mut rows = fresh(random.below(120));
    set(&mut page, "more", &list(&more));
    set(&mut page, "rows", &list(&rows));
    for step in 0..steps {
        match random.below(8) {
            0 | 1 => {
                let at = random.below(rows.len() + 1);
                let removed = random.below((rows.len() - at).min(5) + 1);
                rows.splice(at..at + removed, fresh(random.below(5)));
                set(&mut page, "rows", &list(&rows));
            }
            2 => {
                let at = random.below(more.len() + 1);
                let removed = random.below((more.len() - at).min(5) + 1);
                more.splice(at..at + removed, fresh(random.below(5)));
                set(&mut page, "more", &list(&more));
            }
            3 => {
                shift = random.below(20) as i64;
                set(&mut page, "shift", &shift.to_string());
            }
            4 => {
                every = 3 + random.below(60) as i64;
                set(&mut page, "every", &every.to_string());
            }
            5 => {
                between = !between;
                set(&mut page, "between", &between.to_string());
            }
            6 if !rows.is_empty() => {
                let at = random.below(rows.len());
                rows[at] = rows[at] % 10_000 + 10_000 * random.below(9) as i64;
                set(&mut page, "rows", &list(&rows));
            }
            _ => scroll(&mut page, random.below(200) as f64 * 40.0),
        }
        let mut turns = said_by(&rows, shift, every);
        turns.extend(said_by(&more, shift, every));
        let expected = count_all(&turns);
        let fresh = page.view.spoken_from_nothing();
        let entries = page.view.spoken().unwrap().entries();
        for (said, again) in entries.iter().zip(&fresh) {
            let place = (said.place, said.places);
            assert_eq!(place, (again.place, again.places));
            let number = said.label.parse().ok().and_then(|r: i64| expected.get(&r)).copied().unwrap_or_default();
            assert_eq!(place, number, "seed {seed}, step {step}: {said:?}");
        }
    }
}

#[test]
fn random_lists_count_as_a_walk_over_all_their_rows_does() {
    let seed = setting("LOOM_SECTIONS_SEED", 1);
    for round in 0..setting("LOOM_SECTIONS_ROUNDS", 200) {
        random_sections(seed + round, 30);
    }
}
