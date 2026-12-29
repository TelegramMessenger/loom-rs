#pragma once

#include "loom.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LoomPresenterContext LoomPresenterContext;
typedef struct LoomPresenterWindow LoomPresenterWindow;
typedef struct LoomPresenter LoomPresenter;

typedef uint32_t LoomPresenterState;
enum { LOOM_PRESENTER_REFUSES = 1, LOOM_PRESENTER_DRAWS = 2 };

typedef struct LoomPixels {
    const void* pixels;
    uint32_t width, height, stride;
} LoomPixels;

typedef struct LoomGlyph {
    LoomString text;
    LoomString family;
    double size;
} LoomGlyph;

typedef uint32_t LoomPresenterMaterialKind;
enum { LOOM_PRESENTER_MATERIAL_ACRYLIC, LOOM_PRESENTER_MATERIAL_BLUR };

typedef struct LoomPresenterMaterial {
    LoomString name;
    LoomColor tint;
    double tint_opacity;
    double luminosity_opacity;
    LoomColor fallback;
    LoomPresenterMaterialKind kind;
    double saturation;
} LoomPresenterMaterial;

typedef struct LoomPresenterAssets {
    void* context;
    bool (*image)(void* context, LoomString name, LoomPixels* pixels);
    bool (*glyph)(void* context, LoomString name, LoomGlyph* glyph);
} LoomPresenterAssets;

typedef uint32_t LoomPresenterChoice;
enum { LOOM_PRESENTER_FOLLOWS, LOOM_PRESENTER_ON, LOOM_PRESENTER_OFF };

typedef struct LoomPresenterSurroundings {
    uint64_t assets;
    LoomPresenterChoice power_saving;
} LoomPresenterSurroundings;

typedef struct LoomPresenterOwner {
    void* context;
    void (*ended)(void* context);
} LoomPresenterOwner;

typedef struct LoomPresenterApp {
    void* context;
    void (*event)(void* context, const LoomEvent* event);
    void* (*make)(void* context, const LoomItem* item);
    bool (*change)(void* context, const LoomItem* item);
    void (*drop)(void* context, LoomId item);
    void (*playable)(void* context, LoomId item, bool playable);
    void (*update_failed)(void* context, LoomStatus status, LoomString error);
} LoomPresenterApp;

LoomString loom_presenter_error(void);
LoomStatus loom_presenter_fonts(LoomString folder, const LoomString* files, size_t count);
LoomStatus loom_presenter_window_create(LoomPresenterContext* with, const LoomPresenterOwner* owner, const LoomRootSettings* settings, LoomPresenterContext** context, LoomPresenterWindow** window);
void loom_presenter_window_free(LoomPresenterWindow* window);
LoomStatus loom_presenter_window_theme(LoomPresenterWindow* window, const LoomEnvironment* environment, const LoomPresenterMaterial* materials, size_t count);
LoomStatus loom_presenter_window_values(LoomPresenterWindow* window, const LoomField* values, size_t count);
LoomStatus loom_presenter_graphics(LoomPresenterContext* context, void* (*graphics)(void* context, void* compositor));
LoomStatus loom_presenter_begin(LoomPresenterContext* context, const LoomApp* app, const LoomPresenterAssets* assets, LoomContext** engine);
LoomStatus loom_presenter_surroundings(LoomPresenterContext* context, const LoomPresenterSurroundings* surroundings);
bool loom_presenter_ready(LoomPresenterContext* context, LoomPort port);
LoomPresenterState loom_presenter_state(LoomPresenterContext* context, LoomPort port);
void loom_presenter_later(LoomPresenterContext* context, LoomPort port, void (*run)(void* state), void* state);
LoomStatus loom_presenter_create(LoomPresenterWindow* window, LoomPresenter** presenter, void** element);
LoomStatus loom_presenter_open(LoomPresenter* presenter, const LoomPage* page, uint64_t tag, const LoomPresenterApp* host, LoomRoot* root, LoomPort* port);
LoomStatus loom_presenter_environment(LoomPresenter* presenter, const LoomEnvironment* environment);
LoomStatus loom_presenter_materials(LoomPresenter* presenter, const LoomPresenterMaterial* materials, size_t count);
void loom_presenter_refresh(LoomPresenter* presenter);
LoomStatus loom_presenter_scroll(LoomPresenter* presenter, void** properties);
double loom_presenter_scrolled(LoomPresenter* presenter);
void loom_presenter_scroll_to(LoomPresenter* presenter, double position);
LoomStatus loom_presenter_largest(LoomPresenter* presenter, double width, double height);
void loom_presenter_close(LoomPresenter* presenter);
size_t loom_presenter_spoken(LoomPresenter* presenter, const LoomSpoken** spoken, LoomId* focused, uint32_t* focused_part);
LoomPointerFlags loom_presenter_pretend_pointer(LoomPresenter* presenter, LoomPointerKind kind, LoomPointerAction action, LoomButton button, LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled);
LoomPresenter* loom_presenter_choosing(LoomPresenter* presenter);

#ifdef __cplusplus
}
#endif
