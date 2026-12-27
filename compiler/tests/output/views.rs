use loom_page::{Document, NodeKind, PropKey};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::told::value_of;
use crate::written::{document, page, shown, whole, why_not, why_not_whole};

#[test]
fn views_stand_in_grids_and_rows() {
    let mut kept = Kept::of("views_stand_in_grids_and_rows");
    kept.same_documents(&[
        "Grid(columns: 3) { Text(words) Text(\"b\") }",
        "Grid(columns: n, spacing: 4, rowSpacing: 2) { Text(words) }",
        "Grid(columns: [.fill, .fill]) { Text(words) }",
        "Wrap(spacing: 4, rowSpacing: 4) { Text(words) }",
        "ViewThatFits { Text(words) Text(\"a\") }",
        "HStack { Text(words) Spacer() Divider() }",
        "VStack { Group { Text(words) } }",
        "Surface(\"video\")",
        "Port(\"map\")",
        "Spinner()",
        "Progress(part)",
        "Progress(3, min: 1, max: 9)",
    ]);
}

#[test]
fn shapes_and_images() {
    let mut kept = Kept::of("shapes_and_images");
    kept.same_documents(&[
        "Path(\"M0 0L10 10\").fill(.accent)",
        "Path(\"M0 0L10 10\", holes: true).fill(.accent)",
        "Path(\"M0 0L10 10\", box: Size(width: 20, height: 30)).fill(.accent)",
        "Path(\"M0 0L10 10\").stroke(.accent, width: 2, to: part)",
        "Circle().fill(.accent)",
        "Image(.cat).fit(.cover)",
        "Image(.cat).fit(.contain)",
        "Image(words).fit(.stretch)",
        "Image(.cat, hover: .dog, press: words)",
    ]);
}

#[test]
fn lists_and_scrolls() {
    let mut kept = Kept::of("lists_and_scrolls");
    let rows = "for one in all key one { Text(\"\\(one)\") }";
    let page = |page: &str| page.replace("ROWS", rows);
    let cases = [
        page("List(columns: 2, spacing: 3) { ROWS }"),
        page("List(columns: .fit(width: 90)) { ROWS }"),
        page("List(columns: 2) { ROWS }"),
        page("ScrollView { List(anchor: .start) { ROWS } }"),
        page("List(anchor: .end) { ROWS }"),
        page("List(.horizontal) { ROWS }"),
        page("ScrollView { Text(words) List { ROWS } }"),
        page("ScrollView(.horizontal) { List { ROWS } }"),
        page("ScrollView(.horizontal) { ROWS }"),
        page("ScrollView(anchor: .end) { ROWS }"),
        page("List { ROWS }.contentInsets(top: 4, bottom: 8)"),
        page("List { ROWS }.scrollBar(.hidden)"),
        page("List { ROWS }.scrollBar(top: 4, bottom: 8)"),
        page("List { ROWS }.elastic(false).grow()"),
        "List { for one in all key one { Text(\"\\(one)\").sticky() } }".into(),
        "List { for one in all key one { Text(\"\\(one)\").movable(on) } }".into(),
        "List { for one in all key one { HStack { Text(\"\\(one)\").moveHandle() Text(words).moveHandle(on) } } }".into(),
        "List { for one in all key one { Text(words).reveal(trailing: [RevealAction(id: \"x\", title: \"Away\", color: .warning, destructive: true)], edge: 4).onReveal { what => say(what) } } }".into(),
    ];
    let cases: Vec<&str> = cases.iter().map(|page| &**page).collect();
    kept.same_documents(&cases[..cases.len() - 1]);
    kept.same_drawings(&cases[cases.len() - 1..]);
}

#[test]
fn a_swipe_has_its_whole_look() {
    let mut kept = Kept::of("a_swipe_has_its_whole_look");
    let page = "ScrollView { Text(words).reveal(leading: [RevealAction(id: \"x\", icon: \"pin\", iconColor: .accent, textColor: .text, fill: true)], trailingInset: 5, style: \"pills\", surface: .card, surfaceRadius: 9, surfaceInset: 2).onReveal { what => say(what) } }";
    kept.same_drawings(&[page]);
}

#[test]
fn gradients_borders_corners_and_shadows_are_drawn_the_same() {
    let mut kept = Kept::of("gradients_borders_corners_and_shadows_are_drawn_the_same");
    kept.same_drawings(&[
        "Rectangle().fill(.linear([#ff0000, .accent], angle: 45))",
        "Rectangle().fill(.linear([#ff0000, #00ff00]))",
        "Rectangle().background(.linear([#ff0000, #00ff00], stops: [0.2, 0.7], from: .topLeading, to: .bottomTrailing))",
        "Rectangle().fill(.radial([#ff0000, #00ff00], center: .top))",
        "Rectangle().fill(.conic([#ff0000, #00ff00], start: 30))",
        "Rectangle().border(.outline, 1, top: 3, leading: 0)",
        "Rectangle().cornerRadius(8, topLeading: 2)",
        "Rectangle().cornerRadius(top: 16)",
        "Rectangle().cornerRadius(Corners(topLeading: 4, bottomTrailing: 9))",
        "Rectangle().cornerRadius(topTrailing: 4, bottomLeading: 9)",
        "Rectangle().background(.card).shadow(#00000080, radius: 9, x: 1, y: 2)",
    ]);
}

#[test]
fn views_move_the_same() {
    let mut kept = Kept::of("views_move_the_same");
    kept.same_movements(&[
        "Rectangle().frame(width: 10).matchedGeometry(\"box\")",
        "Rectangle().animation(.easeOut(0.2), for: .all)",
        "Rectangle().animation(.spring(duration: 0.3, bounce: 0.1), for: .color)",
        "Rectangle().keyframes(opacity: [1, 0], x: [0, 5], duration: 2, curve: .easeIn, repeat: .forever, reverses: true)",
        "Rectangle().keyframes(scale: [1, 2], duration: 1, curve: .easeOut.delay(0.5))",
        "Rectangle().keyframes(scale: [1, 2], duration: 1, curve: .ease(0.2).delay(0.5))",
        "Rectangle().animation(.easeOut(0.2).delay(0.1), for: .all)",
        "Rectangle().keyframes(scale: [1, 2], duration: 2, repeat: 3)",
        "Rectangle().keyframes(scale: [1, n], duration: 2, reverses: on, restart: n)",
        "Rectangle().keyframes(x: [-n - 9, n - 9], duration: 1, repeat: .forever, restart: \"\\(n)\")",
    ]);
}

fn begun(page: &Shown) -> Vec<f64> {
    let entries = page.view.drawing().unwrap().entries();
    entries.iter().flat_map(|entry| page.view.animations().tracks(entry.item)).map(|track| track.start).collect()
}

#[test]
fn keyframes_start_again_when_their_restart_changes() {
    for (ty, first, second) in [
        ("int", "1", "2"),
        ("bool", "false", "true"),
        ("string", "\"a\"", "\"b\""),
        ("string?", "nil", "\"b\""),
        ("string?", "\"a\"", "nil"),
        ("int?", "nil", "0"),
        ("[int]", "[1, 2]", "[1, 3]"),
        ("Spot", "Spot(at: 1)", "Spot(at: 2)"),
        ("Way", ".up", ".down"),
        ("number", "1", "1.5"),
    ] {
        let view = "Rectangle().keyframes(x: [0, 5], duration: 2, repeat: .forever, restart: value)";
        for shown in [view.to_owned(), "Row(value: value)".to_owned(), format!("for one in [1] {{ {view} }}")] {
            let mut page = whole(&format!(
                "type Spot {{ at: int }}
                enum Way {{ up, down }}
                component Row(value: {ty}) {{ {view} }}
                component Main {{
                    state value: {ty} = {first}
                    state other = 0
                    VStack {{
                        {shown}
                        Text(\"\\(other)\")
                        Button(\"Same\").onTap {{ value = {first} }}
                        Button(\"Other\").onTap {{ other += 1 }}
                        Button(\"New\").onTap {{ value = {second} }}
                    }}
                }}"
            ));
            let start = begun(&page);
            assert_eq!(start.len(), 1, "{ty} {shown}");
            page.wait(0.3);
            for title in ["Same", "Other", "Same"] {
                page.click(title);
                assert_eq!(begun(&page), start, "{title} {ty} {shown}");
            }
            page.click("New");
            let again = begun(&page);
            assert!(again.len() == 1 && again[0] > start[0], "{ty} {first} {second} {shown}: {again:?}");
            page.wait(0.3);
            page.click("New");
            page.click("Other");
            assert_eq!(begun(&page), again, "{ty} {shown}");
        }
    }
}

#[test]
fn views_come_and_go_the_same() {
    let mut kept = Kept::of("views_come_and_go_the_same");
    let cases = [
        ".transition(.fade)",
        ".transition(.scale(from: 0.4), out: .fade)",
        ".transition(.slide(.trailing, by: 40), .easeOut(0.3))",
        ".transition(.slide(.top) + .fade)",
    ];
    let pages = cases.map(|look| format!("VStack {{ if !on {{ Text(words){look} }} }}"));
    kept.same_movements(&pages.each_ref().map(|page| &**page));
}

#[test]
fn a_list_in_a_scroll_leaves_the_scroll_alone() {
    let list =
        |modifier: &str| format!("ScrollView {{ List {{ for one in all key one {{ Text(words) }} }}{modifier} }}");
    for modifier in [".contentInsets(top: 4)", ".scrollBar(.hidden)", ".elastic(false)"] {
        let name = modifier.split('(').next().unwrap();
        let message = why_not(&list(modifier));
        assert!(message.contains(&format!("`{name}` goes on the ScrollView around this List")), "{message}");
    }
    let sideways = "ScrollView(.horizontal) { List(.horizontal) { Text(words) }.contentInsets(top: 4) }";
    let message = why_not(sideways);
    assert!(message.contains(".contentInsets on what scrolls sideways can't be compiled"), "{message}");
    let message = why_not("ScrollView { List(anchor: .end) { Text(words) } }");
    assert!(message.contains("`anchor:` goes on the ScrollView around this List"), "{message}");
    for wrap in ["Wrap(spacing: 4) { Text(words) }", "Wrap(alignment: .center) { Text(words) }"] {
        assert!(why_not(wrap).contains("A Wrap"), "{}", why_not(wrap));
    }
}

#[test]
fn a_list_in_a_component_blames_the_scroll_of_the_page() {
    let row = "for one in [1, 2] key one { Text(\"a\") }";
    let scroll = |line: u32, word: &str, name: &str| {
        (line, format!("`{word}` goes on this {name}, and stands on a List in `Rows`"))
    };
    let list = |line: u32, word: &str| (line, format!("`{word}` goes on the ScrollView around this List"));
    for (rows, main, (line, expected)) in [
        ("List { ROWS }.scrollBar(.hidden)", "ScrollView { Rows() }", scroll(5, ".scrollBar", "ScrollView")),
        ("List { ROWS }.elastic()", "ScrollView { Rows() }", scroll(5, ".elastic", "ScrollView")),
        ("List(anchor: .end) { ROWS }", "List { Rows() }", scroll(5, "anchor:", "List")),
        ("ScrollView { List { ROWS }.elastic(false) }", "Rows()", list(3, ".elastic")),
        ("ScrollView { content }", "Rows { List { ROWS }.elastic(false) }", list(5, ".elastic")),
        ("ScrollView { content }", "Middle { List { ROWS }.contentInsets(top: 1) }", list(5, ".contentInsets")),
        ("ScrollView { content }", "Kept()", list(2, ".elastic")),
        ("List { ROWS }", "ScrollView { Rows().elastic() }", list(5, ".elastic")),
    ] {
        let source = format!(
            "component Middle {{ Rows {{ content }} }}
            component Kept {{ Rows {{ List {{ ROWS }}.elastic() }} }}
            component Rows {{ {rows} }}
            component Main {{
                {main}
            }}"
        );
        let message = why_not_whole(&source.replace("ROWS", row));
        assert!(message.contains(&expected), "{rows}, {main}: {message}");
        let first = why_not_whole("component Main { ScrollView { List { }.elastic() } }");
        let start: u32 = first.split(':').next().unwrap().parse().unwrap();
        assert!(message.starts_with(&format!("{}:", start + line - 1)), "{rows}, {main}: {message}");
    }
}

fn place(body: &str, name: &str) -> (f64, f64) {
    shown(body).place_of(name)
}

#[test]
fn a_child_of_a_z_stack_stands_in_its_corner() {
    for (corner, away) in [
        ("topLeading", (-30.0, -20.0)),
        ("top", (0.0, -20.0)),
        ("topTrailing", (30.0, -20.0)),
        ("leading", (-30.0, 0.0)),
        ("center", (0.0, 0.0)),
        ("trailing", (30.0, 0.0)),
        ("bottomLeading", (-30.0, 20.0)),
        ("bottom", (0.0, 20.0)),
        ("bottomTrailing", (30.0, 20.0)),
    ] {
        let child = format!("Text(words).frame(width: 40, height: 20).alignSelf(.{corner})");
        for around in ["@", "if !on { @ }", "for i in [1] { @ }", "Group { @ }", "Group { if !on { let a = 1\n@ } }"] {
            for others in [".topLeading", ".bottomTrailing"] {
                let stack = format!(
                    "VStack {{ ZStack(alignment: {others}) {{ Text(\"all\").frame(width: 100, height: 60)\n{} }} }}",
                    around.replace('@', &child)
                );
                let page = shown(&stack);
                let ((x, y), (left, top)) = (page.place_of("Cats"), page.place_of("all"));
                assert_eq!((x - left, y - top), away, "{stack}");
            }
        }
    }
}

#[test]
fn a_spacer_is_never_smaller_than_its_least_size() {
    let row = |side: f64, spacer: &str| {
        format!("HStack {{ Rectangle().frame(width: {side}, height: 20) {spacer} Text(words) }}")
    };
    for (side, least, middle) in
        [(100.0, "Spacer(min: 30)", 384.0), (380.0, "Spacer(min: 30)", 426.0), (100.0, "Spacer()", 384.0)]
    {
        assert_eq!(place(&row(side, least), "Cats").0, middle, "{least} beside {side}");
    }
    let column = "VStack { Rectangle().frame(width: 20, height: 590) Spacer(min: 30) Text(words) }";
    let short = "VStack { Rectangle().frame(width: 20, height: 100) Spacer(min: 30) Text(words) }";
    assert!(place(column, "Cats").1 >= 620.0);
    assert!(place(short, "Cats").1 > 580.0);
}

#[test]
fn a_view_tells_its_frame() {
    let mut page = whole(
        "component Main {
            state frame = Frame()
            VStack {
                Text(\"Top\").frame(height: 30)
                Rectangle().frame(width: 50, height: 40).geometry($frame)
                Text(\"\\(round(frame.x)) \\(round(frame.y)) \\(round(frame.width)) \\(round(frame.height))\")
                Button(\"Move\").onTap { frame = {...frame, x: 7} }
                Button(\"Make\").onTap { frame = Frame(x: 1, y: 2) }
            }
        }",
    );
    let told = page.told();
    let shown =
        |page: &Shown| page.told().lines().filter(|line| line.contains("runs")).map(str::to_owned).collect::<Vec<_>>();
    assert!(shown(&page).iter().any(|line| line.contains(" 50 40\"")), "{told}");
    page.click("Move");
    assert!(shown(&page).iter().any(|line| line.contains("\"7 ") && line.contains(" 50 40\"")), "{}", page.told());
    page.click("Make");
    assert!(shown(&page).iter().any(|line| line.contains("\"1 2 0 0\"")), "{}", page.told());
}

pub fn meta_of(document: &Document) -> String {
    document.meta.iter().map(|(name, value)| format!("{name} {}\n", value_of(value))).collect()
}

#[test]
fn children_move_along_a_curve() {
    let new =
        whole("component Main { state on = false VStack { if on { Text(\"a\") } }.contentAnimation(.easeOut(0.2)) }");
    Kept::of("children_move_along_a_curve").same("the meta of the page", &meta_of(new.view.document()));
    assert!(why_not("VStack { Text(words) }.contentAnimation(.spring)").contains("this curve"));
}

#[test]
fn views_turn_around_and_show_a_material() {
    let mut kept = Kept::of("views_turn_around_and_show_a_material");
    kept.same_documents(&[
        "VStack { Text(words) }.direction(.rightToLeft)",
        "Text(words).direction(on ? .leftToRight : .rightToLeft)",
        "Image(.cat).mirrored()",
        "Rectangle().fill(.material(.glass, else: .card))",
        "Text(words).background(.material(\"glass\", else: #ffffff80))",
    ]);
}

#[test]
fn what_the_engine_cannot_show_is_refused() {
    for (body, what) in [
        ("Text(words).font(design: .monospaced, digits: .natural)", "Digits of their own width"),
        ("Rectangle().onDoubleTap { e => part = e.inPage.x }", "This part of the event"),
        ("Rectangle().onLongPress { e => part = e.inPage.x }", "This part of the event"),
        ("Rectangle().fill(.material(.glass, else: .linear([.accent, .card])))", "A material that gives way"),
        ("Rectangle().stroke(.material(.glass, else: .card))", "A material here"),
        ("Grid(columns: [.fill, .auto]) { Text(words) }", "Columns of different widths"),
        ("Circle().stroke(.accent, to: 0.5)", "A part of the line"),
        ("Rectangle().onDrag(axis: .horizontal) { e => n = 2 }", ".onDrag(axis:)"),
        ("Text(words).foreground(.linear([.accent, .card]))", "A gradient here"),
        ("Rectangle().transition(.scale + .slide(.top))", "A scale and a slide together"),
    ] {
        assert!(why_not(body).contains(what), "{body}: {}", why_not(body));
    }
}

#[test]
fn a_scroll_writes_how_far_it_is() {
    let rows = "VStack { for one in all { Rectangle().frame(width: 50, height: 400) } }";
    let new = format!("component Main {{ state all = [1, 2, 3] state y = 0.0 ScrollView(offset: $y) {{ {rows} }} }}");
    let mut page = whole(&new);
    page.scroll(120.0);
    assert_eq!(crate::written::state(&page, "y").as_double(), Some(120.0));
    let part = "component Main { state all = [0.5] ScrollView(offset: $all[0]) { Rectangle() } }";
    assert!(crate::written::why_not_whole(part).contains("A part of a state as this offset"));
}

fn doubled(levels: usize, last: &str) -> String {
    let level = |n: usize| format!("component A{n} {{ A{next}() A{next}() }}\n", next = n + 1);
    let all: String = (0..levels).map(level).collect();
    format!("{all}component A{levels} {{ {last} }}\ncomponent Main {{ VStack {{ A0() }} }}")
}

#[test]
fn a_page_that_writes_too_many_views_is_refused() {
    let page = document(&doubled(16, "Text(\"a\")"));
    assert!(page.nodes.len() > 65_536);
    loom_page::file::read(&loom_page::file::write(&page)).unwrap();
    for (levels, last) in [(17, "Text(\"a\") Text(\"b\")"), (30, "Text(\"a\")"), (30, "")] {
        let why = why_not_whole(&doubled(levels, last));
        assert!(why.contains("more than 200,000 views, since each use of `A"), "{why}");
    }
}

#[test]
fn a_transition_is_chosen_by_a_condition() {
    let new = "VStack { if n > 0 { Text(words).transition(on ? .fade : .slide(.top)) } }";
    let told = format!(
        "{:?}",
        document(&format!("component Main {{ state on = true state n = 1 state words = \"\" {new} }}")).exprs
    );
    for part in ["\"fade\"", "\"slideTop\"", "\"|\""] {
        assert!(told.contains(part), "{told}");
    }
}

#[test]
fn what_would_be_lost_is_refused() {
    for (view, why) in [
        ("Rectangle().stroke(.accent, width: 3).border(.card, width: 1)", ".border beside .stroke"),
        ("Rectangle().fill(.accent).background(.card)", ".background beside .fill"),
        ("Path(\"M0 0L9 9\").background(.card)", "behind a Path"),
        ("Rectangle().frame(maxWidth: 100).fillWidth()", ".fillWidth beside .frame"),
        ("Text(words).frame(height: 100).align(.bottom)", "A text in the middle of a higher frame"),
        ("Rectangle().transition(.fade, .easeOut(0.3).delay(0.1))", "A transition with this curve"),
        ("VStack { Text(words) }.contentAnimation(.easeOut(0.2).delay(0.1))", "along this curve"),
        ("if on { VStack { Text(words) }.contentAnimation(.easeOut(0.2)) }", ".contentAnimation on a view inside"),
    ] {
        let found = why_not(view);
        assert!(found.contains(why), "{view}: {found}");
    }
    let span = "extern modifier glow(strength: number)\ncomponent Main { Text { Span(\"a\").glow(strength: 2) } }";
    assert!(why_not_whole(span).contains("A modifier of the app on a span"), "{}", why_not_whole(span));
}

#[test]
fn a_list_in_a_pager_scrolls_by_itself() {
    let list =
        |axis: &str| format!("Pager($n) {{ List({axis}) {{ for a in all key a {{ Text(\"\\(a)\") }} }} Text(\"b\") }}");
    for (axis, kinds) in
        [(".horizontal", [NodeKind::Hscroll, NodeKind::Hlist]), (".vertical", [NodeKind::Scroll, NodeKind::List])]
    {
        let page = page(&list(axis));
        let pager = page.nodes.iter().find(|node| node.prop(PropKey::Pager).is_some()).unwrap();
        let scroll = &page.nodes[pager.children[0] as usize];
        assert_eq!([scroll.kind, page.nodes[scroll.children[0] as usize].kind], kinds);
    }
}

#[test]
fn a_page_is_no_deeper_than_its_file_may_be() {
    let nested = |levels: usize| format!("{}Text(words){}", "if on { ".repeat(levels), " }".repeat(levels));
    let deep = page(&nested(30));
    loom_page::file::read(&loom_page::file::write(&deep)).unwrap();
    let why = std::thread::Builder::new().stack_size(64 << 20).spawn(move || why_not(&nested(80))).unwrap();
    let why = why.join().unwrap();
    assert!(why.contains("too much for one place"), "{why}");
}

#[test]
fn a_stack_starts_at_its_start() {
    let at = |views: &str| {
        let [x, y, ..] = shown(views).frames_of("first").next().unwrap();
        (x, y)
    };
    for views in [
        "VStack { Text(\"first\") }",
        "Text(\"first\") Text(\"below\")",
        "VStack { VStack { Text(\"first\") }.frame(height: 200) Text(\"below\") }",
        "VStack { HStack { Text(\"first\") Text(\"after\") }.frame(width: 300) }",
        "if on { VStack { Text(\"other\") } } else { VStack { Text(\"first\") } }",
        "Group { VStack { Text(\"first\") } }",
        "let title = \"first\" VStack { Text(title) }",
        "ScrollView { VStack { Text(\"first\") }.frame(height: 200) Text(\"below\") }",
        "List { VStack { Text(\"first\") }.frame(height: 200) Text(\"below\") }",
        "VStack { Button { VStack { Text(\"first\") }.frame(height: 200) } }",
    ] {
        assert_eq!(at(views), (0.0, 0.0), "{views}");
    }
    let card = "component Card { VStack { content } }";
    let used = "component Main { VStack { Card { Text(\"first\") }.frame(height: 200) Text(\"below\") } }";
    assert_eq!(whole(&format!("{card} {used}")).place_of("below").1, 210.0);
    assert_eq!(whole(&format!("{card} {used}")).frames_of("first").next().unwrap()[1], 0.0);
    let turned = Shown::laid_out(page("HStack { Text(\"first\") }"), &[], true);
    assert_eq!(turned.frames_of("first").next().unwrap()[0], 360.0);
    let placed = |place: &str| at(&format!("VStack {{ Text(\"first\") }}.frame(height: 100).justify({place})")).1;
    assert!(placed(".center") > placed(".start") && placed(".end") > placed(".center"));
}
