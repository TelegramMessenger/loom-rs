use loom_page::{BinaryOp, Builtin, EachOp, Instr, Node, NodeKind, Prop, PropKey, PropValue, Value};

use super::actions::append;
use super::checked::{self, BuiltIn, Condition, Expr, ExprKind, Type, Value as Written, View};
use super::events::{Changes, Labeled};
use super::expressions::number;
use super::made::given;
use super::scope::{Bound, Scope};
use super::views::Layer;
use super::{Result, Writer, later};

const TOGETHER: usize = 64;
const BEFORE_LABEL: i64 = 8;

pub(super) struct Control<'a> {
    pub kind: NodeKind,
    pub props: Vec<Prop>,
    pub changes: Option<Changes<'a>>,
}

struct Options {
    values: Vec<Instr>,
    titles: Vec<Instr>,
}

pub(super) fn written<'a>(view: &'a BuiltIn, name: &str) -> Option<&'a Written> {
    view.given.iter().find(|given| given.name == name).map(|given| &given.value)
}

impl<'a> Writer<'a> {
    pub(super) fn control(
        &mut self,
        kind: NodeKind,
        view: &'a BuiltIn,
        scope: &Scope<'a>,
        has_label: bool,
        props: &mut Vec<Prop>,
    ) -> Result<Option<Changes<'a>>> {
        let (name, key) = match kind {
            NodeKind::Toggle | NodeKind::CheckBox => ("on", PropKey::Value),
            NodeKind::Slider => ("value", PropKey::Value),
            NodeKind::TextField => ("text", PropKey::Text),
            NodeKind::RadioButton => return self.radio(view, scope, has_label, props).map(Some),
            NodeKind::Segments | NodeKind::ComboBox => return self.chooser(view, scope, props).map(Some),
            NodeKind::Hscroll if view.name == "Pager" => return self.pager(view, scope, props),
            _ => return Ok(None),
        };
        let Some(value) = written(view, name) else { return Ok(None) };
        if let Written::Binding(target) = value
            && !has_label
            && let Some(slot) = self.slot_of(target, scope)
        {
            props.push(Prop::new(PropKey::Binding, PropValue::Binding(slot)));
            return Ok(None);
        }
        let (code, mut changes) = self.chosen(value, scope)?;
        changes.label = has_label.then(|| Labeled { is_on: code.clone(), is_choice: false });
        props.push(Prop::new(key, self.settled(code)));
        Ok(Some(changes))
    }

    fn chosen(&mut self, value: &'a Written, scope: &Scope<'a>) -> Result<(Vec<Instr>, Changes<'a>)> {
        match value {
            Written::Expr(value) => Ok((self.code(value, scope)?, Changes { into: None, picked: None, label: None })),
            Written::Binding(target) => {
                let mut code = Vec::new();
                self.emit_target(target, scope, &mut code)?;
                Ok((code, Changes { into: Some((target, scope.clone())), picked: None, label: None }))
            }
        }
    }

    fn radio(
        &mut self,
        view: &'a BuiltIn,
        scope: &Scope<'a>,
        has_label: bool,
        props: &mut Vec<Prop>,
    ) -> Result<Changes<'a>> {
        let (Some(choice), Some(option)) = (written(view, "choice"), given(&view.given, "option")) else {
            return Err(later(view.place, "This radio button"));
        };
        let (mut code, changes) = self.chosen(choice, scope)?;
        let is = self.code(option, scope)?;
        append(&mut code, is);
        code.push(Instr::Binary(BinaryOp::Eq));
        let label = has_label.then(|| Labeled { is_on: code.clone(), is_choice: true });
        props.push(Prop::new(PropKey::Value, self.settled(code)));
        Ok(Changes { picked: Some(self.code(option, &scope.at(scope.count + 1))?), label, ..changes })
    }

    pub(super) fn labeled(
        &mut self,
        view: &'a BuiltIn,
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
        control: Control<'a>,
        label: Vec<i32>,
    ) -> Result<i32> {
        let Control { kind, mut props, changes } = control;
        let own = Layer { modifiers: &view.modifiers, scope: scope.clone() };
        let mut around = Vec::new();
        self.modifiers(kind, std::slice::from_ref(&own), scope, layers, changes.as_ref(), &mut around)?;
        let word = |word: &str| PropValue::Constant(Value::string(word));
        if !around.iter().any(|prop| prop.key == PropKey::OnTap) {
            if let Some(mixed) = given(&view.given, "mixed") {
                return Err(later(mixed.place, "mixed: on a check box with a label that only shows its state"));
            }
            let role = match kind {
                NodeKind::Toggle => "switch",
                NodeKind::CheckBox => "checkBox",
                _ => "radioButton",
            };
            let is_on = props.iter().find(|prop| prop.key == PropKey::Value).map(|prop| prop.value.clone());
            let given = around.extract_if(.., |prop| prop.key == PropKey::AccessibilityRole).next();
            let role = match given.map(|prop| prop.value) {
                None => word(role),
                Some(PropValue::Expr(hidden)) => {
                    let mut code = self.exprs[hidden as usize].code.to_vec();
                    code.extend([Instr::Push(Value::string(role)), Instr::Binary(BinaryOp::Coalesce)]);
                    self.settled(code)
                }
                Some(hidden) => hidden,
            };
            around.push(Prop::new(PropKey::AccessibilityRole, role));
            around.extend(is_on.map(|is_on| Prop::new(PropKey::AccessibilityValue, is_on)));
            props.push(Prop::new(PropKey::AccessibilityRole, word("none")));
        }
        props.extend(around.extract_if(.., |prop| prop.key == PropKey::Tint));
        around.push(Prop::new(PropKey::Spacing, PropValue::Constant(Value::Int(BEFORE_LABEL))));
        let mut children = vec![self.add(Node::new(kind, props, Vec::new()))];
        children.extend(label);
        Ok(self.add(Node::new(NodeKind::Hstack, around, children)))
    }

    fn chooser(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<Changes<'a>> {
        let Some(choice) = written(view, "choice") else { return Err(later(view.place, view.name)) };
        let views = view.block.as_ref().map_or(&[][..], |block| &block.views);
        let Options { values, titles } = self.options(views, scope)?;
        props.push(Prop::new(PropKey::Steps, self.settled(titles)));
        let is_by_number = self.folded(&values).is_some_and(|values| {
            let numbers = values.as_list().map(|values| values.iter().map(Value::as_int));
            numbers.is_some_and(|numbers| numbers.enumerate().all(|(n, value)| value == Some(n as i64)))
        });
        if is_by_number {
            if let Written::Binding(target) = choice
                && let Some(slot) = self.slot_of(target, scope)
            {
                props.push(Prop::new(PropKey::Binding, PropValue::Binding(slot)));
                return Ok(Changes { into: None, picked: None, label: None });
            }
            let (code, changes) = self.chosen(choice, scope)?;
            props.push(Prop::new(PropKey::Value, self.settled(code)));
            return Ok(changes);
        }
        self.by_place(choice, values, scope, props, |this, scope| Ok(this.options(views, scope)?.values))
    }

    fn by_place(
        &mut self,
        choice: &'a Written,
        values: Vec<Instr>,
        scope: &Scope<'a>,
        props: &mut Vec<Prop>,
        again: impl FnOnce(&mut Self, &Scope<'a>) -> Result<Vec<Instr>>,
    ) -> Result<Changes<'a>> {
        let (chosen, changes) = self.chosen(choice, scope)?;
        let mut code = values;
        append(&mut code, chosen);
        code.push(Instr::Call(Builtin::IndexOf, 2));
        props.push(Prop::new(PropKey::Value, self.settled(code)));
        let mut picked = again(self, &scope.at(scope.count + 1))?;
        picked.extend([Instr::Local(scope.count), Instr::Index]);
        Ok(Changes { picked: Some(picked), ..changes })
    }

    fn options(&mut self, views: &'a [View], scope: &Scope<'a>) -> Result<Options> {
        let mut all = Options { values: Vec::new(), titles: Vec::new() };
        let mut together = Options { values: Vec::new(), titles: Vec::new() };
        let mut count = 0;
        let mut scope = scope.clone();
        for view in views {
            let more = match view {
                View::BuiltIn(option) if option.name == "Option" => {
                    let Some(value) = given(&option.given, "value") else { continue };
                    let value = self.code(value, &scope)?;
                    append(&mut together.values, value);
                    let title = self.title_of(option, &scope)?;
                    append(&mut together.titles, title);
                    count += 1;
                    if usize::from(count) == TOGETHER {
                        all.gather(&mut together, &mut count);
                    }
                    continue;
                }
                View::Let(one) => {
                    scope.bind(one.local, Bound::Given(&one.value, scope.clone()));
                    continue;
                }
                View::For { each, .. } => self.options_of_each(each, &scope)?,
                View::If(branch) => {
                    let mut tests = Vec::new();
                    for condition in &branch.conditions {
                        let Condition::Is(is) = condition else {
                            return Err(later(branch.place, "Options behind an if let"));
                        };
                        tests.push(self.code(is, &scope)?);
                    }
                    let test = self.all(tests)?;
                    let then = self.options(&branch.then, &scope)?;
                    let otherwise = self.options(&branch.otherwise, &scope)?;
                    Options {
                        values: self.one_of(test.clone(), then.values, otherwise.values)?,
                        titles: self.one_of(test, then.titles, otherwise.titles)?,
                    }
                }
                View::BuiltIn(BuiltIn { place, .. }) => return Err(later(*place, "This among options")),
                View::Component(used) => return Err(later(used.place, "A component among options")),
                _ => return Err(later(self.at, "This among options")),
            };
            all.gather(&mut together, &mut count);
            all.join(more);
        }
        all.gather(&mut together, &mut count);
        if all.values.is_empty() {
            all.join(Options { values: vec![Instr::MakeList(0)], titles: vec![Instr::MakeList(0)] });
        }
        Ok(all)
    }

    pub(super) fn one_of(
        &mut self,
        mut test: Vec<Instr>,
        then: Vec<Instr>,
        otherwise: Vec<Instr>,
    ) -> Result<Vec<Instr>> {
        let put = |part: Vec<Instr>| {
            |_: &mut Self, code: &mut Vec<Instr>| {
                append(code, part);
                Ok(())
            }
        };
        self.choose(0, &mut test, put(then), put(otherwise))?;
        Ok(test)
    }

    fn options_of_each(&mut self, each: &'a checked::For<View>, scope: &Scope<'a>) -> Result<Options> {
        let base = scope.count;
        let mut inside = scope.at(base + EachOp::Map.frame() as i32);
        inside.bind(each.item, Bound::Local(base));
        if let Some(index) = each.index {
            inside.bind(index, Bound::Local(base + 1));
        }
        let [View::BuiltIn(option)] = &each.body[..] else {
            return Err(later(each.place, "A for with more than one option in it"));
        };
        let Some(value) = given(&option.given, "value").filter(|_| option.name == "Option") else {
            return Err(later(option.place, "This among options"));
        };
        let value = self.expression(value, &inside)?;
        let title = self.title_of(option, &inside)?;
        let title = self.kept(title);
        let list = self.code(&each.list, scope)?;
        let over = |body: i32| {
            let mut code = list.clone();
            code.push(Instr::Each(EachOp::Map, body, base as u8));
            code
        };
        Ok(Options { values: over(value), titles: over(title) })
    }

    fn title_of(&mut self, option: &'a BuiltIn, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let views = option.block.as_ref().map_or(&[][..], |block| &block.views);
        match views {
            [View::BuiltIn(text)] if text.name == "Text" && text.modifiers.is_empty() => {
                match given(&text.given, "text") {
                    Some(title) => self.code(title, scope),
                    None => Err(later(text.place, "An option with several styles")),
                }
            }
            _ => Err(later(option.place, "An option that isn't one plain text")),
        }
    }

    fn pager(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<Option<Changes<'a>>> {
        let Some(page) = written(view, "page") else { return Err(later(view.place, "This Pager")) };
        props.push(Prop::new(PropKey::Pager, PropValue::Constant(Value::Bool(true))));
        let views = view.block.as_ref().map_or(&[][..], |block| &block.views);
        let keyed = match views {
            [View::For { each, .. }] => Some(each),
            _ if views.iter().all(|view| matches!(view, View::BuiltIn(_) | View::Component(_))) => None,
            _ => return Err(later(view.place, "A Pager with these pages")),
        };
        if let Some(each) = keyed {
            let values = self.keys_of(each, scope)?;
            return self.by_place(page, values, scope, props, |this, scope| this.keys_of(each, scope)).map(Some);
        }
        let ty = match page {
            Written::Expr(page) => &page.ty,
            Written::Binding(target) if target.steps.is_empty() => &self.page.local(target.local).ty,
            Written::Binding(_) => &Type::Int,
        };
        if *ty.unwrapped() != Type::Int {
            return Err(later(view.place, "A Pager whose pages have names"));
        }
        let is_heard =
            view.modifiers.iter().any(|modifier| matches!(modifier, checked::Modifier::On { name: "onChange", .. }));
        if let Written::Binding(target) = page
            && !is_heard
            && let Some(slot) = self.slot_of(target, scope)
        {
            props.push(Prop::new(PropKey::Binding, PropValue::Binding(slot)));
            return Ok(None);
        }
        let (code, changes) = self.chosen(page, scope)?;
        props.push(Prop::new(PropKey::Value, self.settled(code)));
        Ok(Some(changes))
    }

    fn keys_of(&mut self, each: &'a checked::For<View>, scope: &Scope<'a>) -> Result<Vec<Instr>> {
        let mut code = self.code(&each.list, scope)?;
        let Some(key) = &each.key else { return Ok(code) };
        let base = scope.count;
        let mut inside = scope.at(base + EachOp::Map.frame() as i32);
        inside.bind(each.item, Bound::Local(base));
        if let Some(index) = each.index {
            inside.bind(index, Bound::Local(base + 1));
        }
        let key = self.expression(key, &inside)?;
        code.push(Instr::Each(EachOp::Map, key, base as u8));
        Ok(code)
    }

    pub(super) fn columns(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let Some(columns) = given(&view.given, "columns") else { return Ok(()) };
        let (written, inside) = self.resolved(columns, scope);
        match &written.kind {
            ExprKind::Make { choice: Some("fit"), given: fit } => {
                if let Some(width) = given(fit, "width") {
                    props.push(Prop::new(PropKey::MinCellWidth, self.value(width, &inside)?));
                }
                return Ok(());
            }
            ExprKind::List(columns) => {
                let is_equal = |column: &Expr| {
                    let (column, _) = self.resolved(column, &inside);
                    matches!(column.kind, ExprKind::Make { choice: Some("fill"), .. })
                };
                if !columns.iter().all(is_equal) {
                    return Err(later(written.place, "Columns of different widths"));
                }
                let count = PropValue::Constant(number(columns.len() as f64));
                props.push(Prop::new(PropKey::Columns, count));
                return Ok(());
            }
            _ if *written.ty.unwrapped() != Type::Int => {
                return Err(later(columns.place, "Columns that are worked out"));
            }
            _ => {}
        }
        props.push(Prop::new(PropKey::Columns, self.value(columns, scope)?));
        Ok(())
    }

    pub(super) fn path(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let Some(data) = given(&view.given, "data") else { return Err(later(view.place, "This Path")) };
        let mut data = self.code(data, scope)?;
        if let Some(size) = given(&view.given, "box") {
            let mut edges = vec![Instr::Push(Value::string("M0 0M"))];
            for (name, before) in [("width", ""), ("height", " ")] {
                if !before.is_empty() {
                    edges.push(Instr::Push(Value::string(before)));
                }
                let mut side = self.code(size, scope)?;
                side.push(Instr::Field(name.into()));
                append(&mut edges, side);
            }
            append(&mut data, edges);
            data.push(Instr::Concat(5));
        }
        props.push(Prop::new(PropKey::PathData, self.settled(data)));
        if let Some(holes) = given(&view.given, "holes") {
            let test = self.code(holes, scope)?;
            let rule = |name: &str| vec![Instr::Push(Value::string(name))];
            let rule = self.one_of(test, rule("evenOdd"), rule("nonZero"))?;
            props.push(Prop::new(PropKey::FillRule, self.settled(rule)));
        }
        Ok(())
    }
}

impl Options {
    fn gather(&mut self, together: &mut Options, count: &mut u16) {
        if *count == 0 {
            return;
        }
        together.values.push(Instr::MakeList(*count));
        together.titles.push(Instr::MakeList(*count));
        *count = 0;
        self.join(Options {
            values: std::mem::take(&mut together.values),
            titles: std::mem::take(&mut together.titles),
        });
    }

    fn join(&mut self, more: Options) {
        for (all, more) in [(&mut self.values, more.values), (&mut self.titles, more.titles)] {
            let is_first = all.is_empty();
            append(all, more);
            if !is_first {
                all.push(Instr::Binary(BinaryOp::Add));
            }
        }
    }
}
