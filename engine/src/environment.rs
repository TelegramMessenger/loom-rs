use std::rc::Rc;

use loom_page::Value;
use loom_page::look::{Surroundings, Theme, Wording};

use crate::ffi::*;
use crate::input::{self, Read};
use crate::{colors, fonts, positive};

pub struct Level {
    names: Theme,
    own: Surroundings,
    parts: LoomEnvironmentParts,
}

impl Level {
    pub unsafe fn read(from: &LoomEnvironment) -> Read<Level> {
        const NOT_VALID: &str = "a color or a font of the environment isn't valid";
        let has = |part: LoomEnvironmentParts| from.parts & part != 0;
        let mut names = Theme {
            dark: from.dark,
            right_to_left: from.right_to_left,
            less_motion: from.reduced_motion,
            ..Theme::default()
        };
        unsafe { colors(from.colors, from.color_count, &mut names) }.ok_or(NOT_VALID)?;
        unsafe { fonts(from.fonts, from.font_count, &mut names) }.ok_or(NOT_VALID)?;
        let text_scale = if has(LOOM_ENVIRONMENT_TEXT_SCALE) { from.text_scale } else { 1.0 };
        if positive(text_scale) == 0.0 {
            return Err("the text scale isn't a scale");
        }
        let language = if has(LOOM_ENVIRONMENT_LANGUAGE) {
            unsafe { input::text(from.language, "the language isn't UTF-8") }?
        } else {
            ""
        };
        if from.values.is_null() && from.value_count > 0 {
            return Err("no values");
        }
        let mut values = Vec::new();
        for i in 0..from.value_count {
            let LoomField { name, value } = unsafe { from.values.add(i).read_unaligned() };
            let name = unsafe { input::text(name, "the name of a value isn't UTF-8") }?;
            replace(&mut values, name, unsafe { input::value(&value) }?);
        }
        let own = Surroundings {
            wording: Wording::new(text_scale, language),
            high_contrast: from.high_contrast,
            power_saving: from.power_saving,
            active: false,
            assets: from.assets,
            values,
        };
        Ok(Level { names, own, parts: from.parts })
    }

    pub fn assets(&self) -> u64 {
        self.own.assets
    }

    pub fn has_color(&self, name: &str) -> bool {
        self.names.colors.contains_key(name)
    }

    fn lay_over(&self, theme: &mut Theme, around: &mut Surroundings) {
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
        set(LOOM_ENVIRONMENT_HIGH_CONTRAST, self.own.high_contrast, &mut around.high_contrast);
        set(LOOM_ENVIRONMENT_POWER_SAVING, self.own.power_saving, &mut around.power_saving);
        let from = |part| if self.parts & part != 0 { &self.own.wording } else { &around.wording };
        let (scale, language) = (from(LOOM_ENVIRONMENT_TEXT_SCALE), from(LOOM_ENVIRONMENT_LANGUAGE));
        around.wording = Wording::new(scale.text_scale(), language.language());
        for (name, value) in &self.own.values {
            replace(&mut around.values, name, value.clone());
        }
    }
}

fn replace(values: &mut Vec<(Box<str>, Value)>, name: &str, value: Value) {
    match values.iter_mut().find(|(own, _)| **own == *name) {
        Some((_, own)) => *own = value,
        None => values.push((name.into(), value)),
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
    let assets = levels[0].map_or(0, Level::assets);
    let mut around = Surroundings { active: settings.active, assets, ..Surroundings::default() };
    for level in levels.into_iter().flatten() {
        level.lay_over(&mut theme, &mut around);
    }
    theme.around = Some(Rc::new(around));
    theme
}
