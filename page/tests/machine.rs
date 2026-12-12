use std::rc::Rc;

use loom_page::machine::{Machine, Program};
use loom_page::{BinaryOp, Builtin, Expr, Instr, Record, UnaryOp, Value, vm};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const NAMES: [&str; 6] = ["a", "b", "x", "count", "upper", "first"];

const BINARY: [BinaryOp; 14] = [
    BinaryOp::Add,
    BinaryOp::Sub,
    BinaryOp::Mul,
    BinaryOp::Div,
    BinaryOp::Mod,
    BinaryOp::Eq,
    BinaryOp::Ne,
    BinaryOp::Lt,
    BinaryOp::Le,
    BinaryOp::Gt,
    BinaryOp::Ge,
    BinaryOp::And,
    BinaryOp::Or,
    BinaryOp::Coalesce,
];

const CALLS: [Builtin; 10] = [
    Builtin::Count,
    Builtin::Str,
    Builtin::Upper,
    Builtin::Sum,
    Builtin::Sort,
    Builtin::Join,
    Builtin::Range,
    Builtin::Reverse,
    Builtin::Min,
    Builtin::Contains,
];

fn record(pairs: &[(&str, Value)]) -> Value {
    Value::Record(Record::from_pairs(pairs.iter().map(|(k, v)| (Rc::from(*k), v.clone()))))
}

fn value(random: &mut Random) -> Value {
    match random.below(12) {
        0 => Value::Null,
        1 => Value::Bool(random.chance(50)),
        2 => Value::Int(random.below(7) as i64 - 3),
        3 => Value::Int(i64::MAX - random.below(2) as i64),
        4 => Value::Double([0.5, -0.0, 1e300, f64::NAN, 2.0][random.below(5)]),
        5 => Value::string(["", "ab", "Ünï", "3"][random.below(4)]),
        6 => Value::string(&"long text ".repeat(1 + random.below(40))),
        7 => Value::list((0..random.below(5)).map(|i| Value::Int(i as i64)).collect()),
        8 => Value::list((0..random.below(3000)).map(|i| Value::Int(i as i64)).collect()),
        9 => record(&[("a", Value::Int(1)), ("x", Value::string("y"))]),
        10 => record(&[("b", Value::Double(2.5)), ("count", Value::Int(4))]),
        _ => Value::list(vec![Value::string("p"), Value::string("q")]),
    }
}

fn leaf(random: &mut Random, code: &mut Vec<Instr>) {
    let i = random.below(5) as i32 - 1;
    code.push(match random.below(6) {
        0 | 1 => Instr::Push(value(random)),
        2 => Instr::Slot(i),
        3 => Instr::Local(i),
        4 => Instr::LocalField(i, NAMES[random.below(NAMES.len())].into()),
        _ => Instr::LocalIndex(i, random.below(3) as i32 - 1),
    });
}

fn expensive(random: &mut Random, code: &mut Vec<Instr>) {
    if random.chance(50) {
        code.push(Instr::Push(Value::string(&"a".repeat(4_000 + random.below(96)))));
        code.push(Instr::Push(Value::string(&"a".repeat(14))));
        code.push(Instr::Call(Builtin::RegexMatches, 2));
    } else {
        code.push(Instr::Push(Value::Int(90_000 + random.below(20_000) as i64)));
        code.push(Instr::Call(Builtin::Range, 1));
    }
}

fn expr(random: &mut Random, code: &mut Vec<Instr>, depth: usize) {
    if depth == 0 {
        return leaf(random, code);
    }
    match random.below(12) {
        0 => leaf(random, code),
        1 => expensive(random, code),
        2 => {
            expr(random, code, depth - 1);
            code.push(Instr::Unary(if random.chance(50) { UnaryOp::Not } else { UnaryOp::Neg }));
        }
        3 | 4 => {
            expr(random, code, depth - 1);
            expr(random, code, depth - 1);
            code.push(Instr::Binary(BINARY[random.below(BINARY.len())]));
        }
        5 => {
            expr(random, code, depth - 1);
            code.push(Instr::Field(NAMES[random.below(NAMES.len())].into()));
        }
        6 => {
            expr(random, code, depth - 1);
            expr(random, code, depth - 1);
            code.push(Instr::Index);
        }
        7 => {
            expr(random, code, depth - 1);
            let jump = code.len();
            code.push(Instr::JumpIfFalse(0));
            expr(random, code, depth - 1);
            let skip = code.len();
            code.push(Instr::Jump(0));
            code[jump] = Instr::JumpIfFalse(code.len() as i32);
            expr(random, code, depth - 1);
            code[skip] = Instr::Jump(code.len() as i32);
        }
        8 => {
            let n = random.below(4);
            for _ in 0..n {
                expr(random, code, depth - 1);
            }
            code.push(Instr::Call(CALLS[random.below(CALLS.len())], (n + random.below(2)) as u8));
        }
        9 => {
            let n = random.below(4);
            for _ in 0..n {
                expr(random, code, depth - 1);
            }
            code.push(match random.below(3) {
                0 => Instr::Concat(n as u16),
                1 => Instr::MakeList(n as u16),
                _ => Instr::MakeRecord((0..n).map(|_| Rc::from(NAMES[random.below(3)])).collect()),
            });
        }
        10 => {
            let n = random.below(3);
            for _ in 0..n {
                expr(random, code, depth - 1);
            }
            code.push(Instr::Host(0, n as u8));
        }
        _ => {
            expr(random, code, depth - 1);
            expr(random, code, depth - 1);
            code.push(Instr::Binary(BinaryOp::Add));
        }
    }
}

fn program(random: &mut Random) -> Vec<Instr> {
    let mut code = Vec::new();
    if random.chance(40) {
        code.push(Instr::Push(Value::string(&"a".repeat(4_000))));
        code.push(Instr::Push(Value::string(&"a".repeat(14))));
        code.push(Instr::Call(Builtin::RegexMatches, 2));
        code.push(Instr::Push(Value::string(&"a".repeat(3_985 + random.below(30)))));
        code.push(Instr::Push(Value::string(&"a".repeat(9))));
        code.push(Instr::Call(Builtin::RegexMatches, 2));
    }
    if random.chance(25) {
        let size = random.below(4) as u8;
        code.push(Instr::Frame(size));
        for _ in 0..random.below(3) {
            expr(random, &mut code, 2);
            code.push(Instr::Store(random.below(size as usize + 1) as u8));
        }
    }
    let depth = 1 + random.below(4);
    expr(random, &mut code, depth);
    if random.chance(10) {
        let at = random.below(code.len() + 1);
        let extra = match random.below(5) {
            0 => Instr::Binary(BINARY[random.below(BINARY.len())]),
            1 => Instr::Store(0),
            2 => Instr::Call(Builtin::Count, 3),
            3 => Instr::Jump(-1),
            _ => Instr::MakeList(3),
        };
        code.insert(at, extra);
    }
    code
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Double(x), Value::Double(y)) => x.to_bits() == y.to_bits(),
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| same(p, q)),
        (Value::Record(x), Value::Record(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|((k, p), (l, q))| k == l && same(p, q))
        }
        _ => a == b,
    }
}

#[test]
fn the_machine_matches_the_stack_machine() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut prepared = 0;
    let mut limited = 0;
    let runs = 4_000;
    for run in 0..runs {
        let code = program(&mut random);
        let exprs = vec![Expr::new(code.clone())];
        let compiled = Program::prepare(&exprs);
        prepared += usize::from(compiled.is_prepared(0));
        let mut machine = Machine::new(&compiled);
        let mut stack = Vec::new();
        for _ in 0..3 {
            let slots: Vec<Value> = (0..4).map(|_| value(&mut random)).collect();
            let locals: Vec<Value> = (0..random.below(6)).map(|_| value(&mut random)).collect();
            let mut expected_work = 0;
            let expected = vm::eval_in(&exprs[0], &slots, &locals, &exprs, &mut expected_work, &mut stack);
            let mut work = 0;
            let actual = machine.eval(&compiled, &exprs, 0, &slots, &locals, &mut work);
            limited += usize::from(expected_work > vm::STEP_LIMIT);
            assert!(
                same(&expected, &actual) && expected_work == work,
                "run {run}: {code:?}\nslots {slots:?}\nlocals {locals:?}\nexpected {expected:?} in {expected_work}, got {actual:?} in {work}"
            );
        }
    }
    assert!(prepared > runs * 3 / 4, "only {prepared} of {runs} prepared");
    assert!(limited > runs / 4, "only {limited} runs reached the step limit");
}
