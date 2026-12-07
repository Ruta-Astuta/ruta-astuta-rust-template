# Pure-Rust + Antigravity Developer Task Runner
set shell := ["bash", "-euo", "pipefail", "-c"]

_brew_rustup := if path_exists("/opt/homebrew/opt/rustup/bin") == "true" { "/opt/homebrew/opt/rustup/bin:" } else { "" }
_brew_bin := if path_exists("/opt/homebrew/bin") == "true" { "/opt/homebrew/bin:" } else { "" }
_cargo_bin := env_var("HOME") + "/.cargo/bin:"
export PATH := _brew_rustup + _brew_bin + _cargo_bin + env_var("PATH")

default:
    @just --list

# Fast inner-loop type/borrow check without codegen/linking (short 1-line diagnostics)
check-fast PKG="":
    if [ -n "{{PKG}}" ]; then \
        cargo check -p {{PKG}} --tests --offline --message-format=short; \
    else \
        cargo check --workspace --tests --offline --message-format=short; \
    fi

# Run a single integration test target offline with concise fail-only diagnostics
test-one PKG TEST:
    if command -v cargo-nextest >/dev/null 2>&1; then \
        RUST_BACKTRACE=0 cargo nextest run -p {{PKG}} --test {{TEST}} --offline --fail-fast --status-level fail --final-status-level fail; \
    else \
        RUST_BACKTRACE=0 cargo test -p {{PKG}} --test {{TEST}} --offline -q --message-format=short; \
    fi

# Single short-circuiting crate gate (fmt -> check -> clippy -D warnings -> fail-fast quiet test)
verify-crate PKG TEST="":
    cargo fmt --all -- --check
    cargo check -p {{PKG}} --tests --offline --message-format=short
    cargo clippy -p {{PKG}} --all-targets --offline --message-format=short -- -D warnings
    if command -v cargo-nextest >/dev/null 2>&1; then \
        if [ -n "{{TEST}}" ]; then \
            RUST_BACKTRACE=0 cargo nextest run -p {{PKG}} --test {{TEST}} --offline --fail-fast --status-level fail --final-status-level fail; \
        else \
            RUST_BACKTRACE=0 cargo nextest run -p {{PKG}} --offline --fail-fast --status-level fail --final-status-level fail; \
        fi; \
    elif [ -n "{{TEST}}" ]; then \
        RUST_BACKTRACE=0 cargo test -p {{PKG}} --test {{TEST}} --offline -q --message-format=short; \
    else \
        RUST_BACKTRACE=0 cargo test -p {{PKG}} --offline -q --message-format=short; \
    fi

# Check formatting and strict Clippy (-D warnings) across the workspace
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --offline --message-format=short -- -D warnings

# Run all workspace tests (prefers cargo-nextest)
test *ARGS:
    if command -v cargo-nextest >/dev/null 2>&1; then \
        RUST_BACKTRACE=0 cargo nextest run --workspace --offline {{ARGS}}; \
    else \
        RUST_BACKTRACE=0 cargo test --workspace --offline {{ARGS}}; \
    fi

# Opt-in sccache-accelerated test run (kept out of .cargo/config.toml for sandbox/CI safety)
test-cached *ARGS:
    RUSTC_WRAPPER=sccache just test {{ARGS}}

# Opt-in Cranelift dev-backend test run (workspace crates on Cranelift, dependencies on LLVM; requires `rustup component add rustc-codegen-cranelift-preview`)
test-cranelift *ARGS:
    if command -v cargo-nextest >/dev/null 2>&1; then \
        CARGO_UNSTABLE_CODEGEN_BACKEND=true cargo nextest run --offline --target-dir target/cranelift --config 'profile.dev.codegen-backend="cranelift"' --config 'profile.dev.package."*".codegen-backend="llvm"' {{ARGS}}; \
    else \
        CARGO_UNSTABLE_CODEGEN_BACKEND=true cargo test --offline --target-dir target/cranelift --config 'profile.dev.codegen-backend="cranelift"' --config 'profile.dev.package."*".codegen-backend="llvm"' {{ARGS}}; \
    fi

# Opt-in native-CPU release benchmark/perf run (caps Rayon to macOS P-cores)
bench-native *ARGS:
    pcores="$(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || true)"; \
    if [ -n "$pcores" ]; then export RAYON_NUM_THREADS="$pcores"; fi; \
    RUSTFLAGS="-C target-cpu=native" cargo test --release --workspace --offline --target-dir target/native-release {{ARGS}}

# Run Kani proofs with full assertion-reachability & non-vacuity cover witness checks
kani-vacuity *ARGS:
    cargo kani --workspace -j 3 --output-format=terse --solver kissat --target-dir target/kani {{ARGS}}

# Structural anti-slop architecture audit (module-cycle, tangle, field-leak, shallow-module, long-file, time-in-test)
deslop *ARGS:
    if command -v deslop-please >/dev/null 2>&1; then \
        deslop-please --lang rust {{ARGS}}; \
    else \
        echo "Note: deslop-please is not installed on PATH (cargo install --git https://github.com/deterministic-machines/deslop-please --locked deslop-please)."; \
    fi

# Run Tier 1 fast-sandbox tests in an isolated, lock-free epicenter job dir (for parallel agents / git worktrees)
exec-sandbox *ARGS:
    epicenter exec --rm --target-dir -- cargo nextest run --profile fast-sandbox --workspace --offline {{ARGS}}

# Preview or execute epicenter disk reclamation (keeps newest KEEP groups warm)
reclaim-disk-dry KEEP="2" AGE="14d":
    if command -v epicenter >/dev/null 2>&1; then \
        epicenter store prune --keep-latest {{KEEP}} --dry-run; \
        epicenter store prune --older-than {{AGE}} --dry-run; \
        epicenter store prune --incremental --keep-latest 1 --dry-run; \
        epicenter store evict --stale --dry-run; \
        epicenter store evict --work-dirs --older-than 2d --dry-run; \
        epicenter store compact --dry-run; \
    fi

reclaim-disk KEEP="2" AGE="14d":
    if command -v epicenter >/dev/null 2>&1; then \
        epicenter store prune --keep-latest {{KEEP}} --yes; \
        epicenter store prune --older-than {{AGE}} --yes; \
        epicenter store prune --incremental --keep-latest 1 --yes; \
        epicenter store evict --stale --yes; \
        epicenter store evict --work-dirs --older-than 2d --yes; \
        epicenter store compact; \
        epicenter store verify; \
    fi

# Power-user PMD 7 CPD audit across production Rust sources (exact + structural clone-drift detection)
pmd-cpd min_tokens="65":
    @echo "==> PMD CPD Pass 1: Exact + ignore-literals (>= {{min_tokens}} tokens)"
    pmd cpd --language rust --minimum-tokens {{min_tokens}} --ignore-literals --no-fail-on-violation --no-fail-on-error --format text -d crates -d src 2>/dev/null || \
      pmd cpd --language rust --minimum-tokens {{min_tokens}} --ignore-literals --no-fail-on-violation --no-fail-on-error --format text $(find crates src -maxdepth 3 -type d -name src 2>/dev/null | sed 's/^/-d /')
    @echo "==> PMD CPD Pass 2: Structural ignore-literals + ignore-identifiers (>= 100 tokens)"
    pmd cpd --language rust --minimum-tokens 100 --ignore-literals --ignore-identifiers --no-fail-on-violation --no-fail-on-error --format text $(find crates src -maxdepth 3 -type d -name src 2>/dev/null | sed 's/^/-d /')

# Full pre-commit verification gauntlet
verify: lint deslop test
