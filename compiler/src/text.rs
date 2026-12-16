pub(crate) use loom_page::text::{clusters, is_mark};

pub fn utf16_column(line: &str, column: u32) -> usize {
    let before = clusters(line).into_iter().take(column.saturating_sub(1) as usize);
    before.map(|(start, end)| line[start as usize..end as usize].encode_utf16().count()).sum()
}

pub(crate) fn is_letter(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
}

pub(crate) fn is_number(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_numeric)
}

pub(crate) fn is_whitespace(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_whitespace)
}
