use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const RENDERER: [&str; 15] = [
    "Renderer.cpp",
    "Text.cpp",
    "Play.cpp",
    "Clock.cpp",
    "Motion.cpp",
    "Content.cpp",
    "Scroll.cpp",
    "Bar.cpp",
    "Controls.cpp",
    "Pointer.cpp",
    "Keyboard.cpp",
    "Ring.cpp",
    "Box.cpp",
    "Style.cpp",
    "Dust.cpp",
];

pub const LIBRARIES: [&str; 15] = [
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

pub const EXPERIENCES: &str = "microsoft.windowsappsdk.interactiveexperiences/2.7.0";

pub fn compiler(root: &Path, windows: &Path) -> cc::Build {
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
        .include(windows.join("renderer"))
        .warnings(true)
        .warnings_into_errors(true);
    build
}

pub fn sdk() -> (PathBuf, String) {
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

pub fn packages() -> PathBuf {
    env::var_os("NUGET_PACKAGES").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("USERPROFILE").expect("USERPROFILE is not set")).join(".nuget/packages")
    })
}

pub fn experiences() -> PathBuf {
    println!("cargo::rerun-if-env-changed=LOOM_WINAPPSDK");
    let package = env::var_os("LOOM_WINAPPSDK").map(PathBuf::from).unwrap_or_else(|| packages().join(EXPERIENCES));
    assert!(
        package.exists(),
        "{} is missing: set LOOM_WINAPPSDK to the InteractiveExperiences package",
        package.display()
    );
    package
}

pub fn project(metadata: &[PathBuf], to: &Path) {
    let (sdk, version) = sdk();
    let mut command = Command::new(sdk.join("bin").join(&version).join(r"x64\cppwinrt.exe"));
    command.arg("-in").arg(&version);
    for one in metadata {
        assert!(one.exists(), "{} is missing", one.display());
        command.arg("-in").arg(one);
    }
    let status = command.arg("-out").arg(to).status().expect("cppwinrt.exe did not start");
    assert!(status.success(), "cppwinrt.exe failed");
}
