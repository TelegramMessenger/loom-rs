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

int loom_abi_drawing(void) {
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    int woken = 0;
    LoomApp app;
    memset(&app, 0, sizeof app);
    app.context = &woken;
    app.wake = wake;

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
    uint64_t layout = hi->layout;

    LoomValue on = boolean(true);
    CHECK(loom_view_set(view, text("dark"), &on) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    items = update->items;
    CHECK(update->item_count == 4 && update->change_count == 3 && update->removed_count == 0);
    CHECK(update->changes[0].index == 0 && update->changes[0].what == LOOM_CHANGE_CHILDREN);
    CHECK(update->changes[1].index == 1 && update->changes[1].what == LOOM_CHANGE_CONTENT);
    CHECK(update->changes[2].index == 3 && update->changes[2].what == LOOM_CHANGE_ADDED);
    CHECK(items[1].as.text->runs[0].color == 0xff2080f0u && items[1].as.text->layout == layout);
    CHECK(items[3].kind == LOOM_ITEM_TEXT && same(items[3].as.text->runs[0].text, "more"));
    uint64_t more = items[3].id;

    LoomValue off = boolean(false);
    CHECK(loom_view_set(view, text("dark"), &off) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->removed_count == 1 && update->removed[0] == more);

    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->item_count == 3 && update->change_count == 0 && update->removed_count == 0);

    colors[0].color = 0xff222222u;
    woken = 0;
    CHECK(loom_view_theme(view, &theme) == LOOM_OK && woken == 1);
    CHECK(loom_view_update(view, 1750000000.0, &update) == LOOM_OK);
    CHECK(update->change_count == 1 && update->changes[0].index == 1 && update->changes[0].what == LOOM_CHANGE_CONTENT);
    CHECK(update->items[1].as.text->runs[0].color == 0xff222222u);

    theme.colors = colors + 1;
    theme.color_count = 1;
    CHECK(loom_view_theme(view, &theme) != LOOM_OK);
    theme.colors = NULL;
    CHECK(loom_view_theme(view, &theme) != LOOM_OK);
    CHECK(loom_view_theme(view, NULL) != LOOM_OK);

    loom_view_free(view);
    return 0;
}
