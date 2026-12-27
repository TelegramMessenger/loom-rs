use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{BinaryOp, Expr, ExprKind};
use loom_page::PropKey;

use super::Writer;
use super::around::{COLOR, DESIGN, DIRECTION, FONT, OWN_FONT, SIZE, WEIGHT};
use super::make::{self, made};
use super::names::Holder;
use crate::know::ty::Ty;
use crate::old::tree;

const NO_LIMIT: i64 = 100_000;

#[derive(Clone, Debug)]
pub enum Usual {
    Is(Expr),
    Word(&'static str),
    Unwritten(&'static str),
    Faded(Box<Usual>),
    Blank,
}

impl Usual {
    pub fn int(n: i64) -> Usual {
        Usual::Is(make::int(n))
    }

    pub fn faded(self) -> Usual {
        match self {
            Usual::Word("clear") | Usual::Unwritten(_) => self,
            _ => Usual::Faded(Box::new(self)),
        }
    }
}

impl Writer<'_> {
    pub fn or_usual(&mut self, e: &tree::Expr, want: &Ty, usual: Usual) -> Expr {
        self.usual = Some(usual);
        self.value(e, want)
    }

    pub fn number_or(&mut self, e: &tree::Expr, usual: i64) -> Expr {
        self.or_usual(e, &Ty::Number, Usual::int(usual))
    }

    pub fn written_usual(&mut self, usual: &Usual, want: &Ty, place: Place) -> Expr {
        match usual {
            _ if matches!(want.plain(), Ty::List(_)) => made(ExprKind::List(Vec::new())),
            Usual::Is(value) => value.clone(),
            Usual::Word(word) => self.written(word, want, place, true),
            Usual::Blank => {
                let what = "\"\" is no color, so a text kept its own, and this is .clear now: return nil, and write \
                            `?? .text` where a text takes it";
                self.ask(place, "a blank color from a function", what);
                make::dot("clear")
            }
            Usual::Faded(usual) => {
                let what = "nil kept the usual color as it is, and the opacity fades that too now: put .opacity(…) on \
                            the color that isn't nil";
                self.ask(place, "a value that nil left out", what);
                self.written_usual(usual, want, place)
            }
            Usual::Unwritten(meant) => {
                let what = format!(
                    "nil meant {meant}, and a value has to stand here now: write the view twice, in an `if` and its \
                     `else`, or say which value it is"
                );
                self.ask(place, "a value that nil left out", &what);
                self.empty(want.plain()).unwrap_or_else(|| made(ExprKind::Nil))
            }
        }
    }

    pub fn usual_of(&self, key: PropKey) -> Option<Usual> {
        use PropKey::*;
        let view = self.view.as_str();
        let is_set = |by: u8| self.around & by != 0;
        let can_scroll = matches!(view, "ScrollView" | "List" | "HList" | "LazyGrid");
        let is_shape = matches!(view, "Rectangle" | "Circle" | "Path");
        Some(match key {
            Width | Height => Usual::Unwritten("the view's own size"),
            MaxWidth | MaxHeight if is_shape || can_scroll => Usual::Unwritten("no limit"),
            MaxWidth | MaxHeight => Usual::int(NO_LIMIT),
            Scale | ScaleX | ScaleY | PressScale | Opacity | MaxValue => Usual::int(1),
            PressOpacity => Usual::Is(make::number(0.6)),
            FontSize if is_set(SIZE | OWN_FONT) => Usual::Unwritten("the size that is set around it"),
            Font if is_set(FONT) => Usual::Unwritten("the font that is set around it"),
            FontWeight if is_set(WEIGHT | OWN_FONT) => Usual::Unwritten("the weight that is set around it"),
            FontDesign if is_set(DESIGN | OWN_FONT) => Usual::Unwritten("the design that is set around it"),
            LayoutDirection if is_set(DIRECTION) => Usual::Unwritten("the direction around it"),
            AccessibilityRole if view != "Text" => Usual::Unwritten("the view's own role"),
            FontSize => Usual::int(13),
            Font => Usual::Word("body"),
            FontWeight => Usual::Word("regular"),
            FontDesign => Usual::Word("standard"),
            BorderColor => Usual::Word("separator"),
            Foreground => match view {
                "Path" | "Rectangle" | "Circle" | "Progress" | "Slider" => Usual::Word("clear"),
                "Span" => Usual::Unwritten("the color of the text around it"),
                "Text" | "TextField" | "Button" if !is_set(COLOR) => Usual::Word("text"),
                "Image" | "Surface" if !is_set(COLOR) => Usual::Word("clear"),
                _ => Usual::Unwritten("the color of the view around it"),
            },
            Background if view == "TextField" => Usual::Word("surface"),
            Background if view == "Divider" => Usual::Word("separator"),
            Background | Tint => Usual::Word("clear"),
            AlignSelf => match &self.holder {
                Holder::Stack(_, Some(align)) => Usual::Is(align.clone()),
                _ => Usual::Unwritten("where its stack puts what is in it"),
            },
            Align | Justify | Anchor => Usual::Word("center"),
            TextAlign => Usual::Word("leading"),
            Truncation => Usual::Word("tail"),
            ContentMode => Usual::Word("fit"),
            LayoutDirection => Usual::Word("ltr"),
            Cursor => Usual::Word("default"),
            AccessibilityRole => Usual::Word("text"),
            AccessibilitySelected => Usual::Unwritten("that it can't be selected"),
            Columns => Usual::int(2),
            Elastic | ScrollIndicators => Usual::Is(make::yes(true)),
            Padding | PaddingH | PaddingV | PaddingTop | PaddingBottom | PaddingLeading | PaddingTrailing | Margin
            | MarginH | MarginV | MarginTop | MarginBottom | MarginLeading | MarginTrailing | MinWidth | MinHeight
            | OffsetX | OffsetY | Rotation | CornerRadius | LineLimit | LineHeight | LineHeightPoints | Grow
            | Priority | Aspect | Shadow | BorderWidth | Limit | MinValue | Step | Ticks | Value => Usual::int(0),
            _ => return None,
        })
    }

    pub fn is_unset(&self, e: &tree::Expr, want: &Ty) -> bool {
        match &e.kind {
            tree::ExprKind::Nil => true,
            tree::ExprKind::Text(text) => text.is_empty() && matches!(want, Ty::Color | Ty::Font),
            _ => false,
        }
    }
}

pub fn takes_from_a_branch(e: &tree::Expr) -> bool {
    match &e.kind {
        tree::ExprKind::Choose(..) => true,
        tree::ExprKind::Binary(op, ..) => matches!(op, BinaryOp::Coalesce | BinaryOp::Or | BinaryOp::And),
        _ => false,
    }
}
