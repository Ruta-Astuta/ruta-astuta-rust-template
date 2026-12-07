# Hybrid Cross-Platform Developer Task Runner (macOS + Arch Linux)
# Fast inner-loop dev/build profiles live in `just`; structural invariants & CI gates live in `cargo xtask`.
set shell := ["bash", "-euo", "pipefail", "-c"]

_brew_rustup := if path_exists("/opt/homebrew/opt/rustup/bin") == "true" { "/opt/homebrew/opt/rustup/bin:" } else { "" }
_brew_bin := if path_exists("/opt/homebrew/bin") == "true" { "/opt/homebrew/bin:" } else { "" }
_elan_bin := if path_exists(env_var("HOME") + "/.elan/bin") == "true" { env_var("HOME") + "/.elan/bin:" } else { "" }
_cargo_bin := env_var("HOME") + "/.cargo/bin:"
export PATH := _brew_rustup + _brew_bin + _elan_bin + _cargo_bin + env_var("PATH")

default:
    @just --list

# Inspect detected macOS / Arch Linux host, toolchain, and optional power-tool profile
env:
    cargo xtask env

# Forward arbitrary subcommands to the zero-dependency workspace xtask binary
xtask *ARGS:
    cargo xtask {{ARGS}}

# Fast inner-loop dev profile (uses mold linker automatically on Arch Linux when clang + mold are installed)
dev PKG="":
    if [ "$(uname -s)" = "Linux" ] && command -v mold >/dev/null 2>&1 && command -v clang >/dev/null 2>&1; then \
        export RUSTFLAGS="${RUSTFLAGS:-} -Z threads=4 -C linker=clang -C link-arg=-fuse-ld=mold"; \
    fi; \
    if [ -n "{{PKG}}" ]; then \
        cargo check -p {{PKG}} --tests --offline --message-format=short; \
    else \
        cargo check --workspace --tests --offline --message-format=short; \
    fi

# Fast inner-loop type/borrow check without codegen/linking (short 1-line diagnostics)
check-fast PKG="":
    just dev "{{PKG}}"

# Portable LTO-thin release build (works identically on macOS and Arch Linux)
build-release *ARGS:
    cargo build --release --workspace --offline {{ARGS}}

# Native-CPU optimized release build (M-series NEON/crypto on macOS; native ISA + mold on Arch Linux)
build-native *ARGS:
    flags="-Z threads=4 -C target-cpu=native"; \
    if [ "$(uname -s)" = "Linux" ] && command -v mold >/dev/null 2>&1 && command -v clang >/dev/null 2>&1; then \
        flags="$flags -C linker=clang -C link-arg=-fuse-ld=mold"; \
    fi; \
    RUSTFLAGS="${RUSTFLAGS:-} $flags" cargo build --release --workspace --offline --target-dir target/native-release {{ARGS}}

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
    cargo xtask lint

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

# Opt-in Cranelift dev-backend test run (workspace crates on Cranelift, dependencies on LLVM)
test-cranelift *ARGS:
    if command -v cargo-nextest >/dev/null 2>&1; then \
        CARGO_UNSTABLE_CODEGEN_BACKEND=true cargo nextest run --offline --target-dir target/cranelift --config 'profile.dev.codegen-backend="cranelift"' --config 'profile.dev.package."*".codegen-backend="llvm"' {{ARGS}}; \
    else \
        CARGO_UNSTABLE_CODEGEN_BACKEND=true cargo test --offline --target-dir target/cranelift --config 'profile.dev.codegen-backend="cranelift"' --config 'profile.dev.package."*".codegen-backend="llvm"' {{ARGS}}; \
    fi

# Opt-in native-CPU release benchmark/perf run (caps Rayon to macOS P-cores or Linux nproc)
bench-native *ARGS:
    if [ "$(uname -s)" = "Darwin" ]; then \
        pcores="$(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || true)"; \
    else \
        pcores="$(nproc 2>/dev/null || true)"; \
    fi; \
    if [ -n "${pcores:-}" ]; then export RAYON_NUM_THREADS="$pcores"; fi; \
    RUSTFLAGS="${RUSTFLAGS:-} -Z threads=4 -C target-cpu=native" cargo test --release --workspace --offline --target-dir target/native-release {{ARGS}}

# Run Kani proofs on pure L0 core with full reachability & non-vacuity checks (isolated target/kani)
kani-vacuity *ARGS:
    CARGO_TARGET_DIR=target/kani CARGO_BUILD_BUILD_DIR=target/kani cargo kani -p app-core -j 3 --output-format=terse --solver kissat --target-dir target/kani {{ARGS}}

# Structural anti-slop architecture audit
deslop *ARGS:
    if command -v deslop-please >/dev/null 2>&1; then \
        deslop-please --lang rust {{ARGS}}; \
    else \
        echo "Note: deslop-please is not installed on PATH."; \
    fi

# Run Tier 1 fast-sandbox tests in an isolated, lock-free epicenter job dir
exec-sandbox *ARGS:
    epicenter exec --rm --target-dir -- cargo nextest run --profile fast-sandbox --workspace --offline {{ARGS}}

# Preview or execute epicenter disk reclamation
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

# Audit test pyramid, duplicates, and fault-verified cuts via xtask prune-tests
prune-tests *ARGS:
    cargo xtask prune-tests {{ARGS}}

# Power-user PMD 7 CPD audit + ratcheted baseline check via xtask
pmd-cpd min_tokens="65":
    cargo xtask pmd --min-tokens {{min_tokens}}

# Regenerate THIRD_PARTY_NOTICES.md from Cargo.lock
notices:
    cargo xtask notices

# Full pre-commit verification gauntlet (isolates CARGO_TARGET_DIR & CARGO_BUILD_BUILD_DIR to protect IDE / rust-analyzer cache)
verify:
    CARGO_TARGET_DIR=target/verify CARGO_BUILD_BUILD_DIR=target/verify cargo xtask validate
    just deslop
