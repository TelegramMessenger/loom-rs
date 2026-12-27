use loom_page::{Document, Value};

use crate::brief::brief;
use crate::kept::{Kept, none_of};
use crate::shown::Shown;
use crate::written::{page, state};

pub struct Steps {
    pub page: Shown,
    told: String,
    shown: Vec<String>,
}

impl Steps {
    pub fn open(document: Document, given: &[(&str, Value)]) -> Steps {
        let mut steps = Steps { page: Shown::open(document, given), told: String::new(), shown: Vec::new() };
        steps.tell("opened");
        steps
    }

    fn tell(&mut self, after: &str) -> String {
        self.told += &format!("{after}\n");
        let did = self.page.did();
        did.lines().for_each(|line| self.add(&format!("did {line}")));
        let shown: Vec<String> = brief(&self.page).lines().map(str::to_owned).collect();
        let before = std::mem::replace(&mut self.shown, shown.clone());
        let depth = |line: &String| line.len() - line.trim_start().len();
        if before.iter().map(depth).eq(shown.iter().map(depth)) {
            let changed = shown.iter().zip(&before).enumerate().filter(|(_, (now, before))| now != before);
            changed.for_each(|(n, (now, _))| self.add(&format!("line {} is {}", n + 1, now.trim_start())));
        } else {
            shown.iter().for_each(|line| self.add(line));
        }
        did
    }

    pub fn add(&mut self, line: &str) {
        self.told += &format!("    {line}\n");
    }

    pub fn step(&mut self, after: &str, run: impl FnOnce(&mut Shown)) -> String {
        run(&mut self.page);
        self.tell(after)
    }

    pub fn click(&mut self, text: &str) -> String {
        self.step(&format!("click {text}"), |page| page.click(text))
    }

    pub fn told(self) -> String {
        self.told
    }
}

pub fn clicked(document: Document) -> String {
    let mut steps = Steps::open(document, &[]);
    for wait in [0.0, 0.1, 0.4, 2.0] {
        steps.step(&format!("click Go and wait {wait}"), |page| {
            page.click("Go");
            page.wait(wait);
        });
    }
    steps.step("wait 5", |page| page.wait(5.0));
    for name in ["on", "words", "n", "part", "all"] {
        steps.add(&format!("{name} = {:?}", state(&steps.page, name)));
    }
    steps.told()
}

pub fn scrolled(document: Document) -> (String, String) {
    let mut steps = Steps::open(document, &[]);
    let did = steps.click("Go");
    (steps.told(), did)
}

impl Kept {
    pub fn same_clicks(&mut self, bodies: &[&str]) {
        none_of(bodies.iter().map(|body| {
            let page = page(&format!("Button(\"Go\").onTap {{ {body} }}"));
            self.unlike(body, &clicked(page))
        }));
    }
}
