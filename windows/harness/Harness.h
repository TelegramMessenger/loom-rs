#pragma once

#include "loom.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LoomWindowsSession LoomWindowsSession;

typedef struct LoomWindowsKey {
    uint32_t key;
    uint32_t scan;
    LoomModifiers modifiers;
    bool extended;
    bool down;
    bool repeats;
    double time;
} LoomWindowsKey;

typedef struct LoomWindowsPicture {
    uint32_t width, height;
    uint32_t* pixels;
} LoomWindowsPicture;

typedef struct LoomWindowsPlay {
    uint64_t frames;
    double dwm_seconds;
    double own_seconds;
} LoomWindowsPlay;

typedef struct LoomWindowsSample {
    double at;
    double value;
} LoomWindowsSample;

typedef uint32_t LoomWindowsGiven;
enum { LOOM_WINDOWS_GIVES_NO_FUNCTION, LOOM_WINDOWS_GIVES_A_DEVICE, LOOM_WINDOWS_GIVES_A_LOST_DEVICE, LOOM_WINDOWS_GIVES_NOTHING, LOOM_WINDOWS_GIVES_NO_DIRECT2D, LOOM_WINDOWS_GIVES_ANOTHER_COMPOSITORS };

typedef uint32_t LoomWindowsReplaces;
enum { LOOM_WINDOWS_REPLACES_NOW, LOOM_WINDOWS_REPLACES_ON_A_WORKER, LOOM_WINDOWS_REPLACES_IN_A_PICTURE, LOOM_WINDOWS_REPLACES_WITH_NO_DIRECT2D };

enum {
    LOOM_WINDOWS_UNTIL_TIME,
    LOOM_WINDOWS_UNTIL_MOVING,
    LOOM_WINDOWS_UNTIL_PAST,
    LOOM_WINDOWS_UNTIL_REST,
    LOOM_WINDOWS_UNTIL_REST_AT,
};

typedef struct LoomWindowsScrolling {
    double at, rest;
    double room;
    double behind;
    double promised;
    uint64_t judged;
    double spare;
    double ahead;
    double farthest;
    double fastest;
    double slowest;
    double longest;
    double unseen;
    uint64_t frames;
    uint64_t updates;
    uint64_t items;
    uint64_t late;
} LoomWindowsScrolling;

typedef struct LoomWindowsCost {
    double build_seconds;
    double draw_seconds;
    double total_seconds;
    double scale;
    int64_t private_bytes;
    int64_t dwm_bytes;
    int64_t gpu_bytes;
    int64_t dwm_gpu_bytes;
    uint64_t objects;
} LoomWindowsCost;

typedef struct LoomWindowsScrollCost {
    double seconds;
    double thread_seconds;
    double process_seconds;
    double dwm_seconds;
    double at;
    double slowest;
    uint64_t updates;
} LoomWindowsScrollCost;

typedef struct LoomWindowsTextCase {
    LoomString text;
    double size;
    uint32_t weight;
    uint32_t flags;
    double max_width;
    uint32_t max_lines;
    uint32_t truncation;
    double line_height;
    LoomString family;
    double text_scale;
    LoomAlign align;
    bool right_to_left;
} LoomWindowsTextCase;

#define LOOM_WINDOWS_MATERIAL_FLAT 0u
#define LOOM_WINDOWS_MATERIAL_FADING 1u
#define LOOM_WINDOWS_MATERIAL_BLURRED 2u
#define LOOM_WINDOWS_MATERIAL_ACRYLIC 3u
#define LOOM_WINDOWS_MATERIAL_PRESENTER_BLUR 4u
#define LOOM_WINDOWS_MATERIAL_PRESENTER_UNKNOWN 5u

typedef struct LoomWindowsMaterial {
    LoomString name;
    uint32_t kind;
    LoomColor color;
    double blur;
    double opacity;
    double luminosity;
    double saturation;
} LoomWindowsMaterial;

typedef struct LoomWindowsRestyle {
    double tilt_x, tilt_y;
    double perspective;
    double blur;
    bool hides_back;
    bool mirrored;
} LoomWindowsRestyle;

LoomString loom_windows_error(void);

LoomWindowsSession* loom_windows_open(LoomString source, double width, double height, double scale);
LoomWindowsSession* loom_windows_load(void const* page, size_t size, double width, double height, double scale);
void loom_windows_close(LoomWindowsSession* session);

bool loom_windows_update(LoomWindowsSession* session, double now);
bool loom_windows_set(LoomWindowsSession* session, LoomString name, const LoomValue* value);
bool loom_windows_send(LoomWindowsSession* session, LoomString event, const LoomValue* arguments, size_t count);
bool loom_windows_resize(LoomWindowsSession* session, double width, double height);
double loom_windows_next(LoomWindowsSession* session);
void loom_windows_settles(bool settles);
void loom_windows_pump(void);
bool loom_windows_cost_loom(LoomString source, double width, double height, uint32_t way, double amount, uint32_t pushes,
    double gap, double seconds, LoomWindowsCost* cost, LoomWindowsScrollCost* scrolled);
bool loom_windows_cost_list(uint32_t rows, double width, double height, uint32_t pushes, double step, double gap, double seconds,
    LoomWindowsCost* cost, LoomWindowsScrollCost* scrolled);
bool loom_windows_cost_xaml(uint32_t rows, bool texts, double width, double height, LoomWindowsCost* cost);
bool loom_windows_measure_texts(const LoomWindowsTextCase* cases, size_t count, LoomTextSize* sizes);
bool loom_windows_text_font(const LoomString* languages, size_t count, LoomString words, LoomString* locale, LoomString* font);
bool loom_windows_xaml_texts(const LoomWindowsTextCase* cases, size_t count, LoomTextSize* sizes, double* scale, double* text_scale);
bool loom_windows_capture(LoomWindowsSession* session, LoomWindowsPicture* picture);
bool loom_windows_reference(LoomWindowsSession* session, LoomWindowsPicture* picture);
size_t loom_windows_visual_count(LoomWindowsSession* session);
size_t loom_windows_brush_count(LoomWindowsSession* session);
size_t loom_windows_material_count(LoomWindowsSession* session);
bool loom_windows_theme(LoomWindowsSession* session, const LoomNamedColor* colors, size_t count);
bool loom_windows_materials(LoomWindowsSession* session, const LoomWindowsMaterial* materials, size_t count);
size_t loom_windows_surface_count(LoomWindowsSession* session);
size_t loom_windows_created_count(LoomWindowsSession* session);
size_t loom_windows_path_animation_count(LoomWindowsSession* session);
double loom_windows_engine_seconds(LoomWindowsSession* session);
double loom_windows_apply_seconds(LoomWindowsSession* session);
double loom_windows_commit_seconds(LoomWindowsSession* session);
bool loom_windows_check(LoomWindowsSession* session);
size_t loom_windows_item_count(LoomWindowsSession* session);
size_t loom_windows_text_count(LoomWindowsSession* session);
uint32_t loom_windows_text_at(LoomWindowsSession* session, LoomString name, double x, double y);
bool loom_windows_use_fonts(LoomString folder, const LoomString* files, size_t count);
bool loom_windows_halves_up(LoomWindowsSession* session);
bool loom_windows_enlarge(LoomWindowsSession* session, double text_scale);
bool loom_windows_body(LoomWindowsSession* session, LoomString family, double size);
void* loom_windows_texts_open(LoomApp* app);
size_t loom_windows_texts_kept(void* texts);
void loom_windows_texts_close(void* texts);
bool loom_windows_restyle(LoomWindowsSession* session, uint32_t index, const LoomWindowsRestyle* restyle);
void loom_windows_path_way(uint32_t way);
void loom_windows_text_way(uint32_t way);
void loom_windows_text_family(LoomString family);
bool loom_windows_seek(LoomWindowsSession* session, double at);
bool loom_windows_play(LoomWindowsSession* session, double seconds, LoomWindowsPlay* play);
void loom_windows_spring_way(uint32_t value, uint32_t steps);
double loom_windows_now(void);
double loom_windows_refresh_period(void);
double loom_windows_utc_at(double now);
double loom_windows_next_frame(void);
bool loom_windows_live(LoomWindowsSession* session, double wait);
size_t loom_windows_probe(LoomWindowsSession* session, uint32_t index, LoomString value, double seconds, LoomWindowsSample* samples,
    size_t capacity);
bool loom_windows_model(LoomWindowsSession* session, uint32_t index, LoomString what, double at, double* value);
size_t loom_windows_anchor_marks(LoomWindowsSession* session, uint32_t count, double spacing, LoomWindowsSample* errors);
bool loom_windows_scrolled(LoomWindowsSession* session, uint32_t index, double to);
bool loom_windows_scroll_to(LoomWindowsSession* session, uint32_t index, double to);
bool loom_windows_scroll_at(LoomWindowsSession* session, uint32_t index, double* at, double* rest);
bool loom_windows_scroll_touch(LoomWindowsSession* session, uint32_t index, bool* on, bool* listed);
bool loom_windows_scroll_watch(LoomWindowsSession* session, uint32_t index, double velocity, double notches, uint32_t times, double gap,
    uint32_t until, double value, double busy, bool updates, double rate, LoomWindowsScrolling* scrolling, LoomWindowsSample* samples, size_t* count);
bool loom_windows_scroll_hear(LoomWindowsSession* session, bool* heard);
bool loom_windows_scroll_halt(LoomWindowsSession* session, uint32_t index, double* at);
bool loom_windows_scroll_notches(
    LoomWindowsSession* session, uint32_t index, double first, double const* notches, size_t count, double* rest, double* apart);
bool loom_windows_scroll_pace(LoomWindowsSession* session, double rate, double* at);
bool loom_windows_scroll_pass(LoomWindowsSession* session, double seconds, double* at);
bool loom_windows_bars(LoomWindowsSession* session, bool shows, bool dark, bool always, bool animates);
bool loom_windows_controls(LoomWindowsSession* session, bool dark, bool animates);
bool loom_windows_bar_hover(LoomWindowsSession* session, uint32_t index, double x, double y);
bool loom_windows_bar_leave(LoomWindowsSession* session, uint32_t index);
bool loom_windows_point(LoomWindowsSession* session, const LoomPointer* pointer, LoomPointerResult* result, LoomId redirected[2]);
bool loom_windows_wheel(LoomWindowsSession* session, const LoomPointer* pointer);
bool loom_windows_key(LoomWindowsSession* session, const LoomWindowsKey* key, LoomKeyResult* result);
LoomString loom_windows_key_name(const LoomWindowsKey* key, uint64_t layout);
bool loom_windows_enter(LoomWindowsSession* session, LoomFocus from, double now, bool* took);
bool loom_windows_keyboard(LoomWindowsSession* session, bool has, double now);
LoomId loom_windows_focused(LoomWindowsSession* session, uint32_t* part);
double loom_windows_tick(LoomWindowsSession* session, double now);
bool loom_windows_cancel(LoomWindowsSession* session, double now);
bool loom_windows_kept(LoomWindowsSession* session);
bool loom_windows_ripens(LoomWindowsSession* session, double before);
LoomString loom_windows_next_event(LoomWindowsSession* session);
LoomCursor loom_windows_cursor(LoomWindowsSession* session);
LoomString loom_windows_tooltip(LoomWindowsSession* session);
bool loom_windows_give(LoomWindowsSession* session, uint32_t index, LoomRect const* at);
LoomId loom_windows_item_id(LoomWindowsSession* session, uint32_t index);
uint32_t loom_windows_scroll_index(LoomWindowsSession* session, uint32_t nth);
void loom_windows_images(LoomString folder);
size_t loom_windows_dwm_private_bytes(void);
void loom_windows_removable_device(bool removable);
void loom_windows_shared_device(bool shared);
void loom_windows_given_device(LoomWindowsGiven given);
void loom_windows_app_has_device(LoomWindowsSession* session, bool has);
uint32_t loom_windows_app_was_asked(LoomWindowsSession* session);
bool loom_windows_app_opens_another_context(LoomWindowsSession* session);
void loom_windows_app_closes_its_first_context(LoomWindowsSession* session);
bool loom_windows_waits_for_a_device(LoomWindowsSession* session);
bool loom_windows_app_replaces(LoomWindowsSession* session, LoomWindowsReplaces where);
bool loom_windows_app_draws(LoomWindowsSession* session, bool draws, uint32_t* drawn);
bool loom_windows_rescale(LoomWindowsSession* session, double scale);
bool loom_windows_lose_device(LoomWindowsSession* session);
void loom_windows_hear_no_loss(LoomWindowsSession* session);
bool loom_windows_device_is_lost(LoomWindowsSession* session);
bool loom_windows_shake(LoomWindowsSession* session);
bool loom_windows_sparkles(LoomWindowsSession* session);
bool loom_windows_fail_to_recover(LoomWindowsSession* session);
void loom_windows_devices_fail(LoomWindowsSession* session, bool fail);
void loom_windows_doubt_device(LoomWindowsSession* session);
bool loom_windows_device_outlives_its_page(LoomWindowsSession* session);
bool loom_windows_refuse_device(LoomWindowsSession* session);
bool loom_windows_replace_device(LoomWindowsSession* session);
bool loom_windows_recover(LoomWindowsSession* session);
size_t loom_windows_repaint_count(LoomWindowsSession* session);
bool loom_windows_reopen(LoomWindowsSession* session);

void loom_windows_picture_free(LoomWindowsPicture* picture);
bool loom_windows_save_png(const LoomWindowsPicture* picture, LoomString path);

int loom_windows_run(LoomString path, bool controls, double exit_after, LoomString capture);

#ifdef __cplusplus
}
#endif
