use std::path::PathBuf;
use std::process::ExitCode;

use loom_bench::{Engine, RegisterMachine, StackMachine, folder, load};

fn main() -> ExitCode {
    let mut rounds = 10;
    let mut only = None;
    let mut engine_only = None;
    let mut path = folder();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--rounds" => rounds = args.next().and_then(|n| n.parse().ok()).unwrap_or(rounds),
            "--only" => only = args.next(),
            "--engine" => engine_only = args.next(),
            "--folder" => path = args.next().map(PathBuf::from).unwrap_or(path),
            _ => {
                eprintln!("usage: loom-bench [--rounds n] [--only name] [--engine name] [--folder path]");
                return ExitCode::from(2);
            }
        }
    }
    let benchmarks = match load(&path) {
        Ok(benchmarks) => benchmarks,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut engines: [Box<dyn Engine>; 2] = [Box::new(StackMachine::default()), Box::new(RegisterMachine::default())];
    for benchmark in benchmarks.iter().filter(|b| only.as_deref().is_none_or(|o| o == b.name)) {
        for engine in engines.iter_mut().filter(|e| engine_only.as_deref().is_none_or(|o| o == e.name())) {
            let outcome = benchmark.run(engine.as_mut(), rounds);
            let median = outcome.nanoseconds.get(outcome.nanoseconds.len() / 2).copied().unwrap_or(0);
            println!("{}\t{}\t{}\t{}", benchmark.name, engine.name(), median, outcome.check);
        }
    }
    ExitCode::SUCCESS
}
