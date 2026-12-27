use loom_compiler::next::CONVERTED;
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::{Component, Declaration, File, Member};

use crate::pages::{self, read};

const NOTE: &str = "// note";

fn code(line: &str) -> &str {
    line.trim().trim_end_matches(NOTE).trim_end().trim_end_matches(',')
}

fn is_same_code(a: &str, b: &str) -> bool {
    let (a, b) = (code(a), code(b));
    !a.is_empty() && !b.is_empty() && (a.starts_with(b) || b.starts_with(a))
}

fn is_same_end(a: &str, b: &str) -> bool {
    let (a, b) = (code(a), code(b));
    !a.is_empty() && !b.is_empty() && (a.ends_with(b) || b.ends_with(a))
}

fn written(name: &str, source: &str) -> String {
    let file = read(name, source);
    let written = print(&file);
    let again = read(&format!("{name}, written\n{written}"), &written);
    assert_eq!(print(&again), written, "{name} is written in two ways");
    assert_eq!(texts(&file), texts(&again), "{name}\n{source}\n--- is\n{written}");
    written
}

pub fn texts(file: &File) -> Vec<&str> {
    let mut texts: Vec<&str> = file.comments.iter().map(|comment| comment.text.as_str()).collect();
    texts.sort_unstable();
    texts
}

fn moved(mut change: impl FnMut(&mut Vec<String>, usize), is_beside: fn(&[&str], usize, &str) -> bool) -> Vec<String> {
    let mut moved = Vec::new();
    for (name, text) in pages::all() {
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let is_code = !line.trim().is_empty() && !line.contains("//") && !line.contains("/*");
            if !is_code || lines[..=i].iter().filter(|line| line.contains("\"\"\"")).count() % 2 == 1 {
                continue;
            }
            let mut changed: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            change(&mut changed, i);
            let written = written(&name, &(changed.join("\n") + "\n"));
            let after: Vec<&str> = written.lines().collect();
            let at = after.iter().position(|line| line.contains(NOTE)).unwrap();
            if !is_beside(&after, at, line) {
                let range = at.saturating_sub(1)..(at + 2).min(after.len());
                moved.push(format!("{name}:{}: {line}\n{}", i + 1, after[range].join("\n")));
            }
        }
    }
    moved
}

#[test]
fn a_comment_after_a_line_stays_after_it() {
    let moved = moved(
        |lines, i| lines[i] = format!("{} {NOTE}", lines[i]),
        |lines, at, line| lines[at].trim() != NOTE && is_same_end(lines[at], line),
    );
    assert!(moved.is_empty(), "{} moved:\n{}", moved.len(), moved.join("\n\n"));
}

#[test]
fn a_comment_above_a_line_stays_above_it() {
    let moved = moved(
        |lines, i| lines.insert(i, NOTE.to_owned()),
        |lines, at, line| lines[at].trim() == NOTE && lines.get(at + 1).is_some_and(|next| is_same_code(next, line)),
    );
    assert!(moved.is_empty(), "{} moved:\n{}", moved.len(), moved.join("\n\n"));
}

const HARD: [&str; 18] = [
    "switch a {\n    case .b: c()\n    case .c: d() // tail\n    else: e() // other\n    // end\n}",
    "if a {\n    b()\n    // then\n} else {\n    c()\n    // otherwise\n}",
    "if a { // then\n    b()\n} else { // otherwise\n    c()\n}",
    "try {\n    b()\n    // tried\n} catch error { // caught\n    c()\n}",
    "try { // opening\n    b()\n} catch {\n    // nothing to do\n}",
    "let x = f(\n    a, // first\n    // second\n    b\n    // last\n)",
    "let x = a // left\n    && b // right",
    "let x = a\n    // why\n    ? b // yes\n    : c // no",
    "let x = f(/* a */ a, /* b */ b)\ng(x)",
    "let x = [\n    1, // one\n    2 // two\n]",
    "let x = {\n    // the old one\n    ...a,\n    b: 1 // new\n}",
    "after(1) { // later\n    a()\n    // done\n}",
    "for a in b { // each\n    // nothing\n}",
    "a() /* one */ // two",
    "let x = a // left\n    // sign\n    && b",
    "let x = {\n    ...a,\n    // named\n    b: 1\n}",
    "if let a = b // x\n    && c // y\n    && let d { // z\n    e()\n}",
    "if let a // x\n    // why\n    && let c = d(a) { e() }",
];

#[test]
fn comments_in_hard_places_stay_there() {
    for actions in HARD {
        let source = format!(
            "func a() {{\n{}\n}}\n",
            actions.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
        );
        assert_eq!(written("a page", &source), source);
    }
}

const PAGE: &str = "\
// about the file
type A { // opens
    a: int, // first
    // above the second
    b: int // second
    // last
}

enum B {
    // one
    a, // a
    b(int)
}

extern color accent, // main
    // the quiet one
    quiet

func f(
    // the value
    a: int, // counted
    b: int
) -> int = a + b

layout L {
    // the only one
    slot body // filled

    // how large
    size(room) {
        // measured
        return Size(room.width, 0)
    }

    // where
    place(room) { // at the top
        body.place(x: 0, y: 0)
    } // placed
}

// the page
component C(
    title: string // shown on top
) {
    // counted
    state count = 0 // from zero

    VStack { // a column
        Text(title) // the title
            // around it
            .padding(8) // a little
            .bold()
    } // the column
    .padding(4)
    // the end
}
// the end of the file
";

#[test]
fn comments_in_declarations_stay_there() {
    assert_eq!(written("a page", PAGE), PAGE);
}

#[test]
fn comments_go_with_what_is_moved() {
    let source = "\
// counted
state count = 0 // from zero

// shown
type A { a: int }

// the page
component C {
    // the title
    Text(\"a\")
}

// from elsewhere
import \"./a.loom\"
";
    let wrapped = source.replace("state count = 0", "component S { state count = 0 }");
    let mut file = read("a page", &format!("{CONVERTED}\n{wrapped}"));
    let Declaration::Component(Component { members, place, .. }) = file.declarations.remove(0) else { panic!() };
    let Some(Member::State(mut state)) = members.into_iter().next() else { panic!() };
    state.place = place;
    let Some(Declaration::Component(page)) = file.declarations.last_mut() else { panic!() };
    page.members.push(Member::State(state));
    let expected = format!(
        "{CONVERTED}
// from elsewhere
import \"./a.loom\"

// shown
type A {{ a: int }}

// the page
component C {{
    // counted
    state count = 0 // from zero

    // the title
    Text(\"a\")
}}
"
    );
    assert_eq!(print(&file), expected);
}

#[test]
fn line_comments_are_never_joined() {
    for actions in ["let x = a // left\n && // sign\n b", "a() // one\n; // two\n b()"] {
        written("a page", &format!("func a() {{\n{actions}\n}}\n"));
    }
}
