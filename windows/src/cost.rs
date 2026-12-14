#[cfg(windows)]
mod run {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use loom_engine::ffi::{LOOM_VALUE_INT, LOOM_VALUE_NUMBER, LoomValue, LoomValueAs};
    use loom_windows::{
        Cost, Session, TextWay, cost_of_page, cost_of_xaml_rows, measure_texts, set_settles, set_text_way, text_cases,
        xaml_texts,
    };

    const WIDTH: f64 = 360.0;
    const HEIGHT: f64 = 640.0;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn rows(count: usize) -> String {
        format!(
            "title \"Rows\"\nVStack(spacing: 0) {{\n    for i in range({count}) key i {{\n        HStack(spacing: 8) {{\n            \
             Rect().frame(width: 40, height: 40).fill(\"#5c6bc0\").cornerRadius(20)\n            \
             Rect().frame(width: 200, height: 14).fill(\"#eeeeee\").cornerRadius(4)\n            \
             Rect().frame(width: 28, height: 18).fill(\"#1e88e5\").cornerRadius(9).border(\"#ffffff\", width: 1.5)\n        \
             }}.padding(6)\n    }}\n}}\n"
        )
    }

    fn text_rows(count: usize) -> String {
        format!(
            "title \"Rows\"\nVStack(spacing: 0) {{\n    for i in range({count}) key i {{\n        HStack(spacing: 8) {{\n            \
             Rect().frame(width: 40, height: 40).fill(\"#5c6bc0\").cornerRadius(20)\n            \
             VStack(alignment: .leading, spacing: 2) {{\n                \
             Text(\"Name \\(i)\").font(size: 15, weight: \"semibold\").lineLimit(1)\n                \
             Text(\"Message number \\(i), a line long enough to be cut at the edge\").font(size: 14).color(\"#707579\").lineLimit(1)\n            \
             }}.frame(width: 200)\n            \
             Rect().frame(width: 28, height: 18).fill(\"#1e88e5\").cornerRadius(9).border(\"#ffffff\", width: 1.5)\n        \
             }}.padding(6)\n    }}\n}}\n"
        )
    }

    fn median(values: &mut [f64]) -> f64 {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    }

    fn one(kind: &str, count: usize) -> Result<Cost, String> {
        match kind {
            "loom" => cost_of_page(&rows(count), WIDTH, HEIGHT),
            "xaml" => cost_of_xaml_rows(count as u32, false, WIDTH, HEIGHT),
            "loom-text-a" | "loom-text-b" => {
                set_text_way(if kind == "loom-text-a" { TextWay::Color } else { TextWay::Coverage });
                cost_of_page(&text_rows(count), WIDTH, HEIGHT)
            }
            "xaml-text" => cost_of_xaml_rows(count as u32, true, WIDTH, HEIGHT),
            path if path.ends_with(".loom") => {
                cost_of_page(&fs::read_to_string(path).map_err(|e| e.to_string())?, WIDTH, HEIGHT)
            }
            _ => Err(format!("no such kind: {kind}")),
        }
    }

    fn fields(cost: &Cost) -> [f64; 9] {
        [
            cost.build_seconds * 1000.0,
            cost.draw_seconds * 1000.0,
            cost.total_seconds * 1000.0,
            cost.scale,
            cost.private_bytes as f64 / 1_048_576.0,
            cost.dwm_bytes as f64 / 1_048_576.0,
            cost.gpu_bytes as f64 / 1_048_576.0,
            cost.dwm_gpu_bytes as f64 / 1_048_576.0,
            cost.objects as f64,
        ]
    }

    const NAMES: [&str; 9] =
        ["build ms", "draw ms", "frame ms", "scale", "own MB", "DWM MB", "GPU MB", "DWM GPU MB", "objects"];

    fn open(runs: usize, count: usize, kinds: &[&str]) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut results: Vec<Vec<[f64; 9]>> = vec![Vec::new(); kinds.len()];
        for _ in 0..runs {
            for (index, &kind) in kinds.iter().enumerate() {
                let output =
                    Command::new(&exe).args(["one", kind, &count.to_string()]).output().map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(&output.stdout);
                if !output.status.success() {
                    return Err(format!("{kind}: {}{}", text, String::from_utf8_lossy(&output.stderr)));
                }
                let values: Vec<f64> = text.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                let values: [f64; 9] = values.try_into().map_err(|_| format!("{kind}: {text}"))?;
                results[index].push(values);
            }
        }
        println!("{count} rows, median of {runs} fresh processes each");
        print!("{:<14}", "");
        for kind in kinds {
            print!(" {kind:>12}");
        }
        println!();
        for (field, name) in NAMES.iter().enumerate() {
            print!("{name:<14}");
            for result in &results {
                let mut values: Vec<f64> = result.iter().map(|r| r[field]).collect();
                print!(" {:>12.2}", median(&mut values));
            }
            println!();
        }
        Ok(())
    }

    fn value(text: &str) -> LoomValue {
        if let Ok(integer) = text.parse::<i64>() {
            LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer } }
        } else {
            let number = text.parse::<f64>().unwrap_or(0.0);
            LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number } }
        }
    }

    fn arguments(text: &str) -> Vec<LoomValue> {
        let inner = text.trim().trim_start_matches('[').trim_end_matches(']');
        inner.split(',').map(str::trim).filter(|s| !s.is_empty()).map(value).collect()
    }

    struct Player {
        session: Session,
        now: f64,
        apply: f64,
        updates: usize,
    }

    impl Player {
        fn update(&mut self, now: f64) -> Result<(), String> {
            self.session.update(now)?;
            self.apply += self.session.apply_seconds();
            self.updates += 1;
            loom_windows::pump();
            Ok(())
        }

        fn step(&mut self, verb: &str, rest: &str) -> Result<(), String> {
            match verb {
                "send" => {
                    let (name, args) = rest.split_once(' ').unwrap_or((rest, ""));
                    self.session.send(name, &arguments(args))?;
                }
                "size" => {
                    let (width, height) = rest.split_once(' ').ok_or("no height")?;
                    let width = width.parse().map_err(|_| "no width")?;
                    let height = height.parse().map_err(|_| "no height")?;
                    self.session.resize(width, height)?;
                }
                "time" | "wait" => {
                    let target = self.now + rest.parse::<f64>().map_err(|_| "no time")?;
                    while self.session.next() <= target {
                        let next = self.session.next();
                        self.update(next)?;
                    }
                    self.now = target;
                }
                "check" => return Ok(()),
                verb => return Err(format!("can't {verb}")),
            }
            self.update(self.now)
        }
    }

    fn scenario(name: &str) -> Result<(f64, usize, usize, usize), String> {
        let path = root().join(format!("tests/benchmarks/{name}.scenario"));
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut page = None;
        let mut size = (400.0, 800.0);
        let mut setup = Vec::new();
        let mut measured = Vec::new();
        let mut runs = 1;
        let mut measuring = false;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
            match verb {
                "page" if page.is_none() => page = Some(rest.to_string()),
                "size" if page.is_some() && setup.is_empty() && !measuring => {
                    let (w, h) = rest.split_once(' ').ok_or("no height")?;
                    size = (w.parse().map_err(|_| "no width")?, h.parse().map_err(|_| "no height")?);
                }
                "runs" => runs = rest.parse().map_err(|_| "no runs")?,
                "measure" => measuring = true,
                _ if measuring => measured.push((verb.to_string(), rest.to_string())),
                _ => setup.push((verb.to_string(), rest.to_string())),
            }
        }
        let page = page.ok_or("no page")?;
        let source = fs::read_to_string(root().join(&page)).map_err(|e| format!("{page}: {e}"))?;
        let session = Session::open(&source, size.0, size.1, 1.5)?;
        let now = loom_windows::now();
        let mut player = Player { session, now, apply: 0.0, updates: 0 };
        for (verb, rest) in &setup {
            player.step(verb, rest)?;
        }
        player.apply = 0.0;
        player.updates = 0;
        let mut events = 0;
        for _ in 0..runs {
            for (verb, rest) in &measured {
                player.step(verb, rest)?;
                events += usize::from(verb != "time" || measured.len() == 1);
            }
        }
        let visuals = player.session.visual_count();
        Ok((player.apply, player.updates, events, visuals))
    }

    fn updates() -> Result<(), String> {
        set_settles(false);
        println!(
            "{:<10} {:>8} {:>8} {:>10} {:>10} {:>8}",
            "benchmark", "events", "updates", "apply ms", "per event", "visuals"
        );
        let only = std::env::var("LOOM_COST_ONLY").ok();
        for name in ["built", "list", "reorder", "arriving", "resize", "frames"] {
            if only.as_deref().is_some_and(|o| o != name) {
                continue;
            }
            let mut totals = Vec::new();
            let mut counts = (0, 0, 0);
            for _ in 0..5 {
                let (apply, updates, events, visuals) = scenario(name)?;
                totals.push(apply * 1000.0);
                counts = (updates, events, visuals);
            }
            let total = median(&mut totals);
            println!(
                "{:<10} {:>8} {:>8} {:>10.2} {:>10.4} {:>8}",
                name,
                counts.1,
                counts.0,
                total,
                total / counts.1.max(1) as f64,
                counts.2
            );
        }
        Ok(())
    }

    fn texts(check: bool) -> Result<(), String> {
        let path = root().join("tests/text/sizes.txt");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let cases = text_cases(&source)?;
        let ours = measure_texts(&cases)?;
        let (xaml, scale) = xaml_texts(&cases)?;
        let up = |v: f64| (v * scale - 1e-6).ceil();
        let near = |v: f64| (v * scale).round();
        let mut failed = 0;
        println!("scale {scale}");
        println!(
            "{:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>5}  text",
            "width", "xaml", "height", "xaml", "baseline", "xaml", "lines"
        );
        for ((case, o), x) in cases.iter().zip(&ours).zip(&xaml) {
            let off = (up(o.width) - near(x.width)).abs() > 1.0
                || (up(o.height) - near(x.height)).abs() > 1.0
                || (near(o.baseline) - near(x.baseline)).abs() > 1.0;
            let skipped = case.truncation != 0;
            if off && !skipped {
                failed += 1;
            }
            let mark = if skipped {
                "  (ours only)"
            } else if off {
                "  OFF"
            } else {
                ""
            };
            println!(
                "{:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>5}  {}{}",
                o.width,
                x.width,
                o.height,
                x.height,
                o.baseline,
                x.baseline,
                o.lines,
                case.text.chars().take(40).collect::<String>(),
                mark
            );
        }
        if check && failed > 0 {
            return Err(format!("{failed} texts measure more than a pixel away from XAML"));
        }
        Ok(())
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let result = match args.first().map(String::as_str) {
            Some("one") => {
                let kind = args.get(1).map(String::as_str).unwrap_or("loom");
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                one(kind, count).map(|cost| {
                    let values = fields(&cost).map(|v| v.to_string());
                    println!("{}", values.join(" "));
                })
            }
            Some("open") => {
                let runs = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(7);
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                open(runs, count, &["loom", "xaml"])
            }
            Some("open-texts") => {
                let runs = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(7);
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                open(runs, count, &["loom-text-b", "loom-text-a", "xaml-text"])
            }
            Some("updates") => updates(),
            Some("texts") => texts(args.get(1).map(String::as_str) == Some("--check")),
            _ => Err(
                "loom-cost open [runs] [rows] | open-texts [runs] [rows] | updates | texts [--check] | one KIND [rows]"
                    .to_string(),
            ),
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn main() {
    run::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("loom-cost runs on Windows only");
    std::process::exit(2);
}
