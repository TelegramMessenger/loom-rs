const WIDTH: usize = 100;
const INDENT: usize = 4;

#[derive(Clone, Debug)]
pub enum Doc {
    Text(String),
    Soft(&'static str),
    Group { all: Vec<Doc>, is_broken: bool },
    Nest(Vec<Doc>),
    Block { opening: String, lines: Vec<Doc> },
    Chain { all: Vec<Doc>, is_broken: bool },
    Tail(String),
    All(Vec<Doc>),
}

pub fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

pub fn group(all: Vec<Doc>) -> Doc {
    let is_broken = all.iter().any(Doc::has_block);
    Doc::Group { all, is_broken }
}

pub fn separated(open: &str, close: &str, space: &'static str, items: Vec<Doc>) -> Doc {
    if items.is_empty() {
        return text(format!("{open}{close}"));
    }
    let mut inner = Vec::with_capacity(items.len() * 3);
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            inner.push(text(","));
        }
        inner.push(Doc::Soft(if i > 0 { " " } else { space }));
        inner.push(item);
    }
    group(vec![text(open), Doc::Nest(inner), Doc::Soft(space), text(close)])
}

impl Doc {
    pub fn has_block(&self) -> bool {
        match self {
            Doc::Text(_) | Doc::Soft(_) => false,
            Doc::Group { is_broken, .. } => *is_broken,
            Doc::Chain { all, is_broken } => *is_broken || all.iter().any(Doc::has_block),
            Doc::Nest(all) | Doc::All(all) => all.iter().any(Doc::has_block),
            Doc::Block { .. } | Doc::Tail(_) => true,
        }
    }

    pub fn start(&self) -> &str {
        match self {
            Doc::Text(text) => text,
            Doc::Group { all, .. } | Doc::Nest(all) | Doc::All(all) => {
                all.iter().map(Doc::start).find(|start| !start.is_empty()).unwrap_or("")
            }
            Doc::Soft(_) | Doc::Block { .. } | Doc::Chain { .. } | Doc::Tail(_) => "",
        }
    }

    pub fn write(&self) -> String {
        let mut page = Written { out: String::new(), column: 0, indent: 0 };
        let mut rest = vec![(0, true, self)];
        while let Some((indent, is_broken, doc)) = rest.pop() {
            match doc {
                Doc::Text(text) | Doc::Tail(text) => page.text(text),
                Doc::Soft(_) if is_broken => page.line(indent),
                Doc::Soft(flat) => page.text(flat),
                Doc::Nest(all) => rest.extend(all.iter().rev().map(|doc| (indent + INDENT, is_broken, doc))),
                Doc::All(all) => rest.extend(all.iter().rev().map(|doc| (indent, is_broken, doc))),
                Doc::Group { all, is_broken: has_block } => {
                    let from = rest.len();
                    rest.extend(all.iter().rev().map(|doc| (indent, false, doc)));
                    if *has_block || !fits(WIDTH.saturating_sub(page.width()), &rest) {
                        rest[from..].iter_mut().for_each(|(_, is_broken, _)| *is_broken = true);
                    }
                }
                Doc::Chain { all, is_broken: has_block } => {
                    let from = rest.len();
                    let links = |indent, is_broken| {
                        let links = all.iter().rev();
                        links.flat_map(move |link| [(indent, is_broken, link), (indent, is_broken, &Doc::Soft(""))])
                    };
                    rest.extend(links(indent, false));
                    if *has_block || !fits(WIDTH.saturating_sub(page.width()), &rest) {
                        rest.truncate(from);
                        rest.extend(links(if page.is_after_brace() { indent } else { indent + INDENT }, true));
                    }
                }
                Doc::Block { opening, lines } => {
                    page.text("{");
                    page.text(opening);
                    rest.push((indent, true, &CLOSE));
                    for line in lines.iter().rev() {
                        rest.push((indent + INDENT, true, line));
                        rest.push((indent + INDENT, true, &Doc::Soft("")));
                    }
                }
            }
        }
        page.out.push('\n');
        page.out
    }
}

static CLOSE: std::sync::LazyLock<Doc> = std::sync::LazyLock::new(|| Doc::All(vec![Doc::Soft(""), text("}")]));

fn fits(width: usize, rest: &[(usize, bool, &Doc)]) -> bool {
    let mut left = width;
    let mut next: Vec<(bool, &Doc)> = Vec::new();
    let mut outer = rest.iter().rev();
    loop {
        let (is_broken, doc) = match next.pop() {
            Some(next) => next,
            None => match outer.next() {
                Some((_, is_broken, doc)) => (*is_broken, *doc),
                None => return true,
            },
        };
        let written = match doc {
            Doc::Text(text) => match text.find('\n') {
                Some(end) => return text[..end].chars().count() <= left,
                None => text.chars().count(),
            },
            Doc::Soft(_) if is_broken => return true,
            Doc::Soft(flat) => flat.len(),
            Doc::Nest(all) | Doc::All(all) => {
                next.extend(all.iter().rev().map(|doc| (is_broken, doc)));
                0
            }
            Doc::Group { all, is_broken: has_block } => {
                next.extend(all.iter().rev().map(|doc| (is_broken || *has_block, doc)));
                0
            }
            Doc::Chain { .. } if is_broken => return true,
            Doc::Chain { all, .. } => {
                next.extend(all.iter().rev().map(|doc| (false, doc)));
                0
            }
            Doc::Block { .. } => return left >= 1,
            Doc::Tail(_) => return true,
        };
        if written > left {
            return false;
        }
        left -= written;
    }
}

struct Written {
    out: String,
    column: usize,
    indent: usize,
}

impl Written {
    fn is_after_brace(&self) -> bool {
        self.out[self.out.rfind('\n').map_or(0, |end| end + 1)..].trim_start().starts_with('}')
    }

    fn width(&self) -> usize {
        self.column.max(self.indent)
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.column == 0 {
            self.out.extend(std::iter::repeat_n(' ', self.indent));
            self.column = self.indent;
        }
        self.out.push_str(text);
        match text.rfind('\n') {
            Some(end) => self.column = text[end + 1..].chars().count().max(1),
            None => self.column += text.chars().count(),
        }
    }

    fn line(&mut self, indent: usize) {
        self.out.push('\n');
        self.column = 0;
        self.indent = indent;
    }
}
