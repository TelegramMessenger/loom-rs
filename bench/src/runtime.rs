use std::path::PathBuf;
use std::process::ExitCode;

use loom_bench::scenario::{libraries, script, time};

#[global_allocator]
static ALLOCATOR: loom_engine::Allocator = loom_engine::Allocator;

fn main() -> ExitCode {
    let mut rounds = 5;
    let mut only = None;
    let mut still = false;
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    while args.first().is_some_and(|a| a.starts_with("--")) && args.len() > 1 {
        if args[0] == "--still" {
            still = true;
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
        eprintln!("usage: loom-runtime-bench [--rounds n] [--only name] [--still] root scenario...");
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
        let outcome = script(&path).and_then(|s| time(&root, &libraries, &s, rounds.max(1), still).map(|t| (s, t)));
        match outcome {
            Ok((script, outcome)) => {
                let (check, work) = (outcome.check, outcome.work);
                println!("{name}\t{}\t{}\t{check}", if still { "rust-still" } else { "rust-runtime" }, outcome.median);
                println!("{name}\twork\t{}\t{}\t{}\t{}", work.described, work.measured, work.texts, work.rows);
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
