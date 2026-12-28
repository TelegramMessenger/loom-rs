use std::collections::HashSet;

use super::*;

fn arguments() -> impl Iterator<Item = (&'static str, &'static Argument)> {
    let forms = entries().flat_map(|e| e.forms.iter().flat_map(move |f| f.arguments.iter().map(move |a| (e.name, a))));
    let fields = SHAPES.iter().flat_map(|s| s.fields().iter().map(move |a| (s.name, a)));
    let choices = SHAPES.iter().flat_map(|s| s.choices()).flat_map(|c| c.arguments.iter().map(move |a| (c.name, a)));
    forms.chain(fields).chain(choices)
}

#[test]
fn every_type_can_be_read() {
    for (of, argument) in arguments() {
        assert!(Type::alternatives(argument.types).is_some(), "{of}: {}", argument.types);
    }
    for entry in entries() {
        for form in entry.forms {
            assert!(form.result.is_empty() || Type::read(form.result).is_some(), "{}: {}", entry.name, form.result);
            for (name, ty) in form.block.iter().flat_map(|block| block.gives) {
                assert!(Type::read(ty).is_some(), "{}: {name}", entry.name);
            }
        }
    }
    for value in ENVIRONMENT {
        assert!(Type::read(value.ty).is_some(), "{}", value.name);
    }
}

#[test]
fn the_types_of_an_argument_are_read_once() {
    for (of, argument) in arguments() {
        assert!(Rc::ptr_eq(&argument.accepts(), &argument.accepts()), "{of}: {}", argument.name);
        assert_eq!(
            Type::alternatives(argument.types).as_deref(),
            Some(&*argument.accepts()),
            "{of}: {}",
            argument.name
        );
    }
}

#[test]
fn what_a_modifier_sets_is_told_by_its_arguments() {
    let told = |name: &str, written: &[&str]| {
        let all = sets(name, written).into_iter().map(|set| {
            let Property { of, part } = set.property;
            let by = set.by.map(|i| format!(" {}", written[i])).unwrap_or_default();
            format!("{of}.{part}{by}")
        });
        all.collect::<Vec<_>>().join(", ")
    };
    assert_eq!(
        told("padding", &["all", "top"]),
        "padding.top top, padding.bottom all, padding.leading all, padding.trailing all"
    );
    assert_eq!(told("padding", &["leading", "h"]), "padding.leading leading, padding.trailing h");
    assert_eq!(told("padding", &[]), "padding.top, padding.bottom, padding.leading, padding.trailing");
    assert_eq!((told("bold", &[]), told("font", &["weight"])), ("font.weight".into(), "font.weight weight".into()));
    assert_eq!((told("fillWidth", &[]), told("frame", &["width"])), ("frame.width".into(), "frame.width width".into()));
    assert_eq!(told("background", &["paint", "hover"]), "background. paint, background.hover hover");
    assert_eq!((told("hidden", &[]), told("hidden", &["condition"])), ("hidden.".into(), "hidden. condition".into()));
    assert_eq!(
        (told("onTap", &["latest"]), told("transition", &["in", "out"])),
        ("onTap.".into(), "transition.".into())
    );
    assert_eq!((repeats("onKey"), repeats("onTap")), (Repeats::Always, Repeats::Never));
}

#[test]
fn of_two_arguments_for_one_property_one_is_more_precise() {
    for entry in MODIFIERS {
        for form in entry.forms {
            let names: Vec<&str> = form.arguments.iter().map(|argument| argument.name).collect();
            for (i, one) in names.iter().enumerate() {
                for other in &names[i + 1..] {
                    let set =
                        |name: &str| sets(entry.name, &[name]).iter().map(|set| set.property.part.to_owned()).collect();
                    let (one, other): (HashSet<String>, HashSet<String>) = (set(one), set(other));
                    let is_nested = one.is_disjoint(&other) || one.len() != other.len();
                    assert!(
                        is_nested || entry.block().is_some() || one.contains(""),
                        "{}: {one:?} {other:?}",
                        entry.name
                    );
                }
            }
        }
    }
}

#[test]
fn a_name_is_there_once() {
    fn once(names: impl Iterator<Item = &'static str>) {
        let mut seen = HashSet::new();
        for name in names {
            assert!(seen.insert(name), "{name} is there twice");
        }
    }
    once(VIEWS.iter().map(|e| e.name));
    once(MODIFIERS.iter().map(|e| e.name));
    once(FUNCTIONS.iter().map(|e| e.name));
    once(SHAPES.iter().map(|s| s.name));
    once(WORDS.iter().map(|w| w.name));
    once(ENVIRONMENT.iter().map(|v| v.name));
    for shape in SHAPES {
        once(shape.choices().iter().map(|c| c.name));
        once(shape.fields().iter().map(|f| f.name));
    }
    for entry in entries() {
        for form in entry.forms {
            once(form.arguments.iter().map(|a| a.name));
        }
    }
}

#[test]
fn a_modifier_names_views_that_exist() {
    for entry in MODIFIERS {
        for name in entry.forms.iter().flat_map(|form| form.on) {
            assert!(["*", COMPONENT, EACH].contains(name) || view(name).is_some(), "{}: {name}", entry.name);
        }
    }
    for entry in entries() {
        for name in entry.forms.iter().filter_map(|form| form.block).flat_map(|block| block.only) {
            assert!(view(name).is_some(), "{}: {name}", entry.name);
        }
    }
}

#[test]
fn an_argument_that_repeats_comes_last() {
    for entry in FUNCTIONS {
        for form in entry.forms {
            let many = form.arguments.iter().position(|a| a.many);
            assert!(many.is_none_or(|i| i + 1 == form.arguments.len()), "{}", entry.name);
        }
    }
}

#[test]
fn a_default_can_be_given() {
    for (of, argument) in arguments() {
        let Default::Value(value) = argument.default else { continue };
        assert!(can_be(argument, value), "{of}: {} = {value}", argument.name);
    }
}

fn can_be(argument: &Argument, value: &str) -> bool {
    let is_choice = |name| {
        value.strip_prefix('.').is_some_and(|value| shape(name).is_some_and(|shape| shape.choice(value).is_some()))
    };
    argument.accepts().iter().any(|ty| match ty {
        Type::Bool => value == "true" || value == "false",
        Type::Int => value.parse::<i64>().is_ok(),
        Type::Number | Type::Length | Type::Extent => value.parse::<f64>().is_ok(),
        Type::String => value.starts_with('"') && value.ends_with('"'),
        Type::BuiltIn(name) => is_choice(name),
        Type::Curve => is_choice("curve"),
        _ => false,
    })
}

#[test]
fn what_a_titled_button_has_can_be_written_and_is_there_once() {
    let mut seen = HashSet::new();
    for preset in TITLED_BUTTON {
        let entry = modifier(preset.modifier).unwrap();
        assert!(entry.fits(preset.of), "{preset:?}");
        let is_state = entry.states.contains(&preset.argument) || preset.argument == "disabled";
        let name = if is_state { entry.forms[0].arguments[0].name } else { preset.argument };
        let argument = entry.forms.iter().find_map(|form| form.argument(name)).unwrap();
        let is_color = argument.types == "paint" && [".accent", ".accentText"].contains(&preset.value);
        assert!(is_color || can_be(argument, preset.value), "{preset:?}");
        for set in sets(preset.modifier, &[preset.argument]) {
            assert!(seen.insert(set.property), "{preset:?}");
        }
    }
}

#[test]
fn a_group_takes_only_what_reaches_its_children() {
    let taken: Vec<&str> = MODIFIERS.iter().filter(|e| e.fits("Group")).map(|e| e.name).collect();
    assert_eq!(taken, ["hidden", "direction", "font", "foreground", "lineHeight", "disabled", "environment"]);
    assert!(!modifier("padding").unwrap().fits("Span"));
    assert!(modifier("foreground").unwrap().fits("Span"));
    assert!(!modifier("fill").unwrap().fits("Text"));
}

#[test]
fn every_modifier_that_runs_something_starts_with_on() {
    for entry in MODIFIERS {
        let is_heard = entry.name.strip_prefix("on").is_some_and(|rest| rest.starts_with(char::is_uppercase));
        let runs = entry.forms.iter().map(|form| form.block.is_some_and(|block| block.holds == Holds::Actions));
        assert!(runs.clone().all(|runs| runs == is_heard), "{}", entry.name);
        assert!(!is_heard || modifier_of(&event_of(entry.name)) == entry.name, "{}", entry.name);
    }
    assert!(VIEWS.iter().all(|entry| entry.block().is_none_or(|block| block.holds == Holds::Views)));
}

fn event_of(modifier: &str) -> String {
    let event = modifier.trim_start_matches("on");
    event[..1].to_lowercase() + &event[1..]
}

#[test]
fn a_shape_says_the_letter_that_its_fields_use() {
    for shape in SHAPES {
        let has_letter = shape.fields().iter().any(|field| field.types.trim_end_matches('?') == "T");
        assert_eq!(shape.of.is_some(), has_letter, "{}", shape.name);
    }
}

#[test]
fn a_guess_is_no_name_of_the_table_and_leads_to_one() {
    let known = |part: Part, name: &str| match part {
        Part::View => view(name).is_some(),
        Part::Modifier => modifier(name).is_some(),
        Part::Label | Part::Name => false,
    };
    for guess in GUESSES {
        assert!(guess.names.iter().all(|name| !known(guess.part, name)), "{guess:?}");
        let end = guess.write.trim_start_matches('.');
        let end = &end[..end.find(|c: char| !c.is_alphanumeric()).unwrap_or(end.len())];
        let is_word = end == "for";
        let is_there = view(end).or(modifier(end)).is_some();
        assert!(is_there || is_word || matches!(guess.part, Part::Label | Part::Name), "{guess:?}");
    }
    let mut names: Vec<_> = GUESSES.iter().flat_map(|g| g.names.iter().map(|name| (g.part as u8, *name))).collect();
    names.sort_unstable();
    assert!(names.windows(2).all(|two| two[0] != two[1]));
    assert_eq!(guessed(Part::View, "Icon"), Some("Image(name)"));
}

#[test]
fn only_a_for_hears_that_a_row_was_dragged() {
    let on_move = modifier("onMove").unwrap();
    assert!(on_move.fits(EACH) && !on_move.fits("List") && !modifier("padding").unwrap().fits(EACH));
}

#[test]
fn a_component_takes_what_any_view_takes() {
    for name in ["padding", "onTap"] {
        assert!(modifier(name).unwrap().fits(COMPONENT), "{name}");
    }
    for name in ["fill", "fit", "onSubmit"] {
        assert!(!modifier(name).unwrap().fits(COMPONENT), "{name}");
    }
}
