#include <stddef.h>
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

int loom_abi_context(void) {
    LoomApp app = {0};
    LoomContext* context = (LoomContext*)&context;
    CHECK(loom_context_create(LOOM_INTERFACE + 1, &app, &context) == LOOM_BAD_CALL);
    CHECK(context == NULL);
    LoomString other = loom_error();
    CHECK(other.size > 0);
    CHECK(loom_context_create(LOOM_INTERFACE, &app, &context) == LOOM_BAD_CALL);
    CHECK(context == NULL && loom_error().size > 0);
    CHECK(loom_context_next_event(NULL) == NULL);
    CHECK(loom_frame_sample(NULL, 0.0, NULL, 0) == 0);
    loom_frame_free(NULL);
    return 0;
}
