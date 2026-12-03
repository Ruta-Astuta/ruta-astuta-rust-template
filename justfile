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

# Full pre-commit verification gauntlet
verify: lint test
