use std::rc::Rc;

use crate::drawing::{Look, Text};
use crate::faults::{Failure, Faults, Mistake, Stops};
use crate::host::{DateStyle, DurationStyle, Format, Host, RowPlace};
use crate::layout::{Rect, TextSize};
use crate::unicode;
use crate::{Document, FaultCode, Record, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standard {
    Number,
    Percent,
    Currency,
    Date,
    RelativeDate,
    FileSize,
    Duration,
    TzOffset,
    DateParts,
    Digits,
    Integer,
    WithoutEmoji,
}

impl Standard {
    fn named(name: &str) -> Option<Standard> {
        Some(match name {
            "format.number" => Standard::Number,
            "format.percent" => Standard::Percent,
            "format.currency" => Standard::Currency,
            "format.date" => Standard::Date,
            "format.relativeDate" => Standard::RelativeDate,
            "format.fileSize" => Standard::FileSize,
            "format.duration" => Standard::Duration,
            "time.tzOffset" => Standard::TzOffset,
            "time.dateParts" => Standard::DateParts,
            "text.digits" => Standard::Digits,
            "text.number" => Standard::Integer,
            "text.withoutEmoji" => Standard::WithoutEmoji,
            _ => return None,
        })
    }
}

pub(crate) struct Environment {
    app: Box<dyn Host>,
    standard: Box<[Option<Standard>]>,
    dated: bool,
    lifted: Option<Box<(u32, Vec<Value>)>>,
    faults: Option<Box<Faults>>,
}

impl Environment {
    pub(crate) fn new(document: &Document, app: Box<dyn Host>, stops: bool) -> Environment {
        let standard = document.functions.iter().map(|f| Standard::named(f)).collect();
        let places = document.extra.as_ref().map(|e| &e.places);
        let faults = if stops {
            Some(Faults::stopping(places.cloned().unwrap_or_default()))
        } else {
            places.and_then(Faults::of)
        };
        Environment { app, standard, dated: false, lifted: None, faults }
    }
}

impl Host for Environment {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value> {
        self.app.subscribe(subscription, function, args)
    }

    fn unsubscribe(&mut self, subscription: u64) {
        self.app.unsubscribe(subscription);
    }

    fn call(&mut self, function: u32, args: &[Value]) -> Value {
        match self.standard.get(function as usize).copied().flatten() {
            Some(standard) => {
                if standard == Standard::Date && style(args.get(1)) == Some(DateStyle::RelativeDateTime) {
                    self.dated = true;
                }
                call(standard, args, &mut *self.app)
            }
            None => self.app.call(function, args),
        }
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        self.app.string(key, args)
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        self.app.format(format, args)
    }

    fn locale(&mut self) {
        self.app.locale();
    }

    fn speak(&mut self, language: &str) {
        self.app.speak(language);
    }

    fn new_day(&mut self) {
        self.dated = false;
        self.app.new_day();
    }

    fn dated(&self) -> bool {
        self.dated
    }

    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value> {
        self.app.read_rows(list, first, count)
    }

    fn row_with_key(&mut self, list: u64, key: &Value) -> RowPlace {
        self.app.row_with_key(list, key)
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        self.app.measure_text(text, max_width)
    }

    fn measure(&mut self, look: &Look, max_width: f64, max_height: f64) -> Option<(f64, f64)> {
        self.app.measure(look, max_width, max_height)
    }

    fn text_at(&mut self, text: &Text, within: Rect, size: (f64, f64), point: (f64, f64)) -> Option<u32> {
        self.app.text_at(text, within, size, point)
    }

    fn forget_text(&mut self, layout: u64) {
        self.app.forget_text(layout)
    }

    fn lift(&mut self, node: u32, scope: &[Value]) {
        let lifted = self.lifted.get_or_insert_with(|| Box::new((u32::MAX, Vec::new())));
        lifted.0 = node;
        lifted.1.clear();
        lifted.1.extend_from_slice(scope);
    }

    fn lifted(&self, node: u32, locals: &[Value]) -> bool {
        let Some((lifted, scope)) = self.lifted.as_deref() else { return false };
        *lifted == node && locals.len() == scope.len() && locals.iter().rev().eq(scope.iter().rev())
    }

    fn fault_place(&mut self, expr: usize, at: usize) -> Option<u32> {
        self.faults.as_mut()?.place(FaultCode::Index { expr: expr as i32, at: at as u32 })
    }

    fn expression_place(&mut self, expr: usize) -> Option<u32> {
        self.faults.as_mut()?.place(FaultCode::Expression { expr: expr as i32 })
    }

    fn failed(&mut self, place: u32, failure: Failure) -> bool {
        let Some(faults) = &mut self.faults else { return false };
        if faults.stop(|| Mistake::of(place, failure)) {
            return true;
        }
        faults.tell(place, failure, &mut *self.app);
        false
    }

    fn refused(&mut self) -> Option<Rc<str>> {
        let faults = self.faults.as_mut().filter(|f| f.stops())?;
        let words = self.app.refused()?;
        faults.stop(|| Mistake::of_the_app(&words));
        Some(words)
    }

    fn refused_rows(&mut self) -> Vec<(u64, Rc<str>)> {
        self.app.refused_rows()
    }

    fn ask(&mut self, function: u32, args: &[Value]) -> Option<Value> {
        let value = self.call(function, args);
        if self.refused().is_some() { None } else { Some(value) }
    }

    fn blame(&mut self, expr: usize, at: usize) {
        if let Some(faults) = &mut self.faults {
            faults.blame(expr, at);
        }
    }

    fn mistake(&mut self) -> Option<Box<Mistake>> {
        self.faults.as_mut()?.take()
    }

    fn tell(&mut self, mistake: &Mistake, stops: Stops) {
        if let Some(faults) = &mut self.faults {
            faults.tell_stopped(mistake, stops, &mut *self.app);
        }
    }
}

const FIRST_DATE: f64 = -62_135_596_800.0;
const LAST_DATE: f64 = 253_402_300_799.0;

fn number(v: Option<&Value>) -> Option<Value> {
    match v? {
        Value::Int(i) => Some(Value::Int(*i)),
        Value::Double(d) if d.is_finite() => Some(Value::Double(*d)),
        _ => None,
    }
}

fn double(v: Option<&Value>) -> Option<f64> {
    number(v).and_then(|n| n.as_double())
}

fn when(v: Option<&Value>) -> Option<Value> {
    double(v).filter(|d| (FIRST_DATE..=LAST_DATE).contains(d)).map(Value::Double)
}

fn digits(v: Option<&Value>) -> Option<Value> {
    match v {
        None | Some(Value::Null) => Some(Value::Null),
        Some(Value::Int(d)) if (0..=12).contains(d) => Some(Value::Int(*d)),
        _ => None,
    }
}

fn whole(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Int(i) => Some(*i),
        Value::Double(d) if d.fract() == 0.0 && d.abs() < 9.2e18 => Some(*d as i64),
        _ => None,
    }
}

fn style(v: Option<&Value>) -> Option<DateStyle> {
    match v {
        None | Some(Value::Null) => Some(DateStyle::Medium),
        Some(Value::String(s)) => DateStyle::named(s),
        _ => None,
    }
}

fn text(asked: Option<Value>) -> Value {
    match asked {
        Some(Value::String(s)) if s.len() <= crate::vm::STRING_LIMIT => Value::String(s),
        _ => Value::Null,
    }
}

pub(crate) fn offset(app: &mut dyn Host, at: Value) -> i64 {
    match app.format(Format::UtcOffset, &[at]) {
        Some(Value::Int(seconds)) if seconds.abs() <= 86_400 => seconds,
        Some(Value::Double(seconds)) if seconds.abs() <= 86_400.0 && seconds.fract() == 0.0 => seconds as i64,
        _ => 0,
    }
}

fn ask(app: &mut dyn Host, format: Format, args: Option<[Value; 2]>, count: usize) -> Value {
    match args {
        Some(args) => text(app.format(format, &args[..count])),
        None => Value::Null,
    }
}

fn call(standard: Standard, args: &[Value], app: &mut dyn Host) -> Value {
    let (first, second) = (args.first(), args.get(1));
    match standard {
        Standard::Number => ask(app, Format::Number, number(first).zip(digits(second)).map(|(a, b)| [a, b]), 2),
        Standard::Percent => ask(app, Format::Percent, number(first).zip(digits(second)).map(|(a, b)| [a, b]), 2),
        Standard::Currency => {
            let code = match second {
                Some(Value::String(c))
                    if (2..=8).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric()) =>
                {
                    Some(Value::string(&c.to_ascii_uppercase()))
                }
                _ => None,
            };
            ask(app, Format::Currency, whole(first).zip(code).map(|(a, c)| [Value::Int(a), c]), 2)
        }
        Standard::Date => {
            let at = when(first).zip(style(second)).map(|(at, s)| [at, Value::Int(s as i64)]);
            ask(app, Format::Date, at, 2)
        }
        Standard::RelativeDate => ask(app, Format::RelativeDate, when(first).zip(when(second)).map(|(a, b)| [a, b]), 2),
        Standard::FileSize => {
            let bytes = number(first).filter(|n| n.as_double().is_some_and(|d| d >= 0.0));
            ask(app, Format::FileSize, bytes.map(|b| [b, Value::Null]), 1)
        }
        Standard::Duration => {
            let Some(seconds) = double(first).filter(|d| (0.0..=LAST_DATE).contains(d)) else { return Value::Null };
            let style = match second {
                None | Some(Value::Null) => DurationStyle::Units,
                Some(Value::String(s)) if &**s == "units" => DurationStyle::Units,
                Some(Value::String(s)) if &**s == "clock" => DurationStyle::Clock,
                _ => return Value::Null,
            };
            ask(app, Format::Duration, Some([Value::Double(seconds), Value::Int(style as i64)]), 2)
        }
        Standard::TzOffset => match first {
            None | Some(Value::Null) => Value::Int(offset(app, Value::Null)),
            _ => when(first).map_or(Value::Null, |at| Value::Int(offset(app, at))),
        },
        Standard::DateParts => {
            let Some(at) = double(first).filter(|n| n.abs() < 1e12) else { return Value::Null };
            let utc = second.is_some_and(Value::is_truthy);
            let shift = if utc { 0 } else { offset(app, Value::Double(at)) };
            parts(at, shift)
        }
        Standard::Digits => {
            let text = typed(first);
            Value::string(&unicode::digits(&text).map(|d| char::from(b'0' + d)).collect::<String>())
        }
        Standard::Integer => {
            let text = typed(first);
            let mut digits = unicode::digits(&text).peekable();
            if digits.peek().is_none() {
                return Value::Null;
            }
            digits.try_fold(0i64, |n, d| n.checked_mul(10)?.checked_add(i64::from(d))).map_or(Value::Null, Value::Int)
        }
        Standard::WithoutEmoji => Value::string(&unicode::without_emoji(&typed(first))),
    }
}

fn typed(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => v.text(),
    }
}

fn parts(at: f64, shift: i64) -> Value {
    let local = at.floor() as i64 + shift;
    let (days, seconds) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let field = |name: &str, n: i64| (Rc::from(name), Value::Int(n));
    Value::Record(Record::from_pairs([
        field("year", year),
        field("month", month),
        field("day", day),
        field("hour", seconds / 3600),
        field("minute", seconds / 60 % 60),
        field("second", seconds % 60),
        field("weekday", (days + 4).rem_euclid(7) + 1),
        field("tzOffset", shift),
    ]))
}
