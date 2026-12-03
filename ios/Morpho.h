#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Provided by the morpho-ios Rust static library.
bool morpho_render_bgra(int32_t width, int32_t height, uint8_t *out, size_t len);
