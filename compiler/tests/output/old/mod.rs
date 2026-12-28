mod cases;

use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile};
use loom_page::{Document, NodeKind, Prop, PropKey, PropValue, Value};

use crate::cost::file_of_costs;
use crate::kept::{AT_MOST, CASE, case, folder};
use crate::steps::clicked;
use crate::told::{difference, sizes};
use crate::written::{STATES, document_case, documented, drawing_case, drawn, line_of, moved, movement_case};

const APP: &str = r#"{"name": "app", "summary": "", "functions": [
    {"name": "app.save", "parameters": ["count"], "optional": 0, "kind": "action"}
], "modifiers": []}"#;

const TASKS: &str = r#"{"name": "tasks", "summary": "", "functions": [
    {"name": "tasks.all", "parameters": ["list"], "optional": 0, "kind": "source"},
    {"name": "tasks.add", "parameters": ["list", "title"], "optional": 0, "kind": "async"},
    {"name": "tasks.remove", "parameters": ["id"], "optional": 0, "kind": "action"}
], "modifiers": []}"#;

const ENDS_HASH_TABLES_AS_THE_COSTS_DO: bool = cfg!(any(target_arch = "x86", target_arch = "x86_64"));

fn old(source: &str) -> Document {
    compiled(source, false)
}

fn old_in_pixels(source: &str) -> Document {
    compiled(source, true)
}

fn compiled(source: &str, pixels: bool) -> Document {
    let mut libraries = Libraries::standard();
    for library in [APP, TASKS] {
        libraries.declare(Library::from_json(library).unwrap());
    }
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels };
    match compile(source, &options) {
        Ok(compiled) => from_the_start(compiled.document),
        Err(error) => panic!("{}:{} {}\n{source}", error.line, error.column, error.message),
    }
}

fn from_the_start(mut document: Document) -> Document {
    for node in &mut document.nodes {
        if matches!(node.kind, NodeKind::Vstack | NodeKind::Hstack) && node.prop(PropKey::Justify).is_none() {
            node.props.push(Prop::new(PropKey::Justify, PropValue::Constant(Value::string("start"))));
        }
    }
    document
}

fn old_source(body: &str) -> String {
    format!("title \"Main\"\nimport app\nimport format\nimport text\nimport time\nimport scroll\n{STATES}{body}\n")
}

fn file_of(cases: &[(String, String)]) -> String {
    let told = |(case, answer): &(String, String)| {
        assert!(!answer.lines().any(|line| line.is_empty() || line.starts_with(CASE)), "{case}\n{answer}");
        assert!(answer.ends_with('\n'), "{case}\n{answer}");
        assert!(!answer.contains("Shape { id: "), "a number that each run gives anew in {case}\n{answer}");
        format!("{CASE}{case}\n{answer}")
    };
    cases.iter().map(told).collect::<Vec<_>>().join("\n")
}

fn at_most(sizes: [(&'static str, usize); 5]) -> String {
    let all: Vec<String> = sizes.iter().map(|(what, count)| format!("{count} {what}")).collect();
    format!("{AT_MOST}{}\n", all.join(", "))
}

fn no_larger(document: &Document, told: &str) -> String {
    at_most(sizes(document)) + told
}

#[derive(Default)]
struct Book {
    cases: Vec<(String, String)>,
}

impl Book {
    fn add(&mut self, name: &str, answer: String) {
        let name = case(name);
        assert!(self.cases.iter().all(|(other, _)| *other != name), "{name} is there twice");
        self.cases.push((name, answer));
    }

    fn documents(&mut self, cases: &[(&str, &str)]) {
        for (new, before) in cases {
            let old = old(&old_source(before));
            self.add(&document_case(new), no_larger(&old, &documented(&old)));
        }
    }

    fn modifiers(&mut self, on: (&str, &str), cases: &[(&str, &str)]) {
        for (new, before) in cases {
            self.documents(&[(&format!("{}{new}", on.0), &format!("{}{before}", on.1))]);
        }
    }

    fn movements(&mut self, cases: &[(&str, &str)]) {
        for (new, before) in cases {
            self.add(&movement_case(new), moved(old(&old_source(before))));
        }
    }

    fn drawings(&mut self, cases: &[(&str, &str)]) {
        for (new, before) in cases {
            self.add(&drawing_case(new), drawn(old(&old_source(before))));
        }
    }

    fn lines(&mut self, cases: &[(&str, &str)]) {
        for (new, before) in cases {
            let old = old(&old_source(&line_of(before)));
            self.add(new, no_larger(&old, &drawn(old.clone())));
        }
    }

    fn clicks(&mut self, cases: &[(&str, &str)]) {
        for (new, before) in cases {
            let page = format!("Button(\"Go\") {{ {} }}", before.replace("save(", "app.save("));
            self.add(new, clicked(old(&old_source(&page))));
        }
    }
}

macro_rules! books {
    ($($test:ident)*) => {
        [$((stringify!($test).to_owned(), cases::$test as Fill)),*]
    };
}

type Fill = fn(&mut Book);

fn books() -> Vec<(String, Fill)> {
    let mut books = books![
        the_first_page_is_the_same_document
        the_first_page_counts_and_saves
        the_counter_is_the_same_document
        the_tasks_look_and_work_the_same
        every_place_has_its_old_name
        every_font_choice_has_its_old_name
        every_line_and_color_has_its_old_name
        every_pointer_and_role_has_its_old_name
        every_axis_and_bar_has_its_old_name
        every_curve_and_key_frame_has_its_old_name
        controls_are_the_same_documents
        a_chooser_shows_its_titles
        a_pager_says_that_its_page_changed
        controls_have_a_color_until_looks_come
        a_pager_goes_to_a_page
        a_view_hears_the_pointer
        a_view_takes_its_place
        a_view_is_turned_and_scaled
        a_text_has_its_look
        a_box_has_its_paint
        a_text_has_spans
        views_stand_in_grids_and_rows
        shapes_and_images
        lists_and_scrolls
        a_swipe_has_its_whole_look
        gradients_borders_corners_and_shadows_are_drawn_the_same
        views_move_the_same
        views_come_and_go_the_same
        views_turn_around_and_show_a_material
        functions_of_text_are_the_old_ones
        functions_of_numbers_are_the_old_ones
        functions_of_lists_are_the_old_ones
        the_app_s_language_writes_numbers
        changes_do_what_they_did
        timers_do_what_they_did
        an_animation_carries_what_its_block_changes
        a_page_scrolls_and_moves_the_keyboard
        a_selected_check_box_or_switch_is_read_as_checked
        a_check_that_cannot_be_read_out_is_refused
        a_line_height_in_percent_is_worked_out
        children_move_along_a_curve
        the_app_s_language_writes_dates
        sources_of_time_go_on_as_before
        lengths_are_whole_pixels_at_every_scale
        a_page_s_top_level_is_laid_out_as_in_the_old_language
    ]
    .to_vec();
    if ENDS_HASH_TABLES_AS_THE_COSTS_DO {
        books.push((file_of_costs(), cases::a_page_costs_no_more_than_the_old_one));
    }
    books
}

#[test]
fn the_answers_are_what_the_old_compiler_gives() {
    let writes = std::env::var_os("LOOM_OUTPUT_WRITE").is_some();
    let mut wrong = Vec::new();
    let mut others: Vec<String> = std::fs::read_dir(folder())
        .unwrap()
        .map(|file| file.unwrap().path().file_stem().unwrap().to_str().unwrap().to_owned())
        .filter(|name| !name.ends_with(if usize::BITS == 64 { "_on_32_bits" } else { "_on_64_bits" }))
        .filter(|name| ENDS_HASH_TABLES_AS_THE_COSTS_DO || *name != file_of_costs())
        .collect();
    for (test, fill) in books() {
        others.retain(|name| *name != test);
        let mut book = Book::default();
        fill(&mut book);
        let given = file_of(&book.cases);
        let path = folder().join(&test).with_extension("txt");
        if writes {
            std::fs::write(&path, &given).unwrap();
        }
        let written = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        wrong.extend(difference(&format!("{test}.txt"), &written, &given));
    }
    assert!(others.is_empty(), "answers of no test: {others:?}");
    let how = "Write them with LOOM_OUTPUT_WRITE=1, on 64 and on 32 bits";
    assert!(wrong.is_empty(), "{} files aren't what the old compiler gives. {how}\n{}", wrong.len(), wrong.join("\n"));
}
