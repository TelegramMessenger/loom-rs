use std::rc::Rc;

use crate::Value;
use crate::drawing::{Look, Text};
use crate::faults::{Failure, Fault, Mistake, Stops};
use crate::layout::{Rect, TextSize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Number,
    Percent,
    Currency,
    Date,
    RelativeDate,
    FileSize,
    Duration,
    UtcOffset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateStyle {
    Short,
    Medium,
    Long,
    Time,
    DateTime,
    RelativeDateTime,
}

impl DateStyle {
    pub fn named(name: &str) -> Option<DateStyle> {
        Some(match name {
            "short" => DateStyle::Short,
            "medium" => DateStyle::Medium,
            "long" => DateStyle::Long,
            "time" => DateStyle::Time,
            "dateTime" => DateStyle::DateTime,
            "relative" => DateStyle::RelativeDateTime,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationStyle {
    Units,
    Clock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlace {
    Unknown,
    At(u64),
    Nowhere,
}

pub trait Host {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value>;
    fn unsubscribe(&mut self, subscription: u64);
    fn call(&mut self, function: u32, args: &[Value]) -> Value;
    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>>;
    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value>;
    fn locale(&mut self);
    fn speak(&mut self, _language: &str) {}
    fn new_day(&mut self) {}
    fn dated(&self) -> bool {
        false
    }
    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value>;
    fn row_with_key(&mut self, _list: u64, _key: &Value) -> RowPlace {
        RowPlace::Unknown
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize;
    fn measure(&mut self, look: &Look, max_width: f64, max_height: f64) -> Option<(f64, f64)>;

    fn text_at(&mut self, _text: &Text, _within: Rect, _size: (f64, f64), _point: (f64, f64)) -> Option<u32> {
        None
    }

    fn forget_text(&mut self, _layout: u64) {}

    fn lift(&mut self, _node: u32, _scope: &[Value]) {}

    fn lifted(&self, _node: u32, _locals: &[Value]) -> bool {
        false
    }

    fn fault(&mut self, _fault: &Fault) {}

    fn fault_place(&mut self, _expr: usize, _at: usize) -> Option<u32> {
        None
    }

    fn expression_place(&mut self, _expr: usize) -> Option<u32> {
        None
    }

    fn failed(&mut self, _place: u32, _failure: Failure) -> bool {
        false
    }

    fn refused(&mut self) -> Option<Rc<str>> {
        None
    }

    fn refused_rows(&mut self) -> Vec<(u64, Rc<str>)> {
        Vec::new()
    }

    fn ask(&mut self, function: u32, args: &[Value]) -> Option<Value> {
        Some(self.call(function, args))
    }

    fn blame(&mut self, _expr: usize, _at: usize) {}

    fn mistake(&mut self) -> Option<Box<Mistake>> {
        None
    }

    fn tell(&mut self, _mistake: &Mistake, _stops: Stops) {}
}

pub struct NoHost;

impl Host for NoHost {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize::default()
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}
