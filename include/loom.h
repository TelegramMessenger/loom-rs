// The interface between the engine and an app. INTERFACE.md explains it.
//
// Lengths are in points, angles in degrees, times in seconds, colors 0xAARRGGBB in sRGB, not premultiplied. x grows to
// the right and y grows down. Text is UTF-8, with its length and no closing zero.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Grows with every change to this file. loom_context_create fails when the app and the engine disagree.
#define LOOM_INTERFACE 40

// Never reused while its context lives. 0 is none. Models in a 3D scene share them with items.
typedef uint64_t LoomId;

typedef struct LoomContext LoomContext;

// Never reused while the context lives. 0 is none. After it was freed, a call about it gets LOOM_GONE, or finds nothing.
typedef uint64_t LoomRoot;
typedef uint64_t LoomPort;

#define LOOM_NO_INDEX UINT32_MAX

typedef uint32_t LoomColor;

typedef struct LoomString {
    const char* data;
    size_t size;
} LoomString;

typedef struct LoomPoint {
    double x, y;
} LoomPoint;

typedef struct LoomRect {
    double x, y, width, height;
} LoomRect;

// -------------------------------------------------------------------------------------------------------------------
// Values: what a page and an app say to each other.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomValueKind;
enum {
    LOOM_VALUE_NONE,
    LOOM_VALUE_BOOL,
    LOOM_VALUE_INT,
    LOOM_VALUE_NUMBER,
    LOOM_VALUE_STRING,
    LOOM_VALUE_ITEMS,
    LOOM_VALUE_RECORD,
    // A list the engine reads a piece at a time, with read_rows. A page can loop over it and count it, nothing else.
    LOOM_VALUE_LONG_LIST
};

typedef struct LoomValue LoomValue;
typedef struct LoomField LoomField;

struct LoomValue {
    LoomValueKind kind;
    union {
        bool boolean;
        int64_t integer;
        double number;
        LoomString string;
        struct {
            const LoomValue* data;
            size_t size;
        } items;
        struct {
            const LoomField* data;
            size_t size;
        } record;
        struct {
            uint64_t id;   // chosen by the app, below 2^63
            uint64_t size; // at most what memory can hold at 8 bytes a row: 2^28 rows on a 32-bit system, 2^60 on a 64-bit one
        } long_list;
    } as;
};

struct LoomField {
    LoomString name;
    LoomValue value;
};

// -------------------------------------------------------------------------------------------------------------------
// Animations. One per item, property and component at most, so two of one property play separate components. Until
// one starts its first key shows, and once it ends the item's own value does. A curve or a spring can take an opacity, a fade or a
// shadow's opacity below 0 or above 1, and a first key can be there too: a renderer keeps opacity times fade between 0 and 1, and a
// shadow's opacity too.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomProperty;
enum {
    LOOM_PROPERTY_FRAME,         // x, y, width, height, added to the item's frame
    LOOM_PROPERTY_OPACITY,
    LOOM_PROPERTY_OFFSET,        // x, y
    LOOM_PROPERTY_SCALE,         // x, y
    LOOM_PROPERTY_ROTATION,      // around z
    LOOM_PROPERTY_TILT,          // around x, y
    LOOM_PROPERTY_FADE,
    LOOM_PROPERTY_SHIFT,         // x, y
    LOOM_PROPERTY_GROW,          // x, y
    LOOM_PROPERTY_CORNERS,       // top left, top right, bottom right, bottom left
    LOOM_PROPERTY_BACKGROUND,    // alpha, red, green, blue, 0 to 1
    LOOM_PROPERTY_FOREGROUND,    // the same
    LOOM_PROPERTY_BORDER_COLOR,  // the same
    LOOM_PROPERTY_BORDER_WIDTH,
    LOOM_PROPERTY_SHADOW,        // opacity, radius, x, y
    LOOM_PROPERTY_BLUR,
    LOOM_PROPERTY_STROKE,        // where the line starts and ends, 0 to 1
    LOOM_PROPERTY_VALUE,         // of a control
    LOOM_PROPERTY_MODEL_POSITION, // x, y, z
    LOOM_PROPERTY_MODEL_ROTATION, // x, y, z
    LOOM_PROPERTY_MODEL_SCALE    // x, y, z
};

typedef uint32_t LoomCurveKind;
enum {
    LOOM_CURVE_LINEAR,
    LOOM_CURVE_BEZIER, // x1, y1, x2, y2
    LOOM_CURVE_SPRING, // mass, stiffness, damping, and how many seconds of the spring play between the two keys
    LOOM_CURVE_HOLD    // the first value, until the next key
};

typedef struct LoomCurve {
    LoomCurveKind kind;
    double values[4];
} LoomCurve;

typedef struct LoomKeyFrame {
    double at; // 0 to 1
    double value[4];
    LoomCurve curve; // to the next key
} LoomKeyFrame;

typedef struct LoomAnimation {
    uint64_t id; // tells the animations of one item apart; two items can have the same one
    LoomProperty property;
    uint8_t components; // bit k set plays value[k] of every key; the others are left to the rest
    bool reverses; // every second time plays backwards
    double start;
    double duration; // of one time
    double times; // INFINITY for ever
    const LoomKeyFrame* keys;
    size_t key_count;
} LoomAnimation;

// How far along a curve is, from 0 to 1, at `x` of the way from one key to the next. A spring may pass 1 on its way.
// On any thread.
double loom_curve_at(const LoomCurve* curve, double x);

// -------------------------------------------------------------------------------------------------------------------
// What an item looks like.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomGradientKind;
enum { LOOM_GRADIENT_LINEAR, LOOM_GRADIENT_RADIAL, LOOM_GRADIENT_CONIC };

typedef struct LoomStop {
    double at;
    LoomColor color;
} LoomStop;

// Points are fractions of the frame.
typedef struct LoomGradient {
    LoomGradientKind kind;
    LoomPoint start; // the center, unless it is linear
    LoomPoint end;
    const LoomStop* stops;
    size_t stop_count;
} LoomGradient;

typedef struct LoomShadow {
    LoomColor color; // always opaque: opacity says how strong the shadow is, and 0 at rest that there is none
    double opacity, radius, x, y;
} LoomShadow;

typedef uint32_t LoomEdge;
enum { LOOM_EDGE_TOP, LOOM_EDGE_BOTTOM, LOOM_EDGE_LEFT, LOOM_EDGE_RIGHT };

// Colors that run from one edge of an item towards the one across. Past the length, the last color goes on.
typedef struct LoomEdgeGradient {
    LoomEdge from;
    bool share;    // the length is a fraction of the way across, and not points
    double length; // above 0
    const LoomStop* stops; // `at` is a fraction of the length
    size_t stop_count;
} LoomEdgeGradient;

typedef struct LoomBorder {
    LoomColor color;
    double left, top, right, bottom; // inside the frame
    // A border as wide on every side is dashed along its middle when dash and gap are both more than 0; dash_start is
    // how far into the pattern it begins. The dashes start after the top left corner and run clockwise, from right to
    // left too. A border of `borderSides` is never dashed.
    double dash, gap, dash_start;
    bool background_inside; // the background, its gradient and its material stop at the border, and not under it
    const LoomEdgeGradient* gradient; // drawn in place of the color; null for none
} LoomBorder;

// A point of the item, measured from its anchor, goes through these in order: `matrix`, `tilt`, `perspective`,
// `rotation`, `scale` times `grow`, then `offset` plus `shift`. `fade`, `grow` and `shift` are the engine's, for items
// that appear, leave or are pressed, so that they never meet the page's own.
typedef struct LoomStyle {
    double opacity; // times fade, of the item and everything in it as one picture
    double fade;
    LoomPoint anchor; // a fraction of the frame
    LoomPoint offset, shift;
    LoomPoint scale, grow;
    LoomPoint tilt;
    double rotation;
    double perspective; // how far the eye is; 0 for none
    const double* matrix; // 16, row by row, a point being a row; null for none

    LoomColor background;
    const LoomGradient* gradient; // over the background
    LoomString material; // drawn in place of `background`, which is its fallback: an app that doesn't know the name draws that
    const LoomBorder* border;
    const LoomShadow* shadow; // stays, with its color and an opacity of 0, while an animation fades it out
    double corners[4]; // top left, top right, bottom right, bottom left
    bool smooth_corners;
    bool clips; // what is inside, to the frame and its corners
    bool hides_back; // when turned away
    bool mirrored; // the item and everything in it, across the middle of its frame, before every other transform
    double blur; // of the item itself
} LoomStyle;

// -------------------------------------------------------------------------------------------------------------------
// What an item holds.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomItemKind;
enum {
    LOOM_ITEM_GROUP, // only holds others
    LOOM_ITEM_TEXT,
    LOOM_ITEM_IMAGE,
    LOOM_ITEM_PATH,
    LOOM_ITEM_CONTROL, // the engine keeps its value, the app draws it
    LOOM_ITEM_FIELD,   // the app's own text field
    LOOM_ITEM_CONTENT, // anything else the app draws or puts there
    LOOM_ITEM_SCROLL,
    LOOM_ITEM_SCENE
};

typedef uint32_t LoomFontFlags;
enum { LOOM_FONT_ITALIC = 1, LOOM_FONT_MONOSPACED = 2, LOOM_FONT_EVEN_DIGITS = 4 };

typedef struct LoomFont {
    LoomString family; // empty for the app's own
    double size;
    uint32_t weight; // 100 to 900
    LoomFontFlags flags;
} LoomFont;

typedef uint32_t LoomRunFlags;
enum {
    LOOM_RUN_UNDERLINE = 1,
    LOOM_RUN_STRIKETHROUGH = 2,
    LOOM_RUN_LINK = 4,
    LOOM_RUN_STARTS_LINK = 8, // the runs after it are the same link, up to the next with this or the first without a link
    // Drawn hidden under moving dust in the run's color, with nothing of its glyphs showing. A tap on it, unless the text
    // says otherwise, clears the flag from every run of the text.
    LOOM_RUN_SPOILER = 16
};

// Text in one style, or an image in the line.
typedef struct LoomRun {
    LoomString text;
    LoomString image;
    LoomPoint image_size;
    LoomFont font;
    LoomColor color;
    LoomRunFlags flags;
} LoomRun;

typedef uint32_t LoomAlign;
// `START` is the right side of a right-to-left text and `END` its left. `NATURAL` aligns each paragraph to the side it
// starts from: that of its first letter with a direction, or of the text when it has none.
enum { LOOM_ALIGN_START, LOOM_ALIGN_CENTER, LOOM_ALIGN_END, LOOM_ALIGN_NATURAL };

typedef uint32_t LoomTruncation;
enum { LOOM_TRUNCATE_END, LOOM_TRUNCATE_MIDDLE, LOOM_TRUNCATE_START };

typedef struct LoomText {
    // Stays the same until something that affects the size changes, so not for a color. The app can keep what it made to
    // measure a text under its `layout` and `max_width`, and draw with it.
    uint64_t layout;
    double max_width; // what it was last measured with; INFINITY for one line
    const LoomRun* runs;
    size_t run_count;
    LoomAlign align;
    LoomTruncation truncation;
    uint32_t max_lines; // 0 for any number
    double line_height; // 0 for the font's own
    // Where the text goes in its item: the frame less its padding. Lines are aligned across its width, and the text is
    // centred down its height. Zero when measuring.
    LoomRect bounds;
    // The item's direction: where `START` and `END` are, and how a paragraph reads when it has no letter with a direction
    // of its own. Part of what makes `layout`, as the two below are.
    bool right_to_left;
    // The user's text size where the item is, 1 for the usual one. The app applies it to font sizes and line heights, when
    // it measures and when it draws. The sizes here are without it.
    double text_scale;
    LoomString language; // where the item is, for the shapes of its letters; empty when the app has set none
} LoomText;

typedef uint32_t LoomFit;
enum { LOOM_FIT_STRETCH, LOOM_FIT_INSIDE, LOOM_FIT_FILL, LOOM_FIT_CENTER };

typedef struct LoomImage {
    LoomString name;
    LoomFit fit;
    LoomColor tint; // for an image that takes a color
    LoomRect bounds; // where it goes in its item: the frame less its padding; zero when measuring
} LoomImage;

typedef uint8_t LoomPathStep;
enum { LOOM_PATH_MOVE, LOOM_PATH_LINE, LOOM_PATH_CURVE, LOOM_PATH_CLOSE }; // 1, 1, 3 and 0 points

typedef uint32_t LoomLineEnd;
enum { LOOM_LINE_END_FLAT, LOOM_LINE_END_ROUND, LOOM_LINE_END_SQUARE };

typedef uint32_t LoomLineJoin;
enum { LOOM_LINE_JOIN_SHARP, LOOM_LINE_JOIN_ROUND, LOOM_LINE_JOIN_FLAT };

// In the item's frame.
typedef struct LoomPath {
    const LoomPathStep* steps;
    size_t step_count;
    const LoomPoint* points;
    size_t point_count;
    bool even_odd;
    LoomColor fill;
    LoomColor line;
    double line_width;
    LoomLineEnd line_end;
    LoomLineJoin line_join;
    double line_from, line_to; // the part that is drawn, 0 to 1
    double dash, gap, dash_start;
} LoomPath;

typedef uint32_t LoomControlKind;
enum {
    LOOM_CONTROL_SWITCH,
    LOOM_CONTROL_SLIDER,
    LOOM_CONTROL_PROGRESS,
    LOOM_CONTROL_SPINNER,
    LOOM_CONTROL_SEGMENTS,
    LOOM_CONTROL_CHECK_BOX,
    LOOM_CONTROL_RADIO_BUTTON, // the user only turns it on
    LOOM_CONTROL_COMBO_BOX,    // shows the chosen one of its titles; the app shows them all on LOOM_EVENT_CHOOSE
};

typedef struct LoomControl {
    LoomControlKind kind;
    LoomString look; // a variant the app knows by name; empty for the usual one
    double value; // 0 or 1 when it turns on and off; of segments, the chosen one, with a fraction while it moves
    bool mixed; // a check box that is neither on nor off, drawn with a dash; a click still turns `value` over
    double min, max, step;
    double ticks; // of a slider, how far apart its tick marks are, from `min` on; 0 for none
    const LoomString* titles; // of segments
    size_t title_count;
    LoomColor tint;
    LoomRect bounds; // as of an image
    double text_scale; // as of a text
    LoomString language;
} LoomControl;

typedef struct LoomFieldItem {
    LoomString text;
    LoomString placeholder;
    LoomString look;
    LoomFont font;
    LoomColor color;
    uint32_t max_lines;
    uint32_t max_length; // 0 for any
    bool secret;
    LoomRect bounds; // as of an image
    double text_scale; // as of a text
    LoomString language;
} LoomFieldItem;

typedef struct LoomContent {
    LoomString name;
    LoomColor tint;
    LoomRect bounds; // as of an image
    double text_scale; // as of a text
    LoomString language;
} LoomContent;

typedef uint32_t LoomScrollFlags;
enum {
    LOOM_SCROLL_ACROSS = 1, // instead of down
    LOOM_SCROLL_HIDES_BAR = 2,
    LOOM_SCROLL_BOUNCES_START = 4,
    LOOM_SCROLL_BOUNCES_END = 8,
    LOOM_SCROLL_PAGES = 16 // rests on multiples of the frame
};

// What is inside is placed as if it were scrolled to 0. When content grows before what is on screen, `min` moves and what
// is on screen doesn't. A right-to-left scroll across starts at 0 with its content to the left, so `min` is below zero.
typedef struct LoomScroll {
    LoomScrollFlags flags;
    double min, max; // how far it goes
    double ready_from, ready_to; // the rows that are prepared cover this
    double bar_start, bar_end; // how much shorter the bar is at each end
    LoomString look;
} LoomScroll;

// Keeps an item in sight while a list scrolls. Along the list, it is at its frame, pushed to the list's edge plus `inset`,
// but never past `limit`, which is in the coordinates of its frame, and infinite when nothing pushes it away. It is above
// the items beside it, wherever they come in the order.
typedef struct LoomSticky {
    LoomId scroll;
    double inset;
    double limit;
} LoomSticky;

// A row being dragged. It is drawn at `at`, in the frame of the scroll view `scroll`, above the rest of its list, sticky
// items included, and it stays there while the list scrolls under it. The scroll view still clips it. When `scroll` is 0,
// `at` is in the frame of its parent, and it is drawn above the items beside it. Its frame is still its place in the
// list: when the lift goes, the row moves there, as its animations say, and `LOOM_IS_LANDING` keeps it above the items
// beside it until it is there. A row made of several items has a lift, and then the flag, in each.
typedef struct LoomLift {
    LoomId scroll;
    LoomPoint at;
} LoomLift;

// A row's swipe actions. The app draws them behind the row and runs the swipe, and says which action ran with
// loom_port_changed on the row, its id as a string.
typedef struct LoomSwipeAction {
    LoomString id;
    LoomString title;
    LoomString icon; // an image the app knows by name; empty to show the title alone
    LoomColor color, icon_color, text_color; // 0 for the app's own
    bool destructive; // the edge action, which stays apart from the others
    bool fill; // slides the row out, for an action that removes it
} LoomSwipeAction;

// In a row marked `LOOM_IS_RIGHT_TO_LEFT`, `leading` is on the right and `trailing` on the left.
typedef struct LoomSwipe {
    const LoomSwipeAction* leading; // the first is the one a full swipe runs
    size_t leading_count;
    const LoomSwipeAction* trailing; // the last is the one a full swipe runs
    size_t trailing_count;
    double edge; // a swipe starts only this close to either side; 0 for anywhere
    double trailing_inset; // the actions stop this short of the trailing side
    bool pills; // every action as wide as the widest title
    LoomColor surface; // behind the sliding row; 0 for none
    double surface_radius, surface_inset;
} LoomSwipe;

typedef struct LoomVector {
    double x, y, z;
} LoomVector;

typedef uint32_t LoomModelKind;
enum { LOOM_MODEL_GROUP, LOOM_MODEL_FILE, LOOM_MODEL_BOX, LOOM_MODEL_SPHERE, LOOM_MODEL_PLANE, LOOM_MODEL_PAGE };

typedef struct LoomModel {
    LoomId id;
    uint32_t parent; // its index, before this one; LOOM_NO_INDEX for none
    LoomModelKind kind;
    LoomString file; // a model the app knows by name
    LoomString material; // and a look
    LoomColor color;
    LoomVector position, rotation, scale;
    LoomString clip; // the model's own animation, if it plays one
    double clip_start, clip_speed;
    LoomId page; // of a page on the model: the item inside the scene that is drawn on it
    const LoomAnimation* animations;
    size_t animation_count;
} LoomModel;

typedef uint32_t LoomLightKind;
enum { LOOM_LIGHT_AMBIENT, LOOM_LIGHT_DISTANT, LOOM_LIGHT_POINT };

typedef struct LoomLight {
    LoomLightKind kind;
    LoomColor color;
    double intensity;
    double range;
    LoomVector position; // or direction, of a distant one
} LoomLight;

typedef struct LoomCamera {
    LoomVector position, target;
    double angle; // of view, from top to bottom; 0 for none, and then `height` is
    double height;
} LoomCamera;

// y grows up and the camera looks along -z.
typedef struct LoomScene {
    LoomCamera camera;
    const LoomLight* lights;
    size_t light_count;
    const LoomModel* models;
    size_t model_count;
    bool paused;
} LoomScene;

// -------------------------------------------------------------------------------------------------------------------
// The page.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomItemFlags;
enum {
    // Not on the page any more, but its closing animation is. What is inside it is marked too, and loses animations that have
    // ended, without a change of its own.
    LOOM_IS_LEAVING = 1,
    LOOM_IS_DISABLED = 2,
    LOOM_IS_HOVERED = 4,
    LOOM_IS_PRESSED = 8,
    LOOM_IS_FOCUSED = 16,
    LOOM_TAKES_FOCUS = 32, // the keyboard can reach it, or a link in it
    LOOM_IS_ON_MODEL = 64, // drawn on a 3D model, with everything in it, and nowhere else
    LOOM_IS_RIGHT_TO_LEFT = 128, // laid out right to left; the app draws its controls, fields and content that way too
    LOOM_IS_LANDING = 256, // a row that was dropped, on its way to its place: still above the items beside it, sticky ones too
    LOOM_TAB_PASSES = 512 // with LOOM_TAKES_FOCUS: Tab goes past it; `LOOM_POINTER_FOCUSES` says what a press does
};

typedef struct LoomItem {
    LoomId id;
    LoomItemKind kind;
    LoomItemFlags flags;
    LoomRect frame; // in its parent
    LoomString name; // the id the page gives it; empty for none
    const LoomStyle* style; // null when there is nothing to it
    const LoomSticky* sticky;
    const LoomLift* lift; // null when it isn't lifted
    const LoomSwipe* swipe;
    const LoomAnimation* animations;
    size_t animation_count;
    const LoomValue* modifiers; // the app's own, in the page's order: a list of [name, arguments...]; null for none
    union { // by kind
        const LoomText* text;
        const LoomImage* image;
        const LoomPath* path;
        const LoomControl* control;
        const LoomFieldItem* field;
        const LoomContent* content;
        const LoomScroll* scroll;
        const LoomScene* scene;
    } as;
} LoomItem;

typedef uint32_t LoomChangeFlags;
enum {
    LOOM_CHANGE_ADDED = 1, // everything about it
    LOOM_CHANGE_FRAME = 2,
    LOOM_CHANGE_STYLE = 4, // and `sticky` and `lift`
    LOOM_CHANGE_CONTENT = 8, // `as`, `flags`, `swipe` and `modifiers`
    LOOM_CHANGE_ANIMATIONS = 16,
    LOOM_CHANGE_CHILDREN = 32 // which items are directly inside it, or their order
};

typedef struct LoomChange {
    uint32_t index; // into the `places` of the port
    LoomChangeFlags what;
} LoomChange;

typedef uint32_t LoomCursor;
enum { LOOM_CURSOR_ARROW, LOOM_CURSOR_HAND, LOOM_CURSOR_TEXT, LOOM_CURSOR_RESIZE_X, LOOM_CURSOR_RESIZE_Y };

typedef uint32_t LoomRole;
enum {
    LOOM_ROLE_GROUP,
    LOOM_ROLE_TEXT,
    LOOM_ROLE_HEADING,
    LOOM_ROLE_IMAGE,
    LOOM_ROLE_LINK,
    LOOM_ROLE_BUTTON,
    LOOM_ROLE_CHECK_BOX,
    LOOM_ROLE_RADIO_BUTTON,
    LOOM_ROLE_SWITCH,
    LOOM_ROLE_SLIDER,
    LOOM_ROLE_PROGRESS,
    LOOM_ROLE_TAB,
    LOOM_ROLE_LIST,
    LOOM_ROLE_ROW,
    LOOM_ROLE_FIELD,
    LOOM_ROLE_CONTENT, // the app describes it
    LOOM_ROLE_COMBO_BOX // its `value_text` is the chosen title, and a press opens it
};

typedef uint32_t LoomSpokenFlags;
enum {
    LOOM_SPOKEN_PRESS = 1,
    LOOM_SPOKEN_MENU = 2,
    LOOM_SPOKEN_TOGGLE = 4, // a switch or a check box, which is on or off
    LOOM_SPOKEN_ON = 8,
    LOOM_SPOKEN_SELECTABLE = 16, // a radio button, a title of segments, or what the page says is selected or not
    LOOM_SPOKEN_SELECTED = 32,
    LOOM_SPOKEN_FOCUSABLE = 64, // loom_port_focus can bring the keyboard to it
    LOOM_SPOKEN_DISABLED = 128,
    LOOM_SPOKEN_HAS_VALUE = 256, // `value`, `min` and `max`
    LOOM_SPOKEN_MIXED = 512 // a check box that is neither on nor off, with LOOM_SPOKEN_TOGGLE and without LOOM_SPOKEN_ON
};

// What a screen reader says about an item, or a part of one.
typedef struct LoomSpoken {
    LoomId item;
    // The index of a link's first run in a text or of a title in segments, and LOOM_NO_INDEX for the whole item. A text
    // that is all one link is that link, with its part.
    uint32_t part;
    uint32_t parent; // its index; LOOM_NO_INDEX for none
    uint32_t end; // the index after the last one inside it
    LoomRole role;
    LoomSpokenFlags flags;
    LoomString label, value_text, help;
    double value, min, max;
    double step; // of a slider, by one key
    // Which row of its section this is, from 1, and of how many, though only those that are built are here. A heading
    // starts a section and isn't counted, but a list whose headings are among rows the app holds is counted whole.
    // 0 for none, and for rows inside another row. A radio button outside a list has its place among those of its group.
    uint64_t place, places;
    const LoomString* actions; // others it has, by name
    size_t action_count;
} LoomSpoken;

typedef uint32_t LoomSpokenChangeFlags;
enum {
    LOOM_SPOKEN_CHANGE_ADDED = 1, // everything about it
    LOOM_SPOKEN_CHANGE_NAME = 2, // and `help`
    LOOM_SPOKEN_CHANGE_VALUE = 4, // in words or in numbers
    LOOM_SPOKEN_CHANGE_STATE = 8, // `role`, `flags` and `actions`
    LOOM_SPOKEN_CHANGE_CHILDREN = 16 // which ones are directly inside it, or their order
};

typedef struct LoomSpokenChange {
    uint32_t index; // LOOM_NO_INDEX, after all the others, for those directly in the port
    LoomSpokenChangeFlags what;
    LoomSpokenFlags flags; // those that differ, with LOOM_SPOKEN_CHANGE_STATE
} LoomSpokenChange;

typedef struct LoomSpokenGone {
    LoomId item;
    uint32_t part;
} LoomSpokenGone;

// An item, and where it is among the items of its port.
typedef struct LoomPlace {
    uint32_t parent; // its index; LOOM_NO_INDEX for the first item
    uint32_t end; // the index after the last item inside this one
    // The same one as in the last frame when nothing in it changed. Once a frame is given back, the address of an item in it
    // says nothing about whether that item changed: the next frame can have it changed at the same address. `changes` in
    // LoomPortUpdate says it, for all but what is inside an item that leaves, as LOOM_IS_LEAVING says.
    const LoomItem* item;
} LoomPlace;

typedef uint32_t LoomPortState;
enum {
    LOOM_PORT_READY,
    // For its size, for states that the app hasn't set, or to be shown for the first time. It has no items, or after a
    // reload still the old ones.
    LOOM_PORT_WAITS,
    LOOM_PORT_FAILED // for good: a fault in the engine stopped it, and it has no items
};

typedef struct LoomPortFrame {
    LoomPort port;
    LoomPortState state;
    LoomString why; // it isn't ready, as loom_error says it
    double width, height; // what it was given, and what its content takes where that was INFINITY
    // The whole page. An item comes before what is inside it, and is drawn under it and under what follows.
    const LoomPlace* places;
    size_t place_count;
    // What has focus, 0 for nothing, and which part of it, as in loom_port_focus. The app draws the ring, around
    // loom_port_corners; none is needed around its own controls.
    LoomId focused;
    uint32_t focused_part;
    double moving_until; // when its last animation ends; less than now when none runs
    // When the last item that came here from another port, as `port_at` in LoomApp says, is at its place; less than now when
    // none is on its way. Until then such an item can be drawn outside of the port, anywhere between the two: what the app
    // clips around the port cuts it there, and a port drawn later covers it.
    double flying_until;
} LoomPortFrame;

// All that is needed to draw a window. It never changes, and any thread can read it, also while the engine makes the next
// one, until the app gives it back.
typedef struct LoomFrame {
    LoomRoot root;
    double now;
    double scale;
    // Of the environment it was made with: which images and fonts its names stand for.
    uint64_t assets;
    const LoomPortFrame* ports; // in the order in which they were made; a hidden one is as it was
    size_t port_count;
} LoomFrame;

// What changed in one port since the last update of its root.
typedef struct LoomPortUpdate {
    LoomPort port;
    uint32_t index; // of the port in the frame's `ports`
    // In the order of `places`, each item once.
    const LoomChange* changes;
    size_t change_count;
    // With everything inside them.
    const LoomId* removed;
    size_t removed_count;

    // In reading order. Empty unless a screen reader is on. It can be read until this port is in an update again, or is
    // freed.
    const LoomSpoken* spoken;
    size_t spoken_count;
    // Since the last update, in the order of `spoken`, each once. A row or a radio button of which only `place` or
    // `places` changed isn't here: a new first row moves them all.
    const LoomSpokenChange* spoken_changes;
    size_t spoken_change_count;
    // Every one that is gone, those inside others too. What was inside one and isn't here is now inside another.
    const LoomSpokenGone* spoken_removed;
    size_t spoken_removed_count;

    // The rest holds until this port is in an update again, and `tooltip` can be read until then, or until it is freed.

    LoomCursor cursor;
    // The page keeps the pointer with this `id` until it is up, although the answer to its press didn't say so: a
    // finger or a pen held a row until it lifted, or an item until its menu opened. While `keeps_pointer` is true, the
    // app's lists must not scroll with it, in either direction. It is true from the hold on, before the pointer moves
    // too, and until that pointer is up or cancelled, also if the row goes back or the menu closes before that. It is
    // false for the next press with the same `id`, from the update after that press on.
    bool keeps_pointer;
    uint32_t kept_pointer;
    LoomId tooltip_item;
    LoomString tooltip;
} LoomPortUpdate;

// Everything in it can be read until the next update of the root, or until the root is freed, but the frame, and what
// LoomPortUpdate says is kept for longer.
typedef struct LoomUpdate {
    const LoomFrame* frame; // held for the app until loom_frame_free, once for each update that gave it
    const LoomPortUpdate* ports; // only those in which something changed, also their cursor, kept pointer or tooltip
    size_t port_count;
    double next; // when the root needs another update, if nothing happens before; INFINITY for never
} LoomUpdate;

// Gives back one hold. On any thread. What no other frame has is freed in the context's next call on its own thread.
void loom_frame_free(const LoomFrame* frame);

// A value that an animation of a frame gives.
typedef struct LoomSample {
    uint32_t port; // its index in the frame's `ports`
    uint32_t place; // the item's index in its `places`
    LoomProperty property;
    uint8_t components; // bit k set: value[k] counts, as in LoomAnimation
    double value[4];
} LoomSample;

// Every value that the frame's animations give at `now`, in the order of the ports and their places. Writes at most
// `capacity` of them and gives how many there are. An animation that hasn't started gives its first key, and one that has
// ended gives nothing: the item's own value counts. Those of the models in a 3D scene aren't here. On any thread.
// Not written yet: it gives 0. An app plays the animations with loom_curve_at.
size_t loom_frame_sample(const LoomFrame* frame, double now, LoomSample* samples, size_t capacity);

// -------------------------------------------------------------------------------------------------------------------
// What the engine asks the app, always on the context's own thread and inside a call the app made. The app answers at
// once, and what it is given can be read until it returns. LoomApp says what it can call meanwhile.
// -------------------------------------------------------------------------------------------------------------------

typedef struct LoomTextSize {
    double width, height;
    double baseline; // of the first line, from the top
    double last_baseline; // of the last line, from the top
    uint32_t lines; // 0 for what has no text: the baselines and `line_end` aren't read, and it counts as full
    // How far the last line reaches from the side where the item's direction starts, the right when it is right to left:
    // with the ellipsis, and without the spaces at its end. 0 for an empty line, after a line break. INFINITY for a line
    // that something at its end can't follow: one in the middle or at the other side.
    // Not written yet: it isn't read, and of what `measure` gives only `width` and `height` are.
    double line_end;
} LoomTextSize;

// What an item would like to be, of those the app draws.
typedef struct LoomMeasure {
    LoomItemKind kind;
    union {
        const LoomImage* image;
        const LoomControl* control;
        const LoomFieldItem* field;
        const LoomContent* content;
    } as;
    double max_width, max_height; // INFINITY for no limit
} LoomMeasure;

// What `format` is asked for, with its arguments. Each is answered with a string, but LOOM_FORMAT_UTC_OFFSET.
typedef uint32_t LoomFormat;
enum {
    LOOM_FORMAT_NUMBER,        // a number, and the most digits after the point, or none for the language's own
    LOOM_FORMAT_PERCENT,       // a fraction, 0.25 for 25%, and the most digits after the point, or none
    LOOM_FORMAT_CURRENCY,      // a whole amount in the currency's smallest unit, cents for USD, and its code: 2 to 8 capital
                               // letters or digits, such as ISO 4217's, or XTR for Stars, which counts whole Stars
    LOOM_FORMAT_DATE,          // seconds since 1970, and a LoomDateStyle
    LOOM_FORMAT_RELATIVE_DATE, // seconds since 1970, and the time it is said relative to, such as "in 2 hours"
    LOOM_FORMAT_FILE_SIZE,     // a number of bytes
    LOOM_FORMAT_DURATION,      // a number of seconds, and a LoomDurationStyle
    LOOM_FORMAT_UTC_OFFSET     // seconds since 1970, or none for now; answered with the user's offset from UTC in seconds
};

typedef uint32_t LoomDateStyle;
enum {
    LOOM_DATE_SHORT,
    LOOM_DATE_MEDIUM,
    LOOM_DATE_LONG,
    LOOM_DATE_TIME,              // the time alone, short
    LOOM_DATE_DATE_TIME,         // a medium date and a short time
    LOOM_DATE_RELATIVE_DATE_TIME // the same, with "Today" or "Yesterday" for a date that is near
};

typedef uint32_t LoomDurationStyle;
enum {
    LOOM_DURATION_UNITS, // hours, minutes and seconds, named
    LOOM_DURATION_CLOCK  // as a clock shows them, such as 1:05
};

typedef struct LoomAnswer LoomAnswer;

// Copies the value. Nothing answered is none.
void loom_answer(LoomAnswer* answer, const LoomValue* value);
// In its place, when the app's code failed. For `call`, `subscribe` and `read_rows` it is a LOOM_FAULT_APP with `message`
// as its `details`, and it stops what asked, also in a page whose file doesn't say where its mistakes can be; elsewhere
// it is as no answer. Of the two, the last one called counts.
void loom_answer_failed(LoomAnswer* answer, LoomString message);
// Beside loom_answer, before or after it, when the app's code failed for one row that `read_rows` asked for: the one at
// `first + index`. What the answer has in its place isn't read, and the other rows count. That row alone is left out until
// it is read again, such as after loom_port_rows_changed, with a LOOM_FAULT_APP and `message` as its `details`, told once
// for each read that fails. An `index` that wasn't asked for does nothing, nor does any in the answer to something else.
// After loom_answer_failed, all rows failed.
void loom_answer_row_failed(LoomAnswer* answer, uint64_t index, LoomString message);

typedef uint32_t LoomRowPlace;
enum {
    LOOM_ROW_UNKNOWN, // the engine looks for it
    LOOM_ROW_FOUND,
    LOOM_ROW_NOWHERE  // no row of the list has the key, and none is read to check it
};

// For whom the engine asks.
typedef struct LoomCaller {
    LoomRoot root;
    LoomPort port;
    uint64_t tag; // the port's
} LoomCaller;

// A mistake that stopped a part of a page. In a page whose file doesn't say where its mistakes can be, an index outside its
// list gives nil, so does a function that calls too deep or an expression with too many steps, a loop with too many steps
// ends, a size that isn't a number counts as none, and the app isn't told.
typedef uint32_t LoomFaultKind;
enum {
    LOOM_FAULT_INDEX,     // an index outside its list
    LOOM_FAULT_NUMBER,    // a size that isn't a number; `details` names it, such as `width`
    LOOM_FAULT_RECURSION, // too deep
    // Too many steps, of an expression or of the loops in an action. Of those, `at` is the one that last went round, which
    // can have ended since.
    LOOM_FAULT_STEPS,
    LOOM_FAULT_APP,       // the app's own code, by loom_answer_failed or loom_answer_row_failed
    LOOM_FAULT_ENGINE     // a mistake in the engine
};

typedef uint32_t LoomFaultStops;
enum {
    LOOM_STOPS_ACTION,   // the rest of an action; what is shown stays, and so does what the action changed before
    LOOM_STOPS_BOUNDARY, // a row, or the page, until something that it reads changes; the rest of the port goes on
    LOOM_STOPS_PORT,     // for good
    LOOM_STOPS_ROOT      // for good, with all its ports
};

typedef struct LoomSource {
    LoomString file;
    uint32_t line; // from 1; 0 when it isn't known
} LoomSource;

// Not written yet: `used`.
typedef struct LoomFault {
    LoomFaultKind kind;
    LoomFaultStops stops;
    LoomRoot root;
    LoomPort port; // 0 when it is about the whole root; the number that loom_port_create will give, while that runs
    uint64_t tag; // the port's
    LoomString page; // the name that it was loaded or compiled with
    LoomString component; // empty when it isn't in one
    LoomSource at;
    LoomSource used; // where the component is used
    // Where in the engine's own code a LOOM_FAULT_ENGINE began. Empty when it isn't known, as when other code in the
    // library put a panic hook of its own in place of the engine's and doesn't call that one.
    LoomSource engine;
    LoomString message; // the same text for every fault of this kind
    // Such as "index 7, 3 items", what the app said in a failed answer, or the text of a panic. It can quote the page's
    // data or what a user wrote, so it isn't for a report that leaves the device.
    LoomString details;
} LoomFault;

// One set for all roots and ports of a context. None of these may call the context, about any root or port: such a call
// fails with LOOM_BAD_CALL and does nothing, or finds nothing. loom_answer, loom_answer_failed,
// loom_answer_row_failed, loom_event_free and what works on any thread can always be called, and `measure` has an
// exception. None may throw or unwind into the engine: that ends the app.
typedef struct LoomApp {
    void* context;

    // Any of these may be called with the same text many times, so it should be quick.
    void (*measure_text)(void* context, const LoomText* text, LoomTextSize* size);
    // The run at a point of the text, or LOOM_NO_INDEX.
    uint32_t (*text_at)(void* context, const LoomText* text, LoomPoint size, LoomPoint point);
    // No port has a text with this layout any more, and no frame that the app holds. One that was only in a frame is
    // forgotten in a later call than loom_frame_free, also when its port or root is gone by then. A context, a root or a
    // port forgets its texts as it is freed, so this must still answer then. Layouts are unique across every context, so
    // contexts may share one set of texts.
    void (*forget_text)(void* context, uint64_t layout);
    // False when the app has no wish. Inside it, the app can also call loom_port_create and every function about another
    // port, of any root, for a control that has a port in it. One that waits for an answer itself gets LOOM_BAD_CALL. What
    // the app changes there is in the next update of the port's root, for which `wake` asks, or already in the one that
    // runs, if the port's turn is still to come. A port that is freed there is gone at once, but its sources end and its
    // texts are forgotten only as the call that asked returns. Events are read after that call, as always.
    bool (*measure)(void* context, const LoomCaller* caller, const LoomMeasure* what, LoomTextSize* size);

    // `function` is an index into `functions`. Asked whenever the page needs the value, so it should be quick.
    void (*call)(void* context, const LoomCaller* caller, uint32_t function, const LoomValue* arguments, size_t count,
                 LoomAnswer* answer);
    // The page wants a value and every later one. The app may answer with the first, and delivers the rest.
    void (*subscribe)(void* context, const LoomCaller* caller, uint64_t subscription, uint32_t function,
                      const LoomValue* arguments, size_t count, LoomAnswer* answer);
    void (*unsubscribe)(void* context, uint64_t subscription);
    // Answered with items, a row each. A list's id is the app's, and counts within its port.
    void (*read_rows)(void* context, const LoomCaller* caller, uint64_t list, uint64_t first, uint64_t count,
                      LoomAnswer* answer);
    // Optional. Where the row is whose `key` in the page equals this one, for `scroll.toRow`, when no row that is built
    // has it: LOOM_ROW_FOUND with its place in `row`, counted as `read_rows` counts. The engine reads that row and
    // compares its key. When it differs, or the place is outside the list, or the answer is LOOM_ROW_UNKNOWN, it reads
    // from the first row on instead, and at most 10,000 rows for each id and key in an update. Without this it always
    // does. LOOM_ROW_NOWHERE is believed: nothing is read. It should be quick.
    LoomRowPlace (*row_with_key)(void* context, const LoomCaller* caller, uint64_t list, const LoomValue* key,
                                 uint64_t* row);
    // A string of the app's, in `language`, with the arguments filled in; empty for the user's own. Asked once in a
    // context for each language, key and arguments, until loom_context_locale. With no answer, the key is the string, with
    // the arguments put in its %@. For rows that can be moved and a screen reader, the engine asks for four of its own:
    // "Move up", "Move down", "Move earlier" and "Move later".
    void (*string)(void* context, LoomString language, LoomString key, const LoomValue* arguments, size_t count,
                   LoomAnswer* answer);
    // In `language`, and in the user's region and time zone. Asked once in a context for each language, format and
    // arguments, until loom_context_locale, but the offset from UTC now, which is asked each time, and a date with "Today"
    // or "Yesterday", which each port asks for, and again when the user's day changes. With no answer the page gets none,
    // and an offset of 0.
    void (*format)(void* context, LoomString language, LoomFormat format, const LoomValue* arguments, size_t count,
                   LoomAnswer* answer);

    // Where the port's top left corner is in its window, in points. When its element has left the window, the last place
    // that the app knows. False when the app can't say, or can't draw outside of the port.
    //
    // It is for items with `matchedGeometry`: one that leaves a port and one of the same name that comes in another port of
    // the root, in the same update, are one item that flies from the first place to the second, as inside one page. The port
    // that it comes to draws it from the first frame on, with an animation of its frame that starts at the other place, and
    // `flying_until` in LoomPortFrame says for how long. The one that leaves is gone at once.
    // - What a hidden or a freed port showed leaves, and what a port shows that is new or shown again comes. So the engine
    //   asks inside loom_port_show and loom_port_free too, when the port shows an item with such a name. It keeps that place
    //   until the next update of the root. The port that the item comes to has to be ready in that update, with its size.
    // - Otherwise it asks in loom_root_update, about the two ports of a flight that is about to start. A port whose page has
    //   no such name is never asked about.
    // - The curve is that of the item that comes, or of a `withAnimation` or `meta structuralAnimation` in its port or in
    //   the port that is left. In a port that is hidden or freed, `meta structuralAnimation` doesn't count. Without any, or
    //   when `port_at` gives false for one of the two, both come and go as any other item.
    // - An item whose name leaves and comes in one port flies inside that port. While another port still shows the item that
    //   the name stands for there, nothing flies from it. What comes or goes with a reload doesn't fly either, unless the
    //   port is new or shown again, and a reload ends the flights in its port. When two leave with one name, the one in a
    //   port that was hidden or freed flies, or else the one in the oldest port, and the other just leaves.
    // - Places are asked for once, when the flight starts: a port that the app moves during a flight takes the item along.
    //   Sizes are in points, so in a port that the app draws at another scale the flight starts at another size.
    bool (*port_at)(void* context, LoomRoot root, LoomPort port, LoomPoint* at);

    // Called at once, inside the call in which it happened. A boundary that stays stopped tells it once, and again when
    // it starts again and fails again, or when it is stopped by a mistake at another place. A mistake in a row that is
    // inside a stopped one is told once that one starts again. In the actions of a port, each kind of fault is told once
    // for each line, and again after a reload.
    void (*fault)(void* context, const LoomFault* fault);

    // The root needs an update on its next frame.
    void (*wake)(void* context, LoomRoot root);

    // What pages can call. A page that uses another doesn't load.
    const LoomString* functions;
    size_t function_count;
} LoomApp;

// -------------------------------------------------------------------------------------------------------------------
// What the app tells the engine.
// -------------------------------------------------------------------------------------------------------------------

typedef uint32_t LoomStatus;
enum {
    LOOM_OK,
    LOOM_BAD_CALL,  // a mistake in the app, such as the wrong thread
    LOOM_BAD_PAGE,  // a mistake in the page; loom_error says where
    // A fault in the engine stopped the port or the root, for good; it can only be freed. One that belongs to no root
    // stops every root that the context has, and it can still make new ones.
    LOOM_FAILED,
    LOOM_NOT_READY, // the page needs states that the app hasn't set; loom_error names every one
    LOOM_GONE       // there is no such root or port any more
};

// The last error of this thread, until its next call. It can quote what a page or an app said, so it isn't for a report
// that leaves the device.
LoomString loom_error(void);

// A page can be used by any number of ports, on any thread, and they go on without it when it is freed.
typedef struct LoomPage LoomPage;
// From the file the compiler made. `name` is the app's own for the page and begins every error about the file; it may be
// empty. LoomFault has it too. The engine copies what it needs, so `data` and `name` can be freed after.
LoomStatus loom_page_load(const void* data, size_t size, LoomString name, LoomPage** page);
void loom_page_free(LoomPage* page);
// What the page says about itself, in a `meta` line; false when it doesn't. It can be read until loom_page_free.
bool loom_page_meta(const LoomPage* page, LoomString name, LoomValue* value);

typedef struct LoomNamedColor {
    LoomString name;
    LoomColor color;
    const LoomEdgeGradient* gradient; // what a border draws for the name, and anything else draws the color; null for none
    LoomString material; // what a background of the name draws, in `LoomStyle.material`, the color being its fallback; empty for none
} LoomNamedColor;

typedef struct LoomNamedFont {
    LoomString name;
    LoomFont font;
    double line_height;
} LoomNamedFont;

// ---- The context: one for a thread, with all its windows ----

// The context, its roots and its ports belong to the thread that made it: a call from another gets LOOM_BAD_CALL, or finds
// nothing. An app can have several, which share nothing but pages.
//
// All times are in seconds on one clock that only goes forward, such as the app's frame clock: each `now`, the input's
// `time`, animations and `next`. A port remembers the latest time that it ran to and never goes back. A call about one port
// first runs that port up to `now`, so what was due in it before happens first, and runs no other.
//
// The functions and callbacks in `app` are the same for every window. It is copied.
LoomStatus loom_context_create(uint32_t interface_version, const LoomApp* app, LoomContext** context);
// Frees its roots, its ports and the events that weren't given back too, and calls `unsubscribe` and `forget_text` for
// them. LOOM_BAD_CALL, and nothing happens, while the app holds a frame.
LoomStatus loom_context_free(LoomContext* context);
// The app would answer `string` and `format` differently now, in the same language: the user chose another region or time
// zone, or the app has new texts. The engine asks for all of them again. Another language is in the environment; an app that
// leaves it empty there calls this for one.
LoomStatus loom_context_locale(LoomContext* context);

// ---- The environment ----

typedef uint32_t LoomEnvironmentParts;
enum {
    LOOM_ENVIRONMENT_DARK = 1,
    LOOM_ENVIRONMENT_HIGH_CONTRAST = 2,
    LOOM_ENVIRONMENT_RIGHT_TO_LEFT = 4,
    LOOM_ENVIRONMENT_REDUCED_MOTION = 8,
    LOOM_ENVIRONMENT_POWER_SAVING = 16,
    LOOM_ENVIRONMENT_TEXT_SCALE = 32,
    LOOM_ENVIRONMENT_LANGUAGE = 64
};

typedef struct LoomEnvironment {
    // Names that aren't in a list are those of the level above.
    const LoomNamedColor* colors;
    size_t color_count;
    const LoomNamedFont* fonts;
    size_t font_count;
    const LoomField* values; // the app's own; one that no page uses is ignored
    size_t value_count;

    LoomEnvironmentParts parts; // which of these count; the others are those of the level above
    bool dark;
    bool high_contrast;
    bool right_to_left;
    bool reduced_motion;
    bool power_saving;
    double text_scale; // 1 for the usual size
    LoomString language; // such as "it" or "pt-BR"

    // Read for the context only. The app gives another number when a name of an image or of a font family stands for
    // something else than before.
    uint64_t assets;
} LoomEnvironment;

// All that is set for the context, for one window or for one port, whenever a part of it changes. The nearest value counts,
// and one that is set nowhere is false, 1 for the text's size and empty for the language. The context's comes before the
// first update and has a `text` color, which text without a color of its own takes. NULL takes a root's or a port's away.
//
// Each root shows all that changed in its next update, at once. What has an `.animation` in the page moves to its new
// value, and the rest has it at once, also what a `withAnimation` changes in that update. Nothing plays its entrance or
// exit in it, and what was already moving, coming or going goes on. Nothing starts to move when the port also has
// another size, scale, `halves_up` or page in that update, after loom_context_locale, or when the user's day changes.
//
// The page's calls to the app's functions are made again. States, timers, focus and calls that wait stay. With other
// `assets`, every item with an image or a text is in `changes`, with LOOM_CHANGE_CONTENT.
//
// LOOM_BAD_CALL, and nothing changes, when a value is of another kind than an open page uses.
LoomStatus loom_context_environment(LoomContext* context, const LoomEnvironment* environment);
LoomStatus loom_root_environment(LoomContext* context, LoomRoot root, const LoomEnvironment* environment);
LoomStatus loom_port_environment(LoomContext* context, LoomPort port, const LoomEnvironment* environment);

// ---- Roots: one for a window, with its frames ----

// What belongs to the device, the window or the user, and not to a part of a page.
typedef struct LoomRootSettings {
    // How many of the app's own pixels a point is: an app whose pixel is two of the screen's passes its own scale, and gets
    // edges on its own pixels. A length in the page, `v` points, is `round(|v| * scale - 0.01)` pixels, or
    // `round(|v| * scale)` with `halves_up`, with its sign, and never 0 unless `v` is.
    double scale;
    bool halves_up; // a length of half a pixel rounds up, as in XAML, and not down
    double hold_time;     // seconds a press must last to become a hold; 0 for the engine's 0.35
    double drag_distance; // points a press must move to become a drag; 0 for the engine's 3
    bool hover_keeps_press; // what is pressed stays hovered until the release, wherever the pointer goes
    bool hover_includes_parents; // a hovered item's hoverable parents are hovered too, as in Qt
    bool screen_reader;
    bool active; // the window is in front
    // How large a list or a ScrollView becomes at most, in points, in a direction in which its port takes the size of its
    // content. A longer one scrolls, and builds the rows near what it shows. The app gives the size of its window, again
    // whenever that changes. A Pager ends there too, and is as wide as that where nothing gives it a width. A port that its
    // lists make higher than this gets as high as this, and they the height that the rest leaves. 0 for the engine's 2000,
    // and never INFINITY.
    LoomPoint largest;
} LoomRootSettings;

LoomStatus loom_root_create(LoomContext* context, const LoomRootSettings* settings, LoomRoot* root);
// Frees its ports too, and calls `unsubscribe` and `forget_text` for them, but nothing else.
LoomStatus loom_root_free(LoomContext* context, LoomRoot root);
// All of them, whenever one changes.
LoomStatus loom_root_settings(LoomContext* context, LoomRoot root, const LoomRootSettings* settings);

typedef struct LoomPageSwap {
    const LoomPage* from;
    const LoomPage* to;
} LoomPageSwap;

// Another version of pages, for an app that shows them as they are edited: every port of the root that shows a `from` has
// its `to` from now on, all in the next update. A `from` that no port shows does nothing. When a page doesn't load,
// loom_error names it and no port changes. The app frees an old page once it has reloaded every root.
// A state that isn't at its first value keeps the value if the new page has a state of that name with the same kind of
// value; every other state starts at the new page's first value, so the app sets its own again. The environment and the size
// stay, and so does where each list is scrolled, by its `id` or its order on the page. The focus goes to the item with the
// same `id`, or nowhere. The calls the page waits for are cancelled, its subscriptions end and its timers stop. The next
// update says that every item was removed and the new page's were added, and nothing plays its entrance. A port whose new
// page waits for states shows the old one until then. From a page that needs states or works out first values, a value the
// app set is kept also if it is the state's first. One that is of another kind than the new page's state isn't, and a page
// that needs it asks again.
LoomStatus loom_root_reload(LoomContext* context, LoomRoot root, const LoomPageSwap* pages, size_t count);

// Runs every port of the root up to `now`, lays out what changed and gives a frame: the same one again when nothing did. The
// app calls it on the window's next frame after `wake`, or at `next`. `utc` is the time of day at `now`, in seconds since
// 1970 in UTC, which the page reads as the time. LOOM_BAD_CALL while the context has no environment.
// A page can need states from the app. Until each of them was set once, with any value, its port waits and nothing of the
// page runs, while the others go on. The first value the app sets after that calls `wake`, to update again. A page can also
// work out the first values of its states: once, in the first update or loom_port_measure that runs it, from what the app
// set by then, and never for a state the app set. Events sent to either page before that run in it, after the first values,
// and input before it does nothing. The same goes for a page whose actions or first values ask for the time.
LoomStatus loom_root_update(LoomContext* context, LoomRoot root, double now, double utc, const LoomUpdate** update);

// ---- Ports: a place in a window that shows a page ----

// `tag` is the app's own number, which comes back with every callback and event about the port. LOOM_BAD_PAGE when the
// page can't run here: it uses a function that the app doesn't have, or a value of the environment as another kind.
LoomStatus loom_port_create(LoomContext* context, LoomRoot root, const LoomPage* page, uint64_t tag, LoomPort* port);
// Unsubscribes its sources and drops the events that the app hasn't read. The calls it waits for are not cancelled one by
// one. A port that failed is freed too; if freeing it faults, its memory is kept rather than the app stopped.
LoomStatus loom_port_free(LoomContext* context, LoomPort port);

// In points. INFINITY for a direction in which the port takes the size of its content: LoomPortFrame says what it became.
// The app gives INFINITY again for as long as that holds, and not the size that came out. The port has no items until its
// first call. A change of the size stops the animations of the next update. A size within a thousandth of a pixel of a
// whole pixel counts as that pixel.
// With INFINITY the port grows with its content, but a list or a ScrollView in it only up to `largest` of the root's
// settings, or to the port's own from loom_port_largest. In a port that gets higher than that, they get lower until all of it
// fits. Only what doesn't scroll makes it higher still. A Pager is as high as its page, so while it turns, the port's size
// may change with each loom_port_scrolled.
LoomStatus loom_port_resize(LoomContext* context, LoomPort port, double width, double height);
// A `largest` of the port's own, instead of the one in its root's settings. 0 for the root's in that direction. It may come
// before the port has a size, and has no effect in a direction with one. Another `largest`, here or in the settings, stops
// the animations of the next update in a port with INFINITY in that direction, also when no list is in it.
LoomStatus loom_port_largest(LoomContext* context, LoomPort port, double width, double height);
// How large the port is with its last loom_port_resize, for an app whose layout needs to know before the next update. It
// lays out this port and no other, with all that the app has set, and runs no timer. What changed is shown, and animates, in
// the next update. A change without an animation that was measured doesn't join the animation of one that comes after it.
// The pointer meets what is on the screen until that update, but an item that the measure removed takes no input any more.
// Keys and a drop between the two go by the measured rows. `onChange` of a `.geometry` or a scroll offset, and `onPage`,
// run in a measure: an app that tries several sizes gets the events of each, and they may come before the frame. The order
// that avoids this is input first, then one measure, then the update.
// `now` and `utc` are for a page that runs for the first time. LOOM_NOT_READY while the port waits for its size or for
// states. LOOM_BAD_CALL while the context has no environment.
LoomStatus loom_port_measure(LoomContext* context, LoomPort port, double now, double utc, LoomPoint* size);
// Whether the port can be seen; a new one can. A hidden one keeps its states and its last items. Its timers and animations
// stop, and its sources go on. When it is shown again, the next update runs what was due meanwhile, a repeating timer once.
// Whatever that update changes is there at once, without an animation. Only an item with `matchedGeometry` still flies in
// from another port, key frames that repeat for ever start, and an animation that was under way when the port was hidden
// goes on if its time isn't over and it still ends at the same place.
// Hiding it can ask `port_at`, and so can loom_port_free.
LoomStatus loom_port_show(LoomContext* context, LoomPort port, bool shown);

typedef uint32_t LoomEventKind;
enum {
    LOOM_EVENT_CALL,   // the page calls one of the app's functions; unless `call` is 0, it waits for loom_context_answer
    LOOM_EVENT_NAMED,  // the page reports something; "link" with its URL is a link the page leaves to the app
    LOOM_EVENT_SCROLL, // a list should scroll
    LOOM_EVENT_FOCUS,  // the keyboard should go to `item` when it is one of the app's own controls, to the page when it
                       // is another item, and back to the app when it is 0; the arguments are those of `ui.focus`
                       // after the id
    LOOM_EVENT_CANCEL, // the page stopped waiting for `call`, so the app can stop what it started
    LOOM_EVENT_FAILED, // an `await` with no `catch` failed and its handler stopped; `function` is the app's function
                       // that failed, or LOOM_NO_INDEX, and the one argument is the error
    LOOM_EVENT_STATE,  // the page changed the state `name`, which the app watches; the one argument is its value
    LOOM_EVENT_CHOOSE, // the user opens the combo box `item`: the app shows its titles, over it, and tells the one
                       // chosen with loom_port_changed
    LOOM_EVENT_GLIDE   // the list `item` moves at `to` points a second towards `until`, the place where the end of the
                       // list, or its start when `to` is negative, comes into sight, and stops there; at 0 it stops
                       // where it is. `until` is a place like `at` of loom_port_scrolled, which says where the list is
                       // on the way, with `until` as its `rest`. A new glide takes the place of the last, and any other
                       // scroll ends it: once the list rests, with `at` at `rest`, the page sends another if a row is
                       // still held near the end. After a new page is loaded into the port, a stop can be about a list
                       // that is gone: there is nothing left to stop
};

typedef struct LoomEvent {
    LoomEventKind kind;
    uint32_t function;
    LoomRoot root;
    LoomPort port;
    uint64_t tag; // the port's
    uint64_t call;
    LoomString name;
    const LoomValue* arguments;
    size_t argument_count;
    LoomId item; // that it is about
    double to; // of a scroll, or the speed of a glide
    double duration; // 0 to jump
    LoomCurve curve;
    double until; // where a glide stops
} LoomEvent;

// The next thing that a page wants done, of any root and port, in the order in which they happened, or null. Each is given
// once, and can be read until loom_event_free, whatever the app calls before that. Read them all after every call that can
// run a page, and before loom_port_free: events don't call `wake`. The app hears of a handler's calls only once it has
// finished, so a handler doesn't see what they did: `app.remove(1)` followed by `app.count()` gives the count from before.
// Events of a port that the app used inside `measure` come before those that the port that asked had in the same call.
const LoomEvent* loom_context_next_event(LoomContext* context);
// Also when its port or root is gone.
void loom_event_free(LoomContext* context, const LoomEvent* event);

// ---- Data ----

LoomStatus loom_port_set(LoomContext* context, LoomPort port, double now, LoomString name, const LoomValue* value);
// The states the app wants to hear about, instead of those it named before. When the page changes one, with an action, a
// `$binding` or a source, there is a LOOM_EVENT_STATE, but not when loom_port_set does. Several changes in a row are one
// event with the last value, which comes before any event or call that the page makes after them. A name that the page
// has no state for does nothing. A port that is reloaded goes on watching the same names.
LoomStatus loom_port_watch(LoomContext* context, LoomPort port, const LoomString* names, size_t count);
LoomStatus loom_port_send(LoomContext* context, LoomPort port, double now, LoomString event, const LoomValue* arguments,
                          size_t count);
// The answer to a call that a page waits for. One that comes after its LOOM_EVENT_CANCEL, or whose port is gone, is dropped.
LoomStatus loom_context_answer(LoomContext* context, double now, uint64_t call, const LoomValue* value, bool failed);
// A value for a subscription that has ended is dropped.
LoomStatus loom_context_deliver(LoomContext* context, double now, uint64_t subscription, const LoomValue* value);

// `removed` rows at `first` became `added` ones. A row that moved is removed and added, and its key says it is the same.
typedef struct LoomRowChange {
    uint64_t first, removed, added;
} LoomRowChange;

// In order, each on the list the one before it left.
LoomStatus loom_port_rows_changed(LoomContext* context, LoomPort port, double now, uint64_t list,
                                  const LoomRowChange* changes, size_t count);

// The rows of `list` that the engine holds, from `from` on: the first, in `first`, and how many follow it with no gap,
// in `count`. False, with both 0, when it holds none from there; asking again from `first + count` gives the next ones.
// A row is held when the engine read it and keeps it, or would read it again for a change, as it does the rows between
// the screen and a sticky header above it. Rows that come and go always need loom_port_rows_changed, but a row whose
// content changed needs it only while it is held: the engine reads any other row when it next needs it, and keeps its
// old height until then. Rows are counted on the list as the changes since the last update left it, and a row they
// removed and added is no longer held. It doesn't run the page or allocate, and costs a few walks over the rows the engine holds.
bool loom_port_rows_held(LoomContext* context, LoomPort port, uint64_t list, uint64_t from, uint64_t* first,
                         uint64_t* count);

// An item may have another size now, such as one the app draws whose content changed. The next update or
// loom_port_measure measures it again and lays out what that changes; any number of calls before that measure the item
// once. An id that is gone by then is ignored. It doesn't run the page.
LoomStatus loom_port_size_changed(LoomContext* context, LoomPort port, LoomId item);

// ---- Input. It may run the page, but the page only changes with the next update. Positions are in the
// port. ----

typedef uint32_t LoomModifiers;
enum { LOOM_SHIFT = 1, LOOM_CONTROL = 2, LOOM_ALT = 4, LOOM_COMMAND = 8 };

typedef uint32_t LoomPointerAction;
enum {
    LOOM_POINTER_MOVE,
    LOOM_POINTER_DOWN,
    LOOM_POINTER_UP,
    LOOM_POINTER_WHEEL,
    LOOM_POINTER_LEAVE, // the port
    LOOM_POINTER_CANCEL, // the app took it, such as to scroll; it ends the press of the pointer with its `id`
    // A pinch, by `amount`, with its `phase`. When a pinch or a turn begins, the fingers that are down stop waiting for
    // a hold.
    LOOM_POINTER_MAGNIFY,
    LOOM_POINTER_ROTATE // a turn, by `amount`, with its `phase`
};

typedef uint32_t LoomPointerKind;
enum { LOOM_POINTER_MOUSE, LOOM_POINTER_TOUCH, LOOM_POINTER_PEN };

typedef uint32_t LoomButton;
enum { LOOM_BUTTON_LEFT, LOOM_BUTTON_RIGHT, LOOM_BUTTON_MIDDLE }; // a Control-click on a Mac is the right button

typedef uint32_t LoomPhase;
enum { LOOM_PHASE_NONE, LOOM_PHASE_BEGAN, LOOM_PHASE_CHANGED, LOOM_PHASE_ENDED, LOOM_PHASE_CANCELLED };

typedef struct LoomPointer {
    LoomPointerAction action;
    LoomPointerKind kind; // the same in every event of a pointer, a cancel too
    uint32_t id; // no two at a time have the same, whatever their kind
    LoomButton button;
    LoomModifiers modifiers;
    uint32_t clicks; // 2 for a double click
    LoomPoint position;
    LoomPoint wheel; // how far it would scroll: in points when `precise`, else in lines
    LoomPhase phase; // of a wheel on a touchpad, a pinch or a turn; none for a mouse wheel
    bool momentum; // the wheel coasting on after the fingers left
    bool precise; // a touchpad
    // One of the app's own elements on the page took this press, such as a slider in a row, so it lifts no row.
    bool taken;
    // Since the last: of a pinch, the change in scale, 0.1 for 10% larger; of a turn, degrees, counterclockwise.
    double amount;
    double time; // on the clock of `now`
} LoomPointer;

typedef uint32_t LoomPointerFlags;
enum {
    LOOM_POINTER_USED = 1,
    LOOM_POINTER_KEEPS = 2, // until it is up: the app should not scroll with it
    LOOM_POINTER_KEEPS_ACROSS = 4, // the same, if it moves sideways
    LOOM_POINTER_KEEPS_DOWN = 8, // or up and down
    // This should bring the keyboard to the page: a press of the mouse or a pen, and with a finger the tap when it is up,
    // or the move with which it drags what it pressed. When the app moves a control with the finger, it is the finger's
    // next move or release after loom_port_changed. A switch that a finger slides has it only when the finger is up over
    // it. A finger's press never has it, since it may go on to scroll, nor does a cancel, so an app looks at it after
    // every action and not only after a press. By itself it moves no focus: the app calls loom_port_focus with
    // LOOM_FOCUS_PRESSED if it does give the page the keyboard, and can leave it where it is.
    LOOM_POINTER_FOCUSES = 16
};

typedef struct LoomPointerResult {
    LoomPointerFlags flags;
    // A control or field the app draws, when it takes the pointer, else the topmost item under it. A press goes past a
    // control that only shows a value.
    LoomId item;
    LoomId scroll; // what the wheel, or a finger, should scroll
    // Over what the pointer is on now. The next update says the same, but a move that changes nothing on the page brings
    // no update.
    LoomCursor cursor;
} LoomPointerResult;

// Input that is waiting, for any port of the root, goes in before loom_root_update. A finger that went up in time still
// counts as holding if the update runs first, so a short tap could open a menu or lift a row.
LoomStatus loom_port_pointer(LoomContext* context, LoomPort port, const LoomPointer* pointer, LoomPointerResult* result);

typedef struct LoomKey {
    // "return", "space", "tab", "escape", "left", "right", "up", "down", "pageUp", "pageDown", "home", "end", "insert",
    // "delete" for Backspace, "forwardDelete" for Delete, "menu" for the menu key and Shift-F10, "f1" to "f12", a letter
    // or digit in lower case, or for any other key the character it types, such as "+" or "?". When the layout's letters
    // aren't Latin, a letter is the one the key has in a Latin layout, so that shortcuts work in every language. A key
    // let go has the name it was pressed with. No other key is sent, and none that types a character with AltGr.
    LoomString name;
    LoomModifiers modifiers;
    LoomId field; // or control of the app's own on the page, that has the keyboard; 0 for the page itself
    bool down;
    bool repeats;
    bool sends; // a "return" in a field that sends what was typed, by the user's settings; a page's fieldKey gets it as `send`.
                // Without it, a "return" in a field of several lines adds a line, and an `.onKey("Enter")` of the page
                // doesn't get it
    double time; // on the clock of `now`
} LoomKey;

typedef uint32_t LoomKeyResult;
enum {
    LOOM_KEY_UNUSED,
    LOOM_KEY_USED,
    LOOM_KEY_LEAVES_FORWARD, // Tab, at the last item
    LOOM_KEY_LEAVES_BACK
};

// The app takes its own shortcuts first, such as Ctrl-Tab. Tab moves the focus only alone or with Shift. "up" and "down"
// alone scroll the page a little when nothing on it uses them, and are LOOM_KEY_UNUSED at its end.
LoomStatus loom_port_key(LoomContext* context, LoomPort port, const LoomKey* key, LoomKeyResult* result);

typedef uint32_t LoomFocus;
enum { LOOM_FOCUS_NONE, LOOM_FOCUS_ITEM, LOOM_FOCUS_FIRST, LOOM_FOCUS_LAST, LOOM_FOCUS_PRESSED };

// When the keyboard comes to the page, with LOOM_FOCUS_FIRST or LOOM_FOCUS_LAST for Tab and Shift-Tab; when one of the
// app's own controls on it gets the keyboard, or a screen reader moves there, with its `item`; and to clear it. `part` is
// the index of a link's first run in a text, and LOOM_NO_INDEX for the whole item. `focused` is what took focus, 0 when
// nothing did, and can be NULL: the app goes past a page where nothing does. Each port keeps a focus of its own, and the
// app clears that of the port which the keyboard leaves.
//
// LOOM_FOCUS_PRESSED is for a pointer with LOOM_POINTER_FOCUSES that did bring the keyboard to the page, right after it.
// What was pressed takes focus and nothing scrolls; the app shows no ring until the page uses a key. Where nothing takes
// it, `focused` is 0, one of the page's items keeps the focus it had, and Tab goes on from the press. Until the focus
// moves on, the page doesn't use Escape to clear it.
LoomStatus loom_port_focus(LoomContext* context, LoomPort port, double now, LoomFocus focus, LoomId item, uint32_t part,
                           LoomId* focused);

// Where the app has a list now, and where it will come to rest. Report it also when the app moves the list because its
// end or start moved.
LoomStatus loom_port_scrolled(LoomContext* context, LoomPort port, double now, LoomId scroll, double at, double rest);
// The user changed a control or a field that the app draws, or ran one of a row's swipe actions, by its id. `done` is
// Return in a field.
LoomStatus loom_port_changed(LoomContext* context, LoomPort port, double now, LoomId item, const LoomValue* value,
                             bool done);

typedef uint32_t LoomSpokenAction;
enum { LOOM_DO_PRESS, LOOM_DO_MENU, LOOM_DO_SHOW, LOOM_DO_OTHER };

// From a screen reader, to an entry of the port's last `spoken`, by its `item` and `part`. A press does what a click or
// Return does, or opens the link, or chooses the title. Showing it scrolls every list around it, by LOOM_EVENT_SCROLL, as
// far as it takes to have it in view; the last row that is in `spoken`, shown, brings the ones after it. `index` is the
// action's in `actions`, when it is another. A slider is set with loom_port_changed, and focus moves with
// loom_port_focus. What the entry doesn't offer, and an entry that is gone by now, are ignored, and that is LOOM_OK.
LoomStatus loom_port_do(LoomContext* context, LoomPort port, double now, LoomId item, uint32_t part,
                        LoomSpokenAction action, uint32_t index);

// ---- Questions, about what is on screen at `now` ----

LoomId loom_port_find(LoomContext* context, LoomPort port, LoomString name);
LoomId loom_port_at(LoomContext* context, LoomPort port, double now, LoomPoint point);
// The four corners in the port, clockwise from the top left, wherever animations and scrolling put them.
bool loom_port_corners(LoomContext* context, LoomPort port, double now, LoomId item, LoomPoint corners[4]);

// -------------------------------------------------------------------------------------------------------------------
// Only in development and tests.
// -------------------------------------------------------------------------------------------------------------------

// A module a page imports. `id` names it in errors, and is `from` for the modules it imports in turn; empty for its path.
typedef struct LoomModule {
    LoomString id;
    LoomString text;
} LoomModule;

typedef uint32_t LoomCompileFlags;
enum {
    // Pixel lengths, `12px`: points rounded to whole pixels at the root's scale, so that a page calculates as the
    // app's widgets do. Off, `12px` doesn't compile, and pages compile to the same bytes either way.
    LOOM_COMPILE_PIXELS = 1,
};

// A page to compile, with what it may use. A library describes the app's functions, and an `await` on one that it
// declares with "timeout": null waits for as long as the port lives, unless the page gives a timeout; on others, a
// minute.
typedef struct LoomCompile {
    LoomString source;
    LoomString name;    // names the page in errors and faults, and is `from` for its own imports; may be empty
    LoomString prelude; // empty for none
    const LoomString* libraries;
    size_t library_count;
    void* context;
    // Gives the module that `path` names in the module `from`, or false if there is none. It is called on the thread
    // that called loom_page_compile, which copies the strings at once. NULL refuses every module.
    bool (*module)(void* context, LoomString path, LoomString from, LoomModule* module);
    LoomCompileFlags flags;
} LoomCompile;

// From source. One page compiles at a time in the process, and none from inside `module`.
LoomStatus loom_page_compile(const LoomCompile* compile, LoomPage** page);

#ifdef __cplusplus
}
#endif
