#include <math.h>
#include <stddef.h>
#include <string.h>
#include "loom.h"

#define CHECK(condition) \
    do { \
        if (!(condition)) { \
            return __LINE__; \
        } \
    } while (0)

static const char* const PAGE =
    "// converted\n"
    "extern color accent, text\n"
    "extern font headline\n"
    "component Page(dark: bool = false) {\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        Text(\"hi\").foreground(dark ? .accent : .text).font(.headline)\n"
    "        Circle().frame(width: 20, height: 20).background(#f00)\n"
    "        if dark { Text(\"more\") }\n"
    "    }.justify(.center)\n"
    "}\n";

static const char* const SCROLLING =
    "// converted\n"
    "component Page(rows: int = 4) {\n"
    "    state y: number = 0\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        ScrollView(anchor: .end, offset: $y) {\n"
    "            VStack(alignment: .center) {\n"
    "                for i in range(rows) key i {\n"
    "                    if i == 0 { Text(\"r\").frame(height: 50).sticky() } else { Text(\"r\").frame(height: 50) }\n"
    "                }\n"
    "            }\n"
    "        }.scrollBar(top: 3, bottom: 4).frame(height: 100)\n"
    "    }.justify(.center)\n"
    "}\n";

static LoomString text(const char* s) {
    LoomString t = {s, strlen(s)};
    return t;
}

static LoomStatus compile_page(const char* source, const char* library, LoomPage** page) {
    LoomString libraries[1];
    LoomCompile compile;
    memset(&compile, 0, sizeof compile);
    libraries[0] = text(library);
    compile.source = text(source);
    compile.libraries = libraries;
    compile.library_count = 1;
    return loom_page_compile(&compile, page);
}

static int same(LoomString a, const char* b) {
    return a.size == strlen(b) && memcmp(a.data, b, a.size) == 0;
}

static LoomValue boolean(bool b) {
    LoomValue v;
    v.kind = LOOM_VALUE_BOOL;
    v.as.boolean = b;
    return v;
}

static void wake(void* context) {
    ++*(int*)context;
}

static void measure_text(void* context, const LoomText* text, LoomTextSize* size) {
    (void)context;
    size_t length = 0;
    for (size_t i = 0; i < text->run_count; ++i) {
        length += text->runs[i].text.size;
    }
    size->width = 9.0 * (double)length;
    size->height = 20;
    size->baseline = 16;
    size->last_baseline = 16;
    size->lines = 1;
}

static int at(const LoomItem* item, double x, double y, double width, double height) {
    return item->frame.x == x && item->frame.y == y && item->frame.width == width && item->frame.height == height;
}

int loom_abi_drawing(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;

    LoomNamedColor colors[2] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}, {{"accent", 6}, 0xff2080f0u, NULL, {"", 0}}};
    LoomNamedFont fonts[1];
    memset(fonts, 0, sizeof fonts);
    fonts[0].name = text("headline");
    fonts[0].font.size = 17;
    fonts[0].font.weight = 600;
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 2;
    theme.fonts = fonts;
    theme.font_count = 1;

    CHECK(compile_page(PAGE, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 2) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);

    CHECK(update->item_count == 3 && update->change_count == 3 && update->removed_count == 0);
    for (size_t i = 0; i < 3; ++i) {
        CHECK(update->changes[i].index == i && update->changes[i].what == LOOM_CHANGE_ADDED);
    }
    const LoomItem* items = update->items;
    CHECK(items[0].kind == LOOM_ITEM_GROUP && items[0].parent == LOOM_NO_INDEX && items[0].end == 3);
    CHECK(items[1].kind == LOOM_ITEM_TEXT && items[1].parent == 0 && items[1].end == 2);
    const LoomText* hi = items[1].as.text;
    CHECK(hi->run_count == 1 && same(hi->runs[0].text, "hi") && hi->runs[0].color == 0xff111111u);
    CHECK(hi->runs[0].font.size == 17 && hi->runs[0].font.weight == 600);
    CHECK(items[2].kind == LOOM_ITEM_GROUP && items[2].style != NULL && items[2].style->background == 0xffff0000u);
    CHECK(at(&items[0], 0, 0, 200, 400) && at(&items[1], 91, 176, 18, 20) && at(&items[2], 90, 204, 20, 20));
    CHECK(hi->max_width == 18);
    uint64_t layout = hi->layout;

    LoomValue on = boolean(true);
    CHECK(loom_view_set(view, 1750000000.0, text("dark"), &on) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    items = update->items;
    CHECK(update->item_count == 4 && update->change_count == 4 && update->removed_count == 0);
    CHECK(update->changes[0].index == 0 && update->changes[0].what == LOOM_CHANGE_CHILDREN);
    CHECK(update->changes[1].index == 1 && update->changes[1].what == (LOOM_CHANGE_CONTENT | LOOM_CHANGE_FRAME));
    CHECK(update->changes[2].index == 2 && update->changes[2].what == LOOM_CHANGE_FRAME);
    CHECK(update->changes[3].index == 3 && update->changes[3].what == LOOM_CHANGE_ADDED);
    CHECK(items[1].as.text->runs[0].color == 0xff2080f0u && items[1].as.text->layout == layout);
    CHECK(items[3].kind == LOOM_ITEM_TEXT && same(items[3].as.text->runs[0].text, "more"));
    CHECK(at(&items[1], 91, 162, 18, 20) && at(&items[2], 90, 190, 20, 20) && at(&items[3], 82, 218, 36, 20));
    uint64_t more = items[3].id;

    LoomValue off = boolean(false);
    CHECK(loom_view_set(view, 1750000000.0, text("dark"), &off) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->removed_count == 1 && update->removed[0] == more);
    CHECK(at(&update->items[1], 91, 176, 18, 20) && at(&update->items[2], 90, 204, 20, 20));

    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->change_count == 0 && update->removed_count == 0);

    colors[0].color = 0xff222222u;
    woken = 0;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK && woken == 1);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->change_count == 1 && update->changes[0].index == 1 && update->changes[0].what == LOOM_CHANGE_CONTENT);
    CHECK(update->items[1].as.text->runs[0].color == 0xff222222u);

    woken = 0;
    CHECK(loom_view_resize(view, 300, 400, 2) == LOOM_OK && woken == 1);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->change_count == 3);
    for (size_t i = 0; i < 3; ++i) {
        CHECK(update->changes[i].index == i && update->changes[i].what == LOOM_CHANGE_FRAME);
    }
    CHECK(at(&update->items[0], 0, 0, 300, 400) && at(&update->items[1], 141, 176, 18, 20));
    CHECK(loom_view_resize(view, 300, 400, 2) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK && update->change_count == 0);
    CHECK(!update->items[1].as.text->right_to_left && (update->items[1].flags & LOOM_IS_RIGHT_TO_LEFT) == 0);

    theme.right_to_left = true;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK && update->change_count == 3);
    CHECK(update->changes[1].index == 1 && (update->changes[1].what & LOOM_CHANGE_CONTENT) != 0);
    CHECK(update->items[1].as.text->right_to_left && (update->items[1].flags & LOOM_IS_RIGHT_TO_LEFT) != 0);
    CHECK((update->items[0].flags & LOOM_IS_RIGHT_TO_LEFT) != 0 && at(&update->items[1], 141, 176, 18, 20));
    theme.right_to_left = false;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(!update->items[1].as.text->right_to_left && (update->items[0].flags & LOOM_IS_RIGHT_TO_LEFT) == 0);
    CHECK(loom_view_resize(view, -1, 400, 2) != LOOM_OK);
    CHECK(loom_view_resize(view, 300, 400, 0) != LOOM_OK);

    theme.colors = colors + 1;
    theme.color_count = 1;
    CHECK(loom_view_theme(view, &theme) != LOOM_OK);
    theme.colors = NULL;
    CHECK(loom_view_theme(view, &theme) != LOOM_OK);
    CHECK(loom_view_theme(view, NULL) != LOOM_OK);
    loom_view_free(view);

    theme.colors = colors;
    theme.color_count = 2;
    CHECK(compile_page(SCROLLING, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 100, 100, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    items = update->items;
    CHECK(update->item_count == 7 && items[1].kind == LOOM_ITEM_SCROLL);
    const LoomScroll* scroll = items[1].as.scroll;
    CHECK(scroll->min == 0 && scroll->max == 100 && scroll->ready_from == 0 && scroll->ready_to == 200);
    CHECK(scroll->bar_start == 3 && scroll->bar_end == 4);
    CHECK(items[3].sticky != NULL && items[3].sticky->scroll == items[1].id && items[3].sticky->limit == 150);
    CHECK(items[4].sticky == NULL);
    CHECK(items[3].lift == NULL && items[4].lift == NULL);
    const LoomEvent* event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_SCROLL && event->item == items[1].id);
    CHECK(event->to == 100 && event->duration == 0);
    CHECK(loom_view_next_event(view) == NULL);

    LoomId list = items[1].id;
    woken = 0;
    CHECK(loom_view_scrolled(view, 1750000000.0, list, 40, 40) == LOOM_OK && woken == 1);
    CHECK(loom_view_scrolled(view, 1750000000.0, list + 1000, 40, 40) != LOOM_OK);
    CHECK(loom_view_scrolled(view, 1750000000.0, list, NAN, 40) != LOOM_OK);
    LoomValue six;
    six.kind = LOOM_VALUE_INT;
    six.as.integer = 6;
    CHECK(loom_view_set(view, 1750000000.0, text("rows"), &six) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->items[1].as.scroll->max == 200 && loom_view_next_event(view) == NULL);
    loom_view_free(view);
    return 0;
}

static const char* const ROWS =
    "// converted\n"
    "component Page(chats: [int] = []) {\n"
    "    ScrollView {\n"
    "        List {\n"
    "            for c in chats key c { Text(\"r\").frame(height: 50) }\n"
    "        }\n"
    "    }\n"
    "}\n";

typedef struct Rows {
    int woken;
    int reads;
    uint64_t first, count;
    int64_t data[1001];
} Rows;

static void wake_rows(void* context) {
    ++((Rows*)context)->woken;
}

static void read_rows(void* context, uint64_t list, uint64_t first, uint64_t count, LoomAnswer* answer) {
    Rows* rows = (Rows*)context;
    LoomValue values[64];
    LoomValue result;
    result.kind = LOOM_VALUE_ITEMS;
    result.as.items.data = values;
    result.as.items.size = 0;
    ++rows->reads;
    rows->first = first;
    rows->count = count;
    if (list == 7) {
        for (uint64_t i = 0; i < count && i < 64 && first + i < 1001; ++i) {
            values[i].kind = LOOM_VALUE_INT;
            values[i].as.integer = rows->data[first + i];
            result.as.items.size = (size_t)i + 1;
        }
    }
    loom_answer(answer, &result);
}

int loom_abi_rows(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    Rows rows;
    memset(&rows, 0, sizeof rows);
    for (int i = 0; i < 1000; ++i) {
        rows.data[i] = i;
    }
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &rows;
    app.wake = wake_rows;
    app.measure_text = measure_text;
    app.read_rows = read_rows;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(ROWS, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    LoomValue chats;
    chats.kind = LOOM_VALUE_LONG_LIST;
    chats.as.long_list.id = 7;
    chats.as.long_list.size = 1000;
    CHECK(loom_view_set(view, 1750000000.0, text("chats"), &chats) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    size_t texts = 0;
    for (size_t i = 0; i < update->item_count; ++i) {
        texts += update->items[i].kind == LOOM_ITEM_TEXT;
    }
    CHECK(rows.reads > 0 && texts > 8 && texts < 64);
    CHECK(update->items[2].kind == LOOM_ITEM_TEXT && update->items[2].frame.y == 0 && update->items[2].frame.height == 50);
    CHECK(update->items[0].kind == LOOM_ITEM_SCROLL && update->items[0].as.scroll->max == 49600);
    uint64_t first = 99, count = 99;
    CHECK(loom_view_rows_held(view, 7, 0, &first, &count) && first == 0 && count > 8 && count < 64);
    uint64_t held = count;
    CHECK(loom_view_rows_held(view, 7, 3, &first, &count) && first == 3 && count == held - 3);
    CHECK(!loom_view_rows_held(view, 7, held, &first, &count) && first == 0 && count == 0);
    CHECK(!loom_view_rows_held(view, 8, 0, &first, &count));
    CHECK(loom_view_rows_held(view, 7, 0, NULL, NULL));

    memmove(&rows.data[1], &rows.data[0], 1000 * sizeof rows.data[0]);
    rows.data[0] = 5000;
    rows.reads = 0;
    LoomRowChange added = {0, 0, 1};
    CHECK(loom_view_rows_changed(view, 1750000000.0, 7, &added, 1) == LOOM_OK);
    CHECK(loom_view_rows_changed(view, 1750000000.0, 7, NULL, 0) == LOOM_OK);
    CHECK(loom_view_rows_changed(view, 1750000000.0, 8, &added, 1) != LOOM_OK);
    LoomRowChange outside = {1002, 0, 1};
    CHECK(loom_view_rows_changed(view, 1750000000.0, 7, &outside, 1) != LOOM_OK);
    LoomRowChange endless = {0, 0, (uint64_t)1 << 61};
    CHECK(loom_view_rows_changed(view, 1750000000.0, 7, &endless, 1) == LOOM_BAD_CALL);
    CHECK(loom_view_rows_held(view, 7, 0, &first, &count) && first == 1 && count == held);
    LoomValue too_long = chats;
    too_long.as.long_list.size = (uint64_t)1 << 61;
    CHECK(loom_view_set(view, 1750000000.0, text("chats"), &too_long) == LOOM_BAD_CALL);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(rows.reads == 1 && rows.first == 0 && rows.count == 1);
    size_t added_items = 0;
    for (size_t i = 0; i < update->change_count; ++i) {
        added_items += update->changes[i].what == LOOM_CHANGE_ADDED;
    }
    CHECK(added_items == 1 && update->removed_count == 0);
    CHECK(update->items[0].as.scroll->max == 49650);
    CHECK(loom_view_rows_held(view, 7, 0, &first, &count) && first == 0 && count > 8);
    held = count;
    LoomRowChange replaced = {2, 1, 1};
    CHECK(loom_view_rows_changed(view, 1750000000.0, 7, &replaced, 1) == LOOM_OK);
    CHECK(loom_view_rows_held(view, 7, 0, &first, &count) && first == 0 && count == 2);
    CHECK(loom_view_rows_held(view, 7, 2, &first, &count) && first == 3 && count == held - 3);
    rows.reads = 0;
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(rows.reads == 1 && rows.first == 2 && rows.count == 1);
    CHECK(loom_view_rows_held(view, 7, 0, &first, &count) && first == 0 && count == held);
    loom_view_free(view);
    return 0;
}

static const char* const KEYED =
    "// converted\n"
    "component Page(chats: [int] = []) {\n"
    "    public func show(key: int) { scroll.to(\"list\", row: key, .start, animated: false) }\n"
    "    ScrollView {\n"
    "        List {\n"
    "            for c in chats key c { Text(\"r\").frame(height: 50) }\n"
    "        }.id(\"list\")\n"
    "    }\n"
    "}\n";

typedef struct Finding {
    Rows rows;
    LoomRowPlace place;
    uint64_t row;
    int asked;
    uint64_t list;
    int64_t key;
} Finding;

static LoomRowPlace row_with_key(void* context, uint64_t list, const LoomValue* key, uint64_t* row) {
    Finding* finding = (Finding*)context;
    ++finding->asked;
    finding->list = list;
    finding->key = key->kind == LOOM_VALUE_INT ? key->as.integer : -1;
    if (finding->place == LOOM_ROW_FOUND) {
        *row = finding->row;
    }
    return finding->place;
}

static double found(LoomView* view, int64_t key) {
    const LoomUpdate* update = NULL;
    double to = -1;
    LoomValue argument;
    argument.kind = LOOM_VALUE_INT;
    argument.as.integer = key;
    if (loom_view_send(view, 1750000000.0, text("show"), &argument, 1) != LOOM_OK ||
        loom_view_update(view, 1750000000.0, 1750000000.0, &update) != LOOM_OK) {
        return -2;
    }
    for (const LoomEvent* event = loom_view_next_event(view); event != NULL; event = loom_view_next_event(view)) {
        if (event->kind == LOOM_EVENT_SCROLL) {
            to = event->to;
        }
    }
    return to;
}

int loom_abi_row_with_key(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    Finding finding;
    memset(&finding, 0, sizeof finding);
    for (int i = 0; i < 1000; ++i) {
        finding.rows.data[i] = 5000 + i;
    }
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &finding;
    app.wake = wake_rows;
    app.measure_text = measure_text;
    app.read_rows = read_rows;
    app.row_with_key = row_with_key;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(KEYED, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    LoomValue chats;
    chats.kind = LOOM_VALUE_LONG_LIST;
    chats.as.long_list.id = 7;
    chats.as.long_list.size = 1000;
    CHECK(loom_view_set(view, 1750000000.0, text("chats"), &chats) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);

    CHECK(found(view, 5002) == 100 && finding.asked == 0);
    finding.place = LOOM_ROW_NOWHERE;
    finding.rows.reads = 0;
    CHECK(found(view, 5700) == -1 && finding.asked == 1 && finding.rows.reads == 0);
    CHECK(finding.list == 7 && finding.key == 5700);
    finding.place = LOOM_ROW_FOUND;
    finding.row = 700;
    CHECK(found(view, 5700) == 35000 && finding.asked == 2);
    finding.row = 3;
    CHECK(found(view, 5040) == 2000);
    finding.row = UINT64_MAX;
    CHECK(found(view, 5020) == 1000);
    finding.place = LOOM_ROW_UNKNOWN;
    CHECK(found(view, 5060) == 3000);
    finding.place = 99;
    CHECK(found(view, 5030) == 1500);
    loom_view_free(view);
    return 0;
}

static const char* const POINTER =
    "// converted\n"
    "component Page {\n"
    "    event moved(from: int, before: int?)\n"
    "    event pinched(scale: number)\n"
    "    event pressed(name: string, modifiers: [string])\n"
    "    event swiped(action: string)\n"
    "    event tapped(x: number)\n"
    "    event toggled(on: bool)\n"
    "    state on = false\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        Rectangle().frame(width: 100, height: 40).id(\"button\").cursor(.hand).tooltip(\"Tap\")\n"
    "            .onTap { e => emit tapped(e.x) }.onPinch { e => emit pinched(e.scale - 1) }\n"
    "        Toggle($on).id(\"toggle\").onChange { emit toggled(on) }\n"
    "        HStack(spacing: 8) { Text(\"r\") }.id(\"row\")\n"
    "            .reveal(trailing: [RevealAction(id: \"archive\", title: \"Archive\")])\n"
    "            .onReveal { action => emit swiped(action) }\n"
    "        for r in range(2) key r { Rectangle().frame(width: 100, height: 40).id(\"moves-\\(r)\") }\n"
    "            .onMove { e => emit moved(e.key, e.before) }\n"
    "    }.justify(.center)\n"
    "        .onKey(\"Down\") { emit pressed(\"down\", []) }\n"
    "        .onKey(\"Shift+Down\") { emit pressed(\"down\", [\"shift\"]) }\n"
    "        .onKey(\"Shift+Up\", when: !on) { emit pressed(\"up\", [\"shift\"]) }\n"
    "}\n";

int loom_abi_pointer(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(POINTER, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    LoomId button = loom_view_find(view, text("button"));
    CHECK(button != 0 && loom_view_find(view, text("nothing")) == 0);
    LoomPoint corners[4];
    CHECK(loom_view_corners(view, 1750000000.0, button, corners));
    CHECK(corners[2].x - corners[0].x == 100 && corners[2].y - corners[0].y == 40);
    CHECK(!loom_view_corners(view, 1750000000.0, button + 1000, corners));
    LoomPoint middle = {(corners[0].x + corners[2].x) / 2, (corners[0].y + corners[2].y) / 2};
    CHECK(loom_view_at(view, 1750000000.0, middle) == button);
    LoomPoint outside = {corners[2].x + 5, corners[2].y + 5};
    CHECK(loom_view_at(view, 1750000000.0, outside) != button);

    LoomPointer pointer;
    memset(&pointer, 0, sizeof pointer);
    pointer.action = LOOM_POINTER_MOVE;
    pointer.position = middle;
    pointer.time = 1750000000.0;
    LoomPointerResult result;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK && result.item == button && result.cursor == LOOM_CURSOR_HAND);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->cursor == LOOM_CURSOR_HAND && update->tooltip_item == button && same(update->tooltip, "Tap"));
    pointer.action = LOOM_POINTER_DOWN;
    pointer.clicks = 1;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK && (result.flags & LOOM_POINTER_USED));
    pointer.action = LOOM_POINTER_UP;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK && (result.flags & LOOM_POINTER_USED));
    const LoomEvent* event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_NAMED && same(event->name, "tapped"));
    CHECK(event->argument_count == 1 && event->arguments[0].kind == LOOM_VALUE_INT && event->arguments[0].as.integer == 50);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    pointer.action = LOOM_POINTER_MAGNIFY;
    pointer.phase = LOOM_PHASE_BEGAN;
    pointer.amount = 0.25;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK && (result.flags & LOOM_POINTER_USED));
    event = loom_view_next_event(view);
    CHECK(event != NULL && same(event->name, "pinched") && event->arguments[0].as.number == 0.25);
    pointer.phase = LOOM_PHASE_ENDED;
    pointer.amount = 0;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && same(event->name, "pinched") && loom_view_next_event(view) == NULL);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    pointer.phase = LOOM_PHASE_NONE;
    pointer.action = LOOM_POINTER_LEAVE;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK && result.item == 0);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->cursor == LOOM_CURSOR_ARROW && update->tooltip_item == 0 && update->tooltip.size == 0);

    CHECK(!update->keeps_pointer && update->kept_pointer == 0);

    LoomId moves = loom_view_find(view, text("moves-0"));
    CHECK(moves != 0 && loom_view_corners(view, 1750000000.0, moves, corners));
    LoomPointer finger;
    memset(&finger, 0, sizeof finger);
    finger.action = LOOM_POINTER_DOWN;
    finger.kind = LOOM_POINTER_TOUCH;
    finger.id = 0x80000007u;
    finger.position.x = (corners[0].x + corners[2].x) / 2;
    finger.position.y = (corners[0].y + corners[2].y) / 2;
    finger.time = 1750000000.0;
    CHECK(loom_view_pointer(view, &finger, &result) == LOOM_OK && !(result.flags & LOOM_POINTER_KEEPS));
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(!update->keeps_pointer && update->next > 1750000000.0 && update->next < 1750000001.0);
    CHECK(loom_view_update(view, 1750000001.0, 1750000001.0, &update) == LOOM_OK);
    CHECK(update->keeps_pointer && update->kept_pointer == 0x80000007u);
    CHECK(update->focused == 0 && update->tooltip_item == 0 && update->tooltip.size == 0);
    finger.action = LOOM_POINTER_UP;
    finger.time = 1750000001.0;
    CHECK(loom_view_pointer(view, &finger, &result) == LOOM_OK && (result.flags & LOOM_POINTER_USED));
    CHECK(loom_view_update(view, 1750000002.0, 1750000002.0, &update) == LOOM_OK);
    CHECK(!update->keeps_pointer && update->kept_pointer == 0);

    LoomId row = loom_view_find(view, text("row"));
    const LoomItem* found = NULL;
    for (size_t i = 0; i < update->item_count; ++i) {
        if (update->items[i].id == row) {
            found = &update->items[i];
        }
    }
    CHECK(found != NULL && found->swipe != NULL && found->swipe->leading_count == 0);
    CHECK(found->swipe->trailing_count == 1 && same(found->swipe->trailing[0].id, "archive"));
    CHECK(same(found->swipe->trailing[0].title, "Archive") && found->swipe->surface_radius == 14);
    LoomValue chosen;
    chosen.kind = LOOM_VALUE_STRING;
    chosen.as.string = text("archive");
    CHECK(loom_view_changed(view, 1750000000.0, row, &chosen, true) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && same(event->name, "swiped") && same(event->arguments[0].as.string, "archive"));
    chosen.as.string = text("delete");
    CHECK(loom_view_changed(view, 1750000000.0, row, &chosen, true) != LOOM_OK);
    LoomId toggle = loom_view_find(view, text("toggle"));
    LoomValue on = boolean(true);
    woken = 0;
    CHECK(loom_view_changed(view, 1750000000.0, toggle, &on, true) == LOOM_OK && woken == 1);
    event = loom_view_next_event(view);
    CHECK(event != NULL && same(event->name, "toggled") && event->arguments[0].as.boolean);
    CHECK(loom_view_changed(view, 1750000000.0, toggle, &chosen, true) != LOOM_OK);
    CHECK(loom_view_changed(view, 1750000000.0, button, &on, true) != LOOM_OK);
    CHECK(loom_view_changed(view, 1750000000.0, toggle, NULL, true) != LOOM_OK);

    pointer.position.x = NAN;
    CHECK(loom_view_pointer(view, &pointer, &result) != LOOM_OK);
    pointer.position.x = 0;
    pointer.action = 99;
    CHECK(loom_view_pointer(view, &pointer, &result) != LOOM_OK);
    CHECK(loom_view_pointer(view, NULL, &result) != LOOM_OK);
    CHECK(loom_view_pointer(view, &pointer, NULL) != LOOM_OK);

    LoomKey key;
    memset(&key, 0, sizeof key);
    key.name = text("down");
    key.modifiers = LOOM_SHIFT;
    key.down = true;
    key.time = 1750000000.0;
    LoomKeyResult used = LOOM_KEY_UNUSED;
    CHECK(loom_view_key(view, &key, &used) == LOOM_OK && used == LOOM_KEY_USED);
    event = loom_view_next_event(view);
    CHECK(event != NULL && same(event->name, "pressed") && same(event->arguments[0].as.string, "down"));
    CHECK(event->arguments[1].as.items.size == 1 && same(event->arguments[1].as.items.data[0].as.string, "shift"));
    key.name = text("up");
    CHECK(loom_view_key(view, &key, &used) == LOOM_OK && used == LOOM_KEY_UNUSED);
    CHECK(loom_view_next_event(view) == NULL);
    CHECK(loom_view_key(view, NULL, &used) == LOOM_BAD_CALL && loom_view_key(view, &key, NULL) == LOOM_BAD_CALL);
    key.name = text("backspace");
    CHECK(loom_view_key(view, &key, &used) == LOOM_BAD_CALL);
    key.name = text("up");
    key.time = NAN;
    CHECK(loom_view_key(view, &key, &used) == LOOM_BAD_CALL);

    key.time = 1750000000.0;
    key.modifiers = 0;
    LoomId first = 0, last = 0, focused = 0;
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    woken = 0;
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_LAST, 0, 0, &last) == LOOM_OK && last != 0 && woken == 1);
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_FIRST, 0, 0, &first) == LOOM_OK && first != last);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->focused == first && update->focused_part == LOOM_NO_INDEX);
    for (size_t i = 0; i < update->item_count; ++i) {
        CHECK(((update->items[i].flags & LOOM_IS_FOCUSED) != 0) == (update->items[i].id == first));
    }
    key.name = text("tab");
    key.modifiers = LOOM_SHIFT;
    CHECK(loom_view_key(view, &key, &used) == LOOM_OK && used == LOOM_KEY_LEAVES_BACK);
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_ITEM, last, LOOM_NO_INDEX, &focused) == LOOM_OK);
    CHECK(focused == last);
    key.modifiers = 0;
    CHECK(loom_view_key(view, &key, &used) == LOOM_OK && used == LOOM_KEY_LEAVES_FORWARD);
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_ITEM, 1234567, 0, &focused) == LOOM_OK && focused == 0);
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_PRESSED, 0, 0, &focused) == LOOM_OK && focused == 0);
    CHECK(loom_view_focus(view, 1750000000.0, LOOM_FOCUS_NONE, 0, 0, NULL) == LOOM_OK);
    CHECK(loom_view_focus(view, 1750000000.0, 99, 0, 0, &focused) == LOOM_BAD_CALL);
    CHECK(loom_view_focus(view, NAN, LOOM_FOCUS_NONE, 0, 0, &focused) == LOOM_BAD_CALL);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK && update->focused == 0);
    loom_view_free(view);
    return 0;
}

static const char* const MOTION =
    "// converted\n"
    "component Page {\n"
    "    state tall = false\n"
    "    state shown = true\n"
    "    public func grow() { withAnimation(.easeOut(0.4)) { tall = !tall } }\n"
    "    public func hide() { withAnimation(.easeOut(0.3)) { shown = false } }\n"
    "    VStack(alignment: .center) {\n"
    "        Rectangle().frame(width: 100, height: tall ? 100 : 20).id(\"top\")\n"
    "        Rectangle().frame(width: 100, height: 20).id(\"below\")\n"
    "        if shown {\n"
    "            Rectangle().frame(width: 100, height: 20).transition(.scale(from: 0.2) + .fade).id(\"card\")\n"
    "        }\n"
    "    }.justify(.center)\n"
    "}\n";

static const LoomItem* item_of(const LoomUpdate* update, LoomId id, size_t* index) {
    for (size_t i = 0; i < update->item_count; ++i) {
        if (update->items[i].id == id) {
            *index = i;
            return &update->items[i];
        }
    }
    return NULL;
}

int loom_abi_motion(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    size_t index = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(MOTION, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1.0, 1.0, &update) == LOOM_OK);
    LoomId below = loom_view_find(view, text("below"));
    LoomId card = loom_view_find(view, text("card"));
    const LoomItem* found = item_of(update, below, &index);
    CHECK(found != NULL && found->animation_count == 0 && update->moving_until < 1.0);
    double y = found->frame.y;
    LoomPoint before[4];
    CHECK(loom_view_corners(view, 1.0, below, before));

    CHECK(loom_view_send(view, 1.0, text("grow"), NULL, 0) == LOOM_OK);
    CHECK(loom_view_update(view, 2.0, 2.0, &update) == LOOM_OK);
    CHECK(fabs(update->moving_until - 2.4) < 1e-9);
    found = item_of(update, below, &index);
    CHECK(found != NULL && found->animation_count == 1);
    int changed = 0;
    for (size_t i = 0; i < update->change_count; ++i) {
        if (update->changes[i].index == index) {
            changed = update->changes[i].what == (LOOM_CHANGE_FRAME | LOOM_CHANGE_ANIMATIONS);
        }
    }
    CHECK(changed);
    const LoomAnimation* animation = &found->animations[0];
    CHECK(animation->id != 0 && animation->property == LOOM_PROPERTY_FRAME && animation->times == 1);
    CHECK(animation->start == 2.0 && animation->duration == 0.4 && !animation->reverses);
    CHECK(animation->key_count == 2 && animation->keys[0].at == 0 && animation->keys[1].at == 1);
    CHECK(animation->keys[0].value[1] == y - found->frame.y && animation->keys[0].value[1] != 0);
    CHECK(animation->keys[1].value[0] == 0 && animation->keys[1].value[1] == 0);
    CHECK(animation->keys[0].curve.kind == LOOM_CURVE_BEZIER);
    double moved = -animation->keys[0].value[1];
    CHECK(fabs(loom_curve_at(&animation->keys[0].curve, 0.5) - 0.5) > 0.05);
    LoomPoint corners[4];
    CHECK(loom_view_corners(view, 2.0, below, corners));
    CHECK(corners[0].x == before[0].x && corners[0].y == before[0].y);
    LoomPoint inside = {before[0].x + 1, before[0].y + 1};
    CHECK(loom_view_at(view, 2.0, inside) == below);
    CHECK(loom_view_corners(view, 2.2, below, corners));
    CHECK(corners[0].y > before[0].y && corners[0].y < before[0].y + moved);
    CHECK(loom_view_corners(view, 9.0, below, corners) && corners[0].y == before[0].y + moved);

    CHECK(loom_view_send(view, 2.0, text("hide"), NULL, 0) == LOOM_OK);
    CHECK(loom_view_update(view, 3.0, 3.0, &update) == LOOM_OK);
    found = item_of(update, card, &index);
    CHECK(found != NULL && (found->flags & LOOM_IS_LEAVING) && update->removed_count == 0);
    CHECK(found->animation_count == 2);
    for (size_t i = 0; i < 2; ++i) {
        const LoomAnimation* leaving = &found->animations[i];
        CHECK(leaving->property == LOOM_PROPERTY_FADE || leaving->property == LOOM_PROPERTY_GROW);
        CHECK(leaving->start == 3.0 && leaving->key_count == 2 && leaving->keys[0].value[0] == 1);
    }
    CHECK(update->next > 3.0 && update->next <= 3.3 + 1e-9);
    CHECK(loom_view_update(view, 3.5, 3.5, &update) == LOOM_OK);
    CHECK(item_of(update, card, &index) == NULL && update->removed_count == 1 && update->removed[0] == card);
    CHECK(update->moving_until < 3.5);

    theme.less_motion = true;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_update(view, 4.0, 4.0, &update) == LOOM_OK);
    CHECK(update->moving_until < 4.0);
    loom_view_free(view);
    return 0;
}

static const char* const SPOKEN =
    "// converted\n"
    "component Page($on: bool, shown: bool = true) {\n"
    "    state level = 0.5\n"
    "    state did = -1\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        Text { Span(\"See \"); Span(\"this\").link(\"a.b\") }.accessibility(hint: \"\\(did)\")\n"
    "        Toggle($on).accessibility(\"Sounds\")\n"
    "        Slider($level).accessibility(\"Volume\")\n"
    "        if shown { Button(\"Pin\").onTap { }.onAccessibilityAction([\"Up\", \"Down\"]) { i => did = i } }\n"
    "        List { for i in range(3) key i { Text(\"Row \\(i)\") } }\n"
    "    }.justify(.center)\n"
    "}\n";

static bool says(LoomString said, const char* words) {
    return said.size == strlen(words) && memcmp(said.data, words, said.size) == 0;
}

int loom_abi_spoken(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(SPOKEN, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    LoomValue off = boolean(false);
    CHECK(loom_view_set(view, 1.0, text("on"), &off) == LOOM_OK);
    CHECK(loom_view_update(view, 1.0, 1.0, &update) == LOOM_OK);
    CHECK(update->spoken_count == 0 && update->spoken_change_count == 0);

    theme.screen_reader = true;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_update(view, 2.0, 2.0, &update) == LOOM_OK);
    CHECK(update->spoken_count == 9 && update->spoken_change_count == 10);
    const LoomSpoken* all = update->spoken;
    CHECK(all[0].role == LOOM_ROLE_TEXT && says(all[0].label, "See this") && all[0].part == LOOM_NO_INDEX);
    CHECK(all[0].parent == LOOM_NO_INDEX && all[0].end == 2);
    CHECK(all[1].role == LOOM_ROLE_LINK && says(all[1].label, "this") && all[1].part == 1 && all[1].parent == 0);
    CHECK(all[1].item == all[0].item && (all[1].flags & LOOM_SPOKEN_FOCUSABLE));
    CHECK(all[2].role == LOOM_ROLE_SWITCH && says(all[2].label, "Sounds"));
    CHECK(all[2].flags == (LOOM_SPOKEN_PRESS | LOOM_SPOKEN_TOGGLE | LOOM_SPOKEN_FOCUSABLE));
    CHECK(all[3].role == LOOM_ROLE_SLIDER && (all[3].flags & LOOM_SPOKEN_HAS_VALUE));
    CHECK(all[3].value == 0.5 && all[3].min == 0 && all[3].max == 1 && fabs(all[3].step - 0.05) < 1e-9);
    CHECK(all[4].role == LOOM_ROLE_BUTTON && all[4].action_count == 2);
    CHECK(says(all[4].actions[0], "Up") && says(all[4].actions[1], "Down"));
    CHECK(all[5].role == LOOM_ROLE_LIST && all[5].end == 9 && all[5].action_count == 0);
    CHECK(all[7].role == LOOM_ROLE_ROW && all[7].parent == 5 && all[7].place == 2 && all[7].places == 3);
    CHECK(update->spoken_changes[0].what == LOOM_SPOKEN_CHANGE_ADDED);
    CHECK(update->spoken_changes[9].index == LOOM_NO_INDEX);

    LoomSpokenGone pin = {all[4].item, all[4].part};
    LoomSpokenGone link = {all[1].item, all[1].part};
    LoomSpokenGone sounds = {all[2].item, all[2].part};
    woken = 0;
    CHECK(loom_view_do(view, 2.5, pin.item, pin.part, LOOM_DO_OTHER, 1) == LOOM_OK);
    CHECK(woken == 1);
    CHECK(loom_view_do(view, 2.5, sounds.item, sounds.part, LOOM_DO_PRESS, 0) == LOOM_OK);
    CHECK(loom_view_do(view, 2.5, link.item, link.part, LOOM_DO_PRESS, 0) == LOOM_OK);
    CHECK(loom_view_do(view, 2.5, pin.item, pin.part, LOOM_DO_SHOW, 0) == LOOM_OK);
    const LoomEvent* event = loom_view_next_event(view);
    CHECK(event && event->kind == LOOM_EVENT_NAMED && says(event->name, "link"));
    CHECK(says(event->arguments[0].as.string, "a.b") && loom_view_next_event(view) == NULL);
    CHECK(loom_view_update(view, 2.5, 2.5, &update) == LOOM_OK);
    CHECK((update->spoken[2].flags & LOOM_SPOKEN_ON) && update->spoken[3].value == 0.5);
    CHECK(says(update->spoken[0].help, "1"));
    CHECK(loom_view_do(view, 2.5, sounds.item, sounds.part, LOOM_DO_PRESS, 0) == LOOM_OK);
    CHECK(loom_view_update(view, 2.6, 2.6, &update) == LOOM_OK);
    CHECK(!(update->spoken[2].flags & LOOM_SPOKEN_ON));
    CHECK(loom_view_do(view, 2.6, 12345, LOOM_NO_INDEX, LOOM_DO_PRESS, 0) == LOOM_OK);
    CHECK(loom_view_do(view, 2.6, pin.item, pin.part, LOOM_DO_OTHER, 9) == LOOM_OK);
    CHECK(loom_view_do(view, 2.6, pin.item, pin.part, 4, 0) == LOOM_BAD_CALL);
    CHECK(loom_view_do(view, NAN, pin.item, pin.part, LOOM_DO_PRESS, 0) == LOOM_BAD_CALL);
    LoomValue yes;
    yes.kind = LOOM_VALUE_BOOL;
    yes.as.boolean = true;
    LoomValue no = yes;
    no.as.boolean = false;
    CHECK(loom_view_set(view, 3.0, text("on"), &yes) == LOOM_OK);
    CHECK(loom_view_set(view, 3.0, text("shown"), &no) == LOOM_OK);
    CHECK(loom_view_update(view, 3.0, 3.0, &update) == LOOM_OK);
    CHECK(update->spoken_count == 8 && update->spoken_change_count == 2 && update->spoken_removed_count == 1);
    CHECK(update->spoken_changes[0].index == 2 && update->spoken_changes[0].what == LOOM_SPOKEN_CHANGE_STATE);
    CHECK(update->spoken_changes[0].flags == LOOM_SPOKEN_ON && (update->spoken[2].flags & LOOM_SPOKEN_ON));
    CHECK(update->spoken_changes[1].index == LOOM_NO_INDEX);
    CHECK(update->spoken_changes[1].what == LOOM_SPOKEN_CHANGE_CHILDREN);
    CHECK(update->spoken_removed[0].item == pin.item && update->spoken_removed[0].part == pin.part);
    CHECK(loom_view_do(view, 3.5, pin.item, pin.part, LOOM_DO_PRESS, 0) == LOOM_OK);
    CHECK(loom_view_update(view, 4.0, 4.0, &update) == LOOM_OK);
    CHECK(update->spoken_count == 8 && update->spoken_change_count == 0 && update->spoken_removed_count == 0);
    loom_view_free(view);
    return 0;
}

static const char* const GLIDING =
    "// converted\n"
    "component Page {\n"
    "    state rows = range(40)\n"
    "    ScrollView {\n"
    "        VStack(alignment: .center) {\n"
    "            for r in rows key r { Text(\"r\").frame(width: 200, height: 40) }\n"
    "                .onMove { e =>\n"
    "                    rows.move(\n"
    "                        from: rows.findIndex(item => item == e.key),\n"
    "                        before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)\n"
    "                    )\n"
    "                }\n"
    "        }\n"
    "    }\n"
    "}\n";

static const LoomEvent* glide_of(LoomView* view) {
    const LoomEvent* event = NULL;
    while ((event = loom_view_next_event(view)) != NULL && event->kind != LOOM_EVENT_GLIDE) {
    }
    return event;
}

int loom_abi_glide(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;
    LoomNamedColor colors[1] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 1;

    CHECK(compile_page(GLIDING, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count > 1 && update->items[0].kind == LOOM_ITEM_SCROLL);
    LoomId list = update->items[0].id;
    LoomPointer pointer;
    memset(&pointer, 0, sizeof pointer);
    pointer.kind = LOOM_POINTER_MOUSE;
    pointer.button = LOOM_BUTTON_LEFT;
    pointer.clicks = 1;
    pointer.position.x = 20;
    pointer.position.y = 60;
    pointer.time = 1750000000.0;
    LoomPointerResult result;
    pointer.action = LOOM_POINTER_DOWN;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    pointer.action = LOOM_POINTER_MOVE;
    pointer.position.y = 75;
    pointer.time = 1750000000.1;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    int lifted = 0;
    for (size_t i = 0; i < update->item_count; ++i) {
        lifted += update->items[i].lift != NULL;
    }
    CHECK(lifted == 1);
    CHECK(glide_of(view) == NULL);
    pointer.position.y = 400 - 32;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    const LoomEvent* event = glide_of(view);
    CHECK(event != NULL && event->item == list && event->to == 375 && event->duration == 0 && event->until == 1200);
    pointer.action = LOOM_POINTER_UP;
    CHECK(loom_view_pointer(view, &pointer, &result) == LOOM_OK);
    event = glide_of(view);
    CHECK(event != NULL && event->item == list && event->to == 0);
    for (int landed = 0; landed < 2; ++landed) {
        double now = 1750000000.0 + landed;
        CHECK(loom_view_update(view, now, now, &update) == LOOM_OK);
        int landing = 0;
        for (size_t i = 0; i < update->item_count; ++i) {
            CHECK(update->items[i].lift == NULL);
            landing += (update->items[i].flags & LOOM_IS_LANDING) != 0;
        }
        CHECK(landing == 1 - landed);
    }
    loom_view_free(view);
    return 0;
}

static const char* const MATERIALS =
    "// converted\n"
    "extern color header, text\n"
    "component Page {\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        Rectangle().frame(width: 20, height: 20).background(.header)\n"
    "        Rectangle().frame(width: 20, height: 20).background(.text)\n"
    "    }.justify(.center)\n"
    "}\n";

int loom_abi_materials(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;
    app.measure_text = measure_text;
    LoomNamedColor colors[2] = {{{"text", 4}, 0xff111111u, NULL, {"", 0}}, {{"header", 6}, 0xff202020u, NULL, {"acrylic", 7}}};
    LoomTheme theme;
    memset(&theme, 0, sizeof theme);
    theme.colors = colors;
    theme.color_count = 2;

    CHECK(compile_page(MATERIALS, "", &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1.0, 1.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3);
    const LoomStyle* header = update->items[1].style;
    const LoomStyle* plain = update->items[2].style;
    CHECK(header->background == 0xff202020u && same(header->material, "acrylic"));
    CHECK(plain->background == 0xff111111u && plain->material.size == 0);

    colors[1].material = text("");
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_update(view, 2.0, 2.0, &update) == LOOM_OK);
    CHECK(update->change_count == 1 && update->changes[0].index == 1 && update->changes[0].what == LOOM_CHANGE_STYLE);
    CHECK(update->items[1].style->background == 0xff202020u && update->items[1].style->material.size == 0);
    loom_view_free(view);
    return 0;
}
