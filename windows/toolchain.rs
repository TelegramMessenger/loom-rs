use std::collections::HashSet;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

pub const RENDERER: [&str; 23] = [
    "WindowRenderer.cpp",
    "Renderer.cpp",
    "Tree.cpp",
    "Paint.cpp",
    "Brushes.cpp",
    "Ink.cpp",
    "Graphics.cpp",
    "Dump.cpp",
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
    "Effect.cpp",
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
        .include(root.join("include/views"))
        .include(windows.join("renderer"))
        .warnings(true)
        .warnings_into_errors(true);
    build
}

pub fn compile(build: &cc::Build, sources: &[PathBuf], name: &str) {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("objects").join(name);
    let dependencies = out.join("dependencies");
    fs::create_dir_all(&dependencies).unwrap();
    let tool = build.get_compiler();
    let key = format!("{:?} {:?}", tool.path(), tool.args());
    let mut stems = HashSet::new();
    let mut objects = Vec::new();
    let mut stale = Vec::new();
    for source in sources {
        let stem = source.file_stem().unwrap().to_str().unwrap();
        assert!(stems.insert(stem), "two sources of {name} are called {stem}");
        let object = out.join(format!("{stem}.o"));
        let listed = dependencies.join(format!("{}.json", source.file_name().unwrap().to_str().unwrap()));
        let same = fs::read_to_string(out.join(format!("{stem}.key"))).is_ok_and(|kept| kept == key);
        if !same || !current(&object, &listed) {
            stale.push((source, stem, object.clone()));
        }
        objects.push(object);
    }
    if !stale.is_empty() {
        let started = SystemTime::now();
        let mut compiling = build.clone();
        compiling.flag("/sourceDependencies").flag(dependencies.to_str().unwrap());
        compiling.files(stale.iter().map(|(source, _, _)| source));
        let made = compiling.compile_intermediates();
        for (_, stem, object) in &stale {
            let suffix = format!("-{stem}.o");
            let from = made.iter().find(|path| path.to_str().unwrap().ends_with(&suffix)).expect("cc made no object");
            fs::copy(from, object).unwrap();
            File::options().write(true).open(object).unwrap().set_modified(started).unwrap();
            fs::write(out.join(format!("{stem}.key")), &key).unwrap();
        }
    }
    build.clone().objects(&objects).compile(name);
}

fn current(object: &Path, listed: &Path) -> bool {
    let (Ok(made), Ok(text)) = (fs::metadata(object).and_then(|data| data.modified()), fs::read_to_string(listed))
    else {
        return false;
    };
    let Some(data) = text.find("\"Data\"").map(|at| &text[at..]) else { return false };
    let Some(includes) = data.find("\"Includes\"").map(|at| &data[at..]) else { return false };
    let Some(end) = includes.find(']') else { return false };
    let source = data.split("\"Source\"").nth(1).and_then(|rest| rest.split('"').nth(1));
    source
        .into_iter()
        .chain(includes[..end].split('"').skip(1).step_by(2).skip(1))
        .map(|path| path.replace("\\\\", "\\"))
        .all(|path| fs::metadata(&path).and_then(|data| data.modified()).is_ok_and(|changed| changed <= made))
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
    command.arg("-out").arg(to);
    let stamp = to.join("inputs.txt");
    let inputs = format!("{command:?}");
    if fs::read_to_string(&stamp).is_ok_and(|kept| kept == inputs) {
        return;
    }
    let status = command.status().expect("cppwinrt.exe did not start");
    assert!(status.success(), "cppwinrt.exe failed");
    fs::write(stamp, inputs).unwrap();
}
