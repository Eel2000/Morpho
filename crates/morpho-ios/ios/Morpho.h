#include <stdint.h>

// Defined by `morpho_ios::main!(app)` in the app's Rust static library.
//
// Builds the app, then creates its window and view controller in
// `window_scene` (a UIWindowScene). Returns the protocol version Rust speaks.
// Call once, on the main thread, from `scene(_:willConnectTo:options:)`.
int32_t morpho_start(void *window_scene);
