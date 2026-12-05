#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Defined by `morpho_ios::main!(app)` in the app's Rust static library.
// Sizes and positions are in points; call everything on the main thread.

// Builds the app. Rust calls `frame_request` whenever it needs a frame.
void morpho_create(void (*frame_request)(void));
void morpho_resize(float width, float height, float scale);
void morpho_safe_area(float left, float top, float right, float bottom);
// phase: 0 down, 1 move, 2 up, 3 cancel.
void morpho_touch(int32_t phase, float x, float y);
bool morpho_needs_frame(void);
// Runs a frame and draws it as premultiplied BGRA into `pixels` (device pixels).
bool morpho_render(uint8_t *pixels, int32_t width, int32_t height, size_t row_bytes);
