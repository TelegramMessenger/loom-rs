use std::rc::Rc;

use crate::host::{DateStyle, Format, Host};
use crate::{Record, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standard {
    Bytes,
    Duration,
    Number,
    Percent,
    DateTime,
    Time,
    Currency,
    TzOffset,
    DateParts,
}

impl Standard {
    fn named(name: &str) -> Option<Standard> {
        Some(match name {
            "format.bytes" => Standard::Bytes,
            "format.duration" => Standard::Duration,
            "format.number" => Standard::Number,
            "format.percent" => Standard::Percent,
            "format.dateTime" => Standard::DateTime,
            "format.time" => Standard::Time,
            "format.currency" => Standard::Currency,
            "time.tzOffset" => Standard::TzOffset,
            "time.dateParts" => Standard::DateParts,
            _ => return None,
        })
    }
}

pub(crate) struct Environment {
    app: Box<dyn Host>,
    standard: Box<[Option<Standard>]>,
}

impl Environment {
    pub(crate) fn new(functions: &[Rc<str>], app: Box<dyn Host>) -> Environment {
        Environment { app, standard: functions.iter().map(|f| Standard::named(f)).collect() }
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
            Some(standard) => call(standard, args, &mut *self.app),
            None => self.app.call(function, args),
        }
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        self.app.string(key, args)
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        self.app.format(format, args)
    }

    fn language(&mut self) {
        self.app.language();
    }
}

fn date(args: &[Value]) -> Option<f64> {
    args.first().and_then(Value::as_finite_double).filter(|n| n.abs() < 1e12)
}

fn text(asked: Option<Value>) -> Value {
    match asked {
        Some(Value::String(s)) if s.len() <= crate::vm::STRING_LIMIT => Value::String(s),
        _ => Value::Null,
    }
}

fn offset(app: &mut dyn Host, at: Value) -> i64 {
    match app.format(Format::UtcOffset, &[at]) {
        Some(Value::Int(seconds)) if seconds.abs() <= 86_400 => seconds,
        Some(Value::Double(seconds)) if seconds.abs() <= 86_400.0 && seconds.fract() == 0.0 => seconds as i64,
        _ => 0,
    }
}

fn call(standard: Standard, args: &[Value], app: &mut dyn Host) -> Value {
    let first = args.first().and_then(Value::as_finite_double);
    match standard {
        Standard::Bytes => first.map_or(Value::Null, |n| Value::string(&bytes(n))),
        Standard::Duration => first.map_or(Value::Null, |n| Value::string(&duration(n))),
        Standard::Percent => {
            let digits = args.get(1).and_then(Value::as_int).unwrap_or(0).clamp(0, 4) as usize;
            first.map_or(Value::Null, |f| Value::string(&percent(f, digits)))
        }
        Standard::Currency => match (args.len(), args.first().and_then(Value::as_int)) {
            (2, Some(amount)) => Value::string(&currency(amount, &args[1].text())),
            _ => Value::Null,
        },
        Standard::Number => match first.filter(|n| n.abs() < 1e18) {
            Some(n) => text(app.format(Format::Number, &[Value::Int(n.round() as i64), Value::Int(0)])),
            None => Value::Null,
        },
        Standard::DateTime | Standard::Time => {
            let style = if standard == Standard::Time { DateStyle::Time } else { DateStyle::RelativeDateTime };
            match date(args) {
                Some(at) => text(app.format(Format::Date, &[Value::Double(at), Value::Int(style as i64)])),
                None => Value::Null,
            }
        }
        Standard::TzOffset => Value::Int(offset(app, date(args).map_or(Value::Null, Value::Double))),
        Standard::DateParts => {
            let Some(at) = date(args) else { return Value::Null };
            let utc = args.get(1).is_some_and(Value::is_truthy);
            let shift = if utc { 0 } else { offset(app, Value::Double(at)) };
            parts(at, shift)
        }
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

const BYTE_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

fn bytes(n: f64) -> String {
    let mut v = n.max(0.0);
    let mut i = 0;
    while v >= 1024.0 && i < BYTE_UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        return format!("{} B", v as i64);
    }
    let tenths = (v * 10.0).round();
    if tenths < 9_007_199_254_740_992.0 {
        let scaled = tenths as i64;
        let (whole, frac) = (scaled / 10, scaled % 10);
        return if frac == 0 {
            format!("{whole} {}", BYTE_UNITS[i])
        } else {
            format!("{whole}.{frac} {}", BYTE_UNITS[i])
        };
    }
    let rounded = tenths / 10.0;
    let shown = if rounded == rounded.round() { format!("{rounded:.0}") } else { format!("{rounded:.1}") };
    format!("{shown} {}", BYTE_UNITS[i])
}

fn duration(n: f64) -> String {
    let total = n.clamp(0.0, 1e9) as i64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn percent(f: f64, digits: usize) -> String {
    let pct = f * 100.0;
    if digits == 0 && pct.abs() < 9_007_199_254_740_992.0 {
        let rounded = pct.round_ties_even();
        if rounded == 0.0 && rounded.is_sign_negative() {
            return "-0%".to_string();
        }
        return format!("{}%", rounded as i64);
    }
    format!("{pct:.digits$}%")
}

struct Currency {
    symbol: &'static str,
    thousands: &'static str,
    decimal: &'static str,
    left: bool,
    space: bool,
    digits: u32,
}

const fn money(
    symbol: &'static str,
    thousands: &'static str,
    decimal: &'static str,
    left: bool,
    space: bool,
    digits: u32,
) -> Currency {
    Currency { symbol, thousands, decimal, left, space, digits }
}

const DOLLAR: Currency = money("$", ",", ".", true, false, 2);

const CURRENCIES: [(&str, Currency); 15] = [
    ("USD", DOLLAR),
    ("EUR", money("€", "\u{a0}", ",", false, true, 2)),
    ("GBP", money("£", ",", ".", true, false, 2)),
    ("RUB", money("₽", "\u{a0}", ",", false, true, 2)),
    ("UAH", money("₴", "\u{a0}", ",", false, false, 2)),
    ("INR", money("₹", ",", ".", true, false, 2)),
    ("CNY", money("¥", ",", ".", true, false, 2)),
    ("JPY", money("¥", ",", ".", true, false, 0)),
    ("KRW", money("₩", ",", ".", true, false, 0)),
    ("BRL", money("R$", ".", ",", true, true, 2)),
    ("TRY", money("TL", ".", ",", false, true, 2)),
    ("CHF", money("CHF", "'", ".", false, true, 2)),
    ("IDR", money("Rp", ".", ",", true, false, 2)),
    ("XTR", money("", ",", ".", true, false, 0)),
    ("TON", money("", ",", ".", true, false, 9)),
];

fn resolved(code: &str) -> &'static Currency {
    let find = |code: &str| CURRENCIES.iter().find(|(c, _)| *c == code).map(|(_, currency)| currency);
    if let Some(direct) = find(code) {
        return direct;
    }
    if code.bytes().any(|b| b.is_ascii_lowercase()) {
        return find(&code.to_uppercase()).unwrap_or(&DOLLAR);
    }
    &DOLLAR
}

fn currency(amount: i64, code: &str) -> String {
    let c = resolved(code);
    let mut out = String::new();
    if amount < 0 {
        out.push('-');
    }
    if c.left {
        out.push_str(c.symbol);
        if c.space {
            out.push(' ');
        }
    }
    let unit = 10u64.pow(c.digits);
    let magnitude = amount.unsigned_abs();
    let digits = (magnitude / unit).to_string();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(c.thousands);
        }
        out.push(d);
    }
    if c.digits > 0 {
        out.push_str(c.decimal);
        out.push_str(&format!("{:0width$}", magnitude % unit, width = c.digits as usize));
    }
    if !c.left {
        if c.space {
            out.push(' ');
        }
        out.push_str(c.symbol);
    }
    out
}
