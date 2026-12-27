mod pages;
mod same;

use loom_convert::old::read::read;
use loom_convert::old::tree::{Item, View};

fn without_locations(tree: &impl std::fmt::Debug) -> String {
    let written = format!("{tree:?}");
    let mut parts = written.split("Location {");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out += part.split_once('}').map_or(part, |(_, rest)| rest);
    }
    out
}

#[test]
fn the_reader_reads_what_the_old_parser_reads() {
    let mut read_pages = 0;
    for (name, text) in pages::old() {
        let Ok(theirs) = loom_compiler::parse(&text) else {
            assert!(read(&text, 0).is_err(), "{name}");
            continue;
        };
        let ours = read(&text, 0).unwrap_or_else(|error| panic!("{name}: {}:{}", error.line, error.message));
        let (ours, theirs) = (without_locations(&same::lowered(&ours)), without_locations(&theirs));
        if ours != theirs {
            let at = ours.bytes().zip(theirs.bytes()).position(|(a, b)| a != b).unwrap_or(0);
            let part = |text: &str| {
                let start = (0..=at.saturating_sub(200)).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
                text[start..].chars().take(400).collect::<String>()
            };
            panic!("{name} is read differently:\nours   {}\n\ntheirs {}", part(&ours), part(&theirs));
        }
        read_pages += 1;
    }
    assert!(read_pages > 100, "{read_pages}");
}

#[test]
fn every_comment_is_found_once_and_at_its_place() {
    for (name, text) in pages::old() {
        let Ok(file) = read(&text, 0) else { continue };
        let mut rest = text.clone();
        for comment in file.comments.iter().rev() {
            let found = &text[comment.place.start as usize..comment.place.end as usize];
            assert_eq!(found.trim_end(), comment.text, "{name}");
            rest.replace_range(comment.place.start as usize..comment.place.end as usize, "");
        }
        let (tokens, _) = loom_convert::old::tokens::tokens(&rest, 0).unwrap();
        let (_, left) = loom_convert::old::tokens::tokens(&rest, 0).unwrap();
        assert!(left.is_empty() && !tokens.is_empty(), "{name}: {left:?}");
    }
}

#[test]
fn a_view_ends_with_its_last_modifier() {
    let text = "\u{1F600}".to_owned();
    let text = format!("// {text}\nText(\"{text}\")\n    .bold() // after\n    .padding(4)\n");
    let file = read(&text, 0).unwrap();
    let Item::View(View::Call(view)) = &file.items[0] else { panic!() };
    assert_eq!(&text[view.place.start as usize..view.place.end as usize], text[8..].trim_end());
    assert_eq!(&text[view.modifiers[0].place.start as usize..view.modifiers[0].place.end as usize], ".bold()");
    assert_eq!(file.comments[1].beside.end, view.modifiers[0].place.end);
}
