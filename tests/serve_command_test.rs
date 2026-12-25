//! The `noera` program, run as an MCP client would run it.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use std::borrow::Cow;
use std::io::Write;
use std::process::{Child, Command, Output, Stdio};

#[test]
fn unexpected_first_message_is_not_printed() {
    let mut server: Child = Command::new(env!("CARGO_BIN_EXE_noera"))
        // Nothing connects to the database or opens the model before the handshake.
        .env("DATABASE_URL", "postgres://noera@127.0.0.1:1/noera")
        .env("FASTEMBED_CACHE_DIR", std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let message: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"note":"private-content"}}"#;

    writeln!(server.stdin.take().unwrap(), "{message}").unwrap();
    let output: Output = server.wait_with_output().unwrap();

    let stderr: Cow<str> = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("initialize"), "{stderr}");
    assert!(!stderr.contains("private-content"), "{stderr}");
}
