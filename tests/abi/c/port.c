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

static size_t deepest(const LoomPortFrame* port) {
    size_t most = 0;
    for (size_t i = 0; i < port->place_count; ++i) {
        size_t depth = 1;
        for (uint32_t up = port->places[i].parent; up != LOOM_NO_INDEX; up = port->places[up].parent) {
            ++depth;
        }
        most = depth > most ? depth : most;
    }
    return most;
}

int loom_abi_places(void) {
    LoomItem group = {.id = 7, .kind = LOOM_ITEM_GROUP};
    LoomItem text = {.id = 8, .kind = LOOM_ITEM_TEXT};
    LoomPlace before[] = {{LOOM_NO_INDEX, 2, &group}, {0, 2, &text}};
    LoomPlace after[] = {{LOOM_NO_INDEX, 3, &group}, {0, 3, &group}, {1, 3, &text}};
    LoomPortFrame first = {.port = 1, .state = LOOM_PORT_READY, .places = before, .place_count = 2};
    LoomPortFrame second = {.port = 1, .state = LOOM_PORT_READY, .places = after, .place_count = 3};
    CHECK(deepest(&first) == 2);
    CHECK(deepest(&second) == 3);
    CHECK(first.places[1].item == second.places[2].item);
    return 0;
}

static LoomString text(const char* s) {
    LoomString string = {s, strlen(s)};
    return string;
}

static void wake(void* context, LoomRoot root) {
    *(LoomRoot*)context = root;
}

static void measure_text(void* context, const LoomText* what, LoomTextSize* size) {
    (void)context;
    size->width = 10.0 * what->text_scale * (double)what->runs[0].text.size;
    size->height = 20.0 * what->text_scale;
    size->baseline = size->last_baseline = 15.0;
    size->lines = 1;
    size->line_end = size->width;
}

static const LoomText* words(const LoomPortFrame* port) {
    for (size_t i = 0; i < port->place_count; ++i) {
        if (port->places[i].item->kind == LOOM_ITEM_TEXT) {
            return port->places[i].item->as.text;
        }
    }
    return NULL;
}

int loom_abi_context(void) {
    LoomApp app = {0};
    LoomContext* context = (LoomContext*)&context;
    CHECK(loom_context_create(LOOM_INTERFACE + 1, &app, &context) == LOOM_BAD_CALL);
    CHECK(context == NULL);
    LoomString other = loom_error();
    CHECK(other.size > 0);
    CHECK(loom_context_create(LOOM_INTERFACE, &app, &context) == LOOM_OK);
    CHECK(context != NULL);
    CHECK(loom_context_next_event(context) == NULL);
    CHECK(loom_context_free(context) == LOOM_OK);
    CHECK(loom_context_next_event(NULL) == NULL);
    CHECK(loom_frame_sample(NULL, 0.0, NULL, 0) == 0);
    loom_frame_free(NULL);
    return 0;
}

static const char* const COUNTING =
    "// converted\n"
    "component Page {\n"
    "    event added(n: int)\n"
    "    state n = 1\n"
    "    public func add() { n += 1; emit added(n) }\n"
    "    Text(\"n \\(n)\")\n"
    "}\n";

int loom_abi_port(void) {
    LoomRoot woken = 0;
    LoomApp app = {.context = &woken, .wake = wake, .measure_text = measure_text};
    LoomNamedColor color = {.name = text("text"), .color = 0xff000000};
    LoomEnvironment environment = {.colors = &color, .color_count = 1};
    LoomRootSettings settings = {.scale = 1.0, .active = true, .largest = {400.0, 300.0}};
    LoomCompile compile = {.source = text(COUNTING)};
    LoomPage* page = NULL;
    LoomContext* context = NULL;
    LoomRoot root = 0;
    LoomPort port = 0;
    const LoomUpdate* update = NULL;
    CHECK(loom_page_compile(&compile, &page) == LOOM_OK);
    CHECK(loom_context_create(LOOM_INTERFACE, &app, &context) == LOOM_OK);
    CHECK(loom_context_environment(context, &environment) == LOOM_OK);
    CHECK(loom_root_create(context, &settings, &root) == LOOM_OK);
    CHECK(loom_port_create(context, root, page, 5, &port) == LOOM_OK);
    CHECK(loom_port_resize(context, port, 100.0, 50.0) == LOOM_OK);
    CHECK(woken == root);
    CHECK(loom_root_update(context, root, 1.0, 1.0, &update) == LOOM_OK);
    const LoomFrame* first = update->frame;
    CHECK(update->port_count == 1 && update->ports[0].port == port);
    CHECK(first->port_count == 1 && first->ports[0].state == LOOM_PORT_READY);
    CHECK(deepest(&first->ports[0]) >= 1);

    CHECK(loom_port_send(context, port, 2.0, text("add"), NULL, 0) == LOOM_OK);
    const LoomEvent* event = loom_context_next_event(context);
    CHECK(event != NULL && event->port == port && event->tag == 5 && event->root == root);
    CHECK(event->argument_count == 1 && event->arguments[0].as.integer == 2);
    loom_event_free(context, event);
    CHECK(loom_root_update(context, root, 2.0, 2.0, &update) == LOOM_OK);
    CHECK(update->frame != first);
    loom_frame_free(update->frame);

    LoomField value = {.name = text("radius"), .value = {.kind = LOOM_VALUE_INT, .as.integer = 12}};
    LoomEnvironment larger = {
        .parts = LOOM_ENVIRONMENT_TEXT_SCALE | LOOM_ENVIRONMENT_LANGUAGE,
        .text_scale = 1.5,
        .language = text("it"),
        .values = &value,
        .value_count = 1,
    };
    CHECK(loom_port_environment(context, port, &larger) == LOOM_OK);
    environment.assets = 9;
    CHECK(loom_context_environment(context, &environment) == LOOM_OK);
    CHECK(loom_root_update(context, root, 3.0, 3.0, &update) == LOOM_OK);
    const LoomText* now = words(&update->frame->ports[0]);
    const LoomText* before = words(&first->ports[0]);
    CHECK(update->frame->assets == 9 && first->assets == 0);
    CHECK(now != NULL && now->text_scale == 1.5 && now->language.size == 2 && memcmp(now->language.data, "it", 2) == 0);
    CHECK(before != NULL && before->text_scale == 1.0 && before->language.size == 0);
    loom_frame_free(update->frame);
    larger.text_scale = 0.0;
    CHECK(loom_port_environment(context, port, &larger) == LOOM_BAD_CALL);
    CHECK(loom_context_free(context) == LOOM_BAD_CALL);
    loom_frame_free(first);
    CHECK(loom_context_free(context) == LOOM_OK);
    loom_page_free(page);
    return 0;
}

typedef struct Failing {
    int calls;
    int faults;
    bool is_right;
} Failing;

static void failed_call(void* context, const LoomCaller* caller, uint32_t function, const LoomValue* arguments, size_t count,
                        LoomAnswer* answer) {
    (void)caller;
    (void)function;
    (void)arguments;
    (void)count;
    ((Failing*)context)->calls++;
    loom_answer_failed(answer, text("offline"));
}

static void hear_fault(void* context, const LoomFault* told) {
    Failing* failing = context;
    failing->faults++;
    failing->is_right = told->kind == LOOM_FAULT_APP && told->stops == LOOM_STOPS_BOUNDARY && told->tag == 6 &&
                        told->details.size == 7 && memcmp(told->details.data, "offline", 7) == 0;
}

static const char* const LOOKING =
    "// converted\n"
    "extern library app { func look(n: int) -> int }\n"
    "component Page { Text(\"n \\(app.look(1))\") }\n";

int loom_abi_failed(void) {
    Failing failing = {0};
    LoomString function = text("app.look");
    LoomString library = text("{\"name\": \"app\", \"functions\": [{\"name\": \"app.look\", \"parameters\": [\"n\"], "
                              "\"optional\": 0, \"kind\": \"pure\", \"access\": \"app\", \"summary\": \"x\"}]}");
    LoomApp app = {.context = &failing,
                   .call = failed_call,
                   .measure_text = measure_text,
                   .fault = hear_fault,
                   .functions = &function,
                   .function_count = 1};
    LoomNamedColor color = {.name = text("text"), .color = 0xff000000};
    LoomEnvironment environment = {.colors = &color, .color_count = 1};
    LoomRootSettings settings = {.scale = 1.0, .active = true, .largest = {400.0, 300.0}};
    LoomCompile compile = {.source = text(LOOKING),
                           .libraries = &library,
                           .library_count = 1};
    LoomPage* page = NULL;
    LoomContext* context = NULL;
    LoomRoot root = 0;
    LoomPort port = 0;
    const LoomUpdate* update = NULL;
    CHECK(loom_page_compile(&compile, &page) == LOOM_OK);
    CHECK(loom_context_create(LOOM_INTERFACE, &app, &context) == LOOM_OK);
    CHECK(loom_context_environment(context, &environment) == LOOM_OK);
    CHECK(loom_root_create(context, &settings, &root) == LOOM_OK);
    CHECK(loom_port_create(context, root, page, 6, &port) == LOOM_OK);
    CHECK(loom_port_resize(context, port, 100.0, 50.0) == LOOM_OK);
    CHECK(loom_root_update(context, root, 1.0, 1.0, &update) == LOOM_OK);
    CHECK(update->frame->ports[0].state == LOOM_PORT_READY && words(&update->frame->ports[0]) == NULL);
    CHECK(failing.calls == 1 && failing.faults == 1 && failing.is_right);
    loom_frame_free(update->frame);
    loom_answer_failed(NULL, text("nothing"));
    CHECK(loom_context_free(context) == LOOM_OK);
    loom_page_free(page);
    return 0;
}

typedef struct Rows {
    uint64_t failing;
    int faults;
    bool is_right, fails_first;
} Rows;

static void read_most_rows(void* context, const LoomCaller* caller, uint64_t list, uint64_t first, uint64_t count,
                           LoomAnswer* answer) {
    (void)caller;
    (void)list;
    Rows* rows = context;
    LoomValue read[16] = {{0}};
    size_t size = 0;
    for (; size < count && size < 16; ++size) {
        read[size].kind = LOOM_VALUE_INT;
        read[size].as.integer = (int64_t)(first + size);
    }
    LoomValue all = {.kind = LOOM_VALUE_ITEMS, .as.items = {read, size}};
    if (!rows->fails_first) {
        loom_answer(answer, &all);
    }
    if (rows->failing >= first && rows->failing < first + count) {
        loom_answer_row_failed(answer, rows->failing - first, text("offline"));
    }
    loom_answer_row_failed(answer, count, text("not asked for"));
    if (rows->fails_first) {
        loom_answer(answer, &all);
    }
}

static void hear_row(void* context, const LoomFault* told) {
    Rows* rows = context;
    rows->faults++;
    rows->is_right = told->kind == LOOM_FAULT_APP && told->stops == LOOM_STOPS_BOUNDARY && told->tag == 6 &&
                     told->details.size == 7 && memcmp(told->details.data, "offline", 7) == 0;
}

static size_t shown_rows(const LoomUpdate* update) {
    size_t shown = 0;
    for (size_t i = 0; i < update->frame->ports[0].place_count; ++i) {
        shown += update->frame->ports[0].places[i].item->kind == LOOM_ITEM_TEXT;
    }
    loom_frame_free(update->frame);
    return shown;
}

static const char* const LISTING =
    "// converted\n"
    "component Page(all: [int] = []) {\n"
    "    List { for r in all key r { Text(\"r\\(r)\") } }\n"
    "}\n";

int loom_abi_row_failed(void) {
    LoomNamedColor color = {.name = text("text"), .color = 0xff000000};
    LoomEnvironment environment = {.colors = &color, .color_count = 1};
    LoomRootSettings settings = {.scale = 1.0, .active = true, .largest = {400.0, 300.0}};
    LoomCompile compile = {.source = text(LISTING)};
    LoomValue all = {.kind = LOOM_VALUE_LONG_LIST, .as.long_list = {.id = 7, .size = 4}};
    LoomRowChange changed = {1, 1, 1};
    LoomPage* page = NULL;
    CHECK(loom_page_compile(&compile, &page) == LOOM_OK);
    for (int fails_first = 0; fails_first < 2; ++fails_first) {
        Rows rows = {.failing = 1, .fails_first = fails_first != 0};
        LoomApp app = {.context = &rows, .read_rows = read_most_rows, .measure_text = measure_text, .fault = hear_row};
        LoomContext* context = NULL;
        LoomRoot root = 0;
        LoomPort port = 0;
        const LoomUpdate* update = NULL;
        CHECK(loom_context_create(LOOM_INTERFACE, &app, &context) == LOOM_OK);
        CHECK(loom_context_environment(context, &environment) == LOOM_OK);
        CHECK(loom_root_create(context, &settings, &root) == LOOM_OK);
        CHECK(loom_port_create(context, root, page, 6, &port) == LOOM_OK);
        CHECK(loom_port_resize(context, port, 100.0, 500.0) == LOOM_OK);
        CHECK(loom_port_set(context, port, 1.0, text("all"), &all) == LOOM_OK);
        CHECK(loom_root_update(context, root, 1.0, 1.0, &update) == LOOM_OK);
        CHECK(shown_rows(update) == 3 && rows.faults == 1 && rows.is_right);
        rows.failing = UINT64_MAX;
        CHECK(loom_port_rows_changed(context, port, 2.0, 7, &changed, 1) == LOOM_OK);
        CHECK(loom_root_update(context, root, 2.0, 2.0, &update) == LOOM_OK);
        CHECK(shown_rows(update) == 4 && rows.faults == 1);
        LoomPoint size = {0.0, 0.0};
        CHECK(loom_port_resize(context, port, 100.0, INFINITY) == LOOM_OK);
        CHECK(loom_port_largest(context, port, 0.0, 30.0) == LOOM_OK);
        CHECK(loom_port_measure(context, port, 3.0, 3.0, &size) == LOOM_OK);
        CHECK(size.x == 100.0 && size.y == 30.0);
        CHECK(loom_port_largest(context, port, 0.0, 0.0) == LOOM_OK);
        CHECK(loom_port_measure(context, port, 3.0, 3.0, &size) == LOOM_OK);
        CHECK(size.y > 30.0 && size.y <= 300.0);
        CHECK(loom_port_largest(context, port, 0.0, -1.0) == LOOM_BAD_CALL);
        CHECK(loom_context_free(context) == LOOM_OK);
    }
    loom_answer_row_failed(NULL, 0, text("nothing"));
    loom_page_free(page);
    return 0;
}
