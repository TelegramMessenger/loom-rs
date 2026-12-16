#[cfg(windows)]
fn main() {
    let mut path = None;
    let mut saved = false;
    let mut controls = false;
    let mut exit_after = 0.0;
    let mut capture = String::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--saved" => saved = true,
            "--controls" => controls = true,
            "--exit-after" => exit_after = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
            "--capture" => capture = args.next().unwrap_or_default(),
            _ => path = Some(arg),
        }
    }
    let Some(path) = path else {
        eprintln!(
            "loom-window [--saved] [--controls] [--exit-after seconds] [--capture picture.png] page.loom|saved.json"
        );
        std::process::exit(2);
    };
    std::process::exit(loom_windows::run(&path, saved, controls, exit_after, &capture));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("loom-window runs on Windows only");
    std::process::exit(2);
}
