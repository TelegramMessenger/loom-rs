use std::time::Instant;

use loom_compiler::next::Options;
use loom_compiler::next::check::check;
use loom_compiler::next::files::Files;

const ROUNDS: usize = 51;

fn part(i: usize) -> String {
    format!(
        "type Task{i} {{ id: int, title: string, step: Step{i} = .open, note: string? }}
enum Step{i} {{ open, running(number), done }}
let quick{i}: curve = .easeOut(0.2)
func left{i}(list: [Task{i}]) -> int = list.count(task => task.step != .done)

component Row{i}(task: Task{i}) {{
    event remove{i}(id: int)
    HStack(spacing: 12) {{
        switch task.step {{
            case .open: Circle().stroke(.black, width: 2).frame(width: 16, height: 16)
            case .running(part): Progress(part).frame(width: 16)
            case .done: Text(\"done\").frame(width: 16, height: 16)
        }}
        VStack(spacing: 2) {{
            Text(task.title).lineLimit(1).foreground(.black)
            if let note = task.note {{ Text(note).foreground(.white) }}
        }}.grow()
        slot trailing {{ Button(\"Remove\").onTap {{ emit remove{i}(task.id) }} }}
    }}.padding(h: 16, v: 8).background(.white, hover: .black)
}}
component List{i}(list: int, given: [Task{i}]) {{
    let shown = given.filter(task => task.step != .done)
    let title = \"\\(left{i}(given)) of \\(max(list, given.count()))\"
    VStack(alignment: .stretch) {{
        Text(title).font(16, weight: .medium)
        List(spacing: 1) {{
            for task, i in shown key task.id {{
                Row{i}(task).onRemove{i} {{ id => withAnimation(quick{i}) {{ app.remove(id) }} }}
            }}
        }}.grow()
    }}
}}
"
    )
}

#[test]
#[ignore]
fn how_long_a_page_of_1000_lines_takes() {
    let count = 29;
    let uses: String = (0..count).map(|i| format!("        List{i}(list: {i}, given: tasks{i})\n")).collect();
    let states: String = (0..count).map(|i| format!("    state tasks{i}: [Task{i}] = []\n")).collect();
    let parts: String = (0..count).map(part).collect();
    let page = format!(
        "extern library app {{ action remove(id: int) }}\n{parts}component Page {{\n{states}    VStack {{\n{uses}    }}\n}}\n"
    );
    let options = Options { component: Some("Page"), id: Some("page.loom"), ..Options::default() };
    let mut read = Vec::new();
    let mut checked = Vec::new();
    for _ in 0..ROUNDS {
        let mut mistakes = Vec::new();
        let start = Instant::now();
        let files = Files::load(&page, &options, &mut mistakes);
        read.push(start.elapsed());
        let start = Instant::now();
        let made = check(&files, Some("Page"), &mut mistakes);
        checked.push(start.elapsed());
        assert!(made.is_some(), "{mistakes:#?}");
    }
    read.sort();
    checked.sort();
    let lines = page.lines().count();
    println!("{lines} lines: read in {:?}, checked in {:?}", read[ROUNDS / 2], checked[ROUNDS / 2]);
}

#[test]
#[ignore]
fn how_long_3000_names_with_a_capital_take() {
    let lets =
        |name: &str| (0..3000).map(|i| format!("let {name}{i} = {i}\n")).collect::<String>() + "component Page {}\n";
    let row = |name: &str, i: usize| format!("component Row{i} {{ let {name} = {i}\nText(\"\\({name})\") }}\n");
    let rows = |name: &str| (0..3000).map(|i| row(name, i)).collect::<String>() + "component Page {}\n";
    let blocks = |name: &str| {
        let block = |i: usize| format!("if true {{ let {name}{i} = {i}\nText(\"\\({name}{i})\") }}\n");
        format!("component Page {{\n{}}}\n", (0..3000).map(block).collect::<String>())
    };
    let options = Options { component: Some("Page"), id: Some("page.loom"), ..Options::default() };
    for (what, page) in [("lets", &lets as &dyn Fn(&str) -> String), ("components", &rows), ("blocks", &blocks)] {
        for name in ["count", "Count"] {
            let files = Files::load(&page(name), &options, &mut Vec::new());
            let mut mistakes = Vec::new();
            let start = Instant::now();
            let page = check(&files, options.component, &mut mistakes);
            let checked = start.elapsed();
            assert!(page.is_some());
            mistakes.iter().for_each(|one| drop(files.error(one)));
            println!(
                "{what} {name}: {checked:?}, {} warnings, told in {:?}",
                mistakes.len(),
                start.elapsed() - checked
            );
        }
    }
}
