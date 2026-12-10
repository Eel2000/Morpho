//! `morpho`: create, check, build and run Morpho apps.

fn main() {
    morpho_cli::main_with("morpho", std::env::args().skip(1).collect(), None);
}
