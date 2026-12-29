use std::rc::Rc;

use loom_page::{BinaryOp, Builtin, EachOp, Expr as Code, Instr, PropKey, PropValue, Record, UnaryOp, Value, vm};

use super::checked::{self, AppName, Expr, ExprKind, Type};
use super::made::field_s_name;
use super::measure::{calls, held, may_fail};
use super::scope::{Bound, Part, Scope};
use super::{MOST_LOCALS, Result, Writer, later, too_long};
use crate::next::place::Place;

pub(super) const LONGEST_CODE: usize = 4096;
const TOGETHER: usize = 64;
const MOST_NESTED: usize = 512;
const MOST_TWICE: usize = 24;
const MOST_EMITTED: usize = 32_768;
const EXACT: f64 = 9_007_199_254_740_992.0;

const ENUM: &str = "$enum";
const CASE: &str = "$case";
const HOLDS: &str = "$payload";

pub(super) fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < EXACT { Value::Int(n as i64) } else { Value::Double(n) }
}

pub(super) fn shortened(value: Value) -> Value {
    match value {
        Value::List(all) => Value::list(all.iter().cloned().map(shortened).collect()),
        Value::Record(fields) => Value::Record(Record::from_pairs(
            fields.iter().map(|(name, value)| (name.clone(), shortened(value.clone()))),
        )),
        Value::Double(n) => number(n),
        _ => value,
    }
}

pub(super) fn color(rgba: u32) -> Value {
    let text = if rgba & 0xff == 0xff { format!("#{:06x}", rgba >> 8) } else { format!("#{rgba:08x}") };
    Value::string(&text)
}

pub(super) fn record(names: &[&str]) -> Instr {
    Instr::MakeRecord(names.iter().map(|name| Rc::from(*name)).collect())
}

pub(super) fn seconds(milliseconds: Instr) -> Vec<Instr> {
    vec![milliseconds, Instr::Push(Value::Int(1000)), Instr::Binary(BinaryOp::Div)]
}

fn is_percentage(e: &Expr) -> bool {
    *e.ty.unwrapped() == Type::Percent
}

fn fixed(code: &[Instr]) -> Option<&Value> {
    match code {
        [Instr::Push(value)] => Some(value),
        _ => None,
    }
}

impl<'a> Writer<'a> {
    pub(super) fn value(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<PropValue> {
        let code = self.code(e, scope)?;
        Ok(self.settled(code))
    }

    pub(super) fn value_of(&mut self, key: PropKey, e: &'a Expr, scope: &Scope<'a>) -> Result<PropValue> {
        if key.is_size() { self.size(e, scope) } else { self.value(e, scope) }
    }

    pub(super) fn looped(&mut self, list: &'a Expr, scope: &Scope<'a>) -> Result<PropValue> {
        let code = self.code(list, scope)?;
        Ok(match self.folded(&code) {
            Some(value) => PropValue::Constant(value),
            None => PropValue::Expr(self.intern(code)),
        })
    }

    pub(super) fn expression(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<i32> {
        let code = self.code(e, scope)?;
        Ok(self.kept(code))
    }

    pub(super) fn code(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let mut code = Vec::new();
        self.emit(e, scope, &mut code)?;
        if code.len() > LONGEST_CODE { Err(too_long(e.place)) } else { Ok(code) }
    }

    pub(super) fn constant(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<Option<Value>> {
        let code = self.code(e, scope)?;
        Ok(self.folded(&code))
    }

    pub(super) fn settled(&mut self, code: Vec<Instr>) -> PropValue {
        match self.folded(&code) {
            Some(value) => PropValue::Constant(shortened(value)),
            None => PropValue::Expr(self.intern(code)),
        }
    }

    pub(super) fn kept(&mut self, code: Vec<Instr>) -> i32 {
        match self.folded(&code) {
            Some(value) => self.intern(vec![Instr::Push(value)]),
            None => self.intern(code),
        }
    }

    pub(super) fn intern(&mut self, code: Vec<Instr>) -> i32 {
        if let Some(&known) = self.known_exprs.get(&code) {
            return known;
        }
        let index = self.exprs.len() as i32;
        self.known_exprs.insert(code.clone(), index);
        let code = self.faults.unmarked(index, code);
        self.exprs.push(Code::new(code));
        index
    }

    pub(super) fn folded(&mut self, code: &[Instr]) -> Option<Value> {
        if let Some(value) = fixed(code) {
            return Some(value.clone());
        }
        if !self.is_closed(code, i32::MAX, vm::CALL_DEPTH_LIMIT) {
            return None;
        }
        self.worked_out(code)
    }

    fn is_closed_body(&mut self, index: i32, lowest: i32, depth: usize) -> bool {
        if self.open_functions.contains(&index) {
            return false;
        }
        if let Some(&known) = self.known_closed.get(&(index, lowest)) {
            return known;
        }
        let code = self.exprs[index as usize].code.clone();
        let is_closed = self.is_closed(&code, lowest, depth);
        if self.open_functions.is_empty() {
            self.known_closed.insert((index, lowest), is_closed);
        }
        is_closed
    }

    fn is_closed(&mut self, code: &[Instr], lowest: i32, depth: usize) -> bool {
        let Some(depth) = depth.checked_sub(1) else { return false };
        code.iter().all(|instr| match *self.faults.beneath(instr) {
            Instr::Slot(_) | Instr::PageSlot(_) | Instr::Host(..) | Instr::Lifted(..) => false,
            Instr::Local(local) | Instr::LocalField(local, _) | Instr::LocalIndex(local, _) => local >= lowest,
            Instr::Call(builtin, _) => !builtin.needs_environment(),
            Instr::Apply(index, _) => self.is_closed_body(index, 0, depth),
            Instr::Each(_, index, base) => self.is_closed_body(index, lowest.min(i32::from(base)), depth),
            _ => true,
        })
    }

    pub(super) fn emit(&mut self, e: &'a Expr, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        if self.nested == MOST_NESTED || code.len() > LONGEST_CODE {
            return Err(too_long(e.place));
        }
        self.emitted = if self.nested == 0 { 0 } else { self.emitted + 1 };
        if self.emitted > MOST_EMITTED {
            return Err(too_long(e.place));
        }
        self.nested += 1;
        let emitted = self.emit_parts(e, scope, code);
        self.nested -= 1;
        emitted
    }

    fn emit_parts(&mut self, e: &'a Expr, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        match &e.kind {
            ExprKind::Join(parts) => self.join(parts, scope, code),
            ExprKind::List(items) => self.list(items, scope, code),
            ExprKind::Dictionary(pairs) => self.dictionary(e, pairs, scope, code),
            ExprKind::Record(fields) => self.fields_of(e, fields, scope, code),
            ExprKind::Copy { of, changes } => self.copy(of, changes, scope, code),
            ExprKind::Case { name, holds: Some(holds) } => self.case(e, name, holds, scope, code),
            ExprKind::Make { choice, given } => self.make(e, *choice, given, scope, code),
            ExprKind::Local(local) => {
                let Some(bound) = scope.bound(*local) else { return Err(later(e.place, "This name")) };
                self.emit_bound(&bound, scope.count, e.place, code)
            }
            ExprKind::Constant(id) if self.constants[id.0 as usize].is_none() => {
                self.emit(&self.page.constant(*id).value, &Scope::empty().at(scope.count), code)
            }
            ExprKind::Field { of, name, .. } => match self.part_of(e, scope) {
                Some(part) => self.part(&part, e.place, code),
                None => self.field(of, name, scope, code),
            },
            ExprKind::Index { of, at } | ExprKind::Key { of, at } => {
                self.emit(of, scope, code)?;
                self.emit(at, scope, code)?;
                let is_key = matches!(e.kind, ExprKind::Key { .. });
                let place = if is_key { None } else { self.place_of_index(at, scope) };
                code.push(self.subscript(place));
                Ok(())
            }
            ExprKind::Widen(of) => self.emit(of, scope, code),
            ExprKind::Unary(UnaryOp::Neg, _) | ExprKind::Binary(BinaryOp::Mul, ..) if is_percentage(e) => {
                let start = code.len();
                self.percentage(e, 1.0, scope, code)?;
                code.push(Instr::Push(Value::string("%")));
                self.gather(start, 2, Instr::Concat(2), code);
                Ok(())
            }
            ExprKind::Unary(op, of) => {
                let start = code.len();
                self.emit(of, scope, code)?;
                self.gather(start, 1, Instr::Unary(*op), code);
                Ok(())
            }
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, scope, code),
            ExprKind::Choose { condition, then, otherwise } => {
                let start = code.len();
                self.emit(condition, scope, code)?;
                self.choose(
                    start,
                    code,
                    |this, code| this.emit(then, scope, code),
                    |this, code| this.emit(otherwise, scope, code),
                )
            }
            ExprKind::Switch(switch) => {
                if self.is_plain(&switch.value, scope) {
                    let subject = Rc::new(Bound::Given(&switch.value, scope.clone()));
                    return self.cases_of(switch, &subject, 0, scope, code);
                }
                self.emit(&switch.value, scope, code)?;
                self.once(scope, code, e, |this, scope, local, code| {
                    this.cases_of(switch, &Rc::new(Bound::Local(local)), 0, scope, code)
                })
            }
            ExprKind::Call { what, given } => self.call(e, *what, given, scope, code),
            _ => {
                let instr = self.plain(e)?;
                code.push(instr);
                if let ExprKind::App { kind: AppName::String, .. } = e.kind {
                    code.push(Instr::Call(Builtin::L10n, 1));
                }
                Ok(())
            }
        }
    }

    fn plain(&mut self, e: &'a Expr) -> Result<Instr> {
        Ok(Instr::Push(match &e.kind {
            ExprKind::Nil => Value::Null,
            ExprKind::Bool(is) => Value::Bool(*is),
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::Number(n) => Value::Double(*n),
            ExprKind::Percent(n) => Value::string(&format!("{}%", number(*n).text())),
            ExprKind::Pixels(points) => return Ok(self.pixels(*points)),
            ExprKind::Color(rgba) => color(*rgba),
            ExprKind::Text(name) | ExprKind::Case { name, .. } | ExprKind::App { name, .. } => Value::string(name),
            ExprKind::Cases => self.cases(&e.ty),
            ExprKind::Constant(id) => self.constants[id.0 as usize].clone().unwrap_or(Value::Null),
            ExprKind::Environment(name) => return self.environment(e, *name),
            ExprKind::Lambda { .. } => return Err(later(e.place, "A function as a value")),
            _ => return Err(later(e.place, "This")),
        }))
    }

    fn fields_of(&mut self, e: &'a Expr, fields: &'a [Expr], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let start = code.len();
        self.each(fields, scope, code)?;
        let names: Vec<&str> = self.fields(&e.ty);
        self.gather(start, fields.len(), record(&names), code);
        Ok(())
    }

    fn copy(
        &mut self,
        of: &'a Expr,
        changes: &'a [(String, Expr)],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        self.emit(of, scope, code)?;
        let start = code.len();
        changes.iter().try_for_each(|(_, value)| self.emit(value, scope, code))?;
        let names: Vec<&str> = changes.iter().map(|(name, _)| field_s_name(&of.ty, name)).collect();
        self.gather(start, changes.len(), record(&names), code);
        code.push(Instr::Call(Builtin::MergeRecord, 2));
        Ok(())
    }

    fn case(
        &mut self,
        e: &'a Expr,
        name: &str,
        holds: &'a Expr,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let start = code.len();
        let of = self.page.written(e.ty.unwrapped());
        code.extend([Instr::Push(Value::string(&of)), Instr::Push(Value::string(name))]);
        self.emit(holds, scope, code)?;
        self.gather(start, 3, record(&[ENUM, CASE, HOLDS]), code);
        Ok(())
    }

    pub(super) fn emit_bound(
        &mut self,
        bound: &Bound<'a>,
        count: i32,
        place: Place,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        match bound {
            Bound::State(slot) => {
                if self.in_milliseconds.contains(slot) {
                    code.extend(seconds(Instr::Slot(*slot)));
                } else {
                    code.push(Instr::Slot(*slot));
                }
            }
            Bound::Follows(slot, ..) => code.push(Instr::Slot(*slot)),
            Bound::Local(local) | Bound::Held(local, ..) | Bound::Part(.., Some(local)) => {
                code.push(Instr::Local(*local));
            }
            Bound::Lost => return Err(later(place, "A row's value in this block")),
            Bound::Fixed(value) => code.push(Instr::Push(value.clone())),
            Bound::Given(e, scope) => self.emit(e, &scope.at(count), code)?,
            Bound::Payload(of) => {
                self.emit_bound(of, count, place, code)?;
                code.push(Instr::Field(HOLDS.into()));
            }
            Bound::Part(target, scope, None) => self.emit_target(target, &scope.at(count), code)?,
            Bound::Event(part) => self.part(part, place, code)?,
        }
        Ok(())
    }

    fn part(&self, part: &Part, place: Place, code: &mut Vec<Instr>) -> Result<()> {
        match part {
            Part::Code(part) => code.extend(part.iter().cloned()),
            Part::Missing => return Err(later(place, "This part of the event")),
            Part::Parts(parts) => {
                parts.iter().try_for_each(|(_, part)| self.part(part, place, code))?;
                code.push(record(&parts.iter().map(|(name, _)| *name).collect::<Vec<_>>()));
            }
        }
        Ok(())
    }

    pub(super) fn keeps_frames_whole(&self, target: &checked::Target) -> Result<()> {
        let local = self.page.local(target.local);
        let mut ty = local.ty.unwrapped().clone();
        for step in &target.steps {
            ty = match (step, &ty) {
                (checked::Step::Field(name), Type::BuiltIn("Frame")) if name == "x" || name == "y" => {
                    return Err(later(local.place, "A change of a frame's place"));
                }
                (checked::Step::Field(name), Type::Declared(id)) => match &self.page.declared(*id).shape {
                    checked::Shape::Record(fields) => match fields.iter().find(|field| field.name == *name) {
                        Some(field) => field.ty.unwrapped().clone(),
                        None => return Ok(()),
                    },
                    checked::Shape::Enum(_) => return Ok(()),
                },
                (checked::Step::Index(_), Type::List(of)) | (checked::Step::Key(_), Type::Dictionary(of)) => {
                    of.unwrapped().clone()
                }
                _ => return Ok(()),
            };
        }
        Ok(())
    }

    pub(super) fn emit_target(
        &mut self,
        target: &'a checked::Target,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let Some(bound) = scope.bound(target.local) else {
            return Err(later(self.page.local(target.local).place, "This name"));
        };
        self.keeps_frames_whole(target)?;
        self.emit_bound(&bound, scope.count, self.page.local(target.local).place, code)?;
        for step in &target.steps {
            match step {
                checked::Step::Field(name) => code.push(Instr::Field(name.as_str().into())),
                checked::Step::Index(at) => {
                    self.emit(at, scope, code)?;
                    let place = self.place_of_index(at, scope);
                    code.push(self.subscript(place));
                }
                checked::Step::Key(at) => {
                    self.emit(at, scope, code)?;
                    code.push(Instr::Index);
                }
            }
        }
        Ok(())
    }

    fn each(&mut self, parts: &'a [Expr], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        parts.iter().try_for_each(|part| self.emit(part, scope, code))
    }

    pub(super) fn gather(&mut self, start: usize, parts: usize, instr: Instr, code: &mut Vec<Instr>) {
        let is_fixed = code.len() == start + parts && code[start..].iter().all(|part| matches!(part, Instr::Push(_)));
        code.push(instr);
        if is_fixed && let Some(value) = self.folded(&code[start..]) {
            code.truncate(start);
            code.push(Instr::Push(value));
        }
    }

    pub(super) fn part_of_whole(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<PropValue> {
        let mut code = Vec::new();
        self.percentage(e, 100.0, scope, &mut code)?;
        if code.len() > LONGEST_CODE { Err(too_long(e.place)) } else { Ok(self.settled(code)) }
    }

    fn percentage(&mut self, e: &'a Expr, whole: f64, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let start = code.len();
        match &e.kind {
            ExprKind::Percent(part) => code.push(Instr::Push(number(part / whole))),
            ExprKind::Unary(UnaryOp::Neg, of) => {
                self.percentage(of, whole, scope, code)?;
                self.gather(start, 1, Instr::Unary(UnaryOp::Neg), code);
            }
            ExprKind::Binary(BinaryOp::Mul, a, b) => {
                for side in [a, b] {
                    if is_percentage(side) {
                        self.percentage(side, whole, scope, code)?;
                    } else {
                        self.emit(side, scope, code)?;
                    }
                }
                self.gather(start, 2, Instr::Binary(BinaryOp::Mul), code);
            }
            ExprKind::Choose { condition, then, otherwise } => {
                self.emit(condition, scope, code)?;
                self.choose(
                    start,
                    code,
                    |this, code| this.percentage(then, whole, scope, code),
                    |this, code| this.percentage(otherwise, whole, scope, code),
                )?;
            }
            _ => {
                self.emit(e, scope, code)?;
                code.extend(["%", ""].map(|text| Instr::Push(Value::string(text))));
                self.gather(start, 3, Instr::Call(Builtin::Replace, 3), code);
                self.gather(start, 1, Instr::Call(Builtin::ParseDouble, 1), code);
                if whole != 1.0 {
                    code.push(Instr::Push(Value::Double(whole)));
                    self.gather(start, 2, Instr::Binary(BinaryOp::Div), code);
                }
            }
        }
        Ok(())
    }

    fn join(&mut self, parts: &'a [Expr], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let mut count = 0;
        for some in parts.chunks(TOGETHER) {
            self.each(some, scope, code)?;
            count += some.len();
            if count > TOGETHER {
                code.push(Instr::Concat(count as u16));
                count = 1;
            }
        }
        if count != 1 || parts.len() == 1 {
            code.push(Instr::Concat(count as u16));
        }
        Ok(())
    }

    fn list(&mut self, items: &'a [Expr], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        if items.is_empty() {
            code.push(Instr::MakeList(0));
        }
        for (n, some) in items.chunks(TOGETHER).enumerate() {
            let start = code.len();
            self.each(some, scope, code)?;
            self.gather(start, some.len(), Instr::MakeList(some.len() as u16), code);
            if n > 0 {
                code.push(Instr::Binary(BinaryOp::Add));
            }
        }
        Ok(())
    }

    fn dictionary(
        &mut self,
        e: &'a Expr,
        pairs: &'a [(Expr, Expr)],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let mut names = Vec::with_capacity(pairs.len());
        for (key, _) in pairs {
            let Some(Value::String(name)) = self.constant(key, scope)? else {
                return Err(later(e.place, "A dictionary with a key that is worked out"));
            };
            names.push(name);
        }
        let start = code.len();
        pairs.iter().try_for_each(|(_, value)| self.emit(value, scope, code))?;
        self.gather(start, pairs.len(), Instr::MakeRecord(names.into()), code);
        Ok(())
    }

    fn fields(&self, ty: &Type) -> Vec<&'a str> {
        let Type::Declared(id) = ty.unwrapped() else { return Vec::new() };
        match &self.page.declared(*id).shape {
            checked::Shape::Record(fields) => fields.iter().map(|field| field.name.as_str()).collect(),
            checked::Shape::Enum(_) => Vec::new(),
        }
    }

    fn cases(&self, ty: &Type) -> Value {
        let Type::List(of) = ty else { return Value::Null };
        let Type::Declared(id) = **of else { return Value::Null };
        match &self.page.declared(id).shape {
            checked::Shape::Enum(cases) => {
                Value::list(cases.iter().filter(|case| case.holds.is_none()).map(|c| Value::string(&c.name)).collect())
            }
            checked::Shape::Record(_) => Value::Null,
        }
    }

    fn field(&mut self, of: &'a Expr, name: &str, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        if let Some((fields, scope)) = self.written_record(of, scope)
            && let Some(at) = self.fields(&of.ty).iter().position(|field| *field == name)
        {
            return self.emit(&fields[at], &scope, code);
        }
        self.emit(of, scope, code)?;
        code.push(Instr::Field(field_s_name(&of.ty, name).into()));
        Ok(())
    }

    fn part_of(&self, e: &'a Expr, scope: &Scope<'a>) -> Option<Part> {
        match &e.kind {
            ExprKind::Local(local) => match scope.bound(*local)? {
                Bound::Event(part) => Some(part),
                Bound::Given(e, scope) => self.part_of(e, &scope),
                _ => None,
            },
            ExprKind::Field { of, name, .. } => match self.part_of(of, scope)? {
                Part::Parts(parts) => parts.iter().find(|(part, _)| part == name).map(|(_, part)| part.clone()),
                Part::Missing => Some(Part::Missing),
                Part::Code(_) => None,
            },
            _ => None,
        }
    }

    fn written_record(&self, of: &'a Expr, scope: &Scope<'a>) -> Option<(&'a [Expr], Scope<'a>)> {
        match &of.kind {
            ExprKind::Record(fields) => Some((fields, scope.clone())),
            ExprKind::Local(local) => match scope.bound(*local)? {
                Bound::Given(e, given) => self.written_record(e, &given.at(scope.count)),
                _ => None,
            },
            _ => None,
        }
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        a: &'a Expr,
        b: &'a Expr,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        if self.counts_pixels(op, a, b, scope, code)? {
            return Ok(());
        }
        let start = code.len();
        self.emit(a, scope, code)?;
        let push = |value| {
            move |_: &mut Self, code: &mut Vec<Instr>| {
                code.push(Instr::Push(Value::Bool(value)));
                Ok(())
            }
        };
        let taken = |part: Vec<Instr>| {
            move |_: &mut Self, code: &mut Vec<Instr>| {
                let by = code.len() as i32 - start as i32;
                code.extend(part.into_iter().map(|instr| match instr {
                    Instr::Jump(to) => Instr::Jump(to + by),
                    Instr::JumpIfFalse(to) => Instr::JumpIfFalse(to + by),
                    instr => instr,
                }));
                Ok(())
            }
        };
        let taken_from = |local| {
            move |_: &mut Self, code: &mut Vec<Instr>| {
                code.push(Instr::Local(local));
                Ok(())
            }
        };
        let is_new = may_fail(b) && !calls(b);
        match op {
            BinaryOp::And if is_new && !is_surely_a_bool(a) && self.is_quick(&code[start..]) => {
                let a = code[start..].to_vec();
                let b = |this: &mut Self, code: &mut Vec<Instr>| this.emit(b, scope, code);
                self.choose(start, code, b, taken(a))
            }
            BinaryOp::And if is_new && !is_surely_a_bool(a) => self.once(scope, code, b, |this, scope, local, code| {
                code.push(Instr::Local(local));
                let given = taken_from(local);
                this.choose(0, code, |this, code| this.emit(b, scope, code), given)
            }),
            BinaryOp::And if may_fail(b) => {
                self.choose(start, code, |this, code| this.emit(b, scope, code), push(false))
            }
            BinaryOp::Or if may_fail(b) => self.choose(start, code, push(true), |this, code| this.emit(b, scope, code)),
            BinaryOp::Coalesce if is_new && self.is_quick(&code[start..]) => {
                let a = code[start..].to_vec();
                code.push(Instr::Push(Value::Null));
                self.gather(start, 2, Instr::Binary(BinaryOp::Ne), code);
                self.choose(start, code, taken(a), |this, code| this.emit(b, scope, code))
            }
            BinaryOp::Coalesce if may_fail(b) => self.once(scope, code, b, |this, scope, local, code| {
                code.extend([Instr::Local(local), Instr::Push(Value::Null), Instr::Binary(BinaryOp::Ne)]);
                this.choose(0, code, taken_from(local), |this, code| this.emit(b, scope, code))
            }),
            _ => {
                self.emit(b, scope, code)?;
                self.gather(start, 2, Instr::Binary(op), code);
                Ok(())
            }
        }
    }

    fn is_quick(&self, code: &[Instr]) -> bool {
        let is_quick = |instr: &Instr| match self.faults.beneath(instr) {
            Instr::Call(builtin, _) => {
                matches!(builtin, Builtin::First | Builtin::Last | Builtin::Count | Builtin::IsEmpty)
            }
            Instr::Host(..) | Instr::Apply(..) | Instr::Each(..) => false,
            _ => true,
        };
        code.len() <= MOST_TWICE && code.iter().all(is_quick)
    }

    pub(super) fn choose(
        &mut self,
        start: usize,
        code: &mut Vec<Instr>,
        then: impl FnOnce(&mut Self, &mut Vec<Instr>) -> Result<()>,
        otherwise: impl FnOnce(&mut Self, &mut Vec<Instr>) -> Result<()>,
    ) -> Result<()> {
        if let Some(condition) = fixed(&code[start..]).cloned() {
            code.truncate(start);
            return if condition.is_truthy() { then(self, code) } else { otherwise(self, code) };
        }
        let test = code.len();
        code.push(Instr::JumpIfFalse(0));
        then(self, code)?;
        let end = code.len();
        code.push(Instr::Jump(0));
        code[test] = Instr::JumpIfFalse(code.len() as i32);
        otherwise(self, code)?;
        code[end] = Instr::Jump(code.len() as i32);
        Ok(())
    }

    pub(super) fn once(
        &mut self,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
        e: &'a Expr,
        body: impl FnOnce(&mut Self, &Scope<'a>, i32, &mut Vec<Instr>) -> Result<()>,
    ) -> Result<()> {
        let base = scope.count;
        let inner = scope.at(base + EachOp::Map.frame() as i32);
        if inner.count > MOST_LOCALS {
            return Err(too_long(e.place));
        }
        code.push(Instr::MakeList(1));
        let mut inside = Vec::new();
        body(self, &inner, base, &mut inside)?;
        let inside = self.intern(inside);
        let each = self.inner(Instr::Each(EachOp::Map, inside, base as u8), e.place);
        code.extend([each, Instr::Push(Value::Int(0)), Instr::Index]);
        Ok(())
    }

    fn cases_of(
        &mut self,
        switch: &'a checked::Switch<Expr>,
        subject: &Rc<Bound<'a>>,
        at: usize,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let is_last = at + 1 == switch.cases.len() && switch.otherwise.is_none();
        let Some(case) = switch.cases.get(at) else {
            return match &switch.otherwise {
                Some(otherwise) => self.emit(otherwise, scope, code),
                None => {
                    code.push(Instr::Push(Value::Null));
                    Ok(())
                }
            };
        };
        let mut inner = scope.clone();
        if let Some(holds) = held(case) {
            inner.bind(holds, Bound::Payload(subject.clone()));
        }
        if is_last {
            return self.emit(&case.body, &inner, code);
        }
        let start = code.len();
        self.is_case(case, &switch.value.ty, subject, scope.count, code)?;
        self.choose(
            start,
            code,
            |this, code| this.emit(&case.body, &inner, code),
            |this, code| this.cases_of(switch, subject, at + 1, scope, code),
        )
    }

    pub(super) fn is_case<B>(
        &mut self,
        case: &checked::Case<B>,
        ty: &Type,
        subject: &Bound<'a>,
        count: i32,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        for (n, pattern) in case.patterns.iter().enumerate() {
            self.emit_bound(subject, count, Place::default(), code)?;
            if self.holds_something(ty, &pattern.case) {
                code.push(Instr::Field(CASE.into()));
            }
            code.push(Instr::Push(Value::string(super::made::word(ty, &pattern.case))));
            code.push(Instr::Binary(BinaryOp::Eq));
            if n > 0 {
                code.push(Instr::Binary(BinaryOp::Or));
            }
        }
        Ok(())
    }

    fn holds_something(&self, ty: &Type, name: &str) -> bool {
        let Type::Declared(id) = ty.unwrapped() else { return false };
        match &self.page.declared(*id).shape {
            checked::Shape::Enum(cases) => cases.iter().any(|case| case.name == name && case.holds.is_some()),
            checked::Shape::Record(_) => false,
        }
    }
}

fn is_surely_a_bool(e: &Expr) -> bool {
    use BinaryOp::*;
    match &e.kind {
        ExprKind::Bool(_) | ExprKind::Unary(UnaryOp::Not, _) | ExprKind::Binary(Eq | Ne | Lt | Le | Gt | Ge, ..) => {
            true
        }
        ExprKind::Binary(And | Or, a, b) => is_surely_a_bool(a) && is_surely_a_bool(b),
        _ => false,
    }
}
