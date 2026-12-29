use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use loom_page::{Document, Value, file};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::written::{state, whole};
use crate::{counter, first, new, some_tasks, tasks};

struct Counting;

thread_local! {
    static BYTES: Cell<usize> = const { Cell::new(0) };
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.with(|n| n.set(n.get() + layout.size() as isize));
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        BYTES.with(|n| n.set(n.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.with(|n| n.set(n.get() - layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

pub fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

fn live() -> isize {
    LIVE.with(Cell::get)
}

type Given<'a> = &'a [(&'a str, Value)];

#[derive(Debug)]
struct Cost {
    pub bytes: usize,
    pub held: isize,
    pub later: usize,
}

impl Cost {
    fn told(&self) -> String {
        format!("bytes {}\nheld {}\nlater {}\n", self.bytes, self.held, self.later)
    }

    fn or_more(&self, kept: &Cost) -> Cost {
        Cost { bytes: self.bytes.max(kept.bytes), held: self.held.max(kept.held), later: self.later.max(kept.later) }
    }

    fn read(told: &str) -> Cost {
        let numbers: Vec<isize> = told.lines().map(|line| line.split_once(' ').unwrap().1.parse().unwrap()).collect();
        let [bytes, held, later] = numbers[..] else { panic!("{told}") };
        Cost { bytes: bytes as usize, held, later: later as usize }
    }
}

fn cost(document: &Document, given: Given, before: &dyn Fn(&mut Shown), act: &dyn Fn(&mut Shown)) -> Cost {
    let bytes = file::write(document);
    let live_before = live();
    let mut page = Shown::open(file::read(&bytes).unwrap(), given);
    before(&mut page);
    page.did();
    let held = live() - live_before;
    let mut acted = || {
        page.allocations = 0;
        act(&mut page);
        page.allocations
    };
    (0..4).for_each(|_| _ = acted());
    let later = acted() + acted();
    Cost { bytes: bytes.len(), held, later }
}

fn cost_of_first(document: &Document) -> Cost {
    cost(document, &[("title", Value::string("Cats"))], &|_| {}, &|page| page.click_at(60.0, 40.0))
}

fn cost_of_counter(document: &Document) -> Cost {
    cost(document, &[("title", Value::string("Cats"))], &|_| {}, &|page| page.click("Add"))
}

fn cost_of_tasks(document: &Document) -> Cost {
    let hide_or_show = |page: &mut Shown| {
        let hides = state(page, "hidesDone").is_truthy();
        page.set("hidesDone", Value::Bool(!hides));
    };
    cost(document, &[("list", Value::Int(3))], &|page| page.deliver(some_tasks()), &hide_or_show)
}

fn file_of_costs() -> String {
    format!("a_page_costs_no_more_than_the_old_one_on_{}_bits", usize::BITS)
}

const FIRST_COSTS: &str =
    "the first page, which may hold 160 bytes more to know its needs and have 9 more in the file for its name";
const COUNTER_COSTS: &str =
    "the counter, which may hold 160 bytes more to know its needs and have 9 more in the file for its name";
const TASKS_COST: &str =
    "the tasks, which may hold 160 bytes more to know their needs and have 40 more in the file for a curve";

#[test]
fn a_page_costs_no_more_than_the_old_one() {
    let mut kept = Kept::of(&file_of_costs());
    for (case, page, cost) in [
        (FIRST_COSTS, new(&first::page()), cost_of_first as fn(&Document) -> Cost),
        (COUNTER_COSTS, new(&counter::page()), cost_of_counter),
        (TASKS_COST, new(&tasks::page()), cost_of_tasks),
    ] {
        cost(&page);
        let cost = cost(&page);
        let new = |kept: Option<&str>| kept.map_or_else(|| cost.told(), |kept| cost.or_more(&Cost::read(kept)).told());
        let most = Cost::read(&kept.answer(case, new).unwrap());
        println!("{case}: {cost:?}, at most {most:?}");
        assert!(cost.bytes <= most.bytes, "{case} {cost:?} {most:?}");
        assert!(cost.held <= most.held, "{case} {cost:?} {most:?}");
        assert!(cost.later <= most.later, "{case} {cost:?} {most:?}");
        assert!(most.later > 0, "{case} {most:?}");
    }
}

#[test]
fn an_update_with_nothing_to_do_allocates_nothing() {
    for page in [new(&first::page()), new(&counter::page()), new(&tasks::page())] {
        let mut page = Shown::open(page, &[]);
        page.allocations = 0;
        page.update();
        assert_eq!(page.allocations, 0);
    }
}

fn change_of_a_row(change: &str, rows: i64) -> (usize, usize) {
    let source = format!(
        "type Meta {{ seen: bool = false, count: int = 0 }}
        type Row {{ id: int, done: bool = false, meta: Meta = Meta() }}
        type Chat {{ rows: [Row] = [] }}
        component Main {{
            state rows = range({rows}).map(i => Row(id: i))
            state chat = Chat(rows: range({rows}).map(i => Row(id: i)))
            Text(\"a\").onTap {{ {change} }}
        }}"
    );
    let mut page = whole(&source);
    page.click("a");
    let (allocations, bytes) = (ALLOCATIONS.with(Cell::get), BYTES.with(Cell::get));
    page.click("a");
    (ALLOCATIONS.with(Cell::get) - allocations, BYTES.with(Cell::get) - bytes)
}

#[test]
fn a_change_deep_in_a_row_costs_the_same_in_a_long_list() {
    for change in ["rows[5].done = !rows[5].done", "rows[5].meta.count += 1"] {
        assert_eq!(change_of_a_row(change, 1000), change_of_a_row(change, 10_000), "{change}");
    }
}

#[test]
fn a_change_in_a_record_s_list_copies_the_list_and_not_its_rows() {
    let change = "chat.rows[5].done = !chat.rows[5].done";
    let (few, many) = (change_of_a_row(change, 1000), change_of_a_row(change, 10_000));
    let by_hand =
        change_of_a_row("chat.rows = chat.rows.map(row => row.id == 5 ? {...row, done: !row.done} : row)", 10_000);
    println!("{few:?} for 1,000 rows, {many:?} for 10,000, {by_hand:?} with map");
    assert_eq!(few.0, many.0);
    assert!(many.1 <= by_hand.1, "{many:?} {by_hand:?}");
}

#[test]
fn a_change_that_finds_nothing_leaves_the_state() {
    let source = "type Meta { count: int = 0 }
        type Row { id: int, meta: Meta = Meta() }
        component Main {
            state rows = [Row(id: 1)]
            Text(\"a\").onTap { rows[7].meta.count += 1; rows[-1].meta.count += 1 }
        }";
    let mut page = whole(source);
    let before = state(&page, "rows");
    page.click("a");
    assert_eq!(state(&page, "rows"), before);
}
