//! Checks that `loom_engine` matches `include/loom.h` and `include/views/loom.h`: every constant, type, field and
//! function, and the sizes and offsets as a C compiler sees them. `build.rs` generates both sides from the headers.

#[allow(dead_code, non_snake_case, unused_unsafe, clippy::all)]
mod generated {
    use core::ffi::{c_char, c_void};
    use core::mem::offset_of;
    use loom_engine::ffi::*;

    include!(concat!(env!("OUT_DIR"), "/loom_abi.rs"));
    include!(concat!(env!("OUT_DIR"), "/different.rs"));
}

#[allow(dead_code, non_snake_case, unused_unsafe, clippy::all)]
mod views {
    use core::ffi::{c_char, c_void};
    use core::mem::offset_of;
    use loom_engine::ffi::views::*;

    include!(concat!(env!("OUT_DIR"), "/loom_views.rs"));
}

#[cfg(test)]
mod tests {
    use core::ffi::{CStr, c_char};
    use std::collections::BTreeMap;

    use loom_compiler::libraries::Libraries;
    use loom_compiler::{Options, compile};
    use loom_page::{ActionOp, Extra, FaultCode, FaultPlace, Instr, Value, file};

    #[repr(C)]
    struct Entry {
        name: *const c_char,
        value: i64,
    }

    unsafe extern "C" {
        fn loom_abi_entries(count: *mut usize) -> *const Entry;
        fn loom_abi_function_count() -> usize;
        fn loom_views_entries(count: *mut usize) -> *const Entry;
        fn loom_views_function_count() -> usize;
        fn loom_abi_port() -> i32;
        fn loom_abi_places() -> i32;
        fn loom_abi_context() -> i32;
        fn loom_abi_failed() -> i32;
        fn loom_abi_row_failed() -> i32;
        fn loom_abi_link() -> i32;
        fn loom_abi_view() -> i32;
        fn loom_abi_fault(file: *const u8, size: usize) -> i32;
        fn loom_abi_drawing() -> i32;
        fn loom_abi_rows() -> i32;
        fn loom_abi_row_with_key() -> i32;
        fn loom_abi_pointer() -> i32;
        fn loom_abi_glide() -> i32;
        fn loom_abi_motion() -> i32;
        fn loom_abi_spoken() -> i32;
        fn loom_abi_materials() -> i32;
        fn loom_abi_header_c() -> i32;
        fn loom_abi_header_cpp() -> i32;
        fn loom_views_header_c() -> i32;
        fn loom_views_header_cpp() -> i32;
    }

    fn c_entries(read: unsafe extern "C" fn(*mut usize) -> *const Entry) -> BTreeMap<String, i128> {
        let mut count = 0;
        let entries = unsafe { core::slice::from_raw_parts(read(&mut count), count) };
        entries
            .iter()
            .map(|entry| {
                let name = unsafe { CStr::from_ptr(entry.name) }.to_str().unwrap().to_string();
                (name, i128::from(entry.value))
            })
            .collect()
    }

    fn compare(c: BTreeMap<String, i128>, rust: Vec<(&str, i128)>) {
        assert_eq!(c.len(), rust.len());
        let wrong: Vec<String> = rust
            .iter()
            .filter(|(name, value)| c.get(*name) != Some(value))
            .map(|(name, value)| format!("{name}: C {:?}, Rust {value}", c.get(*name)))
            .collect();
        assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), rust.len(), wrong.join("\n"));
    }

    #[test]
    fn layout_matches_the_header() {
        compare(c_entries(loom_abi_entries), super::generated::rust_entries());
    }

    #[test]
    fn layout_matches_the_header_of_views() {
        compare(c_entries(loom_views_entries), super::views::rust_entries());
    }

    #[test]
    fn the_two_headers_differ_only_where_they_have_to() {
        let changed = "LoomApp LoomContent LoomControl LoomEvent LoomFault LoomFieldItem LoomItem LoomText LoomTextSize LoomUpdate";
        assert_eq!(super::generated::DIFFERENT.join(" "), changed);
        let gone: Vec<&str> = super::generated::ONLY_IN_VIEWS
            .iter()
            .copied()
            .filter(|name| !name.starts_with("loom_view_") && !name.starts_with("loom_saved_"))
            .collect();
        assert_eq!(gone, ["LOOM_PAGE_FAILED", "LoomTheme", "LoomView"]);
        let new = ["LOOM_ENVIRONMENT_", "LOOM_FAILED", "LOOM_FAULT_", "LOOM_GONE", "LOOM_PORT_", "LOOM_STOPS_"];
        let missing: Vec<&&str> = super::generated::NOT_IN_VIEWS
            .iter()
            .filter(|name| name.starts_with("LOOM_") && !new.iter().any(|new| name.starts_with(new)))
            .collect();
        assert!(missing.is_empty(), "views/loom.h lacks {missing:?}");
        let views = c_entries(loom_views_entries);
        let constants: Vec<String> = c_entries(loom_abi_entries)
            .into_iter()
            .filter(|(name, value)| name.starts_with("const ") && views.get(name).is_some_and(|other| other != value))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(constants, ["const LOOM_FAULT_STEPS"]);
    }

    #[test]
    fn every_function_links_from_c() {
        assert_eq!(unsafe { loom_abi_function_count() }, super::generated::FUNCTION_COUNT);
        assert_eq!(unsafe { loom_views_function_count() }, super::views::FUNCTION_COUNT);
    }

    #[test]
    fn c_can_call_the_engine() {
        assert_eq!(unsafe { loom_abi_link() }, 0);
    }

    #[test]
    fn c_makes_a_context() {
        assert_eq!(unsafe { loom_abi_context() }, 0, "the check that failed, by its line in tests/abi/c/port.c");
    }

    #[test]
    fn c_runs_a_port() {
        assert_eq!(unsafe { loom_abi_port() }, 0, "the check that failed, by its line in tests/abi/c/port.c");
    }

    #[test]
    fn c_reads_the_places_of_a_port() {
        assert_eq!(unsafe { loom_abi_places() }, 0, "the check that failed, by its line in tests/abi/c/port.c");
    }

    #[test]
    fn c_runs_a_view() {
        assert_eq!(unsafe { loom_abi_view() }, 0, "the check that failed, by its line in tests/abi/c/view.c");
    }

    #[test]
    fn c_says_that_its_own_code_failed() {
        assert_eq!(unsafe { loom_abi_failed() }, 0, "the check that failed, by its line in tests/abi/c/port.c");
    }

    #[test]
    fn c_says_that_one_row_failed() {
        assert_eq!(unsafe { loom_abi_row_failed() }, 0, "the check that failed, by its line in tests/abi/c/port.c");
    }

    #[test]
    fn c_hears_of_a_mistake_in_the_page() {
        let source = "title \"A\"\nstate rows = [1, 2]\nstate n = 0\non read(i) { n = rows[i] }\non spin() { n = 1 }\nText(\"\\(rows[5])\")\n";
        let libraries = Libraries::standard();
        let options = Options {
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let mut document = compile(source, &options).unwrap().document;
        let place = |line, holds: &dyn Fn(&Instr) -> bool| {
            let expr = document.exprs.iter().position(|e| e.code.iter().any(holds) && e.code.contains(&Instr::Index));
            let expr = expr.unwrap();
            let at = document.exprs[expr].code.iter().position(|i| *i == Instr::Index).unwrap();
            let code = FaultCode::Index { expr: expr as i32, at: at as u32 };
            FaultPlace { code, component: "Row".into(), file: "a.loom".into(), line }
        };
        let is_local = |i: &Instr| matches!(i, Instr::Local(_));
        let [read, text] = [place(7, &is_local), place(8, &|i| *i == Instr::Push(Value::Int(5)))];
        let action = document.handlers.iter().find(|h| &*h.name == "spin").unwrap().action;
        let spin = FaultPlace { code: FaultCode::Loop { action }, line: 9, ..read.clone() };
        let places = [read, text, spin];
        document.actions[action as usize].ops.push(ActionOp::Jump { action });
        document.extra = Some(Box::new(Extra { places: places.into(), ..Extra::default() }));
        let bytes = file::write(&document);
        let line = unsafe { loom_abi_fault(bytes.as_ptr(), bytes.len()) };
        assert_eq!(line, 0, "the check that failed, by its line in tests/abi/c/view.c");
    }

    #[test]
    fn c_reads_the_items() {
        assert_eq!(unsafe { loom_abi_drawing() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_reads_rows_and_edits_them() {
        assert_eq!(unsafe { loom_abi_rows() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_says_where_a_row_is() {
        let line = unsafe { loom_abi_row_with_key() };
        assert_eq!(line, 0, "drawing.c:{line}");
    }

    #[test]
    fn c_points_and_asks_what_is_where() {
        assert_eq!(unsafe { loom_abi_pointer() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_hears_a_list_glide() {
        assert_eq!(unsafe { loom_abi_glide() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_reads_what_moves() {
        assert_eq!(unsafe { loom_abi_motion() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_reads_what_is_said() {
        assert_eq!(unsafe { loom_abi_spoken() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn c_reads_the_material_of_a_background() {
        assert_eq!(unsafe { loom_abi_materials() }, 0, "the check that failed, by its line in tests/abi/c/drawing.c");
    }

    #[test]
    fn the_header_compiles_as_c_and_cpp() {
        assert_eq!(unsafe { [loom_abi_header_c(), loom_abi_header_cpp()] }, [39; 2]);
        assert_eq!(unsafe { [loom_views_header_c(), loom_views_header_cpp()] }, [39; 2]);
    }
}
