//! `run --debug-server`: everything `run --debug` does except opening
//! LLDB. The app waits for a debugger; this prints how to reach it as one
//! line, `MORPHO_DEBUG <json>`, for an editor's debugger (the VS Code
//! extension starts CodeLLDB from it), then keeps what the session needs
//! alive until its standard input closes (docs/debugging.md).

use std::io::{Read, Write};

use serde_json::Value;

/// The line's prefix.
pub const PREFIX: &str = "MORPHO_DEBUG ";

/// `MORPHO_DEBUG <json>`.
pub fn line(info: &Value) -> String {
    format!("{PREFIX}{info}")
}

/// Prints the line, then waits for standard input to close (the editor's
/// session ended, or Ctrl-D in a terminal).
pub fn announce_and_wait(info: Value) {
    println!("{}", line(&info));
    let _ = std::io::stdout().flush();
    eprintln!("Waiting for the debugger; the session ends when standard input closes (Ctrl-D).");
    let mut sink = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut sink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_one_json_object() {
        let l = line(&serde_json::json!({"platform": "android", "pid": 42}));
        assert!(l.starts_with("MORPHO_DEBUG {"));
        assert!(!l.contains('\n'));
        let v: Value = serde_json::from_str(l.strip_prefix(PREFIX).unwrap()).unwrap();
        assert_eq!(v["pid"], 42);
    }
}
