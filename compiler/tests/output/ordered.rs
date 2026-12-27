use std::fmt::Write;

use loom_page::Value;

use crate::written::{state, whole};

const PROGRAMS: u64 = 300;

#[derive(Clone)]
struct Expected {
    n: i64,
    total: i64,
    row: [i64; 2],
    all: Vec<i64>,
    other: Vec<i64>,
    ons: [bool; 3],
    did: String,
}

struct Program {
    random: u64,
    is_part: bool,
    now: Expected,
    names: Vec<(usize, i64)>,
    named: usize,
}

type Written<T> = (String, T);

fn near(of: i64) -> usize {
    (of.abs() % 3) as usize
}

impl Expected {
    fn twice(&self) -> i64 {
        self.n * 2
    }

    fn sum(&self) -> i64 {
        self.twice() + self.row[1] + self.twice()
    }

    fn above(&self) -> i64 {
        self.over(self.sum())
    }

    fn wide(&self, x: i64) -> i64 {
        x + self.above() + self.sum() * 2
    }

    fn over(&self, than: i64) -> i64 {
        self.all.iter().filter(|one| **one > than).count() as i64
    }
}

impl Program {
    fn pick(&mut self, of: u64) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) % of
    }

    fn save(&mut self, value: i64) {
        writeln!(self.now.did, "save[Int({value})]").unwrap();
    }

    fn unless<T>(&mut self, runs: bool, write: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.now.clone();
        let written = write(self);
        if !runs {
            self.now = before;
        }
        written
    }

    fn two(&mut self, names: [&str; 2], deep: u32) -> Written<[i64; 2]> {
        let turned = self.pick(2) as usize;
        let (first, x) = self.int(deep);
        let (second, y) = self.int(deep);
        let text = format!("{}: {first}, {}: {second}", names[turned], names[1 - turned]);
        (text, if turned == 0 { [x, y] } else { [y, x] })
    }

    fn index(&mut self, deep: u32) -> Written<usize> {
        let (of, value) = self.int(deep);
        match self.pick(4) {
            0 => {
                let above = self.now.all.iter().filter(|one| **one > 4).count() as i64;
                (format!("near({of} + all.filter(i => i > 4).count())"), near(value + above))
            }
            1 => (format!("near(switch far({of}) {{ case .far(k): k + 1 else: 0 }})"), near(value + 1)),
            _ => (format!("near({of})"), near(value)),
        }
    }

    fn row(&mut self, deep: u32) -> Written<[i64; 2]> {
        if self.pick(2) == 0 {
            let (given, row) = self.two(["a", "b"], deep);
            return (format!("Row({given})"), row);
        }
        let row = self.now.row;
        match self.pick(2) {
            0 => {
                let (given, row) = self.two(["a", "b"], deep);
                (format!("({{ ...row, {given} }})"), row)
            }
            _ => {
                let (given, b) = self.int(deep);
                (format!("({{ ...row, b: {given} }})"), [row[0], b])
            }
        }
    }

    fn bool(&mut self, deep: u32) -> Written<bool> {
        let kind = if deep == 0 { 0 } else { self.pick(4) };
        let deep = deep.saturating_sub(1);
        match kind {
            0 | 1 => {
                let ((left, x), (right, y)) = (self.int(deep), self.int(deep));
                (format!("({left} < {right})"), x < y)
            }
            2 => {
                let (left, x) = self.bool(deep);
                let (right, y) = self.unless(x, |this| this.bool(deep));
                (format!("({left} && {right})"), x && y)
            }
            _ => {
                let (left, x) = self.bool(deep);
                let (right, y) = self.unless(!x, |this| this.bool(deep));
                (format!("({left} || {right})"), x || y)
            }
        }
    }

    fn int(&mut self, deep: u32) -> Written<i64> {
        if deep == 0 && self.pick(3) == 0 {
            let at = self.pick(self.names.len() as u64 + 1) as usize;
            if let Some(&(name, first)) = self.names.get(at) {
                let by = self.pick(4) as i64;
                return (format!("f{name}({by})"), by + self.now.twice() - first);
            }
        }
        if deep == 0 {
            return match self.pick(14) {
                7 => {
                    let by = self.pick(4) as i64;
                    (format!("scale({by})"), by + self.now.twice())
                }
                11 => ("all.map(i => wide(i)).sum()".into(), self.now.all.iter().map(|one| self.now.wide(*one)).sum()),
                12 => {
                    let than = self.now.above() + self.now.twice();
                    ("all.filter(i => i > above + twice).count()".into(), self.now.over(than))
                }
                13 => {
                    let than = self.now.wide(2);
                    ("all.filter(i => all.any(j => j == i && i > wide(2))).count()".into(), self.now.over(than))
                }
                8 => ("by()".into(), self.now.twice() + self.now.sum()),
                9 => ("over()".into(), self.now.over(self.now.twice())),
                10 => ("scaled()".into(), 2 * self.now.twice() + self.now.above()),
                4 => ("twice".into(), self.now.twice()),
                5 => ("sum".into(), self.now.sum()),
                6 => ("above".into(), self.now.above()),
                0 => ("n".into(), self.now.n),
                1 => ("total".into(), self.now.total),
                2 => ("row.b".into(), self.now.row[1]),
                _ => {
                    let value = self.pick(7) as i64;
                    (value.to_string(), value)
                }
            };
        }
        let deep = deep - 1;
        match self.pick(10) {
            0..=2 => {
                let (by, value) = self.int(deep);
                self.now.n += value;
                self.save(self.now.n);
                (format!("add({by})"), self.now.n)
            }
            3 => {
                let (given, [a, b]) = self.two(["a", "b"], deep);
                self.now.n += a;
                self.save(b);
                (format!("both({given})"), if a > b { a - b } else { a + b })
            }
            4 => {
                let ((left, x), (right, y)) = (self.int(deep), self.int(deep));
                (format!("({left} - {right})"), x - y)
            }
            5 => {
                let (row, [a, _]) = self.row(deep);
                (format!("{row}.a"), a)
            }
            6 => {
                let all = self.now.all.clone();
                let (at, value) = self.index(deep);
                (format!("all[{at}]"), all[value])
            }
            7 => {
                let (test, is) = self.bool(deep);
                let (then, x) = self.unless(is, |this| this.int(deep));
                let (otherwise, y) = self.unless(!is, |this| this.int(deep));
                (format!("({test} ? {then} : {otherwise})"), if is { x } else { y })
            }
            8 => {
                let (by, value) = self.int(deep);
                self.save(value);
                let (otherwise, other) = self.unless(value <= 5, |this| this.int(deep));
                (format!("(found({by}) ?? {otherwise})"), if value > 5 { value } else { other })
            }
            _ => {
                let ((first, x), (second, y), (at, index)) = (self.int(deep), self.int(deep), self.index(deep));
                (format!("[{first}, {second}, 8][{at}]"), [x, y, 8][index])
            }
        }
    }

    fn statement(&mut self, deep: u32) -> String {
        match self.pick(if deep == 0 { 12 } else { 19 }) {
            10 => {
                self.named += 1;
                let name = self.named;
                self.names.push((name, self.now.sum()));
                format!("let k{name} = sum\nlet f{name}: (int) => int = x => x + twice - k{name}")
            }
            11 => {
                let ((at, index), (by, value)) = (self.index(2), self.int(2));
                self.now.n += value;
                self.now.all[index] = value * 2;
                format!("all[{at}] = await later({by})")
            }
            0 => {
                let (text, value) = self.int(3);
                self.now.total = value;
                format!("total = {text}")
            }
            1 => {
                let before = self.now.n;
                let (text, value) = self.int(2);
                self.now.n = before + value;
                format!("n += {text}")
            }
            2 => {
                let ((at, index), (text, value)) = (self.index(2), self.int(2));
                self.now.all[index] = value;
                format!("all[{at}] = {text}")
            }
            3 => {
                let (at, index) = self.index(2);
                let before = self.now.all[index];
                let (text, value) = self.int(2);
                self.now.all[index] = before + value;
                format!("all[{at}] += {text}")
            }
            4 => {
                let (at, index) = self.index(2);
                self.now.ons[index] = !self.now.ons[index];
                format!("ons[{at}].toggle()")
            }
            5 if self.pick(2) == 0 => {
                let ((at, index), (text, value)) = (self.index(2), self.int(2));
                self.now.all.insert(index, value);
                format!("all.insert(at: {at}, {text})")
            }
            5 => {
                let ((text, value), (at, index)) = (self.int(2), self.index(2));
                self.now.all.insert(index, value);
                format!("all.insert({text}, at: {at})")
            }
            6 => {
                let turned = self.pick(2) == 0;
                let ((first, x), (second, y)) = (self.index(2), self.index(2));
                let (from, before) = if turned { (y, x) } else { (x, y) };
                let moved = self.now.all.remove(from);
                self.now.all.insert(if before > from { before - 1 } else { before }, moved);
                let names = if turned { ["before", "from"] } else { ["from", "before"] };
                format!("all.move({}: {first}, {}: {second})", names[0], names[1])
            }
            7 => {
                let (given, [a, b]) = self.two(["a", "b"], 2);
                writeln!(self.now.did, "emit two[Int({a}), Int({b})]").unwrap();
                format!("emit two({given})")
            }
            8 => {
                let (text, row) = self.row(2);
                self.now.row = row;
                format!("row = {text}")
            }
            9 if self.pick(3) == 0 => "await sleep(0.1)".into(),
            9 if self.pick(3) == 0 => {
                self.now.n += self.now.twice();
                self.save(self.now.sum());
                "grow()".into()
            }
            9 if self.is_part && self.pick(3) == 0 => {
                let Expected { all, other, .. } = &mut self.now;
                std::mem::swap(all, other);
                "emit turn()".into()
            }
            9 => {
                let (by, value) = self.int(2);
                self.now.n += value;
                self.save(self.now.sum());
                format!("grow({by})")
            }
            14 => {
                let runs = self.pick(2) == 1;
                let body = self.unless(runs, |this| this.statements(deep - 1));
                format!("for one in range({}) {{\n{body}}}", i64::from(runs))
            }
            15 => format!("try {{\n{}}} catch {{ n = 1000 }}", self.statements(deep - 1)),
            16 => format!("withAnimation(.easeOut(0.1)) {{\n{}}}", self.statements(deep - 1)),
            _ => {
                let (test, is) = self.bool(2);
                let then = self.unless(is, |this| this.statements(deep - 1));
                let otherwise = self.unless(!is, |this| this.statements(deep - 1));
                format!("if {test} {{\n{then}}} else {{\n{otherwise}}}")
            }
        }
    }

    fn statements(&mut self, deep: u32) -> String {
        let names = self.names.len();
        let written = (0..1 + self.pick(3)).map(|_| self.statement(deep) + "\n").collect();
        self.names.truncate(names);
        written
    }
}

fn list<T>(all: impl IntoIterator<Item = T>, value: impl Fn(T) -> Value) -> Value {
    Value::list(all.into_iter().map(value).collect::<Vec<_>>())
}

const VALUES: &str = "
    let twice = n * 2
    let sum = twice + row.b + twice
    let above = all.filter(i => i > sum).count()";

const PARTS: &str = "
    let scale: (int) => int = x => x + twice
    func by(x: int = twice) -> int = x + sum
    func over(than: int = twice) -> int = all.filter(i => i > than).count()
    func scaled() -> int = scale(twice) + above
    func wide(x: int) -> int = x * 2 + above * 2 + sum * 3 - x - above - sum
    func grow(by: int = twice) { n += by; save(sum) }
    async func later(by: int) -> int { await sleep(0.1); n += by; return by * 2 }
    func near(of: int) -> int { return of.abs() % 3 }
    func far(of: int) -> Way { return .far(of) }
    func add(by: int) -> int { n += by; save(n); return n }
    func both(a: int, b: int) -> int { n += a; save(b); if a > b { return a - b }; return a + b }
    func found(by: int) -> int? { save(by); if by > 5 { return by }; return nil }";

fn source(action: &str, is_part: bool, is_shown: bool, is_given: bool) -> String {
    let shown = if is_shown { "Text(\"\\(twice) \\(twice) \\(sum) \\(sum) \\(above) \\(above)\")" } else { "" };
    let views = format!("VStack {{ {shown} Text(\"Go\").onTap {{\n{action}}} }}");
    let states = "event two(a: int, b: int)
        state n = 1 state total = 0 state row = Row(a: 1, b: 2) state ons = [false, false, false]";
    let types = "type Row { a: int, b: int } enum Way { up, far(int) }";
    if is_part {
        let places = if is_shown { "Text(\"\\(place) \\(place)\")" } else { "" };
        let (takes, own, around, given) = if is_given {
            let above = "lists[1 - place].filter(i => i > sum).count()";
            let around = VALUES.lines().take(3).collect::<Vec<_>>().join("\n");
            (", twice: int, sum: int, above: int", "", around, format!(", twice: twice, sum: sum, above: {above}"))
        } else {
            ("", VALUES, String::new(), String::new())
        };
        format!(
            "{types}
            component Part($n: int, $total: int, $row: Row, $all: [int], $ons: [bool]{takes}) {{
                event two(a: int, b: int) event turn()
                {own}
                {PARTS}
                {views}
            }}
            component Main {{
                {states} state lists = [[4, 5, 6], [7, 1, 30]] state at = 0
                let place = (at + 1) % 2
                {around}
                {places}
                Part($n, $total, $row, all: $lists[1 - place], $ons{given}).onTwo {{ a, b => emit two(a: a, b: b) }}.onTurn {{ at = 1 - at }}
            }}"
        )
    } else {
        format!("{types} component Main {{ {states} state all = [4, 5, 6] {VALUES} {PARTS} {views} }}")
    }
}

#[test]
fn random_actions_do_what_is_written_from_left_to_right() {
    for seed in 1..=PROGRAMS {
        let (is_part, is_shown) = (seed % 2 == 0, seed % 4 < 2);
        let start = Expected {
            n: 1,
            total: 0,
            row: [1, 2],
            all: vec![4, 5, 6],
            other: vec![7, 1, 30],
            ons: [false; 3],
            did: String::new(),
        };
        let mut program = Program {
            random: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15),
            is_part,
            now: start,
            names: Vec::new(),
            named: 0,
        };
        let action = program.statements(2);
        let mut page = whole(&source(&action, is_part, is_shown, seed % 8 < 4));
        page.click("Go");
        for _ in 0..action.matches("await").count() {
            page.wait(0.11);
        }
        let Expected { n, total, row, all, other, ons, did } = program.now;
        assert_eq!(page.did(), did, "{seed}\n{action}");
        let Value::Record(shown) = state(&page, "row") else { panic!("no row") };
        let numbers = [
            state(&page, "n"),
            state(&page, "total"),
            shown.get("a").unwrap().clone(),
            shown.get("b").unwrap().clone(),
        ];
        assert_eq!(numbers, [n, total, row[0], row[1]].map(Value::Int), "{seed}\n{action}");
        let all = list(all, Value::Int);
        if is_part {
            let at = if state(&page, "at") == Value::Int(0) { 0 } else { 1 };
            let mut lists = [list(other.clone(), Value::Int), list(other, Value::Int)];
            lists[at] = all;
            assert_eq!(state(&page, "lists"), Value::list(lists.to_vec()), "{seed}\n{action}");
        } else {
            assert_eq!(state(&page, "all"), all, "{seed}\n{action}");
        }
        assert_eq!(state(&page, "ons"), list(ons, Value::Bool), "{seed}\n{action}");
    }
}
