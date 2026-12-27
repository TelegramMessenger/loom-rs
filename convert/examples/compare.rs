#[path = "../tests/picture/mod.rs"]
mod picture;

use loom_convert::app::App;
use picture::{Outcome, Pages, script::Script};

fn main() {
    let (mut shared, mut base, mut manifests, mut scripts, mut names) =
        (None, String::new(), Vec::new(), Vec::new(), Vec::new());
    let mut finished = None;
    let mut app: Option<App> = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut next = || arguments.next().unwrap_or_default();
        match argument.as_str() {
            "--shared" => shared = Some(next()),
            "--base" => base = next(),
            "--library" => manifests.push(std::fs::read_to_string(next()).unwrap()),
            "--app" => {
                for file in std::fs::read_dir(next()).unwrap() {
                    let code = std::fs::read(file.unwrap().path()).unwrap();
                    app.get_or_insert_default().read(&String::from_utf8_lossy(&code));
                }
            }
            "--finished" => finished = Some(next()),
            "--script" => scripts.push(next()),
            _ => names.push(argument),
        }
    }
    names.extend(shared.clone());
    let read = |name: String| (name.clone(), std::fs::read_to_string(format!("{base}{name}")).unwrap());
    let mut pages = Pages::new(names.iter().cloned().map(read).collect(), shared.as_deref(), &manifests, app);
    for name in finished.iter().flat_map(|_| &names) {
        if let Ok(text) = std::fs::read_to_string(format!("{}/{name}", finished.as_deref().unwrap_or_default())) {
            pages.finish(name, text);
        }
    }
    std::panic::set_hook(Box::new(|_| {}));
    let mut counts = [0; 5];
    let mut show = |name: &str, outcome: Outcome| {
        let (at, what) = match outcome {
            Outcome::Same => (0, "SAME".into()),
            Outcome::NotOld(why) => (1, format!("NOT OLD {why}")),
            Outcome::NotNew(why) => (2, format!("NOT NEW {}", why.lines().next().unwrap_or_default())),
            Outcome::Stopped(why) => (3, format!("STOPPED {why}")),
            Outcome::Differs(why) => (4, format!("DIFFERS {why}")),
        };
        counts[at] += 1;
        println!("{name}: {what}");
    };
    if scripts.is_empty() {
        for name in pages.names() {
            show(name, pages.compare(name, None));
        }
    }
    for name in &scripts {
        match Script::read(&std::fs::read_to_string(name).unwrap()) {
            Some(script) => show(name, pages.compare(&script.page, Some(&script))),
            None => println!("{name}: a line that this can't play"),
        }
    }
    println!(
        "same {}, not old {}, not new {}, stopped {}, differ {}",
        counts[0], counts[1], counts[2], counts[3], counts[4]
    );
}
