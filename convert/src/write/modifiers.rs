use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, Block, BlockBody, CodeKind, Constant, Expr, ExprKind, Modifier, Statement,
    UnaryOp,
};
use loom_compiler::next::table;
use loom_page::PropKey;

use super::Writer;
use super::make::{self, labelled, made, plain};
use super::names::Holder;
use super::props::{Given, Prop, Props, parts};
use super::usual::Usual;
use crate::know::ty::Ty;
use crate::old::tree::{self, ExprKind as Old};
use crate::report::Level;

const SHADES: &str = "a shadow, a line or a color";
const HOLD_NOTHING: &[&str] =
    &["Text", "Rectangle", "Circle", "Path", "Image", "Spacer", "Divider", "Toggle", "Slider", "Progress", "TextField"];
const DREW_NOTHING: &str =
    "a gradient without `colors:` drew nothing: write .background(.linear([…])) if you meant one";
const MISSING: &str = "a modifier that the new language doesn't have";
const WITHOUT: &str = "a modifier without a new form";

const SIDES: &[(PropKey, &str)] = &[
    (PropKey::Padding, ""),
    (PropKey::PaddingH, "h"),
    (PropKey::PaddingV, "v"),
    (PropKey::PaddingTop, "top"),
    (PropKey::PaddingBottom, "bottom"),
    (PropKey::PaddingLeading, "leading"),
    (PropKey::PaddingTrailing, "trailing"),
];
const EDGES: &[(PropKey, &str)] = &[
    (PropKey::Margin, ""),
    (PropKey::MarginH, "h"),
    (PropKey::MarginV, "v"),
    (PropKey::MarginTop, "top"),
    (PropKey::MarginBottom, "bottom"),
    (PropKey::MarginLeading, "leading"),
    (PropKey::MarginTrailing, "trailing"),
];
const EVENTS: &[(PropKey, &str, &str)] = &[
    (PropKey::OnTap, "onTap", "onTap"),
    (PropKey::OnDoubleTap, "onDoubleTap", "onDoubleTap"),
    (PropKey::OnLongPress, "onLongPress", "onLongPress"),
    (PropKey::OnPress, "onPress", "onPress"),
    (PropKey::OnHover, "onHover", "onHover"),
    (PropKey::OnDrag, "onDrag", "onDrag"),
    (PropKey::OnMagnify, "onMagnify", "onPinch"),
    (PropKey::OnRotate, "onRotate", "onRotate"),
    (PropKey::OnMenu, "onMenu", "onMenu"),
    (PropKey::OnScroll, "onScroll", "onScroll"),
    (PropKey::OnFocus, "onFocus", "onFocus"),
    (PropKey::OnLink, "onLink", "onLink"),
    (PropKey::OnChange, "onChange", "onChange"),
    (PropKey::OnMove, "onMove", "onMove"),
    (PropKey::OnPage, "onPage", "onPage"),
    (PropKey::OnReveal, "onReveal", "onReveal"),
    (PropKey::OnAccessibilityPress, "onAccessibilityPress", "onAccessibilityPress"),
];
const FLAGS: &[(PropKey, &str)] = &[
    (PropKey::Hidden, "hidden"),
    (PropKey::Disabled, "disabled"),
    (PropKey::TakesFocus, "focusable"),
    (PropKey::Elastic, "elastic"),
    (PropKey::Compact, "compact"),
    (PropKey::RevealsSpoilers, "revealsSpoilers"),
    (PropKey::Selectable, "selectable"),
    (PropKey::MoveHandle, "moveHandle"),
];
const FIXED: &[(PropKey, &str)] = &[
    (PropKey::Underline, "underline"),
    (PropKey::Strikethrough, "strikethrough"),
    (PropKey::Clip, "clip"),
    (PropKey::Secure, "secure"),
];

#[derive(Default)]
struct Made {
    all: Vec<Modifier>,
    told: Vec<String>,
}

impl Made {
    fn add(&mut self, name: &str, arguments: Vec<Argument>, place: Place) {
        self.all.push(Modifier { name: make::name(name), arguments, block: None, place });
    }
}

pub fn is_constant(given: &Given) -> Option<bool> {
    match given {
        Given::Yes => Some(true),
        Given::One(e) => match e.kind {
            Old::Bool(value) => Some(value),
            Old::Number(n, _) => Some(n != 0.0),
            Old::Nil => Some(false),
            _ => None,
        },
        _ => None,
    }
}

pub fn is_nil(given: &Given) -> bool {
    matches!(given, Given::One(tree::Expr { kind: Old::Nil, .. }))
}

pub fn word<'e>(given: &'e Given) -> Option<&'e str> {
    match given {
        Given::Word(word) => Some(word),
        Given::One(e) => match &e.kind {
            Old::Text(text) => Some(text),
            Old::Case(name, None) => Some(&name.text),
            _ => None,
        },
        _ => None,
    }
}

pub fn is_infinite(given: &Given) -> bool {
    let is_word = word(given).is_some_and(|word| matches!(word, "infinity" | "fill" | "inf"));
    is_word || matches!(given, Given::One(tree::Expr { kind: Old::Infinity, .. }))
}

fn sees_through(gradient: &Expr) -> Option<bool> {
    let ExprKind::Call { arguments, .. } = &gradient.kind else { return None };
    let ArgumentValue::Value(Expr { kind: ExprKind::List(colors), .. }) = &arguments.first()?.value else {
        return None;
    };
    let mut is_clear = false;
    for color in colors {
        let ExprKind::Color(color) = &color.kind else { return None };
        is_clear |= color & 0xff != 0xff;
    }
    Some(is_clear)
}

fn is_state_role(role: &str) -> bool {
    matches!(role, "checkBox" | "checkbox" | "radioButton" | "radio" | "switch")
}

fn is_known_role(role: &tree::Expr) -> bool {
    match &role.kind {
        Old::Choose(_, a, b) => is_known_role(a) && is_known_role(b),
        Old::Nil => true,
        _ => role.text().is_some_and(|text| text != "none"),
    }
}

const SAYS_ITSELF: [&str; 3] = ["Toggle", "CheckBox", "RadioButton"];
const HOLDS_A_VALUE: [&str; 7] = ["Slider", "Segments", "ComboBox", "Progress", "Spinner", "TextField", "Surface"];

#[derive(Clone, Copy, PartialEq)]
enum State {
    Always,
    Sometimes,
    Never,
}

fn state_role(role: &tree::Expr) -> State {
    match &role.kind {
        Old::Choose(_, a, b) => match (state_role(a), state_role(b)) {
            (a, b) if a == b => a,
            _ => State::Sometimes,
        },
        _ if role.text().is_some_and(is_state_role) => State::Always,
        _ => State::Never,
    }
}

fn may_be_checked(role: &tree::Expr) -> bool {
    match &role.kind {
        Old::Choose(_, a, b) => may_be_checked(a) || may_be_checked(b),
        _ => role.text().is_some_and(is_checked_role),
    }
}

pub fn as_written(e: &tree::Expr) -> Option<String> {
    Some(match &e.kind {
        Old::Name(name) => name.clone(),
        Old::Binding(name) => name.text.clone(),
        Old::Field { of, name, .. } => format!("{}.{}", as_written(of)?, name.text),
        Old::Text(text) => format!("{text:?}"),
        Old::Number(number, _) => number.to_string(),
        Old::Bool(is) => is.to_string(),
        Old::Unary(UnaryOp::Not, of) => format!("!{}", as_written(of)?),
        Old::Binary(BinaryOp::Eq, a, b) => format!("({} == {})", as_written(a)?, as_written(b)?),
        _ => return None,
    })
}

fn is_checked_role(role: &str) -> bool {
    is_state_role(role) && !matches!(role, "radioButton" | "radio")
}

pub fn fits_a_group(modifier: &Modifier) -> bool {
    table::modifier(&modifier.name.text).is_none_or(|entry| entry.fits("Group"))
}

fn field<'e>(fields: &[(&'e str, &'e tree::Expr)], names: &[&str]) -> Option<&'e tree::Expr> {
    fields.iter().find(|(name, _)| names.contains(name)).map(|(_, e)| *e)
}

impl<'a> Writer<'a> {
    pub fn given(&mut self, prop: &Prop<'a>, want: &Ty) -> Expr {
        let usual = self.usual_of(prop.key);
        self.given_or(prop, want, usual)
    }

    fn given_or(&mut self, prop: &Prop<'a>, want: &Ty, usual: Option<Usual>) -> Expr {
        let place = prop.place;
        let bare = usual.clone().unwrap_or(Usual::Word("clear"));
        match &prop.given {
            Given::One(e) => {
                self.usual = usual;
                self.value(e, want)
            }
            Given::Word(text) => self.written(text, want, Place::default(), true),
            Given::Number(n) => make::number(*n),
            Given::Yes => make::yes(true),
            Given::Color { color, light, dark, opacity } => {
                let bare = if opacity.is_some() { bare.faded() } else { bare };
                let base = match (color, light, dark) {
                    (_, Some(light), Some(dark)) | (Some(light), None, Some(dark)) => {
                        let light = self.or_usual(light, &Ty::Color, bare.clone());
                        let dark = self.or_usual(dark, &Ty::Color, bare.clone());
                        make::call(make::named("color"), vec![labelled("light", light), labelled("dark", dark)])
                    }
                    (Some(one), ..) | (None, Some(one), None) | (None, None, Some(one)) => {
                        self.or_usual(one, &Ty::Color, bare.clone())
                    }
                    (None, None, None) => make::dot("clear"),
                };
                match opacity {
                    Some(opacity) => {
                        let opacity = self.number_or(opacity, 1);
                        make::method(base, "opacity", vec![opacity])
                    }
                    None => base,
                }
            }
            Given::Fields(_) | Given::Block { .. } => {
                self.ask(place, "a value that can't be read", &format!("write .{} by hand", prop.key.name()));
                made(ExprKind::Nil)
            }
        }
    }

    pub fn length(&mut self, prop: &Prop<'a>) -> Expr {
        let usual = self.usual_of(prop.key);
        self.length_or(prop, usual)
    }

    pub fn length_or(&mut self, prop: &Prop<'a>, usual: Option<Usual>) -> Expr {
        if let Some(text) = word(&prop.given)
            && let Some(share) = text.strip_suffix('%').and_then(|n| n.trim().parse::<f64>().ok())
        {
            return made(ExprKind::Percent(share));
        }
        if is_infinite(&prop.given) {
            let what = "there is no infinity: use .fillWidth(), .fillHeight() or a real limit";
            self.ask(prop.place, "infinity", what);
        }
        self.given_or(prop, &Ty::Number, usual)
    }

    pub fn chosen_as(&mut self, prop: &Prop<'a>, kind: &'static str) -> Expr {
        self.given(prop, &Ty::BuiltIn(kind))
    }

    pub fn collect(&mut self, modifiers: &'a [tree::Modifier], props: &mut Props<'a>) {
        let project = self.project;
        for modifier in modifiers {
            let is_app = |name: &str| project.libraries.modifier(name, |_| true).is_some();
            let is_known = |name: &str| {
                matches!(name, "padding" | "margin" | "frame" | "offset" | "scale" | "accessibility" | "border")
                    || PropKey::named(name).is_some()
            };
            if is_app(&modifier.name.text) && PropKey::named(&modifier.name.text).is_none() {
                props.unknown.push(modifier);
                continue;
            }
            if modifier.name.text == "bold" && !modifier.arguments.is_empty() {
                let what =
                    ".bold() never looked at its argument, so this is always bold: .font(weight: …) takes a choice";
                self.look(modifier.place, "a modifier that ignored its argument", what);
            }
            for part in parts(modifier, is_known) {
                props.add(part);
            }
        }
    }

    pub fn looks(&mut self, view: &str, props: &mut Props<'a>) -> Vec<Modifier> {
        let mut out = Made::default();
        view.clone_into(&mut self.view);
        if let Some((e, place)) = props.geometry.take()
            && let Some(target) = self.target(e)
        {
            let value = loom_compiler::next::syntax::ArgumentValue::Binding(target);
            out.add("geometry", vec![Argument { label: None, value }], place);
        }
        while let Some(first) = props.all.iter().min_by_key(|prop| prop.place.start) {
            let key = first.key;
            self.look_of(key, view, props, &mut out);
        }
        for modifier in std::mem::take(&mut props.unknown) {
            out.told.push(modifier.name.text.clone());
            self.unknown(modifier, &mut out);
        }
        self.control = None;
        out.all.sort_by_key(|modifier| modifier.place.start);
        self.fitting(view, out)
    }

    fn fitting(&mut self, view: &str, made: Made) -> Vec<Modifier> {
        let mut out = Vec::new();
        for modifier in made.all {
            let name = modifier.name.text.clone();
            let Some(entry) = table::modifier(&name) else {
                if !made.told.contains(&name) {
                    let what = format!("the new language has no .{name}: this page has to do without it");
                    self.ask(modifier.place, MISSING, &what);
                }
                out.push(modifier);
                continue;
            };
            if !view.is_empty() && !entry.fits(view) {
                if self.may_be_decided {
                    let what = format!(
                        "this component shows an `if`: where a call decides it, .{name} counted before, and else it \
                         did nothing. Keep it only if the page showed it"
                    );
                    self.ask(modifier.place, "a modifier on an `if` that a call decides", &what);
                    out.push(modifier);
                    continue;
                }
                if name == "moveHandle" {
                    let what = "no part of a Group, or of a component that shows an `if`, a `for` or a Group, was a \
                                handle, so the row couldn't be dragged. .moveHandle is left out, and the whole row \
                                can be dragged now: put it on a view inside";
                    self.look(modifier.place, "a handle that nothing showed", what);
                    continue;
                }
                let what = match view {
                    "Group" => {
                        format!(
                            ".{name} did nothing on a Group, or a component that shows an `if`, a `for` or a Group, \
                             and is left out"
                        )
                    }
                    _ => format!(".{name} did nothing on a {view}, and is left out"),
                };
                if modifier.block.is_some() && view == "Group" {
                    let what = format!("{what}: put it on a view around it if you meant it");
                    self.look(modifier.place, "a modifier that did nothing", &what);
                } else if modifier.block.is_some() {
                    let what = format!(".{name} doesn't go on a {view}: put it on a view around it");
                    self.ask(modifier.place, "an event that this view doesn't have", &what);
                    out.push(modifier);
                } else {
                    self.tell(modifier.place, Level::Info, "a modifier that did nothing", &what);
                }
                continue;
            }
            out.push(modifier);
        }
        out
    }

    fn unknown(&mut self, modifier: &'a tree::Modifier, out: &mut Made) {
        let name = modifier.name.text.as_str();
        let place = modifier.place;
        if let Some(known) = self.project.libraries.modifier(name, |_| true) {
            let parameters = known.parameters.clone();
            let given: Vec<&tree::Expr> = modifier.arguments.iter().filter_map(tree::Argument::expr).collect();
            let types = given.iter().enumerate().map(|(i, e)| {
                let label = parameters.get(i).cloned().unwrap_or_else(|| crate::know::argument_name(e, i));
                (label, self.ty(e))
            });
            let types = types.collect();
            self.app_function(None, name, CodeKind::Modifier, types, Ty::Unknown, place);
            let arguments = self.plain_arguments(&modifier.arguments);
            out.add(name, arguments, place);
            return;
        }
        let has_block = modifier.arguments.iter().any(|a| matches!(a.value, tree::Value::Actions(..)));
        self.ask(place, WITHOUT, &without(name));
        if has_block {
            for argument in &modifier.arguments {
                if let tree::Value::Actions(body, at) = &argument.value {
                    let block = self.block(name, body, *at);
                    out.all.push(Modifier { name: make::name(name), arguments: Vec::new(), block: Some(block), place });
                }
            }
            return;
        }
        let arguments = self.plain_arguments(&modifier.arguments);
        out.add(name, arguments, place);
    }

    fn look_of(&mut self, key: PropKey, view: &str, props: &mut Props<'a>, out: &mut Made) {
        use PropKey::*;
        if (key == FillRule && !view.is_empty()) || (key == Spacing && HOLD_NOTHING.contains(&view)) {
            let Some(prop) = props.take(key) else { return };
            let name = if key == Spacing { "spacing" } else { "fillRule" };
            let what = format!(".{name} did nothing on a {view}, and is left out");
            return self.tell(prop.place, Level::Info, "a modifier that did nothing", &what);
        }
        if key == Align && view == "Text" {
            let Some(prop) = props.take(key) else { return };
            let what = "it never moved a text in its frame: write .align on the Text if you meant that";
            return self.look(prop.place, "a modifier that did nothing", what);
        }
        if let Some((_, was, name)) = EVENTS.iter().find(|(event, ..)| *event == key) {
            let Some(prop) = props.take(key) else { return };
            return self.event_modifier(prop, was, name, view, props, out);
        }
        if let Some((_, name)) = FLAGS.iter().find(|(flag, _)| *flag == key) {
            let Some(prop) = props.take(key) else { return };
            let is_set = is_constant(&prop.given);
            if key == TakesFocus && !is_nil(&prop.given) {
                let is_heard = !matches!(view, "TextField" | "Group");
                if is_set != Some(true) && is_heard {
                    let what = "where it was false, a press left the keyboard with the app, and nothing says that \
                                now: .focusable(false) only keeps Tab from stopping there";
                    self.ask(prop.place, "a view that takes no focus", what);
                } else if view.is_empty() {
                    let what = "this did nothing unless the app gives the view: write .focusable() on it then";
                    self.ask(prop.place, "a view that takes no focus", what);
                } else if view != "Surface" {
                    let what = format!(".takesFocus did nothing on a {view}, and is left out");
                    self.tell(prop.place, Level::Info, "a modifier that did nothing", &what);
                }
            }
            let arguments = match is_set {
                _ if key == TakesFocus && (view != "Surface" || is_set == Some(false)) => return,
                Some(true) => Vec::new(),
                Some(false) if key == Elastic && is_nil(&prop.given) => return,
                Some(false) => vec![plain(make::yes(false))],
                None => vec![plain(self.given(&prop, &Ty::Bool))],
            };
            return out.add(name, arguments, prop.place);
        }
        if let Some((_, name)) = FIXED.iter().find(|(flag, _)| *flag == key) {
            let Some(prop) = props.take(key) else { return };
            return self.fixed_modifier(prop, name, out);
        }
        match key {
            Width | Height | MinWidth | MaxWidth | MinHeight | MaxHeight => self.frame(props, out),
            Padding | PaddingH | PaddingV | PaddingTop | PaddingBottom | PaddingLeading | PaddingTrailing => {
                self.room("padding", SIDES, props, out);
            }
            Margin | MarginH | MarginV | MarginTop | MarginBottom | MarginLeading | MarginTrailing => {
                self.room("margin", EDGES, props, out);
            }
            OffsetX | OffsetY => {
                self.pair("offset", &[(OffsetX, "x"), (OffsetY, "y")], props, out);
            }
            Scale | ScaleX | ScaleY | PressScale => self.scale(props, out),
            Font | FontSize | FontWeight | FontDesign | Monospaced | Italic => self.font_look(view, props, out),
            Background | HoverColor | PressColor | Gradient => self.background(view, props, out),
            Foreground | HoverTint | PressTint => self.foreground(view, props, out),
            BorderColor | BorderWidth | BorderSides | BorderBackground | HoverBorder | PressBorder | Dash | LineCap
            | LineJoin | Stroke => self.line(view, props, out),
            CornerRadius | Corners => self.corners(props, out),
            Opacity | PressOpacity => self.opacity(props, out),
            Shadow | ShadowStyle => self.shadow(props, out),
            LineHeight | LineHeightPoints => self.line_height(props, out),
            ContentInsets => self.insets(props, out),
            ScrollIndicators | ScrollerInsets => self.scroll_bar(props, out),
            Animation | ColorAnimation | Transition => self.moves_of(props, out),
            Keyframes => self.keyframes(props, out),
            AccessibilityLabel | AccessibilityRole | AccessibilityValue | AccessibilityHelp | AccessibilitySelected => {
                self.accessibility(props, out);
            }
            AccessibilityAction | OnAccessibilityAction => self.more_actions(props, out),
            FlipsForRightToLeft => {
                let Some(prop) = props.take(key) else { return };
                if view != "Image" && is_constant(&prop.given) != Some(false) {
                    let what = "only an Image turns around now: put .mirrored() on the pictures inside";
                    return self.ask(prop.place, WITHOUT, what);
                }
                self.fixed_modifier(prop, "mirrored", out);
            }
            _ => {
                let Some(prop) = props.take(key) else { return };
                self.single_modifier(prop, out);
            }
        }
    }

    fn single_modifier(&mut self, prop: Prop<'a>, out: &mut Made) {
        use PropKey::*;
        let place = prop.place;
        let mut one = |name: &str, value: Expr| out.add(name, vec![plain(value)], place);
        match prop.key {
            Tint => {
                let color = self.given(&prop, &Ty::Color);
                out.add("tint", vec![plain(color)], place);
            }
            Grow => match prop.given {
                Given::Number(_) => out.add("grow", Vec::new(), place),
                _ => {
                    let share = self.given(&prop, &Ty::Number);
                    let arguments = if share.kind == make::int(1).kind { Vec::new() } else { vec![plain(share)] };
                    out.add("grow", arguments, place);
                }
            },
            Priority => one("priority", self.given(&prop, &Ty::Number)),
            Aspect => one("aspect", self.given(&prop, &Ty::Number)),
            Rotation => one("rotation", self.given(&prop, &Ty::Number)),
            LineLimit => one("lineLimit", self.given(&prop, &Ty::Int)),
            Limit => one("limit", self.given(&prop, &Ty::Int)),
            Id => one("id", self.given(&prop, &Ty::Text)),
            Tooltip => one("tooltip", self.given(&prop, &Ty::Text)),
            MatchedGeometry => one("matchedGeometry", self.given(&prop, &Ty::Text)),
            Align if self.view == "Button" && !self.on_use => match word(&prop.given) {
                Some(side @ ("leading" | "trailing" | "left" | "right")) => {
                    let what =
                        format!(".{side} did nothing on a Button, and is left out: write .justify if you meant it");
                    self.look(place, "a side that did nothing", &what);
                }
                _ => one("align", self.chosen_as(&prop, "VerticalAlignment")),
            },
            Align if self.view == "VStack" => one("align", self.chosen_as(&prop, "HorizontalAlignment")),
            Align if matches!(&*self.view, "HStack" | "Button") => {
                one("align", self.chosen_as(&prop, "VerticalAlignment"));
            }
            Align => one("align", self.chosen_as(&prop, "Alignment")),
            AlignSelf if is_nil(&prop.given) && !self.on_use => {}
            AlignSelf => {
                let value = self.chosen_as(&prop, "alignSelf");
                let is_side = word(&prop.given).is_some_and(|side| !matches!(side, "center" | "middle"));
                let is_middle = |e: &Expr| e.kind == make::dot("center").kind;
                let follows = matches!(&self.holder, Holder::Stack(_, Some(align)) if is_middle(align));
                if self.on_use || !(is_side && follows && is_middle(&value)) {
                    one("alignSelf", value);
                }
            }
            Justify if matches!(word(&prop.given), Some("center" | "middle")) => {}
            Justify => one("justify", self.chosen_as(&prop, "Justify")),
            Truncation => one("truncation", self.chosen_as(&prop, "Truncation")),
            TextAlign => one("textAlign", self.chosen_as(&prop, "TextAlign")),
            ContentMode => one("fit", self.chosen_as(&prop, "Fit")),
            LayoutDirection => one("direction", self.chosen_as(&prop, "Direction")),
            Cursor => one("cursor", self.chosen_as(&prop, "Cursor")),
            Anchor => {
                let value = match &prop.given {
                    Given::Fields(fields) => {
                        let (x, y) = (field(fields, &["x"]), field(fields, &["y"]));
                        self.anchor(x, y, place)
                    }
                    Given::One(tree::Expr { kind: Old::List(items), .. }) if items.len() == 2 => {
                        self.anchor(Some(&items[0]), Some(&items[1]), place)
                    }
                    _ => self.chosen_as(&prop, "Alignment"),
                };
                one("anchor", value);
            }
            Transform => {
                let value = match &prop.given {
                    Given::Fields(fields) => match field(fields, &["matrix", "value"]) {
                        Some(e) => self.value(e, &Ty::list(Ty::Number)),
                        None => {
                            self.ask(place, WITHOUT, "a transform needs a list of 6 or 16 numbers");
                            return;
                        }
                    },
                    _ => self.given(&prop, &Ty::list(Ty::Number)),
                };
                one("transform", value);
            }
            Sticky => match (is_constant(&prop.given), word(&prop.given)) {
                (Some(true), _) => {
                    out.add("sticky", Vec::new(), place);
                    let what = "it stays for its whole list now: put it and its rows into a Group, \
                                so that the next one pushes it away";
                    self.look(place, "a sticky row", what);
                }
                (Some(false), _) => {}
                (None, Some("fixed")) => {
                    self.ask(
                        place,
                        "a sticky row",
                        "sticky(\"fixed\") goes: put the row and what it is for in a Group",
                    );
                }
                _ => {
                    let value = self.given(&prop, &Ty::Bool);
                    self.ask(place, "a sticky row", ".sticky() takes no condition: use `if` around the row");
                    one("sticky", value);
                }
            },
            MoveDisabled => {
                let value = self.given(&prop, &Ty::Bool);
                one("movable", make::not(value));
            }
            ContentTransition => self.text_transition(&prop, out),
            Reveal => {
                let Given::Fields(fields) = &prop.given else { return };
                let mut arguments = Vec::new();
                for (label, e) in fields {
                    let want = match *label {
                        "leading" | "trailing" => Ty::list(Ty::BuiltIn("RevealAction")),
                        "surface" => Ty::Color,
                        "style" => Ty::Text,
                        _ => Ty::Number,
                    };
                    arguments.push(labelled(label, self.value(e, &want)));
                }
                out.add("reveal", arguments, place);
            }
            key => {
                let name = key.name();
                out.told.push(name.to_owned());
                self.ask(place, WITHOUT, &without(name));
                let arguments = match &prop.given {
                    Given::Yes => Vec::new(),
                    Given::Fields(fields) => fields.iter().map(|(label, e)| labelled(label, self.natural(e))).collect(),
                    Given::Block { body, place: at, .. } => {
                        let block = self.block(name, body, *at);
                        out.all.push(Modifier {
                            name: make::name(name),
                            arguments: Vec::new(),
                            block: Some(block),
                            place,
                        });
                        return;
                    }
                    _ => vec![plain(self.given(&prop, &Ty::Unknown))],
                };
                out.add(name, arguments, place);
            }
        }
    }

    fn event_modifier(
        &mut self,
        prop: Prop<'a>,
        was: &'static str,
        name: &str,
        view: &str,
        props: &mut Props<'a>,
        out: &mut Made,
    ) {
        let place = prop.place;
        let Given::Block { body, place: at, is_exclusive } = prop.given else {
            self.ask(place, "an action that can't be read", &format!("write .{name} {{ … }} by hand"));
            return;
        };
        let name = match (was, view) {
            ("onTap", "TextField") => "onSubmit",
            _ => name,
        };
        let mut arguments = Vec::new();
        if is_exclusive {
            arguments.push(labelled("exclusive", make::yes(true)));
        }
        let (block, is_latest) = self.latest_block(was, body, at);
        if is_latest {
            arguments.push(labelled("latest", make::yes(true)));
        }
        if was == "onTap" {
            self.lifted(props);
        }
        out.all.push(Modifier { name: make::name(name), arguments, block: Some(block), place });
    }

    fn lifted(&mut self, props: &mut Props<'a>) {
        if let Some(prop) = props.take(PropKey::TapOnPress)
            && is_constant(&prop.given) != Some(false)
        {
            self.ask(prop.place, WITHOUT, &without("tapOnPress"));
        }
    }

    pub fn latest_block(&mut self, event: &str, body: &'a [tree::Statement], place: Place) -> (Block, bool) {
        let is_latest = body.first().is_some_and(is_cancel);
        let was = std::mem::replace(&mut self.is_latest, is_latest);
        let block = self.block(event, body, place);
        self.is_latest = was;
        (block, is_latest)
    }

    fn fixed_modifier(&mut self, prop: Prop<'a>, name: &str, out: &mut Made) {
        match is_constant(&prop.given) {
            Some(true) => out.add(name, Vec::new(), prop.place),
            Some(false) => {}
            None => {
                let value = self.given(&prop, &Ty::Bool);
                let what = format!(".{name}() takes no condition: write the view twice, in an `if` and its `else`");
                self.ask(prop.place, "a modifier with a condition", &what);
                out.add(name, vec![plain(value)], prop.place);
            }
        }
    }

    fn frame(&mut self, props: &mut Props<'a>, out: &mut Made) {
        use PropKey::*;
        let first = props.all.iter().filter(|p| FRAMES.iter().any(|(key, _)| *key == p.key)).map(|p| p.place);
        let place = first.min_by_key(|place| place.start).unwrap_or_default();
        let mut arguments = Vec::new();
        for (most, exact, name, what) in [
            (MaxWidth, Width, "fillWidth", "a width beside .fillWidth()"),
            (MaxHeight, Height, "fillHeight", "a height beside .fillHeight()"),
        ] {
            let is_filling = |prop: Option<&Prop>| prop.is_some_and(|prop| is_infinite(&prop.given));
            let (fills, is_exact) = (is_filling(props.find(most)), is_filling(props.find(exact)));
            if !fills && !is_exact {
                continue;
            }
            let taken = if fills { props.take(most) } else { props.take(exact) };
            let at = taken.map(|prop| prop.place).unwrap_or_default();
            if fills && let Some(prop) = props.take(exact) {
                self.look(prop.place, what, "the view fills its stack, so its own size is left out");
            }
            out.add(name, Vec::new(), at);
        }
        for (key, label) in FRAMES {
            if let Some(prop) = props.take(*key) {
                arguments.push(labelled(label, self.length(&prop)));
            }
        }
        if !arguments.is_empty() {
            out.add("frame", arguments, place);
        }
    }

    fn room(&mut self, name: &str, keys: &[(PropKey, &str)], props: &mut Props<'a>, out: &mut Made) {
        let mut kept: Vec<Prop<'a>> = Vec::new();
        let rank = |key: PropKey| keys.iter().position(|(known, _)| *known == key);
        let covers = |by: usize, at: usize| match by {
            0 => true,
            1 => at == 1 || at > 4,
            2 => at == 2 || matches!(at, 3 | 4),
            by => by == at,
        };
        let is_ours = |prop: &Prop| rank(prop.key).is_some();
        while let Some(at) = props.all.iter().position(is_ours) {
            let prop = props.all.remove(at);
            let own = rank(prop.key).unwrap_or_default();
            kept.retain(|known| !covers(own, rank(known.key).unwrap_or_default()));
            kept.push(prop);
        }
        let place = kept.iter().map(|prop| prop.place).min_by_key(|place| place.start).unwrap_or_default();
        kept.sort_by_key(|prop| rank(prop.key));
        let arguments = kept.iter().map(|prop| {
            let value = self.length(prop);
            match keys[rank(prop.key).unwrap_or_default()].1 {
                "" => plain(value),
                label => labelled(label, value),
            }
        });
        let arguments = arguments.collect();
        out.add(name, arguments, place);
    }

    fn pair(&mut self, name: &str, keys: &[(PropKey, &str)], props: &mut Props<'a>, out: &mut Made) {
        let mut arguments = Vec::new();
        let mut place = Place::default();
        for (key, label) in keys {
            let Some(prop) = props.take(*key) else { continue };
            place = first_of(place, prop.place);
            arguments.push(labelled(label, self.length(&prop)));
        }
        out.add(name, arguments, place);
    }

    fn scale(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (all, x, y) = (props.take(PropKey::Scale), props.take(PropKey::ScaleX), props.take(PropKey::ScaleY));
        let press = props.take(PropKey::PressScale);
        let place = [&all, &x, &y, &press].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let mut arguments = Vec::new();
        if x.is_some() || y.is_some() {
            for (label, prop) in [("x", &x), ("y", &y)] {
                let value = match (&all, prop) {
                    (Some(all), Some(prop)) => {
                        let (a, b) = (self.given(all, &Ty::Number), self.given(prop, &Ty::Number));
                        made(ExprKind::Binary(BinaryOp::Mul, Box::new(a), Box::new(b)))
                    }
                    (Some(one), None) | (None, Some(one)) => self.given(one, &Ty::Number),
                    (None, None) => continue,
                };
                arguments.push(labelled(label, value));
            }
        } else {
            let value = all.as_ref().map_or_else(|| make::int(1), |all| self.given(all, &Ty::Number));
            arguments.push(plain(value));
        }
        if let Some(press) = press {
            let value = self.given(&press, &Ty::Number);
            let value = match &all {
                Some(all) => {
                    let all = self.given(all, &Ty::Number);
                    made(ExprKind::Binary(BinaryOp::Mul, Box::new(all), Box::new(value)))
                }
                None => value,
            };
            arguments.push(labelled("press", value));
        }
        out.add("scale", arguments, place);
    }

    fn font_look(&mut self, view: &str, props: &mut Props<'a>, out: &mut Made) {
        use PropKey::*;
        let mut place = Place::default();
        let mut take = |key: PropKey| {
            let prop = props.take(key)?;
            place = first_of(place, prop.place);
            Some(prop)
        };
        let (mut named, size, weight) = (take(Font), take(FontSize), take(FontWeight));
        let (mut design, mono, italic) = (take(FontDesign), take(Monospaced), take(Italic));
        if let Some(mono) = &mono
            && is_constant(&mono.given) == Some(false)
        {
            design.take_if(|design| matches!(word(&design.given), Some("mono" | "monospaced")));
        } else if mono.as_ref().is_some_and(|mono| word(&mono.given) != Some("digits"))
            && let Some(prop) = &design
            && !matches!(word(&prop.given), Some("mono" | "monospaced" | "monospace" | "default" | "standard"))
        {
            let what = "a font has one design now: this one was monospaced too, and is only that one now";
            self.look(prop.place, "a font with two designs", what);
        }
        let is_text = matches!(view, "Text" | "Span");
        let is_bold = weight.as_ref().is_some_and(|prop| word(&prop.given) == Some("bold"));
        let is_italic = italic.as_ref().is_some_and(|prop| is_constant(&prop.given) == Some(true));
        let has_other = named.is_some() || size.is_some() || design.is_some() || mono.is_some();
        let is_size = |prop: &Prop| matches!(&prop.given, Given::One(e) if matches!(e.kind, Old::Number(..)));
        if props.is_titled
            && let Some(prop) = named.take_if(|prop| is_size(prop))
        {
            let what = "a button's title kept its size with .font(14): write .font(size: 14) if you meant that";
            self.look(prop.place, "a modifier that did nothing", what);
        }
        if is_text && !has_other && (weight.is_none() || is_bold) && (italic.is_none() || is_italic) {
            for (name, prop) in [("bold", &weight), ("italic", &italic)] {
                if let Some(prop) = prop {
                    out.add(name, Vec::new(), prop.place);
                }
            }
            return;
        }
        let mut arguments = Vec::new();
        let mut has_size = false;
        if let Some(prop) = &named {
            let is_size = match &prop.given {
                Given::One(e) => self.ty(e).is_numeric() || matches!(e.kind, Old::Number(..)),
                _ => false,
            };
            if is_size && size.is_none() {
                let usual = self.usual_of(FontSize);
                arguments.push(plain(self.given_or(prop, &Ty::Number, usual)));
                has_size = true;
            } else if !is_size {
                arguments.push(plain(self.given(prop, &Ty::Font)));
            }
        }
        if let Some(prop) = size.filter(|_| !has_size) {
            let usual = match named {
                Some(_) => Some(Usual::Unwritten("the size of its font")),
                None => self.usual_of(FontSize),
            };
            arguments.push(labelled("size", self.given_or(&prop, &Ty::Number, usual)));
        }
        if let Some(prop) = &weight {
            let is_number = matches!(&prop.given, Given::One(e) if self.ty(e).is_numeric());
            let want = if is_number { Ty::Int } else { Ty::BuiltIn("FontWeight") };
            arguments.push(labelled("weight", self.given(prop, &want)));
        }
        if let Some(prop) = &italic {
            arguments.push(labelled("italic", self.given(prop, &Ty::Bool)));
        }
        let mut digits = None;
        if let Some(prop) = &mono {
            if word(&prop.given) == Some("digits") {
                digits = Some(make::dot("equal"));
            } else if is_constant(&prop.given) == Some(true) {
                arguments.push(labelled("design", make::dot("monospaced")));
            } else if is_constant(&prop.given).is_none() {
                let value = self.given(prop, &Ty::Bool);
                let other = design.as_ref().map(|design| self.chosen_as(design, "FontDesign"));
                let other = other.unwrap_or_else(|| make::dot("standard"));
                let value = super::exprs::choose(value, make::dot("monospaced"), other, Place::default());
                arguments.push(labelled("design", value));
            }
        }
        let has_design = arguments.iter().any(|a| a.label.as_ref().is_some_and(|label| label.text == "design"));
        if let Some(prop) = design.filter(|_| !has_design) {
            arguments.push(labelled("design", self.chosen_as(&prop, "FontDesign")));
        }
        arguments.extend(digits.map(|digits| labelled("digits", digits)));
        if !arguments.is_empty() {
            out.add("font", arguments, place);
        }
    }

    fn states(
        &mut self,
        keys: [(PropKey, &str); 2],
        without: Option<&Expr>,
        props: &mut Props<'a>,
        place: &mut Place,
    ) -> Vec<Argument> {
        let mut out = Vec::new();
        for (key, label) in keys {
            if let Some(prop) = props.take(key) {
                *place = first_of(*place, prop.place);
                let usual = without.map_or(Usual::Word("clear"), |plain| Usual::Is(plain.clone()));
                out.push(labelled(label, self.given_or(&prop, &Ty::Color, Some(usual))));
            }
        }
        out
    }

    fn background(&mut self, view: &str, props: &mut Props<'a>, out: &mut Made) {
        let mut place = Place::default();
        let color = props.take(PropKey::Background);
        let gradient = props.take(PropKey::Gradient);
        for prop in [&color, &gradient].into_iter().flatten() {
            place = first_of(place, prop.place);
        }
        let over = gradient.as_ref().and_then(|gradient| self.gradient(gradient));
        if props.is_titled
            && color.is_none()
            && let (Some(gradient), Some(over)) = (&gradient, &over)
            && sees_through(over) != Some(false)
        {
            let what = "a button with a title had its own color behind the gradient, and it has only the gradient now";
            self.look(gradient.place, "a gradient over a color", what);
        }
        if let (Some(gradient), Some(_), Some(over)) = (&gradient, &color, &over) {
            match sees_through(over) {
                Some(false) => {}
                Some(true) => {
                    let what = "a color was behind this gradient and showed through it: put a view with it behind";
                    self.ask(gradient.place, "a gradient over a color", what);
                }
                None => {
                    let what = "a color was behind this gradient, and is left out: it showed only where a color of \
                                the gradient is clear";
                    self.look(gradient.place, "a gradient over a color", what);
                }
            }
        }
        let paint = over.or_else(|| color.as_ref().map(|color| self.given(color, &Ty::Color)));
        let is_shape = matches!(view, "Rectangle" | "Circle" | "Path");
        let states = [(PropKey::HoverColor, "hover"), (PropKey::PressColor, "press")];
        let states = self.states(states, paint.as_ref(), props, &mut place);
        if is_shape && states.is_empty() {
            let inside = props.take(PropKey::Foreground);
            if color.is_none()
                && let (Some(gradient), Some(_), Some(over)) = (&gradient, inside, &paint)
            {
                if view == "Path" {
                    let what = "a path had its color over the gradient: write two paths, one on the other";
                    self.ask(gradient.place, "a gradient over a color", what);
                } else if sees_through(over) != Some(false) {
                    let what = "a color was behind this gradient, and is left out: it showed only where a color of \
                                the gradient is clear";
                    self.look(gradient.place, "a gradient over a color", what);
                }
            }
            let Some(paint) = paint else { return };
            return out.add("fill", vec![plain(paint)], place);
        }
        let paint = match (paint, view) {
            (Some(paint), _) => paint,
            (None, _) if props.is_titled => self.written("accent", &Ty::Color, place, true),
            (None, "TextField") => self.written("surface", &Ty::Color, place, true),
            (None, "Divider") => self.written("separator", &Ty::Color, place, true),
            _ => make::dot("clear"),
        };
        out.add("background", std::iter::once(plain(paint)).chain(states).collect(), place);
    }

    fn foreground(&mut self, view: &str, props: &mut Props<'a>, out: &mut Made) {
        let is_shape = matches!(view, "Rectangle" | "Circle" | "Path");
        if is_shape && (props.has(PropKey::Background) || props.has(PropKey::Gradient)) {
            self.background(view, props, out);
            for key in [PropKey::Foreground, PropKey::HoverTint, PropKey::PressTint] {
                props.take(key);
            }
            return;
        }
        let mut place = Place::default();
        let color = props.take(PropKey::Foreground);
        if let Some(prop) = &color {
            place = prop.place;
        }
        let states = [(PropKey::HoverTint, "hover"), (PropKey::PressTint, "press")];
        let paint = color.map(|color| self.given(&color, &Ty::Color));
        let states = self.states(states, paint.as_ref(), props, &mut place);
        if is_shape {
            if let Some(paint) = paint {
                out.add("fill", vec![plain(paint)], place);
            }
            return;
        }
        let paint = match paint {
            Some(paint) => paint,
            None if props.is_titled => self.written("accentText", &Ty::Color, place, true),
            None => {
                let what = "it takes a color for hover: or press: only beside the plain one: add that first";
                self.ask(place, "a color only for the pointer", what);
                make::dot("clear")
            }
        };
        out.add("foreground", std::iter::once(plain(paint)).chain(states).collect(), place);
    }

    fn anchor(&mut self, x: Option<&tree::Expr>, y: Option<&tree::Expr>, place: Place) -> Expr {
        if x.is_none() || y.is_none() {
            let what = "an anchor with only one of x: and y: did nothing, so it stays in the center";
            self.look(place, "a word that did nothing", what);
            return make::dot("center");
        }
        let one = |e: Option<&tree::Expr>| match e.map(|e| &e.kind) {
            None => Some(1),
            Some(Old::Number(n, _)) => [0.0, 0.5, 1.0].iter().position(|known| known == n),
            Some(_) => None,
        };
        const PLACES: [[&str; 3]; 3] = [
            ["topLeading", "top", "topTrailing"],
            ["leading", "center", "trailing"],
            ["bottomLeading", "bottom", "bottomTrailing"],
        ];
        if let (Some(x), Some(y)) = (one(x), one(y)) {
            return make::dot(PLACES[y][x]);
        }
        self.ask(place, "an anchor between two places", "an anchor is one of nine places now: choose the nearest");
        make::dot("center")
    }

    fn point(&mut self, x: Option<&tree::Expr>, y: Option<&tree::Expr>) -> Expr {
        let mut one = |e: Option<&tree::Expr>| e.map_or_else(|| make::number(0.5), |e| self.number(e));
        let (x, y) = (one(x), one(y));
        make::call(make::named("Point"), vec![labelled("x", x), labelled("y", y)])
    }

    fn corner(&mut self, e: &tree::Expr) -> Expr {
        match &e.kind {
            Old::Text(_) | Old::Case(..) => self.value(e, &Ty::BuiltIn("Alignment")),
            Old::List(items) if items.len() == 2 => self.point(items.first(), items.get(1)),
            Old::Record(entries) => {
                let find = |wanted: &str| {
                    entries.iter().find_map(|entry| match entry {
                        tree::Entry::Field { name, value } if name.text == wanted => Some(value),
                        _ => None,
                    })
                };
                self.point(find("x"), find("y"))
            }
            _ => self.natural(e),
        }
    }

    fn gradient(&mut self, prop: &Prop<'a>) -> Option<Expr> {
        let place = prop.place;
        let fields: Vec<(&str, &tree::Expr)> = match &prop.given {
            Given::Fields(fields) => fields.clone(),
            Given::One(e) => match &e.kind {
                Old::Record(entries) => entries
                    .iter()
                    .filter_map(|entry| match entry {
                        tree::Entry::Field { name, value } => Some((name.text.as_str(), value)),
                        tree::Entry::Spread(_) => None,
                    })
                    .collect(),
                Old::List(_) => {
                    self.look(place, "a modifier that did nothing", DREW_NOTHING);
                    return None;
                }
                _ => {
                    let what = "a gradient that comes from a value: write .linear([colors]) here";
                    self.ask(place, "a gradient from a value", what);
                    return None;
                }
            },
            _ => return None,
        };
        let Some(colors) = field(&fields, &["colors"]) else {
            self.look(place, "a modifier that did nothing", DREW_NOTHING);
            return None;
        };
        let mut arguments = vec![plain(self.or_usual(colors, &Ty::list(Ty::Color), Usual::Word("clear")))];
        let stops = field(&fields, &["stops", "locations"]);
        let stops = stops.map(|e| labelled("stops", self.value(e, &Ty::list(Ty::Number))));
        let given = field(&fields, &["type"]);
        let kind = given.and_then(|e| {
            e.text().or(match &e.kind {
                Old::Case(name, None) => Some(name.text.as_str()),
                _ => None,
            })
        });
        if let (Some(given), None) = (given, kind) {
            let what = "one gradient can't change its kind: choose between .linear(…), .radial(…) and .conic(…) here";
            self.ask(given.place, "a gradient that changes its kind", what);
        }
        let center = field(&fields, &["center"]);
        let name = match kind {
            Some("radial") => {
                if let Some(center) = center {
                    arguments.push(labelled("center", self.corner(center)));
                }
                "radial"
            }
            Some("conic") => {
                if center.is_some() {
                    let what = "a .conic gradient always turns around the middle: this one had another center";
                    self.ask(place, "a conic gradient with a center", what);
                }
                if let Some(start) = field(&fields, &["startAngle"]) {
                    arguments.push(labelled("start", self.number_or(start, 0)));
                }
                "conic"
            }
            _ => {
                let ends = (field(&fields, &["start"]), field(&fields, &["end"]));
                let is_named =
                    |e: Option<&tree::Expr>| e.is_some_and(|e| matches!(e.kind, Old::Text(_) | Old::Case(..)));
                if is_named(ends.0) || is_named(ends.1) {
                    let what = "start: and end: took numbers only, so this ran from top to bottom, and still does: \
                                write from: and to: if you meant them";
                    self.look(place, "a word that did nothing", what);
                } else if let (Some(from), Some(to)) = ends {
                    arguments.extend(stops.clone());
                    arguments.push(labelled("from", self.corner(from)));
                    arguments.push(labelled("to", self.corner(to)));
                    return Some(make::choice("linear", arguments));
                }
                if let Some(angle) = field(&fields, &["angle"]) {
                    arguments.push(labelled("angle", self.number_or(angle, 90)));
                }
                "linear"
            }
        };
        arguments.extend(stops);
        Some(make::choice(name, arguments))
    }

    fn line(&mut self, view: &str, props: &mut Props<'a>, out: &mut Made) {
        use PropKey::*;
        let mut place = Place::default();
        let mut take = |key: PropKey| {
            let prop = props.take(key)?;
            place = first_of(place, prop.place);
            Some(prop)
        };
        let (color, width, sides, inner) =
            (take(BorderColor), take(BorderWidth), take(BorderSides), take(BorderBackground));
        let (dash, cap, join, stroke) = (take(Dash), take(LineCap), take(LineJoin), take(Stroke));
        let states = [(HoverBorder, "hover"), (PressBorder, "press")];
        let paint = match &color {
            Some(color) => self.given(color, &Ty::Color),
            None => self.written("separator", &Ty::Color, place, true),
        };
        let states = self.states(states, Some(&paint), props, &mut place);
        if width.is_none() && (sides.is_none() || view == "Path") {
            let what = "a line without a width drew nothing, and is left out";
            self.tell(place, Level::Info, SHADES, what);
            return;
        }
        let mut arguments = vec![plain(paint)];
        let is_shape =
            view == "Path" || (matches!(view, "Rectangle" | "Circle") && dash.is_some() && states.is_empty());
        if is_shape {
            if view != "Path" {
                if sides.is_some() {
                    let what = "a dashed line has one width on all sides now: check it, or draw the sides as a Path";
                    self.ask(place, "a dashed line with a width for each side", what);
                }
                if inner.as_ref().is_some_and(|prop| word(&prop.given) != Some("outer")) {
                    let what = "the color of the shape goes on under its dashes now, and ended at the line before";
                    self.look(place, "a dashed line with its color inside", what);
                }
            }
            if let Some(width) = &width {
                let value = self.given(width, &Ty::Number);
                if value.kind != make::int(1).kind {
                    arguments.push(labelled("width", value));
                }
            }
            if let Some(stroke) = &stroke {
                match &stroke.given {
                    Given::Fields(fields) => {
                        for (old, new, usual) in [("start", "from", 0), ("end", "to", 1), ("value", "to", 1)] {
                            if let Some(e) = field(fields, &[old]) {
                                arguments.push(labelled(new, self.number_or(e, usual)));
                            }
                        }
                    }
                    _ => arguments.push(labelled("to", self.given(stroke, &Ty::Number))),
                }
            }
            for (prop, label, kind) in [(&cap, "cap", "LineCap"), (&join, "join", "LineJoin")] {
                if let Some(prop) = prop {
                    arguments.push(labelled(label, self.chosen_as(prop, kind)));
                }
            }
            if let Some(dash) = &dash {
                let entry = |name: &str| match &dash.given {
                    Given::One(e) => match &e.kind {
                        Old::Record(entries) => entries.iter().find_map(|entry| match entry {
                            tree::Entry::Field { name: known, value } if known.text == name => Some(value),
                            _ => None,
                        }),
                        _ => None,
                    },
                    _ => None,
                };
                if entry("phase").is_some_and(|e| !matches!(e.kind, Old::Number(n, _) if n == 0.0)) {
                    self.ask(dash.place, "dashes that start later", "a stroke's dashes start at its beginning now");
                }
                let numbers = Ty::list(Ty::Number);
                let value = match entry("pattern") {
                    Some(pattern) => self.value(pattern, &numbers),
                    None => self.given(dash, &numbers),
                };
                arguments.push(labelled("dash", value));
            }
            return out.add("stroke", arguments, place);
        }
        match &sides {
            Some(Prop { given: Given::Fields(fields), .. }) => {
                for label in ["top", "bottom", "leading", "trailing"] {
                    if let Some(e) = field(fields, &[label]) {
                        arguments.push(labelled(label, self.number_or(e, 0)));
                    }
                }
            }
            _ => {
                let value = width.as_ref().map(|width| self.length(width)).unwrap_or_else(|| make::int(1));
                if value.kind != make::int(1).kind {
                    arguments.push(plain(value));
                }
            }
        }
        if let Some(inner) = inner {
            arguments.push(labelled("background", self.chosen_as(&inner, "BorderBackground")));
        }
        arguments.extend(states);
        if dash.is_some() {
            let what = "a border has no dashes: put a Rectangle with .stroke(…, dash:) behind the view";
            self.ask(place, "a border with dashes", what);
        }
        out.add("border", arguments, place);
    }

    fn corners(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (all, some) = (props.take(PropKey::CornerRadius), props.take(PropKey::Corners));
        let place = [&all, &some].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let mut arguments = Vec::new();
        let fields: Vec<(&str, &tree::Expr)> = match &some {
            Some(Prop { given: Given::Fields(fields), .. }) => fields.clone(),
            Some(other) => {
                arguments.push(plain(self.given(other, &Ty::Unknown)));
                Vec::new()
            }
            None => Vec::new(),
        };
        match (field(&fields, &["all"]), &all) {
            (Some(e), _) => arguments.push(plain(self.number_or(e, 0))),
            (None, Some(all)) if some.is_none() || !fields.is_empty() => arguments.push(plain(self.length(all))),
            _ => {}
        }
        for (label, e) in &fields {
            match *label {
                "topLeading" | "topTrailing" | "bottomLeading" | "bottomTrailing" => {
                    arguments.push(labelled(label, self.number_or(e, 0)));
                }
                "curve" => {
                    let what = "the new language has no smooth corners: these are plain ones";
                    self.look(place, "smooth corners", what);
                }
                "all" => {}
                _ => {
                    let what = format!("cornerRadius({label}:) did nothing, and is left out");
                    self.tell(place, Level::Info, "a modifier that did nothing", &what);
                }
            }
        }
        out.add("cornerRadius", arguments, place);
    }

    fn opacity(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (plain_one, press) = (props.take(PropKey::Opacity), props.take(PropKey::PressOpacity));
        let place = [&plain_one, &press].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let value = plain_one.as_ref().map_or_else(|| make::int(1), |prop| self.given(prop, &Ty::Number));
        let mut arguments = vec![plain(value)];
        if let Some(press) = press {
            let value = self.given(&press, &Ty::Number);
            let value = match &plain_one {
                Some(all) => {
                    let all = self.given(all, &Ty::Number);
                    made(ExprKind::Binary(BinaryOp::Mul, Box::new(all), Box::new(value)))
                }
                None => value,
            };
            arguments.push(labelled("press", value));
        }
        out.add("opacity", arguments, place);
    }

    fn shadow(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (radius, style) = (props.take(PropKey::Shadow), props.take(PropKey::ShadowStyle));
        let place = [&radius, &style].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let fields: Vec<(&str, &tree::Expr)> = match &style {
            Some(Prop { given: Given::Fields(fields), .. }) => fields.clone(),
            _ => Vec::new(),
        };
        let size = match (&style, &radius) {
            (Some(_), _) => field(&fields, &["radius"]).map_or_else(|| make::int(6), |e| self.number_or(e, 6)),
            (None, Some(radius)) => self.given(radius, &Ty::Number),
            (None, None) => return,
        };
        if size.kind == make::int(0).kind && style.is_none() {
            return;
        }
        let color = field(&fields, &["color"]);
        let color = color.map_or_else(|| make::dot("black"), |e| self.or_usual(e, &Ty::Color, Usual::Word("black")));
        let faint = make::number(0.18);
        let opacity = field(&fields, &["opacity"])
            .map_or_else(|| faint.clone(), |e| self.or_usual(e, &Ty::Number, Usual::Is(faint.clone())));
        let color =
            if opacity.kind == make::int(1).kind { color } else { make::method(color, "opacity", vec![opacity]) };
        let mut arguments = vec![plain(color), labelled("radius", size.clone())];
        if let Some(x) = field(&fields, &["x"]) {
            arguments.push(labelled("x", self.number_or(x, 0)));
        }
        let third = match size.kind {
            ExprKind::Int(n) => make::number((n as f64 / 3.0 * 100.0).round() / 100.0),
            ExprKind::Number(n) => make::number((n / 3.0 * 100.0).round() / 100.0),
            _ => made(ExprKind::Binary(BinaryOp::Div, Box::new(size), Box::new(make::int(3)))),
        };
        let y = match field(&fields, &["y"]) {
            Some(y) => self.or_usual(y, &Ty::Number, Usual::Is(third)),
            None => third,
        };
        if y.kind != make::int(0).kind {
            arguments.push(labelled("y", y));
        }
        out.add("shadow", arguments, place);
    }

    fn line_height(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (share, points) = (props.take(PropKey::LineHeight), props.take(PropKey::LineHeightPoints));
        let is_share = match (&share, &points) {
            (Some(a), Some(b)) => a.place.start > b.place.start,
            (share, _) => share.is_some(),
        };
        let Some(prop) = (if is_share { share } else { points }) else { return };
        let mut value = self.given(&prop, &Ty::Number);
        if is_share {
            value = match value.kind {
                ExprKind::Int(n) => made(ExprKind::Percent(n as f64 * 100.0)),
                ExprKind::Number(n) => made(ExprKind::Percent((n * 1e4).round() / 100.0)),
                _ => {
                    let what = "it is a part of the font's size, and a number is in points now: write 140%, or points";
                    self.ask(prop.place, "a line height that is worked out", what);
                    value
                }
            };
        }
        out.add("lineHeight", vec![plain(value)], prop.place);
    }

    fn insets(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let Some(prop) = props.take(PropKey::ContentInsets) else { return };
        let Given::Fields(fields) = &prop.given else { return };
        let arguments = self.ends(fields, prop.place);
        out.add("contentInsets", arguments, prop.place);
    }

    fn ends(&mut self, fields: &[(&'a str, &'a tree::Expr)], place: Place) -> Vec<Argument> {
        let mut out = Vec::new();
        for (label, e) in fields {
            if matches!(*label, "top" | "bottom") {
                out.push(labelled(label, self.number_or(e, 0)));
            } else {
                let what = format!("`{label}:` did nothing here, and is left out");
                self.tell(place, Level::Info, "a modifier that did nothing", &what);
            }
        }
        out
    }

    fn scroll_bar(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (shown, ends) = (props.take(PropKey::ScrollIndicators), props.take(PropKey::ScrollerInsets));
        let place = [&shown, &ends].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let mut arguments = Vec::new();
        if let Some(shown) = &shown {
            let is_hidden = word(&shown.given).is_some_and(|word| matches!(word, "hidden" | "never" | "none"));
            match is_constant(&shown.given) {
                _ if is_hidden => arguments.push(plain(make::dot("hidden"))),
                Some(true) => {}
                Some(false) if is_nil(&shown.given) => {}
                Some(false) => arguments.push(plain(make::dot("hidden"))),
                None => {
                    let condition = self.given(shown, &Ty::Bool);
                    let (yes, no) = (make::dot("automatic"), make::dot("hidden"));
                    arguments.push(plain(super::exprs::choose(condition, yes, no, Place::default())));
                }
            }
        }
        if let Some(Prop { given: Given::Fields(fields), .. }) = &ends {
            let ends = self.ends(fields, place);
            arguments.extend(ends);
        }
        if !arguments.is_empty() {
            out.add("scrollBar", arguments, place);
        }
    }

    fn moves_of(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let mut main = None;
        for (key, kind) in [(PropKey::Animation, "all"), (PropKey::ColorAnimation, "color")] {
            let Some(prop) = props.take(key) else { continue };
            let curve = match &prop.given {
                Given::One(e) => self.curve(e),
                Given::Fields(fields) => self.curve_of(fields, Place::default()),
                Given::Number(n) => self.curve_text("default", Some(&make::number(*n))),
                Given::Yes => self.curve_text("default", None),
                _ => None,
            };
            let Some(curve) = curve else { continue };
            if key == PropKey::Animation {
                main = Some(curve.clone());
            }
            out.add("animation", vec![plain(curve), labelled("for", make::dot(kind))], prop.place);
        }
        if let Some(prop) = props.take(PropKey::Transition) {
            let arguments = match &prop.given {
                Given::One(e) => self.transition(e, main.as_ref()),
                _ => None,
            };
            if let Some(arguments) = arguments {
                out.add("transition", arguments, prop.place);
            }
        }
    }

    fn text_transition(&mut self, prop: &Prop<'a>, out: &mut Made) {
        let kind = match word(&prop.given) {
            Some("push" | "pushDown") => make::dot("push"),
            Some("pushUp") => make::choice("push", vec![plain(make::dot("top"))]),
            Some(other @ ("pushNumeric" | "stream")) => {
                let what = format!("contentTransition(\"{other}\") only ever faded, so this says .fade");
                self.tell(prop.place, Level::Info, "a text transition that fades", &what);
                make::dot("fade")
            }
            Some("none") => {
                let what = "contentTransition(\"none\") faded too, and is left out: nothing fades now";
                self.look(prop.place, "a text transition that fades", what);
                return;
            }
            Some("") => return,
            Some(_) => make::dot("fade"),
            _ => {
                self.ask(prop.place, "a text transition from a value", "write .textTransition(.push) or (.fade) here");
                return;
            }
        };
        out.add("textTransition", vec![plain(kind)], prop.place);
    }

    fn keyframes(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let Some(prop) = props.take(PropKey::Keyframes) else { return };
        let place = prop.place;
        let fields = match &prop.given {
            Given::Fields(fields) => fields.clone(),
            Given::One(e) if matches!(e.kind, Old::Nil | Old::Bool(false)) => return,
            _ => {
                let what = "keyframes that come from a value: write the lists here";
                self.ask(place, "keyframes from a value", what);
                return;
            }
        };
        let numbers = Ty::list(Ty::Number);
        let mut arguments = Vec::new();
        let order = ["opacity", "scale", "rotation", "x", "y", "background", "foreground", "color", "times"];
        for label in order {
            let Some(e) = field(&fields, &[label]) else { continue };
            let want = if matches!(label, "background" | "foreground" | "color") {
                Ty::list(Ty::Color)
            } else {
                numbers.clone()
            };
            let label = if label == "color" { "foreground" } else { label };
            arguments.push(labelled(label, self.value(e, &want)));
        }
        let duration = field(&fields, &["duration"]).map_or_else(|| make::int(1), |e| self.number(e));
        arguments.push(labelled("duration", duration.clone()));
        let only = field(&fields, &["curves"]).and_then(|e| match &e.kind {
            Old::List(curves) if curves.len() == 1 => curves.first(),
            _ => None,
        });
        let delay = field(&fields, &["delay"]).map(|e| self.number(e)).filter(|n| n.kind != make::int(0).kind);
        let is_linear =
            |curve: &Expr| matches!(&curve.kind, ExprKind::Call { of, .. } if of.kind == make::dot("linear").kind);
        let curve = only.or(field(&fields, &["curve"])).map(|curve| self.timing(curve, Some(&duration)));
        match (curve, delay) {
            (curve, Some(delay)) => {
                let curve = curve.unwrap_or_else(|| make::dot("linear"));
                arguments.push(labelled("curve", make::method(curve, "delay", vec![delay])));
            }
            (Some(curve), None) if !is_linear(&curve) => arguments.push(labelled("curve", curve)),
            _ => {}
        }
        if let Some(e) = field(&fields, &["repeat"]) {
            let value = match &e.kind {
                Old::Bool(true) => Some(make::dot("forever")),
                Old::Bool(false) => None,
                Old::Choose(condition, a, b)
                    if matches!((&a.kind, &b.kind), (Old::Bool(_), Old::Bool(_))) && self.ty(e) == Ty::Bool =>
                {
                    let condition = self.truth(condition);
                    let of = |e: &tree::Expr| match e.kind {
                        Old::Bool(true) => make::dot("forever"),
                        _ => make::int(1),
                    };
                    Some(super::exprs::choose(condition, of(a), of(b), Place::default()))
                }
                _ if self.ty(e).plain() == &Ty::Bool => {
                    let condition = self.truth(e);
                    Some(super::exprs::choose(condition, make::dot("forever"), make::int(1), Place::default()))
                }
                _ => Some(self.value(e, &Ty::Int)),
            };
            arguments.extend(value.map(|value| labelled("repeat", value)));
        }
        if let Some(e) = field(&fields, &["autoreverse"]) {
            let value = self.truth(e);
            if value.kind != make::yes(false).kind {
                arguments.push(labelled("reverses", value));
            }
        }
        const AGAIN: &[&str] = &["restart", "trigger", "token", "key", "id"];
        if let Some(e) = field(&fields, AGAIN) {
            if fields.iter().filter(|(label, _)| AGAIN.contains(label)).count() > 1 {
                let what = "keyframes start again for one value: put both into one, as in restart: \"\\(a) \\(b)\"";
                self.ask(place, "keyframes of something else", what);
            }
            arguments.push(labelled("restart", self.natural(e)));
        }
        const DONE: &[&str] =
            &["duration", "curve", "delay", "repeat", "autoreverse", "restart", "trigger", "token", "key", "id"];
        for (label, e) in &fields {
            if DONE.contains(label) || (*label == "curves" && only.is_some()) || order.contains(label) {
                continue;
            }
            if matches!(*label, "offset" | "settle" | "phase") {
                let what = format!("keyframes({label}:) had no effect, and is left out");
                self.tell(place, Level::Info, "a modifier that did nothing", &what);
                continue;
            }
            let what = format!("keyframes have no `{label}:` any more: write it another way");
            self.ask(place, "keyframes of something else", &what);
            arguments.push(labelled(label, self.natural(e)));
        }
        out.add("keyframes", arguments, place);
    }

    fn leave_out_what_the_control_says(&mut self, props: &mut Props<'a>) {
        let own = match &*self.view {
            "Toggle" => "switch",
            "CheckBox" => "checkBox",
            "RadioButton" => "radioButton",
            _ => return,
        };
        let is_own = |role: &Prop| match &role.given {
            Given::Word(text) => *text == own,
            Given::One(e) => e.text() == Some(own),
            _ => false,
        };
        if props.find(PropKey::AccessibilityRole).is_some_and(is_own) {
            props.take(PropKey::AccessibilityRole);
        }
        if let Some(value) = props.find(PropKey::AccessibilityValue).filter(|value| self.is_its_own(value)) {
            let what = format!("a {} says by itself whether it's on, so value: is left out", self.view);
            self.tell(value.place, Level::Info, "a role with a value", &what);
            props.take(PropKey::AccessibilityValue);
        }
    }

    fn is_its_own(&self, value: &Prop) -> bool {
        match value.given {
            Given::One(e) => self.control.is_some() && as_written(e) == self.control,
            _ => false,
        }
    }

    fn fit_selected(&mut self, is_checked: bool, state: State, props: &mut Props<'a>) {
        let Some(selected) = props.find(PropKey::AccessibilitySelected) else { return };
        let (place, is_its_own) = (selected.place, self.is_its_own(selected));
        if SAYS_ITSELF.contains(&&*self.view) {
            props.take(PropKey::AccessibilitySelected);
            let left_out = format!("a {} says by itself whether it's on, so selected: is left out", self.view);
            if is_its_own {
                self.look(place, "a role with a value", &left_out);
            } else {
                let what = format!("{left_out}: say this other state in the label, if it matters");
                self.ask(place, "a role with a value", &what);
            }
        } else if HOLDS_A_VALUE.contains(&&*self.view)
            && (is_checked || (state != State::Never && props.has(PropKey::AccessibilityValue)))
        {
            let what = format!("selected: with this role can't stand on a {}: put it on a view around it", self.view);
            self.ask(place, "a role with a value", &what);
        } else if is_checked && !props.has(PropKey::AccessibilityValue) {
            let what = "a check box or a switch that was selected still said it's off: now it says on";
            self.look(place, "a role with a value", what);
        }
    }

    fn accessibility(&mut self, props: &mut Props<'a>, out: &mut Made) {
        use PropKey::*;
        let mut place = Place::default();
        let mut arguments = Vec::new();
        let holds = SAYS_ITSELF.iter().chain(&HOLDS_A_VALUE).any(|name| *name == self.view);
        let role = props.find(AccessibilityRole);
        let state_of_role = match role.map(|role| &role.given) {
            Some(Given::Word(text)) if is_state_role(text) => State::Always,
            Some(Given::One(e)) => state_role(e),
            _ => State::Never,
        };
        let state = if holds { State::Never } else { state_of_role };
        let is_checked = role.is_some_and(|role| match &role.given {
            Given::Word(text) => is_checked_role(text),
            Given::One(e) => may_be_checked(e),
            _ => false,
        });
        self.fit_selected(is_checked, state_of_role, props);
        self.leave_out_what_the_control_says(props);
        let is_of_a_state = |given: &Given, this: &Self| match given {
            Given::One(e) => !matches!(this.ty(e).plain(), Ty::Text | Ty::Written),
            _ => false,
        };
        let is_flag = props.find(AccessibilityValue).is_some_and(|value| is_of_a_state(&value.given, self));
        if let Some(value) = props.find(AccessibilityValue)
            && (state == State::Sometimes || (state == State::Always && !is_flag && props.has(AccessibilitySelected)))
        {
            let what = "a check box, a switch or a radio button takes selected:, and another view value:, so \
                        write the view twice, in an `if` and its `else`, or say it in the label";
            self.ask(value.place, "a role with a value", what);
        }
        for (key, label) in [
            (AccessibilityLabel, ""),
            (AccessibilityRole, ""),
            (AccessibilityValue, "value"),
            (AccessibilityHelp, "hint"),
            (AccessibilitySelected, "selected"),
        ] {
            let Some(prop) = props.take(key) else { continue };
            place = first_of(place, prop.place);
            let value = match key {
                AccessibilityRole => {
                    let (role, hidden) = self.role(&prop);
                    arguments.extend(role.map(|role| labelled("role", role)));
                    arguments.extend(hidden.map(|hidden| labelled("hidden", hidden)));
                    continue;
                }
                AccessibilityValue
                    if let Given::One(e) = &prop.given
                        && state == State::Always
                        && is_flag =>
                {
                    if let Some(selected) = props.take(AccessibilitySelected) {
                        let what = "value: said whether it's checked, and selected: only that it's one of several: \
                                    the new page keeps the first";
                        self.look(selected.place, "a role with a value", what);
                    }
                    arguments.push(labelled("selected", self.truth(e)));
                    continue;
                }
                AccessibilitySelected => self.given(&prop, &Ty::Bool),
                _ => self.given(&prop, &Ty::Text),
            };
            arguments.push(if label.is_empty() { plain(value) } else { labelled(label, value) });
        }
        if !arguments.is_empty() {
            out.add("accessibility", arguments, place);
        }
    }

    fn role(&mut self, prop: &Prop<'a>) -> (Option<Expr>, Option<Expr>) {
        const HIDDEN: Option<&str> = Some("none");
        match &prop.given {
            Given::Word(text) if *text == "none" => return (None, Some(make::yes(true))),
            Given::One(e) if e.text() == HIDDEN => return (None, Some(make::yes(true))),
            Given::One(tree::Expr { kind: Old::Choose(condition, a, b), .. })
                if a.text() == HIDDEN || b.text() == HIDDEN =>
            {
                let (is_hidden, other) =
                    if a.text() == HIDDEN { (self.truth(condition), b) } else { (make::not(self.truth(condition)), a) };
                let has_role = other.text() != Some("") && !matches!(other.kind, Old::Nil);
                let role = has_role.then(|| self.value(other, &Ty::BuiltIn("Role")));
                return (role, Some(is_hidden));
            }
            _ => {}
        }
        if let Given::One(e) = &prop.given
            && !is_known_role(e)
        {
            let what = "there is no role \"none\" now: if this can be it, write hidden: true for it";
            self.look(prop.place, "a role from elsewhere", what);
        }
        (Some(self.chosen_as(prop, "Role")), None)
    }

    fn more_actions(&mut self, props: &mut Props<'a>, out: &mut Made) {
        let (names, action) = (props.take(PropKey::AccessibilityAction), props.take(PropKey::OnAccessibilityAction));
        let place = [&names, &action].into_iter().flatten().fold(Place::default(), |at, p| first_of(at, p.place));
        let Some(Prop { given: Given::Block { body, place: at, .. }, .. }) = action else {
            self.ask(place, "actions for a screen reader", "write .onAccessibilityAction([names]) { i => … }");
            return;
        };
        let names = match &names {
            Some(prop) => match &prop.given {
                Given::One(e) if matches!(self.ty(e).plain(), Ty::Text | Ty::Written) || e.text().is_some() => {
                    made(ExprKind::List(vec![self.words(e)]))
                }
                _ => self.given(prop, &Ty::list(Ty::Text)),
            },
            None => made(ExprKind::List(Vec::new())),
        };
        let mut block = self.block("onAccessibilityAction", body, at);
        if !block.names.is_empty()
            && let BlockBody::Actions(statements) = &mut block.body
        {
            let value = made(ExprKind::Index { of: Box::new(names.clone()), at: Box::new(make::named("i")) });
            let action = Constant { name: make::name("action"), ty: None, value, place: Place::default() };
            statements.insert(0, Statement::Let(action));
        }
        out.all.push(Modifier {
            name: make::name("onAccessibilityAction"),
            arguments: vec![plain(names)],
            block: Some(block),
            place,
        });
    }

    pub fn covers(&mut self, modifiers: Vec<&'a tree::Modifier>) -> Vec<Modifier> {
        let mut out = Vec::new();
        for modifier in modifiers {
            let name = &modifier.name.text;
            let what = format!("the new language has no .{name} {{ … }}: this page has to do without it");
            self.ask(modifier.place, MISSING, &what);
            let views = self.views_in(Holder::Other, modifier.views.as_deref().unwrap_or_default());
            let block = Block { names: Vec::new(), body: BlockBody::Views(views), place: Place::default() };
            let arguments = vec![labelled("else", make::dot("without"))];
            out.push(Modifier { name: modifier.name.clone(), arguments, block: Some(block), place: modifier.place });
        }
        out
    }
}

const FRAMES: &[(PropKey, &str)] = &[
    (PropKey::Width, "width"),
    (PropKey::Height, "height"),
    (PropKey::MinWidth, "minWidth"),
    (PropKey::MaxWidth, "maxWidth"),
    (PropKey::MinHeight, "minHeight"),
    (PropKey::MaxHeight, "maxHeight"),
];

pub fn is_cancel(statement: &tree::Statement) -> bool {
    let tree::Statement::Call(e) = statement else { return false };
    let Old::Call { path, .. } = &e.kind else { return false };
    path.len() == 2 && path[0].text == "time" && path[1].text == "cancelAwaits"
}

pub fn first_of(a: Place, b: Place) -> Place {
    match (a.is_nowhere(), b.is_nowhere()) {
        (true, _) => b,
        (_, true) => a,
        _ if a.start <= b.start => a,
        _ => b,
    }
}

fn without(name: &str) -> String {
    let instead = match name {
        "hoverScale" => "use .scale(1, hover: …)",
        "tapOnPress" => "a tap on the press goes: use .onPress { e => if e.down { … } }",
        "yieldsToControls" | "swallowsScroll" | "blocksPaging" => {
            "say how the drag should win: .onDrag(axis:) comes near"
        }
        "onSwipe" | "onScrub" | "onSwipeDrag" => "use .onDrag { e => … }",
        "section" => "put the rows of a section into a Group, with its header first",
        "loadMore" => "use .onLoadMore(when:) { … } on the List or the ScrollView",
        "scrollBinding" => "use scroll.to",
        "blur" | "backdrop" | "glass" => "use .background(.material(name, else: color))",
        "onPage" => "use .onChange on the Pager",
        "onRemove" => "use a button or .onMenu",
        "secretField" | "secretText" => "a field of the app's, in a Port",
        "rowHeight" | "cellHeight" | "minCellWidth" => "give the row a .frame, or the list columns: .fit(width)",
        _ => "",
    };
    let sign = if instead.is_empty() { "" } else { ": " };
    format!(".{name} has no new form{sign}{instead}")
}
