mod comments;
mod doc;
mod expressions;

use super::place::Place;
use super::syntax::*;
use comments::{Around, Comments};
use doc::{Doc, group, separated, text};

pub fn print(file: &File) -> String {
    let first = file.imports.first().map(|import| import.place);
    let first = first.or_else(|| file.declarations.first().map(Declaration::place));
    let mut printer = Printer { comments: Comments::new(file, first) };
    let mut lines = Lines { is_spaced: true, ..Lines::default() };
    for import in &file.imports {
        printer.item(
            &mut lines,
            import,
            |import| import.place,
            false,
            |_, import| {
                let alias = import.alias.as_ref().map(|name| format!("{} from ", name.text)).unwrap_or_default();
                text(format!("import {alias}{}", expressions::quoted(&import.path)))
            },
        );
    }
    lines.has_gap = true;
    let mut kind = None;
    for declaration in &file.declarations {
        let now = Some(std::mem::discriminant(declaration));
        let is_apart = kind != now || matches!(declaration, Declaration::Component(_) | Declaration::Layout(_));
        kind = now;
        printer.item(&mut lines, declaration, Declaration::place, is_apart, Printer::declaration);
    }
    lines.all.extend(printer.comments.take(0..u32::MAX, |_| true).into_iter().map(|comment| text(&comment.text)));
    let mut all = Vec::with_capacity(lines.all.len() * 2);
    for (i, line) in lines.all.into_iter().enumerate() {
        if i > 0 {
            all.push(Doc::Soft(""));
        }
        all.push(line);
    }
    Doc::All(all).write()
}

struct Printer<'a> {
    comments: Comments<'a>,
}

#[derive(Default)]
struct Lines {
    of: Place,
    first: Option<u32>,
    opening: String,
    all: Vec<Doc>,
    has_comments: bool,
    has_gap: bool,
    is_spaced: bool,
}

impl Lines {
    fn new(of: Place) -> Lines {
        Lines { of, ..Lines::default() }
    }

    fn gap(&mut self) {
        if !self.all.is_empty() && !matches!(self.all.last(), Some(Doc::Text(text)) if text.is_empty()) {
            self.all.push(text(""));
        }
    }

    fn block(self) -> Doc {
        Doc::Block { opening: self.opening, lines: self.all }
    }

    fn short_block(mut self, names: &str) -> Doc {
        let is_short = !self.has_comments && self.all.len() <= 1 && !self.all.iter().any(Doc::has_block);
        if !is_short {
            self.opening.insert_str(0, names);
            return self.block();
        }
        match self.all.pop() {
            Some(line) => group(vec![
                text(format!("{{{names}")),
                Doc::Nest(vec![Doc::Soft(" "), line]),
                Doc::Soft(" "),
                text("}"),
            ]),
            None => text(format!("{{{names} }}")),
        }
    }
}

impl<'a> Printer<'a> {
    fn item<T>(
        &mut self,
        lines: &mut Lines,
        item: &'a T,
        place: impl Fn(&T) -> Place,
        is_apart: bool,
        write: impl FnOnce(&mut Self, &'a T) -> Doc,
    ) {
        let place = place(item);
        let Around { mut above, before, after, .. } = self.comments.around(place);
        let doc = write(self, item);
        let inside = self.comments.take(place.start..place.end, |_| true);
        above.extend(inside.into_iter().map(|comment| Doc::Tail(comment.text.clone())));
        let is_large = doc.has_block();
        if is_apart || lines.has_gap || is_large && lines.is_spaced {
            lines.gap();
        }
        lines.has_gap = is_large;
        lines.has_comments |= !above.is_empty() || !after.is_empty();
        lines.all.append(&mut above);
        lines.all.push(noted(before, doc, after));
        if (lines.of.start..lines.of.end).contains(&place.start) {
            lines.first = Some(lines.first.map_or(place.start, |first| first.min(place.start)));
        }
    }

    fn rest(&mut self, lines: &mut Lines) {
        let first = lines.first.unwrap_or(lines.of.end);
        let mut top = Vec::new();
        let end = lines.of.end;
        let is_inside = |comment: &Comment| comment.stands != Stands::After || comment.beside.end < end;
        for comment in self.comments.take(lines.of.start..end, is_inside) {
            lines.has_comments = true;
            if comment.place.start >= first {
                lines.all.push(text(&comment.text));
            } else if comment.stands == Stands::After && !lines.opening.contains("//") {
                lines.opening += &format!(" {}", comment.text);
            } else {
                top.push(text(&comment.text));
            }
        }
        lines.all.splice(0..0, top);
    }

    fn lines<T>(
        &mut self,
        all: &'a [T],
        place: fn(&T) -> Place,
        write: fn(&mut Self, &'a T) -> Doc,
        of: Place,
    ) -> Lines {
        let mut lines = Lines::new(of);
        for item in all {
            self.item(&mut lines, item, place, false, write);
            lines.has_gap = false;
        }
        self.rest(&mut lines);
        lines
    }

    fn list<'b, T>(
        &mut self,
        brackets: [&str; 2],
        space: &'static str,
        all: &'b [T],
        place: impl Fn(&T) -> Place,
        gap: (u32, u32),
        mut write: impl FnMut(&mut Self, &'b T) -> Doc,
    ) -> Doc {
        let [open, close] = brackets;
        let (Some(first), Some(last)) = (all.first().map(&place), all.last().map(&place)) else {
            return text(format!("{open}{close}"));
        };
        if !self.comments.has(gap.0..gap.1, |_| true) {
            return separated(open, close, space, all.iter().map(|item| write(self, item)).collect());
        }
        let head = self.comments.take(gap.0..first.start, |comment| comment.stands == Stands::After);
        let mut opening = Around::default();
        opening.trail(head);
        let mut inner: Vec<Doc> =
            Some(opening.after).filter(|after| !after.is_empty()).map(Doc::Tail).into_iter().collect();
        inner.extend(opening.above.into_iter().flat_map(|line| [Doc::Soft(space), line]));
        for (i, item) in all.iter().enumerate() {
            let around = self.comments.around(place(item));
            inner.push(Doc::Soft(if i > 0 { " " } else { space }));
            inner.push(noted_above(around, write(self, item), if i + 1 < all.len() { "," } else { "" }));
        }
        let is_last = |comment: &Comment| comment.stands != Stands::After && comment.place.start >= last.end;
        for comment in self.comments.take(last.end..gap.1, is_last) {
            inner.extend([Doc::Soft(space), Doc::Tail(comment.text.clone())]);
        }
        group(vec![text(open), Doc::Nest(inner), Doc::Soft(space), text(close)])
    }

    fn declaration(&mut self, declaration: &'a Declaration) -> Doc {
        match declaration {
            Declaration::Record(record) => {
                let gap = (record.name.place.end, record.place.end);
                let fields = self.list(
                    ["{", "}"],
                    " ",
                    &record.fields,
                    |field| field.place,
                    gap,
                    |printer, field| {
                        let mut all = vec![text(format!("{}: {}", field.name.text, type_name(&field.ty)))];
                        printer.default(&mut all, field.default.as_ref());
                        Doc::All(all)
                    },
                );
                Doc::All(vec![text(format!("type {} ", record.name.text)), fields])
            }
            Declaration::Enum(one) => {
                let gap = (one.name.place.end, one.place.end);
                let cases = self.list(
                    ["{", "}"],
                    " ",
                    &one.cases,
                    |case| case.place,
                    gap,
                    |_, case| {
                        let holds = case.holds.as_ref().map(|ty| format!("({})", type_name(ty))).unwrap_or_default();
                        text(format!("{}{holds}", case.name.text))
                    },
                );
                Doc::All(vec![text(format!("enum {} ", one.name.text)), cases])
            }
            Declaration::Constant(constant) => self.constant("let", constant),
            Declaration::Function(function) => self.function(function),
            Declaration::Component(component) => {
                let mut all = vec![text(format!("component {}", component.name.text))];
                if !component.parameters.is_empty() {
                    let gap =
                        (component.name.place.end, body_start(&component.members, &component.views, component.place));
                    all.push(self.parameters(&component.parameters, gap));
                }
                all.push(text(" "));
                all.push(self.members_and_views(&component.members, &component.views, component.place));
                Doc::All(all)
            }
            Declaration::Layout(layout) => self.layout(layout),
            Declaration::Look(look) => {
                let name = look.name.as_ref().map(|name| format!(".{}", name.text)).unwrap_or_default();
                let after = look.name.as_ref().unwrap_or(&look.of).place.end;
                let gap = (after, body_start(&look.members, &look.views, look.place));
                Doc::All(vec![
                    text(format!("look {}{name}", look.of.text)),
                    self.parameters(&look.parameters, gap),
                    text(" "),
                    self.members_and_views(&look.members, &look.views, look.place),
                ])
            }
            Declaration::Environment(one) => Doc::All(vec![
                text(format!("environment {}: {} = ", one.name.text, type_name(&one.ty))),
                self.expr(&one.value),
            ]),
            Declaration::Extern(external) => self.external(external),
            Declaration::Test(test) => {
                let body = self.statements(&test.body, test.place).block();
                Doc::All(vec![text(format!("test {} ", expressions::quoted(&test.name))), body])
            }
        }
    }

    fn default(&mut self, all: &mut Vec<Doc>, default: Option<&'a Expr>) {
        if let Some(value) = default {
            all.push(text(" = "));
            all.push(self.expr(value));
        }
    }

    fn constant(&mut self, word: &str, constant: &'a Constant) -> Doc {
        let ty = constant.ty.as_ref().map(|ty| format!(": {}", type_name(ty))).unwrap_or_default();
        Doc::All(vec![text(format!("{word} {}{ty} = ", constant.name.text)), self.expr(&constant.value)])
    }

    fn parameters(&mut self, parameters: &'a [Parameter], gap: (u32, u32)) -> Doc {
        self.list(
            ["(", ")"],
            "",
            parameters,
            |parameter| parameter.place,
            gap,
            |printer, parameter| {
                let sign = if parameter.binding { "$" } else { "" };
                let mut all = vec![text(format!("{sign}{}: {}", parameter.name.text, type_name(&parameter.ty)))];
                printer.default(&mut all, parameter.default.as_ref());
                Doc::All(all)
            },
        )
    }

    fn function(&mut self, function: &'a Function) -> Doc {
        let public = if function.public { "public " } else { "" };
        let waits = if function.waits { "async " } else { "" };
        let generics = match function.generics.as_slice() {
            [] => String::new(),
            all => format!("<{}>", names(all)),
        };
        let result = function.result.as_ref().map(|ty| format!(" -> {}", type_name(ty))).unwrap_or_default();
        let body = match (&function.result, &function.body) {
            (Some(result), _) => result.place.start,
            (None, FunctionBody::Value(value)) => value.place.start,
            (None, FunctionBody::Actions(body)) => first_of(body, Statement::place, function.place),
        };
        let gap = (function.generics.last().unwrap_or(&function.name).place.end, body);
        let mut all = vec![
            text(format!("{public}{waits}func {}{generics}", function.name.text)),
            self.parameters(&function.parameters, gap),
            text(result),
        ];
        match &function.body {
            FunctionBody::Value(value) => {
                let from = function.result.as_ref().map_or(gap.0, |result| result.place.end);
                let around = self.comments.between(from, value.place.start);
                let value = self.expr(value);
                if value.has_block() && around.is_empty() {
                    all.extend([text(" = "), value]);
                } else {
                    all.push(text(" ="));
                    all.push(group(vec![Doc::Nest(under(around, " ", "", value))]));
                }
            }
            FunctionBody::Actions(body) => {
                all.push(text(" "));
                all.push(self.statements(body, function.place).short_block(""));
            }
        }
        Doc::All(all)
    }

    fn members_and_views(&mut self, members: &'a [Member], views: &'a [View], place: Place) -> Doc {
        let mut lines = Lines { is_spaced: true, ..Lines::new(place) };
        for member in members {
            self.item(&mut lines, member, Member::place, false, Printer::member);
        }
        lines.is_spaced = false;
        for (i, view) in views.iter().enumerate() {
            let is_first = i == 0 && !members.is_empty();
            lines.has_gap = false;
            self.item(&mut lines, view, View::place, is_first, Printer::view);
        }
        self.rest(&mut lines);
        lines.block()
    }

    fn member(&mut self, member: &'a Member) -> Doc {
        match member {
            Member::State(state) => {
                let kept = if state.kept { "kept " } else { "" };
                let ty = state.ty.as_ref().map(|ty| format!(": {}", type_name(ty))).unwrap_or_default();
                let mut all = vec![text(format!("{kept}state {}{ty} = ", state.name.text))];
                let first = self.expr(&state.first);
                all.extend(if state.once { vec![text("once("), first, text(")")] } else { vec![first] });
                if let Some(source) = &state.source {
                    all.push(text(" from "));
                    all.push(self.expr(source));
                }
                Doc::All(all)
            }
            Member::Let(constant) => self.constant("let", constant),
            Member::Driven(driven) => {
                Doc::All(vec![text(format!("driven {} = ", driven.name.text)), self.expr(&driven.value)])
            }
            Member::Event(event) => {
                let gap = (event.name.place.end, event.place.end);
                Doc::All(vec![text(format!("event {}", event.name.text)), self.parameters(&event.parameters, gap)])
            }
            Member::On(handler) => self.handler(handler),
            Member::Function(function) => self.function(function),
            Member::Extern(external) => self.external(external),
        }
    }

    fn handler(&mut self, handler: &'a Handler) -> Doc {
        let word = match handler.overlap {
            Overlap::Together => "on",
            Overlap::Exclusive => "exclusive on",
            Overlap::Latest => "latest on",
        };
        let mut given: &[Name] = &[];
        let mut all = vec![match &handler.hears {
            Hears::Start => text(format!("{word} start() ")),
            Hears::Stop => text(format!("{word} stop() ")),
            Hears::Event { name, names: all } => text(format!("{word} {}({}) ", name.text, names(all))),
            Hears::Change { of, names } => {
                given = names.as_ref().map_or(&[], |names| names);
                Doc::All(vec![text(format!("{word} change(of: ")), self.expr(of), text(") ")])
            }
        }];
        all.push(self.statements(&handler.body, handler.place).short_block(&block_names(given)));
        Doc::All(all)
    }

    fn layout(&mut self, layout: &'a Layout) -> Doc {
        let mut head = vec![text(format!("layout {}", layout.name.text))];
        if !layout.parameters.is_empty() {
            let slots = first_of(&layout.slots, |slot| slot.place, layout.place);
            let body = first_of(&layout.lets, |constant| constant.place, layout.place).min(slots);
            head.push(self.parameters(&layout.parameters, (layout.name.place.end, body.min(layout.size.place.start))));
        }
        head.push(text(" "));
        let mut lines = Lines::new(layout.place);
        for slot in &layout.slots {
            self.item(&mut lines, slot, |slot| slot.place, false, |_, slot| text(format!("slot {}", slot.name.text)));
        }
        for constant in &layout.lets {
            self.item(&mut lines, constant, |c| c.place, false, |printer, c| printer.constant("let", c));
        }
        self.item(
            &mut lines,
            &layout.size,
            |size| size.place,
            true,
            |printer, size| {
                let mut inner = Lines::new(size.place);
                for constant in &size.lets {
                    printer.item(&mut inner, constant, |c| c.place, false, |printer, c| printer.constant("let", c));
                    inner.has_gap = false;
                }
                let from = size.lets.last().map_or(size.given.place.end + 1, |constant| constant.place.end);
                let around = printer.comments.between(from, size.result.place.start);
                inner.opening = around.after;
                inner.all.extend(around.above);
                inner.all.extend(
                    Some(around.before).filter(|before| !before.is_empty()).map(|before| text(before.trim_end())),
                );
                printer.item(
                    &mut inner,
                    &size.result,
                    |result| result.place,
                    false,
                    |printer, result| Doc::All(vec![text("return "), printer.expr(result)]),
                );
                printer.rest(&mut inner);
                Doc::All(vec![text(format!("size({}) ", size.given.text)), inner.block()])
            },
        );
        self.item(
            &mut lines,
            &layout.placing,
            |placing| placing.place,
            true,
            |printer, placing| {
                let body = printer.statements(&placing.body, placing.place).block();
                Doc::All(vec![text(format!("place({}) ", placing.given.text)), body])
            },
        );
        self.rest(&mut lines);
        head.push(lines.block());
        Doc::All(head)
    }

    fn external(&mut self, external: &'a Extern) -> Doc {
        match external {
            Extern::Item(item) => Doc::All(vec![text("extern "), self.external_item(item)]),
            Extern::Library { name, items, place } => {
                let lines = self.lines(items, ExternItem::place, Printer::external_item, *place);
                Doc::All(vec![text(format!("extern library {} ", name.text)), lines.block()])
            }
        }
    }

    fn external_item(&mut self, item: &'a ExternItem) -> Doc {
        match item {
            ExternItem::Code { kind, name, parameters, result, place } => {
                let gap = (name.place.end, result.as_ref().map_or(place.end, |result| result.place.start));
                let result = result.as_ref().map(|ty| format!(" -> {}", type_name(ty))).unwrap_or_default();
                Doc::All(vec![
                    text(format!("{} {}", kind.word(), name.text)),
                    self.parameters(parameters, gap),
                    text(result),
                ])
            }
            ExternItem::Names { kind, names, place } => {
                let first = names.first().map_or(place.start, |name| name.place.start);
                let head = self.comments.between(place.start, first);
                let mut inner = Vec::new();
                for (i, name) in names.iter().enumerate() {
                    let around = self.comments.around(name.place);
                    let written = noted_above(around, text(&name.text), if i + 1 < names.len() { "," } else { "" });
                    inner.extend([Doc::Soft(" "), written]);
                }
                if !head.is_empty() && !inner.is_empty() {
                    let written = inner.remove(1);
                    inner.splice(0..1, under(head, " ", "", written));
                } else if let Some(space) = inner.first_mut() {
                    *space = text(" ");
                }
                group(vec![text(kind.word()), Doc::Nest(inner)])
            }
        }
    }

    fn views(&mut self, views: &'a [View], of: Place) -> Lines {
        self.lines(views, View::place, Printer::view, of)
    }

    fn statements(&mut self, statements: &'a [Statement], of: Place) -> Lines {
        self.lines(statements, Statement::place, Printer::statement, of)
    }

    fn view(&mut self, view: &'a View) -> Doc {
        match view {
            View::Call(call) => self.view_call(call),
            View::If(branch) => self.branch(branch, branch.place, Printer::views, |view| match view {
                View::If(inner) => Some(inner),
                _ => None,
            }),
            View::For(each) => {
                let end = each.modifiers.first().map_or(each.place.end, |modifier| modifier.place.start);
                let of = Place { end, ..each.place };
                let doc = self.each(each, of, Printer::views);
                Doc::All(vec![doc, self.modifiers(&each.modifiers, of)])
            }
            View::Switch(switch) => self.switch(switch, Printer::views),
            View::Let(constant) => self.constant("let", constant),
            View::Slot(slot) => {
                let mut all = vec![text(format!("slot {}", slot.name.text))];
                if !slot.arguments.is_empty() {
                    let gap = (slot.name.place.end, slot.block.as_ref().map_or(slot.place.end, |b| b.place.start));
                    all.push(self.arguments(&slot.arguments, gap));
                }
                if let Some(block) = &slot.block {
                    all.push(text(" "));
                    all.push(self.block(block));
                }
                Doc::All(all)
            }
            View::Fill(fill) => {
                let block = self.block(&fill.block);
                Doc::All(vec![text(format!("{}: ", fill.name.text)), block])
            }
            View::Content(_) => text("content"),
        }
    }

    fn view_call(&mut self, call: &'a ViewCall) -> Doc {
        let library = call.library.as_ref().map(|name| format!("{}.", name.text)).unwrap_or_default();
        let needs_brackets = call.block.is_none() || call.name.text == "content";
        let mut all = vec![text(format!("{library}{}", call.name.text))];
        let end = call.modifiers.first().map_or(call.place.end, |modifier| modifier.place.start);
        if needs_brackets || !call.arguments.is_empty() {
            let gap = (call.name.place.end, call.block.as_ref().map_or(end, |block| block.place.start));
            all.push(self.arguments(&call.arguments, gap));
        }
        if let Some(block) = &call.block {
            all.push(text(" "));
            all.push(self.block(block));
        }
        all.push(self.modifiers(&call.modifiers, Place { end, ..call.place }));
        Doc::All(all)
    }

    fn modifiers(&mut self, modifiers: &'a [Modifier], of: Place) -> Doc {
        if modifiers.is_empty() {
            return text("");
        }
        let mut head = Around::default();
        head.trail(self.comments.take(of.start..of.end, |comment| comment.stands == Stands::After));
        let mut is_broken = !head.is_empty();
        let mut all: Vec<Doc> = Vec::with_capacity(modifiers.len());
        for modifier in modifiers {
            let mut around = self.comments.around(modifier.place);
            around.above.splice(0..0, head.above.drain(..));
            is_broken |= !around.above.is_empty() || all.last().is_some_and(Doc::has_block);
            all.push(noted_above(around, self.modifier(modifier), ""));
        }
        Doc::All(vec![text(head.after), Doc::Chain { all, is_broken }])
    }

    fn modifier(&mut self, modifier: &'a Modifier) -> Doc {
        let mut all = vec![text(format!(".{}", modifier.name.text))];
        if modifier.block.is_none() || !modifier.arguments.is_empty() {
            let end = modifier.block.as_ref().map_or(modifier.place.end, |block| block.place.start);
            all.push(self.arguments(&modifier.arguments, (modifier.name.place.end, end)));
        }
        if let Some(block) = &modifier.block {
            all.push(text(" "));
            all.push(self.block(block));
        }
        Doc::All(all)
    }

    fn block(&mut self, block: &'a Block) -> Doc {
        let lines = match &block.body {
            BlockBody::Views(views) => self.views(views, block.place),
            BlockBody::Actions(statements) => self.statements(statements, block.place),
        };
        lines.short_block(&block_names(&block.names))
    }

    fn branch<T>(
        &mut self,
        branch: &'a If<T>,
        of: Place,
        body: fn(&mut Self, &'a [T], Place) -> Lines,
        inner: fn(&'a T) -> Option<&'a If<T>>,
    ) -> Doc {
        let mut all = vec![text("if "), self.conditions(&branch.conditions), text(" ")];
        let end = branch.otherwise.as_ref().map_or(of.end, |otherwise| otherwise.place.start.max(of.start));
        let then = body(self, &branch.then, Place { end, ..of });
        let Some(otherwise) = &branch.otherwise else {
            all.push(then.short_block(""));
            return Doc::All(all);
        };
        all.push(then.block());
        all.push(text(" else "));
        let chained = match otherwise.body.as_slice() {
            [one] => inner(one),
            _ => None,
        };
        all.push(match chained {
            Some(chained) => self.branch(chained, otherwise.place, body, inner),
            None => body(self, &otherwise.body, otherwise.place).block(),
        });
        Doc::All(all)
    }

    fn conditions(&mut self, conditions: &'a [Condition]) -> Doc {
        let is_alone = conditions.len() == 1;
        let mut all = Vec::with_capacity(conditions.len());
        let mut last = None;
        for condition in conditions {
            let place = match condition {
                Condition::Is(value) => value.place,
                Condition::Has { name, value } => name.place.to(value.as_ref().map_or(name.place, |value| value.place)),
            };
            let around = last.map(|end| self.comments.between(end, place.start));
            last = Some(place.end);
            let doc = match condition {
                Condition::Is(value) => self.part(value, is_alone),
                Condition::Has { name, value: None } => text(format!("let {}", name.text)),
                Condition::Has { name, value: Some(value) } => {
                    Doc::All(vec![text(format!("let {} = ", name.text)), self.value_of_let(value)])
                }
            };
            all.push(match around {
                Some(around) => Doc::Nest(under(around, " ", "&& ", doc)),
                None => doc,
            });
        }
        if is_alone { Doc::All(all) } else { group(all) }
    }

    fn each<T>(&mut self, each: &'a For<T>, of: Place, body: fn(&mut Self, &'a [T], Place) -> Lines) -> Doc {
        let index = each.index.as_ref().map(|name| format!(", {}", name.text)).unwrap_or_default();
        let mut all = vec![text(format!("for {}{index} in ", each.item.text)), self.expr(&each.list)];
        if let Some(key) = &each.key {
            all.push(text(" key "));
            all.push(self.expr(key));
        }
        all.push(text(" "));
        all.push(body(self, &each.body, of).block());
        Doc::All(all)
    }

    fn switch<T>(&mut self, switch: &'a Switch<Vec<T>>, body: fn(&mut Self, &'a [T], Place) -> Lines) -> Doc {
        self.cases(switch, |printer, all: &'a Vec<T>, of| {
            let mut lines = body(printer, all, of);
            if lines.all.len() == 1 && !lines.has_comments {
                return Doc::Nest(vec![Doc::Soft(" "), lines.all.remove(0)]);
            }
            let mut inner = vec![Doc::Tail(lines.opening)];
            inner.extend(lines.all.into_iter().flat_map(|line| [Doc::Soft(""), line]));
            Doc::Nest(inner)
        })
    }

    fn cases<B>(&mut self, switch: &'a Switch<B>, mut body: impl FnMut(&mut Self, &'a B, Place) -> Doc) -> Doc {
        let head = Doc::All(vec![text("switch "), self.expr(&switch.value), text(" ")]);
        let mut lines = Lines::new(switch.place);
        for case in &switch.cases {
            self.item(
                &mut lines,
                case,
                |case| case.place,
                false,
                |printer, case| {
                    let body = body(printer, &case.body, case.place);
                    case_line(format!("case {}:", patterns(&case.patterns)), body)
                },
            );
            lines.has_gap = false;
        }
        if let Some(otherwise) = &switch.otherwise {
            self.item(
                &mut lines,
                otherwise,
                |otherwise| otherwise.place,
                false,
                |printer, otherwise| {
                    let body = body(printer, &otherwise.body, otherwise.place);
                    case_line("else:".into(), body)
                },
            );
        }
        self.rest(&mut lines);
        Doc::All(vec![head, lines.block()])
    }

    fn statement(&mut self, statement: &'a Statement) -> Doc {
        match statement {
            Statement::Let(constant) => self.constant("let", constant),
            Statement::Var(constant) => self.constant("var", constant),
            Statement::Change { target, how, value, .. } => self.change(target, *how, value),
            Statement::Do(value) => self.done(value),
            Statement::Emit { name, arguments, place } => {
                let arguments = self.arguments(arguments, (name.place.end, place.end));
                Doc::All(vec![text(format!("emit {}", name.text)), arguments])
            }
            Statement::Animate { curve, body, place } => {
                let curve = self.expr(curve);
                let body = self.statements(body, *place).short_block("");
                Doc::All(vec![text("withAnimation("), curve, text(") "), body])
            }
            Statement::If(branch) => {
                self.branch(branch, branch.place, Printer::statements, |statement| match statement {
                    Statement::If(inner) => Some(inner),
                    _ => None,
                })
            }
            Statement::For(each) => self.each(each, each.place, Printer::statements),
            Statement::Switch(switch) => self.switch(switch, Printer::statements),
            Statement::Try { body, catch, place } => {
                let end = catch.place.start.max(place.start);
                let body = self.statements(body, Place { end, ..*place }).block();
                let caught = self.statements(&catch.body, catch.place).block();
                attempt(body, catch.error.as_ref(), caught)
            }
            Statement::Return { value: None, .. } => text("return"),
            Statement::Return { value: Some(value), .. } => {
                let value = self.expr(value);
                Doc::All(vec![text("return "), value])
            }
        }
    }

    fn change(&mut self, target: &'a Target, how: Change, value: &'a Expr) -> Doc {
        let sign = match how {
            Change::Set => " = ",
            Change::Add => " += ",
            Change::Subtract => " -= ",
            Change::Multiply => " *= ",
        };
        Doc::All(vec![self.target(target), text(sign), self.expr(value)])
    }

    fn done(&mut self, value: &'a Expr) -> Doc {
        let doc = self.expr(value);
        let is_misread = doc.start().starts_with('.')
            || doc.start().starts_with("switch ")
            || matches!(value.kind, ExprKind::Lambda { .. });
        if is_misread { Doc::All(vec![text("("), doc, text(")")]) } else { doc }
    }
}

fn noted(before: String, doc: Doc, after: String) -> Doc {
    let mut all = Vec::new();
    if !before.is_empty() {
        all.push(text(before));
    }
    all.push(doc);
    if !after.is_empty() {
        all.push(Doc::Tail(after));
    }
    if all.len() == 1 { all.remove(0) } else { Doc::All(all) }
}

fn noted_above(mut around: Around, doc: Doc, sign: &str) -> Doc {
    let after = std::mem::take(&mut around.after);
    let before = std::mem::take(&mut around.before);
    let doc = if sign.is_empty() { doc } else { Doc::All(vec![doc, text(sign)]) };
    let mut all: Vec<Doc> = around.lines().collect();
    all.push(noted(before, doc, after));
    if all.len() == 1 { all.remove(0) } else { Doc::All(all) }
}

fn under(mut around: Around, space: &'static str, sign: &str, doc: Doc) -> Vec<Doc> {
    let mut all = Vec::new();
    let after = std::mem::take(&mut around.after);
    if !after.is_empty() {
        all.push(Doc::Tail(after));
    }
    all.push(Doc::Soft(space));
    let before = format!("{sign}{}", around.before);
    all.extend(around.lines());
    all.push(noted(before, doc, String::new()));
    all
}

fn first_of<T>(all: &[T], place: impl Fn(&T) -> Place, of: Place) -> u32 {
    let starts = all.iter().map(|item| place(item).start).filter(|start| (of.start..of.end).contains(start));
    starts.min().unwrap_or(of.end)
}

fn body_start(members: &[Member], views: &[View], of: Place) -> u32 {
    first_of(members, Member::place, of).min(first_of(views, View::place, of))
}

fn attempt(body: Doc, error: Option<&Name>, catch: Doc) -> Doc {
    let error = error.map(|name| format!("{} ", name.text)).unwrap_or_default();
    Doc::All(vec![text("try "), body, text(format!(" catch {error}")), catch])
}

fn case_line(head: String, body: Doc) -> Doc {
    let is_empty = matches!(&body, Doc::Nest(all) if all.len() == 1);
    let is_broken = matches!(&body, Doc::Nest(all) if all.len() > 2) || body.has_block();
    if is_empty { Doc::All(vec![text(head), body]) } else { Doc::Group { all: vec![text(head), body], is_broken } }
}

fn patterns(all: &[Pattern]) -> String {
    let written = all.iter().map(|pattern| {
        let holds = pattern.holds.as_ref().map(|name| format!("({})", name.text)).unwrap_or_default();
        format!(".{}{holds}", pattern.case.text)
    });
    written.collect::<Vec<_>>().join(", ")
}

fn names(all: &[Name]) -> String {
    all.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(", ")
}

fn block_names(all: &[Name]) -> String {
    if all.is_empty() { String::new() } else { format!(" {} =>", names(all)) }
}

pub fn type_name(ty: &TypeName) -> String {
    match &ty.kind {
        TypeKind::Named { library: Some(library), name } => format!("{}.{}", library.text, name.text),
        TypeKind::Named { library: None, name } => name.text.clone(),
        TypeKind::List(of) => format!("[{}]", type_name(of)),
        TypeKind::Dictionary(of) => format!("[string: {}]", type_name(of)),
        TypeKind::Optional(of) if matches!(of.kind, TypeKind::Function(..)) => format!("({})?", type_name(of)),
        TypeKind::Optional(of) => format!("{}?", type_name(of)),
        TypeKind::Function(given, result) => {
            let all: Vec<String> = given.iter().map(type_name).collect();
            let is_plain = matches!(given.as_slice(), [one] if !matches!(one.kind, TypeKind::Function(..)));
            let given = if is_plain { all.concat() } else { format!("({})", all.join(", ")) };
            format!("{given} => {}", type_name(result))
        }
    }
}
