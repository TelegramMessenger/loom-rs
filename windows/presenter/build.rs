use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::file;

#[path = "../toolchain.rs"]
mod toolchain;

use toolchain::{LIBRARIES, RENDERER, compiler, experiences, packages, project};

const WINUI: &str = "microsoft.windowsappsdk.winui/2.7.0";
const RESOURCES: &str =
    "microsoft.windowsappsdk.foundation/2.7.0/metadata/Microsoft.Windows.ApplicationModel.Resources.winmd";
const WEBVIEW: &str = "microsoft.web.webview2/1.0.4129.50";

const SOURCES: [&str; 13] = [
    "Element.cpp",
    "ContextPart.cpp",
    "WindowPart.cpp",
    "Presenter.cpp",
    "Surroundings.cpp",
    "Places.cpp",
    "Overlay.cpp",
    "Contents.cpp",
    "Fields.cpp",
    "Devices.cpp",
    "Choices.cpp",
    "Speech.cpp",
    "Materials.cpp",
];

const EXPORTS: [&str; 24] = [
    "loom_presenter_error",
    "loom_presenter_fonts",
    "loom_presenter_window_create",
    "loom_presenter_window_free",
    "loom_presenter_graphics",
    "loom_presenter_begin",
    "loom_presenter_ready",
    "loom_presenter_state",
    "loom_presenter_later",
    "loom_presenter_create",
    "loom_presenter_open",
    "loom_presenter_environment",
    "loom_presenter_materials",
    "loom_presenter_surroundings",
    "loom_presenter_window_theme",
    "loom_presenter_window_values",
    "loom_presenter_refresh",
    "loom_presenter_scroll",
    "loom_presenter_scrolled",
    "loom_presenter_scroll_to",
    "loom_presenter_close",
    "loom_presenter_spoken",
    "loom_presenter_pretend_pointer",
    "loom_presenter_choosing",
];

fn page(source: &Path, output: &Path) {
    let text = fs::read_to_string(source).unwrap();
    let libraries = Libraries::standard();
    let options = Options {
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: Some("Choices.loom"),
        lints: true,
        pixels: false,
    };
    let compiled = compile(&text, &options).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    assert!(compiled.warnings.is_empty(), "{}: {:?}", source.display(), compiled.warnings);
    fs::write(output, file::write(&compiled.document)).unwrap();
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let windows = manifest.join("..");
    let root = windows.join("..");
    for path in [root.join("include/loom.h"), windows.join("renderer"), windows.join("toolchain.rs"), manifest.clone()]
    {
        println!("cargo::rerun-if-changed={}", path.display());
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    page(&manifest.join("Choices.loom"), &PathBuf::from(env::var("OUT_DIR").unwrap()).join("Choices.loomp"));

    if env::var_os("CARGO_FEATURE_WINUI").is_none() {
        return;
    }

    let package = experiences();
    let projection = PathBuf::from(env::var("OUT_DIR").unwrap()).join("projection");
    project(
        &[
            package.join("metadata/10.0.18362.0"),
            packages().join(WINUI).join("metadata"),
            packages().join(RESOURCES),
            packages().join(WEBVIEW).join("lib/Microsoft.Web.WebView2.Core.winmd"),
        ],
        &projection,
    );

    let mut build = compiler(&root, &windows);
    build.include(&manifest).include(&projection).include(package.join("include")).define("WINUI3", None);
    let sources: Vec<_> = RENDERER
        .iter()
        .map(|source| windows.join("renderer").join(source))
        .chain(SOURCES.iter().map(|source| manifest.join(source)))
        .collect();
    toolchain::compile(&build, &sources, "loom_presenter_native");
    for library in LIBRARIES {
        println!("cargo::rustc-link-lib={library}");
    }
    for name in EXPORTS {
        println!("cargo::rustc-link-arg-cdylib=/EXPORT:{name}");
    }
}
