use loom_page::look::ENVIRONMENT_SLOT;
use loom_page::view::DIRECTION_SLOT;
use loom_page::{BinaryOp, Builtin, EachOp, Instr, Source, StateSlot, Value};

use super::actions::append;
use super::checked::{Environment, EnvironmentName, Expr, ExprKind, Type};
use super::page::app_name;
use super::scope::Scope;
use super::{Result, Writer, later};
use crate::next::mistake::Mistake;
use crate::next::place::Place;

const SCALE: &str = "#scale";
const TIME: &str = "#time";
const REDUCED: &str = "#reducedMotion";

fn is_in_pixels(ty: &Type) -> bool {
    matches!(ty.unwrapped(), Type::Px | Type::PxPart)
}

impl<'a> Writer<'a> {
    pub(super) fn passed(&mut self, given: &'a [Option<Expr>], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<u8> {
        let written = given.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        for value in &given[..written] {
            match value {
                Some(value) => self.emit(value, scope, code)?,
                None => code.push(Instr::Push(Value::Null)),
            }
        }
        Ok(written as u8)
    }

    pub(super) fn library(
        &mut self,
        e: &'a Expr,
        (name, form): (&'static str, usize),
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<bool> {
        let shared = match (name, form) {
            ("format.compact" | "log", _) | ("mix", 1) => return Err(later(e.place, name)),
            ("time.now", _) => {
                let slot = self.hidden(TIME, Value::Double(0.0));
                self.extra.time = Some(slot);
                code.push(self.page_slot(slot));
                return Ok(true);
            }
            ("time.seconds", _) => {
                self.passed(given, scope, code)?;
                return Ok(true);
            }
            ("time.parts", _) => {
                let count = self.passed(given, scope, code)?;
                code.push(Instr::Host(self.app_function("time.dateParts"), count));
                return Ok(true);
            }
            ("color", 1) => {
                self.hue(given, scope, code)?;
                return Ok(true);
            }
            ("color", _) | ("opacity", _) => {
                let count = self.passed(given, scope, code)?;
                code.push(Instr::Call(Builtin::Color, count));
                return Ok(true);
            }
            ("delay", _) => {
                self.delayed(given, scope, code)?;
                return Ok(true);
            }
            ("mix", _) => vec![
                Instr::Local(0),
                Instr::Local(1),
                Instr::Local(0),
                Instr::Binary(BinaryOp::Sub),
                Instr::Local(2),
                Instr::Binary(BinaryOp::Mul),
                Instr::Binary(BinaryOp::Add),
            ],
            ("isFinite", _) => vec![
                Instr::Local(0),
                Instr::Local(0),
                Instr::Binary(BinaryOp::Sub),
                Instr::Push(Value::Int(0)),
                Instr::Binary(BinaryOp::Eq),
            ],
            ("values", _) => {
                let one = self.intern(vec![Instr::Local(0), Instr::Local(1), Instr::Index]);
                let each = self.inner(Instr::Each(EachOp::Map, one, 1), e.place);
                vec![Instr::Local(0), Instr::Call(Builtin::Keys, 1), each]
            }
            (name, _) if name.starts_with("format.") || name.starts_with("text.") => {
                let count = self.passed(given, scope, code)?;
                code.push(Instr::Host(self.app_function(name), count));
                return Ok(true);
            }
            _ => return Ok(false),
        };
        let count = self.passed(given, scope, code)?;
        let shared = self.intern(shared);
        code.push(self.inner(Instr::Apply(shared, count), e.place));
        Ok(true)
    }

    fn hue(&mut self, given: &'a [Option<Expr>], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let [Some(hue), Some(saturation), Some(lightness)] = given else { return Ok(()) };
        self.emit(hue, scope, code)?;
        for part in [saturation, lightness] {
            let start = code.len();
            self.emit(part, scope, code)?;
            code.push(Instr::Push(Value::Double(100.0)));
            self.gather(start, 2, Instr::Binary(BinaryOp::Mul), code);
        }
        code.push(Instr::Call(Builtin::Hsl, 3));
        Ok(())
    }

    fn delayed(&mut self, given: &'a [Option<Expr>], scope: &Scope<'a>, code: &mut Vec<Instr>) -> Result<()> {
        let [Some(curve), Some(seconds)] = given else { return Ok(()) };
        let (written, _) = self.resolved(curve, scope);
        let is_seconds = matches!(&written.kind, ExprKind::Make { choice: Some("ease"), .. });
        if !is_seconds && !matches!(written.kind, ExprKind::Make { .. }) {
            return Err(later(curve.place, "A delay of a curve that is worked out"));
        }
        self.emit(curve, scope, code)?;
        if is_seconds {
            code.push(super::expressions::record(&["duration"]));
        }
        self.emit(seconds, scope, code)?;
        code.extend([super::expressions::record(&["delay"]), Instr::Call(Builtin::MergeRecord, 2)]);
        Ok(())
    }

    fn page_slot(&self, slot: i32) -> Instr {
        if self.is_in_body { Instr::PageSlot(slot) } else { Instr::Slot(slot) }
    }

    fn hidden(&mut self, name: &str, initial: Value) -> i32 {
        let known = self.hidden.iter().position(|slot| &*slot.name == name);
        let at = known.unwrap_or_else(|| {
            self.hidden.push(StateSlot { name: name.into(), initial });
            self.hidden.len() - 1
        });
        self.shown_states + at as i32
    }

    pub(super) fn pixels(&mut self, points: f64) -> Instr {
        self.scale();
        let slot = self.hidden(&format!("#px:{points}"), super::expressions::number(points));
        self.page_slot(slot)
    }

    fn scale(&mut self) -> Instr {
        let slot = self.hidden(SCALE, Value::Double(1.0));
        self.page_slot(slot)
    }

    pub(super) fn environment(&mut self, e: &Expr, name: EnvironmentName) -> Result<Instr> {
        let name = match name {
            EnvironmentName::Own(name) => name,
            EnvironmentName::Declared(id) => return self.declared_environment(self.page.environment(id)),
        };
        let initial = match name {
            "reducedMotion" => return self.reduced_motion(e.place),
            "scale" => return Ok(self.scale()),
            "rightToLeft" => {
                let slot = self.hidden(DIRECTION_SLOT, Value::Bool(false));
                return Ok(self.page_slot(slot));
            }
            "enabled" => return Ok(Instr::Push(Value::Bool(true))),
            "textScale" => Value::Double(1.0),
            _ => Value::Bool(false),
        };
        let slot = self.hidden(&format!("{ENVIRONMENT_SLOT}{name}"), initial);
        Ok(self.page_slot(slot))
    }

    fn declared_environment(&mut self, one: &'a Environment) -> Result<Instr> {
        let slot = format!("{ENVIRONMENT_SLOT}{}", one.name);
        if !self.hidden.iter().any(|known| *known.name == *slot) {
            let Some(default) = self.constant(&one.default, &Scope::empty())? else {
                let message = format!("The default of `env.{}` isn't known before the page opens", one.name);
                let help = "Write a value that stands on its own";
                return Err(Box::new(Mistake::error(one.default.place, message).help(help)));
            };
            self.declared.add(self.page, &one.name, &one.ty);
            let slot = self.hidden(&slot, default);
            return Ok(self.page_slot(slot));
        }
        let slot = self.hidden(&slot, Value::Null);
        Ok(self.page_slot(slot))
    }

    fn reduced_motion(&mut self, place: Place) -> Result<Instr> {
        self.reads_environment = true;
        let slot = self.hidden(REDUCED, Value::Bool(false));
        if !self.sources.iter().any(|source| source.slot == slot) {
            let function = self.app_function("motion.reduced");
            self.add_source(Source { slot, function, args: Vec::new() }, place)?;
        }
        Ok(self.page_slot(slot))
    }

    pub(super) fn whole_pixels(
        &mut self,
        name: &str,
        given: &'a [Option<Expr>],
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<bool> {
        let builtin = match name {
            "round" => Builtin::PxRound,
            "floor" => Builtin::PxFloor,
            "ceil" => Builtin::PxCeil,
            _ => return Ok(false),
        };
        let [Some(length)] = given else { return Ok(false) };
        if !is_in_pixels(&length.ty) {
            return Ok(false);
        }
        self.emit(length, scope, code)?;
        code.extend([self.scale(), Instr::Call(builtin, 2)]);
        Ok(true)
    }

    pub(super) fn counts_pixels(
        &mut self,
        op: BinaryOp,
        a: &'a Expr,
        b: &'a Expr,
        scope: &Scope<'a>,
        code: &mut Vec<Instr>,
    ) -> Result<bool> {
        use BinaryOp::*;
        if !matches!(op, Div | Eq | Ne | Lt | Le | Gt | Ge) || !is_in_pixels(&a.ty) || !is_in_pixels(&b.ty) {
            return Ok(false);
        }
        for side in [a, b] {
            self.emit(side, scope, code)?;
            code.extend([self.scale(), Instr::Call(Builtin::PxCount, 2)]);
        }
        code.push(Instr::Binary(op));
        Ok(true)
    }

    pub(super) fn source(&mut self, slot: i32, source: &'a Expr, scope: &Scope<'a>) -> Result<Source> {
        use super::checked::Called;
        let ExprKind::Call { what, given } = &source.kind else {
            return Err(later(source.place, "This source"));
        };
        let name = match what {
            Called::Extern(id) => {
                let function = self.app_function(&app_name(self.page.external(*id)));
                return Ok(Source { slot, function, args: self.app_s_values(*id, given, scope)? });
            }
            Called::BuiltIn { name, .. } if name.starts_with("time.") => *name,
            _ => return Err(later(source.place, "This source")),
        };
        let written = given.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        let mut args = Vec::new();
        for (at, value) in given[..written].iter().enumerate() {
            let mut code = Vec::new();
            match value {
                Some(value) => self.emit(value, scope, &mut code)?,
                None => code.push(Instr::Push(match (name, at) {
                    ("time.now", 0) => Value::Int(1),
                    ("time.frame", 0) => Value::Int(60),
                    _ => Value::Null,
                })),
            }
            if at == 0 && name != "time.frame" {
                let seconds = std::mem::take(&mut code);
                append(&mut code, seconds);
                code.extend([Instr::Push(Value::Int(1000)), Instr::Binary(BinaryOp::Mul)]);
            }
            args.push(self.kept(code));
        }
        Ok(Source { slot, function: self.app_function(name), args })
    }
}
