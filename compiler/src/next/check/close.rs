pub fn closest<'n>(name: &str, names: impl IntoIterator<Item = &'n str>) -> Option<&'n str> {
    let lower = name.to_lowercase();
    let most = if name.chars().count() < 4 { 1 } else { 2 };
    let near = names.into_iter().filter(|other| *other != name).filter_map(|other| {
        let apart = if other.to_lowercase() == lower { 0 } else { distance(name, other, most)? };
        Some((apart, other))
    });
    near.min().map(|(_, other)| other)
}

pub fn is_one_apart(name: &str, other: &str) -> bool {
    distance(name, other, 1).is_some()
}

fn distance(a: &str, b: &str, most: usize) -> Option<usize> {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > most || a.len().max(b.len()) > 64 {
        return None;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let is_same = a[i - 1] == b[j - 1];
            let mut least = (last[j - 1] + usize::from(!is_same)).min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(before[j - 2] + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut last, row);
    }
    last.last().copied().filter(|apart| *apart <= most && *apart < a.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_or_two_letters_may_differ() {
        let known = ["open", "trailing", "accent", "id", "it"];
        let near = |name: &str| closest(name, known);
        assert_eq!(near("opne"), Some("open"));
        assert_eq!(near("trialing"), Some("trailing"));
        assert_eq!(near("acent"), Some("accent"));
        assert_eq!(near("Accent"), Some("accent"));
        assert_eq!(near("ib"), Some("id"));
        assert_eq!(near("close"), None);
        assert_eq!(near("x"), None);
        assert_eq!(near(""), None);
    }
}
