use loom_compiler::next::parser::parse;
use loom_compiler::next::print::print;
use loom_compiler::next::table::MODIFIERS;

fn told(text: &str) -> (String, String) {
    let (_, mistakes) = parse(text, 0);
    let all: Vec<&str> = mistakes.iter().map(|mistake| mistake.message.as_str()).collect();
    assert_eq!(all.len(), 1, "{text}\n{all:?}");
    (mistakes[0].message.clone(), mistakes[0].help.clone().unwrap_or_default())
}

fn refuses(text: &str, message: &str, help: &str) {
    assert_eq!(told(text), (message.into(), help.into()), "{text}");
}

fn in_page(members: &str) -> String {
    format!("component A {{\n{members}\n}}\n")
}

fn reads(text: &str) -> String {
    let (file, mistakes) = parse(text, 0);
    assert!(mistakes.is_empty(), "{text}\n{mistakes:?}");
    print(&file)
}

#[test]
fn an_action_after_a_view_says_where_it_goes() {
    let message = "This is an action, and a block after a view holds views";
    for action in ["count += 1", "save()", "return", "emit done()", "await sleep(1)", "after(1) { }", "a.b = 1"] {
        let button = in_page(&format!("Button(\"Save\") {{ {action} }}"));
        refuses(&button, message, "Write `Button(…).onTap { … }`");
        let stack = in_page(&format!("VStack {{ {action} }}"));
        refuses(&stack, message, "Write it in a block after `.on…`, such as `.onTap { … }`");
    }
    let deeper = in_page("Button(\"Save\") { if a { save() } }");
    refuses(&deeper, message, "Write it in a block after `.on…`, such as `.onTap { … }`");
}

#[test]
fn a_block_after_a_view_is_not_empty() {
    let message = "The block after a view holds what it shows, and this one is empty";
    refuses(&in_page("VStack { }"), message, "Leave it out, or put a view into it");
    refuses(&in_page("List($a) { a => }"), message, "Leave it out, or put a view into it");
    refuses(&in_page("Button(\"Save\") { }"), message, "What it does goes after it: `Button(…).onTap { … }`");
    reads(&in_page("slot a { }\nB { a: { } }.onTap { }"));
}

#[test]
fn a_name_that_is_shown_starts_with_a_capital() {
    let refused = |text: &str, what: &str, better: &str| {
        refuses(text, &format!("The name of {what} starts with a capital"), &format!("Write `{better}`"));
    };
    refused("component row { }", "a component", "Row");
    refused("component étage { }", "a component", "Étage");
    refused("type task { a: int }", "a type", "Task");
    refused("enum step { a }", "a type", "Step");
    refused("look button.quiet() { }", "a control or a component", "Button");
    refused("extern drawing wave(a: int)", "a view", "Wave");
    refused(&in_page("text"), "a view", "Text");
    for text in ["component 行 { }", "component Ряд { }", "component _Row { }", "type مهمة { a: int }"] {
        reads(text);
    }
    reads(&in_page("行()\nlib.行()\nlib.Row()"));
}

#[test]
fn a_parameter_says_its_type_and_a_shared_one_has_no_default() {
    refuses(
        "component A(part = 0) { }",
        "The parameter `part` doesn't say its type",
        "Write it after a colon, such as `part: int`",
    );
    refuses("func f($a) { }", "The parameter `a` doesn't say its type", "Write it after a colon, such as `$a: int`");
    refuses(
        "component A($on: bool = true) { }",
        "`$on` can't have a default",
        "Who uses it always gives one of its own states",
    );
}

#[test]
fn a_value_for_nil_needs_brackets_beside_a_weaker_sign() {
    for sign in ["&&", "||", "==", "<"] {
        let message = format!("`??` beside `{sign}` needs brackets");
        let help = format!("Write `(a ?? b) {sign} c` or `a ?? (b {sign} c)`");
        refuses(&format!("let x = a ?? b {sign} c"), &message, &help);
        refuses(&format!("let x = c {sign} a ?? b"), &message, &help);
        for right in [format!("(a ?? b) {sign} c"), format!("a ?? (b {sign} c)"), format!("(c {sign} a) ?? b")] {
            assert_eq!(reads(&format!("let x = {right}")), format!("let x = {right}\n"));
        }
    }
    assert_eq!(reads("let x = a ?? b ?? c + 1"), "let x = a ?? b ?? c + 1\n");
    assert_eq!(reads("let x = a ?? b ? c : d"), "let x = a ?? b ? c : d\n");
}

#[test]
fn an_if_tests_several_things() {
    let is_the_same = |condition: &str| {
        let text = format!("func f() {{ if {condition} {{ g() }} }}\n");
        assert_eq!(reads(&text), text);
    };
    for condition in [
        "let a",
        "let a && let b",
        "a && b && let c = d && e",
        "let a = b ?? c && d",
        "let a = (b && c) && d",
        "let a = f(b && c) && (d || e)",
        "let a = b.find(c => c && d) && (e ? f : g)",
        "a || b && c",
        "a ? b : c",
    ] {
        is_the_same(condition);
    }
    for loose in ["let a && b || c", "a || b && let c", "let a && b ?? c", "let a && b ? c : d"] {
        let (message, _) = told(&format!("func f() {{ if {loose} {{ }} }}"));
        assert_eq!(message, "This condition needs brackets beside `&&`", "{loose}");
    }
    let message = "`&&` inside `? :` needs brackets around all of it here";
    refuses("func f() { if let a = b ? c && d : e { g() } }", message, "Write `if let a = (b ? c && d : e)`");
    let written = "func f() { if let a = (b ? c && d : e) { g() } }\n";
    assert_eq!(reads(written), written);
}

#[test]
fn a_slot_is_filled_right_in_the_block_of_a_view() {
    let help = "Put the condition or the `for` inside its braces";
    let message = "`side:` fills a slot, and stands right in the block of a component";
    refuses(&in_page("side: { }"), message, help);
    refuses(&in_page("Split { if a { side: { } } }"), message, help);
    let message = "The name of a view starts with a capital";
    refuses(&in_page("Row(a) { side { B() } }"), message, "A slot is filled with a colon: `side: { … }`");
}

#[test]
fn only_a_moved_row_is_heard_after_a_for() {
    let row = "for a in b { C() }";
    reads(&in_page(&format!("{row}.onMove {{ e => f(e.key) }}")));
    refuses(
        &in_page(&format!("{row}.padding(8)")),
        "Only `.onMove` goes after a `for`",
        "Put `.padding` after a view in it, or after what holds the `for`",
    );
}

#[test]
fn only_a_page_has_public_functions() {
    let message = "Only a function of a page can be `public`";
    refuses("public func f() { }", message, "Move it into the component");
    refuses("public async func f() { }", message, "Move it into the component");
    let page = in_page("    public async func f() { }\n\n    B()");
    assert_eq!(reads(&page), page);
    reads("let public = 1\nfunc once(public: int) = public\n");
}

#[test]
fn what_other_languages_write_is_told_what_we_write() {
    let message = "What a block gets is named before `=>`, not `in`";
    for block in ["List { a in B() }", "VStack { }.onHover { a, b in c() }"] {
        let (told, help) = told(&in_page(&block.replace("VStack { }", "VStack()")));
        assert_eq!((told.as_str(), help.as_str()), (message, "Write `{ x => … }`"));
    }
    refuses(&in_page("List(a, key: \\.id)"), "`\\` can't be here", "Write `x => x.id`, and `key x.id` after a `for`");
    for wrong in ["200ms", "0.2s"] {
        let message = format!("`{wrong}` isn't a number. Numbers have no exponent, and aren't hexadecimal");
        refuses(&format!("let a = {wrong}"), &message, "Times are in seconds: `0.2`");
    }
    let message = "`12items` isn't a number. Numbers have no exponent, and aren't hexadecimal";
    refuses("let a = 12items", message, "");
    let no_block = |name: &str| format!("There is no `.{name}` with a block");
    refuses(&in_page("List().loadMore(.end) { a() }"), &no_block("loadMore"), "Write `.onLoadMore`");
    refuses(
        &in_page("A().keyPress { a() }.b()"),
        "This is an action, and a block after a view holds views",
        "Write it in a block after `.on…`, such as `.onTap { … }`",
    );
    let actions = "Write `.onAccessibilityAction([…]) { i => … }`";
    refuses(&in_page("A().accessibilityActions([]) { i => a() }"), &no_block("accessibilityActions"), actions);
}

#[test]
fn what_is_missing_or_out_of_place_is_named() {
    for (member, word) in [("state a = 1", "state"), ("func b() { }", "func"), ("on start() { }", "on")] {
        let message = format!("`{word}` belongs to the component's members");
        refuses(&in_page(&format!("Text(\"a\")\n{member}")), &message, "Members come before the views");
    }
    for text in ["type A { a: int\n b: int }", "let a = f(1 2)", "let a = [b c]", "func f(a: int b: int) { }"] {
        refuses(text, "A comma is missing before this", "");
    }
    let (_, mistakes) = parse("component A {\n    VStack {\n        Text(\"a\")\n}\n", 0);
    assert_eq!((mistakes.len(), mistakes[0].message.as_str()), (1, "`}` is missing"));
    assert_eq!(
        (mistakes[0].notes[0].place.start, mistakes[0].notes[0].message.as_str()),
        (12, "This `{` isn't closed")
    );
    refuses("let a = 1\u{200b}", "The invisible character U+200B can't be here", "");
    refuses("let a = b ?.fade : .none", "`?` needs a space after it here", "Write `a ? .b : .c`");
    reads("let a = b ?.fade\nlet c = b?.fade\n");
}

#[test]
fn a_word_of_another_language_is_told_ours() {
    let ours = |text: &str, theirs: &str, ours: &str| {
        refuses(text, &format!("There is no `{theirs}`"), &format!("Write `{ours}`"));
    };
    ours("func f() { const a = 1 }", "const", "let");
    ours("func f() { if a { } elseif b { } }", "elseif", "else if");
    ours("func f() { switch a { case .b: c() default: d() } }", "default:", "else:");
    for (theirs, wanted) in [("const", "let"), ("fn", "func"), ("function", "func")] {
        ours(&in_page(&format!("{theirs} a = 1")), theirs, wanted);
    }
    let loops = "Go over a list, with `for x in items { … }`";
    refuses("func f() { while a < 3 { b() } }", "There is no `while`", loops);
    for page in ["struct A { a: int }".to_owned(), in_page("struct A { a: int }")] {
        refuses(&page, "There is no `struct`", "Write `type`, at the top of the file");
    }
    ours("const a = 1", "const", "let");
    ours(&in_page("if a { B() } elseif b { B() }"), "elseif", "else if");
    ours(&in_page("switch a { case .b: B() default: C() }"), "default:", "else:");
    for (word, when) in [("onStart", "shows"), ("onStop", "closes")] {
        let help = format!("Write a `public func`, which the app calls when it {when} the page");
        refuses(&in_page(&format!("{word} {{ a() }}")), &format!("There is no `{word}`"), &help);
    }
    ours(&in_page("for a in 0..5 { B() }"), "..", "range(from, to)");
    refuses("export let a = 1", "There is no `export`", "Leave it out: another file can use whatever a file declares");
    for text in ["let while = 1", "func const(default: int) = default", "let a = fn.b + or(1)"] {
        reads(text);
    }
    reads("func f() { while = 1; const(1); struct.a = 2 }");
}

#[test]
fn a_sign_of_another_language_is_told_ours() {
    for (condition, ours) in
        [("a, b", "&&"), ("let a = b, c", "&&"), ("a and b", "&&"), ("a or b", "||"), ("a = 1", "==")]
    {
        let (message, help) = told(&in_page(&format!("if {condition} {{ B() }}")));
        assert!(message.starts_with("Expected `{`, and found "), "{condition}: {message}");
        assert_eq!(help, format!("Write `{ours}`"), "{condition}");
    }
    for (value, ours) in [("a === b", "=="), ("a !== b", "!="), ("a & b", "&&"), ("a | b", "||")] {
        assert_eq!(told(&in_page(&format!("B({value})"))).1, format!("Write `{ours}`"), "{value}");
    }
    refuses("func f() { a++ }", "Expected a value, and found `+`", "Write `+= 1`");
    refuses("func f() { let b = a++ }", "Expected a value, and found `+`", "");
    for rest in [" }", "\n}", "; c() }", "\n    c()\n}", "\n    b = 2\n}", "\n    if c { }\n}"] {
        refuses(&format!("func f() {{\n    a.b--{rest}"), "There is no `--`", "Write `-= 1`");
    }
    for used in ["return a", "b += a", "b *= a"] {
        refuses(&format!("func f() {{ {used}++ }}"), "Expected a value, and found `+`", "");
        refuses(&format!("func f() {{ {used}-- }}"), "Expected a value, and found `}`", "");
    }
    refuses("func f() { let b = a-- }", "Expected a value, and found `}`", "");
    for value in ["1 + +2", "a++", "f(a++)"] {
        refuses(&in_page(&format!("B({value})")), "Expected a value, and found `+`", "");
    }
    assert_eq!(told(&in_page("B(if a { 1 } else { 2 })")).1, "Write `a ? b : c`");
    refuses(&in_page("state b =\nif b { C() }"), "Expected a value, and found `if`", "");
    refuses(&in_page("Text('it's')"), "A text stands in `\"`, and not in `'`", "");
    refuses(&in_page("Text('a')"), "A text stands in `\"`, and not in `'`", "");
    refuses("let a: int[] = b", "The type of a list is written in brackets", "Write `[int]`");
    refuses("func f(a: Array<Task>) { }", "The type of a list is written in brackets", "Write `[Task]`");
    let message = "The type of a dictionary is written in brackets";
    refuses("let a: Dictionary<string, double> = b", message, "Write `[string: number]`");
    refuses("let a: Dictionary<string, List<int>> = b", message, "Write `[string: …]`");
    let keys = "The keys of a dictionary are always texts";
    refuses("let a: Dictionary<int, string> = b", keys, "Write `[string: string]`");
    for of in ["int", "int?"] {
        refuses(&format!("let a: Optional<{of}> = b"), "What may be missing has a `?`", "Write `int?`");
    }
    for of in ["List<int>", "string?", "A.B"] {
        let list = "The type of a list is written in brackets";
        refuses(&format!("let a: List<{of}> = b"), list, "Write `[…]`");
    }
    for of in ["List<int>", "A.B"] {
        refuses(&format!("let a: Optional<{of}> = b"), "What may be missing has a `?`", "Write `…?`");
    }
    refuses("let a: Set<int> = b", "There is no `Set<…>`", "");
}

#[test]
fn what_stands_in_the_wrong_place_is_told_where_it_goes() {
    let around = "Write it in `component Name { … }`";
    refuses("state a = 1", "`state` belongs to the component's members", around);
    refuses("Text(\"a\")", "A view stands in a component", around);
    let in_action = |action: &str| format!("func f() {{ {action} }}");
    let member = "`state` belongs to the component's members";
    refuses(&in_action("state a = 1"), member, "Write `let` or `var` in an action");
    for function in ["func b() { }", "async func b() { }", "fn b() { }"] {
        let help = "Write it at the top of the file or of the component";
        refuses(&in_action(function), "A function can't stand among actions", help);
    }
    refuses(&in_action("async let a = b()"), "`async` goes before `func` only", "Leave it out");
    for member in ["async on start() { }", "async state a = 1"] {
        refuses(&in_page(member), "`async` goes before `func` only", "Leave it out");
    }
    for member in ["event b()", "on start() { }"] {
        assert_eq!(told(&in_action(member)).1, "Write it at the top of the component");
    }
    for declaration in ["enum B { a, b }", "type B { a: int }", "test \"b\" { }"] {
        let word = declaration.split(' ').next().unwrap();
        for page in [
            format!("component A {{\n    {declaration}\n    state a = 1\n    B()\n}}\n"),
            format!("component A {{\n    B()\n    {declaration}\n    C()\n}}\n"),
            format!("func f() {{\n    {declaration}\n    b()\n}}\n"),
        ] {
            refuses(&page, &format!("`{word}` stands at the top of a file"), "Move it out of here");
        }
    }
    for page in ["public let a = 1", "public component A { }", "component A {\npublic state a = 1\n}"] {
        refuses(page, "Only a function of a page can be `public`", "Leave `public` out");
    }
    let message = "`var` is for actions, and a component keeps a `state`";
    refuses(&in_page("var a = 1"), message, "Write `state` at the top of the component");
}

#[test]
fn a_part_that_is_written_differently_is_told_how() {
    for member in ["state a", "state a: int", "let a: int"] {
        refuses(&in_page(member), "`a` has no value", "Write its first value after `=`");
    }
    let message = "The parameter `int` doesn't say its type";
    refuses("func f(int a) { }", message, "The type comes after the name: `a: int`");
    let message = "The parameter `a` doesn't say its type";
    refuses(
        "func f(double a) { }",
        "The parameter `double` doesn't say its type",
        "The type comes after the name: `a: number`",
    );
    refuses(
        "func f(Task task) { }",
        "The parameter `Task` doesn't say its type",
        "The type comes after the name: `task: Task`",
    );
    refuses("func f(_ a: int) { }", "The parameter `_` doesn't say its type", "Leave the `_` out");
    let message_of_with = "The parameter `with` doesn't say its type";
    refuses("func f(with a: int) { }", message_of_with, "Leave `with` out: a parameter has one name");
    for (member, help) in [
        ("private state a = 1", "Leave it out: what isn't `public` needs no word"),
        ("private func a() { }", "Leave it out: what isn't `public` needs no word"),
        ("computed a = 1", "Write `let`"),
    ] {
        let word = member.split(' ').next().unwrap();
        refuses(&in_page(member), &format!("There is no `{word}`"), help);
    }
    let help = "Leave `let` out: `case .name(value):`";
    refuses(&in_page("switch a { case let .b(c): B() }"), "There is no `case let`", help);
    refuses(&in_page("switch a { default: B() }"), "There is no `default:`", "Write `else:`");
    refuses("func f($a Task) { }", message, "Write it after a colon: `$a: Task`");
    for case in ["b", "A.b", "b(c)"] {
        refuses(&in_page(&format!("switch a {{ case {case}: B() }}")), "A case starts with a dot", "Write `case .b:`");
    }
    for case in ["_", "default"] {
        refuses(
            &in_page(&format!("switch a {{ case {case}: B() }}")),
            &format!("There is no `case {case}:`"),
            "Write `else:`",
        );
    }
    for case in ["true", "nil"] {
        let message = "A `switch` goes over the cases of an `enum`";
        refuses(&in_page(&format!("switch a {{ case {case}: B() }}")), message, "Write an `if` for anything else");
    }
    let message = "The cases of an `enum` are written without `case`";
    refuses("enum A { case a, b }", message, "Write only the names, with commas between them");
    let message = "The names after `for` stand without brackets";
    refuses(&in_page("for (a, i) in b { B() }"), message, "Write `for x in items` or `for x, i in items`");
    let message = "The error stands without brackets";
    refuses("func f() { try { } catch (e) { } }", message, "Write `catch error { … }`");
    refuses("type A { a: int; b: int }", "Expected a comma, and found `;`", "");
    refuses("let a = f(1", "`)` is missing", "");
}

#[test]
fn a_text_that_is_not_closed_is_one_mistake() {
    for text in ["B(\"\\(a\")", "B(\"\\(a\nC()", "B(\"a \\(b(c) d\")\nC(\"e\")", "B(\"\\(\"\\(a\")\")"] {
        refuses(&in_page(text), "`)` is missing at the end of `\\(`", "");
    }
    refuses(&in_page("B() /* a"), "`*/` is missing at the end of a comment", "");
    refuses(&in_page("B(\"\"\"a)"), "`\"\"\"` is missing at the end of a text", "");
}

#[test]
fn an_event_may_have_the_name_of_what_every_view_has() {
    for modifier in MODIFIERS.iter().filter_map(|entry| entry.name.strip_prefix("on")) {
        let event = modifier[..1].to_lowercase() + &modifier[1..];
        let written =
            format!("component P {{\n    event {event}(id: int)\n\n    Text(\"a\").onTap {{ emit {event}(1) }}\n}}\n");
        assert_eq!(reads(&written), written);
    }
}

#[test]
fn a_change_names_two_values_or_none() {
    let message = "This block gets the old value and the new one, and names both or none";
    refuses(&in_page("on change(of: a) { now => f() }"), message, "Write `old, now => …`");
    reads(&in_page("on change(of: a) { old, now => f() }\non change(of: a) { f() }\non start() { }\non stop() { }"));
}

#[test]
fn once_is_a_word_before_a_first_value_only() {
    let page = in_page("    state a = once(b)\n    let once = 1");
    assert_eq!(reads(&page), page);
    assert_eq!(told(&in_page("state a = once(b, c)")).0, "One value goes here");
}
