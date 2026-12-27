use loom_page::look::Theme;

use crate::ffi::*;
use crate::{colors, fonts, positive};

pub struct Level {
    names: Theme,
    parts: LoomEnvironmentParts,
}

impl Level {
    pub unsafe fn read(from: &LoomEnvironment) -> Option<Level> {
        let mut names = Theme {
            dark: from.dark,
            right_to_left: from.right_to_left,
            less_motion: from.reduced_motion,
            ..Theme::default()
        };
        unsafe { colors(from.colors, from.color_count, &mut names) }?;
        unsafe { fonts(from.fonts, from.font_count, &mut names) }?;
        Some(Level { names, parts: from.parts })
    }

    pub fn has_color(&self, name: &str) -> bool {
        self.names.colors.contains_key(name)
    }

    fn lay_over(&self, theme: &mut Theme) {
        let names = &self.names;
        for (name, &color) in &names.colors {
            theme.colors.insert(name.clone(), color);
            match names.gradients.get(name) {
                Some(gradient) => _ = theme.gradients.insert(name.clone(), gradient.clone()),
                None => _ = theme.gradients.remove(name),
            }
            match names.materials.get(name) {
                Some(material) => _ = theme.materials.insert(name.clone(), material.clone()),
                None => _ = theme.materials.remove(name),
            }
        }
        theme.fonts.extend(names.fonts.iter().map(|(name, font)| (name.clone(), font.clone())));
        let set = |part: LoomEnvironmentParts, value: bool, to: &mut bool| {
            if self.parts & part != 0 {
                *to = value;
            }
        };
        set(LOOM_ENVIRONMENT_DARK, names.dark, &mut theme.dark);
        set(LOOM_ENVIRONMENT_RIGHT_TO_LEFT, names.right_to_left, &mut theme.right_to_left);
        set(LOOM_ENVIRONMENT_REDUCED_MOTION, names.less_motion, &mut theme.less_motion);
    }
}

pub fn theme(levels: [Option<&Level>; 3], settings: &LoomRootSettings) -> Theme {
    let mut theme = Theme {
        screen_reader: settings.screen_reader,
        hold_time: positive(settings.hold_time),
        drag_distance: positive(settings.drag_distance),
        hover_keeps_press: settings.hover_keeps_press,
        hover_includes_parents: settings.hover_includes_parents,
        halves_up: settings.halves_up,
        ..Theme::default()
    };
    for level in levels.into_iter().flatten() {
        level.lay_over(&mut theme);
    }
    theme
}
