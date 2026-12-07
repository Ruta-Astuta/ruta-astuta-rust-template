//! Repository-specific architecture, layer-DAG, feature-matrix, and banned-crate specification.

pub struct FeatureCheckSpec {
    pub label: &'static str,
    pub args: &'static [&'static str],
}

pub const REPO_NAME: &str = "ruta-astuta-rust-template";

/// Strict acyclic DAG layer assignments `(crate_name, layer_rank)`.
/// Every internal workspace dependency must satisfy `dep_rank < my_rank`.
pub const LAYER_RANKS: &[(&str, usize)] = &[("app-core", 0), ("app-infra", 1), ("app-cli", 2)];

/// Explicitly user-approved quarantine adapter crates (`crates/bridge-*`) allowed to wrap
/// unavoidable FFI/unsafe SDKs behind a safe synchronous or channel boundary.
/// MUST remain empty by default, MUST start with `bridge-`, and MUST never include `PURE_CORE_CRATE`.
pub const QUARANTINE_CRATES: &[&str] = &[];

/// Pure domain core crate (`L0`) forbidden from pulling in I/O, DB, async, or OS crates.
pub const PURE_CORE_CRATE: &str = "app-core";

pub const FORBIDDEN_IN_PURE_CORE: &[&str] = &[
    "fsqlite",
    "asupersync",
    "rustix",
    "signal-hook",
    "ftui-runtime",
    "tokio",
    "reqwest",
];

/// Crates unconditionally banned from `Cargo.lock` and default dependency graphs (`GATE-01`).
pub const BANNED_LOCK_CRATES: &[&str] = &[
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

/// Copyleft / opt-in crates forbidden in the default MIT build graph (`cargo tree --workspace`).
pub const FORBIDDEN_DEFAULT_TREE_CRATES: &[&str] = &["ergodis"];

/// Critical foundational crates that must never appear with multiple distinct major versions in `Cargo.lock`.
pub const CRITICAL_SINGLE_MAJOR_CRATES: &[&str] = &[
    "fsqlite",
    "asupersync",
    "frankenpandas",
    "serde",
    "serde_json",
    "blake3",
    "jiff",
    "zeroize",
];

/// Bounded feature-flag powerset / matrix checks executed by `cargo xtask features`.
pub const FEATURE_MATRIX: &[FeatureCheckSpec] = &[
    FeatureCheckSpec {
        label: "workspace (--no-default-features)",
        args: &[
            "check",
            "--workspace",
            "--no-default-features",
            "--all-targets",
            "--offline",
            "--message-format=short",
        ],
    },
    FeatureCheckSpec {
        label: "workspace (--all-features)",
        args: &[
            "check",
            "--workspace",
            "--all-features",
            "--all-targets",
            "--offline",
            "--message-format=short",
        ],
    },
];

/// Whether `cargo xtask validate` should also run Lean 4 kernel verification on `lean_experiments/Claim05Spec.lean`.
pub const HAS_LEAN_SPEC: bool = false;
