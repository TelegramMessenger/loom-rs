#pragma once

#include "loom.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LoomWindowsSession LoomWindowsSession;

typedef struct LoomWindowsPicture {
    uint32_t width, height;
    uint32_t* pixels;
} LoomWindowsPicture;

typedef struct LoomWindowsRestyle {
    double tilt_x, tilt_y;
    double perspective;
    double blur;
    bool hides_back;
} LoomWindowsRestyle;

LoomString loom_windows_error(void);

LoomWindowsSession* loom_windows_open(LoomString source, double width, double height, double scale);
LoomWindowsSession* loom_windows_open_saved(LoomString json, double width, double height, double scale);
void loom_windows_close(LoomWindowsSession* session);

bool loom_windows_update(LoomWindowsSession* session, double now);
bool loom_windows_next_saved(LoomWindowsSession* session, double now);
bool loom_windows_set(LoomWindowsSession* session, LoomString name, const LoomValue* value);
bool loom_windows_capture(LoomWindowsSession* session, LoomWindowsPicture* picture);
bool loom_windows_reference(LoomWindowsSession* session, LoomWindowsPicture* picture);
size_t loom_windows_visual_count(LoomWindowsSession* session);
size_t loom_windows_brush_count(LoomWindowsSession* session);
size_t loom_windows_surface_count(LoomWindowsSession* session);
size_t loom_windows_created_count(LoomWindowsSession* session);
double loom_windows_apply_seconds(LoomWindowsSession* session);
bool loom_windows_check(LoomWindowsSession* session);
size_t loom_windows_item_count(LoomWindowsSession* session);
bool loom_windows_restyle(LoomWindowsSession* session, uint32_t index, const LoomWindowsRestyle* restyle);
void loom_windows_box_way(uint32_t way);
void loom_windows_path_way(uint32_t way);
void loom_windows_images(LoomString folder);
size_t loom_windows_dwm_private_bytes(void);

void loom_windows_picture_free(LoomWindowsPicture* picture);
bool loom_windows_save_png(const LoomWindowsPicture* picture, LoomString path);

int loom_windows_run(LoomString path, bool saved, double exit_after, LoomString capture);

#ifdef __cplusplus
}
#endif
