//! `--help` smoke test for the CLI binary (`docs/TASKS.md` T40).

use std::process::Command;

#[test]
fn help_lists_commands() {
    let out = Command::new(env!("CARGO_BIN_EXE_myshared-cli"))
        .arg("--help")
        .output()
        .expect("run myshared-cli --help");
    assert!(out.status.success(), "--help must exit 0");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("host"), "help must mention host: {text}");
    assert!(text.contains("join"), "help must mention join: {text}");
    assert!(text.contains("UTC"), "help must mention UTC times");
}
