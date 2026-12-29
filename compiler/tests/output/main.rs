mod answers;
mod beginning;
mod blocks;
mod brief;
#[path = "../next/checked/build.rs"]
#[allow(dead_code)]
mod build;
mod called;
mod choices;
mod controls;
mod cost;
#[path = "../next/checked/counter.rs"]
mod counter;
mod covered;
mod deep;
mod environment;
mod faults;
#[path = "../next/checked/first.rs"]
mod first;
mod follows;
mod given;
mod gone;
mod hovering;
mod input;
mod instances;
mod kept;
mod layers;
mod lazy;
mod library;
mod looks;
mod names;
mod ordered;
mod pixels;
mod roots;
mod rows;
mod rules;
mod samples;
mod shown;
mod spans;
mod statements;
mod steps;
mod stopped;
#[path = "../next/checked/tasks.rs"]
mod tasks;
mod told;
mod views;
mod written;

use loom_compiler::next::checked::Page;
use loom_compiler::next::files::Files;
use loom_compiler::next::output;
use loom_page::{Document, Record, Value, file};

use kept::Kept;
use shown::Shown;
use steps::Steps;
use told::told;

fn new(page: &Page) -> Document {
    let mut mistakes = Vec::new();
    let document = output::document(page, &Files::default(), &mut mistakes);
    let document = document.unwrap_or_else(|| panic!("{mistakes:?}"));
    let read = file::read(&file::write(&document)).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(told::told(&read), told::told(&document));
    assert_eq!(read.extra, document.extra);
    document
}

fn refused(page: &Page) -> String {
    let mut mistakes = Vec::new();
    assert!(output::document(page, &Files::default(), &mut mistakes).is_none());
    mistakes.remove(0).message
}

#[test]
fn the_first_page_is_the_same_document() {
    let new = new(&first::page());
    assert!(told(&new).contains("needs title\n"));
    Kept::of("the_first_page_is_the_same_document").same_and_no_larger(
        "the first page, which also says that it needs its title",
        &new,
        &told(&new),
    );
    assert_eq!(new.functions.iter().map(|name| &**name).collect::<Vec<_>>(), ["page.loom.save"]);
}

fn count_and_save(document: Document) -> String {
    let mut steps = Steps::open(document, &[("title", Value::string("Cats")), ("step", Value::Int(2))]);
    assert_eq!(steps.click("Cats: 0"), "save[Int(2)]\n");
    assert_eq!(steps.click("Cats: 2"), "save[Int(4)]\n");
    steps.told()
}

#[test]
fn the_first_page_counts_and_saves() {
    Kept::of("the_first_page_counts_and_saves").same("the first page", &count_and_save(new(&first::page())));
}

fn count(document: Document) -> String {
    let mut steps = Steps::open(document, &[("count", Value::Int(8)), ("title", Value::string("Cats"))]);
    steps.click("Add");
    steps.click("Add");
    assert_eq!(steps.click("Done"), "emit done[]\n");
    steps.click("Add");
    steps.told()
}

#[test]
fn the_counter_is_the_same_document() {
    let new = new(&counter::page());
    let mut kept = Kept::of("the_counter_is_the_same_document");
    kept.same_and_no_larger("the counter", &new, &count(new.clone()));
}

fn task(id: i64, title: &str, step: Value, note: Value) -> Value {
    let fields = [("id", Value::Int(id)), ("title", Value::string(title)), ("step", step), ("note", note)];
    Value::Record(Record::from_pairs(fields.map(|(name, value)| (name.into(), value))))
}

fn running(part: f64) -> Value {
    let fields = [("$enum", Value::string("Step")), ("$case", Value::string("running")), ("$payload", part.into())];
    Value::Record(Record::from_pairs(fields.map(|(name, value)| (name.into(), value))))
}

fn some_tasks() -> Value {
    Value::list(vec![
        task(4, "Feed the cats", Value::string("open"), Value::Null),
        task(7, "Paint the wall", running(0.25), Value::string("Both sides")),
        task(9, "Water the plants", Value::string("done"), Value::Null),
    ])
}

fn work_on_tasks(document: Document) -> String {
    let mut steps = Steps::open(document, &[("list", Value::Int(3))]);
    steps.step("the tasks come", |page| page.deliver(some_tasks()));
    assert_eq!(steps.click("Feed the cats"), "emit open[Int(4)]\n");
    steps.click("Hide what is done");
    let write = |page: &mut Shown| {
        let draft = page.view.slot("draft").unwrap();
        page.view.set(draft, Value::string(" Sleep "));
        page.update();
    };
    steps.step("a title is written", write);
    let asked = steps.click("Add");
    assert!(asked.ends_with("await tasks.add[Int(3), String(\"Sleep\")]\n"), "{asked}");
    assert_eq!(steps.click("Add"), "");
    steps.step("the answer comes", |page| {
        page.answer(Ok(task(11, "Sleep", Value::string("open"), Value::Null)));
    });
    assert_eq!(steps.click("Add"), "");
    steps.step("another title is written", write);
    steps.click("Add");
    steps.step("it fails", |page| page.answer(Err(Value::string("No connection"))));
    steps.step("two seconds", |page| page.wait(2.0));
    steps.step("four seconds", |page| page.wait(2.0));
    steps.told()
}

#[test]
fn the_tasks_look_and_work_the_same() {
    let new = new(&tasks::page());
    let mut kept = Kept::of("the_tasks_look_and_work_the_same");
    kept.same_and_no_larger("the tasks, with one more expression for a curve", &new, &work_on_tasks(new.clone()));
}
