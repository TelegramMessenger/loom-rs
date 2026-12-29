#![cfg(windows)]

use std::ffi::c_void;
use std::path::Path;
use std::ptr::NonNull;

use loom_engine::ffi::{
    LOOM_ALIGN_CENTER, LOOM_ALIGN_END, LOOM_ALIGN_NATURAL, LOOM_ALIGN_START, LOOM_NO_INDEX, LoomAlign, LoomApp,
    LoomFocus, LoomId, LoomKeyResult, LoomModifiers, LoomNamedColor, LoomPointer, LoomPointerResult, LoomRect,
    LoomString, LoomTextSize, LoomValue,
};

#[repr(C)]
struct LoomWindowsSession {
    _private: [u8; 0],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaterialShape {
    Flat,
    Fading,
    Blurred,
    Acrylic { opacity: f64, luminosity: f64 },
    PresenterBlur { saturation: f64 },
    PresenterUnknown,
}

#[derive(Clone, Copy, Debug)]
pub struct Material<'a> {
    pub name: &'a str,
    pub shape: MaterialShape,
    pub color: u32,
    pub blur: f64,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug)]
pub enum Given {
    NoFunction,
    Device,
    LostDevice,
    Nothing,
    NoDirect2D,
    AnotherCompositors,
}

#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Replaces {
    Now,
    OnAWorker,
    InAPicture,
    WithNoDirect2D,
}

#[repr(C)]
struct RawMaterial {
    name: LoomString,
    kind: u32,
    color: u32,
    blur: f64,
    opacity: f64,
    luminosity: f64,
    saturation: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeColor<'a> {
    pub name: &'a str,
    pub color: u32,
    pub material: &'a str,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Restyle {
    pub tilt_x: f64,
    pub tilt_y: f64,
    pub perspective: f64,
    pub blur: f64,
    pub hides_back: bool,
    pub mirrored: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    pub build_seconds: f64,
    pub draw_seconds: f64,
    pub total_seconds: f64,
    pub scale: f64,
    pub private_bytes: i64,
    pub dwm_bytes: i64,
    pub gpu_bytes: i64,
    pub dwm_gpu_bytes: i64,
    pub objects: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollCost {
    pub seconds: f64,
    pub thread_seconds: f64,
    pub process_seconds: f64,
    pub dwm_seconds: f64,
    pub at: f64,
    pub slowest: f64,
    pub updates: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pushes {
    pub count: u32,
    pub gap: f64,
    pub seconds: f64,
}

#[repr(C)]
struct RawTextCase {
    text: LoomString,
    size: f64,
    weight: u32,
    flags: u32,
    max_width: f64,
    max_lines: u32,
    truncation: u32,
    line_height: f64,
    family: LoomString,
    text_scale: f64,
    align: LoomAlign,
    right_to_left: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextCase {
    pub text: String,
    pub size: f64,
    pub weight: u32,
    pub flags: u32,
    pub max_width: f64,
    pub max_lines: u32,
    pub truncation: u32,
    pub line_height: f64,
    pub family: String,
    pub text_scale: f64,
    pub align: LoomAlign,
    pub right_to_left: bool,
}

impl TextCase {
    pub fn parse(line: &str) -> Option<TextCase> {
        let (head, text) = line.split_once(" | ")?;
        let mut case = TextCase {
            text: text.to_string(),
            size: 15.0,
            weight: 400,
            flags: 0,
            max_width: f64::INFINITY,
            max_lines: 0,
            truncation: 0,
            line_height: 0.0,
            family: String::new(),
            text_scale: 1.0,
            align: LOOM_ALIGN_START,
            right_to_left: false,
        };
        for word in head.split_whitespace() {
            match word {
                "italic" => case.flags |= 1,
                "mono" => case.flags |= 2,
                "digits" => case.flags |= 4,
                "middle" => case.truncation = 1,
                "start" => case.truncation = 2,
                "centred" => case.align = LOOM_ALIGN_CENTER,
                "end" => case.align = LOOM_ALIGN_END,
                "natural" => case.align = LOOM_ALIGN_NATURAL,
                "rtl" => case.right_to_left = true,
                _ => match word.split_once('=') {
                    Some(("size", v)) => case.size = v.parse().ok()?,
                    Some(("weight", v)) => case.weight = v.parse().ok()?,
                    Some(("width", v)) => case.max_width = v.parse().ok()?,
                    Some(("lines", v)) => case.max_lines = v.parse().ok()?,
                    Some(("height", v)) => case.line_height = v.parse().ok()?,
                    _ => return None,
                },
            }
        }
        Some(case)
    }

    fn raw(&self) -> RawTextCase {
        RawTextCase {
            text: text(&self.text),
            size: self.size,
            weight: self.weight,
            flags: self.flags,
            max_width: self.max_width,
            max_lines: self.max_lines,
            truncation: self.truncation,
            line_height: self.line_height,
            family: text(&self.family),
            text_scale: self.text_scale,
            align: self.align,
            right_to_left: self.right_to_left,
        }
    }
}

pub struct Texts {
    raw: NonNull<c_void>,
    app: LoomApp,
}

impl Texts {
    pub fn open() -> Result<Texts, String> {
        let mut app = unsafe { std::mem::zeroed::<LoomApp>() };
        let raw =
            NonNull::new(unsafe { loom_windows_texts_open(&mut app) }).ok_or("DirectWrite could not be opened")?;
        Ok(Texts { raw, app })
    }

    pub fn app(&self) -> &LoomApp {
        &self.app
    }

    pub fn kept(&self) -> usize {
        unsafe { loom_windows_texts_kept(self.raw.as_ptr()) }
    }
}

impl Drop for Texts {
    fn drop(&mut self) {
        unsafe { loom_windows_texts_close(self.raw.as_ptr()) };
    }
}

pub fn text_cases(source: &str) -> Result<Vec<TextCase>, String> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| TextCase::parse(line).ok_or_else(|| format!("not a text case: {line}")))
        .collect()
}

pub fn measure_texts(cases: &[TextCase]) -> Result<Vec<LoomTextSize>, String> {
    let raw: Vec<RawTextCase> = cases.iter().map(TextCase::raw).collect();
    let mut sizes =
        vec![
            LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
            cases.len()
        ];
    check(unsafe { loom_windows_measure_texts(raw.as_ptr(), raw.len(), sizes.as_mut_ptr()) })?;
    Ok(sizes)
}

pub fn text_font(languages: &[&str], words: &str) -> Result<(String, String), String> {
    let languages: Vec<LoomString> = languages.iter().map(|language| text(language)).collect();
    let (mut locale, mut font) = (text(""), text(""));
    check(unsafe { loom_windows_text_font(languages.as_ptr(), languages.len(), text(words), &mut locale, &mut font) })?;
    Ok((owned(locale).unwrap_or_default(), owned(font).unwrap_or_default()))
}

pub fn use_fonts(folder: &Path, files: &[&str]) -> Result<(), String> {
    let folder = folder.to_string_lossy();
    let files: Vec<LoomString> = files.iter().map(|file| text(file)).collect();
    check(unsafe { loom_windows_use_fonts(text(&folder), files.as_ptr(), files.len()) })
}

pub fn xaml_texts(cases: &[TextCase]) -> Result<(Vec<LoomTextSize>, f64, f64), String> {
    let raw: Vec<RawTextCase> = cases.iter().map(TextCase::raw).collect();
    let mut sizes =
        vec![
            LoomTextSize { width: 0.0, height: 0.0, baseline: 0.0, last_baseline: 0.0, lines: 0, line_end: 0.0 };
            cases.len()
        ];
    let mut scale = 1.0;
    let mut text_scale = 1.0;
    check(unsafe {
        loom_windows_xaml_texts(raw.as_ptr(), raw.len(), sizes.as_mut_ptr(), &mut scale, &mut text_scale)
    })?;
    Ok((sizes, scale, text_scale))
}

#[repr(C)]
struct RawPicture {
    width: u32,
    height: u32,
    pixels: *mut u32,
}

unsafe extern "C" {
    fn loom_windows_error() -> LoomString;
    fn loom_windows_open(source: LoomString, width: f64, height: f64, scale: f64) -> *mut LoomWindowsSession;
    fn loom_windows_load(
        page: *const c_void,
        size: usize,
        width: f64,
        height: f64,
        scale: f64,
    ) -> *mut LoomWindowsSession;
    fn loom_windows_close(session: *mut LoomWindowsSession);
    fn loom_windows_update(session: *mut LoomWindowsSession, now: f64) -> bool;
    fn loom_windows_set(session: *mut LoomWindowsSession, name: LoomString, value: *const LoomValue) -> bool;
    fn loom_windows_send(
        session: *mut LoomWindowsSession,
        event: LoomString,
        arguments: *const LoomValue,
        count: usize,
    ) -> bool;
    fn loom_windows_resize(session: *mut LoomWindowsSession, width: f64, height: f64) -> bool;
    fn loom_windows_next(session: *mut LoomWindowsSession) -> f64;
    fn loom_windows_settles(settles: bool);
    fn loom_windows_pump();
    fn loom_windows_software_adapter() -> bool;
    fn loom_windows_cost_loom(
        source: LoomString,
        width: f64,
        height: f64,
        way: u32,
        amount: f64,
        pushes: u32,
        gap: f64,
        seconds: f64,
        cost: *mut Cost,
        scrolled: *mut ScrollCost,
    ) -> bool;
    fn loom_windows_cost_list(
        rows: u32,
        width: f64,
        height: f64,
        pushes: u32,
        step: f64,
        gap: f64,
        seconds: f64,
        cost: *mut Cost,
        scrolled: *mut ScrollCost,
    ) -> bool;
    fn loom_windows_cost_xaml(rows: u32, texts: bool, width: f64, height: f64, cost: *mut Cost) -> bool;
    fn loom_windows_measure_texts(cases: *const RawTextCase, count: usize, sizes: *mut LoomTextSize) -> bool;
    fn loom_windows_text_font(
        languages: *const LoomString,
        count: usize,
        words: LoomString,
        locale: *mut LoomString,
        font: *mut LoomString,
    ) -> bool;
    fn loom_windows_xaml_texts(
        cases: *const RawTextCase,
        count: usize,
        sizes: *mut LoomTextSize,
        scale: *mut f64,
        text_scale: *mut f64,
    ) -> bool;
    fn loom_windows_use_fonts(folder: LoomString, files: *const LoomString, count: usize) -> bool;
    fn loom_windows_halves_up(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_enlarge(session: *mut LoomWindowsSession, text_scale: f64) -> bool;
    fn loom_windows_body(session: *mut LoomWindowsSession, family: LoomString, size: f64) -> bool;
    fn loom_windows_capture(session: *mut LoomWindowsSession, picture: *mut RawPicture) -> bool;
    fn loom_windows_reference(session: *mut LoomWindowsSession, picture: *mut RawPicture) -> bool;
    fn loom_windows_visual_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_brush_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_material_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_theme(session: *mut LoomWindowsSession, colors: *const LoomNamedColor, count: usize) -> bool;
    fn loom_windows_materials(session: *mut LoomWindowsSession, materials: *const RawMaterial, count: usize) -> bool;
    fn loom_windows_surface_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_created_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_path_animation_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_engine_seconds(session: *mut LoomWindowsSession) -> f64;
    fn loom_windows_apply_seconds(session: *mut LoomWindowsSession) -> f64;
    fn loom_windows_commit_seconds(session: *mut LoomWindowsSession) -> f64;
    fn loom_windows_scrolled(session: *mut LoomWindowsSession, index: u32, to: f64) -> bool;
    fn loom_windows_check(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_item_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_text_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_text_at(session: *mut LoomWindowsSession, name: LoomString, x: f64, y: f64) -> u32;
    fn loom_windows_texts_open(app: *mut LoomApp) -> *mut c_void;
    fn loom_windows_texts_kept(texts: *mut c_void) -> usize;
    fn loom_windows_texts_close(texts: *mut c_void);
    fn loom_windows_restyle(session: *mut LoomWindowsSession, index: u32, restyle: *const Restyle) -> bool;
    fn loom_windows_path_way(way: u32);
    fn loom_windows_text_way(way: u32);
    fn loom_windows_text_family(family: LoomString);
    fn loom_windows_seek(session: *mut LoomWindowsSession, at: f64) -> bool;
    fn loom_windows_play(session: *mut LoomWindowsSession, seconds: f64, play: *mut Play) -> bool;
    fn loom_windows_spring_way(way: u32, steps: u32);
    fn loom_windows_now() -> f64;
    fn loom_windows_refresh_period() -> f64;
    fn loom_windows_utc_at(now: f64) -> f64;
    fn loom_windows_next_frame() -> f64;
    fn loom_windows_removable_device(removable: bool);
    fn loom_windows_shared_device(shared: bool);
    fn loom_windows_given_device(given: u32);
    fn loom_windows_app_has_device(session: *mut LoomWindowsSession, has: bool);
    fn loom_windows_app_was_asked(session: *mut LoomWindowsSession) -> u32;
    fn loom_windows_app_opens_another_context(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_app_closes_its_first_context(session: *mut LoomWindowsSession);
    fn loom_windows_waits_for_a_device(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_app_replaces(session: *mut LoomWindowsSession, place: u32) -> bool;
    fn loom_windows_app_draws(session: *mut LoomWindowsSession, draws: bool, drawn: &mut u32) -> bool;
    fn loom_windows_rescale(session: *mut LoomWindowsSession, scale: f64) -> bool;
    fn loom_windows_lose_device(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_hear_no_loss(session: *mut LoomWindowsSession);
    fn loom_windows_device_is_lost(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_shake(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_sparkles(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_fail_to_recover(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_devices_fail(session: *mut LoomWindowsSession, fail: bool);
    fn loom_windows_doubt_device(session: *mut LoomWindowsSession);
    fn loom_windows_device_outlives_its_page(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_refuse_device(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_replace_device(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_recover(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_repaint_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_reopen(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_bars(
        session: *mut LoomWindowsSession,
        shows: bool,
        dark: bool,
        always: bool,
        animates: bool,
    ) -> bool;
    fn loom_windows_controls(session: *mut LoomWindowsSession, dark: bool, animates: bool) -> bool;
    fn loom_windows_bar_hover(session: *mut LoomWindowsSession, index: u32, x: f64, y: f64) -> bool;
    fn loom_windows_bar_leave(session: *mut LoomWindowsSession, index: u32) -> bool;
    fn loom_windows_point(
        session: *mut LoomWindowsSession,
        pointer: *const LoomPointer,
        result: *mut LoomPointerResult,
        redirected: *mut LoomId,
    ) -> bool;
    fn loom_windows_wheel(session: *mut LoomWindowsSession, pointer: *const LoomPointer) -> bool;
    fn loom_windows_key(session: *mut LoomWindowsSession, key: *const KeyPress, result: *mut LoomKeyResult) -> bool;
    fn loom_windows_key_name(key: *const KeyPress, layout: u64) -> LoomString;
    fn loom_windows_enter(session: *mut LoomWindowsSession, from: LoomFocus, now: f64, took: *mut bool) -> bool;
    fn loom_windows_keyboard(session: *mut LoomWindowsSession, has: bool, now: f64) -> bool;
    fn loom_windows_focused(session: *mut LoomWindowsSession, part: *mut u32) -> LoomId;
    fn loom_windows_tick(session: *mut LoomWindowsSession, now: f64) -> f64;
    fn loom_windows_cancel(session: *mut LoomWindowsSession, now: f64) -> bool;
    fn loom_windows_kept(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_ripens(session: *mut LoomWindowsSession, before: f64) -> bool;
    fn loom_windows_next_event(session: *mut LoomWindowsSession) -> LoomString;
    fn loom_windows_cursor(session: *mut LoomWindowsSession) -> u32;
    fn loom_windows_tooltip(session: *mut LoomWindowsSession) -> LoomString;
    fn loom_windows_give(session: *mut LoomWindowsSession, index: u32, at: *const LoomRect) -> bool;
    fn loom_windows_item_id(session: *mut LoomWindowsSession, index: u32) -> LoomId;
    fn loom_windows_live(session: *mut LoomWindowsSession, wait: f64) -> bool;
    fn loom_windows_probe(
        session: *mut LoomWindowsSession,
        index: u32,
        value: LoomString,
        seconds: f64,
        samples: *mut Sample,
        capacity: usize,
    ) -> usize;
    fn loom_windows_scroll_index(session: *mut LoomWindowsSession, nth: u32) -> u32;
    fn loom_windows_scroll_to(session: *mut LoomWindowsSession, index: u32, to: f64) -> bool;
    fn loom_windows_scroll_at(session: *mut LoomWindowsSession, index: u32, at: *mut f64, rest: *mut f64) -> bool;
    fn loom_windows_scroll_touch(
        session: *mut LoomWindowsSession,
        index: u32,
        on: *mut bool,
        listed: *mut bool,
    ) -> bool;
    fn loom_windows_scroll_watch(
        session: *mut LoomWindowsSession,
        index: u32,
        velocity: f64,
        notches: f64,
        times: u32,
        gap: f64,
        until: u32,
        value: f64,
        busy: f64,
        updates: bool,
        rate: f64,
        scrolling: *mut Scrolling,
        samples: *mut Sample,
        count: *mut usize,
    ) -> bool;
    fn loom_windows_scroll_hear(session: *mut LoomWindowsSession, heard: *mut bool) -> bool;
    fn loom_windows_scroll_halt(session: *mut LoomWindowsSession, index: u32, at: *mut f64) -> bool;
    fn loom_windows_scroll_notches(
        session: *mut LoomWindowsSession,
        index: u32,
        first: f64,
        notches: *const f64,
        count: usize,
        rest: *mut f64,
        apart: *mut f64,
    ) -> bool;
    fn loom_windows_scroll_pace(session: *mut LoomWindowsSession, rate: f64, at: *mut f64) -> bool;
    fn loom_windows_scroll_pass(session: *mut LoomWindowsSession, seconds: f64, at: *mut f64) -> bool;
    fn loom_windows_model(
        session: *mut LoomWindowsSession,
        index: u32,
        what: LoomString,
        at: f64,
        value: *mut f64,
    ) -> bool;
    fn loom_windows_anchor_marks(
        session: *mut LoomWindowsSession,
        count: u32,
        spacing: f64,
        errors: *mut Sample,
    ) -> usize;
    fn loom_windows_images(folder: LoomString);
    fn loom_windows_dwm_private_bytes() -> usize;
    fn loom_windows_picture_free(picture: *mut RawPicture);
    fn loom_windows_save_png(picture: *const RawPicture, path: LoomString) -> bool;
    fn loom_windows_run(path: LoomString, controls: bool, exit_after: f64, capture: LoomString) -> i32;
}

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn owned(s: LoomString) -> Option<String> {
    (!s.data.is_null())
        .then(|| String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(s.data.cast(), s.size) }).into_owned())
}

fn error() -> String {
    owned(unsafe { loom_windows_error() }).unwrap_or_default()
}

fn check(ok: bool) -> Result<(), String> {
    if ok { Ok(()) } else { Err(error()) }
}

pub struct Picture {
    raw: RawPicture,
}

impl Picture {
    pub fn width(&self) -> u32 {
        self.raw.width
    }

    pub fn height(&self) -> u32 {
        self.raw.height
    }

    pub fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.raw.pixels, self.raw.width as usize * self.raw.height as usize) }
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        let path = path.to_str().ok_or("the path is not UTF-8")?;
        check(unsafe { loom_windows_save_png(&self.raw, text(path)) })
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { loom_windows_picture_free(&mut self.raw) };
    }
}

pub struct Session {
    raw: NonNull<LoomWindowsSession>,
}

impl Session {
    pub fn open(source: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
        let raw = unsafe { loom_windows_open(text(source), width, height, scale) };
        NonNull::new(raw).map(|raw| Session { raw }).ok_or_else(error)
    }

    pub fn load(page: &[u8], width: f64, height: f64, scale: f64) -> Result<Session, String> {
        let raw = unsafe { loom_windows_load(page.as_ptr().cast(), page.len(), width, height, scale) };
        NonNull::new(raw).map(|raw| Session { raw }).ok_or_else(error)
    }

    pub fn update(&mut self, now: f64) -> Result<(), String> {
        check(unsafe { loom_windows_update(self.raw.as_ptr(), now) })
    }

    pub fn set(&mut self, name: &str, value: &LoomValue) -> Result<(), String> {
        check(unsafe { loom_windows_set(self.raw.as_ptr(), text(name), value) })
    }

    pub fn send(&mut self, event: &str, arguments: &[LoomValue]) -> Result<(), String> {
        check(unsafe { loom_windows_send(self.raw.as_ptr(), text(event), arguments.as_ptr(), arguments.len()) })
    }

    pub fn resize(&mut self, width: f64, height: f64) -> Result<(), String> {
        check(unsafe { loom_windows_resize(self.raw.as_ptr(), width, height) })
    }

    pub fn next(&self) -> f64 {
        unsafe { loom_windows_next(self.raw.as_ptr()) }
    }

    fn picture(
        &mut self,
        draw: unsafe extern "C" fn(*mut LoomWindowsSession, *mut RawPicture) -> bool,
    ) -> Result<Picture, String> {
        let mut raw = RawPicture { width: 0, height: 0, pixels: std::ptr::null_mut() };
        check(unsafe { draw(self.raw.as_ptr(), &mut raw) })?;
        Ok(Picture { raw })
    }

    pub fn capture(&mut self) -> Result<Picture, String> {
        self.picture(loom_windows_capture)
    }

    pub fn reference(&mut self) -> Result<Picture, String> {
        self.picture(loom_windows_reference)
    }

    pub fn visual_count(&self) -> usize {
        unsafe { loom_windows_visual_count(self.raw.as_ptr()) }
    }

    pub fn brush_count(&self) -> usize {
        unsafe { loom_windows_brush_count(self.raw.as_ptr()) }
    }

    pub fn material_count(&self) -> usize {
        unsafe { loom_windows_material_count(self.raw.as_ptr()) }
    }

    pub fn set_theme(&mut self, colors: &[ThemeColor]) -> Result<(), String> {
        let raw: Vec<LoomNamedColor> = colors
            .iter()
            .map(|c| LoomNamedColor {
                name: text(c.name),
                color: c.color,
                gradient: std::ptr::null(),
                material: text(c.material),
            })
            .collect();
        check(unsafe { loom_windows_theme(self.raw.as_ptr(), raw.as_ptr(), raw.len()) })
    }

    pub fn set_materials(&mut self, materials: &[Material]) -> Result<(), String> {
        let raw: Vec<RawMaterial> = materials
            .iter()
            .map(|m| {
                let (kind, opacity, luminosity, saturation) = match m.shape {
                    MaterialShape::Flat => (0, 0.0, 0.0, 1.0),
                    MaterialShape::Fading => (1, 0.0, 0.0, 1.0),
                    MaterialShape::Blurred => (2, 0.0, 0.0, 1.0),
                    MaterialShape::Acrylic { opacity, luminosity } => (3, opacity, luminosity, 1.0),
                    MaterialShape::PresenterBlur { saturation } => (4, 0.0, 0.0, saturation),
                    MaterialShape::PresenterUnknown => (5, 0.0, 0.0, 1.0),
                };
                RawMaterial { name: text(m.name), kind, color: m.color, blur: m.blur, opacity, luminosity, saturation }
            })
            .collect();
        check(unsafe { loom_windows_materials(self.raw.as_ptr(), raw.as_ptr(), raw.len()) })
    }

    pub fn surface_count(&self) -> usize {
        unsafe { loom_windows_surface_count(self.raw.as_ptr()) }
    }

    pub fn repaint_count(&self) -> usize {
        unsafe { loom_windows_repaint_count(self.raw.as_ptr()) }
    }

    pub fn rescale(&mut self, scale: f64) -> Result<(), String> {
        check(unsafe { loom_windows_rescale(self.raw.as_ptr(), scale) })
    }

    pub fn round_halves_up(&mut self) -> Result<(), String> {
        check(unsafe { loom_windows_halves_up(self.raw.as_ptr()) })
    }

    pub fn enlarge(&mut self, text_scale: f64) -> Result<(), String> {
        check(unsafe { loom_windows_enlarge(self.raw.as_ptr(), text_scale) })
    }

    pub fn set_body_font(&mut self, family: &str, size: f64) -> Result<(), String> {
        check(unsafe { loom_windows_body(self.raw.as_ptr(), text(family), size) })
    }

    pub fn lose_device(&mut self) -> bool {
        unsafe { loom_windows_lose_device(self.raw.as_ptr()) }
    }

    pub fn reopen(&mut self) -> Result<(), String> {
        check(unsafe { loom_windows_reopen(self.raw.as_ptr()) })
    }

    pub fn hear_no_loss(&mut self) {
        unsafe { loom_windows_hear_no_loss(self.raw.as_ptr()) }
    }

    pub fn device_is_lost(&self) -> bool {
        unsafe { loom_windows_device_is_lost(self.raw.as_ptr()) }
    }

    pub fn shake(&mut self) -> bool {
        unsafe { loom_windows_shake(self.raw.as_ptr()) }
    }

    pub fn sparkles(&self) -> bool {
        unsafe { loom_windows_sparkles(self.raw.as_ptr()) }
    }

    pub fn fail_to_recover(&mut self) -> bool {
        unsafe { loom_windows_fail_to_recover(self.raw.as_ptr()) }
    }

    pub fn devices_fail(&mut self, fail: bool) {
        unsafe { loom_windows_devices_fail(self.raw.as_ptr(), fail) }
    }

    pub fn doubt_device(&mut self) {
        unsafe { loom_windows_doubt_device(self.raw.as_ptr()) }
    }

    pub fn app_has_device(&mut self, has: bool) {
        unsafe { loom_windows_app_has_device(self.raw.as_ptr(), has) }
    }

    pub fn app_was_asked(&self) -> u32 {
        unsafe { loom_windows_app_was_asked(self.raw.as_ptr()) }
    }

    pub fn app_opens_another_context(&mut self) -> bool {
        unsafe { loom_windows_app_opens_another_context(self.raw.as_ptr()) }
    }

    pub fn app_closes_its_first_context(&mut self) {
        unsafe { loom_windows_app_closes_its_first_context(self.raw.as_ptr()) }
    }

    pub fn waits_for_a_device(&self) -> bool {
        unsafe { loom_windows_waits_for_a_device(self.raw.as_ptr()) }
    }

    pub fn app_replaces(&mut self, place: Replaces) -> bool {
        unsafe { loom_windows_app_replaces(self.raw.as_ptr(), place as u32) }
    }

    pub fn app_draws(&mut self, draws: bool) -> Option<u32> {
        let mut drawn = 0;
        unsafe { loom_windows_app_draws(self.raw.as_ptr(), draws, &mut drawn) }.then_some(drawn)
    }

    pub fn device_outlives_its_page(self) -> bool {
        unsafe { loom_windows_device_outlives_its_page(self.raw.as_ptr()) }
    }

    pub fn refuse_device(&mut self) -> bool {
        unsafe { loom_windows_refuse_device(self.raw.as_ptr()) }
    }

    pub fn replace_device(&mut self) -> bool {
        unsafe { loom_windows_replace_device(self.raw.as_ptr()) }
    }

    pub fn recover(&mut self) -> Result<(), String> {
        check(unsafe { loom_windows_recover(self.raw.as_ptr()) })
    }

    pub fn path_animation_count(&self) -> usize {
        unsafe { loom_windows_path_animation_count(self.raw.as_ptr()) }
    }

    pub fn created_count(&self) -> usize {
        unsafe { loom_windows_created_count(self.raw.as_ptr()) }
    }

    pub fn check_against_fresh(&mut self) -> Result<(), String> {
        check(unsafe { loom_windows_check(self.raw.as_ptr()) })
    }

    pub fn item_count(&self) -> usize {
        unsafe { loom_windows_item_count(self.raw.as_ptr()) }
    }

    pub fn text_count(&self) -> usize {
        unsafe { loom_windows_text_count(self.raw.as_ptr()) }
    }

    pub fn text_at(&self, name: &str, x: f64, y: f64) -> Option<u32> {
        let run = unsafe { loom_windows_text_at(self.raw.as_ptr(), text(name), x, y) };
        (run != LOOM_NO_INDEX).then_some(run)
    }

    pub fn restyle(&mut self, index: u32, restyle: &Restyle) -> Result<(), String> {
        check(unsafe { loom_windows_restyle(self.raw.as_ptr(), index, restyle) })
    }

    pub fn seek(&mut self, at: f64) -> Result<(), String> {
        check(unsafe { loom_windows_seek(self.raw.as_ptr(), at) })
    }

    pub fn scroll_index(&self, nth: u32) -> Option<u32> {
        let index = unsafe { loom_windows_scroll_index(self.raw.as_ptr(), nth) };
        (index != LOOM_NO_INDEX).then_some(index)
    }

    pub fn scrolled(&mut self, index: u32, to: f64) -> Result<(), String> {
        check(unsafe { loom_windows_scrolled(self.raw.as_ptr(), index, to) })
    }

    pub fn scroll_to(&mut self, index: u32, to: f64) -> Result<(), String> {
        check(unsafe { loom_windows_scroll_to(self.raw.as_ptr(), index, to) })
    }

    pub fn set_bars(&mut self, bars: Option<Bars>) -> Result<(), String> {
        let look = bars.unwrap_or_default();
        check(unsafe { loom_windows_bars(self.raw.as_ptr(), bars.is_some(), look.dark, look.always, look.animates) })
    }

    pub fn set_controls(&mut self, look: Controls) -> Result<(), String> {
        check(unsafe { loom_windows_controls(self.raw.as_ptr(), look.dark, look.animates) })
    }

    pub fn hover(&mut self, index: u32, x: f64, y: f64) -> Result<(), String> {
        check(unsafe { loom_windows_bar_hover(self.raw.as_ptr(), index, x, y) })
    }

    pub fn leave(&mut self, index: u32) -> Result<(), String> {
        check(unsafe { loom_windows_bar_leave(self.raw.as_ptr(), index) })
    }

    pub fn point(&mut self, pointer: &LoomPointer) -> Result<(LoomPointerResult, [LoomId; 2]), String> {
        let mut result = LoomPointerResult { flags: 0, item: 0, scroll: 0, cursor: 0 };
        let mut redirected = [0; 2];
        check(unsafe { loom_windows_point(self.raw.as_ptr(), pointer, &mut result, redirected.as_mut_ptr()) })?;
        Ok((result, redirected))
    }

    pub fn wheel(&mut self, pointer: &LoomPointer) -> Result<(), String> {
        check(unsafe { loom_windows_wheel(self.raw.as_ptr(), pointer) })
    }

    pub fn key(&mut self, key: &KeyPress) -> Result<LoomKeyResult, String> {
        let mut result = 0;
        check(unsafe { loom_windows_key(self.raw.as_ptr(), key, &mut result) })?;
        Ok(result)
    }

    pub fn enter(&mut self, from: LoomFocus, now: f64) -> Result<bool, String> {
        let mut took = false;
        check(unsafe { loom_windows_enter(self.raw.as_ptr(), from, now, &mut took) })?;
        Ok(took)
    }

    pub fn keyboard(&mut self, has: bool, now: f64) -> Result<(), String> {
        check(unsafe { loom_windows_keyboard(self.raw.as_ptr(), has, now) })
    }

    pub fn focused(&self) -> (LoomId, Option<u32>) {
        let mut part = 0;
        let item = unsafe { loom_windows_focused(self.raw.as_ptr(), &mut part) };
        (item, (part != LOOM_NO_INDEX).then_some(part))
    }

    pub fn tick(&mut self, now: f64) -> f64 {
        unsafe { loom_windows_tick(self.raw.as_ptr(), now) }
    }

    pub fn cancel(&mut self, now: f64) -> bool {
        unsafe { loom_windows_cancel(self.raw.as_ptr(), now) }
    }

    pub fn kept(&self) -> bool {
        unsafe { loom_windows_kept(self.raw.as_ptr()) }
    }

    pub fn ripens(&mut self, before: f64) -> bool {
        unsafe { loom_windows_ripens(self.raw.as_ptr(), before) }
    }

    pub fn events(&mut self) -> Vec<String> {
        std::iter::from_fn(|| owned(unsafe { loom_windows_next_event(self.raw.as_ptr()) })).collect()
    }

    pub fn cursor(&self) -> u32 {
        unsafe { loom_windows_cursor(self.raw.as_ptr()) }
    }

    pub fn tooltip(&self) -> String {
        owned(unsafe { loom_windows_tooltip(self.raw.as_ptr()) }).unwrap_or_default()
    }

    pub fn give(&mut self, index: u32, at: Option<LoomRect>) -> Result<(), String> {
        let at = at.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        check(unsafe { loom_windows_give(self.raw.as_ptr(), index, at) })
    }

    pub fn item_id(&self, index: u32) -> LoomId {
        unsafe { loom_windows_item_id(self.raw.as_ptr(), index) }
    }

    pub fn scroll_at(&self, index: u32) -> Result<(f64, f64), String> {
        let (mut at, mut rest) = (0.0, 0.0);
        check(unsafe { loom_windows_scroll_at(self.raw.as_ptr(), index, &mut at, &mut rest) })?;
        Ok((at, rest))
    }

    pub fn scroll_touch(&self, index: u32) -> Option<Touch> {
        let mut touch = Touch { on: false, listed: false };
        unsafe { loom_windows_scroll_touch(self.raw.as_ptr(), index, &mut touch.on, &mut touch.listed) }
            .then_some(touch)
    }

    pub fn scroll(&mut self, index: u32, push: Push, times: u32, gap: f64, seconds: f64) -> Result<Scrolling, String> {
        self.scroll_busy(index, push, times, gap, seconds, 0.0)
    }

    pub fn scroll_busy(
        &mut self,
        index: u32,
        push: Push,
        times: u32,
        gap: f64,
        seconds: f64,
        busy: f64,
    ) -> Result<Scrolling, String> {
        let pushes = Pushed { push, times, gap, busy, ..Pushed::default() };
        self.watch(index, pushes, Until::Time(seconds), &mut Vec::new())
    }

    pub fn scroll_until(
        &mut self,
        index: u32,
        push: Push,
        times: u32,
        gap: f64,
        until: Until,
    ) -> Result<Scrolling, String> {
        self.watch(index, Pushed { push, times, gap, ..Pushed::default() }, until, &mut Vec::new())
    }

    pub fn fling_until(&mut self, index: u32, velocity: f64, until: Until) -> Result<(Scrolling, Vec<Sample>), String> {
        let mut samples = vec![Sample::default(); MOST_SAMPLES];
        let pushed = Pushed { push: Push::Fling(velocity), times: 1, ..Pushed::default() };
        let scrolling = self.watch(index, pushed, until, &mut samples)?;
        Ok((scrolling, samples))
    }

    pub fn glide(&mut self, index: u32, seconds: f64) -> Result<(Scrolling, Vec<Sample>), String> {
        self.glide_until(index, 1.0, Until::Time(seconds))
    }

    pub fn glide_until(&mut self, index: u32, rate: f64, until: Until) -> Result<(Scrolling, Vec<Sample>), String> {
        let mut samples = vec![Sample::default(); MOST_SAMPLES];
        let pushes = Pushed { updates: true, rate, ..Pushed::default() };
        let scrolling = self.watch(index, pushes, until, &mut samples)?;
        Ok((scrolling, samples))
    }

    fn watch(
        &mut self,
        index: u32,
        pushed: Pushed,
        until: Until,
        samples: &mut Vec<Sample>,
    ) -> Result<Scrolling, String> {
        let (velocity, notches) = match pushed.push {
            Push::Fling(velocity) => (velocity, 0.0),
            Push::Wheel(notches) => (0.0, notches),
        };
        let (until, value) = match until {
            Until::Time(seconds) => (0, seconds),
            Until::Moving => (1, 0.0),
            Until::Past(place) => (2, place),
            Until::Rest => (3, 0.0),
            Until::RestAt(place) => (4, place),
        };
        let mut scrolling = Scrolling::default();
        let mut count = samples.len();
        check(unsafe {
            loom_windows_scroll_watch(
                self.raw.as_ptr(),
                index,
                velocity,
                notches,
                pushed.times,
                pushed.gap,
                until,
                value,
                pushed.busy,
                pushed.updates,
                pushed.rate,
                &mut scrolling,
                samples.as_mut_ptr(),
                &mut count,
            )
        })?;
        samples.truncate(count);
        Ok(scrolling)
    }

    pub fn hear(&mut self) -> Result<bool, String> {
        let mut heard = false;
        check(unsafe { loom_windows_scroll_hear(self.raw.as_ptr(), &mut heard) })?;
        Ok(heard)
    }

    pub fn halt(&mut self, index: u32) -> Result<f64, String> {
        let mut at = 0.0;
        check(unsafe { loom_windows_scroll_halt(self.raw.as_ptr(), index, &mut at) })?;
        Ok(at)
    }

    pub fn notches(&mut self, index: u32, first: f64, then: &[f64]) -> Result<(f64, f64), String> {
        let (mut rest, mut apart) = (0.0, 0.0);
        let raw = self.raw.as_ptr();
        check(unsafe {
            loom_windows_scroll_notches(raw, index, first, then.as_ptr(), then.len(), &mut rest, &mut apart)
        })?;
        Ok((rest, apart))
    }

    pub fn pace(&mut self, rate: f64) -> Result<f64, String> {
        let mut at = 0.0;
        check(unsafe { loom_windows_scroll_pace(self.raw.as_ptr(), rate, &mut at) })?;
        Ok(at)
    }

    pub fn pass(&mut self, seconds: f64) -> Result<f64, String> {
        let mut at = 0.0;
        check(unsafe { loom_windows_scroll_pass(self.raw.as_ptr(), seconds, &mut at) })?;
        Ok(at)
    }

    pub fn play(&mut self, seconds: f64) -> Result<Play, String> {
        let mut play = Play::default();
        check(unsafe { loom_windows_play(self.raw.as_ptr(), seconds, &mut play) })?;
        Ok(play)
    }

    pub fn live(&mut self, wait: f64) -> bool {
        unsafe { loom_windows_live(self.raw.as_ptr(), wait) }
    }

    pub fn probe(&mut self, index: u32, value: &str, seconds: f64) -> Result<Vec<Sample>, String> {
        let mut samples = vec![Sample::default(); ((seconds * 1000.0) as usize + 64).max(64)];
        let count = unsafe {
            loom_windows_probe(self.raw.as_ptr(), index, text(value), seconds, samples.as_mut_ptr(), samples.len())
        };
        if count == 0 {
            return Err(error());
        }
        samples.truncate(count);
        Ok(samples)
    }

    pub fn model(&mut self, index: u32, what: &str, at: f64) -> Result<f64, String> {
        let mut value = 0.0;
        check(unsafe { loom_windows_model(self.raw.as_ptr(), index, text(what), at, &mut value) })?;
        Ok(value)
    }

    pub fn anchor_marks(&mut self, count: u32, spacing: f64) -> Vec<Sample> {
        let mut errors = vec![Sample::default(); count as usize];
        let found = unsafe { loom_windows_anchor_marks(self.raw.as_ptr(), count, spacing, errors.as_mut_ptr()) };
        errors.truncate(found);
        errors
    }

    pub fn engine_seconds(&self) -> f64 {
        unsafe { loom_windows_engine_seconds(self.raw.as_ptr()) }
    }

    pub fn apply_seconds(&self) -> f64 {
        unsafe { loom_windows_apply_seconds(self.raw.as_ptr()) }
    }

    pub fn commit_seconds(&mut self) -> f64 {
        unsafe { loom_windows_commit_seconds(self.raw.as_ptr()) }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { loom_windows_close(self.raw.as_ptr()) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathWay {
    Shape,
    Surface,
}

pub fn set_path_way(way: PathWay) {
    unsafe { loom_windows_path_way(way as u32) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWay {
    Color = 0,
    Coverage = 1,
}

pub fn set_text_way(way: TextWay) {
    unsafe { loom_windows_text_way(way as u32) };
}

pub fn set_text_family(family: &str) {
    unsafe { loom_windows_text_family(text(family)) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpringWay {
    Keys,
    Expression,
}

pub fn pump() {
    unsafe { loom_windows_pump() };
}

pub fn software_adapter() -> bool {
    unsafe { loom_windows_software_adapter() }
}

pub fn set_settles(settles: bool) {
    unsafe { loom_windows_settles(settles) };
}

pub fn cost_of_page(source: &str, width: f64, height: f64, pushes: Pushes) -> Result<(Cost, ScrollCost), String> {
    let (mut cost, mut scrolled) = (Cost::default(), ScrollCost::default());
    let Pushes { count, gap, seconds } = pushes;
    check(unsafe {
        loom_windows_cost_loom(text(source), width, height, 0, 0.0, count, gap, seconds, &mut cost, &mut scrolled)
    })?;
    Ok((cost, scrolled))
}

pub enum Moving {
    Fling(f64),
    Glide(f64),
    Held(f64),
}

pub fn cost_of_moving(
    source: &str,
    width: f64,
    height: f64,
    moving: Moving,
    seconds: f64,
) -> Result<(Cost, ScrollCost), String> {
    let (mut cost, mut scrolled) = (Cost::default(), ScrollCost::default());
    let (way, amount) = match moving {
        Moving::Fling(velocity) => (1, velocity),
        Moving::Held(y) => (2, y),
        Moving::Glide(speed) => (3, speed),
    };
    check(unsafe {
        loom_windows_cost_loom(text(source), width, height, way, amount, 1, 0.0, seconds, &mut cost, &mut scrolled)
    })?;
    Ok((cost, scrolled))
}

pub fn cost_of_xaml_list(
    rows: u32,
    width: f64,
    height: f64,
    step: f64,
    pushes: Pushes,
) -> Result<(Cost, ScrollCost), String> {
    let (mut cost, mut scrolled) = (Cost::default(), ScrollCost::default());
    let Pushes { count, gap, seconds } = pushes;
    check(unsafe { loom_windows_cost_list(rows, width, height, count, step, gap, seconds, &mut cost, &mut scrolled) })?;
    Ok((cost, scrolled))
}

pub fn cost_of_xaml_rows(rows: u32, texts: bool, width: f64, height: f64) -> Result<Cost, String> {
    let mut cost = Cost::default();
    check(unsafe { loom_windows_cost_xaml(rows, texts, width, height, &mut cost) })?;
    Ok(cost)
}

pub fn set_removable_device(removable: bool) {
    unsafe { loom_windows_removable_device(removable) };
}

pub fn set_given_device(given: Given) {
    unsafe { loom_windows_given_device(given as u32) };
}

pub fn set_shared_device(shared: bool) {
    unsafe { loom_windows_shared_device(shared) };
}

pub fn set_spring_way(way: SpringWay, steps: u32) {
    unsafe { loom_windows_spring_way(way as u32, steps) };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub at: f64,
    pub value: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyPress {
    pub key: u32,
    pub scan: u32,
    pub modifiers: LoomModifiers,
    pub extended: bool,
    pub down: bool,
    pub repeats: bool,
    pub time: f64,
}

impl KeyPress {
    pub fn name(&self, layout: u64) -> String {
        owned(unsafe { loom_windows_key_name(self, layout) }).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Bars {
    pub dark: bool,
    pub always: bool,
    pub animates: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub dark: bool,
    pub animates: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    Fling(f64),
    Wheel(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Until {
    Time(f64),
    Moving,
    Past(f64),
    Rest,
    RestAt(f64),
}

const MOST_SAMPLES: usize = 1 << 16;

struct Pushed {
    push: Push,
    times: u32,
    gap: f64,
    busy: f64,
    updates: bool,
    rate: f64,
}

impl Default for Pushed {
    fn default() -> Self {
        Self { push: Push::Fling(0.0), times: 0, gap: 0.0, busy: 0.0, updates: false, rate: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    pub on: bool,
    pub listed: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Scrolling {
    pub at: f64,
    pub rest: f64,
    pub room: f64,
    pub behind: f64,
    pub promised: f64,
    pub judged: u64,
    pub spare: f64,
    pub ahead: f64,
    pub farthest: f64,
    pub fastest: f64,
    pub slowest: f64,
    pub longest: f64,
    pub unseen: f64,
    pub frames: u64,
    pub updates: u64,
    pub items: u64,
    pub late: u64,
}

pub fn now() -> f64 {
    unsafe { loom_windows_now() }
}

pub fn utc_at(now: f64) -> f64 {
    unsafe { loom_windows_utc_at(now) }
}

pub fn next_frame() -> f64 {
    unsafe { loom_windows_next_frame() }
}

pub fn refresh_period() -> f64 {
    unsafe { loom_windows_refresh_period() }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Play {
    pub frames: u64,
    pub dwm_seconds: f64,
    pub own_seconds: f64,
}

pub fn dwm_private_bytes() -> usize {
    unsafe { loom_windows_dwm_private_bytes() }
}

pub fn image_folder(folder: &Path) {
    let folder = folder.to_string_lossy();
    unsafe { loom_windows_images(text(&folder)) }
}

pub struct Difference {
    pub largest: u8,
    pub pixels: usize,
}

pub fn compare(a: &Picture, b: &Picture, tolerance: u8) -> Option<Difference> {
    if a.width() != b.width() || a.height() != b.height() {
        return Some(Difference { largest: 255, pixels: a.pixels().len().max(b.pixels().len()) });
    }
    let mut largest = 0;
    let mut pixels = 0;
    for (x, y) in a.pixels().iter().zip(b.pixels()) {
        let most = x.to_le_bytes().iter().zip(y.to_le_bytes()).map(|(p, q)| p.abs_diff(q)).max().unwrap_or(0);
        largest = largest.max(most);
        if most > tolerance {
            pixels += 1;
        }
    }
    (pixels > 0).then_some(Difference { largest, pixels })
}

pub fn compare_near(a: &Picture, b: &Picture, tolerance: u8) -> Option<Difference> {
    if a.width() != b.width() || a.height() != b.height() {
        return compare(a, b, tolerance);
    }
    let (width, height) = (a.width() as usize, a.height() as usize);
    let (drawn, reference) = (a.pixels(), b.pixels());
    let mut largest = 0;
    let mut pixels = 0;
    for y in 0..height {
        for x in 0..width {
            let mine = drawn[y * width + x].to_le_bytes();
            let mut most = 0;
            for (channel, value) in mine.into_iter().enumerate() {
                let (mut low, mut high) = (u8::MAX, u8::MIN);
                for ny in y.saturating_sub(1)..(y + 2).min(height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(width) {
                        let value = reference[ny * width + nx].to_le_bytes()[channel];
                        low = low.min(value);
                        high = high.max(value);
                    }
                }
                most = most.max(low.saturating_sub(value)).max(value.saturating_sub(high));
            }
            largest = largest.max(most);
            if most > tolerance {
                pixels += 1;
            }
        }
    }
    (pixels > 0).then_some(Difference { largest, pixels })
}

pub fn run(path: &str, controls: bool, exit_after: f64, capture: &str) -> i32 {
    unsafe { loom_windows_run(text(path), controls, exit_after, text(capture)) }
}
