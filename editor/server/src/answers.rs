use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use loom_compiler::features::{self, Kind, Status};
use loom_compiler::libraries::{Function, FunctionKind, Libraries};
use loom_compiler::{Token, TokenKind};

use crate::names::{Name, Names, Parameter, What, closes, ident, opens, symbol};
use crate::project::{Files, Project};
use crate::words;

pub struct Around {
    path: PathBuf,
    names: Rc<Names>,
    prelude: Option<(PathBuf, Rc<Names>)>,
    modules: Vec<(String, PathBuf, Rc<Names>)>,
    libraries: Libraries,
    keys: OnceCell<Vec<(String, String)>>,
    project: Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Text = 1,
    Modifier = 2,
    Function = 3,
    Field = 5,
    Name = 6,
    View = 7,
    Module = 9,
    Argument = 10,
    Keyword = 14,
    Value = 20,
    Type = 22,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub icon: Icon,
    pub detail: String,
    pub notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Declarations,
    Views,
    Statements,
    Fields,
    Values,
}

struct Call<'a> {
    name: &'a str,
    modifier: bool,
    label: Option<&'a str>,
    position: usize,
}

struct Found<'a> {
    name: &'a Name,
    path: &'a Path,
}

impl Around {
    pub fn new(files: &Files, path: &Path, text: &str, project: &Project) -> Around {
        let names = Rc::new(Names::read(text));
        let prelude = project.prelude.clone().filter(|p| p != path);
        let prelude = prelude.and_then(|p| files.read(&p).map(|text| (p, Rc::new(Names::read(&text)))));
        let mut modules = Vec::new();
        for name in names.names.iter().filter(|n| n.what == What::Module) {
            let read = files.module(project, path, &name.ty).ok().and_then(|p| files.read(&p).map(|text| (p, text)));
            if let Some((path, text)) = read {
                modules.push((name.name.clone(), path, Rc::new(Names::read(&text))));
            }
        }
        let (libraries, keys, project) = (project.libraries(), OnceCell::new(), project.clone());
        Around { path: path.to_path_buf(), names, prelude, modules, libraries, keys, project }
    }

    pub fn complete(&self, offset: u64) -> Vec<Item> {
        let tokens = &self.names.tokens;
        let word = tokens.iter().rfind(|t| t.loc.offset <= offset && offset <= t.end && ident(t).is_some());
        let start = word.map_or(offset, |t| t.loc.offset);
        let string = tokens.iter().rfind(|t| {
            let open = self.names.unclosed.contains(&t.loc.offset);
            matches!(t.kind, TokenKind::String(_))
                && t.loc.offset < offset
                && (offset < t.end || open && offset == t.end)
        });
        let before: Vec<&Token> = tokens.iter().filter(|t| t.end <= start && t.kind != TokenKind::Eof).collect();
        if let Some(string) = string {
            let code = before.iter().rposition(|t| t.loc.offset > string.loc.offset && is_code(t));
            let depth = |t: &&Token| i32::from(opens(t)) - i32::from(closes(t));
            if code.is_none_or(|i| before[i..].iter().map(depth).sum::<i32>() <= 0) {
                let before: Vec<&Token> = before.into_iter().filter(|t| t.end <= string.loc.offset).collect();
                return self.in_string(&before);
            }
        }
        let mut items = self.in_code(&before, start);
        let mut seen = HashSet::new();
        items.retain(|i| seen.insert((i.label.clone(), i.icon == Icon::Argument)));
        items
    }

    fn in_string(&self, before: &[&Token]) -> Vec<Item> {
        let Some(call) = call(before) else { return Vec::new() };
        if matches!(call.name, "l10n" | "tr" | "l10nPlural") && call.position == 0 {
            let keys = self.keys.get_or_init(|| self.project.keys());
            return keys.iter().map(|(key, text)| item(key, Icon::Text, text, "")).collect();
        }
        let values = self.values(&call).into_iter().filter(|v| v.starts_with('"'));
        values.map(|v| item(v.trim_matches('"'), Icon::Value, "", "")).collect()
    }

    fn values(&self, call: &Call) -> Vec<&'static str> {
        let table = if call.modifier { words::MODIFIERS } else { words::VIEWS };
        let Some(signature) = words::find(table, call.name) else { return Vec::new() };
        let mut given = words::arguments(signature).into_iter();
        let found = match call.label {
            Some(label) => given.find(|a| a.label == label),
            None => given.nth(call.position).filter(|a| a.label.is_empty()),
        };
        found.map(|a| a.values).unwrap_or_default()
    }

    fn in_code(&self, before: &[&Token], start: u64) -> Vec<Item> {
        let last = before.last();
        let is = |s: &str| last.and_then(|t| symbol(t)) == Some(s);
        if is(".") || is("?.") {
            return self.after_dot(&before[..before.len() - 1], start);
        }
        if is("$") {
            return self.named(start, |n| matches!(n.what, What::State | What::Local));
        }
        if last.and_then(|t| ident(t)) == Some("import") {
            return self.libraries.all().map(|l| item(&l.name, Icon::Module, "library", &l.summary)).collect();
        }
        let block = block(before);
        if is(":") && wants_type(before, block) || is("->") {
            return self.types();
        }
        let call = call(before);
        let begins = last.is_none_or(|t| match symbol(t) {
            Some(s) => matches!(s, "{" | "}") || matches!(s, ")" | "]") && self.begins_a_line(t, start),
            None => self.begins_a_line(t, start),
        });
        let keywords = |table: &[(&str, &str)]| -> Vec<Item> {
            table.iter().map(|(name, detail)| item(name, Icon::Keyword, detail, "")).collect()
        };
        if call.is_none() && begins && matches!(block, Block::Declarations | Block::Views) {
            let mut items = if block == Block::Declarations { keywords(words::KEYWORDS) } else { Vec::new() };
            items.extend(keywords(words::VIEW_KEYWORDS));
            items.extend(self.views());
            return items;
        }
        let mut items = match (&call, block) {
            (_, Block::Fields) => return Vec::new(),
            (None, Block::Statements) if begins => keywords(words::ACTION_KEYWORDS),
            (Some(call), _) if call.label.is_none() && (is("(") || is(",")) => self.labels(call),
            _ => Vec::new(),
        };
        items.extend(self.expressions(start, before));
        items
    }

    fn begins_a_line(&self, last: &Token, start: u64) -> bool {
        self.names.tokens.iter().find(|t| t.loc.offset >= start).is_some_and(|t| t.loc.line > last.loc.line)
    }

    fn labels(&self, call: &Call) -> Vec<Item> {
        let component = self.find(call.name, u64::MAX, None).filter(|_| !call.modifier);
        if let Some(name) = component.map(|f| f.name).filter(|n| n.what == What::Component) {
            let detail = |m: &Parameter| match (m.ty.as_str(), m.optional) {
                ("", true) => "optional".to_owned(),
                (ty, true) => format!("{ty}, optional"),
                (ty, false) => ty.to_owned(),
            };
            return name.members.iter().map(|m| item(&m.name, Icon::Argument, &detail(m), "")).collect();
        }
        let table = if call.modifier { words::MODIFIERS } else { words::VIEWS };
        let labels = words::arguments(words::find(table, call.name).unwrap_or_default());
        let labels = labels.into_iter().filter(|a| !a.label.is_empty());
        labels.map(|a| item(a.label, Icon::Argument, &a.values.join(" "), "")).collect()
    }

    fn after_dot(&self, before: &[&Token], start: u64) -> Vec<Item> {
        let Some(owner) = before.last() else { return Vec::new() };
        if let Some(name) = ident(owner) {
            let chained = before.len() > 1 && is_dot(before[before.len() - 2]);
            return self.fields(name, owner.loc.offset, chained, start);
        }
        let of_view = match symbol(owner) {
            Some("}") => true,
            Some(")") => {
                let (name, modifier) = callee(before).unwrap_or(("", false));
                modifier && words::find(words::MODIFIERS, name).is_some() || name.starts_with(char::is_uppercase)
            }
            _ => false,
        };
        if of_view {
            let own = self.libraries.all().flat_map(|l| &l.modifiers);
            let own = own.map(|m| item(&m.name, Icon::Modifier, &m.signature(), ""));
            let modifier = |(name, signature): &(&str, &str)| {
                let notes = features::find(Kind::Modifier, name).map_or("", |f| f.notes);
                item(name, Icon::Modifier, &format!(".{name}{signature}"), notes)
            };
            return own.chain(words::MODIFIERS.iter().map(modifier)).collect();
        }
        if closes(owner) || symbol(owner).is_none() {
            return Vec::new();
        }
        let mut items = Vec::new();
        if let Some(call) = call(before) {
            let cases = self.values(&call).into_iter().filter_map(|v| v.strip_prefix('.'));
            items.extend(cases.map(|v| item(v, Icon::Value, "", "")));
            if is_color(&call) {
                items.extend(self.colors());
            }
        }
        for names in self.everywhere() {
            for kind in names.names.iter().filter(|n| n.what == What::Enum) {
                items.extend(kind.members.iter().map(|m| item(&m.name, Icon::Value, &kind.name, "")));
            }
        }
        items
    }

    fn fields(&self, name: &str, at: u64, chained: bool, start: u64) -> Vec<Item> {
        let declared_here = self.names.find(name, start).filter(|n| !matches!(n.what, What::Library | What::Module));
        if !chained && declared_here.is_none() {
            if let Some(library) = self.libraries.all().find(|l| l.name == name) {
                let functions = library.functions.iter().filter(|f| {
                    let function = f.name.split_once('.').map_or("", |(_, function)| function);
                    features::library(name, function).is_none_or(|f| f.status <= Status::Partly)
                });
                let shown = |f: &Function| {
                    let label = f.name.split_once('.').map_or(f.name.as_str(), |(_, label)| label);
                    item(label, Icon::Function, &f.signature(), how_called(f.kind))
                };
                return functions.map(shown).collect();
            }
            if let Some((_, _, names)) = self.modules.iter().find(|m| m.0 == name) {
                return names.names.iter().filter(|n| n.exported).map(declared).collect();
            }
            if let Some(kind) = self.members(name).filter(|n| n.what == What::Enum) {
                return kind.members.iter().map(|m| item(&m.name, Icon::Value, name, "")).collect();
            }
        }
        let at = self.names.tokens.iter().rposition(|t| t.loc.offset == at).unwrap_or_default();
        let fields = self.type_of(at);
        let fields = self.members(&fields).filter(|n| n.what == What::Record);
        fields.map(|n| n.members.iter().map(|m| item(&m.name, Icon::Field, &m.ty, "")).collect()).unwrap_or_default()
    }

    fn colors(&self) -> Vec<Item> {
        let mut colors = BTreeMap::new();
        for names in self.everywhere() {
            let tokens: Vec<&Token> = names.tokens.iter().collect();
            for at in 2..tokens.len() {
                let value = symbol(tokens[at - 1]) == Some(".") && symbol(tokens[at - 2]).is_some_and(|s| s != ")");
                if let Some(name) = ident(tokens[at]).filter(|_| value)
                    && let Some(call) = call(&tokens[..at - 1])
                    && is_color(&call)
                    && call.position == 0
                {
                    *colors.entry(name).or_insert(0) += 1;
                }
            }
        }
        let shown = |(name, uses): (&str, i32)| item(name, Icon::Value, &format!("a colour, used {uses} times"), "");
        colors.into_iter().map(shown).collect()
    }

    fn everywhere(&self) -> impl Iterator<Item = &Names> {
        let prelude = self.prelude.iter().map(|p| &*p.1);
        std::iter::once(&*self.names).chain(prelude).chain(self.modules.iter().map(|m| &*m.2))
    }

    fn members(&self, ty: &str) -> Option<&Name> {
        self.everywhere().find_map(|names| names.members(ty))
    }

    fn type_of(&self, at: usize) -> String {
        self.names.type_of(at)
    }

    fn types(&self) -> Vec<Item> {
        let builtin = ["string", "int", "double", "number", "bool", "record", "value", "any", "date", "fn"];
        let own = self.everywhere().flat_map(|names| &names.names);
        let own = own.filter(|n| matches!(n.what, What::Record | What::Enum)).map(declared);
        own.chain(builtin.map(|t| item(t, Icon::Type, "", ""))).collect()
    }

    fn views(&self) -> Vec<Item> {
        let component = |n: &&Name| n.what == What::Component;
        let mut items: Vec<Item> = self.names.names.iter().filter(component).map(declared).collect();
        if let Some((_, names)) = &self.prelude {
            items.extend(names.names.iter().filter(component).map(declared));
        }
        for (_, _, names) in self.modules.iter().filter(|m| m.0.is_empty()) {
            items.extend(names.names.iter().filter(component).filter(|n| n.exported).map(declared));
        }
        items.extend(self.imported().filter(|i| i.icon == Icon::Module));
        for (name, signature) in words::VIEWS {
            let notes = features::find(Kind::View, name).map_or("", |f| f.notes);
            items.push(item(name, Icon::View, &format!("{name}{signature}"), notes));
        }
        items
    }

    fn imported(&self) -> impl Iterator<Item = Item> {
        let imported = self.names.names.iter().filter(|n| matches!(n.what, What::Library | What::Module));
        imported.filter(|n| !n.name.is_empty()).map(declared)
    }

    fn named(&self, offset: u64, keep: impl Fn(&Name) -> bool) -> Vec<Item> {
        let mut names: Vec<&Name> = self.names.within(offset).filter(|n| keep(n)).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.scope.0));
        names.into_iter().map(declared).collect()
    }

    fn expressions(&self, offset: u64, before: &[&Token]) -> Vec<Item> {
        let value = |n: &Name| matches!(n.what, What::State | What::Constant | What::Function | What::Local);
        let mut items: Vec<Item> =
            block_names(before).into_iter().map(|n| item(n, Icon::Name, "of this event", "")).collect();
        items.extend(self.named(offset, value));
        for names in self.everywhere().skip(1) {
            items.extend(names.names.iter().filter(|n| n.what == What::Constant).map(declared));
        }
        items.extend(self.imported());
        items.extend(words::FUNCTIONS.iter().map(|(name, signature)| {
            let notes = features::find(Kind::Function, name).map_or("", |f| f.notes);
            item(name, Icon::Function, &format!("{name}{signature}"), notes)
        }));
        items.extend(["true", "false", "nil"].map(|k| item(k, Icon::Keyword, "", "")));
        items
    }

    fn find<'a>(&'a self, name: &str, offset: u64, module: Option<&str>) -> Option<Found<'a>> {
        if module.is_none() {
            if let Some(name) = self.names.find(name, offset) {
                return Some(Found { name, path: &self.path });
            }
            if let Some((path, names)) = &self.prelude
                && let Some(name) = names.names.iter().find(|n| n.name == name && n.scope.1 == u64::MAX)
            {
                return Some(Found { name, path });
            }
        }
        for (alias, path, names) in &self.modules {
            if alias.as_str() == module.unwrap_or_default()
                && let Some(name) = names.names.iter().find(|n| n.name == name && n.exported)
            {
                return Some(Found { name, path });
            }
        }
        None
    }

    fn word(&self, offset: u64) -> Option<(usize, &str)> {
        let tokens = &self.names.tokens;
        let at = tokens.iter().rposition(|t| t.loc.offset <= offset && offset <= t.end && ident(t).is_some())?;
        Some((at, ident(&tokens[at])?))
    }

    pub fn definition(&self, offset: u64) -> Option<(PathBuf, u64, u64)> {
        let mut imports = self.names.names.iter().filter(|n| n.what == What::Module);
        if let Some(at) = imports.position(|n| n.start <= offset && offset <= n.end) {
            let module = self.names.names.iter().filter(|n| n.what == What::Module).nth(at)?;
            return self.modules.iter().find(|m| m.0 == module.name).map(|m| (m.1.clone(), 0, 0));
        }
        let (at, name) = self.word(offset)?;
        let place = |f: Found| (f.path.to_path_buf(), f.name.start, f.name.end);
        if at > 0 && is_dot(&self.names.tokens[at - 1]) {
            let owner = ident(&self.names.tokens[at.checked_sub(2)?])?;
            return self.find(name, offset, Some(owner)).map(place);
        }
        if let Some(call) = self.label(at) {
            let found = self.find(call, offset, None)?;
            let here = std::iter::once((&self.path, &self.names));
            let there = self.prelude.iter().map(|p| (&p.0, &p.1)).chain(self.modules.iter().map(|m| (&m.1, &m.2)));
            let (_, names) = here.chain(there).find(|f| f.0 == found.path)?;
            let inner = names.names.iter().find(|n| n.name == name && n.start > found.name.start)?;
            return Some((found.path.to_path_buf(), inner.start, inner.end));
        }
        self.find(name, offset, None).map(place)
    }

    fn label(&self, at: usize) -> Option<&str> {
        let tokens = &self.names.tokens;
        let labelled = tokens.get(at + 1).and_then(symbol) == Some(":")
            && at > 0
            && matches!(symbol(&tokens[at - 1]), Some("(" | ","));
        let before: Vec<&Token> = tokens[..at].iter().collect();
        call(&before).filter(|c| labelled && !c.modifier).map(|c| c.name)
    }

    pub fn hover(&self, offset: u64) -> Option<(String, u64, u64)> {
        let (at, name) = self.word(offset)?;
        let token = &self.names.tokens[at];
        let (code, notes) = if at > 0 && is_dot(&self.names.tokens[at - 1]) {
            self.about_member(at, name, offset)?
        } else if let Some(call) = self.label(at) {
            let found = self.find(call, offset, None).filter(|f| f.name.what == What::Component)?;
            let given = found.name.members.iter().find(|m| m.name == name)?;
            let ty = if given.ty.is_empty() { String::new() } else { format!(": {}", given.ty) };
            (format!("{name}{ty}"), if given.optional { "Optional.".to_owned() } else { String::new() })
        } else {
            self.about(name, offset)?
        };
        let notes = if notes.is_empty() { notes } else { format!("\n\n{notes}") };
        Some((format!("```loom\n{code}\n```{notes}"), token.loc.offset, token.end))
    }

    fn about_member(&self, at: usize, name: &str, offset: u64) -> Option<(String, String)> {
        let tokens = &self.names.tokens;
        let owner = at.checked_sub(2).and_then(|i| ident(&tokens[i]));
        if let Some(owner) = owner {
            if let Some(found) = self.find(name, offset, Some(owner)) {
                return Some((found.name.signature(), String::new()));
            }
            let function = format!("{owner}.{name}");
            let waits = at > 2 && ident(&tokens[at - 3]) == Some("await");
            let waiting = self.libraries.function_of_kind(&function, FunctionKind::Async).filter(|_| waits);
            if let Some(function) = waiting.or_else(|| self.libraries.function(&function)) {
                return Some((function.signature(), how_called(function.kind).to_owned()));
            }
            let ty = self.type_of(at);
            return (!ty.is_empty()).then(|| (format!("{name}: {ty}"), String::new()));
        }
        let feature = features::find(Kind::Modifier, name);
        if let Some(signature) = words::find(words::MODIFIERS, name) {
            return Some((format!(".{name}{signature}"), feature.map_or("", |f| f.notes).to_owned()));
        }
        feature.map(|f| (format!(".{name}"), refused(f)))
    }

    fn about(&self, name: &str, offset: u64) -> Option<(String, String)> {
        if let Some(found) = self.find(name, offset, None).filter(|f| f.name.what != What::Library) {
            return Some((found.name.signature(), String::new()));
        }
        if let Some(library) = self.libraries.all().find(|l| l.name == name) {
            return Some((format!("import {name}"), library.summary.clone()));
        }
        for (table, kind) in [(words::VIEWS, Kind::View), (words::FUNCTIONS, Kind::Function)] {
            let feature = features::find(kind, name);
            if let Some(signature) = words::find(table, name) {
                return Some((format!("{name}{signature}"), feature.map_or("", |f| f.notes).to_owned()));
            }
            if let Some(feature) = feature {
                return Some((name.to_owned(), refused(feature)));
            }
        }
        None
    }
}

fn refused(feature: &features::Feature) -> String {
    features::refusal(feature, Status::Partly).unwrap_or_else(|| feature.notes.to_owned())
}

fn item(label: &str, icon: Icon, detail: &str, notes: &str) -> Item {
    Item { label: label.to_owned(), icon, detail: detail.to_owned(), notes: notes.to_owned() }
}

fn declared(name: &Name) -> Item {
    let icon = match name.what {
        What::Component => Icon::View,
        What::Function | What::Handler => Icon::Function,
        What::Record | What::Enum => Icon::Type,
        What::Library | What::Module => Icon::Module,
        What::State | What::Constant | What::Local => Icon::Name,
    };
    item(&name.name, icon, &name.signature(), "")
}

fn how_called(kind: FunctionKind) -> &'static str {
    match kind {
        FunctionKind::Pure => "",
        FunctionKind::Action => "Called from an action.",
        FunctionKind::Source => "A source: `state name = value from …`.",
        FunctionKind::Async => "Called with `await`.",
    }
}

fn is_dot(token: &Token) -> bool {
    matches!(symbol(token), Some("." | "?."))
}

fn is_code(token: &Token) -> bool {
    symbol(token) == Some("(") && token.end == token.loc.offset + 2
}

fn is_color(call: &Call) -> bool {
    let signature = if call.modifier { words::find(words::MODIFIERS, call.name) } else { None };
    signature.is_some_and(|s| s.starts_with("(colour")) || call.name == "color" || call.label == Some("color")
}

fn innermost(before: &[&Token]) -> Option<usize> {
    let mut depth = 0;
    for (i, token) in before.iter().enumerate().rev() {
        if closes(token) {
            depth += 1;
        } else if opens(token) {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

fn callee<'a>(before: &[&'a Token]) -> Option<(&'a str, bool)> {
    let close = before.len().checked_sub(1)?;
    let open = innermost(&before[..close])?;
    let name = ident(before[open.checked_sub(1)?])?;
    Some((name, open > 1 && is_dot(before[open - 2])))
}

fn call<'a>(before: &[&'a Token]) -> Option<Call<'a>> {
    let open = innermost(before)?;
    if symbol(before[open]) != Some("(") {
        return None;
    }
    let name = ident(before[open.checked_sub(1)?])?;
    let modifier = open > 1 && is_dot(before[open - 2]);
    let (mut depth, mut position, mut argument) = (0, 0, open + 1);
    for (i, token) in before.iter().enumerate().skip(open + 1) {
        if opens(token) {
            depth += 1;
        } else if closes(token) {
            depth -= 1;
        } else if depth == 0 && symbol(token) == Some(",") {
            position += 1;
            argument = i + 1;
        }
    }
    let labelled = before.get(argument + 1).and_then(|t| symbol(t)) == Some(":");
    let label = if labelled { ident(before[argument]) } else { None };
    Some(Call { name, modifier, label, position })
}

fn head<'a>(before: &[&'a Token], open: usize) -> Option<(&'a str, bool)> {
    let last = open.checked_sub(1)?;
    if symbol(before[last]) == Some(")") {
        return callee(&before[..open]);
    }
    let name = ident(before[last])?;
    Some((name, last > 0 && is_dot(before[last - 1])))
}

fn block_names(before: &[&Token]) -> Vec<&'static str> {
    let mut rest = before;
    let mut out = Vec::new();
    while let Some(open) = innermost(rest) {
        if symbol(rest[open]) == Some("{")
            && let Some((name, true)) = head(rest, open)
        {
            out.extend(words::block_names(name));
        }
        rest = &rest[..open];
    }
    out
}

fn wants_type(before: &[&Token], block: Block) -> bool {
    if block == Block::Fields {
        return true;
    }
    let Some(at) = before.len().checked_sub(3) else { return false };
    if matches!(ident(before[at]), Some("state" | "let" | "var")) {
        return true;
    }
    let Some(open) = innermost(before).filter(|i| symbol(before[*i]) == Some("(")) else { return false };
    let line = before[open].loc.line;
    let declares = |t: &&Token| t.loc.line == line && matches!(ident(t), Some("component" | "func" | "on"));
    before[..open].iter().rev().take(6).any(declares)
}

fn block(before: &[&Token]) -> Block {
    let mut rest = before;
    loop {
        let Some(open) = innermost(rest) else { return Block::Declarations };
        if symbol(rest[open]) != Some("{") {
            return Block::Values;
        }
        match head(rest, open) {
            Some((name, true)) if name.starts_with("on") || matches!(name, "reveal" | "accessibilityAction") => {
                return Block::Statements;
            }
            Some(("Button", _)) => return Block::Statements,
            _ => {}
        }
        let line = rest[..open].iter().rposition(|t| t.loc.line != rest[open].loc.line).map_or(0, |i| i + 1);
        let outer = rest[line].loc.column == 1;
        let says = |words: &[&str]| rest[line..open].iter().any(|t| ident(t).is_some_and(|w| words.contains(&w)));
        if outer && says(&["type", "enum"]) {
            return Block::Fields;
        }
        let acts = ["withAnimation", "after", "every", "debounce", "throttle", "try", "catch"];
        if outer && says(&["on", "func"]) || says(&acts) {
            return Block::Statements;
        }
        if outer || !says(&["if", "else", "for", "match"]) {
            return Block::Views;
        }
        rest = &rest[..open];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRELUDE: &str = "\
let wide = 200
component SettingsCheckBox(title: string, isOn, note: string? = nil) {
    Text(title).color(.secondary)
}
";

    const HEAD: &str = "\
import format
type Chat { id: string, title: string, last: Message? }
type Message { text: string }
enum Kind { none, some(int) }
state chats: [Chat] = []
state chosen = \"\"
func half(n) = n / 2
";

    fn around(text: &str) -> Around {
        let mut around = Around::new(&Files::default(), Path::new("page.loom"), text, &Project::default());
        around.prelude = Some((PathBuf::from("prelude.loom"), Rc::new(Names::read(PRELUDE))));
        around.keys = vec![("InAppSounds".into(), "In-App Sounds".into())].into();
        around
    }

    fn marked(page: &str) -> (Around, u64) {
        let page = format!("{HEAD}{page}");
        let at = page.find('|').unwrap();
        (around(&page.replacen('|', "", 1)), page[..at].encode_utf16().count() as u64)
    }

    fn labels(page: &str) -> Vec<String> {
        let (around, at) = marked(page);
        around.complete(at).into_iter().map(|i| i.label).collect()
    }

    fn offers(page: &str, with: &[&str], without: &[&str]) {
        let labels = labels(page);
        for label in with {
            assert!(labels.iter().any(|l| l == label), "{page:?} doesn't offer {label}: {labels:?}");
        }
        for label in without {
            assert!(!labels.iter().any(|l| l == label), "{page:?} offers {label}");
        }
    }

    #[test]
    fn views_and_declarations_are_offered() {
        offers("|", &["state", "component", "VStack", "SettingsCheckBox", "if"], &["emit", "chosen"]);
        offers("VStack {\n    Te|\n}", &["Text", "SettingsCheckBox", "for"], &["state", "emit", "StepSlider"]);
        offers("VStack {\n    Text(\"a\")\n    |\n    Text(\"b\")\n}", &["Text", "if"], &["padding"]);
        offers("if chosen == \"\" {\n    |\n}", &["Text"], &["emit"]);
        offers("import |", &["time", "format"], &["Text"]);
    }

    #[test]
    fn modifiers_follow_a_view() {
        offers("Text(\"a\").|", &["padding", "onTap"], &["particles", "Text"]);
        offers("VStack {\n    Text(\"a\")\n        .padding(8)\n        .fo|\n}", &["font"], &["chosen"]);
        offers("VStack { } .|", &["padding"], &[]);
        offers("SettingsCheckBox(title: \"a\").|", &["padding"], &[]);
    }

    #[test]
    fn arguments_and_their_values_are_offered() {
        offers("VStack(|", &["spacing", "alignment", "chosen"], &["padding"]);
        offers("VStack(spacing: 8, alignment: .|) { }", &["leading", "none"], &["padding"]);
        offers("SettingsCheckBox(title: \"a\", |)", &["isOn", "note", "chosen"], &["spacing"]);
        offers("Text(\"a\").padding(|)", &["h", "top"], &["spacing"]);
        offers("Text(\"a\").font(.headline, weight: .|)", &["bold"], &["leading"]);
        offers("Text(\"a\").color(.|)", &["secondary"], &["bold"]);
        offers("Text(\"a\").cursor(\"|\")", &["pointingHand"], &["chosen"]);
    }

    #[test]
    fn names_are_offered_where_they_are_known() {
        offers("Toggle(isOn: $|)", &["chats", "chosen"], &["half", "Text"]);
        offers("for chat in chats {\n    Text(|)\n}", &["chat", "half", "wide", "upper", "format"], &["emit"]);
        offers("for chat in chats {\n    Text(chat.|)\n}", &["id", "title", "last"], &["chosen"]);
        offers("for chat in chats {\n    Text(\"a \\(chat.last.|) b\")\n}", &["text"], &["title"]);
        offers("for chat in chats {\n    Text(\"a \\(chat.ti|", &["title"], &["chosen"]);
        offers("Text(\"a \\(|", &["chosen"], &["InAppSounds"]);
        offers("Text(format.|)", &["number", "date"], &["chosen"]);
        offers("Text(l10n(\"|\"))", &["InAppSounds"], &["chosen"]);
        offers("Text(l10n(\"In|", &["InAppSounds"], &["chosen"]);
        offers("Text(\"plain |\")", &[], &["chosen", "InAppSounds"]);
    }

    #[test]
    fn statements_are_offered_in_actions() {
        offers("Text(\"a\").onTap { | }", &["emit", "chosen", "x"], &["Text", "component"]);
        offers("Text(\"a\").onTap {\n    if x > 1 {\n        |\n    }\n}", &["emit", "chosen", "x"], &["Text"]);
        offers("Button(\"a\") {\n    let first = 1\n    fi|\n}", &["first", "emit"], &["Text"]);
        offers("on open(id) { chosen = | }", &["id", "chosen"], &["Text", "emit"]);
        offers("Text(\"a\").onTap { chosen = | }", &["chosen"], &["emit"]);
    }

    #[test]
    fn types_are_offered() {
        offers("state x: |", &["string", "Chat", "Kind"], &["chosen"]);
        offers("component Row(chat: |) { }", &["Chat"], &["chosen"]);
        offers("type New { chat: | }", &["Chat"], &["chosen"]);
        offers("func f(a: int) -> |", &["bool", "Chat"], &["chosen"]);
    }

    #[test]
    fn names_are_explained() {
        let hover = |page: &str| {
            let (around, at) = marked(page);
            around.hover(at).map(|h| h.0).unwrap_or_default()
        };
        assert!(hover("Text(cho|sen)").contains("state chosen: string"));
        assert!(
            hover("Settings|CheckBox()").contains("component SettingsCheckBox(title: string, isOn, note: string?)")
        );
        assert!(hover("SettingsCheckBox(no|te: \"a\")").contains("note: string?\n```\n\nOptional."));
        assert!(hover("for chat in chats { Text(chat.ti|tle) }").contains("title: string"));
        assert!(hover("Text(\"a\").pad|ding(8)").contains(".padding(all, h:"));
        assert!(hover("Text(\"a\").par|ticles()").contains("isn't supported yet"));
        assert!(hover("Step|Slider()").contains("isn't supported yet"));
        assert!(hover("Text(format.num|ber(1))").contains("format.number("));
        assert!(hover("Text(\"a \\(hal|f(1))\")").contains("func half(n)"));
    }

    #[test]
    fn declarations_are_found() {
        let place = |page: &str| {
            let (around, at) = marked(page);
            let (path, start, end) = around.definition(at)?;
            let text = if path == Path::new("prelude.loom") { PRELUDE.into() } else { format!("{HEAD}{page}") };
            Some((path.display().to_string(), text[start as usize..end as usize].to_owned(), start))
        };
        let found = place("Settings|CheckBox(title: \"a\")").unwrap();
        assert_eq!((found.0.as_str(), found.1.as_str()), ("prelude.loom", "SettingsCheckBox"));
        let found = place("SettingsCheckBox(no|te: \"a\")").unwrap();
        assert_eq!((found.0.as_str(), found.1.as_str()), ("prelude.loom", "note"));
        assert_eq!(place("Text(hal|f(2))").unwrap().2, HEAD.find("half").unwrap() as u64);
        assert_eq!(place("state x: Ch|at = nil").unwrap().2, HEAD.find("Chat {").unwrap() as u64);
        assert!(place("VSt|ack { }").is_none());
    }

    #[test]
    fn half_written_pages_are_answered() {
        let page = "component Row(chat: Chat) {\n    Text(\"a \\(chat.last.text) b\").onTap { emit(\"a\", x) }\n}\n";
        let page = format!("{HEAD}{page}for chat in chats key chat.id {{ Row(chat: chat).padding(h: 4) }}");
        for end in 0..page.len() {
            let around = around(&page[..end]);
            around.complete(end as u64);
            around.hover(end as u64);
            around.definition(end as u64);
        }
    }
}
