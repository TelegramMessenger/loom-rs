use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::ops::Range;
use std::rc::Rc;

use crate::document::Node;
use crate::faults::{Failure, Mistake, Stops};
use crate::hash::{self, Map};
use crate::headings::{Heading, Headings, Views};
use crate::host::RowPlace;
use crate::layout::Window;
use crate::limits::{COLLECTION_ITEMS, ROWS_READ_FOR_A_KEY};
use crate::machine::{Machine, Program};
use crate::numbers::Numbers;
use crate::vm::{ByNumber, equal, equal_in_other_kinds};
use crate::{Document, Expr, Instr, LongList, NodeKind, PropKey, PropValue, Value};

mod changed;
mod instances;

pub use changed::Changed;
use changed::{ENVIRONMENT, LATE, Late, Of};
pub(crate) use instances::Name;
use instances::{Bodies, Instances, Opened};

pub const NO_ITEM: u32 = u32::MAX;
pub const OWNED: u64 = 1 << 63;
const NONE: u32 = u32::MAX;
const KEY_ITEM: u32 = NONE;
const KEY_FIXED: u32 = NONE - 1;

pub const ADDED: u8 = 1;
pub const PROPS: u8 = 2;
pub const CHILDREN: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowEdit {
    pub list: u64,
    pub changes: Vec<(u64, u64, u64)>,
    pub len: u64,
    pub moved: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub at: u32,
    pub id: u64,
    pub from: u64,
    pub to: u64,
}

impl Order {
    pub fn listed(&self, shown: u64) -> u64 {
        let (from, to) = (self.from, self.to);
        if shown == to {
            from
        } else if from < to && (from..to).contains(&shown) {
            shown + 1
        } else if to < from && (to + 1..=from).contains(&shown) {
            shown - 1
        } else {
            shown
        }
    }

    pub fn shown(&self, listed: u64) -> u64 {
        let (from, to) = (self.from, self.to);
        if listed == from {
            to
        } else if from < to && (from + 1..=to).contains(&listed) {
            listed - 1
        } else if to < from && (to..from).contains(&listed) {
            listed + 1
        } else {
            listed
        }
    }

    fn arrange(&self, list: &mut [Value]) {
        let (from, to) = (self.from as usize, self.to as usize);
        if from.max(to) >= list.len() {
            return;
        }
        if from < to {
            list[from..=to].rotate_left(1);
        } else {
            list[to..=from].rotate_right(1);
        }
    }
}

struct Ordered {
    order: Order,
    list: Value,
    row: u32,
    row_id: u64,
    lazy: bool,
    mark: usize,
    shown: bool,
    ending: bool,
    dragging: bool,
    slid: Option<u64>,
}

fn same_list(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::LongList(a), Value::LongList(b)) => a.id == b.id && a.len == b.len,
        _ => same(a, b),
    }
}

fn floor_after(changes: &[(u64, u64, u64)], mut index: u64) -> Option<u64> {
    for &(first, removed, added) in changes {
        if index < first {
            continue;
        }
        if index >= first + removed {
            index = index - removed + added;
        } else if index - first < added {
            continue;
        } else if added > 0 {
            index = first + added - 1;
        } else {
            index = first.checked_sub(1)?;
        }
    }
    Some(index)
}

fn ceil_after(changes: &[(u64, u64, u64)], mut index: u64) -> u64 {
    for &(first, removed, added) in changes {
        if index < first {
            continue;
        }
        if index >= first + removed {
            index = index - removed + added;
        } else if index - first >= added {
            index = first + added;
        }
    }
    index
}

fn slot_after(old: Order, len: u64, from: u64, above: Option<u64>, below: Option<u64>) -> u64 {
    let slot = match (old.to, above, below) {
        (0, _, Some(b)) => b - u64::from(from < b),
        (0, _, None) => 0,
        (_, Some(a), _) => a + 1 - u64::from(from <= a),
        (_, None, _) => 0,
    };
    slot.min(len.saturating_sub(1))
}

fn slot_edited(old: Order, len: u64, from: u64, edit: &RowEdit) -> u64 {
    let above = (old.to > 0).then(|| floor_after(&edit.changes, old.listed(old.to - 1))).flatten();
    let below =
        (old.to + 1 < len).then(|| ceil_after(&edit.changes, old.listed(old.to + 1))).filter(|&below| below < edit.len);
    slot_after(old, edit.len, from, above, below)
}

const NEAR: u64 = 64;
const READ_BACK: u64 = 1000;

fn has_section(document: &Document, list: &[i32]) -> bool {
    let mut pending: Vec<&[i32]> = Vec::new();
    let mut current = list;
    loop {
        for &c in current {
            let node = &document.nodes[c as usize];
            match node.kind {
                NodeKind::Conditional | NodeKind::Group => pending.push(&node.children),
                NodeKind::ForEach | NodeKind::Bind => {}
                _ if node.prop(PropKey::Section).is_some() => return true,
                _ => {}
            }
        }
        match pending.pop() {
            Some(next) => current = next,
            None => return false,
        }
    }
}

fn truthy(cx: &mut Cx, value: Option<&PropValue>, locals: &[Value]) -> bool {
    match value {
        Some(PropValue::Constant(v)) => v.is_truthy(),
        Some(PropValue::Expr(x)) => cx.guess_expr(*x as u32, locals).is_truthy(),
        Some(PropValue::Binding(s)) => cx.slots.get(*s as usize).is_some_and(Value::is_truthy),
        _ => false,
    }
}

const HEADS: [PropKey; 3] = [PropKey::Section, PropKey::Sticky, PropKey::AccessibilityRole];

fn makes_heading(key: PropKey, value: &Value) -> bool {
    match key {
        PropKey::Section | PropKey::Sticky => value.is_truthy(),
        PropKey::AccessibilityRole => value.as_str() == Some("heading"),
        _ => false,
    }
}

pub(crate) const FIXED: [PropKey; 3] = [PropKey::MoveDisabled, PropKey::Sticky, PropKey::Section];

fn is_fixed(cx: &mut Cx, list: &[i32], locals: &mut Vec<Value>) -> bool {
    let document = cx.document;
    list.iter().any(|&c| {
        let node = &document.nodes[c as usize];
        match node.kind {
            NodeKind::Conditional => {
                let shown = truthy(cx, node.prop(PropKey::Condition), locals);
                node.children.get(usize::from(!shown)).is_some_and(|b| is_fixed(cx, std::slice::from_ref(b), locals))
            }
            NodeKind::Group => is_fixed(cx, &node.children, locals),
            NodeKind::Bind if cx.plans.nodes[c as usize].stays => {
                let outer = locals.len();
                cx.bind(c, locals);
                let found = is_fixed(cx, &node.children, locals);
                locals.truncate(outer);
                found
            }
            NodeKind::Bind | NodeKind::ForEach => false,
            _ => FIXED.iter().any(|&key| truthy(cx, node.prop(key), locals)),
        }
    })
}

fn find_views(cx: &mut Cx, list: &[i32], locals: &mut Vec<Value>, views: &mut Views) {
    let document = cx.document;
    for &c in list {
        let node = &document.nodes[c as usize];
        match node.kind {
            NodeKind::Conditional => {
                let shown = truthy(cx, node.prop(PropKey::Condition), locals);
                if let Some(branch) = node.children.get(usize::from(!shown)) {
                    find_views(cx, std::slice::from_ref(branch), locals, views);
                }
            }
            NodeKind::Group => find_views(cx, &node.children, locals, views),
            NodeKind::Bind => {
                let outer = locals.len();
                cx.bind(c, locals);
                find_views(cx, &node.children, locals, views);
                locals.truncate(outer);
            }
            NodeKind::ForEach => views.add(false),
            _ => views.add(node.props.iter().any(|p| HEADS.contains(&p.key) && heads(cx, p.key, &p.value, locals))),
        }
    }
}

fn heads(cx: &mut Cx, key: PropKey, value: &PropValue, locals: &[Value]) -> bool {
    match value {
        PropValue::Constant(v) => makes_heading(key, v),
        PropValue::Expr(x) => makes_heading(key, &cx.guess_expr(*x as u32, locals)),
        PropValue::Binding(s) => cx.slots.get(*s as usize).is_some_and(|v| makes_heading(key, v)),
        PropValue::Action(_) => false,
    }
}

fn sticky_row(cx: &mut Cx, list: &[i32], locals: &mut Vec<Value>) -> bool {
    row_has(cx, list, locals, PropKey::Sticky, None).is_some()
}

fn row_has(cx: &mut Cx, list: &[i32], locals: &mut Vec<Value>, key: PropKey, id: Option<&str>) -> Option<NodeKind> {
    let document = cx.document;
    let known = locals.len();
    let mut pending: Vec<(&[i32], usize, i32)> = Vec::new();
    let mut current = list;
    let found = 'found: loop {
        let within = locals.len();
        for &c in current {
            let node = &document.nodes[c as usize];
            match node.kind {
                NodeKind::Conditional => {
                    let cond = truthy(cx, node.prop(PropKey::Condition), locals);
                    let Some(b) = node.children.get(usize::from(!cond)) else { continue };
                    let branch = &document.nodes[*b as usize];
                    if branch.kind == NodeKind::Group {
                        pending.push((&branch.children, within, -1));
                    } else {
                        pending.push((std::slice::from_ref(b), within, -1));
                    }
                }
                NodeKind::Group => pending.push((&node.children, within, -1)),
                NodeKind::Bind => {
                    let plan = &cx.plans.nodes[c as usize];
                    if if id.is_some() { plan.named } else { plan.sticky } {
                        pending.push((&node.children, within, c));
                    }
                }
                NodeKind::ForEach => {}
                _ => {
                    let found = match (id, node.prop(key)) {
                        (None, prop) => truthy(cx, prop, locals),
                        (Some(id), Some(PropValue::Constant(v))) => v.as_str() == Some(id),
                        (Some(id), Some(PropValue::Expr(x))) => cx.guess_expr(*x as u32, locals).as_str() == Some(id),
                        (Some(id), Some(PropValue::Binding(s))) => {
                            cx.slots.get(*s as usize).and_then(Value::as_str) == Some(id)
                        }
                        _ => false,
                    };
                    if found {
                        break 'found Some(node.kind);
                    }
                    if id.is_some() {
                        pending.push((&node.children, within, -1));
                    }
                }
            }
        }
        let Some((next, outer, bind)) = pending.pop() else { break None };
        locals.truncate(outer);
        if bind >= 0 {
            cx.bind(bind, locals);
        }
        current = next;
    };
    locals.truncate(known);
    found
}
const MATCHED: u64 = 256;
const PIECES: usize = 256;
const WHOLE_LIST: u64 = u64::MAX;

#[derive(Clone, Copy, Default)]
struct Came<'a> {
    edits: &'a [RowEdit],
    from: u64,
    to: u64,
    top: u64,
    top_was: u64,
}

impl Came<'_> {
    fn scrolled_in(&self, index: u64, was: u64) -> bool {
        let Came { edits, from, to, top, top_was } = *self;
        if edits.is_empty() || !(from..to).contains(&index) {
            true
        } else if index < top {
            top_was.saturating_sub(was) <= top - from
        } else {
            was.saturating_sub(top_was) < to - top
        }
    }

    fn scrolled_out(&self, index: u64, was: u64, keep: (u64, u64)) -> bool {
        let Came { edits, top, top_was, .. } = *self;
        if edits.is_empty() {
            true
        } else if index < top {
            top_was.saturating_sub(was) > top.saturating_sub(keep.0)
        } else {
            was.saturating_sub(top_was) >= keep.1.saturating_sub(top)
        }
    }

    fn out_of_reach(&self, was: u64) -> bool {
        was > self.top_was || self.top_was - was >= READ_BACK
    }
}

pub(crate) type Piece = (bool, u64, u64);

pub(crate) fn added_rows(pieces: &[Piece]) -> impl Iterator<Item = (u64, u64)> {
    let mut end = 0;
    pieces.iter().filter_map(move |&(kept, _, len)| {
        end += len;
        (!kept).then_some((end - len, end))
    })
}

fn place_of(segments: &[Piece], old: u64) -> u64 {
    let mut pos = 0;
    for &(kept, first, len) in segments {
        if kept && first + len > old {
            return pos + old.saturating_sub(first);
        }
        pos += len;
    }
    pos
}

fn index_before(changes: &[(u64, u64, u64)], after: u64) -> (u64, bool) {
    changes.iter().rev().filter(|c| c.1 != c.2).fold((after, true), |(at, known), &(first, removed, added)| match at {
        _ if at < first => (at, known),
        _ if at < first + added => (at.min(first + removed), false),
        _ => (at - added + removed, known),
    })
}

fn index_after(changes: &[(u64, u64, u64)], before: u64) -> Option<u64> {
    changes.iter().filter(|c| c.1 != c.2).try_fold(before, |at, &(first, removed, added)| match at {
        _ if at < first => Some(at),
        _ if at < first + removed => None,
        _ => Some(at - removed + added),
    })
}

fn moved_to(segments: &[Piece], old: u64) -> Option<u64> {
    let mut at = 0;
    for &(kept, start, len) in segments {
        if kept && (start..start + len).contains(&old) {
            return Some(at + old - start);
        }
        at += len;
    }
    None
}

pub(crate) fn edited(len: u64, changes: &[(u64, u64, u64)]) -> Vec<Piece> {
    edited_downwards(len, changes).unwrap_or_else(|| edited_anywhere(len, changes))
}

fn edited_downwards(len: u64, changes: &[(u64, u64, u64)]) -> Option<Vec<Piece>> {
    let mut pieces: Vec<Piece> = Vec::with_capacity(2 * changes.len() + 1);
    let (mut old, mut new) = (0, 0);
    for &(first, removed, added) in changes {
        let kept = first.checked_sub(new)?;
        if kept + removed > len - old {
            return None;
        }
        if kept > 0 {
            pieces.push((true, old, kept));
        }
        match pieces.last_mut().filter(|last| !last.0) {
            _ if added == 0 => {}
            Some(last) => last.2 += added,
            None => pieces.push((false, 0, added)),
        }
        (old, new) = (old + kept + removed, first + added);
    }
    if len > old {
        pieces.push((true, old, len - old));
    }
    Some(pieces)
}

fn edited_anywhere(len: u64, changes: &[(u64, u64, u64)]) -> Vec<Piece> {
    let mut blocks = vec![(len, vec![(true, 0, len)])];
    for &(first, removed, added) in changes {
        replace(&mut blocks, first, removed, added);
    }
    let mut blocks = blocks.into_iter().map(|b| b.1);
    let mut pieces = blocks.next().unwrap_or_default();
    pieces.extend(blocks.flatten());
    pieces.retain(|p| p.2 > 0);
    pieces
}

fn replace(blocks: &mut Vec<(u64, Vec<Piece>)>, first: u64, removed: u64, added: u64) {
    let (mut at, mut rest) = (0, first);
    while rest > blocks[at].0 && at + 1 < blocks.len() {
        rest -= blocks[at].0;
        at += 1;
    }
    let pieces = &mut blocks[at].1;
    let mut k = 0;
    while k < pieces.len() && rest >= pieces[k].2 {
        rest -= pieces[k].2;
        k += 1;
    }
    if rest > 0 && k < pieces.len() {
        let (kept, start, len) = pieces[k];
        pieces[k].2 = rest;
        pieces.insert(k + 1, (kept, start + rest, len - rest));
        k += 1;
    }
    let (mut left, mut from) = (removed, k);
    for (total, pieces) in &mut blocks[at..] {
        let whole = pieces[from..].iter().take_while(|p| {
            let gone = p.2 <= left;
            left -= if gone { p.2 } else { 0 };
            gone
        });
        let to = from + whole.count();
        *total -= pieces[from..to].iter().map(|p| p.2).sum::<u64>();
        if let Some(p) = pieces.get_mut(to) {
            *p = (p.0, p.1 + left, p.2 - left);
            *total -= left;
            left = 0;
        }
        pieces.drain(from..to);
        if left == 0 {
            break;
        }
        from = 0;
    }
    let (total, pieces) = &mut blocks[at];
    *total += added;
    match pieces[k.saturating_sub(1)..].iter_mut().take(1 + usize::from(k > 0)).find(|p| !p.0) {
        Some(beside) => beside.2 += added,
        None if added == 0 => {}
        None => pieces.insert(k, (false, 0, added)),
    }
    if pieces.len() > 2 * PIECES {
        let half = pieces.split_off(PIECES);
        let moved = half.iter().map(|p| p.2).sum();
        *total -= moved;
        blocks.insert(at + 1, (moved, half));
    }
}

pub fn slot_bit(slot: usize) -> u64 {
    1 << (slot as u32).min(LATE.trailing_zeros())
}

pub const BY_KEY: &str = "byKey";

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
    key_field: bool,
    key_can_fail: bool,
    key_reads_outer: bool,
    key_reads_index: bool,
    unnumbered: bool,
    sticky: bool,
    named: bool,
    stays: bool,
    fixing: u64,
    heads: bool,
    heading: u64,
    heads_with_outer: bool,
    numbers_headings: bool,
    lifted: bool,
    fills_pager: bool,
    pages_by_key: bool,
}

struct Pager {
    item: u32,
    id: u64,
    chosen: Value,
    list: Option<LongList>,
    page: u64,
}

fn makes_one_view(document: &Document, node: i32) -> bool {
    let node = &document.nodes[node as usize];
    match node.kind {
        NodeKind::ForEach => false,
        NodeKind::Conditional => node.children.len() == 2 && node.children.iter().all(|&c| makes_one_view(document, c)),
        NodeKind::Group | NodeKind::Bind => matches!(node.children[..], [only] if makes_one_view(document, only)),
        _ => node.prop(PropKey::Hidden).is_none(),
    }
}

fn pages_of(document: &Document, pager: &Node) -> Option<usize> {
    let mut inside = pager;
    loop {
        let &[only] = &inside.children[..] else { return None };
        inside = &document.nodes[only as usize];
        match inside.kind {
            NodeKind::Group | NodeKind::Bind => {}
            NodeKind::ForEach => {
                let is_paged = inside.prop(PropKey::OnMove).is_none()
                    && matches!(inside.children[..], [page] if makes_one_view(document, page));
                return is_paged.then_some(only as usize);
            }
            _ => return None,
        }
    }
}

const CLOSURES_IN_A_KEY: usize = 8;

fn reads_local(exprs: &[Expr], x: i32, locals: Range<i32>, depth: usize) -> bool {
    exprs[x as usize].code.iter().any(|instr| match instr {
        Instr::Local(l) | Instr::LocalField(l, _) => locals.contains(l),
        Instr::LocalIndex(a, b) => locals.contains(a) || locals.contains(b),
        Instr::Lifted(..) => true,
        Instr::Each(_, body, _) => {
            depth == CLOSURES_IN_A_KEY
                || *body < 0
                || *body as usize >= exprs.len()
                || reads_local(exprs, *body, locals.clone(), depth + 1)
        }
        _ => false,
    })
}

fn can_fail(instr: &Instr) -> bool {
    matches!(instr, Instr::Index | Instr::LocalIndex(..) | Instr::Host(..) | Instr::Apply(..) | Instr::Each(..))
}

impl Plan {
    fn below(&self) -> u64 {
        self.own | self.inner
    }

    fn below_locals(&self) -> bool {
        self.locals || self.inner_locals
    }

    fn changes_keys(&self, document: &Document, changed: &Changed) -> bool {
        changed.touches_expr(self.key_mask, &document.exprs, self.key)
    }
}

pub struct Plans {
    nodes: Box<[Plan]>,
    props: Box<[Prop]>,
    bodies: Bodies,
    late: Late,
}

impl Plans {
    pub(crate) fn is_in_a_component(&self, action: u32) -> bool {
        self.bodies.have(action)
    }
}

impl Plans {
    pub fn prepare(document: &Document) -> Plans {
        let exprs = &document.exprs;
        let asks = asking(exprs);
        let mask = |x: i32| {
            let own = if asks[x as usize] || exprs[x as usize].reads_page() { ENVIRONMENT } else { 0 };
            exprs[x as usize].deps().iter().fold(own, |m, &s| m | slot_bit(s))
        };
        let mut late = Late::default();
        let mut nodes = vec![Plan::default(); document.nodes.len()];
        let mut props = Vec::new();
        for (n, node) in document.nodes.iter().enumerate() {
            let plan = &mut nodes[n];
            plan.first = props.len() as u32;
            plan.shape = NONE;
            plan.fixed = NONE;
            plan.key = node.component().map_or(KEY_ITEM, |component| component as u32);
            let structural = match node.kind {
                NodeKind::Conditional => Some(PropKey::Condition),
                NodeKind::ForEach => Some(PropKey::Items),
                _ => None,
            };
            let mut found = false;
            for (i, p) in node.props.iter().enumerate() {
                plan.sticky |= p.key == PropKey::Sticky;
                plan.named |= p.key == PropKey::Id;
                plan.stays |= FIXED.contains(&p.key);
                plan.heads |= match &p.value {
                    PropValue::Constant(v) => makes_heading(p.key, v),
                    _ => HEADS.contains(&p.key),
                };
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
                plan.lifted |= prop.locals && prop.expr != NONE && exprs[prop.expr as usize].reads_lifted();
                plan.count += 1;
                let is_a_row_s = node.kind == NodeKind::ForEach && p.key == PropKey::Key;
                props.push(if is_a_row_s { Prop { expr: NONE, slot: NONE, mask: 0, locals: false } } else { prop });
            }
            if node.kind == NodeKind::ForEach {
                match node.prop(PropKey::Key) {
                    Some(PropValue::Expr(x)) => {
                        let item = i32::from(node.locals);
                        match exprs[*x as usize].code.as_slice() {
                            [Instr::Local(l)] if *l == item => {}
                            [Instr::LocalField(l, _)] | [Instr::Local(l), Instr::Field(_)] if *l == item => {
                                plan.key = *x as u32;
                                plan.key_field = true;
                            }
                            code => {
                                plan.key = *x as u32;
                                plan.key_can_fail = code.iter().any(can_fail);
                            }
                        }
                        plan.key_mask = mask(*x);
                        plan.inner_locals = exprs[*x as usize].uses_locals();
                        plan.key_reads_outer = reads_local(exprs, *x, 0..item, 0);
                        plan.key_reads_index = reads_local(exprs, *x, item + 1..item + 2, 0);
                    }
                    Some(PropValue::Constant(_)) => plan.key = KEY_FIXED,
                    _ => {}
                }
            }
        }
        for (n, node) in document.nodes.iter().enumerate().filter(|(_, node)| node.kind == NodeKind::Hscroll) {
            let Some(PropValue::Constant(pager)) = node.prop(PropKey::Pager) else { continue };
            nodes[n].pages_by_key = pager.as_str() == Some(BY_KEY);
            if let Some(pages) = pages_of(document, node).filter(|_| pager.is_truthy()) {
                nodes[pages].fills_pager = true;
            }
        }
        let mut order = Vec::with_capacity(document.nodes.len());
        let bodies = Bodies::prepare(document, mask);
        let mut stack: Vec<usize> = bodies.roots().chain([document.root as usize]).collect();
        while let Some(n) = stack.pop() {
            order.push(n);
            stack.extend(document.nodes[n].children.iter().map(|&c| c as usize));
        }
        for &n in order.iter().rev() {
            let mut plan = nodes[n];
            plan.inner = plan.key_mask;
            if document.nodes[n].kind == NodeKind::Component {
                plan.inner |= bodies.reads_outside(plan.key, &nodes);
            }
            let transparent = document.nodes[n].kind.is_transparent();
            if transparent {
                (plan.sticky, plan.named, plan.stays, plan.heads) = (false, false, false, false);
            }
            for &c in &document.nodes[n].children {
                let child = &nodes[c as usize];
                plan.inner |= child.below();
                plan.inner_locals |= child.below_locals();
                plan.lifted |= child.lifted;
                if document.nodes[c as usize].kind != NodeKind::ForEach {
                    plan.sticky |= transparent && child.sticky;
                    plan.named |= child.named;
                    plan.stays |= transparent && child.stays;
                    plan.heads |= transparent && child.heads;
                }
            }
            nodes[n] = plan;
        }
        late.gather(document, &order, &nodes, &props);
        for (n, node) in document.nodes.iter().enumerate() {
            if node.kind != NodeKind::ForEach {
                continue;
            }
            let index = usize::from(node.locals) + 1;
            let mut plain = true;
            stack.extend(node.children.iter().map(|&c| c as usize));
            while let Some(c) = stack.pop() {
                let inner = &document.nodes[c];
                plain &= !matches!(inner.kind, NodeKind::ForEach | NodeKind::Bind)
                    && inner.props.iter().all(|p| match p.value {
                        PropValue::Expr(x) => !exprs[x as usize].reads(index),
                        _ => true,
                    });
                stack.extend(inner.children.iter().map(|&c| c as usize));
            }
            nodes[n].unnumbered = plain;
            let Plan { stays, heads, .. } = nodes[n];
            if stays || heads {
                stack.extend(node.children.iter().map(|&c| c as usize));
            }
            while let Some(c) = stack.pop() {
                let inner = &document.nodes[c];
                let transparent = inner.kind.is_transparent();
                if inner.kind == NodeKind::ForEach {
                    continue;
                }
                let decides = |key: PropKey, keys: &[PropKey]| transparent || keys.contains(&key);
                for p in inner.props.iter().filter(|p| stays && decides(p.key, &FIXED)) {
                    late.add(n, Of::Fixing, slots_of(exprs, &p.value));
                    nodes[n].fixing |= match p.value {
                        PropValue::Expr(x) if (0..index - 1).any(|l| exprs[x as usize].reads(l)) => u64::MAX,
                        PropValue::Expr(x) => mask(x),
                        PropValue::Binding(s) => slot_bit(s as usize),
                        _ => 0,
                    };
                }
                for p in inner.props.iter().filter(|p| heads && decides(p.key, &HEADS)) {
                    late.add(n, Of::Heading, slots_of(exprs, &p.value));
                    let plan = &mut nodes[n];
                    match p.value {
                        PropValue::Expr(x) => {
                            let reads = |local| exprs[x as usize].reads(local);
                            plan.heading |= mask(x);
                            plan.heads_with_outer |= (0..index - 1).any(reads);
                            plan.numbers_headings |= reads(index);
                        }
                        PropValue::Binding(s) => plan.heading |= slot_bit(s as usize),
                        _ => {}
                    }
                }
                if transparent {
                    stack.extend(inner.children.iter().map(|&c| c as usize));
                }
            }
        }
        late.sort();
        Plans { nodes: nodes.into(), props: props.into(), bodies, late }
    }
}

fn slots_of<'a>(exprs: &'a [Expr], value: &PropValue) -> impl Iterator<Item = usize> + use<'a> {
    let (read, bound) = match *value {
        PropValue::Expr(x) => (exprs[x as usize].deps(), None),
        PropValue::Binding(slot) => (&[][..], Some(slot as usize)),
        _ => (&[][..], None),
    };
    read.iter().copied().chain(bound)
}

pub(crate) const FIRST_VALUE: u32 = 1 << 29;
pub(crate) const REFUSED_SOURCES: u32 = 1 << 30;
pub(crate) const SOURCES: u32 = 1 << 31;
const ROW: u32 = u32::MAX;
const REFUSED: u64 = u64::MAX;
const REFUSALS: usize = COLLECTION_ITEMS;
const TOLD_ROWS: usize = COLLECTION_ITEMS;
const ALONE: u64 = 1 << 63;

#[derive(Default)]
struct Stopped {
    failing: BTreeMap<(u32, u32), Option<Box<Mistake>>>,
    shut: BTreeMap<u32, Shut>,
    refusals: BTreeMap<u64, Box<Mistake>>,
    refused: u64,
    told_rows: Map<RowPath, Told>,
    is_stale: bool,
}

impl Stopped {
    fn refuse(&mut self, kind: u64, mistake: Option<Box<Mistake>>) -> u64 {
        self.is_stale = true;
        self.refused += 1;
        if self.refusals.len() == REFUSALS {
            self.refusals.pop_first();
        }
        let number = self.refused | kind;
        self.refusals.extend(mistake.map(|mistake| (number, mistake)));
        number
    }

    #[cold]
    #[inline(never)]
    fn refuse_rows(&mut self, rows: &mut Vec<Value>, refused: Vec<(u64, Rc<str>)>, count: u64) {
        for (index, words) in refused.into_iter().filter(|&(index, _)| index < count) {
            let index = index as usize;
            if rows.len() <= index {
                rows.resize(index + 1, Value::Null);
            }
            rows[index] = refused_row(self.refuse(ALONE, Some(Box::new(Mistake::of_the_app(&words)))));
        }
    }
}

type Told = (u32, Box<Mistake>);
type RowPath = Box<[(u32, ByNumber<Value>)]>;

struct Shut {
    id: u64,
    told: Option<Told>,
    path: Option<RowPath>,
}

struct Reason {
    rank: (u8, u32, u32, u32),
    from: (u32, u32),
    is_told: bool,
}

fn refused_key() -> Value {
    refused_row(0)
}

fn refusal(value: &Value) -> Option<u64> {
    match value {
        Value::LongList(l) if l.id == REFUSED => Some(l.version),
        _ => None,
    }
}

fn refused_row(number: u64) -> Value {
    Value::LongList(Rc::new(LongList { id: REFUSED, len: 0, version: number }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Plain,
    Row,
    Instance,
}

struct Item {
    id: u64,
    node: u32,
    parent: u32,
    scope: u32,
    role: Role,
    owns: bool,
    listed: bool,
    lazy: bool,
    sticks: bool,
    passed: bool,
    shut: bool,
    refused: bool,
    flags: u8,
    touched: u64,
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

    fn prop(&mut self, p: Prop, locals: &[Value]) -> Value {
        if p.expr == NONE {
            return self.slots.get(p.slot as usize).cloned().unwrap_or_default();
        }
        self.eval(p.expr, locals)
    }

    fn bind(&mut self, node: i32, locals: &mut Vec<Value>) {
        let plans = self.plans;
        let plan = &plans.nodes[node as usize];
        for k in 0..plan.count {
            let value = self.guess(plans.props[(plan.first + k) as usize], locals);
            locals.push(value);
        }
    }

    fn is_refused(&self, locals: &[Value]) -> bool {
        self.machine.has_refused() && locals.iter().any(|local| refusal(local).is_some())
    }

    fn guess(&mut self, p: Prop, locals: &[Value]) -> Value {
        if self.is_refused(locals) {
            return Value::Null;
        }
        let value = self.prop(p, locals);
        self.forget_mistake();
        value
    }

    fn guess_expr(&mut self, expr: u32, locals: &[Value]) -> Value {
        if self.is_refused(locals) {
            return Value::Null;
        }
        let value = self.eval(expr, locals);
        self.forget_mistake();
        value
    }

    fn forget_mistake(&mut self) {
        if self.machine.has_stopped() {
            self.machine.take_mistake();
        }
    }
}

struct Asked<'a> {
    document: &'a Document,
    plans: &'a Plans,
    list: u64,
    edits: &'a [RowEdit],
    pending: bool,
}

struct Held<'a> {
    items: &'a Items,
    rows: std::slice::Iter<'a, u32>,
    order: Option<Order>,
    list: u64,
    edits: &'a [RowEdit],
    next: Option<u64>,
    around: Option<(u64, u64)>,
}

impl Iterator for Held<'_> {
    type Item = (u64, u64);

    fn next(&mut self) -> Option<(u64, u64)> {
        let Held { items, rows, order, list, edits, next, around } = self;
        let listed = |row: &u32| order.map_or(items.row_index(*row), |o| o.listed(items.row_index(*row)));
        let place = |row: &u32| placed(edits, *list, listed(row));
        let Some(first) = next.take().or_else(|| rows.find_map(place)) else { return around.take() };
        let mut end = first + 1;
        for index in rows.filter_map(place) {
            if index != end {
                *next = Some(index);
                break;
            }
            end += 1;
        }
        Some((first, end))
    }
}

fn placed(edits: &[RowEdit], list: u64, mut index: u64) -> Option<u64> {
    for edit in edits.iter().filter(|e| e.list == list) {
        for &(first, removed, added) in &edit.changes {
            if index >= first + removed {
                index = index - removed + added;
            } else if index >= first {
                return None;
            }
        }
    }
    Some(index)
}

#[derive(Clone, Copy, Debug)]
struct Pin {
    list: u32,
    list_id: u64,
    row: u32,
    id: u64,
    index: u64,
}

pub struct Items {
    items: Vec<Item>,
    free: Vec<u32>,
    scopes: Vec<Vec<Value>>,
    free_scopes: Vec<u32>,
    root: u32,
    numbers: Numbers,
    changes: Vec<u32>,
    removed: Vec<u64>,
    passed: Vec<u32>,
    passing: bool,
    entering: bool,
    rearranged: bool,
    scrolled: bool,
    replaced: Vec<(u32, u64)>,
    fill: Vec<u32>,
    walk: Vec<(u32, bool)>,
    doomed: Vec<u32>,
    buffer: Vec<Value>,
    pagers: Vec<Pager>,
    headers: Vec<(u32, Option<u64>, bool)>,
    spare: Vec<u32>,
    matched: Vec<(u32, bool)>,
    deferring: bool,
    parting: Vec<u32>,
    held: Vec<u32>,
    owned: Vec<Owned>,
    pinned: Vec<Pin>,
    edits: Vec<RowEdit>,
    lists: Vec<(u32, u64)>,
    eager: bool,
    prepared: u64,
    order: Option<Box<Ordered>>,
    reordered: u32,
    ahead: Option<(u32, Vec<Value>)>,
    lifts: bool,
    keeps_keys: bool,
    headings: Vec<Headings>,
    stopped: Option<Box<Stopped>>,
    is_failing: bool,
    remembers_told: bool,
    instances: Instances,
}

struct Owned {
    at: u32,
    id: u64,
    rows: Rc<Vec<Value>>,
    keys: Vec<Value>,
}

impl Default for Items {
    fn default() -> Items {
        Items::new()
    }
}

const READ: u64 = 256;

fn kept(to: &[u32], stays: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; to.len()];
    for i in (0..to.len()).filter(|&i| stays(i)) {
        let at = tails.partition_point(|&t| to[t] < to[i]);
        if at > 0 {
            prev[i] = tails[at - 1];
        }
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut out = Vec::with_capacity(tails.len());
    let mut at = tails.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        out.push(at);
        at = prev[at];
    }
    out.reverse();
    out
}

fn splices(kept: &[usize], to: &[u32], old: u64, new: u64) -> Vec<(u64, u64, u64)> {
    let mut changes = Vec::new();
    let (mut from, mut into) = (0, 0);
    for &i in kept {
        let (i, j) = (i as u64, u64::from(to[i]));
        if i > from || j > into {
            changes.push((into, i - from, j - into));
        }
        (from, into) = (i + 1, j + 1);
    }
    if old > from || new > into {
        changes.push((into, old - from, new - into));
    }
    changes
}

impl Items {
    pub fn new() -> Items {
        Items::numbered(Numbers::default())
    }

    pub(crate) fn numbered(numbers: Numbers) -> Items {
        Items {
            items: Vec::new(),
            free: Vec::new(),
            scopes: vec![Vec::new()],
            free_scopes: Vec::new(),
            root: NO_ITEM,
            numbers,
            changes: Vec::new(),
            removed: Vec::new(),
            passed: Vec::new(),
            passing: false,
            entering: false,
            rearranged: false,
            scrolled: false,
            replaced: Vec::new(),
            fill: Vec::new(),
            walk: Vec::new(),
            doomed: Vec::new(),
            buffer: Vec::new(),
            pagers: Vec::new(),
            headers: Vec::new(),
            spare: Vec::new(),
            matched: Vec::new(),
            deferring: false,
            parting: Vec::new(),
            held: Vec::new(),
            owned: Vec::new(),
            pinned: Vec::new(),
            edits: Vec::new(),
            lists: Vec::new(),
            eager: false,
            prepared: 0,
            order: None,
            reordered: NO_ITEM,
            ahead: None,
            lifts: false,
            keeps_keys: false,
            headings: Vec::new(),
            stopped: None,
            is_failing: false,
            remembers_told: false,
            instances: Instances::default(),
        }
    }

    pub(crate) fn stop_at_mistakes(&mut self) {
        self.stopped = Some(Box::default());
    }

    pub(crate) fn stops(&self) -> bool {
        self.stopped.is_some()
    }

    pub(crate) fn is_failing(&self) -> bool {
        self.is_failing
    }

    pub(crate) fn has_noted(&self, what: u32) -> bool {
        self.stopped.as_ref().is_some_and(|stopped| stopped.failing.contains_key(&(NO_ITEM, what)))
    }

    pub fn is_shut(&self, item: u32) -> bool {
        self.items[item as usize].shut
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn note(&mut self, item: u32, what: u32, mistake: Option<Box<Mistake>>) {
        self.set_failing(item, what, mistake.map(Some));
    }

    fn set_failing(&mut self, item: u32, what: u32, failed: Option<Option<Box<Mistake>>>) {
        let Some(stopped) = &mut self.stopped else { return };
        if let Some(mistake) = failed {
            self.is_failing = true;
            stopped.is_stale = true;
            stopped.failing.insert((item, what), mistake);
        } else {
            stopped.is_stale |= stopped.failing.remove(&(item, what)).is_some();
        }
    }

    #[cold]
    #[inline(never)]
    fn note_value(&mut self, cx: &mut Cx, (at, k): (u32, u32), is_no_number: bool) {
        let node = &cx.document.nodes[self.items[at as usize].node as usize];
        let mut worked_out =
            node.props.iter().filter(|p| matches!(p.value, PropValue::Expr(_) | PropValue::Binding(_)));
        let prop = worked_out.nth(k as usize);
        if is_no_number
            && let Some(prop) = prop.filter(|prop| self.stops() && prop.key.is_size())
            && let PropValue::Expr(expr) = prop.value
            && let Some(place) = cx.machine.host().expression_place(expr as usize)
        {
            cx.machine.fail(place, Failure::NotANumber { size: prop.key.name() });
        }
        let mistake = if cx.machine.has_stopped() { cx.machine.take_mistake() } else { None };
        self.note(at, k, mistake);
    }

    #[cold]
    #[inline(never)]
    fn note_row(&mut self, row: u32, (refused, mistake): (Option<u64>, Option<Box<Mistake>>)) {
        let Some(stopped) = &mut self.stopped else { return };
        let failed = match refused {
            Some(number) => {
                let mistake = stopped.refusals.remove(&number);
                if number & ALONE != 0
                    && mistake.is_some()
                    && let Some(shut) = stopped.shut.get_mut(&row)
                {
                    shut.told = None;
                }
                Some(mistake)
            }
            None => mistake.map(Some),
        };
        self.set_failing(row, ROW, failed);
    }

    fn row_failure(&mut self, cx: &mut Cx) -> Option<(Option<u64>, Option<Box<Mistake>>)> {
        self.stopped.as_ref()?;
        let refused = self.buffer.len().checked_sub(2).and_then(|n| refusal(&self.buffer[n]));
        let has_stopped = cx.machine.has_stopped();
        if refused.is_none() && !has_stopped && !self.is_failing {
            return None;
        }
        Some((refused, if has_stopped { cx.machine.take_mistake() } else { None }))
    }

    #[cold]
    #[inline(never)]
    fn forget_failing(&mut self, item: u32) {
        self.items[item as usize].shut = false;
        if let Some(stopped) = &mut self.stopped {
            while let Some((&what, _)) = stopped.failing.range((item, 0)..=(item, u32::MAX)).next() {
                stopped.failing.remove(&what);
                stopped.is_stale = true;
            }
            if let Some(Shut { told: Some(told), path: Some(path), .. }) = stopped.shut.remove(&item)
                && stopped.told_rows.len() < TOLD_ROWS
            {
                stopped.told_rows.insert(path, told);
                self.remembers_told = true;
            }
        }
    }

    fn path_of_row(&self, row: u32) -> Option<RowPath> {
        let is_known = self.items[row as usize].role == Role::Row && !self.items[row as usize].refused;
        let around = std::iter::successors(Some(row), |&item| Some(self.parent(item)).filter(|&item| item != NO_ITEM));
        is_known.then(|| around.filter_map(|item| self.place_in_path(item)).collect())
    }

    fn place_in_path(&self, at: u32) -> Option<(u32, ByNumber<Value>)> {
        let item = &self.items[at as usize];
        match item.role {
            Role::Plain => None,
            Role::Instance => Some((self.node_of_use(at)?, ByNumber(Value::Null))),
            Role::Row if item.key.is_null() => Some((item.node, ByNumber(Value::Int(self.row_index(at) as i64)))),
            Role::Row => Some((item.node, ByNumber(item.key.clone()))),
        }
    }

    fn recall_told_rows(&mut self, stopped: &mut Stopped) {
        let failing: BTreeSet<u32> = stopped.failing.keys().map(|&(item, _)| self.boundary_of(item)).collect();
        for k in 0..self.changes.len() {
            let row = self.changes[k];
            if self.items[row as usize].flags & ADDED == 0 || stopped.shut.contains_key(&row) {
                continue;
            }
            let Some(path) = self.path_of_row(row) else { continue };
            if !failing.contains(&row) {
                stopped.told_rows.remove(&path);
            } else if let Some(told) = stopped.told_rows.get(&path).cloned() {
                self.items[row as usize].shut = true;
                self.flag(row, CHILDREN);
                stopped.shut.insert(row, Shut { id: self.id(row), told: Some(told), path: Some(path) });
            }
        }
    }

    fn depth(&self, item: u32) -> u32 {
        std::iter::successors(Some(item), |&i| Some(self.parent(i)).filter(|&i| i != NO_ITEM)).count() as u32
    }

    fn boundary_of(&self, mut item: u32) -> u32 {
        while item != NO_ITEM && item != self.root && self.items[item as usize].role != Role::Row {
            item = self.items[item as usize].parent;
        }
        if item == NO_ITEM { self.root } else { item }
    }

    fn is_left_out(&self, mut boundary: u32, reasons: &BTreeMap<u32, Reason>) -> bool {
        while boundary != self.root {
            boundary = self.boundary_of(self.items[boundary as usize].parent);
            if reasons.contains_key(&boundary) {
                return true;
            }
        }
        false
    }

    #[cold]
    #[inline(never)]
    fn settle_mistakes(&mut self, cx: &mut Cx) {
        let Some(mut stopped) = self.stopped.take() else { return };
        if !stopped.is_stale && self.changes.is_empty() && self.removed.is_empty() {
            self.stopped = Some(stopped);
            return;
        }
        if !stopped.told_rows.is_empty() {
            self.recall_told_rows(&mut stopped);
        }
        let mut reasons: BTreeMap<u32, Reason> = BTreeMap::new();
        for (&(item, what), mistake) in &stopped.failing {
            let boundary = self.boundary_of(item);
            let rank = match (item, what) {
                (NO_ITEM, _) => (0, 0, 0, what),
                (_, ROW) => (0, 0, 0, 0),
                _ => (1, self.depth(item), self.node(item), what),
            };
            let told = stopped.shut.get(&boundary).filter(|s| s.id == self.id(boundary)).and_then(|s| s.told.as_ref());
            let is_told = mistake.as_ref().is_none_or(|new| {
                told.is_some_and(|(at, told)| new.is_repeat_of(told) && (*at == what || new.has_place()))
            });
            let from = (item, what);
            let reason = reasons.entry(boundary).or_insert(Reason { rank, from, is_told });
            reason.is_told |= is_told;
            if rank < reason.rank {
                (reason.rank, reason.from) = (rank, from);
            }
        }
        let mut old = mem::take(&mut stopped.shut);
        for (&item, reason) in &reasons {
            let id = self.id(item);
            let was = old.remove(&item).filter(|shut| shut.id == id);
            if was.is_none() {
                self.items[item as usize].shut = true;
                self.flag(item, CHILDREN);
            }
            let (told, path) = was.map_or((None, None), |shut| (shut.told, shut.path));
            let told = if reason.is_told || self.is_left_out(item, &reasons) {
                told
            } else {
                let mistake = stopped.failing.get(&reason.from).cloned().flatten();
                if let Some(mistake) = &mistake {
                    cx.machine.host().tell(mistake, Stops::Boundary);
                }
                mistake.map(|mistake| (reason.from.1, mistake))
            };
            let path = path.or_else(|| told.as_ref().and_then(|_| self.path_of_row(item)));
            stopped.shut.insert(item, Shut { id, told, path });
        }
        for (item, shut) in old {
            if let Some(path) = &shut.path {
                stopped.told_rows.remove(path);
            }
            if self.id(item) == shut.id {
                self.items[item as usize].shut = false;
                self.flag(item, CHILDREN);
            }
        }
        stopped.refusals.clear();
        stopped.is_stale = false;
        self.is_failing = !stopped.failing.is_empty();
        self.remembers_told = !stopped.told_rows.is_empty();
        self.stopped = Some(stopped);
        self.settle_first_values();
    }

    pub(crate) fn numbers(&self) -> &Numbers {
        &self.numbers
    }

    pub(crate) fn take_numbers(&mut self) -> Numbers {
        mem::take(&mut self.numbers)
    }

    pub fn defer(&mut self) {
        self.deferring = true;
    }

    pub fn built_eagerly(&self) -> bool {
        self.eager
    }

    pub fn built(&self) -> bool {
        self.root != NO_ITEM
    }

    pub fn recycle(&mut self, mut holds: impl FnMut(u32) -> bool) {
        for item in self.parting.drain(..) {
            if holds(item) { self.held.push(item) } else { self.free.push(item) }
        }
    }

    pub fn reserve(&mut self, like: u32) -> (u32, u64) {
        let id = self.numbers.next_item();
        let at = self.free.pop().unwrap_or(self.items.len() as u32);
        if at as usize == self.items.len() {
            self.items.push(Item {
                id: 0,
                node: 0,
                parent: NO_ITEM,
                scope: 0,
                role: Role::Plain,
                owns: false,
                listed: false,
                lazy: false,
                sticks: false,
                passed: false,
                shut: false,
                refused: false,
                flags: 0,
                touched: 0,
                key: Value::Null,
                values: Vec::new(),
                children: Vec::new(),
            });
        }
        let (node, parent) = (self.items[like as usize].node, self.items[like as usize].parent);
        let it = &mut self.items[at as usize];
        it.id = id;
        it.node = node;
        it.parent = parent;
        it.scope = 0;
        it.role = Role::Plain;
        it.owns = false;
        it.lazy = false;
        it.passed = false;
        it.shut = false;
        it.flags = 0;
        it.touched = 0;
        it.key = Value::Null;
        it.values.clear();
        it.children.clear();
        self.held.push(at);
        (at, id)
    }

    pub fn release(&mut self, item: u32) {
        if let Some(at) = self.held.iter().position(|&h| h == item) {
            self.held.swap_remove(at);
            self.free.push(item);
        }
    }

    pub fn prepared(&self) -> u64 {
        self.prepared
    }

    pub fn root(&self) -> u32 {
        self.root
    }

    pub fn len(&self) -> usize {
        self.items.len() - self.free.len() - self.parting.len() - self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn has(&self, item: u32) -> bool {
        (item as usize) < self.items.len()
    }

    pub fn is_built(&self, item: u32, id: u64) -> bool {
        if !self.has(item) || self.items[item as usize].id != id {
            return false;
        }
        let mut at = item;
        while at != self.root {
            let parent = self.items[at as usize].parent;
            if parent == NO_ITEM || !self.items[parent as usize].children.contains(&at) {
                return false;
            }
            at = parent;
        }
        true
    }

    pub fn id(&self, item: u32) -> u64 {
        self.items[item as usize].id
    }

    pub fn node(&self, item: u32) -> u32 {
        self.items[item as usize].node
    }

    pub fn is_row(&self, item: u32) -> bool {
        self.items[item as usize].role == Role::Row
    }

    pub fn key(&self, item: u32) -> &Value {
        &self.items[item as usize].key
    }

    pub fn touched(&self, item: u32) -> u64 {
        self.items[item as usize].touched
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

    pub fn lazy(&self, item: u32) -> Option<LongList> {
        let it = &self.items[item as usize];
        match &it.key {
            Value::LongList(l) if it.lazy => Some(**l),
            _ => None,
        }
    }

    pub fn pin(&mut self, kept: impl Iterator<Item = (u32, u64)>) {
        let mut pinned = mem::take(&mut self.pinned);
        pinned.clear();
        for (item, id) in kept {
            if !self.has(item) || self.id(item) != id {
                continue;
            }
            let mut at = item;
            while at != NO_ITEM {
                let parent = self.parent(at);
                if self.is_row(at)
                    && parent != NO_ITEM
                    && self.lazy(parent).is_some()
                    && self.children(parent).contains(&at)
                {
                    let index = self.row_index(at);
                    pinned.push(Pin { list: parent, list_id: self.id(parent), row: at, id: self.id(at), index });
                }
                at = parent;
            }
        }
        self.pinned = pinned;
    }

    pub fn pinned_row(&self, at: u32) -> Option<u64> {
        let len = self.lazy(at)?.len;
        if let Some(order) = self.applied(at) {
            return Some(order.to);
        }
        let pin = self.pinned.iter().find(|p| p.list == at && p.list_id == self.id(at))?;
        let here = self.id(pin.row) == pin.id && self.children(at).contains(&pin.row);
        let index = if here { self.row_index(pin.row) } else { pin.index.min(len.saturating_sub(1)) };
        (index < len).then_some(index)
    }

    fn is_pinned(&self, row: u32) -> bool {
        self.pinned.iter().any(|p| p.row == row && p.id == self.id(row))
            || self.order.as_deref().is_some_and(|o| o.row == row && o.row_id == self.id(row))
    }

    fn main_run(&self, at: u32) -> (u64, u64) {
        let mut most = (0, 0);
        let mut run = (0, 0);
        for &row in &self.items[at as usize].children {
            let index = self.row_index(row);
            run = if run.1 == index && run.0 < run.1 { (run.0, index + 1) } else { (index, index + 1) };
            if run.1 - run.0 >= most.1 - most.0 {
                most = run;
            }
        }
        most
    }

    pub fn long_len(&self, id: u64) -> Option<u64> {
        self.items.iter().enumerate().find_map(|(at, _)| self.lazy(at as u32).filter(|l| l.id == id).map(|l| l.len))
    }

    pub fn held(
        &self,
        document: &Document,
        plans: &Plans,
        list: u64,
        from: u64,
        edits: &[RowEdit],
    ) -> Option<(u64, u64)> {
        if list & OWNED != 0 {
            return None;
        }
        let asked = Asked { document, plans, list, edits, pending: edits.iter().any(|e| e.list == list) };
        let runs = || self.lists.iter().filter_map(|&(at, _)| self.held_by(&asked, at)).flatten();
        let first = runs().filter(|r| r.1 > from).map(|r| r.0.max(from)).min()?;
        let mut end = first;
        while let Some(further) = runs().filter(|r| r.0 <= end && r.1 > end).map(|r| r.1).max() {
            end = further;
        }
        Some((first, end - first))
    }

    fn listed(&mut self, at: u32) {
        let id = self.items[at as usize].id;
        if self.lists.contains(&(at, id)) {
            return;
        }
        let Items { lists, items, .. } = self;
        lists.retain(|&(i, n)| {
            items[i as usize].id == n && (items[i as usize].lazy || !items[i as usize].values.is_empty())
        });
        lists.push((at, id));
    }

    fn held_by<'a>(&'a self, asked: &Asked<'a>, at: u32) -> Option<Held<'a>> {
        let it = &self.items[at as usize];
        if it.role == Role::Row {
            return None;
        }
        let plan = &asked.plans.nodes[it.node as usize];
        let held = |rows: &'a [u32], around: Option<(u64, u64)>| Held {
            items: self,
            rows: rows.iter(),
            order: self.applied(at),
            list: asked.list,
            edits: asked.edits,
            next: None,
            around: around.filter(|a| a.0 < a.1),
        };
        if let Some(list) = self.lazy(at) {
            if list.id != asked.list {
                return None;
            }
            let read_back = plan.sticky && !asked.pending && !it.children.is_empty();
            let around = read_back.then(|| {
                let run = self.main_run(at);
                (self.header(at).map_or(run.0.saturating_sub(READ_BACK), |h| h.min(run.0)), run.0)
            });
            return Some(held(&it.children, around));
        }
        if asked.pending || plan.shape == NONE || asked.document.nodes[it.node as usize].kind != NodeKind::ForEach {
            return None;
        }
        match it.values.get(plan.shape as usize) {
            Some(Value::LongList(l)) if l.id == asked.list => {
                Some(held(&[], Some((0, l.len.min(COLLECTION_ITEMS as u64)))))
            }
            _ => None,
        }
    }

    pub fn row_index(&self, row: u32) -> u64 {
        let scope = &self.scopes[self.items[row as usize].scope as usize];
        scope.last().and_then(Value::as_int).unwrap_or(0) as u64
    }

    pub fn changes(&self) -> impl Iterator<Item = (u32, u8)> + '_ {
        self.changes.iter().map(|&i| (i, self.items[i as usize].flags)).filter(|&(_, f)| f != 0)
    }

    pub fn removed(&self) -> &[u64] {
        &self.removed
    }

    pub fn passed(&self, item: u32) -> bool {
        self.items[item as usize].passed
    }

    pub fn rearranged(&self) -> bool {
        self.rearranged
    }

    pub fn start_update(&mut self, scrolled: bool) {
        for item in self.passed.drain(..) {
            self.items[item as usize].passed = false;
        }
        self.replaced.clear();
        self.rearranged = false;
        self.scrolled = scrolled;
    }

    pub fn go_on(&mut self, scrolled: bool) {
        self.scrolled = scrolled;
    }

    pub fn parting(&self) -> &[u32] {
        &self.parting
    }

    pub fn build(&mut self, cx: &mut Cx) {
        cx.machine.see_page(cx.program, cx.slots);
        self.clear_changes();
        self.eager = false;
        if self.root != NO_ITEM {
            self.remove(self.root);
        }
        self.root = self.create(cx.document.root as u32, 0, NO_ITEM, false);
        self.fill.push(self.root);
        self.finish(cx);
        self.find_pages(cx);
    }

    pub fn update(&mut self, cx: &mut Cx, mut changed: Changed, edits: Vec<RowEdit>) {
        cx.machine.see_page(cx.program, cx.slots);
        self.clear_changes();
        self.ahead = None;
        if !self.headings.is_empty() {
            self.forget_headings_read(cx.plans, &changed);
        }
        if self.root == NO_ITEM {
            return;
        }
        if cx.plans.bodies.passes_on(&changed) {
            changed.note_environment();
        }
        self.slide_drag(cx);
        for edit in edits {
            if let Some((before, after)) = self.split_at_mark(&edit) {
                if let Some(before) = before {
                    self.apply_edit(cx, before);
                }
                self.show_order(cx);
                if let Some(after) = after {
                    self.apply_edit(cx, after);
                }
            } else {
                self.apply_edit(cx, edit);
            }
        }
        self.show_order(cx);
        self.end_shown_order(cx);
        if !changed.is_nothing() {
            self.walk.push((self.root, false));
        }
        self.go_through(cx, &changed);
        self.settle_instances(cx);
        self.find_pages(cx);
        if self.is_failing || self.remembers_told {
            self.settle_mistakes(cx);
        }
    }

    #[inline(always)]
    fn go_through(&mut self, cx: &mut Cx, changed: &Changed) {
        while let Some((at, outer)) = self.walk.pop() {
            let i = at as usize;
            let node = self.items[i].node as usize;
            let plans = cx.plans;
            let plan = &plans.nodes[node];
            let role = self.items[i].role;
            if role != Role::Plain && (role == Role::Row || !self.is_walked(at)) {
                if role == Role::Instance {
                    self.give(cx, at, changed, outer);
                    continue;
                }
                if let Some(o) = self.order.as_deref().filter(|o| o.dragging && o.row == at) {
                    let node = self.items[o.order.at as usize].node;
                    let scope = &self.scopes[self.items[i].scope as usize];
                    cx.machine.host().lift(node, scope);
                    self.lifts = true;
                } else {
                    self.forget_lift(cx);
                }
                if (outer && plan.inner_locals) || plans.is_touched(node, Of::Inside, plan.inner, changed) {
                    self.prepared += 1;
                    let Items { items, walk, .. } = self;
                    walk.extend(items[i].children.iter().rev().map(|&c| (c, outer)));
                }
                continue;
            }
            if !(outer && plan.below_locals() || plans.is_touched_below(cx.document, node, changed)) {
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
                    if !(redo && p.locals || changed.touches_prop(cx.document, p)) {
                        continue;
                    }
                    let v = self.value(cx, p, (at, k), scope, base + k as usize);
                    if !same(&self.items[i].values[k as usize], &v) {
                        self.scopes[scope as usize][base + k as usize] = v.clone();
                        self.items[i].values[k as usize] = v;
                        self.items[i].touched |= 1 << k.min(63);
                        self.flag(at, PROPS);
                        redo = true;
                    }
                }
                inner = redo || outer && plan.lifted;
            } else {
                let len = self.scopes[scope as usize].len();
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    if !(outer && p.locals || changed.touches_prop(cx.document, p)) {
                        continue;
                    }
                    let v = self.value(cx, p, (at, k), scope, len);
                    if !same(&self.items[i].values[k as usize], &v) {
                        self.items[i].values[k as usize] = v;
                        self.items[i].touched |= 1 << k.min(63);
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
                NodeKind::ForEach if reshaped || outer || plan.changes_keys(cx.document, changed) => {
                    self.keeps_keys = !(outer && plan.key_reads_outer || plan.changes_keys(cx.document, changed));
                    self.reconcile(cx, at);
                    self.keeps_keys = false;
                    if outer && plan.lifted {
                        self.walk.extend(self.items[i].children.iter().map(|&row| (row, true)));
                    }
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
            item.touched = 0;
            item.listed = false;
        }
        self.changes.clear();
        self.removed.clear();
    }

    fn flag(&mut self, item: u32, flags: u8) {
        self.rearranged |= flags & CHILDREN != 0 && !self.passing;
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
        let id = self.numbers.next_item();
        let at = match self.free.pop() {
            Some(at) => at,
            None => {
                self.items.push(Item {
                    id: 0,
                    node: 0,
                    parent: NO_ITEM,
                    scope: 0,
                    role: Role::Plain,
                    owns: false,
                    listed: false,
                    lazy: false,
                    sticks: false,
                    passed: false,
                    shut: false,
                    refused: false,
                    flags: 0,
                    touched: 0,
                    key: Value::Null,
                    values: Vec::new(),
                    children: Vec::new(),
                });
                (self.items.len() - 1) as u32
            }
        };
        let passed = self.entering || self.items.get(parent as usize).is_some_and(|p| p.passed);
        self.rearranged |= !passed;
        if passed {
            self.passed.push(at);
        }
        let it = &mut self.items[at as usize];
        it.id = id;
        it.node = node;
        it.parent = parent;
        it.scope = scope;
        it.passed = passed;
        it.role = if row { Role::Row } else { Role::Plain };
        it.owns = false;
        it.lazy = false;
        it.shut = false;
        it.refused = false;
        it.flags = ADDED;
        it.touched = 0;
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
        self.rearranged |= !self.passing;
        while let Some(i) = doomed.pop() {
            if self.passing {
                self.items[i as usize].passed = true;
                self.passed.push(i);
            }
            self.order.take_if(|o| o.order.at == i || o.dragging && o.row == i);
            if self.is_failing {
                self.forget_failing(i);
            }
            let it = &mut self.items[i as usize];
            self.removed.push(it.id);
            it.flags = 0;
            it.touched = 0;
            it.values.clear();
            doomed.append(&mut it.children);
            let lazy = mem::take(&mut it.lazy);
            if it.owns {
                it.owns = false;
                if it.role == Role::Instance {
                    self.instances.remove(&it.key);
                } else {
                    self.scopes[it.scope as usize].clear();
                    self.free_scopes.push(it.scope);
                }
            }
            it.key = Value::Null;
            if self.deferring {
                self.parting.push(i)
            } else {
                self.free.push(i)
            }
            if lazy {
                self.headers.retain(|h| h.0 != i);
                self.owned.retain(|o| o.at != i);
            }
        }
        self.doomed = doomed;
    }

    fn forget_lift(&mut self, cx: &mut Cx) {
        if self.lifts && self.dragged().is_none() {
            self.lifts = false;
            cx.machine.host().lift(NO_ITEM, &[]);
        }
    }

    fn fill_above(&mut self, cx: &mut Cx, floor: usize) -> Option<Opened> {
        while self.fill.len() > floor {
            let at = self.fill.pop()?;
            let i = at as usize;
            let node = self.items[i].node as usize;
            let plans = cx.plans;
            let plan = &plans.nodes[node];
            let kind = cx.document.nodes[node].kind;
            if kind == NodeKind::Component {
                return Some(self.open_instance(cx, at));
            }
            if kind == NodeKind::Bind {
                let base = usize::from(cx.document.nodes[node].locals);
                let scope = self.scope_from(self.items[i].scope, base);
                self.items[i].scope = scope;
                self.items[i].owns = true;
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    let v = self.value(cx, p, (at, k), scope, base + k as usize);
                    self.scopes[scope as usize].push(v.clone());
                    self.items[i].values.push(v);
                }
            } else {
                let scope = self.items[i].scope;
                let len = self.scopes[scope as usize].len();
                for k in 0..plan.count {
                    let p = cx.plans.props[(plan.first + k) as usize];
                    let v = self.value(cx, p, (at, k), scope, len);
                    self.items[i].values.push(v);
                }
            }
            if plan.pages_by_key {
                let id = self.items[i].id;
                self.pagers.push(Pager { item: at, id, chosen: Value::Null, list: None, page: 0 });
            }
            let start = self.fill.len();
            match kind {
                NodeKind::Conditional => {
                    let cond = self.shape(cx, at).is_truthy();
                    self.items[i].key = Value::Bool(cond);
                    self.branch(cx, at, cond);
                }
                NodeKind::ForEach if self.lazy_for(cx, at, &self.shape(cx, at)) => {
                    match self.shape(cx, at) {
                        Value::List(rows) => self.own(cx, at, rows),
                        shape => self.items[i].key = shape,
                    }
                    self.items[i].lazy = true;
                    self.items[i].sticks = plan.sticky;
                    if matches!(&self.items[i].key, Value::LongList(l) if l.id & OWNED == 0) {
                        self.listed(at);
                    }
                    self.renew(at);
                    self.prefix(cx, at);
                    self.build_rows(cx, at, 0, 1, Came::default());
                }
                NodeKind::ForEach => {
                    let shape = self.shape(cx, at);
                    if matches!(shape, Value::LongList(_)) {
                        self.listed(at);
                    }
                    self.eager |=
                        !self.deferring && matches!(shape, Value::List(_)) && self.can_be_lazy(cx, at, &shape);
                    let list = self.items_of(cx, shape);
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
        None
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
        let mut buffer = mem::take(&mut self.buffer);
        buffer.clear();
        buffer.extend(self.outer(at).iter().take(base).cloned());
        buffer.resize(base + 2, Value::Null);
        self.buffer = buffer;
    }

    pub fn outer(&self, at: u32) -> &[Value] {
        match &self.ahead {
            Some((ahead, locals)) if *ahead == at => locals,
            _ => self.scope(at),
        }
    }

    pub fn look_ahead(&mut self, cx: &mut Cx, at: u32, edits: &[RowEdit]) -> bool {
        self.ahead = None;
        let mut around = Vec::new();
        let mut outer = self.parent(at);
        while outer != NO_ITEM {
            around.push(outer);
            outer = self.parent(outer);
        }
        let mut locals = Vec::new();
        for &i in around.iter().rev() {
            let item = &self.items[i as usize];
            let node = &cx.document.nodes[item.node as usize];
            if item.role == Role::Row {
                let Some(row) = self.row_ahead(cx, i, locals, edits) else { return false };
                locals = row;
            } else if node.kind == NodeKind::Bind {
                cx.bind(item.node as i32, &mut locals);
            } else if node.kind == NodeKind::Conditional
                && item.key != Value::Bool(truthy(cx, node.prop(PropKey::Condition), &locals))
            {
                return false;
            }
        }
        self.ahead = Some((at, locals));
        true
    }

    fn row_ahead(&mut self, cx: &mut Cx, row: u32, locals: Vec<Value>, edits: &[RowEdit]) -> Option<Vec<Value>> {
        let at = self.parent(row);
        self.ahead = Some((at, locals));
        let index = self.index_ahead(cx, at, row, edits);
        let value = index.map(|index| match self.current_shape(cx, at) {
            Value::List(rows) => rows[index as usize].clone(),
            Value::LongList(l) => self.read_listed(cx, l.id, index, 1).pop().unwrap_or_default(),
            _ => Value::Int(index as i64),
        });
        let (_, mut locals) = self.ahead.take()?;
        locals.extend([value?, Value::Int(index? as i64)]);
        Some(locals)
    }

    fn index_ahead(&mut self, cx: &mut Cx, at: u32, row: u32, edits: &[RowEdit]) -> Option<u64> {
        let index = self.row_index(row);
        let shape = self.current_shape(cx, at);
        if let (Value::LongList(new), Some(old)) = (&shape, self.lazy(at)) {
            let edit = edits.iter().find(|e| e.list == old.id);
            if old.id != new.id || edit.map_or(old.len, |e| e.len) != new.len {
                return None;
            }
            return edit.map_or(Some(index), |edit| self.placed_row(cx, at, edit, index, row));
        }
        if same_list(&self.shape(cx, at), &shape) {
            return Some(index);
        }
        let rows = match shape {
            Value::List(rows) => rows,
            shape => Rc::new(self.items_of(cx, shape)),
        };
        let key = self.items[row as usize].key.clone();
        self.prefix(cx, at);
        (0..rows.len()).find(|&j| equal(&self.guess_key(cx, at, rows[j].clone(), j), &key)).map(|j| j as u64)
    }

    fn guess_key(&mut self, cx: &mut Cx, at: u32, item: Value, index: usize) -> Value {
        let key = self.row_key(cx, at, item, index);
        cx.forget_mistake();
        if refusal(&key).is_some() { Value::Null } else { key }
    }

    fn row_key(&mut self, cx: &mut Cx, at: u32, item: Value, index: usize) -> Value {
        let node = self.items[at as usize].node as usize;
        let n = self.buffer.len();
        self.buffer[n - 1] = Value::Int(index as i64);
        self.buffer[n - 2] = item;
        if self.stopped.is_some() && refusal(&self.buffer[n - 2]).is_some() {
            return refused_key();
        }
        match cx.plans.nodes[node].key {
            KEY_ITEM => self.buffer[n - 2].clone(),
            KEY_FIXED => match cx.document.nodes[node].prop(PropKey::Key) {
                Some(PropValue::Constant(c)) => c.clone(),
                _ => Value::Null,
            },
            x => {
                if cx.plans.nodes[node].key_field
                    && let Value::Record(record) = &self.buffer[n - 2]
                    && let Some(Instr::LocalField(_, name) | Instr::Field(name)) =
                        cx.document.exprs[x as usize].code.last()
                    && let Some(value) = record.get(name)
                {
                    return value.clone();
                }
                cx.eval(x, &self.buffer)
            }
        }
    }

    fn renew_key(&mut self, cx: &mut Cx, at: u32, row: u32) {
        if self.items[row as usize].refused {
            return;
        }
        let own = self.scope(row);
        let (value, index) = (own[own.len() - 2].clone(), self.row_index(row));
        let key = self.row_key(cx, at, value, index as usize);
        if let Some(failure) = self.row_failure(cx) {
            if failure.1.is_none() && self.items[row as usize].key.is_null() {
                self.items[row as usize].key = key;
            }
            self.note_row(row, failure);
        }
    }

    fn takes_key(&mut self, row: u32, key: &Value) -> bool {
        if self.stopped.is_some() {
            let is_refused = refusal(key).is_some();
            if is_refused || self.items[row as usize].refused {
                return is_refused && self.items[row as usize].refused;
            }
        }
        let own = &mut self.items[row as usize].key;
        if own == key {
            return true;
        }
        let is_equal = equal_in_other_kinds(own, key);
        if is_equal {
            own.clone_from(key);
        }
        is_equal
    }

    fn add_row(&mut self, cx: &mut Cx, at: u32, key: Value) -> u32 {
        let failure = self.row_failure(cx);
        self.prepared += 1;
        let node = self.items[at as usize].node;
        let scope = self.new_scope();
        let mut values = mem::take(&mut self.scopes[scope as usize]);
        values.clone_from(&self.buffer);
        self.scopes[scope as usize] = values;
        let row = self.create(node, scope, at, true);
        self.items[row as usize].owns = true;
        self.items[row as usize].refused = refusal(&key).is_some();
        if !self.items[row as usize].refused {
            self.items[row as usize].key = key;
            for &c in &cx.document.nodes[node as usize].children {
                let child = self.create(c as u32, scope, row, false);
                self.items[row as usize].children.push(child);
                self.fill.push(child);
            }
        }
        if let Some(failure) = failure {
            self.note_row(row, failure);
        }
        row
    }

    fn lazy_for(&self, cx: &Cx, at: u32, shape: &Value) -> bool {
        (self.deferring || !matches!(shape, Value::List(_))) && self.can_be_lazy(cx, at, shape)
    }

    fn can_be_lazy(&self, cx: &Cx, at: u32, shape: &Value) -> bool {
        let Some(container) = self.lazy_container(cx, at) else { return false };
        match shape {
            Value::LongList(_) => true,
            Value::List(_) => {
                let body = &cx.document.nodes[self.items[at as usize].node as usize].children;
                let grid =
                    [PropKey::Columns, PropKey::MinCellWidth].into_iter().any(|key| container.prop(key).is_some());
                !grid || !has_section(cx.document, body)
            }
            _ => false,
        }
    }

    fn lazy_container<'a>(&self, cx: &Cx<'a>, at: u32) -> Option<&'a Node> {
        let mut p = self.items[at as usize].parent;
        while p != NO_ITEM {
            let it = &self.items[p as usize];
            let node = &cx.document.nodes[it.node as usize];
            if it.role != Role::Row && !node.kind.is_transparent() {
                let is_lazy = match node.kind {
                    NodeKind::List | NodeKind::Hlist => true,
                    NodeKind::Hscroll => cx.plans.nodes[self.items[at as usize].node as usize].fills_pager,
                    _ => false,
                };
                return is_lazy.then_some(node);
            }
            p = it.parent;
        }
        None
    }

    fn read(&mut self, cx: &mut Cx, list: u64, first: u64, count: u64) -> Vec<Value> {
        if let Some(order) = self.order.as_deref().filter(|o| o.lazy && o.shown).map(|o| o.order)
            && self.lazy(order.at).is_some_and(|l| l.id == list)
        {
            let mut out = Vec::with_capacity(count as usize);
            let mut i = first;
            while i < first + count {
                let start = order.listed(i);
                let mut end = i + 1;
                while end < first + count && order.listed(end) == start + (end - i) {
                    end += 1;
                }
                let mut part = self.read_listed(cx, list, start, end - i);
                part.resize((end - i) as usize, Value::Null);
                out.append(&mut part);
                i = end;
            }
            return out;
        }
        self.read_listed(cx, list, first, count)
    }

    fn read_app(&mut self, cx: &mut Cx, list: u64, first: u64, count: u64) -> Vec<Value> {
        let mut rows = cx.machine.host().read_rows(list, first, count);
        let Some(stopped) = &mut self.stopped else { return rows };
        if cx.machine.host().refused().is_none() {
            let refused = cx.machine.host().refused_rows();
            if !refused.is_empty() {
                cx.machine.note_refused();
                stopped.refuse_rows(&mut rows, refused, count);
            }
            return rows;
        }
        cx.machine.note_refused();
        let number = stopped.refuse(0, cx.machine.take_mistake());
        vec![refused_row(number); count as usize]
    }

    fn items_of(&mut self, cx: &mut Cx, value: Value) -> Vec<Value> {
        match value {
            Value::List(l) => Vec::clone(&l),
            Value::LongList(l) => {
                let len = l.len.min(COLLECTION_ITEMS as u64);
                let mut rows = Vec::with_capacity(len as usize);
                while (rows.len() as u64) < len {
                    let first = rows.len() as u64;
                    let count = READ.min(len - first);
                    let mut read = self.read_app(cx, l.id, first, count);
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

    fn read_listed(&mut self, cx: &mut Cx, list: u64, first: u64, count: u64) -> Vec<Value> {
        if list & OWNED == 0 {
            return self.read_app(cx, list, first, count);
        }
        let Some(o) = self.owned.iter().find(|o| o.id == list) else { return Vec::new() };
        let len = o.rows.len() as u64;
        let (a, b) = (first.min(len), first.saturating_add(count).min(len));
        o.rows[a as usize..b as usize].to_vec()
    }

    fn keys(&mut self, cx: &mut Cx, at: u32, rows: &[Value]) -> Vec<Value> {
        self.prefix(cx, at);
        let mut keys = Vec::with_capacity(rows.len());
        for (j, row) in rows.iter().enumerate() {
            keys.push(self.guess_key(cx, at, row.clone(), j));
        }
        keys
    }

    pub fn next_key(&mut self, cx: &mut Cx, at: u32, first: u64, moved: u64) -> Option<Value> {
        let shape = self.current_shape(cx, at);
        let (mut index, mut why) = (first, None);
        while index - first < ROWS_READ_FOR_A_KEY {
            let rows = match &shape {
                Value::List(rows) => rows.get(index as usize).cloned().into_iter().collect(),
                Value::LongList(l) if index < l.len => {
                    let count = if index == first { 1 } else { READ.min(l.len - index) };
                    self.read_listed(cx, l.id, index, count)
                }
                _ => Vec::new(),
            };
            if rows.is_empty() {
                return Some(Value::Null);
            }
            self.prefix(cx, at);
            for row in rows {
                if let Some(number) = refusal(&row) {
                    let refusal = self.stopped.as_ref().and_then(|stopped| stopped.refusals.get(&number));
                    if number & ALONE != 0 {
                        why = why.or_else(|| refusal.cloned());
                        index += 1;
                        continue;
                    }
                    why = refusal.cloned();
                    index = u64::MAX;
                    break;
                }
                let key = self.row_key(cx, at, row, index as usize);
                if cx.machine.has_stopped() {
                    let mistake = cx.machine.take_mistake();
                    why = why.or(mistake);
                } else if index != moved {
                    return Some(key);
                }
                index += 1;
            }
        }
        if let Some(why) = why {
            cx.machine.host().tell(&why, Stops::Action);
        }
        None
    }

    fn own(&mut self, cx: &mut Cx, at: u32, rows: Rc<Vec<Value>>) {
        let id = OWNED | self.items[at as usize].id;
        let keys = self.keys(cx, at, &rows);
        let len = rows.len() as u64;
        self.owned.push(Owned { at, id, rows, keys });
        self.items[at as usize].key = Value::LongList(Rc::new(LongList { id, len, version: 0 }));
    }

    fn restate(&mut self, cx: &mut Cx, at: u32, rows: Rc<Vec<Value>>) {
        let (Some(o), Some(list)) = (self.owned.iter().position(|o| o.at == at), self.lazy(at)) else { return };
        let mut old = self.owned.swap_remove(o);
        let (front, back) = self.unchanged_ends(cx, at, &old.rows, &rows);
        let between = self.keys_between(cx, at, &old, &rows, (front, back));
        let mut keys = mem::take(&mut old.keys);
        let is_ordered = self.applied(at).is_some();
        let all_old = is_ordered.then(|| keys.clone());
        let old_end = keys.len() - back;
        let gone: Vec<Value> = keys.splice(front..old_end, between).collect();
        let (old_keys, front, back) = all_old.map_or((gone, front, back), |all| (all, 0, 0));
        let was = self.applied(at);
        let now = match self.order.as_deref().filter(|o| o.lazy && o.shown && o.order.at == at) {
            None => None,
            Some(o) if o.ending => {
                self.drop_order(at);
                None
            }
            Some(o) if same(&o.list, &Value::List(Rc::clone(&rows))) => Some(o.order),
            Some(_) => {
                let shape = Value::List(Rc::clone(&rows));
                match self.follow_keys(cx, at, &old_keys, &keys, &shape) {
                    Some(order) => {
                        if let Some(o) = self.order.as_deref_mut() {
                            o.order = order;
                            o.list = shape;
                        }
                        self.reordered = at;
                        Some(order)
                    }
                    None => {
                        self.drop_order(at);
                        None
                    }
                }
            }
        };
        let old_at = |i: usize| was.map_or(i, |o| o.listed(i as u64) as usize);
        let new_at = |j: usize| now.map_or(j, |o| o.listed(j as u64) as usize);
        let (old_len, len) = (old.rows.len() as u64, rows.len() as u64);
        let count = rows.len() - front - back;
        let mut to = vec![NONE; old_keys.len()];
        {
            let mut head: Map<ByNumber<&Value>, u32> = hash::map(count);
            let mut next = vec![NONE; count];
            for j in (0..count).rev() {
                if let Some(h) = head.insert(ByNumber(&keys[new_at(front + j)]), j as u32) {
                    next[j] = h;
                }
            }
            for (i, slot) in to.iter_mut().enumerate() {
                let key = ByNumber(&old_keys[old_at(i)]);
                if let Some(h) = head.get_mut(&key)
                    && *h != NONE
                {
                    *slot = *h;
                    *h = next[*h as usize];
                }
            }
        }
        let is_kept = |old: &Value, new: &Value| same(old, new) || equal_in_other_kinds(old, new);
        let stays =
            |i: usize| to[i] != NONE && is_kept(&old.rows[old_at(front + i)], &rows[new_at(front + to[i] as usize)]);
        let mut changes = splices(&kept(&to, stays), &to, to.len() as u64, count as u64);
        for change in &mut changes {
            change.0 += front as u64;
        }
        let place = |index: u64| match index {
            _ if index < front as u64 => index as u32,
            _ if index >= old_len - back as u64 => (index + len - old_len) as u32,
            _ => match to[index as usize - front] {
                NONE => NONE,
                j => front as u32 + j,
            },
        };
        let header = if changes.is_empty() { None } else { self.header_row(at) };
        let built = mem::take(&mut self.items[at as usize].children);
        let numbered = !cx.plans.nodes[self.items[at as usize].node as usize].unnumbered;
        let mut placed: Vec<(u64, u32)> = Vec::with_capacity(built.len());
        let n = self.buffer.len();
        let mut lost = Vec::new();
        for row in built {
            let j = place(self.row_index(row));
            if j == NONE {
                lost.push(self.row_index(row));
                self.remove(row);
                continue;
            }
            self.takes_key(row, &keys[new_at(j as usize)]);
            let scope = self.items[row as usize].scope as usize;
            let Items { scopes, buffer, walk, .. } = &mut *self;
            let own = &mut scopes[scope];
            let mut moved = own.len() != n || own[..n - 2].iter().zip(&buffer[..n - 2]).any(|(a, b)| !same(a, b));
            if moved {
                let tail: Vec<Value> = own[own.len().saturating_sub(2)..].to_vec();
                own.clear();
                own.extend_from_slice(&buffer[..n - 2]);
                own.extend(tail);
            }
            let value = &rows[new_at(j as usize)];
            if !same(&own[n - 2], value) {
                own[n - 2] = value.clone();
                moved = true;
            }
            if own[n - 1] != Value::Int(i64::from(j)) {
                own[n - 1] = Value::Int(i64::from(j));
                moved |= numbered;
            }
            walk.push((row, moved));
            placed.push((u64::from(j), row));
        }
        if self.stopped.is_some() {
            for &(j, row) in &placed {
                let from = new_at(j as usize);
                if keys[from] == Value::Null {
                    self.row_key(cx, at, rows[from].clone(), from);
                    if let Some(failure) = self.row_failure(cx) {
                        self.note_row(row, failure);
                    }
                }
            }
        }
        if !changes.is_empty() {
            self.keep_header(at, header, &placed);
        }
        self.replace_rows(at, &changes, &lost, placed.len());
        placed.sort_unstable_by_key(|p| p.0);
        self.items[at as usize].children = placed.into_iter().map(|p| p.1).collect();
        self.owned.push(Owned { at, id: old.id, rows, keys });
        let edited = !changes.is_empty();
        if edited {
            self.items[at as usize].key = Value::LongList(Rc::new(LongList { len, version: list.version + 1, ..list }));
            self.add_edit(RowEdit { list: list.id, changes, len, moved: NO_ITEM });
        }
        if !lost.is_empty() || edited {
            self.flag(at, CHILDREN);
        }
    }

    fn unchanged_ends(&self, cx: &Cx, at: u32, old: &Rc<Vec<Value>>, rows: &Rc<Vec<Value>>) -> (usize, usize) {
        if !self.keeps_keys {
            return (0, 0);
        }
        if Rc::ptr_eq(old, rows) {
            return (rows.len(), 0);
        }
        let front = old.iter().zip(rows.iter()).take_while(|(a, b)| same(a, b)).count();
        let is_numbered = cx.plans.nodes[self.items[at as usize].node as usize].key_reads_index;
        if is_numbered && old.len() != rows.len() {
            return (front, 0);
        }
        let back = old[front..].iter().rev().zip(rows[front..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
        (front, back)
    }

    fn keys_between(
        &mut self,
        cx: &mut Cx,
        at: u32,
        old: &Owned,
        rows: &[Value],
        (front, back): (usize, usize),
    ) -> Vec<Value> {
        let is_numbered = cx.plans.nodes[self.items[at as usize].node as usize].key_reads_index;
        let mut known: Map<usize, usize> = hash::map(0);
        if self.keeps_keys {
            let records = (front..old.rows.len() - back).filter_map(|i| Some((old.rows[i].as_record()?.address(), i)));
            known.extend(records);
        }
        self.prefix(cx, at);
        let mut keys = Vec::with_capacity(rows.len() - front - back);
        for (j, row) in rows.iter().enumerate().take(rows.len() - back).skip(front) {
            let was = row.as_record().and_then(|record| known.get(&record.address()));
            keys.push(match was.filter(|&&i| i == j || !is_numbered) {
                Some(&i) => old.keys[i].clone(),
                None => self.guess_key(cx, at, row.clone(), j),
            });
        }
        keys
    }

    pub fn rows_like(&mut self, cx: &mut Cx, kept: &Items) {
        cx.machine.see_page(cx.program, cx.slots);
        let mut stack = vec![(self.root, kept.root)];
        while let Some((a, b)) = stack.pop() {
            if a == NO_ITEM || b == NO_ITEM {
                continue;
            }
            self.states_like(cx, a, kept, b);
            if let (Some(mine), Some(theirs)) = (self.lazy(a), kept.lazy(b)) {
                if mine.id & OWNED != 0 && theirs.id & OWNED != 0 {
                    if let Some(o) = self.owned.iter_mut().find(|o| o.at == a) {
                        o.id = theirs.id;
                    }
                    self.items[a as usize].key = kept.items[b as usize].key.clone();
                }
                for row in mem::take(&mut self.items[a as usize].children) {
                    self.remove(row);
                }
                self.within(cx, a, |items, cx| items.build_like(cx, a, kept, b));
            }
            let (mine, theirs) = (&self.items[a as usize].children, &kept.items[b as usize].children);
            if mine.len() == theirs.len() {
                stack.extend(mine.iter().copied().zip(theirs.iter().copied()));
            }
        }
    }

    fn build_like(&mut self, cx: &mut Cx, at: u32, kept: &Items, of: u32) {
        self.prefix(cx, at);
        let start = self.fill.len();
        for &row in &kept.items[of as usize].children {
            let index = kept.row_index(row);
            self.build_rows(cx, at, index, index + 1, Came::default());
        }
        self.headers.retain(|h| h.0 != at);
        if let Some(&(_, h, found)) = kept.headers.iter().find(|h| h.0 == of) {
            self.headers.push((at, h, found));
        }
        self.fill[start..].reverse();
        self.finish(cx);
    }

    pub fn find_row(&mut self, cx: &mut Cx, id: &str) -> Option<(u32, u64, NodeKind)> {
        (0..self.owned.len()).find_map(|o| {
            let (at, rows) = (self.owned[o].at, Rc::clone(&self.owned[o].rows));
            if !cx.plans.nodes[self.items[at as usize].node as usize].named {
                return None;
            }
            let (row, kind) = self.within(cx, at, |items, cx| items.find_row_in(cx, at, &rows, id))?;
            Some((at, self.applied(at).map_or(row, |o| o.shown(row)), kind))
        })
    }

    fn find_row_in(&mut self, cx: &mut Cx, at: u32, rows: &[Value], id: &str) -> Option<(u64, NodeKind)> {
        let body = &cx.document.nodes[self.items[at as usize].node as usize].children;
        self.prefix(cx, at);
        let n = self.buffer.len();
        (0..).zip(rows).find_map(|(index, row)| {
            self.buffer[n - 2] = row.clone();
            self.buffer[n - 1] = Value::Int(index as i64);
            row_has(cx, body, &mut self.buffer, PropKey::Id, Some(id)).map(|kind| (index, kind))
        })
    }

    pub fn row_with_key(&mut self, cx: &mut Cx, at: u32, key: &Value, unread: &mut u64) -> Option<u64> {
        self.within(cx, at, |items, cx| items.row_with_key_in(cx, at, key, unread))
    }

    fn row_with_key_in(&mut self, cx: &mut Cx, at: u32, key: &Value, unread: &mut u64) -> Option<u64> {
        let list = self.lazy(at)?;
        if let Some(o) = self.owned.iter().find(|o| o.at == at) {
            let listed = o.keys.iter().position(|k| equal(k, key))? as u64;
            return Some(self.applied(at).map_or(listed, |o| o.shown(listed)));
        }
        if let Some(&row) = self.children(at).iter().find(|&&row| equal(&self.items[row as usize].key, key)) {
            return Some(self.row_index(row));
        }
        let place = cx.machine.host().row_with_key(list.id, key);
        if place == RowPlace::Nowhere {
            return None;
        }
        self.prefix(cx, at);
        let mut listed = None;
        if let RowPlace::At(row) = place
            && row < list.len
        {
            listed = self.listed_with_key(cx, at, list.id, row, 1, key);
        }
        let mut from = 0;
        while listed.is_none() && from < list.len && *unread > 0 {
            let count = READ.min(list.len - from).min(*unread);
            listed = self.listed_with_key(cx, at, list.id, from, count, key);
            from += count;
            *unread -= count;
        }
        listed.map(|listed| self.applied(at).map_or(listed, |o| o.shown(listed)))
    }

    fn listed_with_key(&mut self, cx: &mut Cx, at: u32, list: u64, from: u64, count: u64, key: &Value) -> Option<u64> {
        let rows = self.read_listed(cx, list, from, count);
        let mut listed = (from..).zip(rows).take(count as usize);
        listed.find_map(|(i, row)| equal(&self.guess_key(cx, at, row, i as usize), key).then_some(i))
    }

    pub fn loops_in(&self, inside: u32) -> Vec<u32> {
        let mut loops = Vec::new();
        let mut walk = vec![inside];
        while let Some(at) = walk.pop() {
            let children = self.children(at);
            if self.lazy(at).is_some() || children.first().is_some_and(|&c| self.is_row(c)) {
                loops.push(at);
            }
            walk.extend(children.iter().rev());
        }
        loops
    }

    pub fn rows_with_key<'a>(&'a self, at: u32, key: &'a Value) -> impl Iterator<Item = u32> + 'a {
        self.children(at).iter().copied().filter(|&row| self.is_row(row) && equal(self.key(row), key))
    }

    pub fn views_of(&self, document: &Document, row: u32) -> Vec<u32> {
        let mut views = Vec::new();
        let mut walk = vec![row];
        while let Some(item) = walk.pop() {
            if self.is_row(item) || document.nodes[self.node(item) as usize].kind.is_transparent() {
                walk.extend(self.children(item).iter().rev());
            } else {
                views.push(item);
            }
        }
        views
    }

    pub fn order(&self) -> Option<Order> {
        self.order.as_deref().map(|o| o.order)
    }

    fn applied(&self, at: u32) -> Option<Order> {
        self.order.as_deref().filter(|o| o.lazy && o.shown && o.order.at == at).map(|o| o.order)
    }

    pub fn set_order(&mut self, cx: &mut Cx, order: Order, row: u32, mark: usize) {
        let list = self.current_shape(cx, order.at);
        let (row_id, lazy) = (self.id(row), self.items[order.at as usize].lazy);
        self.order = Some(Box::new(Ordered {
            order,
            list,
            row,
            row_id,
            lazy,
            mark,
            shown: false,
            ending: false,
            dragging: false,
            slid: None,
        }));
    }

    pub fn start_drag(&mut self, cx: &Cx, at: u32, row: u32) {
        let from = self.row_index(row);
        self.order = Some(Box::new(Ordered {
            order: Order { at, id: self.id(at), from, to: from },
            list: self.shape(cx, at),
            row,
            row_id: self.id(row),
            lazy: self.items[at as usize].lazy,
            mark: 0,
            shown: true,
            ending: false,
            dragging: true,
            slid: None,
        }));
        self.walk.push((row, true));
    }

    pub fn dragged(&self) -> Option<(Order, u32)> {
        self.order.as_deref().filter(|o| o.dragging).map(|o| (o.order, o.row))
    }

    pub fn move_drag(&mut self, to: u64) {
        let Some(o) = self.order.as_deref_mut().filter(|o| o.dragging && o.order.to != to) else { return };
        if o.shown && o.slid.is_none() {
            o.slid = Some(o.order.to);
        }
        o.order.to = to;
    }

    fn slide_drag(&mut self, cx: &mut Cx) {
        let Some(o) = self.order.as_deref_mut().filter(|o| o.shown) else { return };
        let Some(old) = o.slid.take().filter(|&old| old != o.order.to) else { return };
        let (order, lazy) = (o.order, o.lazy);
        let (at, to) = (order.at, order.to);
        if !self.alive(order) {
            return;
        }
        self.reordered = at;
        if lazy {
            self.shift(cx, at, old, to);
        } else {
            self.reconcile(cx, at);
        }
    }

    pub fn end_drag(&mut self, cx: &mut Cx) {
        cx.machine.host().lift(NO_ITEM, &[]);
        let Some(o) = self.order.as_deref_mut().filter(|o| o.dragging) else { return };
        o.dragging = false;
        let row = o.row;
        self.walk.push((row, true));
    }

    pub fn dropped_at(&mut self, cx: &mut Cx, edits: &[RowEdit]) -> Option<(u64, u64)> {
        let o = self.order.as_deref()?;
        let (order, row, list) = (o.order, o.row, o.list.clone());
        if !self.look_ahead(cx, order.at, edits) {
            return None;
        }
        let shape = self.current_shape(cx, order.at);
        if let Value::LongList(new) = &shape {
            let old = self.lazy(order.at).filter(|old| old.id == new.id)?;
            let Some(edit) = edits.iter().find(|e| e.list == old.id) else {
                return same_list(&list, &shape).then_some((order.from, order.to));
            };
            let from = self.placed_row(cx, order.at, edit, order.from, row).filter(|_| edit.len == new.len)?;
            let slot = slot_edited(order, old.len, from, edit);
            return Some((from, self.within_run(cx, order.at, &shape, from, slot, true)));
        }
        if same(&list, &shape) {
            return Some((order.from, order.to));
        }
        let (Value::List(old), Value::List(new)) = (&list, &shape) else { return None };
        let old_keys = self.keys(cx, order.at, old);
        let keys = self.keys(cx, order.at, new);
        self.follow_keys(cx, order.at, &old_keys, &keys, &shape).map(|o| (o.from, o.to))
    }

    pub fn pushed_back(&mut self, cx: &mut Cx, order: Order, changed: &Changed, edits: &[RowEdit]) -> u64 {
        let at = order.at;
        if !self.is_fixed_by(cx.plans, at, changed) || !self.look_ahead(cx, at, edits) {
            return order.to;
        }
        let shown = self.lazy(at).unwrap_or(LongList { id: 0, len: self.row_count(at), version: 0 });
        self.fixed(cx, at, &Value::LongList(Rc::new(shown)), order.from, order.to, false).unwrap_or(order.to)
    }

    pub fn is_fixed_by(&self, plans: &Plans, at: u32, changed: &Changed) -> bool {
        let node = self.items[at as usize].node as usize;
        plans.is_touched(node, Of::Fixing, plans.nodes[node].fixing, changed)
    }

    pub fn row_count(&self, at: u32) -> u64 {
        self.lazy(at).map_or(self.items[at as usize].children.len() as u64, |l| l.len)
    }

    pub fn can_have_fixed_rows(&self, plans: &Plans, at: u32) -> bool {
        plans.nodes[self.items[at as usize].node as usize].stays
    }

    pub fn is_fixed_row(&mut self, cx: &mut Cx, at: u32, row: u32) -> bool {
        let node = self.items[at as usize].node as usize;
        if !self.can_have_fixed_rows(cx.plans, at) {
            return false;
        }
        self.prefix(cx, at);
        let n = self.buffer.len();
        let scope = &self.scopes[self.items[row as usize].scope as usize];
        self.buffer[n - 2..].clone_from_slice(&scope[n - 2..]);
        let body = &cx.document.nodes[node].children;
        is_fixed(cx, body, &mut self.buffer)
    }

    pub fn is_fixed_now(&self, cx: &Cx, at: u32, row: u32) -> bool {
        self.can_have_fixed_rows(cx.plans, at) && self.has_fixed_view(cx.document, row)
    }

    fn has_fixed_view(&self, document: &Document, item: u32) -> bool {
        self.children(item).iter().any(|&child| match document.nodes[self.node(child) as usize].kind {
            NodeKind::ForEach => false,
            kind if kind.is_transparent() => self.has_fixed_view(document, child),
            _ => FIXED.iter().any(|&key| self.value_of(document, child, key).is_some_and(|v| v.is_truthy())),
        })
    }

    pub fn is_heading(&self, document: &Document, item: u32) -> bool {
        let it = &self.items[item as usize];
        let mut values = it.values.iter();
        it.role != Role::Row
            && document.nodes[it.node as usize].props.iter().any(|p| {
                let value = match &p.value {
                    PropValue::Constant(v) => Some(v),
                    PropValue::Expr(_) | PropValue::Binding(_) => values.next(),
                    PropValue::Action(_) => None,
                };
                value.is_some_and(|v| makes_heading(p.key, v))
            })
    }

    pub fn row_views(&self, document: &Document, row: u32, views: &mut Vec<(u32, bool)>) {
        views.clear();
        self.each_view(document, row, &mut |item, is_heading| views.push((item, is_heading)));
    }

    fn each_view(&self, document: &Document, item: u32, found: &mut impl FnMut(u32, bool)) {
        for &child in self.children(item) {
            match document.nodes[self.node(child) as usize].kind {
                NodeKind::ForEach => found(child, false),
                kind if kind.is_transparent() => self.each_view(document, child, found),
                _ => found(child, self.is_heading(document, child)),
            }
        }
    }

    fn heading_of(&self, document: &Document, row: u32) -> Option<Heading> {
        let mut views = Views::default();
        self.each_view(document, row, &mut |_, is_heading| views.add(is_heading));
        views.heading(self.row_index(row))
    }

    pub fn counts_sections(&self, plans: &Plans, at: u32) -> bool {
        self.lazy(at).is_none_or(|l| l.id & OWNED != 0) || !self.can_have_headings(plans, at)
    }

    pub fn can_have_headings(&self, plans: &Plans, at: u32) -> bool {
        plans.nodes[self.items[at as usize].node as usize].heads
    }

    fn headings_of(&mut self, cx: &Cx, at: u32, list: u64) -> usize {
        let id = self.items[at as usize].id;
        let found = self.headings.iter().position(|h| h.at == at && h.id == id);
        let k = found.unwrap_or(self.headings.len());
        let plan = &cx.plans.nodes[self.items[at as usize].node as usize];
        if found.is_none() {
            self.headings.push(Headings::of(at, id, list, plan.heading, plan.numbers_headings));
        }
        let is_used = mem::replace(&mut self.headings[k].is_used, true);
        if plan.heads_with_outer && !is_used {
            self.prefix(cx, at);
            let outer = &self.buffer[..self.buffer.len() - 2];
            let known = &mut self.headings[k];
            if known.outer.len() != outer.len() || known.outer.iter().zip(outer).any(|(a, b)| !same(a, b)) {
                known.outer = outer.to_vec();
                known.forget();
            }
        }
        k
    }

    fn read_headings(&mut self, cx: &mut Cx, k: usize, from: u64, to: u64) {
        let Headings { at, list, .. } = self.headings[k];
        self.within(cx, at, |items, cx| items.read_headings_in(cx, k, (at, list), from..to));
    }

    fn read_headings_in(
        &mut self,
        cx: &mut Cx,
        k: usize,
        (at, list): (u32, u64),
        Range { start: from, end: to }: Range<u64>,
    ) {
        let mut rows = self.read(cx, list, from, to - from);
        rows.resize((to - from) as usize, Value::Null);
        let body = &cx.document.nodes[self.items[at as usize].node as usize].children;
        self.prefix(cx, at);
        let n = self.buffer.len();
        let mut found = Vec::new();
        for (index, value) in (from..to).zip(rows) {
            self.buffer[n - 2] = value;
            self.buffer[n - 1] = Value::Int(index as i64);
            let mut views = Views::default();
            find_views(cx, body, &mut self.buffer, &mut views);
            found.extend(views.heading(index));
        }
        self.headings[k].note(from, to, &found);
    }

    pub fn heading_before(&mut self, cx: &mut Cx, at: u32, index: u64) -> Option<Heading> {
        if index == 0 || !self.can_have_headings(cx.plans, at) {
            return None;
        }
        let Some(list) = self.lazy(at) else {
            let rows = &self.items[at as usize].children[..index as usize];
            return rows.iter().rev().find_map(|&row| self.heading_of(cx.document, row));
        };
        let k = self.headings_of(cx, at, list.id);
        let mut next = index;
        let mut heading = None;
        while next > 0 && heading.is_none() {
            match self.headings[k].behind(next) {
                Ok(known) => (next, heading) = known,
                Err(known) => self.read_headings(cx, k, known.max(next.saturating_sub(READ)), next),
            }
        }
        heading
    }

    pub fn heading_after(&mut self, cx: &mut Cx, at: u32, index: u64) -> Option<Heading> {
        let len = self.row_count(at);
        if index >= len || !self.can_have_headings(cx.plans, at) {
            return None;
        }
        let Some(list) = self.lazy(at) else {
            let rows = &self.items[at as usize].children[index as usize..];
            return rows.iter().find_map(|&row| self.heading_of(cx.document, row));
        };
        let k = self.headings_of(cx, at, list.id);
        let mut next = index;
        let mut heading = None;
        while next < len && heading.is_none() {
            match self.headings[k].ahead(next) {
                Ok(known) => (next, heading) = known,
                Err(known) => self.read_headings(cx, k, next, known.min(next + READ).min(len)),
            }
        }
        heading
    }

    pub fn settle_headings(&mut self) {
        self.headings.retain_mut(|h| mem::take(&mut h.is_used));
    }

    pub fn forget_headings(&mut self) {
        self.headings.clear();
    }

    fn add_edit(&mut self, edit: RowEdit) {
        for h in self.headings.iter_mut().filter(|h| h.list == edit.list) {
            h.edit(&edit.changes);
        }
        self.edits.push(edit);
    }

    pub fn slot_towards(&mut self, cx: &mut Cx, at: u32, from: u64, to: u64) -> u64 {
        let Some(list) = self.lazy(at) else { return from };
        self.within_run(cx, at, &Value::LongList(Rc::new(list)), from, to.min(list.len.saturating_sub(1)), false)
    }

    pub fn row_at(&self, at: u32, index: u64) -> Option<u32> {
        self.built_row(at, index)
    }

    pub fn list_index(&mut self, cx: &mut Cx, at: u32, row: u32, edits: &[RowEdit]) -> Option<u64> {
        if self.look_ahead(cx, at, edits) { self.index_ahead(cx, at, row, edits) } else { None }
    }

    fn placed_row(&mut self, cx: &mut Cx, at: u32, edit: &RowEdit, index: u64, row: u32) -> Option<u64> {
        let segments = edited(self.lazy(at)?.len, &edit.changes);
        if let Some(index) = moved_to(&segments, index) {
            return Some(index);
        }
        let added: u64 = segments.iter().filter(|s| !s.0).map(|s| s.2).sum();
        let near = place_of(&segments, index);
        let (lo, hi) = if added <= MATCHED { (0, u64::MAX) } else { (near.saturating_sub(NEAR), near + NEAR) };
        let key = self.items[row as usize].key.clone();
        self.prefix(cx, at);
        let mut pos = 0;
        for (kept, _, len) in segments {
            let (a, b) = (pos.max(lo), (pos + len).min(hi));
            pos += len;
            if kept || a >= b {
                continue;
            }
            let read = self.read_listed(cx, edit.list, a, b - a);
            let mut keys = read.into_iter().enumerate();
            if let Some((k, _)) =
                keys.find(|(k, value)| equal(&self.guess_key(cx, at, value.clone(), a as usize + k), &key))
            {
                return Some(a + k as u64);
            }
        }
        None
    }

    pub fn order_unshown(&self) -> bool {
        self.order.as_deref().is_some_and(|o| !o.shown || o.ending)
    }

    pub fn order_slid(&self) -> bool {
        self.order.as_deref().is_some_and(|o| o.slid.is_some())
    }

    pub fn end_order(&mut self) {
        if let Some(o) = self.order.as_deref_mut() {
            o.ending = true;
        }
    }

    pub fn take_reordered(&mut self) -> u32 {
        mem::replace(&mut self.reordered, NO_ITEM)
    }

    pub fn is_inside(&self, mut item: u32, at: u32) -> bool {
        while item != NO_ITEM {
            item = self.items[item as usize].parent;
            if item == at {
                return true;
            }
        }
        false
    }

    pub fn may_move(&mut self, cx: &mut Cx, at: u32, from: u64, to: u64, stale: bool) -> Result<(), &'static str> {
        let shape = self.current_shape(cx, at);
        let len = match &shape {
            Value::List(rows) => rows.len() as u64,
            Value::LongList(l) if self.items[at as usize].lazy => l.len,
            Value::LongList(_) => return Err("the rows of a long list outside a List can't move"),
            _ => return Err("a loop over a number has nothing to move"),
        };
        if from >= len || to >= len {
            return Err("the index is outside the list");
        }
        match self.fixed(cx, at, &shape, from, to, stale) {
            Some(i) if i == from => Err("its row can't move"),
            Some(_) => Err("a row that can't move is in the way"),
            None => Ok(()),
        }
    }

    fn fixed(&mut self, cx: &mut Cx, at: u32, shape: &Value, from: u64, to: u64, stale: bool) -> Option<u64> {
        let node = self.items[at as usize].node as usize;
        if !cx.plans.nodes[node].stays {
            return None;
        }
        let body = &cx.document.nodes[node].children;
        let (lo, hi) = (from.min(to), from.max(to));
        let mut read: (u64, Vec<Value>) = (0, Vec::new());
        self.prefix(cx, at);
        for k in 0..=hi - lo {
            let i = if to < from { from - k } else { from + k };
            let value = match shape {
                Value::List(rows) => rows[i as usize].clone(),
                Value::LongList(l) => match self.built_value(at, i).filter(|_| !stale) {
                    Some(value) => value,
                    None => {
                        if !(read.0..read.0 + read.1.len() as u64).contains(&i) {
                            let children = if stale { &[][..] } else { &self.items[at as usize].children[..] };
                            let k = children.partition_point(|&r| self.row_index(r) < i);
                            let (first, last) = if to < from {
                                let before = k.checked_sub(1).map_or(0, |k| self.row_index(children[k]) + 1);
                                (lo.max(before).max(i.saturating_sub(READ - 1)), i)
                            } else {
                                let after = children.get(k).map_or(u64::MAX, |&r| self.row_index(r) - 1);
                                (i, hi.min(after).min(i + READ - 1))
                            };
                            let mut rows = if stale {
                                self.read_listed(cx, l.id, first, last - first + 1)
                            } else {
                                self.read(cx, l.id, first, last - first + 1)
                            };
                            rows.resize((last - first + 1) as usize, Value::Null);
                            read = (first, rows);
                            self.prefix(cx, at);
                        }
                        mem::take(&mut read.1[(i - read.0) as usize])
                    }
                },
                _ => Value::Null,
            };
            let n = self.buffer.len();
            self.buffer[n - 2] = value;
            self.buffer[n - 1] = Value::Int(i as i64);
            if is_fixed(cx, body, &mut self.buffer) {
                return Some(i);
            }
        }
        None
    }

    fn built_row(&self, at: u32, index: u64) -> Option<u32> {
        let children = &self.items[at as usize].children;
        let k = children.partition_point(|&r| self.row_index(r) < index);
        children.get(k).copied().filter(|&r| self.row_index(r) == index)
    }

    fn built_value(&self, at: u32, index: u64) -> Option<Value> {
        let row = self.built_row(at, index)?;
        let scope = &self.scopes[self.items[row as usize].scope as usize];
        scope.len().checked_sub(2).map(|n| scope[n].clone())
    }

    fn within_run(&mut self, cx: &mut Cx, at: u32, shape: &Value, from: u64, to: u64, stale: bool) -> u64 {
        if from == to {
            return to;
        }
        match self.fixed(cx, at, shape, from, to, stale) {
            Some(i) if i == from => from,
            Some(i) if to > from => i - 1,
            Some(i) => i + 1,
            None => to,
        }
    }

    fn alive(&self, order: Order) -> bool {
        let Some(it) = self.items.get(order.at as usize).filter(|it| it.id == order.id) else { return false };
        it.parent != NO_ITEM && self.items[it.parent as usize].children.contains(&order.at)
    }

    fn drop_order(&mut self, at: u32) {
        self.order = None;
        self.reordered = at;
    }

    fn show_order(&mut self, cx: &mut Cx) {
        let Some(o) = self.order.as_deref().filter(|o| !o.shown) else { return };
        let (order, lazy) = (o.order, o.lazy);
        if !self.alive(order) {
            self.order = None;
            return;
        }
        let stale = self.shape(cx, order.at);
        self.refresh_shape(cx, order.at);
        let shape = self.shape(cx, order.at);
        let is_new = !same(&stale, &shape);
        if lazy && is_new {
            self.reconcile(cx, order.at);
        }
        if lazy && (is_new || matches!(shape, Value::List(_))) {
            self.follow_loop(cx, order.at, &shape);
        }
        let Some(o) = self.order.as_deref_mut() else { return };
        let order = o.order;
        o.shown = true;
        self.reordered = order.at;
        if lazy {
            self.shift(cx, order.at, order.from, order.to);
        } else {
            self.reconcile(cx, order.at);
        }
    }

    fn end_shown_order(&mut self, cx: &mut Cx) {
        let Some(o) = self.order.as_deref().filter(|o| o.ending) else { return };
        let (order, lazy) = (o.order, o.lazy);
        if !self.alive(order) {
            self.order = None;
            return;
        }
        if !lazy {
            self.reconcile(cx, order.at);
            return;
        }
        let changed = !same_list(&o.list, &self.shape(cx, order.at));
        if changed && self.owned.iter().any(|w| w.at == order.at) {
            self.reconcile(cx, order.at);
            return;
        }
        self.shift(cx, order.at, order.to, order.from);
        self.drop_order(order.at);
    }

    fn unshift(&mut self, cx: &mut Cx) -> Option<Order> {
        let order = self.order.as_deref().filter(|o| o.lazy && o.shown)?.order;
        self.shift(cx, order.at, order.to, order.from);
        if let Some(o) = self.order.as_deref_mut() {
            o.shown = false;
        }
        Some(order)
    }

    fn shift(&mut self, cx: &Cx, at: u32, from: u64, to: u64) {
        let Some(list) = self.lazy(at) else { return };
        if from == to {
            return;
        }
        let order = Order { at, id: 0, from, to };
        let numbered = !cx.plans.nodes[self.items[at as usize].node as usize].unnumbered;
        let (lo, hi) = (from.min(to), from.max(to));
        let mut rows = mem::take(&mut self.items[at as usize].children);
        for &row in &rows {
            let index = self.row_index(row);
            if !(lo..=hi).contains(&index) {
                continue;
            }
            let scope = self.items[row as usize].scope as usize;
            if let Some(last) = self.scopes[scope].last_mut() {
                *last = Value::Int(order.shown(index) as i64);
            }
            self.walk.push((row, numbered));
        }
        self.settle_moved(&mut rows);
        self.items[at as usize].children = rows;
        if let Some(h) = self.headers.iter_mut().find(|h| h.0 == at)
            && let Some(index) = h.1.as_mut()
        {
            *index = order.shown(*index);
        }
        self.flag(at, CHILDREN);
        self.add_edit(RowEdit { list: list.id, changes: vec![(from, 1, 0), (to, 0, 1)], len: list.len, moved: at });
    }

    fn settle_moved(&self, rows: &mut [u32]) {
        for i in 1..rows.len() {
            let index = self.row_index(rows[i]);
            let mut j = i;
            while j > 0 && self.row_index(rows[j - 1]) > index {
                rows.swap(j - 1, j);
                j -= 1;
            }
        }
    }

    fn split_at_mark(&self, edit: &RowEdit) -> Option<(Option<RowEdit>, Option<RowEdit>)> {
        let o = self.order.as_deref().filter(|o| o.lazy && !o.shown)?;
        let list = self.lazy(o.order.at).filter(|l| l.id == edit.list)?;
        let mark = o.mark.min(edit.changes.len());
        let len = edit.changes[..mark].iter().fold(list.len, |len, c| len - c.1 + c.2);
        let part = |changes: &[(u64, u64, u64)], len| {
            (!changes.is_empty()).then(|| RowEdit { list: edit.list, changes: changes.to_vec(), len, moved: NO_ITEM })
        };
        Some((part(&edit.changes[..mark], len), part(&edit.changes[mark..], edit.len)))
    }

    fn apply_edit(&mut self, cx: &mut Cx, edit: RowEdit) {
        if self.takes_move(cx, &edit) {
            let at = self.order.as_deref().map_or(NO_ITEM, |o| o.order.at);
            if let Some(list) = self.lazy(at) {
                self.items[at as usize].key = Value::LongList(Rc::new(LongList { version: list.version + 1, ..list }));
            }
            self.drop_order(at);
            return;
        }
        let mine = self.order.as_deref().filter(|o| o.lazy && o.shown).map(|o| o.order.at);
        let mine = mine.filter(|&at| self.lazy(at).is_some_and(|l| l.id == edit.list));
        let len = mine.and_then(|at| self.lazy(at)).map_or(0, |l| l.len);
        let old = if mine.is_some() { self.unshift(cx) } else { None };
        for at in 0..self.items.len() as u32 {
            if self.lazy(at).is_some_and(|l| l.id == edit.list) && !self.edits_later(at) {
                self.edit_rows(cx, at, &edit);
            }
        }
        self.add_edit(edit);
        if let Some(old) = old {
            self.follow_edit(cx, old, len, self.edits.len() - 1);
        }
    }

    fn takes_move(&mut self, cx: &mut Cx, edit: &RowEdit) -> bool {
        let Some(o) = self.order.as_deref().filter(|o| o.lazy && o.shown && o.ending) else { return false };
        let (order, row, row_id) = (o.order, o.row, o.row_id);
        let is_move = edit.changes[..] == [(order.from, 1, 0), (order.to, 0, 1)]
            && self.lazy(order.at).is_some_and(|l| l.id == edit.list && l.len == edit.len)
            && self
                .items
                .iter()
                .enumerate()
                .filter(|(i, _)| self.lazy(*i as u32).is_some_and(|l| l.id == edit.list))
                .count()
                == 1;
        if !is_move || !self.has(row) || self.id(row) != row_id {
            return is_move;
        }
        let there = self.read_listed(cx, edit.list, order.to, 1).pop().unwrap_or(Value::Null);
        let scope = &self.scopes[self.items[row as usize].scope as usize];
        if scope[scope.len() - 2] != there {
            return false;
        }
        self.prefix(cx, order.at);
        let key = self.guess_key(cx, order.at, there, order.to as usize);
        equal(&self.items[row as usize].key, &key)
    }

    fn follow_edit(&mut self, cx: &mut Cx, old: Order, len: u64, edit: usize) {
        let at = old.at;
        let Some(o) = self.order.as_deref() else {
            self.reordered = at;
            return;
        };
        let (row, row_id, ending) = (o.row, o.row_id, o.ending);
        let here = self.items[row as usize].id == row_id && self.items[at as usize].children.contains(&row);
        if ending || !here || !self.alive(old) {
            self.drop_order(at);
            return;
        }
        let from = self.row_index(row);
        let now = self.edits[edit].len;
        let shape = self.shape(cx, at);
        let slot = slot_edited(old, len, from, &self.edits[edit]);
        self.look_ahead(cx, at, &[]);
        let to = self.within_run(cx, at, &shape, from, slot, false);
        self.ahead = None;
        let list = match shape {
            Value::LongList(l) => Value::LongList(Rc::new(LongList { len: now, ..*l })),
            shape => shape,
        };
        if let Some(o) = self.order.as_deref_mut() {
            o.order.from = from;
            o.order.to = to;
            o.list = list;
            o.shown = true;
        }
        self.reordered = at;
        self.shift(cx, at, from, to);
    }

    fn follow_loop(&mut self, cx: &mut Cx, at: u32, shape: &Value) {
        let Some(o) = self.order.as_deref() else { return };
        if o.ending {
            self.drop_order(at);
            return;
        }
        if same(&o.list, shape) {
            return;
        }
        let old = o.list.clone();
        let (old_rows, rows) = (self.items_of(cx, old), self.items_of(cx, shape.clone()));
        let old_keys = self.keys(cx, at, &old_rows);
        let keys = self.keys(cx, at, &rows);
        match self.follow_keys(cx, at, &old_keys, &keys, shape) {
            Some(order) => {
                if let Some(o) = self.order.as_deref_mut() {
                    o.order = order;
                    o.list = shape.clone();
                }
                self.reordered = at;
            }
            None => self.drop_order(at),
        }
    }

    fn follow_keys(
        &mut self,
        cx: &mut Cx,
        at: u32,
        old_keys: &[Value],
        keys: &[Value],
        shape: &Value,
    ) -> Option<Order> {
        let o = self.order.as_deref()?;
        let (old, ending) = (o.order, o.ending);
        if ending {
            return None;
        }
        let mut first: Map<ByNumber<&Value>, u64> = hash::map(keys.len());
        for (j, k) in keys.iter().enumerate().rev() {
            first.insert(ByNumber(k), j as u64);
        }
        let from = *first.get(&ByNumber(old_keys.get(old.from as usize)?))?;
        let find = |shown: u64| old_keys.get(old.listed(shown) as usize).and_then(|k| first.get(&ByNumber(k))).copied();
        let above = (0..old.to).rev().find_map(find);
        let below = (old.to + 1..old_keys.len() as u64).find_map(find);
        let slot = slot_after(old, keys.len() as u64, from, above, below);
        let to = self.within_run(cx, at, shape, from, slot, false);
        Some(Order { from, to, ..old })
    }

    pub fn take_edits(&mut self, into: &mut Vec<RowEdit>) {
        if into.is_empty() {
            mem::swap(into, &mut self.edits);
        } else {
            into.append(&mut self.edits);
        }
    }

    fn before(&self, at: u32, edits: &[RowEdit], index: u64) -> (u64, bool) {
        let Some(list) = self.lazy(at).filter(|_| !edits.is_empty()) else { return (index, true) };
        let edits = edits.iter().rev().filter(|e| e.list == list.id && (e.moved == NO_ITEM || e.moved == at));
        edits.fold((index, true), |(index, known), e| match index_before(&e.changes, index) {
            (_, false) if e.moved == at => (e.changes[0].0, known),
            (index, kept) => (index, known && kept),
        })
    }

    fn passes(&self, at: u32, edits: &[RowEdit], index: u64) -> Option<u64> {
        if !self.passing || self.replaced.iter().any(|r| r.0 == at && (r.1 == index || r.1 == WHOLE_LIST)) {
            return None;
        }
        let (was, known) = self.before(at, edits, index);
        known.then_some(was)
    }

    fn replace_rows(&mut self, at: u32, changes: &[(u64, u64, u64)], lost: &[u64], kept: usize) {
        if !self.scrolled {
            return;
        }
        self.replaced.retain_mut(|r| {
            let index = if r.0 == at && r.1 != WHOLE_LIST { index_after(changes, r.1) } else { Some(r.1) };
            r.1 = index.unwrap_or_default();
            index.is_some()
        });
        if lost.len() > kept {
            self.renew(at);
        } else {
            self.replaced.extend(lost.iter().filter_map(|&was| index_after(changes, was)).map(|index| (at, index)));
        }
    }

    #[inline(never)]
    fn leave(&mut self, at: u32, row: u32, came: &Came, keep: (u64, u64)) {
        let index = self.row_index(row);
        let was = self.passes(at, came.edits, index);
        self.let_go(row, was.is_some_and(|was| came.scrolled_out(index, was, keep)));
    }

    fn let_go(&mut self, row: u32, passes: bool) {
        let passing = mem::replace(&mut self.passing, passes);
        self.remove(row);
        self.passing = passing;
    }

    fn build_rows(&mut self, cx: &mut Cx, at: u32, from: u64, to: u64, came: Came) {
        let Some(list) = self.lazy(at) else { return };
        let to = to.min(list.len);
        if from >= to {
            return;
        }
        let mut read = self.read(cx, list.id, from, to - from);
        read.resize((to - from) as usize, Value::Null);
        for (k, value) in read.into_iter().enumerate() {
            let index = from as usize + k;
            let key = self.row_key(cx, at, value, index);
            self.entering =
                self.passes(at, came.edits, index as u64).is_some_and(|was| came.scrolled_in(index as u64, was));
            let row = self.add_row(cx, at, key);
            self.entering = false;
            self.items[at as usize].children.push(row);
        }
    }

    fn edit_rows(&mut self, cx: &mut Cx, at: u32, edit: &RowEdit) {
        let Some(old) = self.lazy(at) else { return };
        let header = self.header_row(at);
        let run = self.main_run(at);
        let segments = edited(old.len, &edit.changes);
        let rows = mem::take(&mut self.items[at as usize].children);
        let mut placed: Vec<(u64, u32)> = Vec::with_capacity(rows.len());
        let mut limbo = Vec::new();
        for row in rows {
            match moved_to(&segments, self.row_index(row)) {
                Some(index) => placed.push((index, row)),
                None => limbo.push(row),
            }
        }
        self.prefix(cx, at);
        if !limbo.is_empty() {
            let span = |(lo, hi): (u64, u64), i: u64| (lo.min(i), hi.max(i + 1));
            let inside = |row: u32| (run.0..run.1).contains(&self.row_index(row));
            let near = placed.iter().filter(|p| inside(p.1)).fold((u64::MAX, 0), |s, p| span(s, p.0));
            let (lo, hi) = if near.0 < near.1 {
                near
            } else {
                limbo.iter().fold((u64::MAX, 0), |s, &r| span(s, self.row_index(r)))
            };
            let added: u64 = segments.iter().filter(|s| !s.0).map(|s| s.2).sum();
            let (lo, hi) = if added <= MATCHED && limbo.iter().any(|&r| self.is_pinned(r)) {
                (0, u64::MAX)
            } else {
                (lo.saturating_sub(NEAR), hi + NEAR)
            };
            let mut budget = MATCHED;
            let mut pos = 0;
            for &(kept, _, len) in &segments {
                let (a, b) = (pos.max(lo), (pos + len).min(hi));
                pos += len;
                if kept || a >= b || budget == 0 {
                    continue;
                }
                let b = b.min(a + budget);
                budget -= b - a;
                let mut read = self.read(cx, edit.list, a, b - a);
                read.resize((b - a) as usize, Value::Null);
                for (k, value) in read.into_iter().enumerate() {
                    let index = a + k as u64;
                    let key = self.row_key(cx, at, value, index as usize);
                    let failure = self.row_failure(cx);
                    let Some(p) = limbo.iter().position(|&r| self.takes_key(r, &key)) else { continue };
                    let row = limbo.swap_remove(p);
                    if let Some(failure) = failure {
                        self.note_row(row, failure);
                    }
                    let scope = self.items[row as usize].scope as usize;
                    self.scopes[scope].clone_from(&self.buffer);
                    placed.push((index, row));
                    self.walk.push((row, true));
                }
            }
        }
        let lost: Vec<u64> = limbo.iter().map(|&row| self.row_index(row)).collect();
        self.replace_rows(at, &edit.changes, &lost, placed.len());
        for (row, was) in limbo.into_iter().zip(lost) {
            if let Some(pin) = self.pinned.iter_mut().find(|p| p.row == row) {
                pin.index = place_of(&segments, was);
            }
            self.remove(row);
        }
        for &(index, row) in &placed {
            let scope = self.items[row as usize].scope as usize;
            if let Some(last) = self.scopes[scope].last_mut()
                && *last != Value::Int(index as i64)
            {
                *last = Value::Int(index as i64);
                self.walk.push((row, true));
            }
        }
        self.keep_header(at, header, &placed);
        placed.sort_unstable_by_key(|p| p.0);
        self.items[at as usize].children = placed.into_iter().map(|p| p.1).collect();
        self.items[at as usize].key =
            Value::LongList(std::rc::Rc::new(LongList { id: old.id, len: edit.len, version: old.version + 1 }));
        self.flag(at, CHILDREN);
    }

    fn drop_header(&mut self, at: u32) {
        let h = self.header(at);
        self.headers.retain(|x| x.0 != at);
        let Some(h) = h else { return };
        let rows = &self.items[at as usize].children;
        if let Some(p) = rows.iter().position(|&r| self.row_index(r) == h) {
            let row = self.items[at as usize].children.remove(p);
            self.remove(row);
            self.flag(at, CHILDREN);
        }
    }

    fn header_row(&self, at: u32) -> Option<u32> {
        let h = self.header(at)?;
        self.items[at as usize].children.iter().copied().find(|&r| self.row_index(r) == h)
    }

    fn keep_header(&mut self, at: u32, row: Option<u32>, placed: &[(u64, u32)]) {
        self.headers.retain(|h| h.0 != at);
        if let Some(&(index, _)) = row.and_then(|row| placed.iter().find(|p| p.1 == row)) {
            self.headers.push((at, Some(index), false));
        }
    }

    pub fn header(&self, at: u32) -> Option<u64> {
        self.headers.iter().find(|h| h.0 == at).and_then(|h| h.1)
    }

    pub fn needs_header(&self, at: u32) -> bool {
        self.items[at as usize].sticks && self.lazy(at).is_some() && !self.headers.iter().any(|h| h.0 == at && h.2)
    }

    fn find_header(&mut self, cx: &mut Cx, at: u32, top: u64) -> Option<(u64, Option<Value>)> {
        let list = self.lazy(at)?;
        let document = cx.document;
        let body = &document.nodes[self.items[at as usize].node as usize].children;
        if top == u64::MAX || list.len == 0 || !self.items[at as usize].sticks {
            return None;
        }
        let top = top.min(list.len - 1);
        let lo = (top + 1).saturating_sub(READ_BACK);
        self.prefix(cx, at);
        let n = self.buffer.len();
        let mut end = top + 1;
        while end > lo {
            let i = end - 1;
            let built = self.items[at as usize].children.iter().copied().find(|&r| self.row_index(r) == i);
            if let Some(row) = built {
                let scope = self.items[row as usize].scope as usize;
                let mut locals = mem::take(&mut self.scopes[scope]);
                let found = sticky_row(cx, body, &mut locals);
                self.scopes[scope] = locals;
                if found {
                    return Some((i, None));
                }
                end = i;
                continue;
            }
            let start = self.items[at as usize]
                .children
                .iter()
                .map(|&r| self.row_index(r) + 1)
                .filter(|&x| x <= i)
                .max()
                .unwrap_or(0)
                .max(lo);
            let mut read = self.read(cx, list.id, start, end - start);
            read.resize((end - start) as usize, Value::Null);
            for (k, value) in read.into_iter().enumerate().rev() {
                self.buffer[n - 2] = value;
                self.buffer[n - 1] = Value::Int((start + k as u64) as i64);
                if sticky_row(cx, body, &mut self.buffer) {
                    return Some((start + k as u64, Some(mem::take(&mut self.buffer[n - 2]))));
                }
            }
            end = start;
        }
        None
    }

    pub fn window(&mut self, cx: &mut Cx, window: &Window, edits: &[RowEdit]) {
        cx.machine.see_page(cx.program, cx.slots);
        self.within(cx, window.item, |items, cx| items.window_within(cx, window, edits));
        self.find_pages(cx);
    }

    fn find_pages(&mut self, cx: &mut Cx) {
        if self.pagers.is_empty() {
            return;
        }
        let mut pagers = mem::take(&mut self.pagers);
        pagers.retain_mut(|pager| {
            if !self.is_built(pager.item, pager.id) {
                return false;
            }
            let chosen = self.value_of(cx.document, pager.item, PropKey::Value).unwrap_or_default();
            let loops = self.loop_of(cx.document, pager.item);
            let list = loops.and_then(|at| self.lazy(at));
            let has_changed = loops.is_some_and(|at| self.items[at as usize].flags != 0);
            if chosen == pager.chosen && list == pager.list && !has_changed {
                return true;
            }
            let page = loops.and_then(|at| match list {
                _ if chosen.is_null() => None,
                Some(_) => self.row_with_key(cx, at, &chosen, &mut { ROWS_READ_FOR_A_KEY }),
                None => self.rows_with_key(at, &chosen).next().map(|row| self.row_index(row)),
            });
            (pager.chosen, pager.list) = (chosen, list);
            if mem::replace(&mut pager.page, page.unwrap_or(0)) != pager.page {
                self.flag(pager.item, PROPS);
            }
            true
        });
        self.pagers = pagers;
    }

    fn loop_of(&self, document: &Document, pager: u32) -> Option<u32> {
        let mut at = pager;
        loop {
            at = *self.children(at).first()?;
            match document.nodes[self.node(at) as usize].kind {
                NodeKind::ForEach => return Some(at),
                kind if kind.is_transparent() => {}
                _ => return None,
            }
        }
    }

    pub fn page_of(&self, pager: u32) -> Option<u64> {
        self.pagers.iter().find(|one| one.item == pager && one.id == self.id(pager)).map(|one| one.page)
    }

    pub fn key_of_page(&mut self, cx: &mut Cx, pager: u32, page: u64) -> Option<Value> {
        let at = self.loop_of(cx.document, pager)?;
        if let Some(&row) = self.children(at).iter().find(|&&row| self.row_index(row) == page) {
            return Some(self.key(row).clone());
        }
        let list = self.lazy(at)?;
        cx.machine.see_page(cx.program, cx.slots);
        self.within(cx, at, |items, cx| {
            let row = items.read(cx, list.id, page, 1).pop()?;
            items.prefix(cx, at);
            Some(items.guess_key(cx, at, row, page as usize))
        })
    }

    fn window_within(&mut self, cx: &mut Cx, window: &Window, edits: &[RowEdit]) {
        let Window { item: at, from, to, keep, pin, top, sticks, scrolls } = *window;
        let pinned = |index: u64| (pin.0..pin.1).contains(&index);
        if self.lazy(at).is_none() {
            return;
        }
        self.passing = scrolls || self.items[at as usize].passed;
        let came = Came { edits, from, to, top, top_was: self.before(at, edits, top).0 };
        let old = self.header(at);
        let mut children = mem::take(&mut self.items[at as usize].children);
        let before = children.len();
        let mut changed = false;
        children.retain(|&row| {
            let index = self.row_index(row);
            let keep = (keep.0..keep.1).contains(&index) || Some(index) == old || pinned(index);
            if !keep {
                self.leave(at, row, &came, window.keep);
                changed = true;
            }
            keep
        });
        let built: Vec<u64> = children.iter().map(|&r| self.row_index(r)).collect();
        self.items[at as usize].children = children;
        self.prefix(cx, at);
        let start = self.fill.len();
        let apart = [(pin.0, pin.1.min(from)), (pin.0.max(to), pin.1)];
        for (from, to) in [apart[0], (from, to), apart[1]] {
            let mut index = from;
            while index < to {
                if built.binary_search(&index).is_ok() {
                    index += 1;
                    continue;
                }
                let mut end = index + 1;
                while end < to && built.binary_search(&end).is_err() {
                    end += 1;
                }
                self.build_rows(cx, at, index, end, came);
                changed = true;
                index = end;
            }
        }
        if from < to {
            let mut indexes: Vec<u64> = self.items[at as usize].children.iter().map(|&r| self.row_index(r)).collect();
            indexes.sort_unstable();
            let mut lo = from;
            while lo > 0 && indexes.binary_search(&(lo - 1)).is_ok() {
                lo -= 1;
            }
            let mut hi = to;
            while indexes.binary_search(&hi).is_ok() {
                hi += 1;
            }
            let mut rows = mem::take(&mut self.items[at as usize].children);
            rows.retain(|&row| {
                let index = self.row_index(row);
                let keep = (lo..hi).contains(&index) || Some(index) == old || pinned(index);
                if !keep {
                    self.leave(at, row, &came, (lo, hi));
                    changed = true;
                }
                keep
            });
            self.items[at as usize].children = rows;
        }
        let found = self.find_header(cx, at, if sticks { top } else { u64::MAX });
        let header = found.as_ref().map(|f| f.0);
        if let Some(h) = old
            && old != header
            && !(keep.0..keep.1).contains(&h)
            && !pinned(h)
            && let Some(p) = self.items[at as usize].children.iter().position(|&r| self.row_index(r) == h)
        {
            let row = self.items[at as usize].children.remove(p);
            let is_known = header.is_none_or(|new| self.passes(at, edits, new).is_some());
            let taken = |was| came.scrolled_out(h, was, keep) && (header.is_some() || came.out_of_reach(was));
            let was = self.passes(at, edits, h);
            self.let_go(row, is_known && was.is_some_and(taken));
            changed = true;
        }
        if let Some((h, Some(value))) = found {
            self.prefix(cx, at);
            let key = self.row_key(cx, at, value, h as usize);
            self.entering = self.passes(at, edits, h).is_some();
            let row = self.add_row(cx, at, key);
            self.entering = false;
            self.items[at as usize].children.push(row);
            changed = true;
        }
        self.headers.retain(|h| h.0 != at);
        self.headers.push((at, header, true));
        if changed || before != self.items[at as usize].children.len() {
            let mut rows = mem::take(&mut self.items[at as usize].children);
            rows.sort_by_key(|&r| self.row_index(r));
            self.items[at as usize].children = rows;
            self.flag(at, CHILDREN);
        }
        self.fill[start..].reverse();
        self.finish(cx);
        self.passing = false;
        if self.is_failing || self.remembers_told {
            self.settle_mistakes(cx);
        }
    }

    fn reconcile(&mut self, cx: &mut Cx, at: u32) {
        let mut shape = self.shape(cx, at);
        if let Some(o) = self.order.as_deref().filter(|o| o.order.at == at) {
            if o.lazy {
                let in_state = matches!((&o.list, &shape), (Value::List(_), Value::List(_)));
                if !in_state && !same_list(&o.list, &shape) {
                    self.unshift(cx);
                    self.drop_order(at);
                }
            } else {
                self.follow_loop(cx, at, &shape);
                if let Some(o) = self.order.as_deref().filter(|o| o.shown && o.order.at == at)
                    && let Value::List(rows) = &shape
                {
                    let mut rows = Vec::clone(rows);
                    o.order.arrange(&mut rows);
                    shape = Value::list(rows);
                }
            }
        }
        if matches!(shape, Value::LongList(_)) {
            self.listed(at);
        }
        let lazy = self.lazy_for(cx, at, &shape);
        if lazy || self.items[at as usize].lazy {
            self.reconcile_lazy(cx, at, shape, lazy);
            return;
        }
        self.eager |= !self.deferring && matches!(shape, Value::List(_)) && self.can_be_lazy(cx, at, &shape);
        let list = self.items_of(cx, shape);
        self.reconcile_with(cx, at, list, 0);
    }

    fn renew(&mut self, at: u32) {
        if self.scrolled && !self.items[at as usize].passed {
            self.replaced.push((at, WHOLE_LIST));
        }
    }

    fn reconcile_lazy(&mut self, cx: &mut Cx, at: u32, shape: Value, lazy: bool) {
        let old = self.lazy(at);
        let new = match &shape {
            Value::LongList(l) if lazy => Some(l.id),
            Value::List(_) if lazy => Some(old.map(|l| l.id).filter(|id| id & OWNED != 0).unwrap_or(OWNED)),
            _ => None,
        };
        if old.map(|l| l.id) != new {
            let children = mem::take(&mut self.items[at as usize].children);
            for row in children {
                self.remove(row);
            }
            self.owned.retain(|o| o.at != at);
            self.headers.retain(|h| h.0 != at);
            self.headings.retain(|h| h.at != at);
            self.items[at as usize].lazy = lazy;
            self.items[at as usize].sticks = cx.plans.nodes[self.items[at as usize].node as usize].sticky;
            self.items[at as usize].key = Value::Null;
            self.flag(at, CHILDREN);
            if !lazy {
                let list = self.items_of(cx, shape);
                self.reconcile_with(cx, at, list, 0);
                return;
            }
            match shape {
                Value::List(rows) => self.own(cx, at, rows),
                shape => self.items[at as usize].key = shape,
            }
            self.renew(at);
            self.prefix(cx, at);
            let start = self.fill.len();
            self.build_rows(cx, at, 0, 1, Came::default());
            self.fill[start..].reverse();
            self.finish(cx);
            return;
        }
        if let Value::List(rows) = shape {
            self.restate(cx, at, rows);
            return;
        }
        let (Some(old), Value::LongList(new)) = (old, shape.clone()) else { return };
        let new = *new;
        if old != new {
            self.items[at as usize].key = shape;
        }
        if old.id == new.id && old.len == new.len {
            self.prefix(cx, at);
            let n = self.buffer.len();
            let renews_keys = self.stops() && cx.plans.nodes[self.items[at as usize].node as usize].key_can_fail;
            for k in 0..self.items[at as usize].children.len() {
                let row = self.items[at as usize].children[k];
                let scope = self.items[row as usize].scope as usize;
                let Items { scopes, buffer, walk, .. } = &mut *self;
                let own = &mut scopes[scope];
                let moved = own.len() != n || own[..n - 2].iter().zip(&buffer[..n - 2]).any(|(a, b)| !same(a, b));
                if moved {
                    let tail: Vec<Value> = own[own.len().saturating_sub(2)..].to_vec();
                    own.clear();
                    own.extend_from_slice(&buffer[..n - 2]);
                    own.extend(tail);
                }
                walk.push((row, moved));
                if renews_keys {
                    self.renew_key(cx, at, row);
                }
            }
            return;
        }
        self.renew(at);
        self.drop_header(at);
        let run = self.main_run(at);
        let (near, far) = mem::take(&mut self.items[at as usize].children)
            .into_iter()
            .partition::<Vec<u32>, _>(|&row| (run.0..run.1).contains(&self.row_index(row)));
        self.items[at as usize].children = near;
        let rows = &self.items[at as usize].children;
        let first = rows.first().map_or(0, |&r| self.row_index(r)).min(new.len.saturating_sub(1));
        let last = rows.last().map_or(0, |&r| self.row_index(r) + 1).min(new.len).max(first + 1).min(new.len);
        let mut list = self.read(cx, new.id, first, last - first);
        list.resize((last - first) as usize, Value::Null);
        self.flag(at, CHILDREN);
        self.reconcile_with(cx, at, list, first as usize);
        for row in far {
            self.keep_far(cx, at, row, new, (first, last));
        }
    }

    fn keep_far(&mut self, cx: &mut Cx, at: u32, row: u32, list: LongList, built: (u64, u64)) {
        let index = self.row_index(row);
        if self.is_pinned(row) && index < list.len && !(built.0..built.1).contains(&index) {
            let value = self.read(cx, list.id, index, 1).pop().unwrap_or_default();
            self.prefix(cx, at);
            let key = self.row_key(cx, at, value, index as usize);
            let failure = self.row_failure(cx);
            if self.takes_key(row, &key) {
                if let Some(failure) = failure {
                    self.note_row(row, failure);
                }
                let scope = self.items[row as usize].scope as usize;
                self.scopes[scope].clone_from(&self.buffer);
                let place = self.items[at as usize].children.partition_point(|&r| self.row_index(r) < index);
                self.items[at as usize].children.insert(place, row);
                self.walk.push((row, true));
                return;
            }
        }
        self.remove(row);
    }

    fn reconcile_with(&mut self, cx: &mut Cx, at: u32, list: Vec<Value>, base: usize) {
        let current = mem::take(&mut self.items[at as usize].children);
        let mut next = mem::take(&mut self.spare);
        next.clear();
        let mut structural = list.len() != current.len();
        let mut in_order = true;
        let mut first: Map<ByNumber<Value>, u32> = hash::map(0);
        let mut duplicates: Map<ByNumber<Value>, Vec<u32>> = hash::map(0);
        self.prefix(cx, at);
        let start = self.fill.len();
        self.matched.clear();
        for (index, item) in list.into_iter().enumerate() {
            let key = ByNumber(self.row_key(cx, at, item, base + index));
            let mut found = None;
            if in_order {
                if index < current.len() && self.takes_key(current[index], &key.0) {
                    found = Some(current[index]);
                } else {
                    in_order = false;
                    for &row in current[index.min(current.len())..].iter().rev() {
                        let own = &self.items[row as usize];
                        let k = if own.refused { refused_key() } else { own.key.clone() };
                        if let Some(later) = first.insert(ByNumber(k.clone()), row) {
                            duplicates.entry(ByNumber(k)).or_default().push(later);
                        }
                    }
                }
            }
            if !in_order {
                found = first.remove(&key);
                if let Some(later) = duplicates.get_mut(&key).and_then(Vec::pop) {
                    first.insert(ByNumber(key.0.clone()), later);
                }
                if let Some(row) = found {
                    self.takes_key(row, &key.0);
                }
            }
            match found {
                Some(row) => {
                    if let Some(failure) = self.row_failure(cx) {
                        self.note_row(row, failure);
                    }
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
                    let row = self.add_row(cx, at, key.0);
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

    fn value(&mut self, cx: &mut Cx, p: Prop, (at, k): (u32, u32), scope: u32, len: usize) -> Value {
        let locals = &self.scopes[scope as usize];
        let value = cx.prop(p, &locals[..len.min(locals.len())]);
        if self.stopped.is_some() {
            self.check_value(cx, (at, k), &value);
        }
        value
    }

    #[inline(never)]
    fn check_value(&mut self, cx: &mut Cx, place: (u32, u32), value: &Value) {
        let is_no_number = matches!(value, Value::Double(number) if number.is_nan());
        if cx.machine.has_stopped() || self.is_failing || is_no_number {
            self.note_value(cx, place, is_no_number);
        }
    }

    fn current_shape(&self, cx: &mut Cx, at: u32) -> Value {
        let plan = cx.plans.nodes[self.items[at as usize].node as usize];
        if plan.shape == NONE {
            return self.shape(cx, at);
        }
        cx.guess(cx.plans.props[(plan.first + plan.shape) as usize], self.outer(at))
    }

    fn refresh_shape(&mut self, cx: &mut Cx, at: u32) {
        let plan = cx.plans.nodes[self.items[at as usize].node as usize];
        self.look_ahead(cx, at, &[]);
        let shape = self.current_shape(cx, at);
        self.ahead = None;
        let k = plan.shape as usize;
        if plan.shape != NONE && matches!(shape, Value::List(_)) && !same(&self.items[at as usize].values[k], &shape) {
            self.items[at as usize].values[k] = shape;
            self.items[at as usize].touched |= 1 << k.min(63);
            self.flag(at, PROPS);
        }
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

    pub fn is_truthy(&self, document: &Document, item: u32, key: PropKey) -> bool {
        self.value_of(document, item, key).is_some_and(|v| v.is_truthy())
    }

    pub fn value_of(&self, document: &Document, item: u32, key: PropKey) -> Option<Value> {
        let it = &self.items[item as usize];
        if it.role == Role::Row {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_downwards_give_the_pieces_that_changes_in_any_order_give() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..3000 {
            let len = below(80);
            let (mut first, mut left) = (0, len);
            let mut changes = Vec::new();
            for _ in 0..below(9) {
                let kept = below(left.min(12) + 1);
                let removed = below((left - kept).min(4) + 1);
                let added = below(4);
                changes.push((first + kept, removed, added));
                first += kept + added;
                left -= kept + removed;
            }
            assert_eq!(edited_downwards(len, &changes).unwrap(), edited_anywhere(len, &changes), "{len} {changes:?}");
        }
        assert_eq!(edited_downwards(10, &[(5, 1, 0), (4, 1, 0)]), None);
        assert_eq!(edited_downwards(10, &[(5, 6, 0)]), None);
    }
}
