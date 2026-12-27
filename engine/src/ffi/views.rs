use core::ffi::c_void;

pub use super::*;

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
}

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
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomContent {
    pub name: LoomString,
    pub tint: LoomColor,
    pub bounds: LoomRect,
}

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
    pub parent: u32,
    pub end: u32,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomUpdate {
    pub items: *const LoomItem,
    pub item_count: usize,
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
    pub next: f64,
    pub moving_until: f64,
    pub cursor: LoomCursor,
    pub keeps_pointer: bool,
    pub kept_pointer: u32,
    pub focused: LoomId,
    pub focused_part: u32,
    pub tooltip_item: LoomId,
    pub tooltip: LoomString,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomTextSize {
    pub width: f64,
    pub height: f64,
    pub baseline: f64,
    pub last_baseline: f64,
    pub lines: u32,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomFault {
    pub kind: LoomFaultKind,
    pub view: *mut LoomView,
    pub component: LoomString,
    pub at: LoomSource,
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
    pub measure: Option<unsafe extern "C" fn(*mut c_void, *const LoomMeasure, *mut LoomPoint) -> bool>,
    pub call: Option<unsafe extern "C" fn(*mut c_void, u32, *const LoomValue, usize, *mut LoomAnswer)>,
    pub subscribe: Option<unsafe extern "C" fn(*mut c_void, u64, u32, *const LoomValue, usize, *mut LoomAnswer)>,
    pub unsubscribe: Option<unsafe extern "C" fn(*mut c_void, u64)>,
    pub read_rows: Option<unsafe extern "C" fn(*mut c_void, u64, u64, u64, *mut LoomAnswer)>,
    pub row_with_key: Option<unsafe extern "C" fn(*mut c_void, u64, *const LoomValue, *mut u64) -> LoomRowPlace>,
    pub string: Option<unsafe extern "C" fn(*mut c_void, LoomString, *const LoomValue, usize, *mut LoomAnswer)>,
    pub format: Option<unsafe extern "C" fn(*mut c_void, LoomFormat, *const LoomValue, usize, *mut LoomAnswer)>,
    pub wake: Option<unsafe extern "C" fn(*mut c_void)>,
    pub fault: Option<unsafe extern "C" fn(*mut c_void, *const LoomFault)>,
    pub functions: *const LoomString,
    pub function_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomTheme {
    pub colors: *const LoomNamedColor,
    pub color_count: usize,
    pub fonts: *const LoomNamedFont,
    pub font_count: usize,
    pub dark: bool,
    pub right_to_left: bool,
    pub less_motion: bool,
    pub screen_reader: bool,
    pub hold_time: f64,
    pub drag_distance: f64,
    pub hover_keeps_press: bool,
    pub hover_includes_parents: bool,
    pub halves_up: bool,
}

#[repr(C)]
pub struct LoomView {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomEvent {
    pub kind: LoomEventKind,
    pub function: u32,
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

pub const LOOM_FAULT_STEPS: LoomFaultKind = 1;

pub const LOOM_PAGE_FAILED: LoomStatus = 3;

const NO_LANGUAGE: LoomString = LoomString { data: "".as_ptr().cast(), size: 0 };

impl From<&LoomText> for super::LoomText {
    fn from(t: &LoomText) -> super::LoomText {
        super::LoomText {
            layout: t.layout,
            max_width: t.max_width,
            runs: t.runs,
            run_count: t.run_count,
            align: t.align,
            truncation: t.truncation,
            max_lines: t.max_lines,
            line_height: t.line_height,
            bounds: t.bounds,
            right_to_left: t.right_to_left,
            text_scale: 1.0,
            language: NO_LANGUAGE,
        }
    }
}

impl From<&LoomControl> for super::LoomControl {
    fn from(c: &LoomControl) -> super::LoomControl {
        super::LoomControl {
            kind: c.kind,
            look: c.look,
            value: c.value,
            mixed: c.mixed,
            min: c.min,
            max: c.max,
            step: c.step,
            ticks: c.ticks,
            titles: c.titles,
            title_count: c.title_count,
            tint: c.tint,
            bounds: c.bounds,
            text_scale: 1.0,
            language: NO_LANGUAGE,
        }
    }
}

impl From<&LoomFieldItem> for super::LoomFieldItem {
    fn from(f: &LoomFieldItem) -> super::LoomFieldItem {
        super::LoomFieldItem {
            text: f.text,
            placeholder: f.placeholder,
            look: f.look,
            font: f.font,
            color: f.color,
            max_lines: f.max_lines,
            max_length: f.max_length,
            secret: f.secret,
            bounds: f.bounds,
            text_scale: 1.0,
            language: NO_LANGUAGE,
        }
    }
}

impl From<&LoomContent> for super::LoomContent {
    fn from(c: &LoomContent) -> super::LoomContent {
        super::LoomContent { name: c.name, tint: c.tint, bounds: c.bounds, text_scale: 1.0, language: NO_LANGUAGE }
    }
}
