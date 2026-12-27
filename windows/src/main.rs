#[cfg(windows)]
fn main() {
    let mut path = None;
    let mut controls = false;
    let mut exit_after = 0.0;
    let mut capture = String::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--controls" => controls = true,
            "--exit-after" => exit_after = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
            "--capture" => capture = args.next().unwrap_or_default(),
            _ => path = Some(arg),
        }
    }
    let Some(path) = path else {
        eprintln!("loom-window [--controls] [--exit-after seconds] [--capture picture.png] page.loom");
        std::process::exit(2);
    };
    std::process::exit(loom_windows::run(&path, controls, exit_after, &capture));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("loom-window runs on Windows only");
    std::process::exit(2);
}
