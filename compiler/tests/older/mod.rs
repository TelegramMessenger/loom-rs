use std::fs;
use std::path::Path;

use loom_page::{Document, file};

pub fn page(folder: &str, source: &str) -> Result<Document, String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/compiler/older").join(folder);
    let is_it =
        |path: &Path| path.extension().is_some_and(|x| x == "loom") && fs::read_to_string(path).unwrap() == source;
    let text = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).find(|path| is_it(path));
    let text = text.ok_or_else(|| format!("no compiled page has this text:\n{source}"))?;
    file::read(&fs::read(text.with_extension("page")).unwrap()).map_err(|e| format!("{}: {e:?}", text.display()))
}
