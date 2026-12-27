use loom_compiler::next::syntax::View;
use loom_page::PropKey::{self, *};

use super::Writer;
use super::modifiers::is_infinite;
use super::props::{Part, Props, parts};
use super::views::roots;
use crate::old::tree::View as Was;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Fills(PropKey),
    Has(PropKey),
}

use Side::{Fills, Has};

const TWICE: &[(&[Side], &[Side], &str)] = &[
    (
        &[Fills(MaxWidth)],
        &[Has(Width), Has(MaxWidth)],
        "fills the width inside, and could stay that wide before: now it is as wide as this says",
    ),
    (
        &[Fills(MaxHeight)],
        &[Has(Height), Has(MaxHeight)],
        "fills the height inside, and could stay that high before: now it is as high as this says",
    ),
    (&[Has(MaxWidth)], &[Fills(MaxWidth)], "has a largest width inside, and this can't stand beside it"),
    (&[Has(MaxHeight)], &[Fills(MaxHeight)], "has a largest height inside, and this can't stand beside it"),
    (
        &[Has(ScaleX), Has(ScaleY)],
        &[Has(Scale)],
        "is scaled to one side inside, and both counted before: now only this one does",
    ),
    (
        &[Has(Background)],
        &[Has(HoverColor), Has(PressColor)],
        "has a background inside, which stayed under this one before: now it is gone, so write it here too",
    ),
    (
        &[Has(BorderColor)],
        &[Has(BorderWidth), Has(HoverBorder), Has(PressBorder)],
        "has the color of its border inside, which stayed before: now it is gone, so write it here too",
    ),
    (
        &[Has(Corners)],
        &[Has(CornerRadius)],
        "has a corner of its own inside, which stayed before: now it is gone, so write it here too",
    ),
    (
        &[Has(Hidden)],
        &[Fills(MaxWidth), Fills(MaxHeight), Has(Grow)],
        "is hidden inside, and took no room for this before: now it does",
    ),
];

const BESIDE: &[(PropKey, PropKey)] =
    &[(HoverColor, Background), (PressColor, Background), (BorderWidth, BorderColor), (HoverBorder, BorderColor)];

impl Writer<'_> {
    pub(super) fn sides_of(&self, file: usize, views: &[Was], depth: usize) -> Vec<Side> {
        let [Was::Call(call)] = roots(views)[..] else { return Vec::new() };
        let is_known = |name: &str| {
            matches!(name, "padding" | "margin" | "frame" | "offset" | "scale" | "border")
                || PropKey::named(name).is_some()
        };
        let parts = call.modifiers.iter().flat_map(|modifier| parts(modifier, is_known));
        let own = parts.filter_map(|part| match part {
            Part::Prop(prop) if is_infinite(&prop.given) => Some(Fills(prop.key)),
            Part::Prop(prop) => Some(Has(prop.key)),
            _ => None,
        });
        let mut sides: Vec<Side> = own.collect();
        let at = call.file.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text));
        if depth > 0
            && let Some((at, component)) = at.and_then(|at| self.project.component(at, &call.name.text))
        {
            sides.extend(self.sides_of(at, &component.views, depth - 1));
        }
        sides
    }

    pub(super) fn converted_sides(&self, file: usize, views: &[View], depth: usize) -> Vec<Side> {
        let mut roots = views.iter().filter(|view| !matches!(view, View::Let(_)));
        let (Some(View::Call(call)), None) = (roots.next(), roots.next()) else { return Vec::new() };
        let mut sides = Vec::new();
        for modifier in &call.modifiers {
            let has = |label: &str| {
                modifier.arguments.iter().any(|a| a.label.as_ref().is_some_and(|name| name.text == label))
            };
            match modifier.name.text.as_str() {
                "fillWidth" => sides.push(Fills(MaxWidth)),
                "fillHeight" => sides.push(Fills(MaxHeight)),
                "frame" => {
                    sides.extend(has("maxWidth").then_some(Has(MaxWidth)));
                    sides.extend(has("maxHeight").then_some(Has(MaxHeight)));
                }
                "scale" => sides.extend((has("x") || has("y")).then_some(Has(ScaleX))),
                "background" => sides.push(Has(Background)),
                "border" => sides.push(Has(BorderColor)),
                "cornerRadius" => {
                    sides.extend((modifier.arguments.len() > 1 || has("topLeading")).then_some(Has(Corners)))
                }
                "hidden" => sides.push(Has(Hidden)),
                _ => {}
            }
        }
        let at = call.library.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text));
        if depth > 0
            && let Some((at, component)) = at.and_then(|at| self.project.converted_component(at, &call.name.text))
        {
            sides.extend(self.converted_sides(at, &component.views, depth - 1));
        }
        sides
    }

    pub(super) fn ask_what_is_set_twice(&mut self, component: &str, inside: &[Side], props: &Props) {
        for (first, second, what) in TWICE {
            if !inside.iter().any(|side| first.contains(side)) {
                continue;
            }
            let is_replaced = |key: PropKey| BESIDE.iter().any(|(one, other)| *one == key && props.has(*other));
            let given = props.all.iter().find(|prop| {
                let side = if is_infinite(&prop.given) { Fills(prop.key) } else { Has(prop.key) };
                second.contains(&side) && !is_replaced(prop.key)
            });
            if let Some(prop) = given {
                self.ask(prop.place, "a modifier that its component sets too", &format!("{component} {what}"));
            }
        }
    }
}
