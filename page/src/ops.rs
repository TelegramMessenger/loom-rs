#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum UnaryOp {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Coalesce,
}

macro_rules! builtins {
    ($($case:ident = $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Builtin {
            $($case),*
        }

        impl Builtin {
            pub const ALL: &[Builtin] = &[$(Builtin::$case),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Builtin::$case => $name),*
                }
            }
        }
    };
}

builtins! {
    Count = "count", Str = "str", Upper = "upper", Lower = "lower", Min = "min", Max = "max", Abs = "abs",
    Round = "round", Floor = "floor", Ceil = "ceil", Fixed = "fixed", Contains = "contains", Join = "join",
    L10n = "l10n", Plural = "plural", Range = "range", First = "first", Last = "last", Sum = "sum", Sort = "sort",
    Reverse = "reverse", Slice = "slice", FilterEq = "filterEq", Keys = "keys", Trim = "trim", IsEmpty = "isEmpty",
    Hex = "hex", Compact = "compact", Utf16 = "utf16", Color = "color", Hsl = "hsl", Substring = "substring",
    PadStart = "padStart", PadEnd = "padEnd", Sin = "sin", Cos = "cos", Tan = "tan", Atan2 = "atan2", Pow = "pow",
    Sqrt = "sqrt", Random = "random",
    Unique = "unique", Zip = "zip", Chunk = "chunk", Split = "split", Replace = "replace", StartsWith = "startsWith",
    EndsWith = "endsWith", Format = "format", Clamp = "clamp", RegexMatches = "regexMatches",
    Sha256 = "sha256", Uuid = "uuid", Base64 = "base64", Base64Decode = "base64Decode", FormatNumber = "formatNumber",
    FormatCurrency = "formatCurrency", FormatDate = "formatDate", RelativeDate = "relativeDate",
    FormatFileSize = "formatFileSize", FormatDuration = "formatDuration", L10nPlural = "l10nPlural",
    JsonParse = "jsonParse", JsonEncode = "jsonEncode", JsonDecode = "jsonDecode", DateParse = "dateParse",
    DateFormat = "dateFormat", DateDayRange = "dateDayRange",
    MergeRecord = "mergeRecord", RegexExtract = "regexExtract", RegexFindAll = "regexFindAll", ParseInt = "parseInt",
    ParseDouble = "parseDouble",
    RemoveAt = "removeAt", IndexOf = "indexOf",
}

impl Builtin {
    pub fn named(name: &str) -> Option<Builtin> {
        let alias = match name {
            "len" => Builtin::Count,
            "string" => Builtin::Str,
            "tr" => Builtin::L10n,
            "sorted" => Builtin::Sort,
            "reversed" => Builtin::Reverse,
            "where" => Builtin::FilterEq,
            "length" => Builtin::Utf16,
            "colour" => Builtin::Color,
            "hsla" => Builtin::Hsl,
            "substr" => Builtin::Substring,
            _ => return Builtin::ALL.iter().copied().find(|b| b.name() == name),
        };
        Some(alias)
    }

    pub fn needs_environment(self) -> bool {
        use Builtin::*;
        matches!(
            self,
            L10n | L10nPlural
                | FormatNumber
                | FormatCurrency
                | FormatDate
                | RelativeDate
                | FormatFileSize
                | FormatDuration
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EachOp {
    Map,
    Filter,
    Sum,
    SortBy,
    Any,
    All,
    Count,
    Find,
    FindIndex,
    MinBy,
    MaxBy,
    Reduce,
    GroupBy,
}

impl EachOp {
    pub fn named(name: &str) -> Option<EachOp> {
        Some(match name {
            "map" => EachOp::Map,
            "filter" => EachOp::Filter,
            "sum" => EachOp::Sum,
            "sortBy" => EachOp::SortBy,
            "any" => EachOp::Any,
            "all" => EachOp::All,
            "count" | "len" => EachOp::Count,
            "first" | "find" => EachOp::Find,
            "findIndex" => EachOp::FindIndex,
            "minBy" => EachOp::MinBy,
            "maxBy" => EachOp::MaxBy,
            "reduce" => EachOp::Reduce,
            "groupBy" => EachOp::GroupBy,
            _ => return None,
        })
    }

    pub fn frame(self) -> usize {
        if self == EachOp::Reduce { 3 } else { 2 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TimerKind {
    After,
    Every,
    Debounce,
    Throttle,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases() {
        assert_eq!(Builtin::ALL.len(), 75);
        assert_eq!(Builtin::named("len"), Some(Builtin::Count));
        assert_eq!(Builtin::named("indexOf"), Some(Builtin::IndexOf));
        assert_eq!(Builtin::named("map"), None);
        assert_eq!(EachOp::named("find"), Some(EachOp::Find));
        assert!(Builtin::ALL.iter().enumerate().all(|(i, b)| *b as usize == i));
    }
}
