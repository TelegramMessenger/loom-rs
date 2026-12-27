use loom_page::Document;

use crate::brief::brief;
use crate::kept::Kept;
use crate::shown::Shown;
use crate::written::{page, shown};

pub fn at(document: Document, scale: f64) -> String {
    let mut page = Shown::open(document, &[]);
    page.view.resize(400.0, 600.0, scale);
    page.update();
    brief(&page)
}

#[test]
fn lengths_are_whole_pixels_at_every_scale() {
    let mut kept = Kept::of("lengths_are_whole_pixels_at_every_scale");
    for modifiers in [
        ".frame(width: 13px, height: 1px)",
        ".frame(width: 13px + 1px, height: 20px - 3px)",
        ".frame(width: round(20px / 3), height: ceil(20px / 3))",
        ".frame(width: floor(7px * part), height: max(1px, 0))",
        ".padding(h: 3px).offset(y: -1px)",
        ".border(.accent, 1px)",
        ".frame(width: 7px > 6px ? 10 : 20, height: 7px == 7px ? 10 : 20)",
        ".frame(width: 10 * (21px / 7px))",
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let page = page(&format!("VStack {{ Rectangle(){modifiers} }}"));
            kept.same(&format!("{modifiers} at {scale}"), &at(page, scale));
        }
    }
}

#[test]
fn a_page_without_lengths_has_no_state_for_them() {
    let page = shown("Rectangle().frame(width: 13)");
    assert!(page.view.slot("#scale").is_none());
}
