use loom_page::path::parse;

pub fn odd_sign(data: &str) -> Option<(Option<char>, usize)> {
    if parse(data).is_some() {
        return None;
    }
    let signs: Vec<char> = data.chars().collect();
    let at = |at: usize| Some((signs.get(at).copied(), at + 1));
    let mut reader = Reader { signs: &signs, at: 0 };
    let mut command = None;
    loop {
        reader.skip();
        let Some(sign) = signs.get(reader.at) else { return at(reader.at) };
        if sign.is_ascii_alphabetic() {
            let first = command.is_none() && !matches!(sign, 'M' | 'm');
            let Some(numbers) = numbers_after(*sign).filter(|_| !first) else { return at(reader.at) };
            command = Some((*sign, numbers));
            reader.at += 1;
        } else if command.is_none_or(|(_, numbers)| numbers == 0) {
            return at(reader.at);
        }
        let (sign, numbers) = command?;
        for i in 0..numbers {
            reader.skip();
            let is_flag = matches!(sign, 'A' | 'a') && matches!(i, 3 | 4);
            let is_right = if is_flag { reader.flag() } else { reader.number() };
            if !is_right {
                return at(reader.at);
            }
        }
    }
}

fn numbers_after(command: char) -> Option<usize> {
    Some(match command.to_ascii_uppercase() {
        'Z' => 0,
        'H' | 'V' => 1,
        'M' | 'L' | 'T' => 2,
        'S' | 'Q' => 4,
        'C' => 6,
        'A' => 7,
        _ => return None,
    })
}

struct Reader<'a> {
    signs: &'a [char],
    at: usize,
}

impl Reader<'_> {
    fn is(&self, signs: &[char]) -> bool {
        self.signs.get(self.at).is_some_and(|sign| signs.contains(sign))
    }

    fn skip(&mut self) {
        while self.signs.get(self.at).is_some_and(|sign| sign.is_ascii_whitespace() || *sign == ',') {
            self.at += 1;
        }
    }

    fn flag(&mut self) -> bool {
        let is_flag = self.is(&['0', '1']);
        self.at += usize::from(is_flag);
        is_flag
    }

    fn digits(&mut self) -> bool {
        let from = self.at;
        while self.signs.get(self.at).is_some_and(char::is_ascii_digit) {
            self.at += 1;
        }
        self.at > from
    }

    fn number(&mut self) -> bool {
        self.at += usize::from(self.is(&['-', '+']));
        let has_whole = self.digits();
        let has_dot = self.is(&['.']);
        self.at += usize::from(has_dot);
        let has_fraction = has_dot && self.digits();
        if self.is(&['e', 'E']) {
            let mark = self.at;
            self.at += 1;
            self.at += usize::from(self.is(&['-', '+']));
            if !self.digits() {
                self.at = mark;
            }
        }
        has_whole || has_fraction
    }
}

#[cfg(test)]
mod tests {
    use super::odd_sign;

    #[test]
    fn the_first_sign_that_cant_stand_there_is_told() {
        for (data, sign, at) in [
            ("M0 0 X", Some('X'), 6),
            ("L1 1", Some('L'), 1),
            ("M0 0 L1", None, 8),
            ("", None, 1),
            ("M0 0 L1 1 Z 4", Some('4'), 13),
            ("M0 0 A5 5 0 2 1 10 0", Some('2'), 13),
        ] {
            assert_eq!(odd_sign(data), Some((sign, at)), "{data}");
        }
        assert_eq!(odd_sign("M4 9 L8 13 L14 5"), None);
    }
}
