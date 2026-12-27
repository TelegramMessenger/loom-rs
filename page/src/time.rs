use std::rc::Rc;

use crate::handlers::Target;
use crate::vm::equal;
use crate::{Document, TimerKind, Value};

pub(crate) const MAX_TIMERS: usize = 256;
pub(crate) const MAX_SECONDS: f64 = 3600.0;
pub(crate) const MAX_KEY_BYTES: usize = 128;
const TICK_MS: f64 = 33.0;
const MAX_FPS: f64 = 60.0;
const MAX_FRAME: f64 = 0.25;

pub(crate) fn words(slots: usize) -> usize {
    slots.div_ceil(64)
}

pub(crate) fn mark(set: &mut [u64], slot: usize) {
    set[slot / 64] |= 1 << (slot % 64);
}

pub(crate) fn meets(a: &[u64], b: &[u64]) -> bool {
    a.iter().zip(b).any(|(x, y)| x & y != 0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Tick,
    Now,
    Frame,
    App,
}

pub(crate) struct SourcePlan {
    pub kind: Kind,
    pub deps: Box<[u64]>,
}

pub(crate) struct SourcePlans {
    pub sources: Box<[SourcePlan]>,
    pub deps: Box<[u64]>,
    pub change: bool,
}

impl SourcePlans {
    pub fn prepare(document: &Document) -> SourcePlans {
        let n = words(document.state.len());
        let mut all = vec![0; n];
        let sources = document
            .sources
            .iter()
            .map(|s| {
                let kind = match document.functions.get(s.function as usize).map(|f| &**f) {
                    Some("time.tick") => Kind::Tick,
                    Some("time.now") => Kind::Now,
                    Some("time.frame") => Kind::Frame,
                    _ => Kind::App,
                };
                let mut deps = vec![0; n];
                for &a in &s.args {
                    for &slot in document.exprs[a as usize].deps() {
                        if slot < document.state.len() {
                            mark(&mut deps, slot);
                            mark(&mut all, slot);
                        }
                    }
                }
                SourcePlan { kind, deps: deps.into() }
            })
            .collect();
        let change = document.engine_name(".change");
        let change = document.handlers.iter().any(|h| &*h.name == change);
        SourcePlans { sources, deps: all.into(), change }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Due {
    Timer(u64),
    Source(u32),
    Now(u32),
    Sleep(u64),
    Timeout(u64),
}

#[derive(Clone, Copy)]
struct Entry {
    due: f64,
    interval: f64,
    order: u64,
    what: Due,
}

pub(crate) struct Timer {
    pub handle: u64,
    pub kind: TimerKind,
    pub key: Option<Rc<str>>,
    pub body: u32,
    pub target: Target,
    pub locals: Vec<Value>,
}

#[derive(Default)]
pub(crate) enum Running {
    #[default]
    Idle,
    Tick {
        count: i64,
        limit: i64,
    },
    Now,
    Frame {
        elapsed: f64,
    },
}

#[derive(Default)]
pub(crate) struct Subscription {
    pub id: u64,
    pub args: Vec<Value>,
    pub running: Running,
}

pub(crate) struct Start {
    pub running: Running,
    pub emitted: Option<Value>,
    pub every: Option<(f64, f64)>,
}

pub(crate) struct Clock {
    pub now: f64,
    pub utc: f64,
    pub started: bool,
    entries: Vec<Entry>,
    pub timers: Vec<Timer>,
    handles: u64,
    order: u64,
}

pub(crate) enum Scheduled {
    Handle(u64),
    Suppressed,
    Rejected,
}

pub(crate) fn handle_text(handle: u64) -> Value {
    Value::string(&format!("loom-timer:{handle}"))
}

fn handle_of(value: &Value) -> Option<u64> {
    value.as_str()?.strip_prefix("loom-timer:")?.parse().ok()
}

pub(crate) fn is_handle(value: &Value) -> bool {
    handle_of(value).is_some()
}

impl Clock {
    pub fn new() -> Clock {
        Clock { now: 0.0, utc: 0.0, started: false, entries: Vec::new(), timers: Vec::new(), handles: 0, order: 0 }
    }

    pub fn number_after(&mut self, other: &Clock) {
        self.handles = other.handles;
    }

    fn add(&mut self, after: f64, interval: f64, what: Due) {
        self.order += 1;
        self.entries.push(Entry { due: self.now + after, interval, order: self.order, what });
    }

    pub fn add_once(&mut self, after: f64, what: Due) {
        self.add(after, 0.0, what);
    }

    pub fn drop_entry(&mut self, what: Due) {
        if let Some(i) = self.entries.iter().position(|e| e.what == what) {
            self.entries.swap_remove(i);
        }
    }

    pub fn start(&mut self, now: f64) {
        for e in &mut self.entries {
            e.due += now;
        }
        self.now = now;
        self.started = true;
    }

    pub fn time_of_day(&self) -> f64 {
        self.now + self.utc
    }

    pub fn realign(&mut self, source: u32) {
        let time = self.time_of_day();
        if let Some(e) = self.entries.iter_mut().find(|e| e.what == Due::Now(source)) {
            e.due = self.now - time.rem_euclid(e.interval);
        }
    }

    pub fn next(&self) -> f64 {
        self.entries.iter().map(|e| e.due).fold(f64::INFINITY, f64::min)
    }

    pub fn due(&mut self, until: f64) -> Option<(Due, u32)> {
        let mut best: Option<usize> = None;
        for (i, e) in self.entries.iter().enumerate() {
            if e.due <= until
                && best.is_none_or(|b| {
                    let b = &self.entries[b];
                    (e.due, e.order) < (b.due, b.order)
                })
            {
                best = Some(i);
            }
        }
        let i = best?;
        let entry = self.entries[i];
        self.now = self.now.max(entry.due);
        if let Due::Now(_) = entry.what {
            let mut due = until + entry.interval - (until + self.utc).rem_euclid(entry.interval);
            if due - entry.due < entry.interval / 2.0 {
                due += entry.interval;
            }
            self.entries[i].due = due.max(until.next_up());
            Some((entry.what, 1))
        } else if entry.interval > 0.0 {
            let mut due = entry.due + entry.interval;
            let mut periods: u32 = 1;
            if due <= until {
                let skipped = ((until - due) / entry.interval).floor().max(0.0);
                due += skipped * entry.interval;
                periods = periods.saturating_add(skipped as u32);
                while due <= until {
                    let stepped = due + entry.interval;
                    due = if stepped > due { stepped } else { until.next_up() };
                    periods = periods.saturating_add(1);
                }
            }
            self.entries[i].due = due;
            Some((entry.what, periods))
        } else {
            self.entries.swap_remove(i);
            Some((entry.what, 1))
        }
    }

    pub fn schedule(&mut self, kind: TimerKind, key: Option<Rc<str>>, seconds: f64) -> Scheduled {
        if !seconds.is_finite() || !(0.0..=MAX_SECONDS).contains(&seconds) {
            return Scheduled::Rejected;
        }
        if let Some(name) = &key
            && let Some(old) = self.timers.iter().find(|t| t.kind == kind && t.key.as_deref() == Some(&**name))
        {
            if kind == TimerKind::Throttle {
                return Scheduled::Suppressed;
            }
            let handle = old.handle;
            self.cancel(handle);
        }
        if self.timers.len() >= MAX_TIMERS {
            return Scheduled::Rejected;
        }
        let least = match kind {
            TimerKind::After | TimerKind::Debounce => 0.001,
            TimerKind::Every | TimerKind::Throttle => 0.01,
        };
        let interval = seconds.max(least);
        self.handles += 1;
        let handle = self.handles;
        self.add(interval, if kind == TimerKind::Every { interval } else { 0.0 }, Due::Timer(handle));
        self.timers.push(Timer { handle, kind, key, body: 0, target: Target::Discard, locals: Vec::new() });
        Scheduled::Handle(handle)
    }

    pub fn timer(&mut self, handle: u64) -> Option<&mut Timer> {
        self.timers.iter_mut().find(|t| t.handle == handle)
    }

    pub fn cancel(&mut self, handle: u64) -> Option<Timer> {
        let i = self.timers.iter().position(|t| t.handle == handle)?;
        self.drop_entry(Due::Timer(handle));
        Some(self.timers.swap_remove(i))
    }

    pub fn cancel_value(&mut self, value: &Value) {
        if let Some(handle) = handle_of(value) {
            self.cancel(handle);
        }
    }

    pub fn unsubscribe(&mut self, source: u32) {
        self.drop_entry(Due::Source(source));
        self.drop_entry(Due::Now(source));
    }

    pub fn add_source(&mut self, source: u32, running: &Running, after: f64, interval: f64) {
        let what = if let Running::Now = running { Due::Now(source) } else { Due::Source(source) };
        self.add(after, interval, what);
    }

    pub fn subscribe(&self, kind: Kind, args: &[Value], previous: Option<&[Value]>, current: &Value) -> Start {
        let resumes = |at: usize| {
            previous.is_some_and(|p| equal(p.get(at).unwrap_or(&Value::Null), args.get(at).unwrap_or(&Value::Null)))
        };
        let truthy = |at: usize| args.get(at).is_none_or(Value::is_truthy);
        let idle = |emitted| Start { running: Running::Idle, emitted, every: None };
        match kind {
            Kind::Tick => {
                let limit = args.get(1).and_then(Value::as_int).unwrap_or(0).max(0);
                let resume = resumes(2);
                let count = if resume { current.as_int().unwrap_or(0).max(0) } else { 0 };
                let emitted = (!resume).then_some(Value::Int(0));
                if !truthy(3) || (limit != 0 && count >= limit) {
                    return idle(emitted);
                }
                let interval = tick_interval(args.first());
                Start { running: Running::Tick { count, limit }, emitted, every: Some((interval, interval)) }
            }
            Kind::Now => {
                let emitted = Some(Value::Double(self.time_of_day()));
                if !truthy(1) {
                    return idle(emitted);
                }
                let interval = tick_interval(args.first());
                Start {
                    running: Running::Now,
                    emitted,
                    every: Some((interval - self.time_of_day().rem_euclid(interval), interval)),
                }
            }
            Kind::Frame => {
                let resume = resumes(1);
                let elapsed = if resume { current.as_double().unwrap_or(0.0).max(0.0) } else { 0.0 };
                let emitted = (!resume).then_some(Value::Int(0));
                if !truthy(2) {
                    return idle(emitted);
                }
                let fps = args.first().and_then(Value::as_double).unwrap_or(0.0);
                let interval = 1.0 / if fps > 0.0 && fps < MAX_FPS { fps } else { MAX_FPS };
                Start { running: Running::Frame { elapsed }, emitted, every: Some((interval, interval)) }
            }
            Kind::App => idle(None),
        }
    }

    pub fn fire(&mut self, source: u32, running: &mut Running, periods: u32) -> Option<Value> {
        match running {
            Running::Idle => None,
            Running::Tick { count, limit } => {
                *count += 1;
                if *limit != 0 && *count >= *limit {
                    self.unsubscribe(source);
                }
                Some(Value::Int(*count))
            }
            Running::Now => {
                let entry = self.entries.iter().find(|e| e.what == Due::Now(source))?;
                let half = entry.interval / 2.0;
                let middle = entry.due + self.utc - half;
                Some(Value::Double(middle - middle.rem_euclid(entry.interval)))
            }
            Running::Frame { elapsed } => {
                let interval = self.entries.iter().find(|e| e.what == Due::Source(source)).map_or(0.0, |e| e.interval);
                *elapsed += (interval * f64::from(periods)).min(MAX_FRAME) * 1000.0;
                Some(Value::Int(elapsed.round() as i64))
            }
        }
    }
}

fn tick_interval(ms: Option<&Value>) -> f64 {
    let ms = ms.and_then(Value::as_double).filter(|m| m.is_finite()).unwrap_or(1000.0);
    ms.max(TICK_MS) / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers_of_two_kinds_with_one_key_stay_apart() {
        let mut clock = Clock::new();
        let mut schedule = |kind| clock.schedule(kind, Some("a".into()), 1.0);
        assert!(matches!(schedule(TimerKind::Debounce), Scheduled::Handle(1)));
        assert!(matches!(schedule(TimerKind::Throttle), Scheduled::Handle(2)));
        assert!(matches!(schedule(TimerKind::Debounce), Scheduled::Handle(3)));
        assert!(matches!(schedule(TimerKind::Throttle), Scheduled::Suppressed));
        let mut schedule = |kind| clock.schedule(kind, Some("b".into()), 1.0);
        assert!(matches!(schedule(TimerKind::Throttle), Scheduled::Handle(4)));
        assert!(matches!(schedule(TimerKind::Debounce), Scheduled::Handle(5)));
        assert!(matches!(schedule(TimerKind::Throttle), Scheduled::Suppressed));
        assert_eq!(clock.timers.iter().map(|timer| timer.handle).collect::<Vec<_>>(), [2, 3, 4, 5]);
    }
}
