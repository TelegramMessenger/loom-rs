use std::rc::Rc;

use crate::Value;

pub trait Host {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value>;
    fn unsubscribe(&mut self, subscription: u64);
    fn call(&mut self, function: u32, args: &[Value]) -> Value;
    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>>;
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

    fn language(&mut self) {}
}
