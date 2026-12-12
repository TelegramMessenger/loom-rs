#include <stddef.h>
#include "loom.h"

int loom_abi_link(void) {
    LoomView* view = (LoomView*)&view;
    if (loom_view_create(LOOM_INTERFACE + 1, NULL, NULL, &view) != LOOM_BAD_CALL || view != NULL) {
        return 1;
    }
    if (loom_error().size == 0) {
        return 2;
    }
    if (loom_view_next_event(NULL) != NULL) {
        return 3;
    }
    return 0;
}
