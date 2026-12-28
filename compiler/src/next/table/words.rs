use super::{EnvironmentValue, Word};

const fn word(name: &'static str, says: &'static str) -> Word {
    Word { name, says }
}

const fn value(name: &'static str, ty: &'static str, says: &'static str) -> EnvironmentValue {
    EnvironmentValue { name, ty, says }
}

pub static WORDS: &[Word] = &[
    word("state", "A value that an instance keeps"),
    word("once", "A first value that doesn't follow what it is made from"),
    word("public", "A function of the page that the app calls"),
    word("on change of a source", "After what a state follows changed"),
    word("exclusive", "Ignores a new run while one is waiting"),
    word("latest", "A new run ends the one that is waiting"),
    word("switch", "One of several cases"),
    word("test", "A test, which pages leave out"),
    word("environment", "A value of the page's surroundings that the app sets"),
    word("extern func", "A value that the app gives at once"),
    word("extern async func", "An answer that comes later"),
    word("extern source", "A value that changes by itself"),
    word("extern action", "Something that the app does"),
    word("extern modifier", "Something that the app's renderer does to a view"),
    word("extern color", "Colors of the app's theme"),
    word("extern font", "Fonts of the app's"),
    word("extern image", "Pictures of the app's"),
    word("extern material", "Materials of the app's"),
    word("extern string", "Texts of the app's"),
    word("after", "Once, later"),
    word("every", "Again and again"),
    word("debounce", "Once the calls stop"),
    word("throttle", "At once, then not again for that long"),
    word("await", "Waits for an answer"),
    word("all", "Waits for several answers"),
    word("race", "Waits for the first of several answers"),
    word("try", "What to do when it fails"),
    word("withAnimation", "What the block changes moves there"),
];

pub static ENVIRONMENT: &[EnvironmentValue] = &[
    value("dark", "bool", "The theme is dark"),
    value("highContrast", "bool", "The theme has strong contrast"),
    value("rightToLeft", "bool", "The reading direction"),
    value("scale", "number", "Pixels in a point"),
    value("textScale", "number", "How much larger the user wants text"),
    value("reducedMotion", "bool", "The user wants less motion"),
    value("powerSaving", "bool", "The system saves power"),
    value("active", "bool", "The window is in front"),
    value("enabled", "bool", "False inside what `.disabled` turns off"),
];
