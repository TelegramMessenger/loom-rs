use crate::Value;

pub trait Host {
    fn subscribe(&mut self, subscription: u64, function: u32, args: &[Value]) -> Option<Value>;
    fn unsubscribe(&mut self, subscription: u64);
}

pub struct NoHost;

impl Host for NoHost {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}
}
