use loom_page::drawing::Content;
use loom_page::view::{Act, MIXED, ON, PRESS, Role, SELECTABLE, SELECTED, TOGGLE};
use loom_page::{Document, NodeKind, PropKey, Value};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::steps::Steps;
use crate::told::told;
use crate::written::{document, page as document_of, shown, state, whole, why_not, why_not_whole};

#[test]
fn controls_are_the_same_documents() {
    let mut kept = Kept::of("controls_are_the_same_documents");
    kept.same_documents(&[
        "Button(\"Go\").onTap { on = true }",
        "Button { Text(words) }.onTap { on = true }",
        "Toggle($on)",
        "CheckBox($on, mixed: true)",
        "Slider($part, min: 0, max: 10, step: 0.5)",
        "Slider($part, max: 6, step: 1, ticks: 2)",
        "Slider($part, ticks: on ? 0.25 : 0)",
        "Slider($part).onChange { save(part) }",
        "TextField($words, placeholder: \"Name\").limit(4).secure()",
        "TextField($words, placeholder: \"\").onSubmit { on = true }",
        "Button(\"Go\").disabled(on).opacity(0.7)",
        "TextField($words, placeholder: \"\").disabled(on)",
    ]);
}

#[test]
fn a_radio_button_chooses_its_option() {
    let new = "VStack { RadioButton($n, 1) RadioButton($n, 2).onChange { now => save(now) } }";
    let mut page = shown(new);
    page.change(1, Value::Bool(true));
    assert_eq!(state(&page, "n"), Value::Int(2));
    assert_eq!(page.did(), "save[Int(2)]\n");
    page.change(0, Value::Bool(true));
    assert_eq!(state(&page, "n"), Value::Int(1));
}

pub const THREE: &str = "Option(0) { Text(\"a\") } Option(1) { Text(\"b\") } Option(2) { Text(words) }";

#[test]
fn a_chooser_shows_its_titles() {
    let mut kept = Kept::of("a_chooser_shows_its_titles");
    kept.same_documents(&[&format!("Segments($n) {{ {THREE} }}"), &format!("ComboBox($n) {{ {THREE} }}")]);
}

#[test]
fn a_chooser_stores_an_option_that_only_looks_like_its_place() {
    for (first, options, wanted) in [
        ("1.0", ["0.5", "1", "2"], [Value::Double(0.5), Value::Double(1.0), Value::Double(2.0)]),
        ("\"\"", ["\"0\"", "\"1\"", "\"2\""], ["0", "1", "2"].map(Value::string)),
    ] {
        for control in ["Segments", "ComboBox"] {
            let options: String = options.iter().map(|value| format!("Option({value}) {{ Text(\"a\") }} ")).collect();
            let mut page = whole(&format!("component Main {{ state now = {first} {control}($now) {{ {options} }} }}"));
            for (n, value) in wanted.iter().enumerate() {
                page.change(0, Value::Int(n as i64));
                assert_eq!(&state(&page, "now"), value, "{control} {n}");
            }
        }
    }
}

#[test]
fn a_chooser_gives_the_value_of_its_option() {
    let options = "Option(3) { Text(\"a\") } for one in all { Option(one * 10) { Text(\"\\(one)\") } } if on { Option(9) { Text(\"z\") } }";
    let mut page = shown(&format!("Segments($n) {{ {options} }}.onChange {{ now => save(now) }}"));
    let told = page.told();
    assert!(told.contains("[\"a\", \"3\", \"5\", \"8\"]"), "{told}");
    page.change(0, Value::Int(2));
    assert_eq!(state(&page, "n"), Value::Int(50));
    assert_eq!(page.did(), "save[Int(50)]\n");
    page.change(0, Value::Int(0));
    assert_eq!(state(&page, "n"), Value::Int(3));
}

#[test]
fn a_part_of_a_state_is_bound() {
    let mut page =
        whole("component Main { state all = [0.5, 1.5] Slider($all[1], max: 10).onChange { now => save(now) } }");
    page.change(0, Value::Double(7.0));
    assert_eq!(state(&page, "all"), Value::list(vec![Value::Double(0.5), Value::Double(7.0)]));
    assert_eq!(page.did(), "save[Double(7.0)]\n");
}

#[test]
fn a_control_shows_a_value_that_it_does_not_hold() {
    let boxes = "for one, i in all { CheckBox(one > 4).onChange { now => all[i] = now ? 9 : 0 } }";
    let mut page = shown(boxes);
    page.change(0, Value::Bool(true));
    page.change(1, Value::Bool(false));
    assert_eq!(state(&page, "all"), Value::list(vec![Value::Int(9), Value::Int(0), Value::Int(8)]));
}

#[test]
fn a_field_shows_a_text_that_it_does_not_hold() {
    let mut page = shown("TextField(words.upper()).onChange { now => words = now }");
    assert!(page.told().contains("CATS"), "{}", page.told());
    page.change(0, Value::string("dogs"));
    assert_eq!(state(&page, "words"), Value::string("dogs"));
}

#[test]
fn a_pager_says_that_its_page_changed() {
    let mut kept = Kept::of("a_pager_says_that_its_page_changed");
    kept.same_documents(&["Pager($n) { Text(\"a\") Text(\"b\") }.onChange { now => save(now) }"]);
}

#[test]
fn controls_have_a_color_until_looks_come() {
    let mut kept = Kept::of("controls_have_a_color_until_looks_come");
    kept.same_modifiers("Toggle($on)", &[".tint(.accent)", ".tint(#ff0000)"]);
    let segments = "Segments($n) { Option(0) { Text(\"a\") } Option(1) { Text(\"b\") } }";
    kept.same_modifiers(segments, &[".compact()", ".compact(on)", ".tint(.accent)"]);
}

#[test]
fn a_pager_goes_to_a_page() {
    let mut kept = Kept::of("a_pager_goes_to_a_page");
    kept.same_documents(&["Pager($n) { Text(\"a\") Text(\"b\") }"]);
}

const FIVE_OR_EIGHT: &str = "Option(5) { Text(\"Five\") } Option(8) { Text(\"Eight\") }";

#[test]
fn a_change_keeps_its_value_beside_other_names_and_over_a_wait() {
    let radio = "VStack { RadioButton($n, 2)";
    let choosers = [
        (format!("{radio}.onChange {{ now => BODY }} }}"), Value::Bool(true), 2),
        (format!("Segments($n) {{ {FIVE_OR_EIGHT} }}.onChange {{ now => BODY }}"), Value::Int(1), 8),
        (format!("ComboBox($n) {{ {FIVE_OR_EIGHT} }}.onChange {{ now => BODY }}"), Value::Int(1), 8),
    ];
    for (view, value, chosen) in choosers {
        let mut page = shown(&view.replace("BODY", "var a = 7; a += 1; save(a); save(now)"));
        page.change(0, value.clone());
        assert_eq!(page.did(), format!("save[Int(8)]\nsave[Int({chosen})]\n"), "{view}");
        let mut page = shown(&view.replace("BODY", "await sleep(0.1); let b = now; save(b)"));
        page.change(0, value);
        page.wait(0.2);
        assert_eq!(page.did(), format!("save[Int({chosen})]\n"), "{view}");
        assert_eq!(state(&page, "n"), Value::Int(chosen), "{view}");
    }
}

#[test]
fn a_control_that_changes_a_part_of_a_state_is_tapped() {
    let source = |view: &str| {
        whole(&format!(
            "type Item {{ on: bool = false }}
            component Main {{ state item = Item() state n = 1 state m = 7 {view}.onTap {{ let a = m; save(a + 1) }} }}"
        ))
    };
    for view in ["RadioButton($n, 2)", "Toggle($item.on)", "CheckBox($item.on)", "Toggle(item.on)"] {
        let mut page = source(view);
        page.change(0, Value::Bool(true));
        assert_eq!(page.did(), "save[Int(8)]\n", "{view}");
        let is_set = state(&page, "n") == Value::Int(2) || format!("{:?}", state(&page, "item")).contains("true");
        assert_eq!(is_set, view != "Toggle(item.on)", "{view}");
    }
    assert!(why_not("Toggle($on).onTap { n = 1 }.onChange { now => n = 2 }").contains(".onTap beside .onChange"));
}

#[test]
fn a_change_that_runs_one_at_a_time_still_moves_the_control() {
    let slider = "Slider($all[1], max: 9).onChange(exclusive: true) { now => await sleep(1); save(now) }";
    let radio = "RadioButton($n, 2).onChange(exclusive: true) { now => await sleep(1); save(now) }";
    let mut page = whole(&format!("component Main {{ state all = [0.5, 1.5] {slider} }}"));
    page.change(0, Value::Double(3.0));
    page.change(0, Value::Double(5.0));
    assert_eq!(state(&page, "all"), Value::list(vec![Value::Double(0.5), Value::Double(5.0)]));
    page.wait(1.5);
    assert_eq!(page.did(), "save[Double(3.0)]\n");
    let mut page = shown(radio);
    page.change(0, Value::Bool(true));
    assert_eq!(state(&page, "n"), Value::Int(2));
    page.wait(1.5);
    assert_eq!(page.did(), "save[Int(2)]\n");
    let row = "VStack { for one, i in all { ComboBox($all[i]) { Option(1) { Text(words) } }.onChange(exclusive: true) { now => await sleep(1) } } }";
    assert!(why_not(row).contains("in a row that runs one at a time"), "{}", why_not(row));
}

#[test]
fn a_chooser_has_many_options() {
    let options: String = (0..300).map(|n| format!("Option({}) {{ Text(\"\\(words)\") }} ", n * 2)).collect();
    let mut page = shown(&format!("Segments($n) {{ {options} }}"));
    page.change(0, Value::Int(290));
    assert_eq!(state(&page, "n"), Value::Int(580));
}

const LABELED: [&str; 3] = ["Toggle($on)", "CheckBox($on)", "RadioButton($n, 2)"];

fn is_on(page: &Shown) -> bool {
    state(page, "on") == Value::Bool(true) || state(page, "n") == Value::Int(2)
}

fn control_of(page: &Shown) -> [f64; 4] {
    page.frames_where(|look| matches!(look.content, Content::Control(_))).next().unwrap()
}

#[test]
fn a_label_stands_8_after_its_control_in_both_directions() {
    for control in LABELED {
        let source = document_of(&format!("VStack {{ {control} {{ Text(\"Dogs\") }} }}"));
        let page = Shown::open(source.clone(), &[]);
        let ([x, y, width, height], [label, top, _, high]) =
            (control_of(&page), page.frames_of("Dogs").next().unwrap());
        assert_eq!((x, label), (0.0, x + width + 8.0), "{control}");
        assert_eq!(y + height / 2.0, top + high / 2.0, "{control}");
        let turned = Shown::laid_out(source, &[], true);
        let ([x, ..], [label, _, wide, _]) = (control_of(&turned), turned.frames_of("Dogs").next().unwrap());
        assert_eq!(label + wide + 8.0, x, "{control}");
    }
}

#[test]
fn a_click_on_the_label_or_the_control_changes_it_once() {
    for control in LABELED {
        for on_label in [true, false] {
            let mut page =
                shown(&format!("VStack {{ {control} {{ Text(\"Dogs\") }}.onChange {{ now => say(\"\\(now)\") }} }}"));
            let click = |page: &mut Shown| match on_label {
                true => page.click("Dogs"),
                false => {
                    let [x, y, width, height] = control_of(page);
                    page.click_at(x + width / 2.0, y + height / 2.0);
                }
            };
            click(&mut page);
            assert!(is_on(&page), "{control}");
            let is_choice = control.starts_with("Radio");
            assert_eq!(page.did(), if is_choice { "say[String(\"2\")]\n" } else { "say[String(\"true\")]\n" });
            click(&mut page);
            assert_eq!(is_on(&page), is_choice, "{control}");
            assert_eq!(page.did(), if is_choice { "" } else { "say[String(\"false\")]\n" });
        }
    }
}

#[test]
fn a_label_works_a_control_that_holds_nothing_or_a_part() {
    let rows = "for one, i in all { CheckBox(one > 4) { Text(\"r\\(i)\") }.onChange { now => all[i] = now ? 9 : 0 } }";
    let mut page = shown(rows);
    page.click("r0");
    page.click("r1");
    assert_eq!(state(&page, "all"), Value::list(vec![Value::Int(9), Value::Int(0), Value::Int(8)]));
    let part = "component Main { state flags: [string: bool] = [:] CheckBox($flags[\"a\"]) { Text(\"Dogs\") } }";
    let mut page = whole(part);
    page.click("Dogs");
    assert!(format!("{:?}", state(&page, "flags")).contains("Bool(true)"), "{:?}", state(&page, "flags"));
    let mut page = shown("RadioButton(n, 2) { Text(\"Dogs\") }.onTap { n = 2; save(n) }");
    page.click("Dogs");
    page.click("Dogs");
    assert_eq!(page.did(), "save[Int(2)]\n");
}

#[test]
fn a_label_s_change_waits_and_runs_one_at_a_time() {
    let mut page = shown("RadioButton($n, 2) { Text(\"Dogs\") }.onChange { now => await sleep(0.1); save(now) }");
    page.click("Dogs");
    page.wait(0.2);
    assert_eq!(page.did(), "save[Int(2)]\n");
    for control in ["RadioButton(n, 2)", "Toggle($on)", "Toggle(on)"] {
        let once =
            format!("{control} {{ Text(\"Dogs\") }}.onChange(exclusive: true) {{ now => await sleep(1); say(words) }}");
        let mut page = shown(&once);
        page.click("Dogs");
        page.click("Dogs");
        page.wait(1.5);
        assert_eq!(page.did(), "say[String(\"Cats\")]\n", "{control}");
    }
}

#[test]
fn a_component_without_a_label_leaves_its_control_as_it_is() {
    let source = |block: &str| {
        format!(
            "component Choice($on: bool) {{ CheckBox($on){block} }} component Main {{ state on = false Choice($on) }}"
        )
    };
    assert_eq!(told(&document(&source(" { content }"))), told(&document(&source(""))));
}

#[test]
fn a_reader_hears_the_label_once_as_the_name_of_the_control() {
    let roles = [Role::Switch, Role::CheckBox, Role::RadioButton];
    let shows = ["Toggle(on)", "CheckBox(on)", "RadioButton(n, 1)"];
    for (controls, is_told) in [(LABELED, true), (shows, false)] {
        for (control, role) in controls.into_iter().zip(roles) {
            let page = shown(&format!("VStack {{ {control} {{ Text(\"Dogs\") }} }}"));
            let said = page.view.spoken().unwrap().entries();
            let [one] = said else { panic!("{control}: {said:?}") };
            assert_eq!((one.role, &*one.label), (role, "Dogs"), "{control}");
            assert_eq!(one.flags & PRESS != 0, is_told, "{control}");
            assert_eq!(one.flags & (SELECTED | ON) != 0, control == "RadioButton(n, 1)", "{control}");
        }
    }
}

#[test]
fn a_control_with_a_label_is_turned_off_and_tinted_as_one() {
    let mut page = shown("Toggle($on) { Text(\"Dogs\") }.disabled().tint(.accent).padding(10)");
    assert_eq!(control_of(&page)[0], 10.0);
    page.click("Dogs");
    assert!(!is_on(&page));
    let document = document_of("Toggle($on) { Text(\"Dogs\") }.tint(.accent)");
    let tinted = document.nodes.iter().find(|node| node.prop(PropKey::Tint).is_some()).unwrap().kind;
    assert_eq!(tinted, NodeKind::Toggle);
}

#[test]
fn a_reader_hears_the_state_of_a_control_with_a_label() {
    let flags = |page: &Shown| page.view.spoken().unwrap().entries()[0].flags;
    let mut page = shown("CheckBox($on, mixed: !on) { Text(\"Dogs\") }.accessibility(\"Pets\", hint: \"All\")");
    assert_eq!(flags(&page) & (ON | MIXED), MIXED);
    let id = page.view.spoken().unwrap().entries()[0].id;
    page.view.act(id, u32::MAX, Act::Press);
    page.update();
    assert_eq!(flags(&page) & (ON | MIXED), ON);
    assert_eq!(&*page.view.spoken().unwrap().entries()[0].label, "Pets");
    for (view, why) in [
        ("Toggle($on) { Text(words) }.accessibility(value: words)", ".accessibility(value:) on a control with a label"),
        ("Toggle($on) { Text(words) }.accessibility(role: .checkBox)", ".accessibility(role:) on a control with"),
        ("CheckBox(on, mixed: true) { Text(words) }", "mixed: on a check box with a label that only shows"),
        ("Toggle($on) { Text(words) }.align(.trailing)", ".align on a control with a label"),
    ] {
        assert!(why_not(view).contains(why), "{}", why_not(view));
    }
}

#[test]
fn a_control_with_a_label_in_a_row_runs_one_at_a_time() {
    let row = "for one, i in all { CheckBox(one > 4) { Text(\"r\\(i)\") }.onChange(exclusive: true) { now => await sleep(1); save(i) } }";
    let mut page = shown(row);
    page.click("r1");
    page.click("r1");
    page.wait(1.5);
    assert_eq!(page.did(), "save[Int(1)]\n");
}

#[test]
fn a_control_with_a_label_works_by_key_and_inside_a_card() {
    let mut page = shown("VStack { CheckBox($on) { Text(\"Dogs\") } }.padding(20).onTap { save(1) }");
    page.click("Dogs");
    assert!(is_on(&page));
    assert_eq!(page.did(), "");
    page.click_at(200.0, 5.0);
    assert_eq!(page.did(), "save[Double(1.0)]\n");
    let mut page = shown("Toggle($on) { Text(\"Dogs\") }");
    page.key("tab", 0);
    page.key("space", 0);
    assert!(is_on(&page));
}

#[test]
fn a_label_holds_buttons_and_several_views() {
    let mut page = shown("Toggle($on) { Text(\"Dogs\") Text(\"Cat\") Button(\"Why\").onTap { save(1) } }");
    let [[dogs, _, wide, _], [cat, ..]] = ["Dogs", "Cat"].map(|text| page.frames_of(text).next().unwrap());
    assert_eq!(cat, dogs + wide + 8.0);
    page.click("Why");
    assert_eq!(page.did(), "save[Double(1.0)]\n");
    assert!(!is_on(&page));
}

#[test]
fn the_color_of_the_text_goes_to_the_label_alone() {
    let document = document_of("Toggle($on) { Text(\"Dogs\") }.foreground(.accent)");
    let colored: Vec<_> = document.nodes.iter().filter(|node| node.prop(PropKey::Foreground).is_some()).collect();
    assert_eq!(colored.iter().map(|node| node.kind).collect::<Vec<_>>(), [NodeKind::Hstack]);
}

#[test]
fn a_view_with_all_the_properties_it_may_have_is_read_back() {
    let names: Vec<String> = (0..64).map(|n| format!("m{n}")).collect();
    let declared: String = names.iter().map(|name| format!("extern modifier {name}()\n")).collect();
    for view in ["VStack { Text(\"a\") }", "Toggle($on) { Text(\"a\") }", "Toggle(on) { Text(\"a\") }"] {
        for count in [50, 58] {
            let modifiers: String = names[..count].iter().map(|name| format!(".{name}()")).collect();
            document(&format!("{declared}component Main {{ state on = false {view}{modifiers} }}"));
        }
        let modifiers: String = names.iter().map(|name| format!(".{name}()")).collect();
        let source = format!("{declared}component Main {{ state on = false {view}{modifiers} }}");
        assert!(why_not_whole(&source).contains("too much for one place"), "{view}");
    }
}

#[test]
fn a_reader_passes_over_a_hidden_control_with_a_label() {
    let count = |page: &Shown| page.view.spoken().unwrap().entries().len();
    let shows = ["Toggle(on)", "CheckBox(on)", "RadioButton(n, 1)"];
    for (control, role) in
        LABELED.into_iter().chain(shows).zip([Role::Switch, Role::CheckBox, Role::RadioButton].repeat(2))
    {
        let with = |hidden: &str| {
            shown(&format!("VStack {{ {control} {{ Text(\"Dogs\") }}.accessibility(hidden: {hidden}) }}"))
        };
        assert_eq!(count(&with("true")), 0, "{control}");
        for hidden in ["false", "n == 5"] {
            let mut page = with(hidden);
            let one = page.view.spoken().unwrap().entries()[0].clone();
            assert_eq!((one.role, &*one.label), (role, "Dogs"), "{control} {hidden}");
            if hidden != "false" {
                page.set("n", Value::Int(5));
                assert_eq!(count(&page), 0, "{control} {hidden}");
            }
        }
    }
}

type ReadOut = Vec<(Role, String, String, u32)>;

fn heard(page: &Shown) -> ReadOut {
    let said = page.view.spoken().unwrap().entries().iter();
    said.map(|one| (one.role, one.label.to_string(), one.value_text.to_string(), one.flags)).collect()
}

pub fn read_out(document: Document) -> (String, [ReadOut; 2]) {
    let mut steps = Steps::open(document, &[]);
    let first = heard(&steps.page);
    steps.add(&format!("reads {first:?}"));
    steps.page.set("n", Value::Int(3));
    let second = heard(&steps.page);
    let told = steps.told();
    (format!("{told}n is 3\n    reads {second:?}\n"), [first, second])
}

#[test]
fn a_selected_check_box_or_switch_is_read_as_checked() {
    let mut kept = Kept::of("a_selected_check_box_or_switch_is_read_as_checked");
    let dogs = |modifiers: &str| format!("HStack {{ Text(\"Dogs\") }}.accessibility({modifiers})");
    let views = [
        "Text(\"Dogs\")",
        "HStack { Text(\"Dogs\") }",
        "Button { Text(\"Dogs\") }",
        "Image(.cat)",
        "Rectangle().onTap { n = 2 }",
    ];
    for role in ["checkBox", "switch"] {
        for view in views {
            let view = format!("{view}.accessibility(\"Cats\", role: .{role}, selected: n == 1)");
            let (told, [first, second]) = read_out(document_of(&view));
            kept.same(&view, &told);
            assert_eq!(first[0].3 & (TOGGLE | ON | SELECTABLE), TOGGLE | ON, "{view}");
            assert_eq!(second[0].3 & (TOGGLE | ON | SELECTABLE), TOGGLE, "{view}");
        }
    }
    let mut page = shown(&dogs("role: on ? .checkBox : .button, selected: n == 1"));
    let flags = |page: &Shown| heard(page)[0].3 & (TOGGLE | ON | SELECTABLE | SELECTED);
    assert_eq!(flags(&page), SELECTABLE | SELECTED);
    page.set("on", Value::Bool(true));
    assert_eq!(flags(&page), TOGGLE | ON);
    let mut page = shown(&dogs("role: .switch, selected: n == 1, hidden: on"));
    assert_eq!(flags(&page), TOGGLE | ON);
    page.set("on", Value::Bool(true));
    assert!(heard(&page).is_empty());
    kept.same_modifiers("Text(words)", &[".accessibility(role: .radioButton, selected: on)"]);
}

#[test]
fn a_check_that_cannot_be_read_out_is_refused() {
    let own = "selected: with this role on a view that has a value of its own";
    for (view, why) in [
        (
            "HStack { Text(words) }.accessibility(role: .checkBox, value: words, selected: on)",
            "selected: on a checkBox",
        ),
        ("HStack { Text(words) }.accessibility(role: .radioButton, value: words, selected: on)", "on a radioButton"),
        ("Text(words).accessibility(role: on ? .switch : .link, value: words, selected: on)", "on a switch"),
        (
            "state role: Role = .link\nText(words).accessibility(role: role, value: words, selected: on)",
            "that is worked out",
        ),
        ("Toggle(on).accessibility(role: .checkBox, selected: on)", "can't stand on a `Toggle`"),
        ("Toggle($on).accessibility(selected: n == 1)", "`Toggle`, which says by itself whether it's on"),
        (
            "Toggle($on) { Text(words) }.accessibility(selected: n == 1)",
            "`Toggle`, which says by itself whether it's on",
        ),
        ("CheckBox($on).accessibility(selected: n == 1)", "`CheckBox`, which says by itself whether it's checked"),
        ("RadioButton($n, 1).accessibility(selected: on)", "`RadioButton`, which says by itself whether it's chosen"),
        ("Slider($part).accessibility(role: .switch, selected: on)", own),
        ("TextField($words).accessibility(role: .checkBox, selected: on)", own),
    ] {
        assert!(why_not(view).contains(why), "{view}: {}", why_not(view));
    }
    for fine in [
        "HStack { Text(words) }.accessibility(role: .button, value: words, selected: on)",
        "HStack { Text(words) }.accessibility(value: words, selected: on)",
        "HStack { Text(words) }.accessibility(role: on ? .link : .button, value: words, selected: on)",
        "HStack { Text(words) }.accessibility(role: on ? .link : n == 1 ? .button : .heading, value: words, selected: on)",
        "Slider($part).accessibility(role: on ? .link : .button, selected: on)",
    ] {
        document_of(fine);
    }
    let mut kept = Kept::of("a_check_that_cannot_be_read_out_is_refused");
    kept.same_modifiers("Text(words)", &[".accessibility(role: on ? .link : .button, value: words, selected: on)"]);
}

#[test]
fn what_cannot_stand_together_is_told_where_the_later_one_is_written() {
    let page = |inside: &str, outside: &str| {
        format!(
            "component Row(on: bool) {{\n{inside}\n}}\ncomponent Main {{\nstate on = false\nRow(on: on){outside}\n}}\n"
        )
    };
    for (inside, outside) in [
        ("Text(\"a\").accessibility(role: .checkBox, value: \"b\")", ".accessibility(selected: @on)"),
        ("Text(\"a\").accessibility(role: .checkBox, selected: on)", ".accessibility(value: @\"b\")"),
        ("Text(\"a\").accessibility(value: \"b\", selected: on)", ".accessibility(role: @.switch)"),
        ("Text(\"a\").accessibility(role: .checkBox, value: \"b\", selected: @on)", ".padding(4)"),
        ("Toggle(on).accessibility(\"b\")", ".accessibility(selected: @on)"),
        ("Slider(0.5).accessibility(role: .switch)", ".accessibility(selected: @on)"),
        ("Slider(0.5).accessibility(selected: on)", ".accessibility(role: @.switch)"),
    ] {
        let marked = page(inside, outside);
        let (line, text) = marked.lines().enumerate().find(|(_, line)| line.contains('@')).unwrap();
        let why = why_not_whole(&marked.replace('@', ""));
        let first = why_not_whole("component Main { Text(1px) }").split(':').next().unwrap().parse::<usize>().unwrap();
        let expected = format!("{}:{} ", first + line, text.find('@').unwrap() + 1);
        assert!(why.starts_with(&expected), "{expected}{inside} {outside}: {why}");
    }
}
