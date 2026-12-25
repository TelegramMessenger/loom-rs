use std::env;
use std::fs;
use std::path::{Path, PathBuf};

mod toolchain;

use toolchain::{LIBRARIES, RENDERER, compile, compiler, experiences, project};

const SOURCES: [&str; 9] = [
    "presenter/Devices.cpp",
    "presenter/Materials.cpp",
    "reference/Reference.cpp",
    "harness/Harness.cpp",
    "harness/Host.cpp",
    "harness/Stage.cpp",
    "harness/Capture.cpp",
    "harness/Window.cpp",
    "harness/Cost.cpp",
];

fn winui(root: &Path, manifest: &Path, out: &Path) {
    let package = experiences();
    let projection = out.join("winui");
    project(&[package.join("metadata/10.0.18362.0")], &projection);

    let mut build = compiler(root, manifest);
    build
        .include(manifest.join("reference"))
        .include(manifest.join("harness"))
        .include(&projection)
        .include(package.join("include"))
        .define("WINUI3", None)
        .cargo_metadata(false);
    let sources: Vec<_> = RENDERER
        .iter()
        .map(|source| manifest.join("renderer").join(source))
        .chain(["Host.cpp", "Stage.cpp", "Island.cpp"].iter().map(|source| manifest.join("harness").join(source)))
        .collect();
    compile(&build, &sources, "loom_windows_winui");

    let target = out.ancestors().nth(3).expect("no target folder");
    let assembly = registered(&package, manifest, out, target);
    let link = |argument: String| println!("cargo::rustc-link-arg-bin=loom-island={argument}");
    link(out.join("loom_windows_winui.lib").display().to_string());
    for library in LIBRARIES {
        link(format!("{library}.lib"));
    }
    link("/MANIFEST:EMBED".to_string());
    link(format!("/MANIFESTINPUT:{}", assembly.display()));
}

fn registered(package: &Path, manifest: &Path, out: &Path, target: &Path) -> PathBuf {
    let runtime = package.join("runtimes-framework");
    for entry in fs::read_dir(runtime.join("win-x64/native")).expect("the package has no x64 binaries") {
        let from = entry.unwrap().path();
        if from.extension().is_some_and(|extension| extension == "dll") {
            let to = target.join(from.file_name().unwrap());
            let size = |path: &Path| fs::metadata(path).map(|data| data.len()).ok();
            if size(&from) != size(&to) {
                fs::copy(&from, &to).unwrap_or_else(|error| panic!("{}: {error}", to.display()));
            }
        }
    }
    let classes = fs::read_to_string(runtime.join("package.appxfragment")).expect("the package has no list of classes");
    let mut files = String::new();
    for server in classes.split("<InProcessServer>").skip(1) {
        let path =
            server.split("<Path>").nth(1).and_then(|rest| rest.split("</Path>").next()).expect("a server has no path");
        files += &format!("  <file name=\"{path}\">\n");
        for class in server.split("ActivatableClassId=\"").skip(1) {
            let name = class.split('"').next().unwrap();
            files += &format!(
                "    <activatableClass name=\"{name}\" threadingModel=\"both\" xmlns=\"urn:schemas-microsoft-com:winrt.v1\"/>\n"
            );
        }
        files += "  </file>\n";
    }
    let window = fs::read_to_string(manifest.join("harness/window.manifest")).unwrap();
    let to = out.join("island.manifest");
    fs::write(&to, window.replace("</assembly>", &(files + "</assembly>"))).unwrap();
    to
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("..");
    println!("cargo::rerun-if-changed={}", root.join("include/loom.h").display());
    for folder in ["renderer", "reference", "harness"] {
        println!("cargo::rerun-if-changed={}", manifest.join(folder).display());
    }
    for file in ["Devices.cpp", "Devices.h", "Materials.cpp", "Materials.h", "XamlFlavor.h", "loom_presenter.h"] {
        println!("cargo::rerun-if-changed={}", manifest.join("presenter").join(file).display());
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }

    let mut build = compiler(&root, &manifest);
    build.include(manifest.join("reference")).include(manifest.join("harness")).include(manifest.join("presenter"));
    let sources: Vec<_> = RENDERER
        .iter()
        .map(|source| manifest.join("renderer").join(source))
        .chain(SOURCES.iter().map(|source| manifest.join(source)))
        .collect();
    compile(&build, &sources, "loom_windows");
    for library in LIBRARIES {
        println!("cargo::rustc-link-lib={library}");
    }
    println!("cargo::rustc-link-arg-bin=loom-cost=/MANIFEST:EMBED");
    println!("cargo::rustc-link-arg-bin=loom-cost=/MANIFESTINPUT:{}", manifest.join("harness/cost.manifest").display());
    println!("cargo::rustc-link-arg-bin=loom-window=/MANIFEST:EMBED");
    println!(
        "cargo::rustc-link-arg-bin=loom-window=/MANIFESTINPUT:{}",
        manifest.join("harness/window.manifest").display()
    );

    if env::var_os("CARGO_FEATURE_WINUI").is_some() {
        winui(&root, &manifest, &PathBuf::from(env::var("OUT_DIR").unwrap()));
    }
}
