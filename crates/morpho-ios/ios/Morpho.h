#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Defined by `morpho_ios::main!(app)` in the app's Rust static library.
// Sizes and positions are in points; call everything on the main thread.

// Builds the app and returns the protocol version Rust speaks. Rust calls
// `frame_request` whenever it needs a frame and `log` with error messages
// (a panic and its backtrace).
int32_t morpho_create(void (*frame_request)(void), void (*log)(const char *message));
void morpho_resize(float width, float height, float scale);
void morpho_safe_area(float left, float top, float right, float bottom);
// phase: 0 down, 1 move, 2 up, 3 cancel.
void morpho_touch(int32_t phase, float x, float y);
// state: 0 active, 1 inactive, 2 background.
void morpho_lifecycle(int32_t state);
bool morpho_needs_frame(void);
// Runs a frame and draws it as premultiplied BGRA into `pixels` (device pixels).
bool morpho_render(uint8_t *pixels, int32_t width, int32_t height, size_t row_bytes);
