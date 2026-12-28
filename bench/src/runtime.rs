use std::path::PathBuf;
use std::process::ExitCode;

use loom_bench::scenario::{Texts, Ways, libraries, script, time};

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;

#[cfg(all(windows, feature = "directwrite"))]
mod directwrite {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;
    use std::rc::Rc;

    use loom_bench::scenario::{Measure, Script, Steps, Texts};
    use loom_engine::ffi::{LoomApp, LoomRun, LoomTextSize, views};
    use loom_page::drawing::Text;
    use loom_page::layout::TextSize;

    struct DirectWrite {
        texts: loom_windows::Texts,
        runs: RefCell<Vec<LoomRun>>,
    }

    unsafe extern "C" fn measure_text(at: *mut c_void, text: *const views::LoomText, size: *mut views::LoomTextSize) {
        let app = unsafe { &*at.cast::<LoomApp>() };
        let Some(ask) = app.measure_text else { return };
        let mut measured =
            LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
        unsafe { ask(app.context, text.cast(), &mut measured) };
        let LoomTextSize { width, height, baseline, last_baseline, lines, .. } = measured;
        unsafe { *size = views::LoomTextSize { width, height, baseline, last_baseline, lines } };
    }

    impl Measure for DirectWrite {
        fn measure(&self, text: &Text, max_width: f64) -> TextSize {
            let app = views::LoomApp {
                context: ptr::from_ref(self.texts.app()).cast_mut().cast(),
                measure_text: Some(measure_text),
                ..unsafe { std::mem::zeroed() }
            };
            unsafe { loom_engine::measure_text(&app, &mut self.runs.borrow_mut(), text, max_width) }
        }

        fn forget(&self, layout: u64) {
            let app = self.texts.app();
            if let Some(forget) = app.forget_text {
                unsafe { forget(app.context, layout) };
            }
        }
    }

    pub fn open() -> Result<Texts, String> {
        Ok(Some(Rc::new(DirectWrite { texts: loom_windows::Texts::open()?, runs: RefCell::new(Vec::new()) })))
    }

    pub fn draw(name: &str, root: &Path, script: &Script, rounds: usize, emoji: Option<&Path>) -> Result<(), String> {
        let drawn = loom_bench::drawn::draw(root, script, rounds, emoji)?;
        let line = |part: &str, s: Steps| println!("{name}\t{part}\t{}\t{}\t{}\t{}", s.median, s.most, s.longest, s.at);
        line("engine", drawn.engine);
        line("apply", drawn.apply);
        line("commit", drawn.commit);
        line("together", drawn.together);
        let [engine, apply, commit] = drawn.opened.map(|s| (s * 1e9) as u64);
        println!("{name}\tfirst\t{engine}\t{apply}\t{commit}");
        println!("{name}\tvisuals\t{}\t{}", drawn.visuals, drawn.surfaces);
        Ok(())
    }
}

#[cfg(not(all(windows, feature = "directwrite")))]
mod directwrite {
    use std::path::Path;

    use loom_bench::scenario::{Script, Texts};

    pub fn open() -> Result<Texts, String> {
        Err("built without the directwrite feature".into())
    }

    pub fn draw(_: &str, _: &Path, _: &Script, _: usize, _: Option<&Path>) -> Result<(), String> {
        Err("built without the directwrite feature".into())
    }
}

fn main() -> ExitCode {
    let mut rounds = 5;
    let mut only = None;
    let mut ways = Ways::default();
    let mut drawn = false;
    let mut emoji = None;
    let mut texts: Texts = None;
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    while args.first().is_some_and(|a| a.starts_with("--")) && args.len() > 1 {
        if matches!(&*args[0], "--still" | "--reader" | "--steps" | "--written" | "--right-to-left") {
            ways.still |= args[0] == "--still";
            ways.reader |= args[0] == "--reader";
            ways.stepped |= args[0] == "--steps";
            ways.written |= args[0] == "--written";
            ways.right_to_left |= args[0] == "--right-to-left";
            args.remove(0);
            continue;
        }
        if args[0] == "--emoji" && args.len() > 1 {
            emoji = Some(PathBuf::from(args.remove(1)));
            args.remove(0);
            continue;
        }
        if args[0] == "--drawn" {
            drawn = true;
            args.remove(0);
            continue;
        }
        if args[0] == "--directwrite" {
            match directwrite::open() {
                Ok(opened) => texts = opened,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            }
            args.remove(0);
            continue;
        }
        match args[0].as_str() {
            "--rounds" => rounds = args[1].parse().unwrap_or(rounds),
            "--only" => only = Some(args[1].clone()),
            _ => break,
        }
        args.drain(..2);
    }
    let Some((root, paths)) = args.split_first() else {
        eprintln!(
            "usage: loom-runtime-bench [--rounds n] [--only name] [--still] [--reader] [--steps] [--written] [--right-to-left] [--directwrite] [--drawn] [--emoji FONT] root scenario..."
        );
        return ExitCode::from(2);
    };
    let root = PathBuf::from(root);
    let libraries = match libraries(&root) {
        Ok(libraries) => libraries,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut status = ExitCode::SUCCESS;
    for path in paths.iter().map(PathBuf::from) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if only.as_ref().is_some_and(|o| *o != name) {
            continue;
        }
        if drawn {
            if let Err(error) =
                script(&path).and_then(|s| directwrite::draw(&name, &root, &s, rounds.max(1), emoji.as_deref()))
            {
                eprintln!("{name}: {error}");
                status = ExitCode::FAILURE;
            }
            continue;
        }
        let outcome =
            script(&path).and_then(|s| time(&root, &libraries, &s, rounds.max(1), ways, texts.clone()).map(|t| (s, t)));
        match outcome {
            Ok((script, outcome)) => {
                let (check, work) = (outcome.check, outcome.work);
                println!(
                    "{name}\t{}\t{}\t{check}",
                    match (ways.still, texts.is_some()) {
                        _ if ways.reader => "rust-reader",
                        (true, _) => "rust-still",
                        (false, true) => "rust-directwrite",
                        (false, false) => "rust-runtime",
                    },
                    outcome.median
                );
                println!(
                    "{name}\twork\t{}\t{}\t{}\t{}\t{}",
                    work.described, work.measured, work.texts, work.rows, work.read
                );
                if ways.stepped {
                    let steps = outcome.steps;
                    println!("{name}\tsteps\t{}\t{}\t{}\t{}", steps.median, steps.most, steps.longest, steps.at);
                }
                if script.check.as_ref().is_some_and(|c| *c != check) {
                    println!("{name}: RESULTS DIFFER, {check} instead of {}", script.check.unwrap_or_default());
                    status = ExitCode::FAILURE;
                }
            }
            Err(error) => {
                eprintln!("{name}: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}
