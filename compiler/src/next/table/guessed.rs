use Part::{Label, Modifier, Name, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    View,
    Modifier,
    Label,
    Name,
}

#[derive(Debug)]
pub struct Guess {
    pub part: Part,
    pub names: &'static [&'static str],
    pub write: &'static str,
}

const fn guess(part: Part, names: &'static [&'static str], write: &'static str) -> Guess {
    Guess { part, names, write }
}

pub static GUESSES: &[Guess] = &[
    guess(View, &["Icon", "AsyncImage"], "Image(name)"),
    guess(View, &["Picker", "Dropdown", "Select"], "ComboBox($choice) { Option(…) … }"),
    guess(View, &["RadioGroup"], "RadioButton($choice, .one) { … }"),
    guess(View, &["ProgressView", "ProgressBar"], "Progress(value)"),
    guess(View, &["ProgressRing", "ActivityIndicator"], "Spinner()"),
    guess(View, &["ForEach", "LazyForEach"], "for x in items key x.id { … }"),
    guess(View, &["Column", "LazyVStack"], "VStack { … }"),
    guess(View, &["Row", "LazyHStack"], "HStack { … }"),
    guess(View, &["Rect", "RoundedRectangle"], "Rectangle()"),
    guess(View, &["Media"], "Surface(name)"),
    guess(View, &["Checkbox"], "CheckBox($on) { … }"),
    guess(View, &["Switch"], "Toggle($on) { … }"),
    guess(Modifier, &["foregroundColor", "foregroundStyle", "color", "textColor"], ".foreground(paint)"),
    guess(Modifier, &["backgroundColor"], ".background(paint)"),
    guess(Modifier, &["resizable", "scaledToFill", "aspectRatio", "contentMode"], ".fit(.cover)"),
    guess(Modifier, &["scaledToFit"], ".fit(.contain)"),
    guess(Modifier, &["onClick", "onTapGesture", "onPressed", "tap"], ".onTap { … }"),
    guess(Modifier, &["clipShape", "clipped"], ".cornerRadius(n).clip()"),
    guess(Modifier, &["shortcut", "keyboardShortcut"], ".onKey(\"Mod+F\") { … }"),
    guess(Modifier, &["contextMenu"], ".onMenu { … }"),
    guess(Modifier, &["accessibilityLabel"], ".accessibility(\"label\")"),
    guess(Modifier, &["accessibilityActions"], ".onAccessibilityAction([…]) { i => … }"),
    guess(Modifier, &["fontSize"], ".font(13)"),
    guess(Modifier, &["fontWeight"], ".font(weight: .bold)"),
    guess(Label, &["isOn", "value", "text", "selection", "checked", "isPresented"], "$state, without a label"),
    guess(Label, &["horizontal"], "h:"),
    guess(Label, &["vertical"], "v:"),
    guess(Label, &["response"], "duration:"),
    guess(Name, &["null", "none", "None", "undefined"], "nil"),
    guess(Name, &["True"], "true"),
    guess(Name, &["False"], "false"),
];

pub fn guessed(part: Part, name: &str) -> Option<&'static str> {
    let is_it = |guess: &&Guess| guess.part == part && guess.names.contains(&name);
    GUESSES.iter().find(is_it).map(|guess| guess.write)
}
