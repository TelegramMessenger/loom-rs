use loom_page::pointer::{ALT, COMMAND, CONTROL, DOWN, FOCUSES, LEFT, MAGNIFY, PHASE_CHANGED, Pointer, SHIFT};
use loom_page::{Instr, PropKey, PropValue, Value};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::written::{document, shown, state, whole, why_not, why_not_whole};

const BOX: &str = "Rectangle()";

#[test]
fn a_view_hears_the_pointer() {
    let mut kept = Kept::of("a_view_hears_the_pointer");
    kept.same_modifiers(
        BOX,
        &[
            ".onTap { on = true }",
            ".onTap { e => part = e.x }",
            ".onMenu { on = true }",
            ".onMenu { e => part = e.y }",
            ".onMenu { e => part = e.inPage.x + e.inPage.y }",
            ".onTap { e => let at = e.inPage; part = at.y }",
            ".onDoubleTap { e => part = e.x + e.y }",
            ".onLongPress { on = true }",
            ".onPress { e => on = e.down }",
            ".onHover { e => on = e.inside }",
            ".onDrag { e => part = e.dx + e.y }",
            ".onDrag { e => on = e.ended }",
            ".onRotate { e => part = e.degrees }",
            ".onScroll { e => part = e.dy }",
            ".onMenu { e => if e.keys.shift { n += 1 } }",
            ".onScroll { e => on = e.ended || e.keys.alt }",
            ".onRotate { e => part = e.x + e.y; on = e.ended }",
            ".onPinch { e => part = e.x + e.y; on = e.ended }",
            ".onScroll { e => on = e.precise }",
            ".onFocus { e => on = e.focused }",
            ".onAccessibilityPress { on = true }",
            ".onAccessibilityAction([\"Away\", words]) { i => n = i }",
            ".disabled()",
            ".disabled(on)",
            ".focusable(false)",
            ".cursor(.hand)",
            ".accessibility(words, role: .button, value: words, hint: words, selected: on)",
            ".accessibility(hidden: true)",
        ],
    );
    kept.same_documents(&["Text { Span(\"x\").link(\"a\") }.onLink { url => words = url }"]);
}

#[test]
fn a_pinch_gives_the_scale_of_its_step() {
    let mut page = shown("Rectangle().onPinch { e => part = part * e.scale }");
    page.gesture(MAGNIFY, PHASE_CHANGED, 0.5);
    assert_eq!(state(&page, "part"), Value::Double(0.375));
    page.gesture(MAGNIFY, PHASE_CHANGED, -0.5);
    assert_eq!(state(&page, "part"), Value::Double(0.1875));
}

#[test]
fn keys_are_held_with_a_tap() {
    let mut page = shown(
        "Rectangle().onTap { e => if e.keys.mod { n += 1 }; if e.keys.shift { n += 10 }; if e.keys.alt { n += 100 } }",
    );
    for (held, sum) in [(0, 1), (CONTROL, 2), (COMMAND, 3), (SHIFT, 13), (SHIFT | CONTROL, 24)] {
        page.click_holding(20.0, 20.0, held);
        assert_eq!(state(&page, "n"), Value::Int(sum));
    }
}

#[test]
fn a_page_hears_its_keys() {
    let mut page = shown(
        "VStack { Text(words) }.onKey(\"Mod+F\") { n = 10 }.onKey(\"Escape\", when: on) { n = 20 }.onKey(\"Right\") { on = true; n += 1 }.onKey(\"Shift+Enter\") { n = 30 }",
    );
    assert!(page.key("right", 0));
    assert_eq!(state(&page, "n"), Value::Int(2));
    assert!(!page.key("right", SHIFT));
    assert!(page.key("f", CONTROL));
    assert_eq!(state(&page, "n"), Value::Int(10));
    assert!(page.key("escape", 0));
    assert_eq!(state(&page, "n"), Value::Int(20));
    assert!(page.key("return", SHIFT));
    assert_eq!(state(&page, "n"), Value::Int(30));
    let mut page = shown("Text(words).onKey(\"Escape\", when: on) { n = 20 }");
    assert!(!page.key("escape", 0));
    assert_eq!(state(&page, "n"), Value::Int(1));
}

#[test]
fn a_field_hears_its_keys_before_the_page() {
    let body = "VStack { TextField($words).onKey(\"Escape\") { n = 5 } TextField($words) }.onKey(\"Escape\") { n = 7 }";
    let mut page = shown(body);
    assert!(page.key_in_field(0, "escape"));
    assert_eq!(state(&page, "n"), Value::Int(5));
    assert!(page.key_in_field(1, "escape"));
    assert_eq!(state(&page, "n"), Value::Int(7));
    assert!(page.key("escape", 0));
    for body in ["TextField($words).onKey(\"Enter\") { n = 5 }", "Text(words).onKey(\"a\") { n = 5 }"] {
        assert!(why_not(body).contains("This key here"), "{}", why_not(body));
    }
    assert!(why_not("VStack { Text(words).onKey(\"Enter\") { n = 5 } }").contains("inside the page"));
}

#[test]
fn a_list_asks_for_more_rows_once() {
    let list = "component Main {
        state rows = range(40)
        state more = true
        List { for row in rows key row { Text(\"\\(row)\").frame(height: 40) } }
            .onLoadMore(within: 300, when: more) { save(rows.count()) }
    }";
    let mut page = whole(list);
    assert_eq!(page.did(), "");
    page.scroll(50.0);
    assert_eq!(page.did(), "");
    page.scroll(1000.0);
    assert_eq!(page.did(), "save[Int(40)]\n");
    page.scroll(1010.0);
    assert_eq!(page.did(), "");
    page.set("rows", Value::list((0..80).map(Value::Int).collect()));
    page.scroll(2590.0);
    assert_eq!(page.did(), "save[Int(80)]\n");
    page.set("more", Value::Bool(false));
    page.set("rows", Value::list((0..81).map(Value::Int).collect()));
    page.scroll(2600.0);
    assert_eq!(page.did(), "");
    page.set("more", Value::Bool(true));
    page.scroll(2610.0);
    assert_eq!(page.did(), "save[Int(81)]\n");
}

#[test]
fn a_moved_row_says_which_row_it_stands_before() {
    let list = "
        type Row { id: int }
        component Main {
            state rows = [Row(id: 3), Row(id: 5), Row(id: 8)]
            VStack { for row in rows key row.id { Text(\"\\(row.id)\").id(\"\\(row.id)\") }.onMove { e => save(e.key); say(\"\\(e.before ?? 0)\") } }
        }";
    for (from, to, told) in [("3", 1, "3 8"), ("3", 2, "3 0"), ("8", 0, "8 3"), ("5", 0, "5 3"), ("8", 1, "8 5")] {
        let mut page = whole(list);
        page.view.move_row(from, to).unwrap();
        page.update();
        let (key, before) = told.split_once(' ').unwrap();
        assert_eq!(page.did(), format!("save[Int({key})]\nsay[String(\"{before}\")]\n"), "{from} to {to}");
    }
}

#[test]
fn a_moved_row_keeps_its_places_beside_other_names_and_over_a_wait() {
    for body in
        ["var a = 4; a += 1; save(e.key); save(e.before ?? 0)", "await sleep(0.1); save(e.key); save(e.before ?? 0)"]
    {
        let list = format!(
            "type Row {{ id: int }}
            component Main {{
                state rows = [Row(id: 3), Row(id: 5), Row(id: 8)]
                VStack {{ for row in rows key row.id {{ Text(\"a\").id(\"\\(row.id)\") }}.onMove {{ e => {body} }} }}
            }}"
        );
        let mut page = whole(&list);
        page.view.move_row("3", 1).unwrap();
        page.wait(0.2);
        assert_eq!(page.did(), "save[Int(3)]\nsave[Int(8)]\n", "{body}");
    }
}

fn rows_with(handle: &str) -> Shown {
    whole(&format!(
        "type Row {{ id: int }}
        component Handle(is: bool) {{ VStack {{ Text(\"=\").moveHandle(is) }} }}
        component Main {{
            state on = true
            state rows = [Row(id: 3), Row(id: 5), Row(id: 8)]
            VStack {{
                for row in rows key row.id {{ HStack {{ Text(\"\\(row.id)\") {handle} }} }}.onMove {{ e => save(e.key) }}
            }}
        }}"
    ))
}

#[test]
fn a_row_with_a_handle_is_dragged_only_by_it() {
    for (handle, by_the_row, by_the_handle) in [
        ("Text(\"=\")", true, true),
        ("Text(\"=\").moveHandle()", false, true),
        ("Text(\"=\").moveHandle(false)", true, true),
        ("Text(\"=\").moveHandle(row.id != 3)", true, true),
        ("Text(\"=\").moveHandle(row.id == 3)", false, true),
        ("Handle(is: true)", false, true),
        ("Handle(is: on)", false, true),
        ("Handle(is: false)", true, true),
        ("VStack { Text(\"=\") }.moveHandle()", false, true),
        ("Text(\"=\").moveHandle().disabled()", false, true),
        ("Button { Text(\"=\") }.moveHandle()", false, true),
        ("Button(\"=\").moveHandle()", false, false),
        ("Text(\"=\") Text(\"!\").moveHandle().hidden()", false, false),
        ("Text(\"=\") Text(\"!\").moveHandle()", false, false),
    ] {
        for (text, is_moved) in [("3", by_the_row), ("=", by_the_handle)] {
            let mut page = rows_with(handle);
            page.drag_down(text, 30.0);
            assert_eq!(page.did(), if is_moved { "save[Int(3)]\n" } else { "" }, "{handle} by {text}");
        }
    }
}

#[test]
fn a_handle_comes_and_goes_with_its_condition() {
    for handle in ["Text(\"=\").moveHandle(on)", "Handle(is: on)", "if on { Text(\"=\").moveHandle() }"] {
        let mut page = rows_with(handle);
        for is_on in [true, false, true] {
            page.set("on", Value::Bool(is_on));
            page.drag_down("3", 30.0);
            assert_eq!(page.did(), if is_on { "" } else { "save[Int(3)]\n" }, "{handle}, {is_on}");
        }
    }
}

#[test]
fn a_handle_outside_of_a_row_that_moves_does_nothing() {
    for body in [
        "Text(\"=\").moveHandle().onTap { n += 1 }",
        "for one in all key one { Text(\"=\").moveHandle().onTap { n += 1 } }",
    ] {
        let mut page = shown(&format!("VStack {{ {body} }}"));
        page.drag_down("=", 30.0);
        page.click("=");
        assert_eq!(state(&page, "n"), Value::Int(2), "{body}");
    }
}

#[test]
fn a_key_is_heard_by_the_branch_that_shows() {
    let first = "Text(\"a\").onKey(\"Escape\") { n = 5 }";
    let other = "Text(\"b\").onKey(\"Escape\") { n = 7 }";
    let mut page = shown(&format!("if on {{ {first} }} else if part > 0.5 {{ Text(\"c\") }} else {{ {other} }}"));
    assert!(page.key("escape", 0));
    assert_eq!(state(&page, "n"), Value::Int(7));
    page.set("part", Value::Double(0.75));
    assert!(!page.key("escape", 0));
    page.set("on", Value::Bool(true));
    assert!(page.key("escape", 0));
    assert_eq!(state(&page, "n"), Value::Int(5));
    let mut page = shown(&format!("if on {{ {first} }}"));
    assert!(!page.key("escape", 0));
    let row = why_not(&format!("for one in all {{ {first} }}"));
    assert!(row.contains("inside the page"), "{row}");
    let switch = format!("switch kind {{ case .one: {first}\ncase .two: {other} }}");
    let switch = format!("enum Kind {{ one, two }}\ncomponent Main {{ state n = 1 state kind: Kind = .one {switch} }}");
    let switch = why_not_whole(&switch);
    assert!(switch.contains("an if let or a switch"), "{switch}");
}

#[test]
fn a_list_asks_for_more_whatever_stands_around_its_rows() {
    for rows in [
        "if more { for row in rows key row { Text(\"\\(row)\").frame(height: 40) } }",
        "let shown = rows.filter(row => row >= 0); for row in shown key row { Text(\"\\(row)\").frame(height: 40) }",
    ] {
        let list = format!(
            "component Main {{
                state rows = range(40)
                state more = true
                List {{ {rows} }}.onLoadMore(within: 300) {{ save(rows.count()) }}
            }}"
        );
        let mut page = whole(&list);
        page.scroll(1200.0);
        assert_eq!(page.did(), "save[Int(40)]\n", "{rows}");
        page.set("rows", Value::list((0..80).map(Value::Int).collect()));
        page.scroll(2700.0);
        assert_eq!(page.did(), "save[Int(80)]\n", "{rows}");
    }
}

#[test]
fn a_component_in_its_own_list_shows_its_own_rows() {
    for (rows, list) in [("", "rows.filter(r => r > 0)"), ("let some = rows.filter(r => r > 0)\n", "some")] {
        let page = whole(&format!(
            "component C(rows: [int], name: string) {{
                List {{ {rows} for r in {list} key r {{ Text(\"\\(name)\\(r)\") }} VStack {{ content }} }}.onLoadMore {{ save(1) }}
            }}
            component Main {{
                state rows = [1, 2, 3] state late = [4, 5]
                C(rows: rows, name: \"a\") {{ C(rows: late, name: \"b\") {{ C(rows: [6], name: \"c\") {{ Text(\"end\") }} }} }}
            }}"
        ));
        for (text, count) in [("a1", 1), ("a3", 1), ("b4", 1), ("b5", 1), ("c6", 1), ("b1", 0), ("c1", 0), ("c4", 0)] {
            assert_eq!(page.places_of(text).count(), count, "{list}: {text}");
        }
    }
}

#[test]
fn a_scroll_view_that_asks_for_more_needs_to_know_when() {
    let rows = "for row in rows key row { Text(\"a\") }";
    let needs = "has to know when there is more to load";
    for (page, expected) in [
        (format!("ScrollView {{ {rows} }}.onLoadMore {{ save(1) }}"), needs),
        (format!("ScrollView {{ {rows} }}.onLoadMore(within: 300) {{ save(1) }}"), needs),
        (format!("ScrollView {{ {rows} }}.onLoadMore(when: true) {{ save(1) }}"), needs),
        (format!("ScrollView(.horizontal) {{ {rows} }}.onLoadMore {{ save(1) }}"), "on what scrolls sideways can't"),
    ] {
        let why = why_not_whole(&format!("component Main {{ state rows = range(40) {page} }}"));
        assert!(why.contains(expected), "{page}: {why}");
    }
    for root in
        ["ScrollView { content }", "if on { List { for r in [1] { Text(\"b\") } } } else { ScrollView { content } }"]
    {
        let why = why_not_whole(&format!(
            "component C(on: bool) {{ {root} }}
            component Main {{ state rows = range(40) state on = true C(on: on) {{ {rows} }}.onLoadMore {{ save(1) }} }}"
        ));
        assert!(why.contains(needs), "{root}: {why}");
    }
}

fn three_lists() -> Shown {
    let list = |name: &str| format!("for row in {name} key row {{ Text(\"{name} \\(row)\").frame(height: 40) }}");
    whole(&format!(
        "component Main {{
            state own = range(40) state others = range(0) state revoked = range(0)
            state hasMore = true state loading = false
            ScrollView {{
                Text(\"Own\") {}
                if !others.isEmpty() {{ Text(\"Others\") {} }}
                if !revoked.isEmpty() {{ Text(\"Revoked\") {} }}
            }}.onLoadMore(within: 300, when: hasMore && !loading) {{ save(own.count() + others.count() + revoked.count()) }}
        }}",
        list("own"),
        list("others"),
        list("revoked")
    ))
}

fn loads(page: &mut Shown, name: &str, rows: i64) -> String {
    page.set("loading", Value::Bool(true));
    let waiting = page.did();
    page.set(name, Value::list((0..rows).map(Value::Int).collect()));
    page.set("loading", Value::Bool(false));
    assert_eq!(waiting, "", "{name}");
    page.did()
}

#[test]
fn a_scroll_view_of_several_lists_asks_for_more_until_the_last_one_ends() {
    let mut page = three_lists();
    assert_eq!(page.did(), "");
    page.scroll(800.0);
    assert_eq!(page.did(), "save[Int(40)]\n");
    page.scroll(810.0);
    assert_eq!(page.did(), "");
    assert_eq!(loads(&mut page, "own", 60), "");
    page.scroll(1600.0);
    assert_eq!(page.did(), "save[Int(60)]\n");
    assert_eq!(loads(&mut page, "own", 60), "save[Int(60)]\n", "an answer without rows");
    assert_eq!(loads(&mut page, "others", 1), "save[Int(61)]\n", "the end is still near");
    assert_eq!(loads(&mut page, "revoked", 3), "");
    page.scroll(1800.0);
    assert_eq!(page.did(), "save[Int(64)]\n");
    page.set("loading", Value::Bool(true));
    page.set("hasMore", Value::Bool(false));
    page.set("loading", Value::Bool(false));
    page.scroll(1850.0);
    assert_eq!(page.did(), "");
}

#[test]
fn a_scroll_view_asks_again_while_the_answers_do_not_fill_it() {
    let mut page = whole(
        "component Main {
            state rows = range(0) state hasMore = true state loading = false
            ScrollView { for row in rows key row { Text(\"\\(row)\").frame(height: 40) } }
                .onLoadMore(within: 100, when: hasMore && !loading) { save(rows.count()) }
        }",
    );
    assert_eq!(page.did(), "save[Int(0)]\n");
    for rows in [3, 6, 9, 12, 15] {
        assert_eq!(loads(&mut page, "rows", rows), format!("save[Int({rows})]\n"));
    }
    assert_eq!(loads(&mut page, "rows", 40), "");
    page.scroll(950.0);
    assert_eq!(page.did(), "save[Int(40)]\n");
}

#[test]
fn a_scroll_view_asks_again_after_an_answer_that_was_there_at_once() {
    let mut page = whole(
        "component Main {
            state rows = range(3) state hasMore = true state loading = false
            ScrollView { for row in rows key row { Text(\"\\(row)\").frame(height: 40) } }
                .onLoadMore(within: 100, when: hasMore && !loading) { save(rows.count()) }
        }",
    );
    assert_eq!(page.did(), "save[Int(3)]\n");
    for rows in [6, 9] {
        let give = |page: &mut Shown, name: &str, value: Value| {
            let slot = page.view.slot(name).unwrap();
            page.view.give(slot, value);
        };
        give(&mut page, "loading", Value::Bool(true));
        give(&mut page, "rows", Value::list((0..rows).map(Value::Int).collect()));
        give(&mut page, "loading", Value::Bool(false));
        page.update();
        assert_eq!(page.did(), format!("save[Int({rows})]\n"));
    }
}

#[test]
fn a_scroll_view_names_each_state_that_decides_whether_it_asks() {
    let page = document(
        "component Loaded(ready: bool, wanted: bool, rows: [int]) {
            let asks = ready && wanted
            ScrollView {
                if asks { Text(\"More\") }
                for row in rows key row { Text(\"\\(row) \\(asks)\") }
            }.opacity(asks ? 1 : 0.5).onLoadMore(when: asks) { save(1) }
        }
        component Main {
            state hasMore = true state loading = false state on = true
            let free = !loading && on
            Text(\"\\(free) \\(!free)\")
            Loaded(ready: hasMore && free, wanted: free || on, rows: range(3))
        }",
    );
    let loads = |node: &loom_page::Node| {
        node.props.iter().find_map(|prop| match (prop.key, &prop.value) {
            (PropKey::LoadMore, PropValue::Expr(expr)) => Some(*expr as usize),
            _ => None,
        })
    };
    let code = &page.exprs[page.nodes.iter().find_map(loads).expect("a view that loads")].code;
    assert!(!code.iter().any(|instr| matches!(instr, Instr::Local(_) | Instr::LocalField(..))), "{code:?}");
    for name in ["hasMore", "loading", "on"] {
        let slot = page.state.iter().position(|state| &*state.name == name).unwrap() as i32;
        assert!(code.contains(&Instr::Slot(slot)), "{name}: {code:?}");
    }
    let mut page = Shown::open(page, &[]);
    assert_eq!(page.did(), "save[Double(1.0)]\n");
}

#[test]
fn a_list_with_more_below_it_asks_when_its_own_end_is_near() {
    let mut page = whole(
        "component Main {
            state rows = range(40)
            ScrollView {
                List { for row in rows key row { Text(\"\\(row)\").frame(height: 40) } }
                    .onLoadMore(within: 300) { save(rows.count()) }
                Rectangle().frame(height: 4000)
            }
        }",
    );
    assert_eq!(page.did(), "");
    page.scroll(800.0);
    assert_eq!(page.did(), "save[Int(40)]\n");
}

#[test]
fn a_page_hears_the_tab_key() {
    let mut page = shown("Text(words).onKey(\"Tab\") { n = 5 }.onKey(\"Shift+Tab\") { n = 7 }");
    assert!(page.key("tab", 0));
    assert_eq!(state(&page, "n"), Value::Int(5));
    assert!(page.key("tab", SHIFT));
    assert_eq!(state(&page, "n"), Value::Int(7));
    assert!(shown("Text(words).onKey(\"Enter\") { n = 5 }").view.document().meta.is_empty());
}

#[test]
fn a_page_may_have_many_keys() {
    let keys: String = (0..30).map(|key| format!(".onKey(\"{}\") {{ n = {key} }}", key_of(key))).collect();
    let mut page = shown(&format!("Text(words){keys}"));
    for key in [0, 9, 12, 14, 29] {
        assert!(page.key(&format!("f{}", key % 12 + 1), [0, SHIFT, ALT][key / 12]));
        assert_eq!(state(&page, "n"), Value::Int(key as i64));
    }
    assert!(!page.key("escape", 0));
    let deep = format!("{}n += 1{}", "if n > 0 { ".repeat(13), " }".repeat(13));
    let keys = ["F1", "F2", "F3"].map(|key| format!(".onKey(\"{key}\") {{ {deep} }}")).concat();
    let mut page = shown(&format!("Text(words){keys}"));
    assert!(page.key("f2", 0));
    assert_eq!(state(&page, "n"), Value::Int(2));
    let deep = format!("{}n += 1{}", "if n > 0 { ".repeat(15), " }".repeat(15));
    let why = why_not(&format!("Text(words).onKey(\"F1\") {{ {deep} }}"));
    assert!(why.contains("too much for one place"), "{why}");
}

fn key_of(n: usize) -> String {
    format!("{}F{}", ["", "Shift+", "Alt+"][n / 12], n % 12 + 1)
}

#[test]
fn many_lists_ask_for_more() {
    let lists: String = (0..20)
        .map(|n| {
            format!(
                "List {{ for row in rows key row {{ Text(\"\\(row)\").frame(height: 40) }} }}.onLoadMore(within: 300) {{ save({n}) }}.frame(height: 100)\n"
            )
        })
        .collect();
    let page = whole(&format!("component Main {{ state rows = range(40) VStack {{ {lists} }} }}"));
    assert_eq!(page.view.document().handlers.len(), 1);
}

#[test]
fn rows_that_come_from_elsewhere_are_refused_where_a_list_asks_for_more() {
    let row = "Text(\"\\(row)\").frame(height: 40)";
    let rows = format!("for row in rows key row {{ {row} }}");
    let few = "for one in few key one { Text(\"few\").frame(height: 40) }";
    for mixed in [
        format!("switch kind {{ case .one: {rows}\ncase .two: Text(\"two\") }}"),
        format!("Group {{ {rows} }}"),
        "Rows(rows: rows)".to_owned(),
        format!("Given {{ {rows} }}"),
        format!("for part in parts key part {{ {rows} }}"),
    ] {
        let list = format!(
            "enum Kind {{ one, two }}
            component Rows(rows: [int]) {{ {rows} }}
            component Given {{ content }}
            component Main {{
                state rows = range(40) state few = [1] state parts = [1] state kind: Kind = .one
                List {{ {few} {mixed} }}.onLoadMore(within: 300) {{ save(rows.count()) }}
            }}"
        );
        let why = why_not_whole(&list);
        assert!(why.contains(".onLoadMore on a list whose rows come from this"), "{mixed}: {why}");
    }
    let list = format!(
        "component Card {{ VStack {{ content }} }}
        component Main {{
            state rows = range(40)
            List {{ Card {{ for row in rows.slice(0, 40) {{ {row} }} }} for row in rows key row {{ HStack {{ for row in rows {{ Text(\"a\") }} }} }} }}
                .onLoadMore(within: 300) {{ save(rows.count()) }}
        }}"
    );
    whole(&list);
}

#[test]
fn a_list_that_asks_for_more_works_out_its_rows_once() {
    let calls = |rows: &str, more: &str| {
        let page = format!(
            "extern func seen(row: int) -> bool
            component Main {{
                state rows = range(100)
                state on = true
                List {{ {rows} }}{more}
            }}"
        );
        let mut page = whole(&page);
        let first = page.calls();
        page.set("rows", Value::list((0..120).map(Value::Int).collect()));
        (first, page.calls() - first)
    };
    let row = "{ Text(\"\\(row)\").frame(height: 40) }";
    for rows in [
        format!("for row in rows.filter(row => seen(row)) key row {row}"),
        format!("let some = rows.filter(row => seen(row)); for row in some key row {row}"),
        format!("if on {{ for row in rows.filter(row => seen(row)) key row {row} }}"),
        format!("if on {{ let some = rows.filter(row => seen(row)); for row in some key row {row} }}"),
        format!("if !on {{ Text(\"off\") }} else {{ for row in rows.filter(row => seen(row)) key row {row} }}"),
    ] {
        let (first, after) = calls(&rows, ".onLoadMore { save(1) }");
        let without = calls(&rows, "");
        assert!(first <= without.0 && after <= without.1, "{rows}: {first} and {after}, without {without:?}");
    }
}

#[test]
fn many_lets_in_a_list_that_asks_for_more_cost_no_more_than_without() {
    let lets: String = (1..40).map(|n| format!("let z{n} = z{}.map(x => x + z{0}.count())\n", n - 1)).collect();
    let list = format!(
        "component Main {{
            state rows = range(4)
            List {{ let z0 = rows.filter(row => row >= 0)\n{lets} for row in z39 {{ Text(\"\\(row)\") }} }}.onLoadMore {{ save(1) }}
        }}"
    );
    whole(&list);
}

#[test]
fn a_field_with_the_id_of_another_hears_its_own_keys() {
    let field = |n: i32| format!("TextField($words).id(\"f\").onKey(\"Escape\") {{ n = {n} }}");
    let mut page = shown(&format!("if on {{ {} }} else {{ {} }}", field(5), field(7)));
    assert!(page.key_in_field(0, "escape"));
    assert_eq!(state(&page, "n"), Value::Int(7));
    page.set("on", Value::Bool(true));
    assert!(page.key_in_field(0, "escape"));
    assert_eq!(state(&page, "n"), Value::Int(5));
    let switch = format!(
        "enum Kind {{ one, two }}
        component Main {{ state n = 1 state words = \"\" state kind: Kind = .one
            switch kind {{ case .one: {}\ncase .two: {} }} }}",
        field(5),
        field(7)
    );
    let why = why_not_whole(&switch);
    assert!(why.contains("two fields with one id"), "{why}");
    let mut page = shown("TextField($words).onKey(\"Escape\") { n = 5 }.id(\"after\")");
    assert!(page.key_in_field(0, "escape"));
    assert_eq!(state(&page, "n"), Value::Int(5));
}

#[test]
fn a_view_that_is_not_focusable_is_passed_by_tab_and_leaves_the_keyboard_on_a_press() {
    let buttons = |modifier: &str| {
        let two = "Button(\"Two\").onTap { n = 2 }.frame(width: 100, height: 50)";
        shown(&format!(
            "VStack(spacing: 0, alignment: .leading) {{ {two}{modifier} Button(\"Three\").onTap {{ n = 3 }} }}"
        ))
    };
    for (modifier, first, asks) in [("", 2, true), (".focusable(on)", 3, false), (".focusable(false)", 3, false)] {
        let mut page = buttons(modifier);
        page.key("tab", 0);
        page.key("space", 0);
        assert_eq!(state(&page, "n"), Value::Int(first), "{modifier}");
        let press = Pointer { action: DOWN, button: LEFT, clicks: 1, x: 20.0, y: 20.0, ..Pointer::default() };
        assert_eq!(page.view.pointer(&press).flags & FOCUSES != 0, asks, "{modifier}");
    }
    let mut page = buttons(".focusable(on)");
    page.set("on", Value::Bool(true));
    page.key("tab", 0);
    page.key("space", 0);
    assert_eq!(state(&page, "n"), Value::Int(2));
}

#[test]
fn a_surface_is_a_stop_while_it_is_focusable() {
    let mut page = shown("VStack { Surface(\"map\").focusable(on).frame(width: 100, height: 50) }");
    let stops = |page: &Shown| page.view.stops().len();
    assert_eq!(stops(&page), 0);
    page.set("on", Value::Bool(true));
    assert_eq!(stops(&page), 1);
    assert_eq!(shown("VStack { Surface(\"map\").focusable() }").view.stops().len(), 1);
    assert_eq!(shown("VStack { Surface(\"map\") Text(words).focusable() }").view.stops().len(), 0);
}
