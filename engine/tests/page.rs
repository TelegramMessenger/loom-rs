use core::ptr;

use loom_engine::ffi::*;
use loom_engine::*;

#[cfg(feature = "compiler")]
fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn error() -> String {
    let e = loom_error();
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(e.data.cast::<u8>(), e.size) }).into_owned()
}

#[cfg(feature = "compiler")]
unsafe fn string(s: LoomString) -> String {
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(s.data.cast::<u8>(), s.size) }).into_owned()
}

#[cfg(feature = "compiler")]
const PAGE: &str = "title \"Meta\"\nmeta version = 3\nmeta tags = [\"a\", \"b\"]\nmeta about = [name: \"x\", size: 1.5]\nstate n = 1\nText(\"\\(n)\")\n";

#[cfg(feature = "compiler")]
fn compiled(source: &str) -> *mut LoomPage {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_compile(text(source), text(""), &mut page) }, LOOM_OK, "{}", error());
    assert!(!page.is_null());
    page
}

#[cfg(feature = "compiler")]
#[test]
fn compiles_and_reads_meta() {
    let page = compiled(PAGE);
    let mut value = LoomValue { kind: LOOM_VALUE_NONE, as_: LoomValueAs { integer: 0 } };
    unsafe {
        assert!(loom_page_meta(page, text("version"), &mut value));
        assert_eq!(value.kind, LOOM_VALUE_INT);
        assert_eq!(value.as_.integer, 3);
        assert!(loom_page_meta(page, text("tags"), &mut value));
        assert_eq!(value.kind, LOOM_VALUE_ITEMS);
        let items = core::slice::from_raw_parts(value.as_.items.data, value.as_.items.size);
        assert_eq!(items.iter().map(|v| string(v.as_.string)).collect::<Vec<_>>(), ["a", "b"]);
        assert!(loom_page_meta(page, text("about"), &mut value));
        assert_eq!(value.kind, LOOM_VALUE_RECORD);
        let fields = core::slice::from_raw_parts(value.as_.record.data, value.as_.record.size);
        assert_eq!(fields.len(), 2);
        assert_eq!(string(fields[0].name), "name");
        assert_eq!(fields[1].value.as_.number, 1.5);
        assert!(!loom_page_meta(page, text("missing"), &mut value));
        assert!(!loom_page_meta(ptr::null(), text("version"), &mut value));
        loom_page_free(page);
        loom_page_free(ptr::null_mut());
    }
}

#[cfg(feature = "compiler")]
#[test]
fn says_where_a_page_is_broken() {
    let mut page = ptr::null_mut();
    let status = unsafe { loom_page_compile(text("state n = \nText(\"x\")"), text(""), &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(page.is_null());
    assert!(error().starts_with("2:1 "), "{}", error());
    let status = unsafe { loom_page_compile(text("Svg(\"x\")"), text(""), &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(error().contains("`Svg` is planned for later"), "{}", error());
}

#[test]
fn loads_only_whole_pages() {
    let mut page = ptr::null_mut();
    for data in [&b""[..], b"LMPG", b"LMPG\x01\x00", b"not a page at all"] {
        let status = unsafe { loom_page_load(data.as_ptr().cast(), data.len(), &mut page) };
        assert_eq!(status, LOOM_BAD_PAGE);
        assert!(page.is_null());
        assert!(!error().is_empty());
    }
    assert_eq!(unsafe { loom_page_load(ptr::null(), 4, &mut page) }, LOOM_BAD_CALL);
    assert_eq!(unsafe { loom_page_load(ptr::null(), 0, ptr::null_mut()) }, LOOM_BAD_CALL);
}
