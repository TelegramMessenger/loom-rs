use loom_page::{BinaryOp, Builtin, EachOp, Expr as Code, Instr, Value};

use super::checked::{Called, Expr, ExprKind, Function, FunctionBody, FunctionId, LocalId, LocalKind, Type};
use super::expressions::shortened;
use super::faults::Marked;
use super::functions::Found;
use super::measure::{calls, size, uses};
use super::page::app_name;
use super::scope::{Bound, Scope};
use super::{MOST_GIVEN, MOST_LOCALS, Result, Writer, later, too_long};

const GROWTH: usize = 3;

#[derive(Default)]
struct ReadInLoop<'a> {
    costly: Vec<LocalId>,
    functions: Vec<(LocalId, &'a Expr)>,
}

struct Loop<'a> {
    e: &'a Expr,
    op: EachOp,
    function: &'a Expr,
    values: &'a [Option<Expr>],
}

struct Named<'a> {
    local: LocalId,
    value: &'a Expr,
    given_in: Option<Scope<'a>>,
}

impl<'a> Writer<'a> {
    pub(super) fn call(
        &mut self,
        e: &'a Expr,
        what: Called,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        match what {
            Called::BuiltIn { name, form } => self.built_in(e, name, form, given, scope, code),
            Called::Function(id) => self.function_call(e, id, given, scope, code),
            Called::Extern(id) => {
                let function = self.app_function(&app_name(self.page.external(id)));
                let count = self.given_to_app(id, given, scope, code)?;
                code.push(self.marked(Instr::Host(function, count), Marked::CanFail, e.place));
                Ok(())
            }
            Called::Local(local) => {
                let Some(Bound::Given(function, inside)) = scope.bound(local) else {
                    return Err(later(e.place, "This function"));
                };
                let Some((names, body, inside)) = self.lambda(function, &inside) else {
                    return Err(later(e.place, "This function"));
                };
                let given = names.iter().zip(given.iter().flatten());
                let given = given.map(|(local, value)| Named { local: *local, value, given_in: Some(scope.clone()) });
                let mut inside = inside.at(scope.count);
                inside.is_in_loop |= scope.is_in_loop;
                self.with_names(&given.collect::<Vec<_>>(), body, &inside, e, code)
            }
        }
    }

    pub(super) fn given_to_app(
        &mut self,
        id: super::checked::ExternId,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<u8> {
        let mut count = 0;
        for (parameter, given) in self.page.external(id).parameters.iter().zip(given) {
            match (given, &parameter.default) {
                (Some(value), _) => self.emit(value, scope, code)?,
                (None, Some(default)) => self.emit(default, &Scope::empty().at(scope.count), code)?,
                (None, None) => code.push(Instr::Push(Value::Null)),
            }
            count += 1;
        }
        Ok(count)
    }

    fn lambda(&self, e: &'a Expr, scope: &Scope<'a>) -> Option<(&'a [LocalId], &'a Expr, Scope<'a>)> {
        match &e.kind {
            ExprKind::Lambda { names, body } => Some((names, body, scope.clone())),
            ExprKind::Constant(id) => self.lambda(&self.page.constant(*id).value, &Scope::empty()),
            ExprKind::Local(local) => match scope.bound(*local)? {
                Bound::Given(e, scope) => self.lambda(e, &scope),
                _ => None,
            },
            _ => None,
        }
    }

    fn function_call(
        &mut self,
        e: &'a Expr,
        id: FunctionId,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let function = self.page.function(id);
        let FunctionBody::Value { lets, result } = &function.body else {
            return Err(later(e.place, "A call of a function with statements in a value"));
        };
        let is_live = scope.is_touched() && self.is_page_s(function) && self.reads_a_stale_let(id, scope);
        let mut inside = match function.of {
            None => Scope::empty(),
            Some(_) if is_live => self.page_s_names.clone(),
            Some(_) => scope.component_s(),
        };
        inside.count = scope.count;
        if self.is_shared(function) && is_live || self.is_applied(id, given, scope) {
            let passed = if scope.is_in_loop && !is_live { self.costly_reads(id) } else { Vec::new() };
            let from = inside.clone();
            let mut known = inside;
            for (parameter, given) in function.parameters.iter().zip(given) {
                let (value, from) = match (given, &parameter.default) {
                    (Some(value), _) => (value, scope.clone()),
                    (None, Some(default)) => (default, known.clone()),
                    (None, None) => return Err(later(e.place, "This call")),
                };
                self.emit(value, &from, code)?;
                known.bind(parameter.local, Bound::Given(value, from));
            }
            for local in &passed {
                let Some(bound) = from.bound(*local) else { return Err(later(e.place, "This call")) };
                self.emit_bound(&bound, scope.count, e.place, code)?;
            }
            let count = u8::try_from(function.parameters.len() + passed.len()).map_err(|_| too_long(e.place))?;
            let apply = Instr::Apply(self.applied(id, passed)?, count);
            code.push(if self.kinds.repeats(id) { self.long(apply, e.place) } else { self.inner(apply, e.place) });
            return Ok(());
        }
        let mut names = Vec::with_capacity(function.parameters.len() + lets.len());
        for (parameter, given) in function.parameters.iter().zip(given) {
            let (value, given_in) = match (given, &parameter.default) {
                (Some(value), _) => (value, Some(scope.clone())),
                (None, Some(default)) => (default, None),
                (None, None) => return Err(later(e.place, "This call")),
            };
            names.push(Named { local: parameter.local, value, given_in });
        }
        names.extend(lets.iter().map(|one| Named { local: one.local, value: &one.value, given_in: None }));
        self.with_names(&names, result, &inside, e, code)
    }

    fn is_page_s(&self, function: &Function) -> bool {
        function.of == Some(self.page.opened)
    }

    pub(super) fn is_written_here(&self, id: FunctionId, given: &'a [Option<Expr>], scope: &Scope<'a>) -> bool {
        matches!(self.page.function(id).body, FunctionBody::Value { .. }) && !self.is_applied(id, given, scope)
    }

    fn is_applied(&self, id: FunctionId, given: &'a [Option<Expr>], scope: &Scope<'a>) -> bool {
        let is_kept = || self.kinds.reads(id).iter().any(|local| scope.is_late(*local));
        self.is_shared(self.page.function(id))
            && (self.kinds.repeats(id) || !is_kept())
            && !self.fits_here(id, given, scope)
    }

    pub(super) fn costly_reads(&self, id: FunctionId) -> Vec<LocalId> {
        let mut read = ReadInLoop::default();
        if self.is_page_s(self.page.function(id)) {
            self.read_in_loop(self.kinds.reads(id), &self.page_s_names, &mut read);
        }
        read.costly
    }

    fn read_in_loop(&self, locals: &[LocalId], scope: &Scope<'a>, read: &mut ReadInLoop<'a>) {
        for &local in locals {
            let is_known = read.costly.contains(&local) || read.functions.iter().any(|(known, _)| *known == local);
            if is_known {
                continue;
            }
            if !self.is_function(local) {
                if self.is_costly(local, scope) {
                    read.costly.push(local);
                }
            } else if self.page.local(local).kind == LocalKind::Let
                && let Some(Bound::Given(value, _)) = scope.bound(local)
            {
                read.functions.push((local, value));
                self.read_in_loop(&self.kinds.all_reads(&Found::in_value(value)), scope, read);
            }
        }
    }

    pub(super) fn is_costly(&self, local: LocalId, scope: &Scope<'a>) -> bool {
        self.is_costly_beside(local, scope, &mut Vec::new())
    }

    fn is_costly_beside(&self, local: LocalId, scope: &Scope<'a>, seen: &mut Vec<usize>) -> bool {
        let Some((place, Bound::Given(value, inside))) = scope.place_of(local).zip(scope.bound(local)) else {
            return false;
        };
        if seen.contains(&place) {
            return false;
        }
        seen.push(place);
        calls(value) || Found::in_value(value).reads.iter().any(|read| self.is_costly_beside(*read, &inside, seen))
    }

    fn is_shared(&self, function: &Function) -> bool {
        let takes_function =
            |parameter: &super::checked::Parameter| matches!(self.page.local(parameter.local).ty, Type::Function(..));
        function.of.is_none_or(|of| of == self.page.opened) && !function.parameters.iter().any(takes_function)
    }

    fn fits_here(&self, id: FunctionId, given: &'a [Option<Expr>], scope: &Scope<'a>) -> bool {
        let function = self.page.function(id);
        let FunctionBody::Value { lets, result } = &function.body else { return false };
        lets.is_empty()
            && !self.kinds.repeats(id)
            && size(result) <= GROWTH + given.iter().flatten().map(size).sum::<usize>()
            && function.parameters.iter().zip(given).all(|(parameter, given)| {
                uses(result, parameter.local) <= 1 || given.as_ref().is_some_and(|given| self.is_plain(given, scope))
            })
    }

    fn applied(&mut self, id: FunctionId, passed: Vec<LocalId>) -> Result<i32> {
        let known = (id, passed.clone(), self.faults.are_off);
        if let Some(&index) = self.known_functions.get(&known) {
            return Ok(index);
        }
        let function = self.page.function(id);
        let FunctionBody::Value { lets, result } = &function.body else {
            return Err(later(function.place, "A function with statements in a value"));
        };
        let index = self.exprs.len() as i32;
        self.exprs.push(Code::new(vec![Instr::Push(Value::Null)]));
        self.known_functions.insert(known, index);
        self.open_functions.push(index);
        let was_deep = std::mem::replace(&mut self.is_deep, self.kinds.is_deep(id));
        let mut scope = if function.of.is_some() { self.page_s_names.clone() } else { Scope::empty() };
        scope.count = 0;
        for parameter in &function.parameters {
            scope.push(parameter.local);
        }
        let first = scope.count;
        scope.count += passed.len() as i32;
        scope.is_in_loop = !passed.is_empty();
        let mut code = Vec::new();
        let mut often = match function.of {
            Some(_) => self.read_often(|this, local| {
                let values = lets.iter().map(|one| &one.value).chain([result]);
                values
                    .map(|value| uses(value, local) + this.kinds.calls_that_read(&Found::in_value(value), local))
                    .sum()
            }),
            None => Vec::new(),
        };
        often.retain(|local| !passed.contains(local));
        if !lets.is_empty() || !often.is_empty() {
            let frame = function.parameters.len() + passed.len() + often.len() + lets.len();
            code.push(Instr::Frame(u8::try_from(frame).map_err(|_| too_long(function.place))?));
        }
        often.extend(&passed);
        self.keep_often(&often, &mut scope, |this, one, scope| {
            if let Some(at) = passed.iter().position(|local| *local == one.local) {
                scope.bind_everywhere(one.local, Bound::Local(first + at as i32));
                return Ok(());
            }
            this.emit(&one.value, scope, &mut code)?;
            code.push(Instr::Store(scope.count as u8));
            scope.bind_everywhere(one.local, Bound::Local(scope.count));
            scope.count += 1;
            Ok(())
        })?;
        for one in lets {
            self.emit(&one.value, &scope, &mut code)?;
            code.push(Instr::Store(scope.count as u8));
            scope.push(one.local);
        }
        self.emit(result, &scope, &mut code)?;
        let code = self.faults.unmarked(index, code);
        self.exprs[index as usize] = Code::new(code);
        self.is_deep = was_deep;
        self.open_functions.pop();
        Ok(index)
    }

    fn with_names(
        &mut self,
        names: &[Named<'a>],
        result: &'a Expr,
        scope: &Scope<'a>,
        e: &'a Expr,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let Some((named, rest)) = names.split_first() else {
            self.deeper(e.place)?;
            let made = self.emit(result, scope, code);
            self.depth -= 1;
            return made;
        };
        let from = named.given_in.as_ref().unwrap_or(scope).at(scope.count);
        let count = uses(result, named.local)
            + rest
                .iter()
                .filter(|rest| rest.given_in.is_none())
                .map(|rest| uses(rest.value, named.local))
                .sum::<usize>();
        let is_function = matches!(self.page.local(named.local).ty, Type::Function(..));
        if is_function || count <= 1 || self.is_plain(named.value, &from) {
            let mut scope = scope.clone();
            scope.bind(named.local, Bound::Given(named.value, from));
            return self.with_names(rest, result, &scope, e, code);
        }
        self.emit(named.value, &from, code)?;
        self.once(scope, code, e, |this, scope, local, code| {
            let mut scope = scope.clone();
            scope.bind(named.local, Bound::Local(local));
            this.with_names(rest, result, &scope, e, code)
        })
    }

    fn each_call(&mut self, call: &Loop<'a>, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let mut read = ReadInLoop::default();
        self.read_in_loop(&self.kinds.all_reads(&Found::in_value(call.function)), scope, &mut read);
        self.each_after(&read.costly, &read.functions, call, scope, code)
    }

    fn each_after(
        &mut self,
        costly: &[LocalId],
        functions: &[(LocalId, &'a Expr)],
        call: &Loop<'a>,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        if let Some((&local, rest)) = costly.split_first() {
            let Some(bound) = scope.bound(local) else { return Err(later(call.e.place, "This name")) };
            self.emit_bound(&bound, scope.count, call.e.place, code)?;
            return self.once(scope, code, call.e, |this, scope, at, code| {
                let mut scope = scope.clone();
                scope.bind_again(local, Bound::Local(at));
                if rest.is_empty() {
                    for (function, value) in functions {
                        scope.bind_again(*function, Bound::Given(value, scope.clone()));
                    }
                }
                this.each_after(rest, functions, call, &scope, code)
            });
        }
        call.values.iter().flatten().try_for_each(|value| self.emit(value, scope, code))?;
        self.over(call, scope, code)
    }

    fn over(&mut self, call: &Loop<'a>, scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let &Loop { e, op, function, .. } = call;
        let Some((names, body, inside)) = self.lambda(function, scope) else {
            return Err(later(function.place, "This function"));
        };
        let base = scope.count;
        let mut inside = inside.at(base + op.frame() as i32);
        inside.is_in_loop = true;
        if inside.count > MOST_LOCALS {
            return Err(too_long(function.place));
        }
        for (n, name) in names.iter().enumerate() {
            inside.bind(*name, Bound::Local(base + n as i32));
        }
        let body = self.code(body, &inside)?;
        let body = self.kept(body);
        code.push(self.long(Instr::Each(op, body, base as u8), e.place));
        Ok(())
    }

    fn built_in(
        &mut self,
        e: &'a Expr,
        name: &'static str,
        form: usize,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        if let Some((op, function)) = each_op(name, form).zip(given.last().and_then(Option::as_ref)) {
            return self.each_call(&Loop { e, op, function, values: &given[..given.len() - 1] }, scope, code);
        }
        if name == "l10n" {
            return self.app_text(e, given, scope, code);
        }
        if self.whole_pixels(name, given, scope, code)? || self.library(e, (name, form), given, scope, code)? {
            return Ok(());
        }
        if name == "at" {
            given.iter().flatten().try_for_each(|value| self.emit(value, scope, code))?;
            code.push(Instr::Index);
            return Ok(());
        }
        if name == "min" || name == "max" {
            return self.least(name, form, given, scope, code);
        }
        let Some(builtin) = plain(name) else { return Err(later(e.place, name)) };
        let written = given.iter().take_while(|value| value.is_some()).count();
        given.iter().flatten().take(written).try_for_each(|value| self.emit(value, scope, code))?;
        code.push(Instr::Call(builtin, written as u8));
        Ok(())
    }

    fn least(
        &mut self,
        name: &str,
        form: usize,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        given.iter().flatten().try_for_each(|value| self.emit(value, scope, code))?;
        let builtin = if name == "min" { Builtin::Min } else { Builtin::Max };
        if form == 1 && given.len() == 1 {
            return Ok(());
        }
        if given.len() > MOST_GIVEN {
            return Err(too_long(self.at));
        }
        code.push(Instr::Call(builtin, given.len() as u8));
        Ok(())
    }

    fn whole_if_it_is(&mut self) -> Instr {
        let rounded = [Instr::Local(0), Instr::Call(Builtin::Round, 1)];
        let mut body = rounded.to_vec();
        body.extend([Instr::Local(0), Instr::Binary(BinaryOp::Eq), Instr::JumpIfFalse(8)]);
        body.extend(rounded);
        body.extend([Instr::Jump(9), Instr::Local(0)]);
        Instr::Apply(self.intern(body), 1)
    }

    fn app_text(
        &mut self,
        e: &'a Expr,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<()> {
        let Some(Some(key)) = given.first() else { return Err(later(e.place, "This text")) };
        self.emit(key, scope, code)?;
        let values = given.get(2..).unwrap_or_default();
        let builtin = if let Some(Some(count)) = given.get(1) {
            self.emit(count, scope, code)?;
            Builtin::L10nPlural
        } else {
            Builtin::L10n
        };
        for value in values.iter().flatten() {
            let start = code.len();
            self.emit(value, scope, code)?;
            match &mut code[start..] {
                [Instr::Push(value)] => *value = shortened(value.clone()),
                _ if is_whole_or_text(value) => {}
                _ => {
                    let whole = self.whole_if_it_is();
                    code.push(self.inner(whole, e.place));
                }
            }
        }
        let written = given.iter().flatten().count();
        code.push(Instr::Call(builtin, u8::try_from(written).map_err(|_| too_long(e.place))?));
        Ok(())
    }
}

fn is_whole_or_text(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Widen(of) => is_whole_or_text(of),
        _ => matches!(e.ty, Type::Int | Type::String),
    }
}

fn each_op(name: &str, form: usize) -> Option<EachOp> {
    Some(match (name, form) {
        ("count", 3) => EachOp::Count,
        ("sum", 2 | 3) => EachOp::Sum,
        ("map", _) => EachOp::Map,
        ("filter", _) => EachOp::Filter,
        ("any", _) => EachOp::Any,
        ("all", _) => EachOp::All,
        ("find", _) => EachOp::Find,
        ("findIndex", _) => EachOp::FindIndex,
        ("sortBy", _) => EachOp::SortBy,
        ("minBy", _) => EachOp::MinBy,
        ("maxBy", _) => EachOp::MaxBy,
        ("reduce", _) => EachOp::Reduce,
        ("groupBy", _) => EachOp::GroupBy,
        _ => return None,
    })
}

fn plain(name: &str) -> Option<Builtin> {
    use Builtin::*;
    const PLAIN: [Builtin; 40] = [
        Count, IsEmpty, Contains, StartsWith, EndsWith, IndexOf, Substring, Split, Replace, Join, Trim, Upper, Lower,
        PadStart, PadEnd, Reverse, Utf16, Abs, Round, Floor, Ceil, Clamp, Fixed, Sin, Cos, Tan, Atan2, Sqrt, Pow,
        Random, First, Last, Slice, Range, Sum, Sort, Unique, Zip, Chunk, Keys,
    ];
    match name {
        "int" => Some(ParseInt),
        "number" => Some(ParseDouble),
        _ => PLAIN.into_iter().find(|builtin| builtin.name() == name),
    }
}
