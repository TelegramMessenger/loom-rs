//! Checks that `loom_engine` matches `include/loom.h`: every constant, type, field and function, and the sizes and
//! offsets as a C compiler sees them. `build.rs` generates both sides from the header.

#[allow(dead_code, non_snake_case, unused_unsafe, clippy::all)]
mod generated {
    use core::ffi::{c_char, c_void};
    use core::mem::offset_of;
    use loom_engine::ffi::*;

    include!(concat!(env!("OUT_DIR"), "/abi.rs"));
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
        fn loom_header_c() -> i32;
        fn loom_header_cpp() -> i32;
    }

    fn c_entries() -> BTreeMap<String, i128> {
        let mut count = 0;
        let entries = unsafe { core::slice::from_raw_parts(loom_abi_entries(&mut count), count) };
        entries
            .iter()
            .map(|entry| {
                let name = unsafe { CStr::from_ptr(entry.name) }.to_str().unwrap().to_string();
                (name, i128::from(entry.value))
            })
            .collect()
    }

    #[test]
    fn layout_matches_the_header() {
        let c = c_entries();
        let rust = super::generated::rust_entries();
        assert_eq!(c.len(), rust.len());
        let wrong: Vec<String> = rust
            .iter()
            .filter(|(name, value)| c.get(*name) != Some(value))
            .map(|(name, value)| format!("{name}: C {:?}, Rust {value}", c.get(*name)))
            .collect();
        assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), rust.len(), wrong.join("\n"));
    }

    #[test]
    fn every_function_links_from_c() {
        assert_eq!(unsafe { loom_abi_function_count() }, super::generated::FUNCTION_COUNT);
    }

    #[test]
    fn c_can_call_the_engine() {
        assert_eq!(unsafe { loom_abi_link() }, 0);
    }

    #[test]
    fn c_runs_a_view() {
        assert_eq!(unsafe { loom_abi_view() }, 0, "the check that failed, by its line in tests/abi/c/view.c");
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
        assert_eq!(unsafe { loom_header_c() }, 35);
        assert_eq!(unsafe { loom_header_cpp() }, 35);
    }
}
