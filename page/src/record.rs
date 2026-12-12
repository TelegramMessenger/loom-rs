use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::Value;

const LINEAR_LIMIT: usize = 12;
const INTERN_LIMIT: usize = 1 << 14;
const DETACHED: u32 = u32::MAX;

#[derive(Debug)]
pub struct Shape {
    id: u32,
    keys: Box<[Rc<str>]>,
    lookup: Option<HashMap<Rc<str>, usize>>,
}

struct Interner {
    table: HashMap<Box<[Rc<str>]>, Rc<Shape>>,
    next: u32,
    empty: Rc<Shape>,
}

thread_local! {
    static INTERNER: RefCell<Interner> = RefCell::new(Interner {
        table: HashMap::new(),
        next: 2,
        empty: Rc::new(Shape { id: 1, keys: Box::new([]), lookup: None }),
    });
}

impl Shape {
    fn new(id: u32, keys: Box<[Rc<str>]>) -> Self {
        let lookup = (keys.len() > LINEAR_LIMIT).then(|| keys.iter().cloned().zip(0..).collect());
        Shape { id, keys, lookup }
    }

    pub fn empty() -> Rc<Shape> {
        INTERNER.with(|interner| interner.borrow().empty.clone())
    }

    pub fn of_sorted(keys: Vec<Rc<str>>) -> Rc<Shape> {
        INTERNER.with(|interner| {
            let mut interner = interner.borrow_mut();
            if keys.is_empty() {
                return interner.empty.clone();
            }
            if let Some(shape) = interner.table.get(keys.as_slice()) {
                return shape.clone();
            }
            let keys = keys.into_boxed_slice();
            if interner.table.len() >= INTERN_LIMIT {
                return Rc::new(Shape::new(DETACHED, keys));
            }
            let shape = Rc::new(Shape::new(interner.next, keys.clone()));
            interner.next = interner.next.wrapping_add(1).max(2);
            interner.table.insert(keys, shape.clone());
            shape
        })
    }

    pub fn of(mut keys: Vec<Rc<str>>) -> Rc<Shape> {
        keys.sort();
        keys.dedup();
        Shape::of_sorted(keys)
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn keys(&self) -> &[Rc<str>] {
        &self.keys
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn index_of(&self, key: &str) -> Option<usize> {
        match &self.lookup {
            Some(lookup) => lookup.get(key).copied(),
            None => self.keys.iter().position(|k| &**k == key),
        }
    }

    fn same(a: &Rc<Shape>, b: &Rc<Shape>) -> bool {
        Rc::ptr_eq(a, b) || (a.id == b.id && a.id != DETACHED) || a.keys == b.keys
    }
}

#[derive(Clone, Debug)]
pub struct Record {
    shape: Rc<Shape>,
    values: Rc<[Value]>,
}

impl Record {
    pub fn new(shape: Rc<Shape>, values: Vec<Value>) -> Self {
        assert_eq!(shape.len(), values.len());
        Record { shape, values: values.into() }
    }

    pub fn shared(shape: Rc<Shape>, values: Rc<[Value]>) -> Self {
        assert_eq!(shape.len(), values.len());
        Record { shape, values }
    }

    pub fn empty() -> Self {
        Record { shape: Shape::empty(), values: Rc::new([]) }
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (Rc<str>, Value)>) -> Self {
        let mut pairs: Vec<(Rc<str>, Value)> = pairs.into_iter().collect();
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        let mut unique: Vec<(Rc<str>, Value)> = Vec::with_capacity(pairs.len());
        for pair in pairs {
            match unique.last_mut() {
                Some(last) if last.0 == pair.0 => *last = pair,
                _ => unique.push(pair),
            }
        }
        let (keys, values): (Vec<_>, Vec<_>) = unique.into_iter().unzip();
        Record::new(Shape::of_sorted(keys), values)
    }

    pub fn shape(&self) -> &Rc<Shape> {
        &self.shape
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.shape.index_of(key).map(|i| &self.values[i])
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.shape.keys.iter().zip(self.values.iter())
    }

    pub fn set(&mut self, key: &str, value: Value) {
        if let Some(i) = self.shape.index_of(key) {
            self.values_mut()[i] = value;
            return;
        }
        let at = self.shape.keys.partition_point(|k| &**k < key);
        let mut keys = self.shape.keys.to_vec();
        keys.insert(at, key.into());
        let mut values = self.values.to_vec();
        values.insert(at, value);
        self.shape = Shape::of_sorted(keys);
        self.values = values.into();
    }

    pub fn remove(&mut self, key: &str) {
        if let Some(i) = self.shape.index_of(key) {
            let mut keys = self.shape.keys.to_vec();
            keys.remove(i);
            let mut values = self.values.to_vec();
            values.remove(i);
            self.shape = Shape::of_sorted(keys);
            self.values = values.into();
        }
    }

    pub fn merging(&self, other: &Record) -> Record {
        let mut out = self.clone();
        for (key, value) in other.iter() {
            out.set(key, value.clone());
        }
        out
    }

    fn values_mut(&mut self) -> &mut [Value] {
        if Rc::get_mut(&mut self.values).is_none() {
            self.values = self.values.iter().cloned().collect();
        }
        Rc::get_mut(&mut self.values).unwrap()
    }
}

impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        if Rc::ptr_eq(&self.values, &other.values) && Rc::ptr_eq(&self.shape, &other.shape) {
            return true;
        }
        Shape::same(&self.shape, &other.shape) && self.values == other.values
    }
}

impl Hash for Record {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.shape.keys.hash(state);
        self.values.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(pairs: &[(&str, i64)]) -> Record {
        Record::from_pairs(pairs.iter().map(|(k, v)| (Rc::from(*k), Value::Int(*v))))
    }

    #[test]
    fn keys_are_sorted_and_shapes_shared() {
        let a = record(&[("b", 2), ("a", 1)]);
        let b = record(&[("a", 1), ("b", 2)]);
        assert_eq!(a.shape().keys().iter().map(|k| &**k).collect::<Vec<_>>(), ["a", "b"]);
        assert!(Rc::ptr_eq(a.shape(), b.shape()));
        assert_eq!(a, b);
        assert_ne!(a, record(&[("a", 1), ("c", 2)]));
    }

    #[test]
    fn later_duplicate_keys_win() {
        let r = record(&[("a", 1), ("a", 2)]);
        assert_eq!(r.get("a"), Some(&Value::Int(2)));
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn setting_copies_on_write() {
        let a = record(&[("a", 1)]);
        let mut b = a.clone();
        b.set("a", Value::Int(5));
        b.set("0", Value::Int(0));
        assert_eq!(a.get("a"), Some(&Value::Int(1)));
        assert_eq!(b.shape().keys().iter().map(|k| &**k).collect::<Vec<_>>(), ["0", "a"]);
        b.remove("0");
        assert_eq!(b, record(&[("a", 5)]));
    }

    #[test]
    fn many_keys_use_a_table() {
        let pairs: Vec<(String, i64)> = (0..20).map(|i| (format!("k{i:02}"), i)).collect();
        let r = Record::from_pairs(pairs.iter().map(|(k, v)| (Rc::from(k.as_str()), Value::Int(*v))));
        assert_eq!(r.get("k13"), Some(&Value::Int(13)));
        assert_eq!(r.get("k20"), None);
    }
}
