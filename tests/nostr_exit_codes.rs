//! `kuma-nostr --json`'s exit code, run end to end against the real
//! binary. The contract promises it is zero exactly when the document's
//! `ok` is true (#166), and kuma-shell reads it that way. A stand-in
//! signer answers on a socket this test owns, so no daemon, key or
//! keyring is involved.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::Command;

/// Runs `kuma-nostr --json status` against a stand-in signer that gives
/// one answer, and returns the exit code and stdout.
fn against(answer: &str, name: &str) -> (Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("kuma-nostr-exit-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("signer.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let answer = answer.to_string();
    let signer = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = String::new();
        BufReader::new(stream.try_clone().unwrap()).read_line(&mut request).unwrap();
        let mut stream = stream;
        writeln!(stream, "{answer}").unwrap();
        request
    });
    let out = Command::new(env!("CARGO_BIN_EXE_kuma-nostr"))
        .args(["--json", "--socket"])
        .arg(&socket)
        .arg("status")
        .output()
        .unwrap();
    let request = signer.join().unwrap();
    assert!(request.contains(r#""cmd":"status""#), "the request was {request}");
    let _ = std::fs::remove_dir_all(&dir);
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn a_refusal_prints_its_document_and_exits_non_zero() {
    let (code, stdout) = against(r#"{"ok":false,"error":"the signer is locked"}"#, "refused");
    assert_ne!(code, Some(0), "a refusal exited zero");
    let doc: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON document");
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["error"], "the signer is locked");
}

#[test]
fn a_success_exits_zero() {
    let (code, stdout) = against(r#"{"ok":true,"vault":{"exists":false}}"#, "ok");
    assert_eq!(code, Some(0));
    let doc: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON document");
    assert_eq!(doc["ok"], true);
}
