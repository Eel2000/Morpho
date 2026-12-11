//! Build and run the Morpho demo apps: `cargo xtask <command>`. The code is
//! `morpho-cli`'s (the `morpho` tool); here `--app` defaults to the counter
//! sample.

fn main() {
    morpho_cli::main_with(
        "cargo xtask",
        std::env::args().skip(1).collect(),
        Some("counter"),
    );
}
