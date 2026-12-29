use std::fmt::Write;
use std::path::PathBuf;

use loom_compiler::next::{Options, compile};
use loom_page::Document;

const ENVIRONMENT: [&str; 4] = ["env.dark", "env.rightToLeft", "env.reducedMotion", "env.gap > 3"];
const FEW: usize = 3;
const REFUSED: [&str; 3] = [" in a row can't be compiled", "builds every row at once", "can show nothing"];
const MAIN: &str = "component Main(n: int = 1, words: string = \"a\", rows: [int] = [1, 2], on: bool = false) {\n";
const MARK: &str = "    // a state of its own\n";

#[derive(Clone)]
struct Names {
    ints: Vec<String>,
    texts: Vec<String>,
    tests: Vec<String>,
    lists: Vec<String>,
}

struct Page<'a> {
    below: &'a mut dyn FnMut(usize) -> usize,
    text: String,
    components: Vec<Vec<char>>,
    names: usize,
    has_states: bool,
    hover_writes: bool,
    is_listed: bool,
    is_main: bool,
    functions: Vec<(String, String)>,
}

pub fn page(below: &mut dyn FnMut(usize) -> usize, number: usize) -> (PathBuf, Document) {
    loop {
        let text = with_a_view_that_stays(&written(below, true, true));
        if let Some(document) = compiled(&text) {
            return (PathBuf::from(format!("random page {number}\n{text}")), document);
        }
    }
}

fn with_a_view_that_stays(text: &str) -> String {
    format!("{} Text(\"stays\")\n}}", text.strip_suffix('}').unwrap())
}

pub fn twins(below: &mut dyn FnMut(usize) -> usize, number: usize) -> (PathBuf, [Document; 2]) {
    loop {
        let text = written(below, false, hovers_on(number));
        let instanced = text.replace(MARK, "    state own = 0\n");
        if let (Some(instanced), Some(expanded)) = (compiled(&instanced), compiled(&text)) {
            return (PathBuf::from(format!("random page {number}\n{text}")), [instanced, expanded]);
        }
    }
}

pub fn wrapped(below: &mut dyn FnMut(usize) -> usize, number: usize) -> (PathBuf, [Document; 2]) {
    loop {
        let text = written(below, true, hovers_on(number));
        let inner = text.replace("component Main(", "component Inner(");
        let given = "n: n, words: words, rows: rows, on: on";
        let wrapped = format!("{inner}\n{MAIN}    Inner({given})\n}}");
        if let (Some(wrapped), Some(plain)) = (compiled(&wrapped), compiled(&text)) {
            return (PathBuf::from(format!("random page {number}\n{text}")), [wrapped, plain]);
        }
    }
}

fn compiled(text: &str) -> Option<Document> {
    match compile(text, &Options { component: Some("Main"), ..Options::default() }) {
        Ok(compiled) => Some(compiled.document),
        Err(error) if REFUSED.iter().any(|told| error.message.contains(told)) => None,
        Err(error) => panic!("{error}\n{text}"),
    }
}

pub fn hovers_on(number: usize) -> bool {
    number % 4 == 3
}

fn written(below: &mut dyn FnMut(usize) -> usize, has_states: bool, hover_writes: bool) -> String {
    let is_listed = !has_states && below(3) == 0;
    let mut page = Page {
        below,
        text: String::from("// converted\nenvironment gap: int = 4\n"),
        components: Vec::new(),
        names: 0,
        has_states,
        hover_writes,
        is_listed,
        is_main: false,
        functions: Vec::new(),
    };
    for number in 0..1 + (page.below)(FEW) {
        page.component(number);
    }
    page.text.push_str(MAIN);
    page.text.push_str("    event said(n: int, text: string)\n");
    let names = Names {
        ints: vec!["n".into()],
        texts: vec!["words".into()],
        tests: vec!["on".into()],
        lists: vec!["rows".into()],
    };
    page.is_main = true;
    page.states(names, true);
    page.text.push('}');
    page.text
}

impl Page<'_> {
    fn pick(&mut self, from: &[String]) -> String {
        from[(self.below)(from.len())].clone()
    }

    fn name(&mut self) -> String {
        self.names += 1;
        format!("x{}", self.names)
    }

    fn int(&mut self, names: &Names) -> String {
        let one = self.pick(&names.ints);
        match (self.below)(6) {
            0 => format!("{}", (self.below)(9)),
            1 => format!("{one} + {}", self.pick(&names.ints)),
            2 => format!("{one} * 3 - 1"),
            3 => format!("{}.count()", self.pick(&names.lists)),
            4 => format!("({} ? {one} : {})", self.test(names), self.pick(&names.ints)),
            _ => one,
        }
    }

    fn test(&mut self, names: &Names) -> String {
        match (self.below)(5) {
            0 => format!("{} > {}", self.pick(&names.ints), self.pick(&names.ints)),
            1 => ENVIRONMENT[(self.below)(ENVIRONMENT.len())].into(),
            2 => format!("!{}", self.pick(&names.tests)),
            _ => self.pick(&names.tests),
        }
    }

    fn words(&mut self, names: &Names) -> String {
        match (self.below)(3) {
            0 => format!("\"\\({})\"", self.int(names)),
            1 => format!("\"{} \\({})\"", (self.below)(9), self.pick(&names.texts)),
            _ => self.pick(&names.texts),
        }
    }

    fn list(&mut self, names: &Names) -> String {
        let one = self.pick(&names.lists);
        match (self.below)(4) {
            0 => format!("[{}, 7]", self.pick(&names.ints)),
            1 => format!("{one}.map(x => x + {})", self.pick(&names.ints)),
            _ => one,
        }
    }

    fn value(&mut self, kind: char, names: &Names) -> String {
        match kind {
            'i' => self.int(names),
            's' => self.words(names),
            'b' => self.test(names),
            _ => self.list(names),
        }
    }

    fn component(&mut self, number: usize) {
        let kinds: Vec<char> = (0..(self.below)(4)).map(|_| ['i', 's', 'b', 'l'][(self.below)(4)]).collect();
        let _ = write!(self.text, "component C{number}(");
        let mut names = Names {
            ints: vec!["4".into()],
            texts: vec!["\"t\"".into()],
            tests: vec!["true".into()],
            lists: vec!["[5, 6]".into()],
        };
        for (n, kind) in kinds.iter().enumerate() {
            let (ty, list) = match kind {
                'i' => ("int", &mut names.ints),
                's' => ("string", &mut names.texts),
                'b' => ("bool", &mut names.tests),
                _ => ("[int]", &mut names.lists),
            };
            list.push(format!("p{n}"));
            let _ = write!(self.text, "p{n}: {ty}, ");
        }
        self.text.push_str(") {\n    event said(n: int, text: string)\n");
        self.text.push_str(MARK);
        let is_stateful = self.has_states && (self.below)(4) > 0;
        self.states(names, is_stateful);
        self.text.push_str("}\n");
        self.components.push(kinds);
    }

    fn states(&mut self, mut names: Names, is_stateful: bool) {
        let mut writable = Vec::new();
        for _ in 0..if is_stateful { 1 + (self.below)(3) } else { 0 } {
            let (name, kind) = (self.name(), ['i', 's', 'b', 'l'][(self.below)(4)]);
            let first = self.value(kind, &names).replace("env.reducedMotion", "false");
            let _ = writeln!(self.text, "    state {name} = once({first})");
            writable.push((name, kind));
        }
        for (name, kind) in &writable {
            let list = match kind {
                'i' => &mut names.ints,
                's' => &mut names.texts,
                'b' => &mut names.tests,
                _ => &mut names.lists,
            };
            list.push(name.clone());
        }
        for _ in 0..(self.below)(3) {
            let name = self.name();
            let value = self.int(&names);
            let _ = writeln!(self.text, "    let {name} = {value}");
            names.ints.push(name);
        }
        for (name, kind) in writable.clone().iter().filter(|(_, kind)| *kind == 'i') {
            if (self.below)(2) == 0 {
                let function = self.name();
                let test = self.test(&names);
                let _ = writeln!(
                    self.text,
                    "    func {function}(by: int) -> int {{\n        if {test} {{ return {name} }}"
                );
                let _ = writeln!(self.text, "        {name} += by\n        return {name}\n    }}");
                self.functions.push((name.clone(), function));
            } else if *kind == 'i' {
                let function = self.name();
                let _ = writeln!(self.text, "    func {function}(by: int) -> int = {name} * by");
                names.ints.push(format!("{function}(3)"));
            }
        }
        let is_listed = self.is_listed && self.is_main;
        self.text.push_str(if is_listed { "    List {\n" } else { "" });
        for _ in 0..1 + (self.below)(2) {
            self.view(&names, &writable, 0, 1);
        }
        self.text.push_str(if is_listed { "    }\n" } else { "" });
    }

    fn view(&mut self, names: &Names, writable: &[(String, char)], depth: usize, indent: usize) {
        let space = "    ".repeat(indent);
        match (self.below)(if depth < 3 { 11 } else { 3 }) {
            0..3 => {
                let words = self.words(names);
                let _ = write!(self.text, "{space}Text({words})");
                if (self.below)(3) == 0 {
                    let test = self.test(names);
                    let _ = write!(self.text, ".padding({test} ? 2 : 1px)");
                }
                self.action(names, writable);
                self.text.push('\n');
            }
            3 | 4 => {
                let kind = ["VStack", "HStack", "ZStack"][(self.below)(3)];
                let _ = writeln!(self.text, "{space}{kind} {{");
                for _ in 0..1 + (self.below)(3) {
                    self.view(names, writable, depth + 1, indent + 1);
                }
                let _ = write!(self.text, "{space}}}");
                if (self.below)(3) == 0 {
                    let value = self.int(names);
                    let _ = write!(self.text, ".environment(gap: {value})");
                }
                self.text.push('\n');
            }
            5 => {
                let test = self.test(names);
                let never_folds = if self.has_states { "" } else { " == (env.dark || !env.dark)" };
                let _ = writeln!(self.text, "{space}if ({test}){never_folds} {{");
                self.view(names, writable, depth + 1, indent + 1);
                if (self.below)(2) == 0 {
                    let _ = writeln!(self.text, "{space}}} else {{");
                    self.view(names, writable, depth + 1, indent + 1);
                }
                let _ = writeln!(self.text, "{space}}}");
            }
            6 => {
                let (list, row) = (self.list(names), self.name());
                let _ = writeln!(self.text, "{space}for {row} in {list} key {row} {{");
                if self.is_listed {
                    let _ = writeln!(self.text, "{space}    Text(\"\\({row})\")");
                }
                let mut inside = names.clone();
                inside.ints.push(row);
                self.view(&inside, writable, depth + 1, indent + 1);
                let _ = writeln!(self.text, "{space}}}");
            }
            7 => {
                let _ = writeln!(self.text, "{space}Spacer(min: {})", 1 + (self.below)(40));
            }
            _ if self.components.is_empty() => {
                let _ = writeln!(self.text, "{space}Spacer()");
            }
            _ => {
                let number = (self.below)(self.components.len());
                let kinds = self.components[number].clone();
                let given: Vec<String> =
                    kinds.iter().enumerate().map(|(n, kind)| format!("p{n}: {}", self.value(*kind, names))).collect();
                let _ = writeln!(self.text, "{space}C{number}({})", given.join(", "));
            }
        }
    }

    fn action(&mut self, names: &Names, writable: &[(String, char)]) {
        let on = (self.below)(6);
        self.text.push_str(match on {
            0..3 => return,
            3 => ".onHover { e => ",
            _ => ".onTap { ",
        });
        let writable = if on == 3 && !self.hover_writes { &[] } else { writable };
        for _ in 0..1 + (self.below)(3) {
            self.statement(names, writable, 0);
        }
        self.text.push('}');
    }

    fn statement(&mut self, names: &Names, writable: &[(String, char)], depth: usize) {
        if writable.is_empty() || (self.below)(5) == 0 {
            let (n, text) = (self.int(names), self.words(names));
            let _ = write!(self.text, "emit said({n}, {text}); ");
            return;
        }
        if depth < 2 && (self.below)(4) == 0 {
            let test = self.test(names);
            let _ = write!(self.text, "if {test} {{ ");
            self.statement(names, writable, depth + 1);
            self.text.push_str("} else { ");
            self.statement(names, writable, depth + 1);
            self.text.push_str("}; ");
            return;
        }
        let (name, kind) = writable[(self.below)(writable.len())].clone();
        let function = self.functions.iter().find(|(state, _)| *state == name).map(|(_, function)| function.clone());
        let value = match function {
            Some(function) if (self.below)(2) == 0 => format!("{function}({}) + {name}", self.int(names)),
            _ => self.value(kind, names),
        };
        if (self.below)(5) == 0 {
            let _ = write!(self.text, "withAnimation(.ease(0.3)) {{ {name} = {value} }}; ");
        } else {
            let _ = write!(self.text, "{name} = {value}; ");
        }
    }
}
