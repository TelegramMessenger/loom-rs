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
    "title \"Drawing\"\n"
    "state dark = false\n"
    "VStack {\n"
    "    Text(\"hi\").foreground(dark ? .accent : .text).font(.headline)\n"
    "    Circle().frame(width: 20, height: 20).fill(\"#ff0000\")\n"
    "    if dark { Text(\"more\") }\n"
    "}\n";

static const char* const SCROLLING =
    "title \"Scrolling\"\n"
    "state rows = 4\n"
    "state y = 0\n"
    "VStack {\n"
    "    ScrollView(anchor: .bottom, offset: $y) {\n"
    "        VStack(spacing: 0) {\n"
    "            for i in range(rows) key i { Text(\"r\").frame(height: 50).sticky(i == 0) }\n"
    "        }\n"
    "    }.scrollerInsets(top: 3, bottom: 4).frame(height: 100)\n"
    "}\n";

static LoomString text(const char* s) {
    LoomString t = {s, strlen(s)};
    return t;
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

    LoomNamedColor colors[2] = {{{"text", 4}, 0xff111111u}, {{"accent", 6}, 0xff2080f0u}};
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

    CHECK(loom_page_compile(text(PAGE), text(""), &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 200, 400, 2) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);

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
    CHECK(loom_view_set(view, text("dark"), &on) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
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
    CHECK(loom_view_set(view, text("dark"), &off) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->removed_count == 1 && update->removed[0] == more);
    CHECK(at(&update->items[1], 91, 176, 18, 20) && at(&update->items[2], 90, 204, 20, 20));

    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->change_count == 0 && update->removed_count == 0);

    colors[0].color = 0xff222222u;
    woken = 0;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK && woken == 1);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->change_count == 1 && update->changes[0].index == 1 && update->changes[0].what == LOOM_CHANGE_CONTENT);
    CHECK(update->items[1].as.text->runs[0].color == 0xff222222u);

    woken = 0;
    CHECK(loom_view_resize(view, 300, 400, 2) == LOOM_OK && woken == 1);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->change_count == 3);
    for (size_t i = 0; i < 3; ++i) {
        CHECK(update->changes[i].index == i && update->changes[i].what == LOOM_CHANGE_FRAME);
    }
    CHECK(at(&update->items[0], 0, 0, 300, 400) && at(&update->items[1], 141, 176, 18, 20));
    CHECK(loom_view_resize(view, 300, 400, 2) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK && update->change_count == 0);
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
    CHECK(loom_page_compile(text(SCROLLING), text(""), &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app, &view) == LOOM_OK);
    loom_page_free(page);
    CHECK(loom_view_theme(view, &theme) == LOOM_OK);
    CHECK(loom_view_resize(view, 100, 100, 1) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    items = update->items;
    CHECK(update->item_count == 7 && items[1].kind == LOOM_ITEM_SCROLL);
    const LoomScroll* scroll = items[1].as.scroll;
    CHECK(scroll->min == 0 && scroll->max == 100 && scroll->ready_from == 0 && scroll->ready_to == 200);
    CHECK(scroll->bar_start == 3 && scroll->bar_end == 4);
    CHECK(items[3].sticky != NULL && items[3].sticky->scroll == items[1].id && items[3].sticky->limit == 150);
    CHECK(items[4].sticky == NULL);
    const LoomEvent* event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_SCROLL && event->item == items[1].id);
    CHECK(event->to == 100 && event->duration == 0);
    CHECK(loom_view_next_event(view) == NULL);

    LoomId list = items[1].id;
    woken = 0;
    CHECK(loom_view_scrolled(view, list, 40, 40) == LOOM_OK && woken == 1);
    CHECK(loom_view_scrolled(view, list + 1000, 40, 40) != LOOM_OK);
    CHECK(loom_view_scrolled(view, list, NAN, 40) != LOOM_OK);
    LoomValue six;
    six.kind = LOOM_VALUE_INT;
    six.as.integer = 6;
    CHECK(loom_view_set(view, text("rows"), &six) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->items[1].as.scroll->max == 200 && loom_view_next_event(view) == NULL);
    loom_view_free(view);
    return 0;
}
