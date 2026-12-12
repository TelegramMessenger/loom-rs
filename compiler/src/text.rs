pub(crate) use loom_page::text::{clusters, is_mark};

pub(crate) fn is_letter(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
}

pub(crate) fn is_number(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_numeric)
}

pub(crate) fn is_whitespace(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_whitespace)
}
