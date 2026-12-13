use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use std::alloc::System;

const MOVED: usize = 256 * 1024;

pub struct Allocator;

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if !cfg!(target_vendor = "apple") || size.max(layout.size()) < MOVED {
            return unsafe { System.realloc(at, layout, size) };
        }
        unsafe {
            let moved = System.alloc(Layout::from_size_align_unchecked(size, layout.align()));
            if !moved.is_null() {
                ptr::copy_nonoverlapping(at, moved, size.min(layout.size()));
                System.dealloc(at, layout);
            }
            moved
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_keeps_what_was_there() {
        for (from, to) in [(16, 64), (MOVED / 2, MOVED * 2), (MOVED * 2, MOVED * 4), (MOVED * 4, MOVED)] {
            unsafe {
                let layout = Layout::from_size_align(from, 16).unwrap();
                let at = Allocator.alloc(layout);
                for i in 0..from {
                    *at.add(i) = (i % 251) as u8;
                }
                let grown = Allocator.realloc(at, layout, to);
                assert!((0..from.min(to)).all(|i| *grown.add(i) == (i % 251) as u8));
                assert_eq!(grown as usize % 16, 0);
                Allocator.dealloc(grown, Layout::from_size_align(to, 16).unwrap());
            }
        }
    }
}
