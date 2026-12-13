use std::collections::HashMap;
use std::mem;

use crate::limits::COLLECTION_ITEMS;
use crate::machine::{Machine, Program};
use crate::{Document, Expr, Instr, NodeKind, PropKey, PropValue, Value};

pub const NO_ITEM: u32 = u32::MAX;
const NONE: u32 = u32::MAX;
const KEY_ITEM: u32 = NONE;
const KEY_FIXED: u32 = NONE - 1;

pub const ADDED: u8 = 1;
pub const PROPS: u8 = 2;
pub const CHILDREN: u8 = 4;

pub fn slot_bit(slot: usize) -> u64 {
    1 << slot.min(63)
}

pub const ENVIRONMENT: u64 = 1 << 63;

fn asking(exprs: &[Expr]) -> Vec<bool> {
    let mut callers = vec![Vec::new(); exprs.len()];
    for (x, e) in exprs.iter().enumerate() {
        for i in &e.code {
            if let Instr::Apply(f, _) | Instr::Each(_, f, _) = i
                && let Some(f) = usize::try_from(*f).ok().filter(|&f| f < exprs.len())
            {
                callers[f].push(x);
            }
        }
    }
    let mut asks: Vec<bool> = exprs
        .iter()
        .map(|e| {
            e.code.iter().any(|i| match i {
                Instr::Host(..) => true,
                Instr::Call(b, _) => b.needs_environment(),
                _ => false,
            })
        })
        .collect();
    let mut queue: Vec<usize> = (0..exprs.len()).filter(|&x| asks[x]).collect();
    while let Some(f) = queue.pop() {
        for &x in &callers[f] {
            if !asks[x] {
                asks[x] = true;
                queue.push(x);
            }
        }
    }
    asks
}

fn same(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Double(a), Value::Double(b)) => a.to_bits() == b.to_bits(),
        _ => old == new,
    }
}

#[derive(Clone, Copy)]
struct Prop {
    expr: u32,
    slot: u32,
    mask: u64,
    locals: bool,
}

#[derive(Clone, Copy, Default)]
struct Plan {
    first: u32,
    count: u32,
    own: u64,
    inner: u64,
    locals: bool,
    inner_locals: bool,
    shape: u32,
    fixed: u32,
    key: u32,
    key_mask: u64,
}

impl Plan {
    fn below(&self) -> u64 {
        self.own | self.inner
    }

    fn below_locals(&self) -> bool {
        self.locals || self.inner_locals
    }
}

pub struct Plans {
    nodes: Box<[Plan]>,
    props: Box<[Prop]>,
}

impl Plans {
    pub fn prepare(document: &Document) -> Plans {
        let exprs = &document.exprs;
        let asks = asking(exprs);
        let mask = |x: i32| {
            let own = if asks[x as usize] { ENVIRONMENT } else { 0 };
            exprs[x as usize].deps().iter().fold(own, |m, &s| m | slot_bit(s))
        };
        let mut nodes = vec![Plan::default(); document.nodes.len()];
        let mut props = Vec::new();
        for (n, node) in document.nodes.iter().enumerate() {
            let plan = &mut nodes[n];
            plan.first = props.len() as u32;
            plan.shape = NONE;
            plan.fixed = NONE;
            plan.key = KEY_ITEM;
            let structural = match node.kind {
                NodeKind::Conditional => Some(PropKey::Condition),
                NodeKind::ForEach => Some(PropKey::Items),
                _ => None,
            };
            let mut found = false;
            for (i, p) in node.props.iter().enumerate() {
                let shaping = !found && Some(p.key) == structural;
                found |= shaping;
                let prop = match p.value {
                    PropValue::Expr(x) => {
                        Prop { expr: x as u32, slot: NONE, mask: mask(x), locals: exprs[x as usize].uses_locals() }
                    }
                    PropValue::Binding(s) => {
                        Prop { expr: NONE, slot: s as u32, mask: slot_bit(s as usize), locals: false }
                    }
                    PropValue::Constant(_) => {
                        if shaping {
                            plan.fixed = i as u32;
                        }
                        continue;
                    }
                    PropValue::Action(_) => continue,
                };
                if shaping {
                    plan.shape = plan.count;
                }
                plan.own |= prop.mask;
                plan.locals |= prop.locals;
                plan.count += 1;
                props.push(prop);
            }
            if node.kind == NodeKind::ForEach {
                match node.prop(PropKey::Key) {
                    Some(PropValue::Expr(x)) => {
                        plan.key = *x as u32;
                        plan.key_mask = mask(*x);
                        plan.inner_locals = exprs[*x as usize].uses_locals();
                    }
                    Some(PropValue::Constant(_)) => plan.key = KEY_FIXED,
                    _ => {}
                }
            }
        }
        let mut order = Vec::with_capacity(document.nodes.len());
        let mut stack = vec![document.root as usize];
        while let Some(n) = stack.pop() {
            order.push(n);
            stack.extend(document.nodes[n].children.iter().map(|&c| c as usize));
        }
        for &n in order.iter().rev() {
            let (mut inner, mut inner_locals) = (nodes[n].key_mask, nodes[n].inner_locals);
            for &c in &document.nodes[n].children {
                inner |= nodes[c as usize].below();
                inner_locals |= nodes[c as usize].below_locals();
            }
            nodes[n].inner = inner;
            nodes[n].inner_locals = inner_locals;
        }
        Plans { nodes: nodes.into(), props: props.into() }
    }
}

struct Item {
    id: u64,
    node: u32,
    parent: u32,
    scope: u32,
    row: bool,
    owns: bool,
    listed: bool,
    flags: u8,
    key: Value,
    values: Vec<Value>,
    children: Vec<u32>,
}

pub struct Cx<'a> {
    pub document: &'a Document,
    pub plans: &'a Plans,
    pub program: &'a Program,
    pub machine: &'a mut Machine,
    pub slots: &'a [Value],
    pub work: &'a mut i64,
}

impl Cx<'_> {
    fn eval(&mut self, expr: u32, locals: &[Value]) -> Value {
        self.machine.eval(self.program, &self.document.exprs, expr as usize, self.slots, locals, self.work)
    }
}

pub struct Items {
    items: Vec<Item>,
    free: Vec<u32>,
    scopes: Vec<Vec<Value>>,
    free_scopes: Vec<u32>,
    root: u32,
    ids: u64,
    changes: Vec<u32>,
    removed: Vec<u64>,
    fill: Vec<u32>,
    walk: Vec<(u32, bool)>,
    doomed: Vec<u32>,
    buffer: Vec<Value>,
    spare: Vec<u32>,
    matched: Vec<(u32, bool)>,
}

impl Default for Items {
    fn default() -> Items {
        Items::new()
    }
}

const READ: u64 = 256;

fn items_of(cx: &mut Cx, value: Value) -> Vec<Value> {
    match value {
        Value::List(l) => Vec::clone(&l),
        Value::LongList(l) => {
            let len = l.len.min(COLLECTION_ITEMS as u64);
            let mut rows = Vec::with_capacity(len as usize);
            while (rows.len() as u64) < len {
                let first = rows.len() as u64;
                let count = READ.min(len - first);
                let mut read = cx.machine.host().read_rows(l.id, first, count);
                read.resize(count as usize, Value::Null);
                rows.append(&mut read);
            }
            rows
        }
        v => match v.as_int() {
            Some(n) if n > 0 => (0..n.min(COLLECTION_ITEMS as i64)).map(Value::Int).collect(),
            _ => Vec::new(),
        },
    }
}

impl Items {
    pub fn new() -> Items {
        Items {
            items: Vec::new(),
            free: Vec::new(),
            scopes: vec![Vec::new()],
            free_scopes: Vec::new(),
            root: NO_ITEM,
            ids: 0,
            changes: Vec::new(),
            removed: Vec::new(),
            fill: Vec::new(),
            walk: Vec::new(),
            doomed: Vec::new(),
            buffer: Vec::new(),
            spare: Vec::new(),
            matched: Vec::new(),
        }
    }

    pub fn root(&self) -> u32 {
        self.root
    }

    pub fn len(&self) -> usize {
        self.items.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn id(&self, item: u32) -> u64 {
        self.items[item as usize].id
    }

    pub fn node(&self, item: u32) -> u32 {
        self.items[item as usize].node
    }

    pub fn is_row(&self, item: u32) -> bool {
        self.items[item as usize].row
    }

    pub fn key(&self, item: u32) -> &Value {
        &self.items[item as usize].key
    }

    pub fn values(&self, item: u32) -> &[Value] {
        &self.items[item as usize].values
    }

    pub fn children(&self, item: u32) -> &[u32] {
        &self.items[item as usize].children
    }

    pub fn parent(&self, item: u32) -> u32 {
        self.items[item as usize].parent
    }

    pub fn scope(&self, item: u32) -> &[Value] {
        &self.scopes[self.items[item as usize].scope as usize]
    }

    pub fn changes(&self) -> impl Iterator<Item = (u32, u8)> + '_ {
        self.changes.iter().map(|&i| (i, self.items[i as usize].flags)).filter(|&(_, f)| f != 0)
    }

    pub fn removed(&self) -> &[u64] {
        &self.removed
    }

    pub fn build(&mut self, cx: &mut Cx) {
        self.clear_changes();
        if self.root != NO_ITEM {
            self.remove(self.root);
        }
        self.root = self.create(cx.document.root as u32, 0, NO_ITEM, false);
        self.fill.push(self.root);
        self.finish(cx);
    }

    pub fn update(&mut self, cx: &mut Cx, changed: u64) {
        self.clear_changes();
        if changed == 0 || self.root == NO_ITEM {
            return;
        }
        self.walk.push((self.root, false));
        while let Some((at, outer)) = self.walk.pop() {
            let i = at as usize;
            let node = self.items[i].node as usize;
            let plan = cx.plans.nodes[node];
            if self.items[i].row {
                if (outer && plan.inner_locals) || plan.inner & changed != 0 {
                    let Items { items, walk, .. } = self;
                    walk.extend(items[i].children.iter().rev().map(|&c| (c, outer)));
                }
                continue;
            }
            if !(outer && plan.below_locals()) && plan.below() & changed == 0 {
                continue;
            }
            let kind = cx.document.nodes[node].kind;
            let mut inner = outer;
            let mut reshaped = false;
            let scope = self.items[i].scope;
            if kind == NodeKind::Bind {
                let base = usize::from(cx.document.nodes[node].locals);
                let mut redo = false;
                if outer {
                    let from = self.items[self.items[i].parent as usize].scope as usize;
                    redo = self.copy_prefix(from, scope as usize, base);
                }
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    if p.mask & changed == 0 && !(redo && p.locals) {
                        continue;
                    }
                    let v = self.value(cx, p, scope, base + k as usize);
                    if !same(&self.items[i].values[k as usize], &v) {
                        self.scopes[scope as usize][base + k as usize] = v.clone();
                        self.items[i].values[k as usize] = v;
                        self.flag(at, PROPS);
                        redo = true;
                    }
                }
                inner = redo;
            } else {
                let len = self.scopes[scope as usize].len();
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    if p.mask & changed == 0 && !(outer && p.locals) {
                        continue;
                    }
                    let v = self.value(cx, p, scope, len);
                    if !same(&self.items[i].values[k as usize], &v) {
                        self.items[i].values[k as usize] = v;
                        self.flag(at, PROPS);
                        reshaped |= k == plan.shape;
                    }
                }
            }
            match kind {
                NodeKind::Conditional => {
                    let cond = self.shape(cx, at).is_truthy();
                    if self.items[i].key != Value::Bool(cond) {
                        let children = mem::take(&mut self.items[i].children);
                        for &c in &children {
                            self.remove(c);
                        }
                        self.items[i].children = children;
                        self.items[i].children.clear();
                        self.items[i].key = Value::Bool(cond);
                        self.flag(at, CHILDREN);
                        let start = self.fill.len();
                        self.branch(cx, at, cond);
                        self.fill[start..].reverse();
                        self.finish(cx);
                        continue;
                    }
                }
                NodeKind::ForEach if reshaped || outer || plan.key_mask & changed != 0 => {
                    self.reconcile(cx, at);
                    continue;
                }
                _ => {}
            }
            let Items { items, walk, .. } = self;
            walk.extend(items[i].children.iter().rev().map(|&c| (c, inner)));
        }
    }

    fn clear_changes(&mut self) {
        for &i in &self.changes {
            let item = &mut self.items[i as usize];
            item.flags = 0;
            item.listed = false;
        }
        self.changes.clear();
        self.removed.clear();
    }

    fn flag(&mut self, item: u32, flags: u8) {
        let it = &mut self.items[item as usize];
        it.flags |= flags;
        if !it.listed {
            it.listed = true;
            self.changes.push(item);
        }
    }

    fn copy_prefix(&mut self, from: usize, to: usize, base: usize) -> bool {
        let mut changed = false;
        for k in 0..base {
            let v = self.scopes[from].get(k).cloned().unwrap_or_default();
            if !same(&self.scopes[to][k], &v) {
                self.scopes[to][k] = v;
                changed = true;
            }
        }
        changed
    }

    fn new_scope(&mut self) -> u32 {
        match self.free_scopes.pop() {
            Some(s) => s,
            None => {
                self.scopes.push(Vec::new());
                (self.scopes.len() - 1) as u32
            }
        }
    }

    fn scope_from(&mut self, outer: u32, base: usize) -> u32 {
        let at = self.new_scope();
        let mut values = mem::take(&mut self.scopes[at as usize]);
        values.clear();
        values.extend(self.scopes[outer as usize].iter().take(base).cloned());
        values.resize(base, Value::Null);
        self.scopes[at as usize] = values;
        at
    }

    fn create(&mut self, node: u32, scope: u32, parent: u32, row: bool) -> u32 {
        self.ids += 1;
        let at = match self.free.pop() {
            Some(at) => at,
            None => {
                self.items.push(Item {
                    id: 0,
                    node: 0,
                    parent: NO_ITEM,
                    scope: 0,
                    row: false,
                    owns: false,
                    listed: false,
                    flags: 0,
                    key: Value::Null,
                    values: Vec::new(),
                    children: Vec::new(),
                });
                (self.items.len() - 1) as u32
            }
        };
        let it = &mut self.items[at as usize];
        it.id = self.ids;
        it.node = node;
        it.parent = parent;
        it.scope = scope;
        it.row = row;
        it.owns = false;
        it.flags = ADDED;
        it.key = Value::Null;
        it.values.clear();
        it.children.clear();
        if !it.listed {
            it.listed = true;
            self.changes.push(at);
        }
        at
    }

    fn remove(&mut self, at: u32) {
        let mut doomed = mem::take(&mut self.doomed);
        doomed.push(at);
        while let Some(i) = doomed.pop() {
            let it = &mut self.items[i as usize];
            self.removed.push(it.id);
            it.flags = 0;
            it.key = Value::Null;
            it.values.clear();
            doomed.append(&mut it.children);
            if it.owns {
                it.owns = false;
                self.scopes[it.scope as usize].clear();
                self.free_scopes.push(it.scope);
            }
            self.free.push(i);
        }
        self.doomed = doomed;
    }

    fn finish(&mut self, cx: &mut Cx) {
        while let Some(at) = self.fill.pop() {
            let i = at as usize;
            let node = self.items[i].node as usize;
            let plan = cx.plans.nodes[node];
            let kind = cx.document.nodes[node].kind;
            if kind == NodeKind::Bind {
                let base = usize::from(cx.document.nodes[node].locals);
                let scope = self.scope_from(self.items[i].scope, base);
                self.items[i].scope = scope;
                self.items[i].owns = true;
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    let v = self.value(cx, p, scope, base + k as usize);
                    self.scopes[scope as usize].push(v.clone());
                    self.items[i].values.push(v);
                }
            } else {
                let scope = self.items[i].scope;
                let len = self.scopes[scope as usize].len();
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    let v = self.value(cx, p, scope, len);
                    self.items[i].values.push(v);
                }
            }
            let start = self.fill.len();
            match kind {
                NodeKind::Conditional => {
                    let cond = self.shape(cx, at).is_truthy();
                    self.items[i].key = Value::Bool(cond);
                    self.branch(cx, at, cond);
                }
                NodeKind::ForEach => {
                    let shape = self.shape(cx, at);
                    let list = items_of(cx, shape);
                    self.prefix(cx, at);
                    for (index, item) in list.into_iter().enumerate() {
                        let key = self.row_key(cx, at, item, index);
                        let row = self.add_row(cx, at, key);
                        self.items[i].children.push(row);
                    }
                }
                _ => {
                    let scope = self.items[i].scope;
                    for &c in &cx.document.nodes[node].children {
                        let child = self.create(c as u32, scope, at, false);
                        self.items[i].children.push(child);
                        self.fill.push(child);
                    }
                }
            }
            self.fill[start..].reverse();
        }
    }

    fn branch(&mut self, cx: &mut Cx, at: u32, cond: bool) {
        let nodes = &cx.document.nodes;
        let node = &nodes[self.items[at as usize].node as usize];
        let Some(&b) = (if cond { node.children.first() } else { node.children.get(1) }) else { return };
        let scope = self.items[at as usize].scope;
        let list: &[i32] = if nodes[b as usize].kind == NodeKind::Group { &nodes[b as usize].children } else { &[b] };
        for &c in list {
            let child = self.create(c as u32, scope, at, false);
            self.items[at as usize].children.push(child);
            self.fill.push(child);
        }
    }

    fn prefix(&mut self, cx: &Cx, at: u32) {
        let base = usize::from(cx.document.nodes[self.items[at as usize].node as usize].locals);
        let Items { buffer, scopes, items, .. } = self;
        buffer.clear();
        buffer.extend(scopes[items[at as usize].scope as usize].iter().take(base).cloned());
        buffer.resize(base + 2, Value::Null);
    }

    fn row_key(&mut self, cx: &mut Cx, at: u32, item: Value, index: usize) -> Value {
        let node = self.items[at as usize].node as usize;
        let n = self.buffer.len();
        self.buffer[n - 1] = Value::Int(index as i64);
        self.buffer[n - 2] = item;
        match cx.plans.nodes[node].key {
            KEY_ITEM => self.buffer[n - 2].clone(),
            KEY_FIXED => match cx.document.nodes[node].prop(PropKey::Key) {
                Some(PropValue::Constant(c)) => c.clone(),
                _ => Value::Null,
            },
            x => cx.eval(x, &self.buffer),
        }
    }

    fn add_row(&mut self, cx: &Cx, at: u32, key: Value) -> u32 {
        let node = self.items[at as usize].node;
        let scope = self.new_scope();
        let mut values = mem::take(&mut self.scopes[scope as usize]);
        values.clone_from(&self.buffer);
        self.scopes[scope as usize] = values;
        let row = self.create(node, scope, at, true);
        self.items[row as usize].owns = true;
        self.items[row as usize].key = key;
        for &c in &cx.document.nodes[node as usize].children {
            let child = self.create(c as u32, scope, row, false);
            self.items[row as usize].children.push(child);
            self.fill.push(child);
        }
        row
    }

    fn reconcile(&mut self, cx: &mut Cx, at: u32) {
        let shape = self.shape(cx, at);
        let list = items_of(cx, shape);
        let current = mem::take(&mut self.items[at as usize].children);
        let mut next = mem::take(&mut self.spare);
        next.clear();
        let mut structural = list.len() != current.len();
        let mut in_order = true;
        let mut first: HashMap<Value, u32> = HashMap::new();
        let mut duplicates: HashMap<Value, Vec<u32>> = HashMap::new();
        self.prefix(cx, at);
        let start = self.fill.len();
        self.matched.clear();
        for (index, item) in list.into_iter().enumerate() {
            let key = self.row_key(cx, at, item, index);
            let mut found = None;
            if in_order {
                if index < current.len() && self.items[current[index] as usize].key == key {
                    found = Some(current[index]);
                } else {
                    in_order = false;
                    for &row in current[index.min(current.len())..].iter().rev() {
                        let k = self.items[row as usize].key.clone();
                        if let Some(later) = first.insert(k.clone(), row) {
                            duplicates.entry(k).or_default().push(later);
                        }
                    }
                }
            }
            if !in_order {
                found = first.remove(&key);
                if let Some(later) = duplicates.get_mut(&key).and_then(Vec::pop) {
                    first.insert(key.clone(), later);
                }
            }
            match found {
                Some(row) => {
                    if current.get(index) != Some(&row) {
                        structural = true;
                    }
                    let scope = self.items[row as usize].scope as usize;
                    let Items { scopes, buffer, .. } = &mut *self;
                    let moved = scopes[scope].len() != buffer.len()
                        || scopes[scope].iter().zip(buffer.iter()).any(|(a, b)| !same(a, b));
                    if moved {
                        scopes[scope].clone_from(buffer);
                    }
                    self.matched.push((row, moved));
                    next.push(row);
                }
                None => {
                    structural = true;
                    let row = self.add_row(cx, at, key);
                    next.push(row);
                }
            }
        }
        if in_order {
            for &row in &current[next.len().min(current.len())..] {
                self.remove(row);
            }
        } else {
            let rest: Vec<u32> = first.into_values().chain(duplicates.into_values().flatten()).collect();
            for row in rest {
                self.remove(row);
            }
        }
        self.items[at as usize].children = next;
        let mut current = current;
        current.clear();
        self.spare = current;
        if structural {
            self.flag(at, CHILDREN);
        }
        self.fill[start..].reverse();
        self.finish(cx);
        let Items { matched, walk, .. } = self;
        walk.extend(matched.drain(..).rev());
    }

    fn value(&mut self, cx: &mut Cx, p: Prop, scope: u32, len: usize) -> Value {
        if p.expr == NONE {
            return cx.slots.get(p.slot as usize).cloned().unwrap_or_default();
        }
        let locals = &self.scopes[scope as usize];
        cx.eval(p.expr, &locals[..len.min(locals.len())])
    }

    fn shape(&self, cx: &Cx, at: u32) -> Value {
        let item = &self.items[at as usize];
        let plan = cx.plans.nodes[item.node as usize];
        if plan.shape != NONE {
            return item.values[plan.shape as usize].clone();
        }
        if plan.fixed != NONE
            && let PropValue::Constant(c) = &cx.document.nodes[item.node as usize].props[plan.fixed as usize].value
        {
            return c.clone();
        }
        Value::Null
    }

    pub fn value_of(&self, document: &Document, item: u32, key: PropKey) -> Option<Value> {
        let it = &self.items[item as usize];
        if it.row {
            return None;
        }
        let mut k = 0;
        for p in &document.nodes[it.node as usize].props {
            match &p.value {
                PropValue::Constant(c) if p.key == key => return Some(c.clone()),
                PropValue::Expr(_) | PropValue::Binding(_) => {
                    if p.key == key {
                        return it.values.get(k).cloned();
                    }
                    k += 1;
                }
                _ if p.key == key => return None,
                _ => {}
            }
        }
        None
    }
}
