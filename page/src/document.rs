use std::rc::Rc;

use crate::{Expr, Record, TimerKind, Value};

macro_rules! node_kinds {
    ($($case:ident = $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum NodeKind {
            $($case),*
        }

        impl NodeKind {
            pub const ALL: &[NodeKind] = &[$(NodeKind::$case),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(NodeKind::$case => $name),*
                }
            }
        }
    };
}

macro_rules! prop_keys {
    ($($case:ident = $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u16)]
        pub enum PropKey {
            $($case),*
        }

        impl PropKey {
            pub const ALL: &[PropKey] = &[$(PropKey::$case),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(PropKey::$case => $name),*
                }
            }
        }
    };
}

node_kinds! {
    Vstack = "vstack", Hstack = "hstack", Zstack = "zstack", Text = "text", Image = "image", Spacer = "spacer",
    Divider = "divider", Button = "button", Toggle = "toggle", TextField = "textField", Slider = "slider",
    Progress = "progress", Scroll = "scroll", List = "list", Grid = "grid", Conditional = "conditional",
    ForEach = "forEach", Rect = "rect", Circle = "circle", Group = "group", Wrap = "wrap", Spinner = "spinner",
    StepSlider = "stepSlider", Media = "media", Scene3D = "scene3D", Particles = "particles", Segments = "segments",
    Fits = "fits", Bind = "bind", Svg = "svg", Hscroll = "hscroll", RadialProgress = "radialProgress",
    InfiniteProgress = "infiniteProgress", Hlist = "hlist", VoiceBlob = "voiceBlob", PieChart = "pieChart",
    SearchField = "searchField", TokenField = "tokenField", FireTimer = "fireTimer", TimePicker = "timePicker",
    Waveform = "waveform", ColorPicker = "colorPicker", CodeField = "codeField", Chart = "chart",
    ChartPreview = "chartPreview", ChartLegend = "chartLegend", StoryRing = "storyRing",
    CheckBox = "checkBox", RadioButton = "radioButton", ComboBox = "comboBox", Component = "component",
}

prop_keys! {
    Text = "text", Spacing = "spacing", Align = "align", Padding = "padding", PaddingH = "paddingH",
    PaddingV = "paddingV", PaddingTop = "paddingTop", PaddingBottom = "paddingBottom",
    PaddingLeading = "paddingLeading", PaddingTrailing = "paddingTrailing", Width = "width", Height = "height",
    MinWidth = "minWidth", MaxWidth = "maxWidth", MinHeight = "minHeight", MaxHeight = "maxHeight", Grow = "grow",
    Background = "background", Foreground = "foreground", CornerRadius = "cornerRadius", BorderColor = "borderColor",
    BorderWidth = "borderWidth", Opacity = "opacity", Shadow = "shadow", Font = "font", FontSize = "fontSize",
    FontWeight = "fontWeight", LineLimit = "lineLimit", TextAlign = "textAlign", Image = "image", Value = "value",
    MinValue = "minValue", MaxValue = "maxValue", Placeholder = "placeholder", Columns = "columns", OnTap = "onTap",
    OnChange = "onChange", Binding = "binding", Condition = "condition", Items = "items", Key = "key",
    Hidden = "hidden", Clip = "clip", Animation = "animation", OffsetX = "offsetX", OffsetY = "offsetY",
    Scale = "scale", Rotation = "rotation", Id = "id", AccessibilityLabel = "accessibilityLabel", Tint = "tint",
    Transition = "transition", Aspect = "aspect", Monospaced = "monospaced", Strikethrough = "strikethrough",
    Underline = "underline", Selectable = "selectable", Priority = "priority", Disabled = "disabled",
    PressColor = "pressColor", Justify = "justify", OnMenu = "onMenu", TapOnPress = "tapOnPress", Secure = "secure",
    Limit = "limit", Steps = "steps", Markers = "markers", Markdown = "markdown", OnLink = "onLink",
    AccessibilityRole = "accessibilityRole", AccessibilityValue = "accessibilityValue",
    AccessibilityHelp = "accessibilityHelp", Keyframes = "keyframes", MatchedGeometry = "matchedGeometry",
    OnDrag = "onDrag", Gradient = "gradient", ShadowStyle = "shadowStyle", Blur = "blur", Rotation3D = "rotation3D",
    Mask = "mask", PathData = "pathData", PressScale = "pressScale", Particles = "particles", Replicate = "replicate",
    Transform = "transform", Anchor = "anchor", Blend = "blend", Backdrop = "backdrop", Stroke = "stroke",
    Dash = "dash", LineCap = "lineCap", LineJoin = "lineJoin", FillRule = "fillRule", Speed = "speed",
    TimeOffset = "timeOffset", BeginTime = "beginTime", Scrub = "scrub", MaskContent = "maskContent",
    Compact = "compact", PixelCenter = "pixelCenter", Margin = "margin", MarginH = "marginH", MarginV = "marginV",
    MarginTop = "marginTop", MarginBottom = "marginBottom", MarginLeading = "marginLeading",
    MarginTrailing = "marginTrailing", LineHeight = "lineHeight", LineHeightPoints = "lineHeightPoints",
    Corners = "corners", BorderSides = "borderSides", AlignSelf = "alignSelf", Svg = "svg", Rasterize = "rasterize",
    OnMove = "onMove", HoverColor = "hoverColor", PressOpacity = "pressOpacity", OnLongPress = "onLongPress",
    Progress = "progress", LineWidth = "lineWidth", Twist = "twist", Clockwise = "clockwise",
    CancelIcon = "cancelIcon", IconOffset = "iconOffset", Inset = "inset", Spans = "spans",
    ContentMode = "contentMode", Crossfade = "crossfade", Step = "step", AccessibilityAction = "accessibilityAction",
    OnAccessibilityAction = "onAccessibilityAction", Counter = "counter", CounterCount = "counterCount",
    CounterKerned = "counterKerned", CounterReversed = "counterReversed", Shader = "shader", Sticky = "sticky",
    Reveal = "reveal", OnReveal = "onReveal", Truncation = "truncation", Checkmark = "checkmark", Cutout = "cutout",
    Badge = "badge", Animated = "animated", Force = "force", SmoothFonts = "smoothFonts", ScaleX = "scaleX",
    ScaleY = "scaleY", ColorAnimation = "colorAnimation", ContentTransition = "contentTransition",
    HardEdges = "hardEdges", PlaceholderLines = "placeholderLines", Physics = "physics", Body = "body",
    OffTint = "offTint", DisabledTint = "disabledTint", Rich = "rich", OnSwipe = "onSwipe", Blobs = "blobs",
    Joint = "joint", OnHover = "onHover", Allow = "allow", Scene3d = "scene3d", Node3d = "node3d",
    PreventsCapture = "preventsCapture", Panel3d = "panel3d", Prefix = "prefix", OnRemove = "onRemove", Hold = "hold",
    Linear = "linear", Playback = "playback", OnScrub = "onScrub", FontDesign = "fontDesign", Roll = "roll",
    ZIndex = "zIndex", Suffix = "suffix", MoveDisabled = "moveDisabled", HoverImage = "hoverImage",
    PressImage = "pressImage", HoverTint = "hoverTint", PressTint = "pressTint", Cursor = "cursor",
    Backface = "backface", Cube = "cube", OnDrop = "onDrop", OnDropHover = "onDropHover", DropKinds = "dropKinds",
    CeilShares = "ceilShares", Vertical = "vertical", Tooltip = "tooltip", Peaks = "peaks", Bars = "bars",
    Pager = "pager", Position = "position", OnPage = "onPage", RowSpacing = "rowSpacing",
    MinCellWidth = "minCellWidth", CellHeight = "cellHeight", Section = "section", GlassGroup = "glassGroup",
    OnDoubleTap = "onDoubleTap", AboveNatives = "aboveNatives", Knob = "knob", Origin = "origin", OnFocus = "onFocus",
    Loading = "loading", ChartType = "chartType", Series = "series", AxisX = "axisX", ChartRange = "chartRange",
    ChartVisible = "chartVisible", ChartOptions = "chartOptions", OnZoom = "onZoom", OnZoomOut = "onZoomOut",
    StoryRing = "storyRing", StrikeStyle = "strikeStyle", FirstLineIndent = "firstLineIndent", LoadMore = "loadMore",
    AccessibilitySelected = "accessibilitySelected", Game = "game", Sound = "sound", Audio = "audio",
    AccessibilityUnclippedFrame = "accessibilityUnclippedFrame", OnAccessibilityPress = "onAccessibilityPress",
    Overlapping = "overlapping", Elastic = "elastic", HitThrough = "hitThrough", StripWheel = "stripWheel",
    ScrollBinding = "scrollBinding", GeometryBinding = "geometryBinding", MenuPoint = "menuPoint",
    TapPoint = "tapPoint", OnMagnify = "onMagnify", OnRotate = "onRotate", OnPress = "onPress", OnScroll = "onScroll",
    ScrollIndicators = "scrollIndicators", BelowNatives = "belowNatives", YieldsToControls = "yieldsToControls",
    TakesFocus = "takesFocus", Controlled = "controlled", SecretField = "secretField", BlocksPaging = "blocksPaging",
    SwallowsScroll = "swallowsScroll", SecretText = "secretText", ContentInsets = "contentInsets",
    ScrollerInsets = "scrollerInsets", OnLook = "onLook", BendsBottom = "bendsBottom",
    AppModifier = "appModifier", BorderBackground = "borderBackground",
    HoverBorder = "hoverBorder", PressBorder = "pressBorder", Italic = "italic",
    RevealsSpoilers = "revealsSpoilers", LayoutDirection = "layoutDirection",
    FlipsForRightToLeft = "flipsForRightToLeft", Ticks = "ticks", MoveHandle = "moveHandle",
    Alone = "alone", MoveKeys = "moveKeys", HoverPoint = "hoverPoint", Focusable = "focusable",
}

impl NodeKind {
    pub fn named(name: &str) -> Option<NodeKind> {
        use NodeKind::*;
        Some(match name {
            "VStack" => Vstack,
            "HStack" => Hstack,
            "ZStack" | "Physics" => Zstack,
            "Text" => Text,
            "Image" => Image,
            "Spacer" => Spacer,
            "Divider" => Divider,
            "Button" => Button,
            "Toggle" => Toggle,
            "CheckBox" => CheckBox,
            "RadioButton" => RadioButton,
            "TextField" => TextField,
            "Slider" => Slider,
            "Progress" | "ProgressBar" => Progress,
            "ScrollView" | "Scroll" => Scroll,
            "Pager" => Hscroll,
            "List" | "LazyVStack" | "LazyGrid" | "LazyVGrid" => List,
            "HList" | "LazyHStack" => Hlist,
            "Grid" => Grid,
            "Rect" | "Rectangle" | "Path" | "MetalView" | "Tilemap" | "Sprite" => Rect,
            "Circle" => Circle,
            "Group" => Group,
            "Wrap" | "Flow" => Wrap,
            "Spinner" => Spinner,
            "StepSlider" => StepSlider,
            "Media" => Media,
            "Scene3D" => Scene3D,
            "Particles" => Particles,
            "Segments" | "SegmentedControl" => Segments,
            "ComboBox" => ComboBox,
            "ViewThatFits" => Fits,
            "Svg" | "SVG" => Svg,
            "RadialProgress" => RadialProgress,
            "InfiniteProgress" | "ArcProgress" => InfiniteProgress,
            "VoiceBlob" => VoiceBlob,
            "PieChart" => PieChart,
            "SearchField" => SearchField,
            "TokenField" => TokenField,
            "FireTimer" => FireTimer,
            "TimePicker" => TimePicker,
            "Waveform" => Waveform,
            "ColorPicker" => ColorPicker,
            "CodeField" => CodeField,
            "Chart" => Chart,
            "ChartPreview" => ChartPreview,
            "ChartLegend" => ChartLegend,
            "StoryRing" => StoryRing,
            _ => return None,
        })
    }

    pub fn flips(self) -> bool {
        matches!(self, NodeKind::Toggle | NodeKind::CheckBox | NodeKind::RadioButton)
    }

    pub fn is_field_input(self) -> bool {
        matches!(self, NodeKind::SearchField | NodeKind::TokenField | NodeKind::TimePicker | NodeKind::CodeField)
    }

    pub fn is_transparent(self) -> bool {
        matches!(self, NodeKind::Conditional | NodeKind::ForEach | NodeKind::Group | NodeKind::Bind)
    }

    pub fn is_scroll(self) -> bool {
        matches!(self, NodeKind::Scroll | NodeKind::Hscroll)
    }
}

const PROP_ALIASES: &[(&str, PropKey)] = &[
    ("action", PropKey::OnTap),
    ("alignment", PropKey::Align),
    ("color", PropKey::Foreground),
    ("corner", PropKey::CornerRadius),
    ("design", PropKey::FontDesign),
    ("fill", PropKey::Background),
    ("frameHeight", PropKey::Height),
    ("frameWidth", PropKey::Width),
    ("help", PropKey::Tooltip),
    ("isOn", PropKey::Binding),
    ("label", PropKey::AccessibilityLabel),
    ("level", PropKey::Value),
    ("lineBreak", PropKey::Truncation),
    ("lines", PropKey::LineLimit),
    ("matched", PropKey::MatchedGeometry),
    ("max", PropKey::MaxValue),
    ("min", PropKey::MinValue),
    ("radius", PropKey::CornerRadius),
    ("selected", PropKey::Value),
    ("size", PropKey::FontSize),
    ("titles", PropKey::Steps),
    ("weight", PropKey::FontWeight),
];

impl PropKey {
    pub fn is_size(self) -> bool {
        use PropKey::*;
        matches!(
            self,
            Width
                | Height
                | MinWidth
                | MaxWidth
                | MinHeight
                | MaxHeight
                | Spacing
                | RowSpacing
                | MinCellWidth
                | CellHeight
                | Padding
                | PaddingH
                | PaddingV
                | PaddingTop
                | PaddingBottom
                | PaddingLeading
                | PaddingTrailing
                | Margin
                | MarginH
                | MarginV
                | MarginTop
                | MarginBottom
                | MarginLeading
                | MarginTrailing
        )
    }

    pub fn named(name: &str) -> Option<PropKey> {
        if let Some(&(_, key)) = PROP_ALIASES.iter().find(|(alias, _)| *alias == name) {
            return Some(key);
        }
        PropKey::ALL.iter().copied().find(|k| {
            k.name() == name
                && !k.is_slot_target()
                && !matches!(
                    k,
                    PropKey::MenuPoint
                        | PropKey::TapPoint
                        | PropKey::HoverPoint
                        | PropKey::AppModifier
                        | PropKey::Alone
                        | PropKey::MoveKeys
                )
        })
    }

    pub fn aliases() -> &'static [(&'static str, PropKey)] {
        PROP_ALIASES
    }

    pub fn is_internal(self) -> bool {
        use PropKey::*;
        matches!(
            self,
            Binding | Condition | Items | Key | MenuPoint | TapPoint | HoverPoint | AppModifier | Alone | MoveKeys
        ) || self.is_slot_target()
    }

    pub fn is_slot_target(self) -> bool {
        matches!(self, PropKey::ScrollBinding | PropKey::GeometryBinding)
    }

    pub fn affects_layout(self) -> bool {
        use PropKey::*;
        !matches!(
            self,
            Elastic
                | AppModifier
                | HitThrough
                | StripWheel
                | SecretField
                | BlocksPaging
                | SwallowsScroll
                | Controlled
                | ScrollBinding
                | GeometryBinding
                | MenuPoint
                | TapPoint
                | HoverPoint
                | AccessibilityUnclippedFrame
                | RevealsSpoilers
                | AccessibilitySelected
                | Reveal
                | OnReveal
                | ContentMode
                | Crossfade
                | Step
                | AccessibilityAction
                | OnAccessibilityAction
                | Corners
                | BorderSides
                | Particles
                | Replicate
                | Transform
                | Anchor
                | Blend
                | Backdrop
                | Stroke
                | Dash
                | LineCap
                | LineJoin
                | FillRule
                | Speed
                | TimeOffset
                | BeginTime
                | Scrub
                | Shader
                | Disabled
                | Gradient
                | ShadowStyle
                | Blur
                | Rotation3D
                | Mask
                | PathData
                | Rasterize
                | PressColor
                | PressScale
                | HoverColor
                | PressOpacity
                | OnLongPress
                | OnMenu
                | TapOnPress
                | OnLink
                | Limit
                | Hold
                | Background
                | Foreground
                | BorderColor
                | BorderWidth
                | BorderBackground
                | HoverBorder
                | PressBorder
                | Opacity
                | Shadow
                | CornerRadius
                | OnTap
                | OnChange
                | Binding
                | Clip
                | Animation
                | OffsetX
                | OffsetY
                | Scale
                | Rotation
                | Id
                | AccessibilityLabel
                | AccessibilityRole
                | AccessibilityValue
                | AccessibilityHelp
                | Keyframes
                | MatchedGeometry
                | OnDrag
                | OnMove
                | MoveKeys
                | Tint
                | Transition
                | Strikethrough
                | Underline
                | Selectable
                | Value
                | MinValue
                | MaxValue
                | ScaleX
                | ScaleY
                | ColorAnimation
                | ContentTransition
                | Physics
                | Body
                | OnSwipe
                | Blobs
                | Joint
                | OnHover
                | Allow
                | Scene3d
                | Node3d
                | PreventsCapture
                | Panel3d
                | OnRemove
                | Linear
                | Playback
                | OnScrub
                | Roll
                | ZIndex
                | MoveDisabled
                | HoverImage
                | PressImage
                | HoverTint
                | PressTint
                | Cursor
                | Backface
                | Cube
                | OnDrop
                | OnDropHover
                | DropKinds
                | Tooltip
                | Peaks
                | Bars
                | Position
                | OnPage
                | GlassGroup
                | OnDoubleTap
                | OnMagnify
                | OnRotate
                | OnPress
                | OnScroll
                | OnLook
                | ScrollIndicators
                | BelowNatives
                | YieldsToControls
                | TakesFocus
                | Focusable
                | AboveNatives
                | Knob
                | Origin
                | OnFocus
                | Loading
                | ChartType
                | AxisX
                | ChartRange
                | ChartVisible
                | OnZoom
                | OnZoomOut
                | LoadMore
                | Game
                | Sound
                | Audio
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PropValue {
    Constant(Value),
    Expr(i32),
    Binding(i32),
    Action(i32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Prop {
    pub key: PropKey,
    pub value: PropValue,
}

impl Prop {
    pub fn new(key: PropKey, value: PropValue) -> Prop {
        Prop { key, value }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Node {
    pub kind: NodeKind,
    pub props: Vec<Prop>,
    pub children: Vec<i32>,
    pub locals: u8,
}

impl Node {
    pub fn new(kind: NodeKind, props: Vec<Prop>, children: Vec<i32>) -> Node {
        Node { kind, props, children, locals: 0 }
    }

    pub fn component(&self) -> Option<usize> {
        let Some(PropValue::Constant(value)) = self.prop(PropKey::Value).filter(|_| self.kind == NodeKind::Component)
        else {
            return None;
        };
        value.as_int().and_then(|n| usize::try_from(n).ok())
    }

    pub fn prop(&self, key: PropKey) -> Option<&PropValue> {
        self.props.iter().find(|p| p.key == key).map(|p| &p.value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateSlot {
    pub name: Rc<str>,
    pub initial: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstValue {
    pub slot: i32,
    pub expr: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub source: i32,
    pub action: i32,
    pub takes_values: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub needed: Box<[i32]>,
    pub first: Box<[FirstValue]>,
    pub changes: Vec<Change>,
    pub own_names: bool,
    pub time: Option<i32>,
    pub sleeps_give_nothing: bool,
    pub places: Rc<[FaultPlace]>,
    pub components: Box<[Component]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub name: Rc<str>,
    pub given: Vec<Rc<str>>,
    pub values: Vec<ComponentValue>,
    pub root: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComponentValue {
    pub name: Rc<str>,
    pub first: FirstOf,
    pub follows: bool,
}

impl ComponentValue {
    pub fn is_worked_out_once(&self) -> bool {
        !self.follows && matches!(self.first, FirstOf::Expr(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FirstOf {
    Constant(Value),
    Expr(i32),
}

impl Component {
    pub fn count(&self) -> usize {
        self.given.len() + self.values.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaultCode {
    Index { expr: i32, at: u32 },
    Write { action: i32, op: u32 },
    Loop { action: i32 },
    Expression { expr: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultPlace {
    pub code: FaultCode,
    pub component: Rc<str>,
    pub file: Rc<str>,
    pub line: u32,
}

pub(crate) const ENGINE_NAMES: [&str; 6] = [".change", ".link", ".loadMore", ".fieldKey", ".key", ".keyUp"];

impl Document {
    pub fn components(&self) -> &[Component] {
        self.extra.as_ref().map_or(&[], |extra| &extra.components)
    }

    pub(crate) fn engine_name(&self, dotted: &'static str) -> &'static str {
        debug_assert!(ENGINE_NAMES.contains(&dotted));
        if self.extra.as_ref().is_some_and(|e| e.own_names) { dotted } else { &dotted[1..] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimerTarget {
    Discard,
    Bind,
    Local(i32),
    State(i32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AwaitBranch {
    pub function: i32,
    pub args: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AwaitSite {
    pub timeout: i32,
    pub waits: bool,
    pub result_local: i32,
    pub resume: i32,
    pub catch_local: i32,
    pub on_error: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ActionOp {
    Set { slot: i32, expr: i32 },
    Append { slot: i32, expr: i32 },
    Remove { slot: i32, index: i32 },
    Toggle { slot: i32 },
    Emit { name: Rc<str>, args: Vec<i32> },
    SetField { slot: i32, index: i32, field: Rc<str>, expr: i32 },
    Animate { duration: i32, curve: Option<i32>, ops: Vec<ActionOp> },
    Timer { kind: TimerKind, key: Option<i32>, delay: i32, target: TimerTarget, ops: Vec<ActionOp> },
    CancelTimer { expr: i32 },
    IfElse { cond: i32, then: Vec<ActionOp>, otherwise: Vec<ActionOp> },
    Host { function: i32, args: Vec<i32> },
    Bind { expr: i32 },
    SetLocal { index: i32, expr: i32 },
    SetIndex { slot: i32, index: i32, expr: i32 },
    AwaitHost { function: i32, args: Vec<i32>, site: AwaitSite },
    AwaitGroup { race: bool, branches: Vec<AwaitBranch>, site: AwaitSite },
    Jump { action: i32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Overlap {
    #[default]
    Together,
    Exclusive,
    Latest,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Action {
    pub ops: Vec<ActionOp>,
    pub overlap: Overlap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler {
    pub name: Rc<str>,
    pub parameters: usize,
    pub action: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub slot: i32,
    pub function: i32,
    pub args: Vec<i32>,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub title: Rc<str>,
    pub state: Vec<StateSlot>,
    pub exprs: Vec<Expr>,
    pub actions: Vec<Action>,
    pub nodes: Vec<Node>,
    pub root: i32,
    pub functions: Vec<Rc<str>>,
    pub handlers: Vec<Handler>,
    pub sources: Box<[Source]>,
    pub meta: Record,
    pub extra: Option<Box<Extra>>,
}
