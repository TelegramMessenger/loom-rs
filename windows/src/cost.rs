#[cfg(windows)]
mod run {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use std::time::Instant;

    use loom_engine::ffi::{
        LOOM_POINTER_MOUSE, LOOM_POINTER_MOVE, LOOM_VALUE_INT, LOOM_VALUE_NUMBER, LoomFont, LoomPoint, LoomPointer,
        LoomRect, LoomRun, LoomString, LoomText, LoomTextSize, LoomValue, LoomValueAs,
    };
    use loom_windows::{
        Cost, KeyPress, Moving, Push, Pushes, ScrollCost, Session, TextWay, Texts, cost_of_moving, cost_of_page,
        cost_of_xaml_list, cost_of_xaml_rows, measure_texts, refresh_period, set_settles, set_text_way, text_cases,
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

    fn list(count: usize) -> String {
        let rows =
            text_rows(count).replace("VStack(spacing: 0) {\n    for", "ScrollView {\n    List(spacing: 0) {\n    for");
        rows + "}\n"
    }

    fn movable(count: usize) -> String {
        list(count)
            .replacen("title \"Rows\"\n", &format!("title \"Rows\"\nstate rows = range({count})\n"), 1)
            .replacen(&format!("for i in range({count}) key i {{"), "for i in rows key i {", 1)
            .replacen("}.padding(6)\n    }\n", "}.padding(6)\n    }.onMove { rows.move(from: from, to: to) }\n", 1)
    }

    fn glided(way: &str, count: usize, seconds: f64) -> Result<(Cost, ScrollCost), String> {
        let speed = 1500.0 * (63.0f64 / 64.0).powi(2);
        let moving = match way {
            "glide" => Moving::Held(HEIGHT - 1.0),
            "fling" => Moving::Fling(speed),
            "scroll" => Moving::Glide(speed),
            _ => return Err(format!("no such way: {way}")),
        };
        cost_of_moving(&movable(count), WIDTH, HEIGHT, moving, seconds)
    }

    fn autoscroll(runs: usize, count: usize) -> Result<(), String> {
        let names = ["moved pt", "thread ms/s", "process ms/s", "dwm ms/s", "slowest ms", "updates", "us/update"];
        let mut results = [Vec::new(), Vec::new(), Vec::new()];
        for _ in 0..runs {
            for (way, result) in ["glide", "scroll", "fling"].into_iter().zip(&mut results) {
                result.push(sample::<7>(&["autoscroll-one", way, &count.to_string()])?);
            }
        }
        println!("{count} rows, 2 s at {:.0} Hz, median of {runs} fresh processes each", 1.0 / refresh_period());
        println!("{:<14} {:>12} {:>12} {:>12}", "", "held row", "same speed", "fling");
        for (field, name) in names.iter().enumerate() {
            let [glide, scroll, fling] =
                results.each_ref().map(|r| median(&mut r.iter().map(|r| r[field]).collect::<Vec<_>>()));
            println!("{name:<14} {glide:>12.2} {scroll:>12.2} {fling:>12.2}");
        }
        Ok(())
    }

    fn scrolled(kind: &str, count: usize, rate: f64) -> Result<(Cost, ScrollCost), String> {
        const NOTCH: f64 = 0.15 * HEIGHT;
        let pushes = Pushes { count: (4.0 * rate) as u32, gap: 1.0 / rate, seconds: 5.0 };
        match kind {
            "loom" => cost_of_page(&list(count), WIDTH, HEIGHT, pushes),
            "list" => cost_of_xaml_list(count as u32, WIDTH, HEIGHT, NOTCH, pushes),
            _ => Err(format!("no such kind: {kind}")),
        }
    }

    fn scroll_fields((cost, scrolled): &(Cost, ScrollCost)) -> [f64; 13] {
        [
            scrolled.at,
            scrolled.thread_seconds * 1000.0 / scrolled.seconds,
            scrolled.process_seconds * 1000.0 / scrolled.seconds,
            scrolled.dwm_seconds * 1000.0 / scrolled.seconds,
            scrolled.slowest * 1000.0,
            scrolled.updates as f64,
            (cost.build_seconds + cost.draw_seconds) * 1000.0,
            cost.total_seconds * 1000.0,
            cost.private_bytes as f64 / 1_048_576.0,
            cost.gpu_bytes as f64 / 1_048_576.0,
            cost.dwm_bytes as f64 / 1_048_576.0,
            cost.dwm_gpu_bytes as f64 / 1_048_576.0,
            cost.objects as f64,
        ]
    }

    const SCROLL_NAMES: [&str; 13] = [
        "went",
        "UI ms/s",
        "process ms/s",
        "DWM ms/s",
        "slowest ms",
        "updates",
        "open ms",
        "frame ms",
        "own MB",
        "GPU MB",
        "DWM MB",
        "DWM GPU MB",
        "objects",
    ];

    fn sample<const N: usize>(args: &[&str]) -> Result<[f64; N], String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let output = Command::new(&exe).args(args).output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() {
            return Err(format!("{args:?}: {}{}", text, String::from_utf8_lossy(&output.stderr)));
        }
        let values: Vec<f64> = text.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        values.try_into().map_err(|_| format!("{args:?}: {text}"))
    }

    fn scroll(runs: usize, count: usize) -> Result<(), String> {
        for rate in ["4", "20"] {
            let mut results = [Vec::new(), Vec::new()];
            for _ in 0..runs {
                for (kind, result) in ["loom", "list"].into_iter().zip(&mut results) {
                    result.push(sample::<13>(&["scroll-one", kind, &count.to_string(), rate])?);
                }
            }
            println!("{count} rows, {rate} notches a second, median of {runs} fresh processes each");
            println!("{:<14} {:>12} {:>12}", "", "loom", "ListView");
            for (field, name) in SCROLL_NAMES.iter().enumerate() {
                let [loom, list] =
                    results.each_ref().map(|r| median(&mut r.iter().map(|r| r[field]).collect::<Vec<_>>()));
                println!("{name:<14} {loom:>12.2} {list:>12.2}");
            }
        }
        Ok(())
    }

    fn input(count: usize) -> Result<(), String> {
        set_settles(false);
        let source = list(count).replace(
            ".padding(6)",
            ".padding(6).background(\"#ffffff\").hoverColor(\"#eeeeee\").onTap { emit(\"row\", i) }",
        );
        let mut session = Session::open(&source, WIDTH, HEIGHT, 1.5)?;
        let mut times = Vec::new();
        for i in 0..1000u32 {
            let time = loom_windows::now();
            let at = LoomPoint { x: 40.0 + f64::from(i % 300), y: f64::from(i * 7 % 630) + 3.0 };
            let start = Instant::now();
            session.point(&LoomPointer {
                kind: LOOM_POINTER_MOUSE,
                action: LOOM_POINTER_MOVE,
                position: at,
                time,
                ..unsafe { std::mem::zeroed() }
            })?;
            session.update(time)?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            loom_windows::pump();
        }
        report("the mouse over rows", &mut times);
        let mut times = Vec::new();
        session.keyboard(true, loom_windows::now())?;
        for step in 0..count + 1 {
            let time = loom_windows::now();
            let (key, scan) = if step == 0 { (0x09, 0x0f) } else { (0x28, 0x50) };
            let start = Instant::now();
            session.key(&KeyPress {
                key,
                scan,
                extended: step > 0,
                down: true,
                repeats: step > 1,
                modifiers: 0,
                time,
            })?;
            session.update(time)?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            loom_windows::pump();
        }
        report("Down held through rows", &mut times);
        Ok(())
    }

    fn report(name: &str, times: &mut [f64]) {
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        println!("{name}: median {:.3} ms, 95% {:.3} ms, slowest {:.3} ms", at(0.5), at(0.95), at(1.0));
    }

    fn busy(count: usize) -> Result<(), String> {
        set_settles(false);
        println!("{:>8} {:>8} {:>10} {:>8}", "points/s", "busy ms", "ready left", "items");
        for velocity in [2_000.0, 4_000.0, 8_000.0, 15_000.0] {
            for busy in [0.0, 0.016, 0.05, 0.1, 0.2, 0.5] {
                let mut session = Session::open(&list(count), WIDTH, HEIGHT, 1.5)?;
                let index = session.scroll_index(0).ok_or("no list")?;
                let moved = session.scroll_busy(index, Push::Fling(velocity), 1, 0.0, 4.0, busy)?;
                println!("{velocity:>8} {:>8} {:>10.0} {:>8}", busy * 1000.0, moved.room, moved.items);
            }
        }
        Ok(())
    }

    fn median(values: &mut [f64]) -> f64 {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    }

    fn one(kind: &str, count: usize) -> Result<Cost, String> {
        match kind {
            "loom" => cost_of_page(&rows(count), WIDTH, HEIGHT, Pushes::default()).map(|c| c.0),
            "xaml" => cost_of_xaml_rows(count as u32, false, WIDTH, HEIGHT),
            "loom-text-a" | "loom-text-b" => {
                set_text_way(if kind == "loom-text-a" { TextWay::Color } else { TextWay::Coverage });
                cost_of_page(&text_rows(count), WIDTH, HEIGHT, Pushes::default()).map(|c| c.0)
            }
            "xaml-text" => cost_of_xaml_rows(count as u32, true, WIDTH, HEIGHT),
            path if path.ends_with(".loom") => {
                let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
                cost_of_page(&source, WIDTH, HEIGHT, Pushes::default()).map(|c| c.0)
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
        let mut cases = text_cases(&source)?;
        let (xaml, scale, text_scale) = xaml_texts(&cases)?;
        for case in &mut cases {
            case.text_scale = text_scale;
        }
        let ours = measure_texts(&cases)?;
        let up = |v: f64| (v * scale - 1e-6).ceil();
        let near = |v: f64| (v * scale).round();
        let mut failed = 0;
        println!("scale {scale}, text {text_scale}");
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

    fn string(s: &str) -> LoomString {
        LoomString { data: s.as_ptr().cast(), size: s.len() }
    }

    const MESSAGES: [&str; 10] = [
        "ok",
        "On my way, five minutes",
        "Did you see the new build? It opens twice as fast.",
        "Привет! Встречаемся завтра в семь, как договаривались, у главного входа.",
        "Sounds good 👍",
        "I moved the meeting to Thursday, because half of the team is away tomorrow. Tell me if that is a problem.",
        "First line\nSecond line, which is longer than the first\nThird",
        "مرحبا، هل يمكنك إرسال الملف الجديد عندما تصل إلى المكتب؟ شكرا لك",
        "The quick brown fox jumps over the lazy dog, and then it runs back across the field to where it started, \
         so that it can jump over the dog once more. Nobody quite knows why it keeps doing this.",
        "See you there!",
    ];

    fn measuring(count: u64) -> Result<(), String> {
        let line = "Alice Johnson";
        let paragraph = "The quick brown fox jumps over the lazy dog, and then it runs back across the field to where it \
                         started, so that it can jump over the dog once more. Nobody quite knows why it keeps doing this, \
                         but the dog doesn't seem to mind, and the afternoon is long.";
        let texts = Texts::open()?;
        let app = texts.app();
        let measure = app.measure_text.ok_or("no measure_text")?;
        let forget = app.forget_text.ok_or("no forget_text")?;
        println!("| Text | A new text | The same text again |");
        println!("| --- | ---: | ---: |");
        for (name, contents, width, max_lines) in [
            ("One line", &[line][..], f64::INFINITY, 0),
            ("A paragraph, 300 points wide", &[paragraph], 300.0, 0),
            ("The messages of a chat, 300 points wide", &MESSAGES, 300.0, 0),
            ("The same, cut after two lines", &MESSAGES, 300.0, 2),
        ] {
            let runs: Vec<LoomRun> = contents
                .iter()
                .map(|content| LoomRun {
                    text: string(content),
                    image: string(""),
                    image_size: LoomPoint { x: 0.0, y: 0.0 },
                    font: LoomFont { family: string(""), size: 15.0, weight: 400, flags: 0 },
                    color: 0xff000000,
                    flags: 0,
                })
                .collect();
            let mut text = LoomText {
                layout: 0,
                max_width: width,
                runs: runs.as_ptr(),
                run_count: 1,
                align: 0,
                truncation: 0,
                max_lines,
                line_height: 0.0,
                bounds: LoomRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
                right_to_left: false,
                text_scale: 1.0,
                language: LoomString { data: "".as_ptr().cast(), size: 0 },
            };
            let mut size =
                LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
            let mut fresh = Vec::new();
            let mut again = Vec::new();
            for round in 0..7 {
                let start = Instant::now();
                for i in 0..count {
                    text.layout = 1 + i;
                    text.runs = &runs[i as usize % runs.len()];
                    unsafe { measure(app.context, &text, &mut size) };
                }
                fresh.push(start.elapsed().as_secs_f64() / count as f64);
                text.layout = 1;
                text.runs = &runs[0];
                let start = Instant::now();
                for _ in 0..count {
                    unsafe { measure(app.context, &text, &mut size) };
                }
                again.push(start.elapsed().as_secs_f64() / count as f64);
                for i in 0..count {
                    unsafe { forget(app.context, 1 + i) };
                }
                if round == 0 {
                    fresh.clear();
                    again.clear();
                }
            }
            fresh.sort_by(f64::total_cmp);
            again.sort_by(f64::total_cmp);
            println!("| {name} | {:.1} µs | {:.2} µs |", fresh[fresh.len() / 2] * 1e6, again[again.len() / 2] * 1e6);
        }
        if texts.kept() != 0 {
            return Err(format!("{} layouts kept after they were all forgotten", texts.kept()));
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
            Some("scroll") => {
                let runs = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(7);
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                scroll(runs, count)
            }
            Some("scroll-one") => {
                let kind = args.get(1).map(String::as_str).unwrap_or("loom");
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                let rate = args.get(3).and_then(|r| r.parse().ok()).unwrap_or(4.0);
                scrolled(kind, count, rate).map(|cost| println!("{}", scroll_fields(&cost).map(|v| v.to_string()).join(" ")))
            }
            Some("autoscroll") => {
                let runs = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(7);
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                autoscroll(runs, count)
            }
            Some("autoscroll-one") => {
                let way = args.get(1).map(String::as_str).unwrap_or("glide");
                let count = args.get(2).and_then(|c| c.parse().ok()).unwrap_or(1000);
                glided(way, count, 2.0).map(|(_, s)| {
                    let per = |v: f64| v * 1000.0 / s.seconds;
                    let fields = [
                        s.at,
                        per(s.thread_seconds),
                        per(s.process_seconds),
                        per(s.dwm_seconds),
                        s.slowest * 1000.0,
                        s.updates as f64,
                        s.thread_seconds * 1e6 / s.updates.max(1) as f64,
                    ];
                    println!("{}", fields.map(|v| v.to_string()).join(" "));
                })
            }
            Some("input") => input(args.get(1).and_then(|c| c.parse().ok()).unwrap_or(1000)),
            Some("busy") => busy(args.get(1).and_then(|c| c.parse().ok()).unwrap_or(1000)),
            Some("updates") => updates(),
            Some("texts") => texts(args.get(1).map(String::as_str) == Some("--check")),
            Some("measuring") => measuring(args.get(1).and_then(|c| c.parse().ok()).unwrap_or(2000)),
            _ => Err(
                "loom-cost open [runs] [rows] | open-texts [runs] [rows] | scroll [runs] [rows] | autoscroll [runs] [rows] | input [rows] | busy [rows] | updates | texts [--check] | measuring [count] | one KIND [rows]"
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
