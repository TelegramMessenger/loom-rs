use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCES: [&str; 20] = [
    "renderer/Renderer.cpp",
    "renderer/Text.cpp",
    "renderer/Play.cpp",
    "renderer/Clock.cpp",
    "renderer/Motion.cpp",
    "renderer/Content.cpp",
    "renderer/Scroll.cpp",
    "renderer/Bar.cpp",
    "renderer/Pointer.cpp",
    "renderer/Keyboard.cpp",
    "renderer/Ring.cpp",
    "renderer/Box.cpp",
    "renderer/Style.cpp",
    "reference/Reference.cpp",
    "harness/Harness.cpp",
    "harness/Host.cpp",
    "harness/Stage.cpp",
    "harness/Capture.cpp",
    "harness/Window.cpp",
    "harness/Cost.cpp",
];

const LIBRARIES: [&str; 15] = [
    "windowsapp",
    "dwrite",
    "d3d11",
    "d3d12",
    "dxgi",
    "d2d1",
    "dxguid",
    "windowscodecs",
    "CoreMessaging",
    "user32",
    "comctl32",
    "ole32",
    "ntdll",
    "dwmapi",
    "pdh",
];

const WINUI_PACKAGE: &str = "microsoft.windowsappsdk.interactiveexperiences/2.7.0";

fn compiler(root: &Path, manifest: &Path) -> cc::Build {
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++20")
        .flag("/EHsc")
        .flag("/permissive-")
        .flag("/bigobj")
        .flag("/utf-8")
        .define("WINRT_LEAN_AND_MEAN", None)
        .define("NOMINMAX", None)
        .define("WIN32_LEAN_AND_MEAN", None)
        .define("UNICODE", None)
        .define("_UNICODE", None)
        .include(root.join("include"))
        .include(manifest.join("renderer"))
        .include(manifest.join("reference"))
        .include(manifest.join("harness"))
        .warnings(true)
        .warnings_into_errors(true);
    build
}

fn sdk() -> (PathBuf, String) {
    let root = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10"));
    let version = fs::read_dir(root.join("bin"))
        .expect("the Windows SDK is not installed")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("10.") && root.join("bin").join(name).join(r"x64\cppwinrt.exe").exists())
        .max()
        .expect("no Windows SDK has cppwinrt.exe");
    (root, version)
}

fn winui(root: &Path, manifest: &Path, out: &Path) {
    let package = env::var_os("LOOM_WINAPPSDK").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("USERPROFILE").expect("USERPROFILE is not set"))
            .join(".nuget/packages")
            .join(WINUI_PACKAGE)
    });
    let metadata = package.join("metadata/10.0.18362.0");
    assert!(
        metadata.exists(),
        "{} is missing: set LOOM_WINAPPSDK to the InteractiveExperiences package",
        metadata.display()
    );
    println!("cargo::rerun-if-env-changed=LOOM_WINAPPSDK");

    let (sdk, version) = sdk();
    let projection = out.join("winui");
    let status = Command::new(sdk.join("bin").join(&version).join(r"x64\cppwinrt.exe"))
        .arg("-in")
        .arg(&version)
        .arg("-in")
        .arg(&metadata)
        .arg("-out")
        .arg(&projection)
        .status()
        .expect("cppwinrt.exe did not start");
    assert!(status.success(), "cppwinrt.exe failed");

    compiler(root, manifest)
        .include(&projection)
        .include(package.join("include"))
        .define("WINUI3", None)
        .file(manifest.join("renderer/Renderer.cpp"))
        .file(manifest.join("renderer/Play.cpp"))
        .file(manifest.join("renderer/Clock.cpp"))
        .file(manifest.join("renderer/Motion.cpp"))
        .file(manifest.join("renderer/Box.cpp"))
        .file(manifest.join("renderer/Style.cpp"))
        .file(manifest.join("renderer/Content.cpp"))
        .file(manifest.join("renderer/Scroll.cpp"))
        .file(manifest.join("renderer/Bar.cpp"))
        .file(manifest.join("renderer/Pointer.cpp"))
        .file(manifest.join("renderer/Keyboard.cpp"))
        .file(manifest.join("renderer/Ring.cpp"))
        .file(manifest.join("renderer/Text.cpp"))
        .file(manifest.join("harness/Host.cpp"))
        .file(manifest.join("harness/Stage.cpp"))
        .file(manifest.join("harness/Island.cpp"))
        .cargo_metadata(false)
        .compile("loom_windows_winui");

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
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }

    let mut build = compiler(&root, &manifest);
    for source in SOURCES {
        build.file(manifest.join(source));
    }
    build.compile("loom_windows");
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
