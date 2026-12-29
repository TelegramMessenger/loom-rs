//! The types of `include/loom.h`, field for field. The `abi` test fails when the two differ.

use core::ffi::{c_char, c_void};

use loom_page::curve::Shape;

pub mod views;

pub const LOOM_INTERFACE: u32 = 40;

pub type LoomId = u64;

#[repr(C)]
pub struct LoomContext {
    _private: [u8; 0],
}

pub type LoomRoot = u64;

pub type LoomPort = u64;

pub const LOOM_NO_INDEX: u32 = u32::MAX;

pub type LoomColor = u32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomString {
    pub data: *const c_char,
    pub size: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub type LoomValueKind = u32;
pub const LOOM_VALUE_NONE: LoomValueKind = 0;
pub const LOOM_VALUE_BOOL: LoomValueKind = 1;
pub const LOOM_VALUE_INT: LoomValueKind = 2;
pub const LOOM_VALUE_NUMBER: LoomValueKind = 3;
pub const LOOM_VALUE_STRING: LoomValueKind = 4;
pub const LOOM_VALUE_ITEMS: LoomValueKind = 5;
pub const LOOM_VALUE_RECORD: LoomValueKind = 6;
pub const LOOM_VALUE_LONG_LIST: LoomValueKind = 7;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomValueItems {
    pub data: *const LoomValue,
    pub size: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomValueRecord {
    pub data: *const LoomField,
    pub size: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomValueLongList {
    pub id: u64,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union LoomValueAs {
    pub boolean: bool,
    pub integer: i64,
    pub number: f64,
    pub string: LoomString,
    pub items: LoomValueItems,
    pub record: LoomValueRecord,
    pub long_list: LoomValueLongList,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomValue {
    pub kind: LoomValueKind,
    pub as_: LoomValueAs,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomField {
    pub name: LoomString,
    pub value: LoomValue,
}

pub type LoomProperty = u32;
pub const LOOM_PROPERTY_FRAME: LoomProperty = 0;
pub const LOOM_PROPERTY_OPACITY: LoomProperty = 1;
pub const LOOM_PROPERTY_OFFSET: LoomProperty = 2;
pub const LOOM_PROPERTY_SCALE: LoomProperty = 3;
pub const LOOM_PROPERTY_ROTATION: LoomProperty = 4;
pub const LOOM_PROPERTY_TILT: LoomProperty = 5;
pub const LOOM_PROPERTY_FADE: LoomProperty = 6;
pub const LOOM_PROPERTY_SHIFT: LoomProperty = 7;
pub const LOOM_PROPERTY_GROW: LoomProperty = 8;
pub const LOOM_PROPERTY_CORNERS: LoomProperty = 9;
pub const LOOM_PROPERTY_BACKGROUND: LoomProperty = 10;
pub const LOOM_PROPERTY_FOREGROUND: LoomProperty = 11;
pub const LOOM_PROPERTY_BORDER_COLOR: LoomProperty = 12;
pub const LOOM_PROPERTY_BORDER_WIDTH: LoomProperty = 13;
pub const LOOM_PROPERTY_SHADOW: LoomProperty = 14;
pub const LOOM_PROPERTY_BLUR: LoomProperty = 15;
pub const LOOM_PROPERTY_STROKE: LoomProperty = 16;
pub const LOOM_PROPERTY_VALUE: LoomProperty = 17;
pub const LOOM_PROPERTY_MODEL_POSITION: LoomProperty = 18;
pub const LOOM_PROPERTY_MODEL_ROTATION: LoomProperty = 19;
pub const LOOM_PROPERTY_MODEL_SCALE: LoomProperty = 20;

pub type LoomCurveKind = u32;
pub const LOOM_CURVE_LINEAR: LoomCurveKind = 0;
pub const LOOM_CURVE_BEZIER: LoomCurveKind = 1;
pub const LOOM_CURVE_SPRING: LoomCurveKind = 2;
pub const LOOM_CURVE_HOLD: LoomCurveKind = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomCurve {
    pub kind: LoomCurveKind,
    pub values: [f64; 4],
}

impl From<Shape> for LoomCurve {
    fn from(shape: Shape) -> LoomCurve {
        match shape {
            Shape::Linear => LoomCurve { kind: LOOM_CURVE_LINEAR, values: [0.0; 4] },
            Shape::Bezier(x1, y1, x2, y2) => LoomCurve { kind: LOOM_CURVE_BEZIER, values: [x1, y1, x2, y2] },
            Shape::Spring { mass, stiffness, damping, length } => {
                LoomCurve { kind: LOOM_CURVE_SPRING, values: [mass, stiffness, damping, length] }
            }
            Shape::Hold => LoomCurve { kind: LOOM_CURVE_HOLD, values: [0.0; 4] },
        }
    }
}

impl From<LoomCurve> for Shape {
    fn from(curve: LoomCurve) -> Shape {
        let [a, b, c, d] = curve.values;
        match curve.kind {
            LOOM_CURVE_BEZIER => Shape::Bezier(a, b, c, d),
            LOOM_CURVE_SPRING => Shape::Spring { mass: a, stiffness: b, damping: c, length: d },
            LOOM_CURVE_HOLD => Shape::Hold,
            _ => Shape::Linear,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomKeyFrame {
    pub at: f64,
    pub value: [f64; 4],
    pub curve: LoomCurve,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomAnimation {
    pub id: u64,
    pub property: LoomProperty,
    pub components: u8,
    pub reverses: bool,
    pub start: f64,
    pub duration: f64,
    pub times: f64,
    pub keys: *const LoomKeyFrame,
    pub key_count: usize,
}

pub type LoomGradientKind = u32;
pub const LOOM_GRADIENT_LINEAR: LoomGradientKind = 0;
pub const LOOM_GRADIENT_RADIAL: LoomGradientKind = 1;
pub const LOOM_GRADIENT_CONIC: LoomGradientKind = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomStop {
    pub at: f64,
    pub color: LoomColor,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomGradient {
    pub kind: LoomGradientKind,
    pub start: LoomPoint,
    pub end: LoomPoint,
    pub stops: *const LoomStop,
    pub stop_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomShadow {
    pub color: LoomColor,
    pub opacity: f64,
    pub radius: f64,
    pub x: f64,
    pub y: f64,
}

pub type LoomEdge = u32;
pub const LOOM_EDGE_TOP: LoomEdge = 0;
pub const LOOM_EDGE_BOTTOM: LoomEdge = 1;
pub const LOOM_EDGE_LEFT: LoomEdge = 2;
pub const LOOM_EDGE_RIGHT: LoomEdge = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomEdgeGradient {
    pub from: LoomEdge,
    pub share: bool,
    pub length: f64,
    pub stops: *const LoomStop,
    pub stop_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomBorder {
    pub color: LoomColor,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub dash: f64,
    pub gap: f64,
    pub dash_start: f64,
    pub background_inside: bool,
    pub gradient: *const LoomEdgeGradient,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomStyle {
    pub opacity: f64,
    pub fade: f64,
    pub anchor: LoomPoint,
    pub offset: LoomPoint,
    pub shift: LoomPoint,
    pub scale: LoomPoint,
    pub grow: LoomPoint,
    pub tilt: LoomPoint,
    pub rotation: f64,
    pub perspective: f64,
    pub matrix: *const f64,
    pub background: LoomColor,
    pub gradient: *const LoomGradient,
    pub material: LoomString,
    pub border: *const LoomBorder,
    pub shadow: *const LoomShadow,
    pub corners: [f64; 4],
    pub smooth_corners: bool,
    pub clips: bool,
    pub hides_back: bool,
    pub mirrored: bool,
    pub blur: f64,
}

pub type LoomItemKind = u32;
pub const LOOM_ITEM_GROUP: LoomItemKind = 0;
pub const LOOM_ITEM_TEXT: LoomItemKind = 1;
pub const LOOM_ITEM_IMAGE: LoomItemKind = 2;
pub const LOOM_ITEM_PATH: LoomItemKind = 3;
pub const LOOM_ITEM_CONTROL: LoomItemKind = 4;
pub const LOOM_ITEM_FIELD: LoomItemKind = 5;
pub const LOOM_ITEM_CONTENT: LoomItemKind = 6;
pub const LOOM_ITEM_SCROLL: LoomItemKind = 7;
pub const LOOM_ITEM_SCENE: LoomItemKind = 8;

pub type LoomFontFlags = u32;
pub const LOOM_FONT_ITALIC: LoomFontFlags = 1;
pub const LOOM_FONT_MONOSPACED: LoomFontFlags = 2;
pub const LOOM_FONT_EVEN_DIGITS: LoomFontFlags = 4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomFont {
    pub family: LoomString,
    pub size: f64,
    pub weight: u32,
    pub flags: LoomFontFlags,
}

pub type LoomRunFlags = u32;
pub const LOOM_RUN_UNDERLINE: LoomRunFlags = 1;
pub const LOOM_RUN_STRIKETHROUGH: LoomRunFlags = 2;
pub const LOOM_RUN_LINK: LoomRunFlags = 4;
pub const LOOM_RUN_STARTS_LINK: LoomRunFlags = 8;
pub const LOOM_RUN_SPOILER: LoomRunFlags = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomRun {
    pub text: LoomString,
    pub image: LoomString,
    pub image_size: LoomPoint,
    pub font: LoomFont,
    pub color: LoomColor,
    pub flags: LoomRunFlags,
}

pub type LoomAlign = u32;
pub const LOOM_ALIGN_START: LoomAlign = 0;
pub const LOOM_ALIGN_CENTER: LoomAlign = 1;
pub const LOOM_ALIGN_END: LoomAlign = 2;
pub const LOOM_ALIGN_NATURAL: LoomAlign = 3;

pub type LoomTruncation = u32;
pub const LOOM_TRUNCATE_END: LoomTruncation = 0;
pub const LOOM_TRUNCATE_MIDDLE: LoomTruncation = 1;
pub const LOOM_TRUNCATE_START: LoomTruncation = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomText {
    pub layout: u64,
    pub max_width: f64,
    pub runs: *const LoomRun,
    pub run_count: usize,
    pub align: LoomAlign,
    pub truncation: LoomTruncation,
    pub max_lines: u32,
    pub line_height: f64,
    pub bounds: LoomRect,
    pub right_to_left: bool,
    pub text_scale: f64,
    pub language: LoomString,
}

pub type LoomFit = u32;
pub const LOOM_FIT_STRETCH: LoomFit = 0;
pub const LOOM_FIT_INSIDE: LoomFit = 1;
pub const LOOM_FIT_FILL: LoomFit = 2;
pub const LOOM_FIT_CENTER: LoomFit = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomImage {
    pub name: LoomString,
    pub fit: LoomFit,
    pub tint: LoomColor,
    pub bounds: LoomRect,
}

pub type LoomPathStep = u8;
pub const LOOM_PATH_MOVE: LoomPathStep = 0;
pub const LOOM_PATH_LINE: LoomPathStep = 1;
pub const LOOM_PATH_CURVE: LoomPathStep = 2;
pub const LOOM_PATH_CLOSE: LoomPathStep = 3;

pub type LoomLineEnd = u32;
pub const LOOM_LINE_END_FLAT: LoomLineEnd = 0;
pub const LOOM_LINE_END_ROUND: LoomLineEnd = 1;
pub const LOOM_LINE_END_SQUARE: LoomLineEnd = 2;

pub type LoomLineJoin = u32;
pub const LOOM_LINE_JOIN_SHARP: LoomLineJoin = 0;
pub const LOOM_LINE_JOIN_ROUND: LoomLineJoin = 1;
pub const LOOM_LINE_JOIN_FLAT: LoomLineJoin = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPath {
    pub steps: *const LoomPathStep,
    pub step_count: usize,
    pub points: *const LoomPoint,
    pub point_count: usize,
    pub even_odd: bool,
    pub fill: LoomColor,
    pub line: LoomColor,
    pub line_width: f64,
    pub line_end: LoomLineEnd,
    pub line_join: LoomLineJoin,
    pub line_from: f64,
    pub line_to: f64,
    pub dash: f64,
    pub gap: f64,
    pub dash_start: f64,
}

pub type LoomControlKind = u32;
pub const LOOM_CONTROL_SWITCH: LoomControlKind = 0;
pub const LOOM_CONTROL_SLIDER: LoomControlKind = 1;
pub const LOOM_CONTROL_PROGRESS: LoomControlKind = 2;
pub const LOOM_CONTROL_SPINNER: LoomControlKind = 3;
pub const LOOM_CONTROL_SEGMENTS: LoomControlKind = 4;
pub const LOOM_CONTROL_CHECK_BOX: LoomControlKind = 5;
pub const LOOM_CONTROL_RADIO_BUTTON: LoomControlKind = 6;
pub const LOOM_CONTROL_COMBO_BOX: LoomControlKind = 7;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomControl {
    pub kind: LoomControlKind,
    pub look: LoomString,
    pub value: f64,
    pub mixed: bool,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub ticks: f64,
    pub titles: *const LoomString,
    pub title_count: usize,
    pub tint: LoomColor,
    pub bounds: LoomRect,
    pub text_scale: f64,
    pub language: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomFieldItem {
    pub text: LoomString,
    pub placeholder: LoomString,
    pub look: LoomString,
    pub font: LoomFont,
    pub color: LoomColor,
    pub max_lines: u32,
    pub max_length: u32,
    pub secret: bool,
    pub bounds: LoomRect,
    pub text_scale: f64,
    pub language: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomContent {
    pub name: LoomString,
    pub tint: LoomColor,
    pub bounds: LoomRect,
    pub text_scale: f64,
    pub language: LoomString,
}

pub type LoomScrollFlags = u32;
pub const LOOM_SCROLL_ACROSS: LoomScrollFlags = 1;
pub const LOOM_SCROLL_HIDES_BAR: LoomScrollFlags = 2;
pub const LOOM_SCROLL_BOUNCES_START: LoomScrollFlags = 4;
pub const LOOM_SCROLL_BOUNCES_END: LoomScrollFlags = 8;
pub const LOOM_SCROLL_PAGES: LoomScrollFlags = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomScroll {
    pub flags: LoomScrollFlags,
    pub min: f64,
    pub max: f64,
    pub ready_from: f64,
    pub ready_to: f64,
    pub bar_start: f64,
    pub bar_end: f64,
    pub look: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSticky {
    pub scroll: LoomId,
    pub inset: f64,
    pub limit: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomLift {
    pub scroll: LoomId,
    pub at: LoomPoint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSwipeAction {
    pub id: LoomString,
    pub title: LoomString,
    pub icon: LoomString,
    pub color: LoomColor,
    pub icon_color: LoomColor,
    pub text_color: LoomColor,
    pub destructive: bool,
    pub fill: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSwipe {
    pub leading: *const LoomSwipeAction,
    pub leading_count: usize,
    pub trailing: *const LoomSwipeAction,
    pub trailing_count: usize,
    pub edge: f64,
    pub trailing_inset: f64,
    pub pills: bool,
    pub surface: LoomColor,
    pub surface_radius: f64,
    pub surface_inset: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomVector {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub type LoomModelKind = u32;
pub const LOOM_MODEL_GROUP: LoomModelKind = 0;
pub const LOOM_MODEL_FILE: LoomModelKind = 1;
pub const LOOM_MODEL_BOX: LoomModelKind = 2;
pub const LOOM_MODEL_SPHERE: LoomModelKind = 3;
pub const LOOM_MODEL_PLANE: LoomModelKind = 4;
pub const LOOM_MODEL_PAGE: LoomModelKind = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomModel {
    pub id: LoomId,
    pub parent: u32,
    pub kind: LoomModelKind,
    pub file: LoomString,
    pub material: LoomString,
    pub color: LoomColor,
    pub position: LoomVector,
    pub rotation: LoomVector,
    pub scale: LoomVector,
    pub clip: LoomString,
    pub clip_start: f64,
    pub clip_speed: f64,
    pub page: LoomId,
    pub animations: *const LoomAnimation,
    pub animation_count: usize,
}

pub type LoomLightKind = u32;
pub const LOOM_LIGHT_AMBIENT: LoomLightKind = 0;
pub const LOOM_LIGHT_DISTANT: LoomLightKind = 1;
pub const LOOM_LIGHT_POINT: LoomLightKind = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomLight {
    pub kind: LoomLightKind,
    pub color: LoomColor,
    pub intensity: f64,
    pub range: f64,
    pub position: LoomVector,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomCamera {
    pub position: LoomVector,
    pub target: LoomVector,
    pub angle: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomScene {
    pub camera: LoomCamera,
    pub lights: *const LoomLight,
    pub light_count: usize,
    pub models: *const LoomModel,
    pub model_count: usize,
    pub paused: bool,
}

pub type LoomItemFlags = u32;
pub const LOOM_IS_LEAVING: LoomItemFlags = 1;
pub const LOOM_IS_DISABLED: LoomItemFlags = 2;
pub const LOOM_IS_HOVERED: LoomItemFlags = 4;
pub const LOOM_IS_PRESSED: LoomItemFlags = 8;
pub const LOOM_IS_FOCUSED: LoomItemFlags = 16;
pub const LOOM_TAKES_FOCUS: LoomItemFlags = 32;
pub const LOOM_IS_ON_MODEL: LoomItemFlags = 64;
pub const LOOM_IS_RIGHT_TO_LEFT: LoomItemFlags = 128;
pub const LOOM_IS_LANDING: LoomItemFlags = 256;
pub const LOOM_TAB_PASSES: LoomItemFlags = 512;

#[repr(C)]
#[derive(Clone, Copy)]
pub union LoomItemAs {
    pub text: *const LoomText,
    pub image: *const LoomImage,
    pub path: *const LoomPath,
    pub control: *const LoomControl,
    pub field: *const LoomFieldItem,
    pub content: *const LoomContent,
    pub scroll: *const LoomScroll,
    pub scene: *const LoomScene,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomItem {
    pub id: LoomId,
    pub kind: LoomItemKind,
    pub flags: LoomItemFlags,
    pub frame: LoomRect,
    pub name: LoomString,
    pub style: *const LoomStyle,
    pub sticky: *const LoomSticky,
    pub lift: *const LoomLift,
    pub swipe: *const LoomSwipe,
    pub animations: *const LoomAnimation,
    pub animation_count: usize,
    pub modifiers: *const LoomValue,
    pub as_: LoomItemAs,
}

pub type LoomChangeFlags = u32;
pub const LOOM_CHANGE_ADDED: LoomChangeFlags = 1;
pub const LOOM_CHANGE_FRAME: LoomChangeFlags = 2;
pub const LOOM_CHANGE_STYLE: LoomChangeFlags = 4;
pub const LOOM_CHANGE_CONTENT: LoomChangeFlags = 8;
pub const LOOM_CHANGE_ANIMATIONS: LoomChangeFlags = 16;
pub const LOOM_CHANGE_CHILDREN: LoomChangeFlags = 32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomChange {
    pub index: u32,
    pub what: LoomChangeFlags,
}

pub type LoomCursor = u32;
pub const LOOM_CURSOR_ARROW: LoomCursor = 0;
pub const LOOM_CURSOR_HAND: LoomCursor = 1;
pub const LOOM_CURSOR_TEXT: LoomCursor = 2;
pub const LOOM_CURSOR_RESIZE_X: LoomCursor = 3;
pub const LOOM_CURSOR_RESIZE_Y: LoomCursor = 4;

pub type LoomRole = u32;
pub const LOOM_ROLE_GROUP: LoomRole = 0;
pub const LOOM_ROLE_TEXT: LoomRole = 1;
pub const LOOM_ROLE_HEADING: LoomRole = 2;
pub const LOOM_ROLE_IMAGE: LoomRole = 3;
pub const LOOM_ROLE_LINK: LoomRole = 4;
pub const LOOM_ROLE_BUTTON: LoomRole = 5;
pub const LOOM_ROLE_CHECK_BOX: LoomRole = 6;
pub const LOOM_ROLE_RADIO_BUTTON: LoomRole = 7;
pub const LOOM_ROLE_SWITCH: LoomRole = 8;
pub const LOOM_ROLE_SLIDER: LoomRole = 9;
pub const LOOM_ROLE_PROGRESS: LoomRole = 10;
pub const LOOM_ROLE_TAB: LoomRole = 11;
pub const LOOM_ROLE_LIST: LoomRole = 12;
pub const LOOM_ROLE_ROW: LoomRole = 13;
pub const LOOM_ROLE_FIELD: LoomRole = 14;
pub const LOOM_ROLE_CONTENT: LoomRole = 15;
pub const LOOM_ROLE_COMBO_BOX: LoomRole = 16;

pub type LoomSpokenFlags = u32;
pub const LOOM_SPOKEN_PRESS: LoomSpokenFlags = 1;
pub const LOOM_SPOKEN_MENU: LoomSpokenFlags = 2;
pub const LOOM_SPOKEN_TOGGLE: LoomSpokenFlags = 4;
pub const LOOM_SPOKEN_ON: LoomSpokenFlags = 8;
pub const LOOM_SPOKEN_SELECTABLE: LoomSpokenFlags = 16;
pub const LOOM_SPOKEN_SELECTED: LoomSpokenFlags = 32;
pub const LOOM_SPOKEN_FOCUSABLE: LoomSpokenFlags = 64;
pub const LOOM_SPOKEN_DISABLED: LoomSpokenFlags = 128;
pub const LOOM_SPOKEN_HAS_VALUE: LoomSpokenFlags = 256;
pub const LOOM_SPOKEN_MIXED: LoomSpokenFlags = 512;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSpoken {
    pub item: LoomId,
    pub part: u32,
    pub parent: u32,
    pub end: u32,
    pub role: LoomRole,
    pub flags: LoomSpokenFlags,
    pub label: LoomString,
    pub value_text: LoomString,
    pub help: LoomString,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub place: u64,
    pub places: u64,
    pub actions: *const LoomString,
    pub action_count: usize,
}

pub type LoomSpokenChangeFlags = u32;
pub const LOOM_SPOKEN_CHANGE_ADDED: LoomSpokenChangeFlags = 1;
pub const LOOM_SPOKEN_CHANGE_NAME: LoomSpokenChangeFlags = 2;
pub const LOOM_SPOKEN_CHANGE_VALUE: LoomSpokenChangeFlags = 4;
pub const LOOM_SPOKEN_CHANGE_STATE: LoomSpokenChangeFlags = 8;
pub const LOOM_SPOKEN_CHANGE_CHILDREN: LoomSpokenChangeFlags = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSpokenChange {
    pub index: u32,
    pub what: LoomSpokenChangeFlags,
    pub flags: LoomSpokenFlags,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSpokenGone {
    pub item: LoomId,
    pub part: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPlace {
    pub parent: u32,
    pub end: u32,
    pub item: *const LoomItem,
}

pub type LoomPortState = u32;
pub const LOOM_PORT_READY: LoomPortState = 0;
pub const LOOM_PORT_WAITS: LoomPortState = 1;
pub const LOOM_PORT_FAILED: LoomPortState = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPortFrame {
    pub port: LoomPort,
    pub state: LoomPortState,
    pub why: LoomString,
    pub width: f64,
    pub height: f64,
    pub places: *const LoomPlace,
    pub place_count: usize,
    pub focused: LoomId,
    pub focused_part: u32,
    pub moving_until: f64,
    pub flying_until: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomFrame {
    pub root: LoomRoot,
    pub now: f64,
    pub scale: f64,
    pub assets: u64,
    pub ports: *const LoomPortFrame,
    pub port_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPortUpdate {
    pub port: LoomPort,
    pub index: u32,
    pub changes: *const LoomChange,
    pub change_count: usize,
    pub removed: *const LoomId,
    pub removed_count: usize,
    pub spoken: *const LoomSpoken,
    pub spoken_count: usize,
    pub spoken_changes: *const LoomSpokenChange,
    pub spoken_change_count: usize,
    pub spoken_removed: *const LoomSpokenGone,
    pub spoken_removed_count: usize,
    pub cursor: LoomCursor,
    pub keeps_pointer: bool,
    pub kept_pointer: u32,
    pub tooltip_item: LoomId,
    pub tooltip: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomUpdate {
    pub frame: *const LoomFrame,
    pub ports: *const LoomPortUpdate,
    pub port_count: usize,
    pub next: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSample {
    pub port: u32,
    pub place: u32,
    pub property: LoomProperty,
    pub components: u8,
    pub value: [f64; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomTextSize {
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
    pub last_baseline: f64,
    pub lines: u32,
    pub line_end: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union LoomMeasureAs {
    pub image: *const LoomImage,
    pub control: *const LoomControl,
    pub field: *const LoomFieldItem,
    pub content: *const LoomContent,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomMeasure {
    pub kind: LoomItemKind,
    pub as_: LoomMeasureAs,
    pub max_width: f64,
    pub max_height: f64,
}

pub type LoomFormat = u32;
pub const LOOM_FORMAT_NUMBER: LoomFormat = 0;
pub const LOOM_FORMAT_PERCENT: LoomFormat = 1;
pub const LOOM_FORMAT_CURRENCY: LoomFormat = 2;
pub const LOOM_FORMAT_DATE: LoomFormat = 3;
pub const LOOM_FORMAT_RELATIVE_DATE: LoomFormat = 4;
pub const LOOM_FORMAT_FILE_SIZE: LoomFormat = 5;
pub const LOOM_FORMAT_DURATION: LoomFormat = 6;
pub const LOOM_FORMAT_UTC_OFFSET: LoomFormat = 7;

pub type LoomDateStyle = u32;
pub const LOOM_DATE_SHORT: LoomDateStyle = 0;
pub const LOOM_DATE_MEDIUM: LoomDateStyle = 1;
pub const LOOM_DATE_LONG: LoomDateStyle = 2;
pub const LOOM_DATE_TIME: LoomDateStyle = 3;
pub const LOOM_DATE_DATE_TIME: LoomDateStyle = 4;
pub const LOOM_DATE_RELATIVE_DATE_TIME: LoomDateStyle = 5;

pub type LoomDurationStyle = u32;
pub const LOOM_DURATION_UNITS: LoomDurationStyle = 0;
pub const LOOM_DURATION_CLOCK: LoomDurationStyle = 1;

#[repr(C)]
pub struct LoomAnswer {
    _private: [u8; 0],
}

pub type LoomRowPlace = u32;
pub const LOOM_ROW_UNKNOWN: LoomRowPlace = 0;
pub const LOOM_ROW_FOUND: LoomRowPlace = 1;
pub const LOOM_ROW_NOWHERE: LoomRowPlace = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomCaller {
    pub root: LoomRoot,
    pub port: LoomPort,
    pub tag: u64,
}

pub type LoomFaultKind = u32;
pub const LOOM_FAULT_INDEX: LoomFaultKind = 0;
pub const LOOM_FAULT_NUMBER: LoomFaultKind = 1;
pub const LOOM_FAULT_RECURSION: LoomFaultKind = 2;
pub const LOOM_FAULT_STEPS: LoomFaultKind = 3;
pub const LOOM_FAULT_APP: LoomFaultKind = 4;
pub const LOOM_FAULT_ENGINE: LoomFaultKind = 5;

pub type LoomFaultStops = u32;
pub const LOOM_STOPS_ACTION: LoomFaultStops = 0;
pub const LOOM_STOPS_BOUNDARY: LoomFaultStops = 1;
pub const LOOM_STOPS_PORT: LoomFaultStops = 2;
pub const LOOM_STOPS_ROOT: LoomFaultStops = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomSource {
    pub file: LoomString,
    pub line: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomFault {
    pub kind: LoomFaultKind,
    pub stops: LoomFaultStops,
    pub root: LoomRoot,
    pub port: LoomPort,
    pub tag: u64,
    pub page: LoomString,
    pub component: LoomString,
    pub at: LoomSource,
    pub used: LoomSource,
    pub engine: LoomSource,
    pub message: LoomString,
    pub details: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomApp {
    pub context: *mut c_void,
    pub measure_text: Option<unsafe extern "C" fn(*mut c_void, *const LoomText, *mut LoomTextSize)>,
    pub text_at: Option<unsafe extern "C" fn(*mut c_void, *const LoomText, LoomPoint, LoomPoint) -> u32>,
    pub forget_text: Option<unsafe extern "C" fn(*mut c_void, u64)>,
    pub measure:
        Option<unsafe extern "C" fn(*mut c_void, *const LoomCaller, *const LoomMeasure, *mut LoomTextSize) -> bool>,
    pub call:
        Option<unsafe extern "C" fn(*mut c_void, *const LoomCaller, u32, *const LoomValue, usize, *mut LoomAnswer)>,
    pub subscribe: Option<
        unsafe extern "C" fn(*mut c_void, *const LoomCaller, u64, u32, *const LoomValue, usize, *mut LoomAnswer),
    >,
    pub unsubscribe: Option<unsafe extern "C" fn(*mut c_void, u64)>,
    pub read_rows: Option<unsafe extern "C" fn(*mut c_void, *const LoomCaller, u64, u64, u64, *mut LoomAnswer)>,
    pub row_with_key:
        Option<unsafe extern "C" fn(*mut c_void, *const LoomCaller, u64, *const LoomValue, *mut u64) -> LoomRowPlace>,
    pub string:
        Option<unsafe extern "C" fn(*mut c_void, LoomString, LoomString, *const LoomValue, usize, *mut LoomAnswer)>,
    pub format:
        Option<unsafe extern "C" fn(*mut c_void, LoomString, LoomFormat, *const LoomValue, usize, *mut LoomAnswer)>,
    pub port_at: Option<unsafe extern "C" fn(*mut c_void, LoomRoot, LoomPort, *mut LoomPoint) -> bool>,
    pub fault: Option<unsafe extern "C" fn(*mut c_void, *const LoomFault)>,
    pub wake: Option<unsafe extern "C" fn(*mut c_void, LoomRoot)>,
    pub functions: *const LoomString,
    pub function_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomModule {
    pub id: LoomString,
    pub text: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomCompile {
    pub source: LoomString,
    pub name: LoomString,
    pub prelude: LoomString,
    pub libraries: *const LoomString,
    pub library_count: usize,
    pub context: *mut c_void,
    pub module: Option<unsafe extern "C" fn(*mut c_void, LoomString, LoomString, *mut LoomModule) -> bool>,
    pub flags: LoomCompileFlags,
}

pub type LoomCompileFlags = u32;
pub const LOOM_COMPILE_PIXELS: LoomCompileFlags = 1;

pub type LoomStatus = u32;
pub const LOOM_OK: LoomStatus = 0;
pub const LOOM_BAD_CALL: LoomStatus = 1;
pub const LOOM_BAD_PAGE: LoomStatus = 2;
pub const LOOM_FAILED: LoomStatus = 3;
pub const LOOM_NOT_READY: LoomStatus = 4;
pub const LOOM_GONE: LoomStatus = 5;

#[repr(C)]
pub struct LoomPage {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomNamedColor {
    pub name: LoomString,
    pub color: LoomColor,
    pub gradient: *const LoomEdgeGradient,
    pub material: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomNamedFont {
    pub name: LoomString,
    pub font: LoomFont,
    pub line_height: f64,
}

pub type LoomEnvironmentParts = u32;
pub const LOOM_ENVIRONMENT_DARK: LoomEnvironmentParts = 1;
pub const LOOM_ENVIRONMENT_HIGH_CONTRAST: LoomEnvironmentParts = 2;
pub const LOOM_ENVIRONMENT_RIGHT_TO_LEFT: LoomEnvironmentParts = 4;
pub const LOOM_ENVIRONMENT_REDUCED_MOTION: LoomEnvironmentParts = 8;
pub const LOOM_ENVIRONMENT_POWER_SAVING: LoomEnvironmentParts = 16;
pub const LOOM_ENVIRONMENT_TEXT_SCALE: LoomEnvironmentParts = 32;
pub const LOOM_ENVIRONMENT_LANGUAGE: LoomEnvironmentParts = 64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomEnvironment {
    pub colors: *const LoomNamedColor,
    pub color_count: usize,
    pub fonts: *const LoomNamedFont,
    pub font_count: usize,
    pub values: *const LoomField,
    pub value_count: usize,
    pub parts: LoomEnvironmentParts,
    pub dark: bool,
    pub high_contrast: bool,
    pub right_to_left: bool,
    pub reduced_motion: bool,
    pub power_saving: bool,
    pub text_scale: f64,
    pub language: LoomString,
    pub assets: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomRootSettings {
    pub scale: f64,
    pub halves_up: bool,
    pub hold_time: f64,
    pub drag_distance: f64,
    pub hover_keeps_press: bool,
    pub hover_includes_parents: bool,
    pub screen_reader: bool,
    pub active: bool,
    pub largest: LoomPoint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPageSwap {
    pub from: *const LoomPage,
    pub to: *const LoomPage,
}

pub type LoomEventKind = u32;
pub const LOOM_EVENT_CALL: LoomEventKind = 0;
pub const LOOM_EVENT_NAMED: LoomEventKind = 1;
pub const LOOM_EVENT_SCROLL: LoomEventKind = 2;
pub const LOOM_EVENT_FOCUS: LoomEventKind = 3;
pub const LOOM_EVENT_CANCEL: LoomEventKind = 4;
pub const LOOM_EVENT_FAILED: LoomEventKind = 5;
pub const LOOM_EVENT_STATE: LoomEventKind = 6;
pub const LOOM_EVENT_CHOOSE: LoomEventKind = 7;
pub const LOOM_EVENT_GLIDE: LoomEventKind = 8;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomEvent {
    pub kind: LoomEventKind,
    pub function: u32,
    pub root: LoomRoot,
    pub port: LoomPort,
    pub tag: u64,
    pub call: u64,
    pub name: LoomString,
    pub arguments: *const LoomValue,
    pub argument_count: usize,
    pub item: LoomId,
    pub to: f64,
    pub duration: f64,
    pub curve: LoomCurve,
    pub until: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomRowChange {
    pub first: u64,
    pub removed: u64,
    pub added: u64,
}

pub type LoomModifiers = u32;
pub const LOOM_SHIFT: LoomModifiers = 1;
pub const LOOM_CONTROL: LoomModifiers = 2;
pub const LOOM_ALT: LoomModifiers = 4;
pub const LOOM_COMMAND: LoomModifiers = 8;

pub type LoomPointerAction = u32;
pub const LOOM_POINTER_MOVE: LoomPointerAction = 0;
pub const LOOM_POINTER_DOWN: LoomPointerAction = 1;
pub const LOOM_POINTER_UP: LoomPointerAction = 2;
pub const LOOM_POINTER_WHEEL: LoomPointerAction = 3;
pub const LOOM_POINTER_LEAVE: LoomPointerAction = 4;
pub const LOOM_POINTER_CANCEL: LoomPointerAction = 5;
pub const LOOM_POINTER_MAGNIFY: LoomPointerAction = 6;
pub const LOOM_POINTER_ROTATE: LoomPointerAction = 7;

pub type LoomPhase = u32;
pub const LOOM_PHASE_NONE: LoomPhase = 0;
pub const LOOM_PHASE_BEGAN: LoomPhase = 1;
pub const LOOM_PHASE_CHANGED: LoomPhase = 2;
pub const LOOM_PHASE_ENDED: LoomPhase = 3;
pub const LOOM_PHASE_CANCELLED: LoomPhase = 4;

pub type LoomPointerKind = u32;
pub const LOOM_POINTER_MOUSE: LoomPointerKind = 0;
pub const LOOM_POINTER_TOUCH: LoomPointerKind = 1;
pub const LOOM_POINTER_PEN: LoomPointerKind = 2;

pub type LoomButton = u32;
pub const LOOM_BUTTON_LEFT: LoomButton = 0;
pub const LOOM_BUTTON_RIGHT: LoomButton = 1;
pub const LOOM_BUTTON_MIDDLE: LoomButton = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPointer {
    pub action: LoomPointerAction,
    pub kind: LoomPointerKind,
    pub id: u32,
    pub button: LoomButton,
    pub modifiers: LoomModifiers,
    pub clicks: u32,
    pub position: LoomPoint,
    pub wheel: LoomPoint,
    pub phase: LoomPhase,
    pub momentum: bool,
    pub precise: bool,
    pub taken: bool,
    pub amount: f64,
    pub time: f64,
}

pub type LoomPointerFlags = u32;
pub const LOOM_POINTER_USED: LoomPointerFlags = 1;
pub const LOOM_POINTER_KEEPS: LoomPointerFlags = 2;
pub const LOOM_POINTER_KEEPS_ACROSS: LoomPointerFlags = 4;
pub const LOOM_POINTER_KEEPS_DOWN: LoomPointerFlags = 8;
pub const LOOM_POINTER_FOCUSES: LoomPointerFlags = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPointerResult {
    pub flags: LoomPointerFlags,
    pub item: LoomId,
    pub scroll: LoomId,
    pub cursor: LoomCursor,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomKey {
    pub name: LoomString,
    pub modifiers: LoomModifiers,
    pub field: LoomId,
    pub down: bool,
    pub repeats: bool,
    pub sends: bool,
    pub time: f64,
}

pub type LoomKeyResult = u32;
pub const LOOM_KEY_UNUSED: LoomKeyResult = 0;
pub const LOOM_KEY_USED: LoomKeyResult = 1;
pub const LOOM_KEY_LEAVES_FORWARD: LoomKeyResult = 2;
pub const LOOM_KEY_LEAVES_BACK: LoomKeyResult = 3;

pub type LoomFocus = u32;
pub const LOOM_FOCUS_NONE: LoomFocus = 0;
pub const LOOM_FOCUS_ITEM: LoomFocus = 1;
pub const LOOM_FOCUS_FIRST: LoomFocus = 2;
pub const LOOM_FOCUS_LAST: LoomFocus = 3;
pub const LOOM_FOCUS_PRESSED: LoomFocus = 4;

pub type LoomSpokenAction = u32;
pub const LOOM_DO_PRESS: LoomSpokenAction = 0;
pub const LOOM_DO_MENU: LoomSpokenAction = 1;
pub const LOOM_DO_SHOW: LoomSpokenAction = 2;
pub const LOOM_DO_OTHER: LoomSpokenAction = 3;
