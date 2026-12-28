use core::ptr;

use loom_engine::ffi::views::*;
use loom_engine::*;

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
unsafe fn from_source(source: &str, library: &str, page: &mut *mut LoomPage) -> LoomStatus {
    let libraries = [text(library)];
    let compile = LoomCompile {
        source: text(source),
        name: text(""),
        prelude: text(""),
        libraries: libraries.as_ptr(),
        library_count: 1,
        context: ptr::null_mut(),
        module: None,
        flags: 0,
    };
    unsafe { loom_page_compile(&compile, page) }
}

#[cfg(feature = "compiler")]
fn compiled(source: &str) -> *mut LoomPage {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { from_source(source, "", &mut page) }, LOOM_OK, "{}", error());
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
    let status = unsafe { from_source("state n = \nText(\"x\")", "", &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(page.is_null());
    assert!(error().starts_with("2:1 "), "{}", error());
    let status = unsafe { from_source("Svg(\"x\")", "", &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(error().contains("`Svg` isn't supported yet"), "{}", error());
    let broken = "// converted\ncomponent Page {\n    state n =\n    Text(\"x\"))\n}\n";
    let status = unsafe { from_source(broken, "", &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(page.is_null());
    assert!(error().starts_with("4:14 "), "{}", error());
    let status = unsafe { from_source("// converted\ncomponent Page { Svg(\"x\") }", "", &mut page) };
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(error().contains("`Svg`"), "{}", error());
}

#[test]
fn loads_only_whole_pages() {
    let mut page = ptr::null_mut();
    for data in [&b""[..], b"LMPG", b"LMPG\x01\x00", b"not a page at all"] {
        let status = unsafe { loom_page_load(data.as_ptr().cast(), data.len(), text(""), &mut page) };
        assert_eq!(status, LOOM_BAD_PAGE);
        assert!(page.is_null());
        assert!(!error().is_empty());
    }
    assert_eq!(unsafe { loom_page_load(ptr::null(), 4, text(""), &mut page) }, LOOM_BAD_CALL);
    assert_eq!(unsafe { loom_page_load(ptr::null(), 0, text(""), ptr::null_mut()) }, LOOM_BAD_CALL);
}

#[test]
fn an_error_about_a_file_begins_with_the_name_of_the_page() {
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_load(b"LMPG".as_ptr().cast(), 4, text(""), &mut page) }, LOOM_BAD_PAGE);
    let nameless = error();
    assert_eq!(unsafe { loom_page_load(b"LMPG".as_ptr().cast(), 4, text("chats"), &mut page) }, LOOM_BAD_PAGE);
    assert_eq!(error(), format!("chats: {nameless}"));
    let broken = LoomString { data: b"\xff".as_ptr().cast(), size: 1 };
    assert_eq!(unsafe { loom_page_load(b"LMPG".as_ptr().cast(), 4, broken, &mut page) }, LOOM_BAD_CALL);
}

#[cfg(feature = "compiler")]
struct Modules {
    files: &'static [(&'static str, &'static str)],
    asked: std::cell::RefCell<Vec<(String, String)>>,
    thread: std::thread::ThreadId,
    elsewhere: std::cell::Cell<bool>,
    again: std::cell::Cell<Option<LoomStatus>>,
}

#[cfg(feature = "compiler")]
impl Modules {
    fn new(files: &'static [(&'static str, &'static str)]) -> Modules {
        Modules {
            files,
            asked: Default::default(),
            thread: std::thread::current().id(),
            elsewhere: Default::default(),
            again: Default::default(),
        }
    }
}

#[cfg(feature = "compiler")]
unsafe extern "C" fn module(
    context: *mut core::ffi::c_void,
    path: LoomString,
    from: LoomString,
    out: *mut LoomModule,
) -> bool {
    let modules = unsafe { &*context.cast::<Modules>() };
    modules.elsewhere.set(modules.elsewhere.get() || std::thread::current().id() != modules.thread);
    let path = unsafe { string(path) };
    modules.asked.borrow_mut().push((path.clone(), unsafe { string(from) }));
    if path == "./again.loom" {
        let mut page = ptr::null_mut();
        let page_inside = "// converted\ncomponent Page { Text(\"x\") }";
        modules.again.set(Some(unsafe { from_source(page_inside, "", &mut page) }));
    }
    let Some(&(id, source)) =
        modules.files.iter().find(|f| f.0.trim_start_matches("./") == path.trim_start_matches("./"))
    else {
        return false;
    };
    unsafe { out.write(LoomModule { id: text(id), text: text(source) }) };
    true
}

#[cfg(feature = "compiler")]
fn compile_all(source: &str, prelude: &str, libraries: &[String], modules: Option<&Modules>) -> (LoomStatus, String) {
    let libraries: Vec<LoomString> = libraries.iter().map(|l| text(l)).collect();
    let compile = LoomCompile {
        source: text(source),
        name: text("page.loom"),
        prelude: text(prelude),
        libraries: libraries.as_ptr(),
        library_count: libraries.len(),
        context: modules.map_or(ptr::null_mut(), |m| ptr::from_ref(m).cast_mut().cast()),
        module: modules.map(|_| module as _),
        flags: 0,
    };
    let mut page = ptr::null_mut();
    let status = unsafe { loom_page_compile(&compile, &mut page) };
    let said = error();
    unsafe { loom_page_free(page) };
    (status, said)
}

#[cfg(feature = "compiler")]
fn modules_are_asked(page: &str, again: &str, files: [&'static str; 5]) {
    let [geo, unit, geo_alone, broken_geo, plain] = files;
    let leaked = |files: Vec<(&'static str, &'static str)>| Modules::new(files.leak());
    let modules = leaked(vec![("geo.loom", geo), ("unit.loom", unit)]);
    assert_eq!(compile_all(page, "", &[], Some(&modules)), (LOOM_OK, String::new()));
    let asked = modules.asked.borrow().clone();
    assert_eq!(asked, [("./geo.loom".into(), "page.loom".into()), ("./unit.loom".into(), "geo.loom".into())]);
    assert!(!modules.elsewhere.get());

    let (status, said) = compile_all(page, "", &[], None);
    assert_eq!(status, LOOM_BAD_PAGE, "{said}");
    let missing = leaked(vec![("geo.loom", geo_alone)]);
    let (status, said) = compile_all(page, "", &[], Some(&missing));
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.contains("no module ./unit.loom"), "{said}");
    let broken = leaked(vec![("geo.loom", broken_geo)]);
    let (status, said) = compile_all(page, "", &[], Some(&broken));
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.starts_with("geo.loom:"), "{said}");

    let inside = leaked(vec![("again.loom", plain)]);
    assert_eq!(compile_all(again, "", &[], Some(&inside)).0, LOOM_OK);
    assert_eq!(inside.again.get(), Some(LOOM_BAD_CALL));
}

#[cfg(feature = "compiler")]
#[test]
fn modules_are_asked_of_the_app_on_its_own_thread() {
    modules_are_asked(
        "// converted\nimport \"./geo.loom\"\ncomponent Page { Text(\"\\(size)\") }\n",
        "// converted\nimport \"./again.loom\"\ncomponent Page { Text(\"\\(size)\") }\n",
        [
            "// converted\nimport \"./unit.loom\"\nlet size = base * 2\n",
            "// converted\nlet base = 6\n",
            "// converted\nimport \"./unit.loom\"\nlet size = 2\n",
            "// converted\nlet size =\n",
            "// converted\nlet size = 1\n",
        ],
    );
    modules_are_asked(
        "import geo from \"./geo.loom\"\ntitle \"M\"\nText(\"\\(geo.size)\")\n",
        "import geo from \"./again.loom\"\ntitle \"M\"\nText(\"\\(geo.size)\")\n",
        [
            "import unit from \"./unit.loom\"\nexport let size = unit.base * 2\n",
            "export let base = 6\n",
            "import unit from \"./unit.loom\"\nexport let size = 2\n",
            "export let size = \n",
            "export let size = 1\n",
        ],
    );
}

#[cfg(feature = "compiler")]
#[test]
fn new_pages_compile_with_their_shared_file() {
    let shared = "// converted\ncomponent Row(title: string) { Text(title) }\n";
    let page = "// converted\n\
                extern library panel { action choose(tab: string) }\n\
                component Page { VStack { Row(title: \"Media\").onTap { panel.choose(\"media\") } } }\n";
    assert_eq!(compile_all(page, shared, &[], None), (LOOM_OK, String::new()));
    let (status, said) = compile_all(page, "", &[], None);
    assert_eq!(status, LOOM_BAD_PAGE, "the page needs its shared file: {said}");
    let (status, said) = compile_all(page, "component Row(title) {\n    Text(title)\n}\n", &[], None);
    assert_eq!(status, LOOM_BAD_PAGE, "the shared file has to be converted too: {said}");
    assert!(said.contains("the app's shared file isn't"), "{said}");
    let plain = "// converted\ncomponent Page { Text(\"x\") }\n";
    let (status, said) = compile_all(plain, "// converted\ncomponent (", &[], None);
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.starts_with("the prelude:"), "{said}");
    let (status, said) = compile_all(plain, "", &["{".into()], None);
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.starts_with("library 0:"), "{said}");
}

#[cfg(feature = "compiler")]
#[test]
fn pages_compile_with_their_prelude_and_libraries() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler");
    let libraries = vec![std::fs::read_to_string(tests.join("libraries/panel.json")).unwrap()];
    let prelude = "component Row(title) {\n    Text(title)\n}\n";
    let source =
        "title \"P\"\n\nimport panel\n\nVStack {\n    Row(title: \"Media\").onTap { panel.choose(\"media\") }\n}\n";
    assert_eq!(compile_all(source, prelude, &libraries, None), (LOOM_OK, String::new()));
    let (status, said) = compile_all(source, "", &libraries, None);
    assert_eq!(status, LOOM_BAD_PAGE, "the page needs its prelude: {said}");
    let (status, said) = compile_all(source, prelude, &[], None);
    assert_eq!(status, LOOM_BAD_PAGE, "the page needs its library: {said}");
    let (status, said) = compile_all("Text(\"x\")", "component (", &[], None);
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.starts_with("the prelude:"), "{said}");
    let (status, said) = compile_all("Text(\"x\")", "", &["{".into()], None);
    assert_eq!(status, LOOM_BAD_PAGE);
    assert!(said.starts_with("library 0:"), "{said}");
}

#[cfg(feature = "compiler")]
#[test]
fn pages_compile_on_many_threads_at_once() {
    let threads: Vec<_> = (0..16)
        .map(|k| {
            std::thread::spawn(move || {
                let old = format!("title \"T{k}\"\nstate n = {k}\nVStack {{ Text(\"\\(n)\") }}\n");
                let new = format!("// converted\ncomponent Page {{ state n = {k}\n VStack {{ Text(\"\\(n)\") }} }}\n");
                compile_all(if k % 4 == 0 { &old } else { &new }, "", &[], None)
            })
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), (LOOM_OK, String::new()));
    }
}
