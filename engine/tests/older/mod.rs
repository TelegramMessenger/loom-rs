use std::fs;
use std::path::Path;
use std::ptr;

use loom_engine::ffi::*;
use loom_engine::*;

pub fn page(source: &str) -> *mut LoomPage {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/older/engine");
    let is_it =
        |path: &Path| path.extension().is_some_and(|x| x == "loom") && fs::read_to_string(path).unwrap() == source;
    let text = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).find(|path| is_it(path));
    let text = text.unwrap_or_else(|| panic!("no compiled page has this text:\n{source}"));
    let bytes = fs::read(text.with_extension("page")).unwrap();
    let no_name = LoomString { data: ptr::null(), size: 0 };
    let mut page = ptr::null_mut();
    assert_eq!(unsafe { loom_page_load(bytes.as_ptr().cast(), bytes.len(), no_name, &mut page) }, LOOM_OK);
    page
}
