use super::super::checked::{self, *};
use super::super::keys::{HELD, KEYS, KeyMistake, MOD, Press};
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::{self as tree, ArgumentValue, BlockBody, Name};
use super::super::table::{self, Entry, Form, Holds, OVERLAP, Part, Property, Repeats};
use super::super::types::Ties;
use super::Checker;
use super::call::{Arg, Candidate, Takes};
use super::capitals::with_article;
use super::close::closest;
use super::convert::branches;
use super::expr::counted;
use super::tell::listed;
use super::view::Root;
use super::world::{Meaning, quoted};

const CONTROLS: [&str; 3] = ["Toggle", "CheckBox", "RadioButton"];
const SMALLEST_LINE: f64 = 4.0;
const CORNERS: [(&str, &str, &str); 4] = [
    ("topLeading", "top", "leading"),
    ("topTrailing", "top", "trailing"),
    ("bottomLeading", "bottom", "leading"),
    ("bottomTrailing", "bottom", "trailing"),
];

const ACROSS: [&str; 4] = ["leading", "center", "trailing", "stretch"];
const ALONG: [&str; 4] = ["top", "center", "bottom", "stretch"];
pub type Sides = (&'static str, &'static [&'static str]);

const BASELINES: [&str; 2] = ["firstBaseline", "lastBaseline"];

fn sides_of(stack: &str) -> Option<&'static [&'static str]> {
    match stack {
        "VStack" => Some(&ACROSS),
        "HStack" | "Button" => Some(&ALONG),
        _ => None,
    }
}

pub fn is_side(sides: Option<Sides>, ty: &Type, name: &str) -> bool {
    sides.is_none_or(|(of, sides)| *ty != Type::BuiltIn(of) || sides.contains(&name))
}

fn sides_inside(view: &str) -> Option<&'static [&'static str]> {
    sides_of(if CONTROLS.contains(&view) { "Button" } else { view })
}

fn stack_of(roots: &[Root]) -> Option<&'static str> {
    let view = roots.first()?.view;
    roots.iter().all(|root| root.view == view).then_some(view)
}

fn refused(e: &Expr, is_refused: impl Fn(&str) -> bool) -> Option<(&'static str, Place)> {
    branches(e).into_iter().find_map(|one| match one.kind {
        ExprKind::Make { choice: Some(choice), .. } => is_refused(choice).then_some((choice, one.place)),
        _ => None,
    })
}

fn corner(name: &str) -> Option<(&'static str, &'static str)> {
    CORNERS.iter().find(|(corner, ..)| *corner == name).map(|(_, up, across)| (*up, *across))
}

fn told_sides(sides: &[&str]) -> String {
    let sides: Vec<String> = sides.iter().map(|side| format!(".{side}")).collect();
    listed(sides.iter().map(String::as_str))
}

fn capitalized(text: &str) -> String {
    text.replacen('a', "A", 1)
}

fn stack_with(choice: &str) -> &'static str {
    match choice {
        "leading" | "trailing" => "a `VStack`",
        "top" | "bottom" => "an `HStack`",
        _ => "a `ZStack`",
    }
}

struct Placed<'a> {
    property: Property<'static>,
    of: Option<String>,
    name: &'a str,
    written: Vec<&'static str>,
    place: Place,
}

impl<'a> Checker<'a> {
    pub fn modifiers(&mut self, roots: &[Root], modifiers: &[&'a tree::Modifier]) -> Vec<Modifier> {
        let mut all = Vec::with_capacity(modifiers.len());
        let mut set: Vec<Placed> = Vec::new();
        self.asked_modifier(roots, modifiers);
        for modifier in modifiers {
            let Some(made) = self.modifier(roots, modifier) else { continue };
            if let Modifier::BuiltIn { name: "align", given, .. } = &made
                && let Some(checked::Given { value: Value::Expr(e), .. }) = given.first()
            {
                let is_justified = roots.iter().any(|root| root.is_justified);
                self.told_side(e, roots, is_justified || modifiers.iter().any(|other| other.name.text == "justify"));
            }
            self.set_once(&mut set, modifier, &made);
            all.push(made);
        }
        all
    }

    fn modifier(&mut self, roots: &[Root], modifier: &'a tree::Modifier) -> Option<Modifier> {
        let name = &modifier.name;
        let Some(entry) = table::modifier(&name.text) else {
            return self.of_the_app(modifier);
        };
        let shown = format!("`.{}`", name.text);
        let odd = roots.iter().find(|root| !entry.fits(root.view));
        if let Some(odd) = odd {
            self.no_place(entry, odd, roots, name);
            self.asked_inside(&modifier.arguments, modifier.block.as_ref());
            return None;
        }
        self.told_modifier(entry, &shown, roots, modifier)
    }

    fn told_modifier(
        &mut self,
        entry: &'static Entry,
        shown: &str,
        roots: &[Root],
        modifier: &'a tree::Modifier,
    ) -> Option<Modifier> {
        let place = modifier.place;
        let fits = |form: &Form| {
            roots.iter().all(|root| form.fits(root.view) || !entry.forms.iter().any(|form| form.fits(root.view)))
        };
        let holds = modifier.block.as_ref().map(|block| match block.body {
            BlockBody::Views(_) => Holds::Views,
            BlockBody::Actions(_) => Holds::Actions,
        });
        let has_block = |form: &Form| match (&form.block, holds) {
            (Some(block), Some(holds)) => block.holds == holds,
            (Some(block), None) => !block.needed,
            (None, holds) => holds.is_none(),
        };
        let known = |form: &&(usize, &'static Form)| fits(form.1);
        let forms: Vec<(usize, &'static Form)> = entry.forms.iter().enumerate().collect();
        let forms: Vec<(usize, &'static Form)> = forms.iter().filter(known).copied().collect();
        let right: Vec<(usize, &'static Form)> = forms.iter().filter(|(_, form)| has_block(form)).copied().collect();
        if right.is_empty() {
            if self.ask.is_some() {
                self.asked_unfinished(entry, shown, &forms, modifier);
            }
            self.odd_block(shown, forms.first().map(|(_, form)| *form), modifier);
            return None;
        }
        let is_action = holds == Some(Holds::Actions);
        let (overlap, args) = self.overlapping(is_action, &modifier.arguments);
        self.asked_text(entry.name, &args);
        if is_action {
            self.asked_overlap(&modifier.arguments);
        }
        if self.is_guessed(entry.name, &args) {
            return None;
        }
        self.sides = match entry.name {
            "align" => stack_of(roots).and_then(sides_of).map(|sides| ("Alignment", sides)),
            "alignSelf" => Some(("VerticalAlignment", &ALONG)),
            _ => None,
        };
        self.asked_side(modifier.place);
        let states = || entry.states.iter();
        let candidates = right.iter().map(|(number, form)| {
            let mut takes = Takes::all(form);
            if entry.name == "alignSelf" {
                let mut types = takes[0].types.to_vec();
                self.keep_sides(&mut types, args.first());
                takes[0].types = types.into();
            }
            for state in states() {
                takes.push(Takes::state(state, &form.arguments[0]));
            }
            Candidate { form: *number, takes }
        });
        let is_generic = |ty: &Type| matches!(ty, Type::Generic(_));
        let mut arguments = right.iter().flat_map(|(_, form)| form.arguments);
        let takes_its_own = arguments.any(|argument| argument.accepts().iter().any(is_generic));
        let root = roots.first().filter(|_| !takes_its_own);
        let ties = root.map(|root| root.shown.clone()).unwrap_or_default();
        let candidates = candidates.collect();
        let matched = self.matched(shown, candidates, &args, ties, modifier.name.place);
        self.sides = None;
        let matched = matched?;
        let form = &entry.forms[matched.form];
        let count = form.arguments.len();
        let named: Vec<table::Argument> = matched
            .given
            .iter()
            .map(|(at, _)| match form.arguments.get(*at) {
                Some(argument) => *argument,
                None => table::Argument { name: entry.states[at - count], labelled: true, ..form.arguments[0] },
            })
            .collect();
        let mut given = Vec::with_capacity(named.len());
        for ((_, value), argument) in matched.given.into_iter().zip(&named) {
            given.push(checked::Given { name: argument.name, value });
        }
        self.told_values(entry.name, &given);
        let gives = form.block.map_or(&[][..], |block| block.gives);
        let gives: Vec<Type> = gives.iter().filter_map(|(_, ty)| table::types(ty).first().cloned()).collect();
        let names = modifier.block.as_ref().map_or(&[][..], |block| &block.names);
        let odd = self.odd_gift(shown, roots, &gives, names);
        let filled = |(i, ty)| matched.ties.filled(ty).filter(|_| odd != Some(i));
        let gives: Vec<Option<Type>> = gives.iter().enumerate().map(filled).collect();
        let name = entry.name;
        Some(match modifier.block.as_ref() {
            None => Modifier::BuiltIn { name, given, block: None, place },
            Some(block) => match &block.body {
                BlockBody::Views(views) => {
                    let only = form.block.map_or(&[][..], |block| block.only);
                    let block = self.block(shown, &block.names, &gives, |checker| checker.views_in(shown, views, only));
                    Modifier::BuiltIn { name, given, block: Some(block), place }
                }
                BlockBody::Actions(statements) => {
                    let (names, body) =
                        self.with_names(shown, &block.names, &gives, |checker| checker.apart(statements));
                    Modifier::On { name, given, action: Action { names, overlap, body }, place }
                }
            },
        })
    }

    fn odd_gift(&mut self, shown: &str, roots: &[Root], gives: &[Type], names: &[Name]) -> Option<usize> {
        let [first, others @ ..] = roots else { return None };
        for (i, (ty, name)) in gives.iter().zip(names).enumerate() {
            let Some(one) = first.shown.filled(ty) else { continue };
            let odd = others.iter().find_map(|root| {
                let other = root.shown.filled(ty).filter(|other| *other != one && *other != Type::Wrong)?;
                Some((root, other))
            });
            if let Some((root, other)) = odd.filter(|_| one != Type::Wrong) {
                let (one, other) = (self.told_type(&one), self.told_type(&other));
                let message = format!(
                    "{shown} gives {one} from the `{}`, and {other} from the `{}`, so {} has no type",
                    first.view,
                    root.view,
                    quoted(&name.text)
                );
                let inner =
                    |root: &Root| root.within.as_ref().map_or_else(String::new, |within| format!(" in {within}"));
                let help = if first.within == root.within {
                    format!("Put {shown} on each of them{}", inner(root))
                } else {
                    let (one, other) = (inner(first), inner(root));
                    format!("Put {shown} on the `{}`{one}, and on the `{}`{other}", first.view, root.view)
                };
                self.error(name.place, message, help);
                return Some(i);
            }
        }
        None
    }

    fn odd_block(&mut self, shown: &str, form: Option<&Form>, modifier: &'a tree::Modifier) {
        let plain = &shown[1..shown.len() - 1];
        let (message, help) = match (form.and_then(|form| form.block.as_ref()), &modifier.block) {
            (Some(block), None) if block.holds == Holds::Actions => {
                (format!("{shown} needs a block that says what to do"), format!("Write `{plain} {{ … }}`"))
            }
            (Some(_), None) => (format!("{shown} needs a block with views"), format!("Write `{plain} {{ … }}`")),
            (None, Some(_)) => (format!("{shown} takes no block"), format!("Write `{plain}(…)`")),
            _ => (format!("{shown} takes another kind of block"), format!("Write `{plain} {{ … }}`")),
        };
        self.error(modifier.name.place, message, help);
    }

    pub fn block(
        &mut self,
        shown: &str,
        names: &'a [Name],
        gives: &[Option<Type>],
        check: impl FnOnce(&mut Self) -> Vec<View>,
    ) -> Block {
        let (names, views) = self.with_names(shown, names, gives, check);
        Block { names, views }
    }

    pub fn with_names<T>(
        &mut self,
        shown: &str,
        names: &'a [Name],
        gives: &[Option<Type>],
        check: impl FnOnce(&mut Self) -> T,
    ) -> (Vec<LocalId>, T) {
        let mark = self.names.open();
        let ids = self.named_gifts(shown, names, gives);
        let made = check(self);
        self.names.close(mark);
        (ids, made)
    }

    fn named_gifts(&mut self, shown: &str, names: &'a [Name], gives: &[Option<Type>]) -> Vec<LocalId> {
        if names.len() > gives.len() {
            let message = format!("{shown} gives {}, and this names {}", counted(gives.len()), names.len());
            let help = if gives.is_empty() { "Leave out the name and `=>`" } else { "Leave out the last name" };
            self.error(names[gives.len()].place, message, help);
        }
        let mut ids = Vec::with_capacity(names.len());
        for (i, name) in names.iter().enumerate() {
            let ty = gives.get(i).cloned().flatten().unwrap_or(Type::Wrong);
            ids.push(self.declared(name, ty, LocalKind::Given));
        }
        ids
    }

    pub fn overlapping(&mut self, is_action: bool, arguments: &'a [tree::Argument]) -> (Overlap, Vec<Arg<'a>>) {
        let mut args = Vec::with_capacity(arguments.len());
        let mut found: Vec<(&'static str, Place)> = Vec::new();
        for argument in arguments {
            let known = argument.label.as_ref().and_then(|label| OVERLAP.iter().find(|one| one.name == label.text));
            let Some(known) = known.filter(|_| is_action) else {
                args.push(Arg::of(argument));
                continue;
            };
            match &argument.value {
                ArgumentValue::Value(tree::Expr { kind: tree::ExprKind::Bool(on), .. }) => {
                    if *on {
                        if let Some((_, first)) = found.iter().find(|(name, _)| *name == known.name) {
                            let twice = Mistake::error(argument.place(), format!("`{}:` is given twice", known.name));
                            self.fail(twice.help("Leave one out").note(*first, "It is given here first"));
                            continue;
                        }
                        found.push((known.name, argument.place()));
                    }
                }
                _ => {
                    let message = format!("`{}` has to be `true` or `false`, written out", known.name);
                    self.fail(Mistake::error(argument.place(), message));
                }
            }
        }
        if let [_, (_, place), ..] = found.as_slice() {
            let help = "`latest` ends the run before, `exclusive` ignores the new one";
            self.error(*place, "A block is `latest` or `exclusive`, not both", help);
        }
        let overlap = match found.first() {
            Some(("latest", _)) => Overlap::Latest,
            Some(_) => Overlap::Exclusive,
            None => Overlap::Together,
        };
        (overlap, args)
    }

    fn is_guessed(&mut self, name: &str, args: &[Arg<'a>]) -> bool {
        let Some(arg) = args.iter().find_map(|arg| match arg.value {
            super::call::Offered::Value(tree::Expr { kind: tree::ExprKind::Dot(choice), place }) => {
                Some((arg.label.map_or("", |label| label.text.as_str()), choice.as_str(), *place))
            }
            _ => None,
        }) else {
            return false;
        };
        let (label, choice, place) = arg;
        match (name, label, choice) {
            ("clip", "", _) => {
                self.error(place, "`.clip` takes no shape", "Write `.cornerRadius(n).clip()`");
            }
            ("onKey", "", _) => {
                let mut letters = choice.chars();
                let first = letters.next().into_iter().flat_map(char::to_uppercase);
                let key: String = first.chain(letters).collect();
                let is_known = KEYS.iter().any(|(known, _)| *known == key);
                let key = if is_known { key } else { "Escape".to_owned() };
                self.error(place, "A key is a text", format!("Write `\"{key}\"`"));
            }
            ("frame", _, "infinity") => {
                let modifier = if label.to_lowercase().contains("height") { "fillHeight" } else { "fillWidth" };
                let what = if label.is_empty() { ".frame" } else { label };
                self.error(place, format!("`{what}` takes a length"), format!("Write `.{modifier}()`"));
            }
            _ => return false,
        }
        true
    }

    fn told_values(&mut self, name: &str, given: &[checked::Given]) {
        if name == "frame" {
            return given.iter().for_each(|given| self.told_negative(given));
        }
        let Some(checked::Given { value: Value::Expr(e), .. }) = given.first() else { return };
        if name == "alignSelf" {
            return self.told_own_side(e);
        }
        for one in branches(e) {
            match (name, &one.kind) {
                ("lineHeight", _) => {
                    let Some(height) = written_number(one).filter(|height| *height < SMALLEST_LINE) else { continue };
                    let message = format!("A line height of {height} points is smaller than any text");
                    let part = Some((height * 100.0).round()).filter(|part| *part >= 1.0).unwrap_or(140.0);
                    self.error(one.place, message, format!("Write `.lineHeight({part}%)`"));
                }
                ("onKey", ExprKind::Text(text)) => self.key(text, one.place),
                _ => {}
            }
        }
    }

    fn keep_sides(&self, types: &mut Vec<Type>, arg: Option<&Arg>) {
        let Some(parent) = self.parent() else { return };
        let [across, along, corners] = ["HorizontalAlignment", "VerticalAlignment", "Alignment"].map(Type::BuiltIn);
        let may_be = |ty: &Type| arg.is_some_and(|arg| self.may_be(arg, ty));
        let of_stack = match parent.trim_matches('`') {
            "VStack" => Some(across.clone()),
            other => sides_inside(other).map(|_| along.clone()),
        };
        if let Some(own) = of_stack.clone().filter(|_| self.ask.is_some()) {
            types.retain(|ty| *ty == own);
        } else if self.ask.is_none() && arg.is_some() && !types.iter().any(may_be) {
            let own = match of_stack {
                Some(own) => own,
                _ if parent == "`ZStack`" => corners,
                _ if arg.is_some_and(|arg| self.is_likelier(arg, &along, &across)) => along,
                _ => across,
            };
            types.retain(|ty| *ty == own);
        } else if parent != "`ZStack`" && (self.ask.is_some() || !may_be(&corners)) {
            types.retain(|ty| *ty != corners);
        }
    }

    fn stack_without_corners(&self) -> Option<&str> {
        self.parent().filter(|parent| *parent != "`ZStack`")
    }

    fn told_own_side(&mut self, e: &Expr) {
        if let Some((choice, place)) = refused(e, |choice| BASELINES.contains(&choice)) {
            let help = format!("Line up all children: `HStack(alignment: .{choice})`");
            return self.error(place, format!("`.{choice}` in `.alignSelf` doesn't work"), help);
        }
        let Some(parent) = self.stack_without_corners() else { return };
        let stack = parent.trim_matches('`');
        let sides = sides_inside(stack);
        let elsewhere = "Put it into a `ZStack`, or leave out `.alignSelf`";
        let stands = with_article(parent);
        let is_refused = |choice: &str| corner(choice).is_some() || sides.is_some_and(|all| !all.contains(&choice));
        let (message, place, help) = match refused(e, is_refused) {
            Some((choice, place)) => {
                let help = match (stack, sides, corner(choice)) {
                    ("VStack", _, Some((_, across))) => format!("Write `.{across}`"),
                    (_, Some(_), Some((up, _))) => format!("Write `.{up}`"),
                    (_, Some(sides), None) => {
                        let spacer = match (stack, choice) {
                            ("VStack" | "HStack", "top" | "leading") => ", or put a `Spacer()` after it",
                            ("VStack" | "HStack", "bottom" | "trailing") => ", or put a `Spacer()` before it",
                            _ => "",
                        };
                        format!("{} takes {}{spacer}", capitalized(&stands), told_sides(sides))
                    }
                    _ => elsewhere.to_owned(),
                };
                let message =
                    format!("`.{choice}` places a child of {}, and this stands in {stands}", stack_with(choice));
                (message, place, help)
            }
            None if e.ty == Type::BuiltIn("Alignment") => {
                let help = match stack {
                    "VStack" => "Give it a `HorizontalAlignment`, such as `.leading` or `.trailing`",
                    _ if sides.is_some() => "Give it a `VerticalAlignment`, such as `.top` or `.bottom`",
                    _ => elsewhere,
                };
                let message = format!("An `Alignment` places a child of a `ZStack`, and this stands in {stands}");
                (message, e.place, help.to_owned())
            }
            None => return,
        };
        self.error(place, message, help);
    }

    fn told_side(&mut self, e: &Expr, roots: &[Root], is_justified: bool) {
        let Some(stack) = stack_of(roots) else { return };
        let Some(sides) = sides_of(stack) else { return };
        let Some((choice, place)) = refused(e, |choice| !sides.contains(&choice)) else { return };
        let help = match (stack, corner(choice)) {
            ("VStack", Some(("bottom", side))) | ("HStack", Some((side, "trailing"))) if !is_justified => {
                format!("Write `.{side}`, and add `.justify(.end)`")
            }
            ("VStack", Some((_, side))) | (_, Some((side, _))) => format!("Write `.{side}`"),
            (_, None) => {
                let places: Vec<&str> = sides.iter().copied().filter(|side| *side != "stretch").collect();
                let justify = match (stack, choice) {
                    ("Button", _) => "",
                    _ if is_justified => "",
                    (_, "bottom" | "trailing") => ", or write `.justify(.end)`",
                    _ => ", or write `.justify(.start)`",
                };
                format!("{} takes {}{justify}", capitalized(&with_article(&quoted(stack))), told_sides(&places))
            }
        };
        let what = roots[0].within.as_ref().map_or_else(|| "this".to_owned(), |within| quoted(within));
        let message = format!(
            "`.{choice}` places the children of {}, and {what} is {}",
            stack_with(choice),
            with_article(&quoted(stack))
        );
        self.error(place, message, help);
    }

    fn told_negative(&mut self, given: &checked::Given) {
        let Value::Expr(e) = &given.value else { return };
        for one in branches(e).into_iter().filter(|one| written_size(one).is_some_and(|size| size < 0.0)) {
            let size = self.written(one.place).trim_matches(|sign: char| sign.is_whitespace() || "()-".contains(sign));
            let help = format!("Write `{size}`, or leave out `{}`", given.name);
            self.error(one.place, format!("{} is a size, and never negative", quoted(given.name)), help);
        }
    }

    fn key(&mut self, text: &str, place: Place) {
        let Err(mistake) = Press::read(text) else { return };
        let held = || [MOD].into_iter().chain(HELD.iter().map(|(name, _)| *name));
        let (message, help) = match mistake {
            KeyMistake::Unknown(name) => {
                let known = held().chain(KEYS.iter().map(|(name, _)| *name));
                let near = closest(&name, known).filter(|_| name.chars().count() > 1);
                let help = match near {
                    Some("Ctrl") => {
                        let with = |held: &str| text.replacen(&name, held, 1);
                        format!("Write `\"{}\"`, or `\"{}\"` for Cmd on a Mac", with("Ctrl"), with(MOD))
                    }
                    Some(near) => format!("Write `\"{}\"`", text.replacen(&name, near, 1)),
                    None => {
                        let keys: Vec<&str> =
                            KEYS.iter().map(|(name, _)| *name).filter(|n| !n.starts_with('F')).collect();
                        let held: Vec<&str> = held().collect();
                        let keys = keys.join(", ");
                        format!(
                            "There is any letter or sign, `F1` to `F12`, {keys}, and before them {}",
                            held.join(", ")
                        )
                    }
                };
                (format!("There is no key {}", quoted(&name)), help)
            }
            KeyMistake::OnlyHeld => {
                (format!("{} is only held, and needs a key after it", quoted(text)), format!("Write `\"{text}+F\"`"))
            }
            KeyMistake::Twice(name) => (format!("{} is there twice", quoted(&name)), "Leave one out".to_owned()),
        };
        self.error(place, message, help);
    }

    fn set_once(&mut self, set: &mut Vec<Placed<'a>>, modifier: &'a tree::Modifier, made: &Modifier) {
        let (name, given) = match made {
            Modifier::BuiltIn { name, given, .. } | Modifier::On { name, given, .. } => (*name, given),
            Modifier::Extern { .. } => return self.set_by_the_app(set, modifier),
            Modifier::Environment { .. } => return,
        };
        let of = match table::repeats(name) {
            Repeats::Always => return,
            Repeats::Never => None,
            Repeats::With(label) => match given.iter().find(|given| given.name == label).map(|given| &given.value) {
                Some(Value::Expr(Expr { kind: ExprKind::Make { choice: Some(choice), given }, .. }))
                    if given.is_empty() =>
                {
                    Some(format!(".{choice}"))
                }
                Some(Value::Expr(e)) => Some(format!("{:?}", without_place(e))),
                Some(Value::Binding(target)) => Some(format!("{target:?}")),
                None => assumed(name, label),
            },
        };
        let written: Vec<&'static str> = given.iter().map(|given| given.name).collect();
        let sets: Vec<Property<'static>> = table::sets(name, &written).into_iter().map(|set| set.property).collect();
        let mut twice: Vec<(Property<'static>, &'a str, Place)> = Vec::new();
        for property in &sets {
            let first = set.iter().find(|first| first.property == *property && first.of == of);
            twice.extend(first.map(|first| (*property, first.name, first.place)));
        }
        if let Some((property, first, first_place)) = twice.first().copied() {
            let before = set.iter().filter(|one| one.place == first_place).count();
            let is_whole = first == modifier.name.text && twice.len() == sets.len() && before == sets.len();
            let one_call = set.iter().find(|one| one.place == first_place).is_some_and(|one| {
                let both: Vec<&str> = one.written.iter().chain(&written).copied().collect();
                table::modifier(name).is_some_and(|entry| can_take(entry, &both))
            });
            self.set_twice(property, first, first_place, modifier, is_whole, one_call);
        }
        let (name, place) = (modifier.name.text.as_str(), modifier.place);
        set.extend(sets.into_iter().map(|property| {
            let (of, written) = (of.clone(), written.clone());
            Placed { property, of, name, written, place }
        }));
    }

    fn set_by_the_app(&mut self, set: &mut Vec<Placed<'a>>, modifier: &'a tree::Modifier) {
        let name = modifier.name.text.as_str();
        if let Some(first) = set.iter().find(|first| first.name == name) {
            let first = first.place;
            let twice = Mistake::error(modifier.name.place, format!("{} is set twice on this view", quoted(name)));
            self.fail(twice.help("Leave one out").note(first, "It is set here first"));
        }
        let property = Property { of: "", part: "" };
        set.push(Placed { property, of: None, name, written: Vec::new(), place: modifier.place });
    }

    fn set_twice(
        &mut self,
        property: Property,
        first: &str,
        first_place: Place,
        modifier: &'a tree::Modifier,
        is_whole: bool,
        one_call: bool,
    ) {
        let name = modifier.name.text.as_str();
        let part = match property.part {
            "" => String::new(),
            part => format!("The {} of ", in_words(part)),
        };
        let (what, help) = if is_whole || part.is_empty() {
            (quoted(property.of), "Leave one out".to_owned())
        } else {
            let of = if property.of == "font" { "the font".to_owned() } else { quoted(property.of) };
            let help = if first == name && !one_call {
                "Leave it out of one of them".to_owned()
            } else if first == name {
                let written = |place: Place| {
                    let text = self.written(place).trim().trim_start_matches('.');
                    text.split_once('(').and_then(|(_, rest)| rest.strip_suffix(')')).unwrap_or("…")
                };
                let (one, other) = (written(first_place), written(modifier.place));
                format!("Write one: `.{name}({one}, {other})`")
            } else {
                let short = [first, name].into_iter().find(|name| *name != property.of).unwrap_or(first);
                format!("Leave out `.{short}()`")
            };
            (format!("{part}{of}"), help)
        };
        let mistake = Mistake::error(modifier.name.place, format!("{what} is set twice on this view"));
        self.fail(mistake.help(help).note(first_place, "It is set here first"));
    }

    fn of_the_app(&mut self, modifier: &'a tree::Modifier) -> Option<Modifier> {
        let name = &modifier.name;
        match self.world.meaning(self.file, &name.text) {
            Some(Meaning::Extern(id)) if self.world.externs[id].kind == CodeKind::Modifier => {
                let entry = &self.world.externs[id];
                let shown = format!("`.{}`", name.text);
                if let Some(block) = &modifier.block {
                    self.error(block.place, format!("{shown} takes no block"), format!("Write `.{}(…)`", name.text));
                    return None;
                }
                let candidate = Candidate { form: 0, takes: Takes::parameters(&entry.parameters) };
                let args = Arg::all(&modifier.arguments);
                let matched = self.matched(&shown, vec![candidate], &args, Ties::default(), name.place)?;
                let given = self.by_place(matched.given, entry.parameters.len());
                return Some(Modifier::Extern { modifier: ExternId(id as u32), given, place: modifier.place });
            }
            Some(Meaning::Refused) => return None,
            _ => {}
        }
        let known = table::MODIFIERS.iter().map(|entry| entry.name);
        let near = closest(&name.text, known).map(str::to_owned);
        self.unknown(name.place, Part::Modifier, &name.text, near);
        self.asked_inside(&modifier.arguments, modifier.block.as_ref());
        None
    }

    fn no_place(&mut self, entry: &Entry, odd: &Root, roots: &[Root], name: &Name) {
        let shown = quoted(&format!(".{}", entry.name));
        let (message, help) = match &odd.within {
            Some(component) => {
                let right = roots.iter().find(|root| entry.fits(root.view));
                let help = match right {
                    Some(root) => format!("Put it on the `{}` in {component}", root.view),
                    None => format!("Put it on a view in {component}"),
                };
                (format!("{shown} doesn't go on the `{}` that {component} can show", odd.view), help)
            }
            None => {
                let mut on: Vec<&str> = Vec::new();
                for view in entry.forms.iter().flat_map(|form| form.on).filter(|view| **view != "*") {
                    if !on.contains(view) {
                        on.push(view);
                    }
                }
                let help = if on.is_empty() || on == ["Span"] {
                    "Put it on a view beside or around it".to_owned()
                } else {
                    format!(
                        "It goes on {}",
                        listed(on.into_iter().map(|view| if view == "for" { "a for" } else { view }))
                    )
                };
                (format!("{shown} doesn't go on `{}`", odd.view), help)
            }
        };
        self.error(name.place, message, help);
    }
}

fn assumed(name: &str, label: &str) -> Option<String> {
    let mut arguments = table::modifier(name)?.forms.iter().flat_map(|form| form.arguments);
    match arguments.find(|argument| argument.name == label)?.default {
        table::Default::Value(value) => Some(value.to_owned()),
        _ => None,
    }
}

fn can_take(entry: &Entry, both: &[&str]) -> bool {
    let is_once = both.iter().enumerate().all(|(i, name)| !both[..i].contains(name));
    let has = |form: &Form, name: &str| {
        form.arguments.iter().any(|argument| argument.name == name) || entry.states.contains(&name)
    };
    is_once && entry.forms.iter().any(|form| both.iter().all(|name| has(form, name)))
}

fn without_place(e: &Expr) -> Expr {
    let mut e = e.clone();
    e.place = Place::default();
    if let ExprKind::Make { given, .. } = &mut e.kind {
        for one in given {
            if let Value::Expr(value) = &mut one.value {
                *value = without_place(value);
            }
        }
    }
    e
}

fn in_words(part: &str) -> String {
    let mut words = String::new();
    for c in part.chars() {
        if c.is_uppercase() {
            words.push(' ');
        }
        words.extend(c.to_lowercase());
    }
    words
}

fn written_size(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Pixels(n) | ExprKind::Percent(n) => Some(*n),
        ExprKind::Unary(UnaryOp::Neg, of) => written_size(of).map(|n| -n),
        _ => written_number(e),
    }
}

fn written_number(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Number(n) => Some(*n),
        ExprKind::Int(n) => Some(*n as f64),
        ExprKind::Unary(UnaryOp::Neg, of) => written_number(of).map(|n| -n),
        _ => None,
    }
}
