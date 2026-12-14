#![cfg(windows)]

use std::path::Path;
use std::ptr::NonNull;

use loom_engine::ffi::{LoomString, LoomValue};

#[repr(C)]
struct LoomWindowsSession {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Restyle {
    pub tilt_x: f64,
    pub tilt_y: f64,
    pub perspective: f64,
    pub blur: f64,
    pub hides_back: bool,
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
    fn loom_windows_open_saved(json: LoomString, width: f64, height: f64, scale: f64) -> *mut LoomWindowsSession;
    fn loom_windows_close(session: *mut LoomWindowsSession);
    fn loom_windows_update(session: *mut LoomWindowsSession, now: f64) -> bool;
    fn loom_windows_next_saved(session: *mut LoomWindowsSession, now: f64) -> bool;
    fn loom_windows_set(session: *mut LoomWindowsSession, name: LoomString, value: *const LoomValue) -> bool;
    fn loom_windows_capture(session: *mut LoomWindowsSession, picture: *mut RawPicture) -> bool;
    fn loom_windows_reference(session: *mut LoomWindowsSession, picture: *mut RawPicture) -> bool;
    fn loom_windows_visual_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_brush_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_surface_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_created_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_apply_seconds(session: *mut LoomWindowsSession) -> f64;
    fn loom_windows_check(session: *mut LoomWindowsSession) -> bool;
    fn loom_windows_item_count(session: *mut LoomWindowsSession) -> usize;
    fn loom_windows_restyle(session: *mut LoomWindowsSession, index: u32, restyle: *const Restyle) -> bool;
    fn loom_windows_box_way(way: u32);
    fn loom_windows_path_way(way: u32);
    fn loom_windows_images(folder: LoomString);
    fn loom_windows_dwm_private_bytes() -> usize;
    fn loom_windows_picture_free(picture: *mut RawPicture);
    fn loom_windows_save_png(picture: *const RawPicture, path: LoomString) -> bool;
    fn loom_windows_run(path: LoomString, saved: bool, exit_after: f64, capture: LoomString) -> i32;
}

fn text(s: &str) -> LoomString {
    LoomString { data: s.as_ptr().cast(), size: s.len() }
}

fn error() -> String {
    let e = unsafe { loom_windows_error() };
    if e.data.is_null() {
        return String::new();
    }
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(e.data.cast(), e.size) }).into_owned()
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

    pub fn open_saved(json: &str, width: f64, height: f64, scale: f64) -> Result<Session, String> {
        let raw = unsafe { loom_windows_open_saved(text(json), width, height, scale) };
        NonNull::new(raw).map(|raw| Session { raw }).ok_or_else(error)
    }

    pub fn update(&mut self, now: f64) -> Result<(), String> {
        check(unsafe { loom_windows_update(self.raw.as_ptr(), now) })
    }

    pub fn next_saved(&mut self, now: f64) -> bool {
        unsafe { loom_windows_next_saved(self.raw.as_ptr(), now) }
    }

    pub fn set(&mut self, name: &str, value: &LoomValue) -> Result<(), String> {
        check(unsafe { loom_windows_set(self.raw.as_ptr(), text(name), value) })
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

    pub fn surface_count(&self) -> usize {
        unsafe { loom_windows_surface_count(self.raw.as_ptr()) }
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

    pub fn restyle(&mut self, index: u32, restyle: &Restyle) -> Result<(), String> {
        check(unsafe { loom_windows_restyle(self.raw.as_ptr(), index, restyle) })
    }

    pub fn apply_seconds(&self) -> f64 {
        unsafe { loom_windows_apply_seconds(self.raw.as_ptr()) }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { loom_windows_close(self.raw.as_ptr()) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxWay {
    Layers,
    Shape,
    Surface,
}

pub fn set_box_way(way: BoxWay) {
    unsafe { loom_windows_box_way(way as u32) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathWay {
    Shape,
    Surface,
}

pub fn set_path_way(way: PathWay) {
    unsafe { loom_windows_path_way(way as u32) };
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

pub fn run(path: &str, saved: bool, exit_after: f64, capture: &str) -> i32 {
    unsafe { loom_windows_run(text(path), saved, exit_after, text(capture)) }
}
