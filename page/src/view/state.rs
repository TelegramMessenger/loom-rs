use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;

use super::Event;
use super::watch::Watch;
use crate::limits::{COLLECTION_ITEMS, VALUE_NODES};
use crate::time;
use crate::{Document, Record, Value, vm};

pub(super) const CHANGED: u8 = 1;
pub(super) const SEARCHED: u8 = 2;

pub(super) fn same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || a == b,
        _ => old == new,
    }
}

fn is_collection(v: &Value) -> bool {
    matches!(v, Value::List(_) | Value::Record(_))
}

fn admits(v: &Value) -> bool {
    vm::consumed(v) <= VALUE_NODES
}

pub(super) struct State<'a> {
    pub(super) slots: &'a mut [Value],
    pub(super) dirty: &'a mut [u8],
    pub(super) changed: &'a mut Vec<u32>,
    pub(super) fresh: &'a mut [u64],
    pub(super) watch: &'a mut Option<Box<Watch>>,
}

impl State<'_> {
    pub(super) fn mark(&mut self, slot: usize) {
        time::mark(self.fresh, slot);
        if let Some(watch) = self.watch {
            watch.touch(slot);
        }
        if mem::replace(&mut self.dirty[slot], CHANGED) & CHANGED == 0 {
            self.changed.push(slot as u32);
        }
    }

    pub(super) fn report(&mut self, document: &Document, events: &mut VecDeque<Event>) {
        if let Some(watch) = self.watch {
            watch.report(document, self.slots, events);
        }
    }

    pub(super) fn set(&mut self, slot: usize, value: Value) -> bool {
        if same(&self.slots[slot], &value) {
            return false;
        }
        self.slots[slot] = value;
        self.mark(slot);
        true
    }

    pub(super) fn append(&mut self, slot: usize, item: Value) {
        let check = is_collection(&item);
        let Value::List(list) = &mut self.slots[slot] else {
            let list = Value::list(vec![item]);
            if !check || admits(&list) {
                self.set(slot, list);
            }
            return;
        };
        Rc::make_mut(list).push(item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list).pop();
            }
            return;
        }
        self.mark(slot);
    }

    pub(super) fn remove(&mut self, slot: usize, index: &Value) {
        let Value::List(list) = &mut self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        Rc::make_mut(list).remove(i as usize);
        self.mark(slot);
    }

    fn edit(&mut self, slot: usize, index: &Value, written: &Value, edit: impl FnOnce(&Value) -> Option<Value>) {
        let Value::List(list) = &self.slots[slot] else { return };
        let Some(i) = index.as_int().filter(|i| (0..list.len() as i64).contains(i)) else { return };
        let i = i as usize;
        let Some(item) = edit(&list[i]) else { return };
        if item == list[i] {
            return;
        }
        let check = is_collection(written) && vm::consumed(&item) > vm::consumed(&list[i]);
        let Value::List(list) = &mut self.slots[slot] else { return };
        let old = mem::replace(&mut Rc::make_mut(list)[i], item);
        if check && !admits(&self.slots[slot]) {
            if let Value::List(list) = &mut self.slots[slot] {
                Rc::make_mut(list)[i] = old;
            }
            return;
        }
        self.mark(slot);
    }

    pub(super) fn set_field(&mut self, slot: usize, index: &Value, field: &str, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |item| {
                let Value::Record(record) = item else { return None };
                let mut record = record.clone();
                record.set(field, value.clone());
                Some(Value::Record(record))
            }),
            Value::Record(record) if index.is_null() => {
                let mut record = record.clone();
                let check = is_collection(&value);
                record.set(field, value);
                let record = Value::Record(record);
                if !check || admits(&record) {
                    self.set(slot, record);
                }
            }
            Value::Record(outer) => {
                let key = index.as_text();
                let Some(Value::Record(inner)) = outer.get(&key) else { return };
                let mut inner = inner.clone();
                let check = is_collection(&value);
                inner.set(field, value);
                let mut outer = outer.clone();
                outer.set(&key, Value::Record(inner));
                let outer = Value::Record(outer);
                if !check || admits(&outer) {
                    self.set(slot, outer);
                }
            }
            _ => {}
        }
    }

    pub(super) fn set_index(&mut self, slot: usize, index: &Value, value: Value) {
        match &self.slots[slot] {
            Value::List(_) => self.edit(slot, index, &value, |_| Some(value.clone())),
            Value::Record(record) => {
                let mut record: Record = record.clone();
                let check = is_collection(&value);
                record.set(&index.as_text(), value);
                let record = Value::Record(record);
                if record.as_record().is_some_and(|r| r.len() <= COLLECTION_ITEMS) && (!check || admits(&record)) {
                    self.set(slot, record);
                }
            }
            _ => {}
        }
    }
}
