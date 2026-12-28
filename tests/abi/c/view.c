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
    "extern library app {\n"
    "    source feed(topic: string) -> int\n"
    "    async func fetch(id: int) -> int\n"
    "    func lookup(n: int) -> int\n"
    "}\n"
    "component Page(n: int = 1) {\n"
    "    event feed(value: int)\n"
    "    event got(value: int)\n"
    "    state feed = 0 from app.feed(\"news\")\n"
    "    public func report() { emit feed(feed) }\n"
    "    public async func fetch() {\n"
    "        let v = await app.fetch(n)\n"
    "        emit got(v)\n"
    "    }\n"
    "    VStack(spacing: 8, alignment: .center) {\n"
    "        Text(\"\\(app.lookup(n))\")\n"
    "        Text(l10n(\"hi %@\", n))\n"
    "        Text(format.number(n))\n"
    "    }.justify(.center)\n"
    "}\n";

static const char* const LIBRARY =
    "{\"name\": \"app\", \"functions\": ["
    "{\"name\": \"app.feed\", \"parameters\": [\"topic\"], \"optional\": 0, \"kind\": \"source\", \"access\": \"app\", \"summary\": \"x\"},"
    "{\"name\": \"app.fetch\", \"parameters\": [\"id\"], \"optional\": 0, \"kind\": \"async\", \"access\": \"app\", \"summary\": \"x\"},"
    "{\"name\": \"app.lookup\", \"parameters\": [\"n\"], \"optional\": 0, \"kind\": \"pure\", \"access\": \"app\", \"summary\": \"x\"}"
    "]}";

typedef struct App {
    int woken;
    int subscribed;
    int unsubscribed;
    uint64_t subscription;
    int64_t looked_up;
    int strings;
    int formats;
    LoomView* faulty;
    int read_faults;
    int text_faults;
    int step_faults;
} App;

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

static LoomValue integer(int64_t n) {
    LoomValue v;
    v.kind = LOOM_VALUE_INT;
    v.as.integer = n;
    return v;
}

static LoomValue string(const char* s) {
    LoomValue v;
    v.kind = LOOM_VALUE_STRING;
    v.as.string = text(s);
    return v;
}

static void wake(void* context) {
    ((App*)context)->woken++;
}

static void subscribe(void* context, uint64_t subscription, uint32_t function, const LoomValue* arguments, size_t count,
                      LoomAnswer* answer) {
    App* app = (App*)context;
    LoomValue first = integer(1);
    if (function == 1 && count == 1 && arguments[0].kind == LOOM_VALUE_STRING && same(arguments[0].as.string, "news")) {
        app->subscribed++;
        app->subscription = subscription;
    }
    loom_answer(answer, &first);
}

static void unsubscribe(void* context, uint64_t subscription) {
    App* app = (App*)context;
    if (subscription == app->subscription) {
        app->unsubscribed++;
    }
}

static void call(void* context, uint32_t function, const LoomValue* arguments, size_t count, LoomAnswer* answer) {
    App* app = (App*)context;
    if (function == 0 && count == 1 && arguments[0].kind == LOOM_VALUE_INT) {
        LoomValue result = integer(arguments[0].as.integer * 10);
        app->looked_up = arguments[0].as.integer;
        loom_answer(answer, &result);
    }
}

static void words(void* context, LoomString key, const LoomValue* arguments, size_t count, LoomAnswer* answer) {
    LoomValue result = string("hello");
    (void)arguments;
    (void)count;
    if (same(key, "hi %@")) {
        ((App*)context)->strings++;
        loom_answer(answer, &result);
    }
}

static void format(void* context, LoomFormat kind, const LoomValue* arguments, size_t count, LoomAnswer* answer) {
    LoomValue result = string("1,234");
    if (kind == LOOM_FORMAT_NUMBER && count == 2 && arguments[0].kind == LOOM_VALUE_INT) {
        ((App*)context)->formats++;
        loom_answer(answer, &result);
    }
}

static void fault(void* context, const LoomFault* told) {
    App* app = (App*)context;
    int is_index = told->kind == LOOM_FAULT_INDEX;
    int is_whole = same(told->component, "Row") && same(told->at.file, "a.loom") && told->message.size > 0 &&
                   loom_view_locale(told->view) == LOOM_BAD_CALL;
    if (is_whole && is_index && told->at.line == 7 && same(told->details, "index 3, 2 items")) {
        app->read_faults++;
    }
    if (is_whole && told->kind == LOOM_FAULT_STEPS && told->at.line == 5 && same(told->details, "100000 steps")) {
        app->step_faults++;
    }
    if (is_whole && is_index && told->at.line == 8 && same(told->details, "index 5, 2 items")) {
        app->text_faults++;
    }
    app->faulty = told->view;
}

int loom_abi_fault(const void* file, size_t size) {
    LoomApp app_calls;
    App app;
    LoomPage* page = NULL;
    LoomView* view = NULL;
    LoomValue three = integer(3);

    memset(&app, 0, sizeof app);
    memset(&app_calls, 0, sizeof app_calls);
    app_calls.context = &app;
    app_calls.fault = fault;
    CHECK(loom_page_load(file, size, text("page"), &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app_calls, &view) == LOOM_OK);
    CHECK(app.text_faults == 1 && app.faulty == view);
    CHECK(loom_view_send(view, 1.0, text("read"), &three, 1) == LOOM_OK);
    CHECK(loom_view_send(view, 1.0, text("read"), &three, 1) == LOOM_OK);
    CHECK(app.read_faults == 1 && app.faulty == view);
    CHECK(loom_view_reload(view, page) == LOOM_OK);
    CHECK(loom_view_send(view, 1.0, text("read"), &three, 1) == LOOM_OK);
    CHECK(app.read_faults == 2 && app.text_faults == 2 && app.faulty == view);
    CHECK(loom_view_send(view, 1.0, text("spin"), NULL, 0) == LOOM_OK);
    CHECK(loom_view_send(view, 1.0, text("spin"), NULL, 0) == LOOM_OK);
    CHECK(app.step_faults == 1 && app.read_faults == 2 && app.text_faults == 2);
    app_calls.fault = NULL;
    loom_view_free(view);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app_calls, &view) == LOOM_OK);
    CHECK(app.text_faults == 2);
    loom_page_free(page);
    loom_view_free(view);
    return 0;
}

int loom_abi_view(void) {
    LoomString functions[3];
    LoomApp app_calls;
    App app;
    LoomPage* page = NULL;
    LoomView* view = NULL;
    const LoomUpdate* update = NULL;
    const LoomEvent* event;
    LoomValue five = integer(5);
    LoomValue seven = integer(7);
    LoomValue answer = integer(42);
    LoomValue offline = string("offline");
    uint64_t call_id;

    memset(&app, 0, sizeof app);
    memset(&app_calls, 0, sizeof app_calls);
    functions[0] = text("app.lookup");
    functions[1] = text("app.feed");
    functions[2] = text("app.fetch");
    app_calls.context = &app;
    app_calls.call = call;
    app_calls.subscribe = subscribe;
    app_calls.unsubscribe = unsubscribe;
    app_calls.string = words;
    app_calls.format = format;
    app_calls.wake = wake;
    app_calls.functions = functions;
    app_calls.function_count = 3;

    CHECK(compile_page(PAGE, LIBRARY, &page) == LOOM_OK);
    CHECK(loom_view_create(LOOM_INTERFACE, page, &app_calls, &view) == LOOM_OK && view != NULL);
    loom_page_free(page);
    CHECK(app.looked_up == 1 && app.strings == 1 && app.formats == 1);
    CHECK(app.subscribed == 0);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK && update != NULL);
    CHECK(app.subscribed == 1);

    CHECK(loom_view_set(view, 1750000000.0, text("n"), &five) == LOOM_OK);
    CHECK(app.woken > 0);
    CHECK(loom_view_update(view, 1750000000.0, 1750000000.0, &update) == LOOM_OK);
    CHECK(app.looked_up == 5 && app.strings == 2 && app.formats == 2);
    CHECK(loom_view_set(view, 1750000000.0, text("missing"), &five) != LOOM_OK);

    CHECK(loom_view_send(view, 1750000000.0, text("fetch"), NULL, 0) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_CALL && event->function == 2 && event->call != 0);
    CHECK(event->argument_count == 1 && event->arguments[0].kind == LOOM_VALUE_INT && event->arguments[0].as.integer == 5);
    call_id = event->call;
    CHECK(loom_view_next_event(view) == NULL);
    CHECK(loom_view_answer(view, 1750000000.0, call_id, &answer, false) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_NAMED && same(event->name, "got"));
    CHECK(event->argument_count == 1 && event->arguments[0].as.integer == 42);

    CHECK(loom_view_deliver(view, 1750000000.0, app.subscription, &seven) == LOOM_OK);
    CHECK(loom_view_send(view, 1750000000.0, text("report"), NULL, 0) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_NAMED && same(event->name, "feed"));
    CHECK(event->arguments[0].kind == LOOM_VALUE_INT && event->arguments[0].as.integer == 7);

    CHECK(loom_view_locale(view) == LOOM_OK);
    CHECK(loom_view_update(view, 1750000001.0, 1750000001.0, &update) == LOOM_OK);
    CHECK(app.strings == 3 && app.formats == 3);

    CHECK(loom_view_send(view, 1750000001.0, text("fetch"), NULL, 0) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_CALL);
    call_id = event->call;
    CHECK(loom_view_answer(view, 1750000001.0, call_id, &offline, true) == LOOM_OK);
    event = loom_view_next_event(view);
    CHECK(event != NULL && event->kind == LOOM_EVENT_FAILED && event->function == 2);
    CHECK(event->argument_count == 1 && event->arguments[0].kind == LOOM_VALUE_STRING);
    CHECK(same(event->arguments[0].as.string, "offline"));
    CHECK(loom_view_next_event(view) == NULL);

    CHECK(loom_view_reload(view, NULL) == LOOM_BAD_CALL);
    CHECK(compile_page(PAGE, LIBRARY, &page) == LOOM_OK);
    CHECK(loom_view_reload(view, page) == LOOM_OK);
    loom_page_free(page);
    CHECK(app.unsubscribed == 1);
    CHECK(loom_view_update(view, 1750000002.0, 1750000002.0, &update) == LOOM_OK && update != NULL);
    CHECK(loom_view_set(view, 1750000002.0, text("n"), &five) == LOOM_OK);

    LoomString const watched[] = { text("n"), text("missing") };
    CHECK(loom_view_watch(view, NULL, 1) == LOOM_BAD_CALL);
    CHECK(loom_view_watch(view, watched, 2) == LOOM_OK);
    CHECK(loom_view_set(view, 1750000002.0, text("n"), &five) == LOOM_OK);
    CHECK(loom_view_next_event(view) == NULL);
    CHECK(loom_view_watch(view, NULL, 0) == LOOM_OK);

    loom_view_free(view);
    CHECK(app.unsubscribed == 2);
    return 0;
}
