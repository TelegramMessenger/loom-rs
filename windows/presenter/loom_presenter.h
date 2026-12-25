#pragma once

#include "loom.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LoomPresenter LoomPresenter;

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

// What the presenter draws for a theme color with a material: what is behind the item, blurred by 30 points. While
// Windows says no to transparency, it draws the color itself, with its alpha.
//
// ACRYLIC is XAML's. It takes tint, tint_opacity, luminosity_opacity, negative for none, and fallback, which is drawn
// opaque under what is behind the item.
//
// BLUR changes the saturation of what it blurred, and draws tint over it with the tint's own alpha. saturation is 0 for
// gray, 1 for the colors as they are and 2 at most; a value outside that is held to it. BLUR has no noise, and nothing
// is drawn under it. It doesn't read the other fields.
//
// loom_presenter_materials returns LOOM_BAD_CALL, and changes nothing, when a material has no name or an unknown kind,
// or when a BLUR has a saturation that is infinite or not a number.
typedef struct LoomPresenterMaterial {
    LoomString name;
    LoomColor tint;
    double tint_opacity;
    double luminosity_opacity;
    LoomColor fallback;
    LoomPresenterMaterialKind kind;
    double saturation;
} LoomPresenterMaterial;

typedef struct LoomPresenterApp {
    void* context;
    void (*event)(void* context, const LoomEvent* event);
    bool (*image)(void* context, LoomString name, LoomPixels* pixels);
    bool (*glyph)(void* context, LoomString name, LoomGlyph* glyph);
    void* (*make)(void* context, const LoomItem* item);
    bool (*change)(void* context, const LoomItem* item);
    void (*drop)(void* context, LoomId item);
    void (*playable)(void* context, LoomId item, bool playable);
    void (*update_failed)(void* context, LoomStatus status, LoomString error);
} LoomPresenterApp;

LoomStatus loom_presenter_fonts(LoomString folder, const LoomString* files, size_t count);
LoomStatus loom_presenter_create(LoomPresenter** presenter, void** element);
LoomStatus loom_presenter_open(LoomPresenter* presenter, LoomPage* page, const LoomApp* app, const LoomPresenterApp* host, LoomView** view);
LoomStatus loom_presenter_theme(LoomPresenter* presenter, const LoomTheme* theme);
LoomStatus loom_presenter_materials(LoomPresenter* presenter, const LoomPresenterMaterial* materials, size_t count);
void loom_presenter_refresh(LoomPresenter* presenter);
LoomStatus loom_presenter_scroll(LoomPresenter* presenter, void** properties);
double loom_presenter_scrolled(LoomPresenter* presenter);
void loom_presenter_scroll_to(LoomPresenter* presenter, double position);
void loom_presenter_close(LoomPresenter* presenter);
size_t loom_presenter_spoken(LoomPresenter* presenter, const LoomSpoken** spoken, LoomId* focused, uint32_t* focused_part);
LoomPointerFlags loom_presenter_pretend_pointer(LoomPresenter* presenter, LoomPointerAction action, LoomButton button, LoomModifiers modifiers, LoomPoint at, LoomPoint wheel, bool handled);
LoomPresenter* loom_presenter_choosing(LoomPresenter* presenter);

#ifdef __cplusplus
}
#endif
