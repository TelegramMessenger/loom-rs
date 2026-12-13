use std::rc::Rc;

use crate::Value;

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

pub trait Host {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value>;
    fn unsubscribe(&mut self, subscription: u64);
    fn call(&mut self, function: u32, args: &[Value]) -> Value;
    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>>;
    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value>;
    fn language(&mut self);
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

    fn language(&mut self) {}
}
