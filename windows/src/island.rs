#[cfg(windows)]
fn main() {
    use loom_engine::ffi::LoomString;

    unsafe extern "C" {
        fn loom_windows_run_island(path: LoomString, logs: bool, controls: bool, exit_after: f64) -> i32;
    }

    let mut path = None;
    let mut logs = false;
    let mut controls = false;
    let mut exit_after = 0.0;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--log" => logs = true,
            "--controls" => controls = true,
            "--exit-after" => exit_after = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
            _ => path = Some(arg),
        }
    }
    let Some(path) = path else {
        eprintln!("loom-island [--log] [--controls] [--exit-after seconds] page.loom");
        std::process::exit(2);
    };
    let text = LoomString { data: path.as_ptr().cast(), size: path.len() };
    std::process::exit(unsafe { loom_windows_run_island(text, logs, controls, exit_after) });
}

#[cfg(not(windows))]
fn main() {
    eprintln!("loom-island runs on Windows only");
    std::process::exit(2);
}
