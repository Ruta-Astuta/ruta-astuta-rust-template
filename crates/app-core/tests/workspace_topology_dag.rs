//! `GATE-01`: Enforces zero banned default crates in Cargo metadata.

#![allow(clippy::expect_used)]

use std::process::Command;

const BANNED_CRATES: &[&str] = &[
    "tokio",
    "reqwest",
    "hyper",
    "ort",
    "openssl-sys",
    "rusqlite",
    "sqlx",
    "petgraph",
    "clap",
];

#[test]
fn gate_01_zero_banned_default_crates() {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--offline"])
        .output()
        .expect("run cargo metadata");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    for banned in BANNED_CRATES {
        let needle = format!("\"name\":\"{banned}\"");
        assert!(
            !text.contains(&needle),
            "GATE-01 violation: banned crate `{banned}` found in Cargo metadata"
        );
    }
}
