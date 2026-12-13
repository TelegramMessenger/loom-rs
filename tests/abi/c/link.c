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
    LoomCurve ease = {LOOM_CURVE_BEZIER, {0.42, 0.0, 0.58, 1.0}};
    double half = loom_curve_at(&ease, 0.5);
    if (half < 0.4999999 || half > 0.5000001) {
        return 4;
    }
    LoomCurve spring = {LOOM_CURVE_SPRING, {1.0, 300.0, 10.0, 1.0}};
    if (loom_curve_at(&spring, 0.15) <= 1.0 || loom_curve_at(&spring, 1.0) != 1.0) {
        return 5;
    }
    if (loom_curve_at(NULL, 0.25) != 0.25) {
        return 6;
    }
    return 0;
}
