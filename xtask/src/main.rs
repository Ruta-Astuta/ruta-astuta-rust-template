//! Zero-dependency workspace verifier (`cargo xtask`) for macOS & Arch Linux.
//!
//! Subcommands:
//! - `cargo xtask env`            — Detect OS/Arch Linux/CPU/toolchain/power-tool availability
//! - `cargo xtask arch`           — Enforce DAG layer ranks, L0 I/O isolation, Cargo.lock & lint tripwires
//! - `cargo xtask hygiene`        — Scan for `unsafe`, `dbg!`, live secrets, file-line caps & shell syntax
//! - `cargo xtask pmd`            — Run PMD 7 CPD Pass-1 & Pass-2 clone audit against `.xtask-baseline.toml`
//! - `cargo xtask features`       — Check bounded feature-flag build matrix (`--no-default-features`, etc.)
//! - `cargo xtask docs`           — Verify `cargo doc --no-deps` with `-D warnings`
//! - `cargo xtask notices`        — Generate or `--check` `THIRD_PARTY_NOTICES.md` against `Cargo.lock`
//! - `cargo xtask release-check`  — Verify `Cargo.toml` version matches `CHANGELOG.md`
//! - `cargo xtask lint`           — Run `rustfmt --check` & `clippy --all-targets -- -D warnings`
//! - `cargo xtask test`           — Run workspace tests (`cargo-nextest` or `cargo test`)
//! - `cargo xtask validate`       — Run the full deterministic verification suite (`--isolated` uses `target/verify`)

#![forbid(unsafe_code)]

mod checks;
mod parsers;
mod prune_tests;
mod prune_tests_scan;
mod repo_spec;

use std::env;
use std::process::ExitCode;

fn print_help() {
    println!(
        "Usage: cargo xtask <subcommand> [options]\n\n\
         Subcommands:\n\
           env                          Show macOS / Arch Linux host & toolchain profile\n\
           arch                         Verify DAG layers, L0 isolation, Cargo.lock & lint tripwires\n\
           hygiene                      Enforce token bans, secret scans & ratcheted file-line caps\n\
           pmd [--min-tokens N]         Run PMD 7 CPD Pass-1/2 clone audit (--require-pmd in CI)\n\
           features                     Check bounded feature-flag powerset matrix\n\
           docs                         Verify workspace rustdoc with -D warnings\n\
           notices [--check]            Generate or diff THIRD_PARTY_NOTICES.md in memory\n\
           release-check                Verify Cargo.toml <-> CHANGELOG.md version alignment\n\
           lint                         Run rustfmt --check & clippy --all-targets -D warnings\n\
           test [--cargo-test]          Run workspace tests\n\
           lean [--require-lean]        Kernel-verify Lean 4 formal proofs (if present)\n\
           prune-tests [options]        Audit test pyramid, duplicates & fault-verified cuts\n\
           validate [--isolated|--ci]   Run full deterministic verification gauntlet"
    );
}

fn run() -> Result<(), String> {
    let root = checks::workspace_root()?;
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(sub) = args.first().map(String::as_str) else {
        print_help();
        return Ok(());
    };
    let rest = &args[1..];

    match sub {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "env" => checks::cmd_env(&root),
        "arch" => checks::cmd_arch(&root),
        "hygiene" => checks::cmd_hygiene(&root),
        "pmd" => {
            let mut min_tokens = 65usize;
            let mut require_pmd = false;
            let mut i = 0usize;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--require-pmd" => require_pmd = true,
                    "--min-tokens" => {
                        i += 1;
                        let val = rest
                            .get(i)
                            .ok_or_else(|| "--min-tokens requires a number".to_owned())?;
                        min_tokens = val
                            .parse()
                            .map_err(|_| format!("invalid --min-tokens `{val}`"))?;
                    }
                    other => return Err(format!("unknown `xtask pmd` flag `{other}`")),
                }
                i += 1;
            }
            checks::cmd_pmd(&root, min_tokens, require_pmd)
        }
        "features" => checks::cmd_features(&root),
        "docs" => checks::cmd_docs(&root),
        "notices" => {
            let check_only = rest.iter().any(|a| a == "--check");
            checks::cmd_notices(&root, check_only)
        }
        "release-check" => checks::cmd_release_check(&root),
        "lint" => checks::cmd_lint(&root),
        "test" => {
            let force_cargo_test = rest.iter().any(|a| a == "--cargo-test");
            checks::cmd_test(&root, force_cargo_test)
        }
        "lean" => {
            let require_lean = rest.iter().any(|a| a == "--require-lean");
            checks::cmd_lean(&root, require_lean)
        }
        "prune-tests" => prune_tests::cmd_prune_tests(&root, rest),
        "validate" => {
            let isolated = rest.iter().any(|a| a == "--isolated" || a == "--ci");
            let skip_tests = rest.iter().any(|a| a == "--skip-tests");
            checks::cmd_validate(&root, isolated, skip_tests)
        }
        other => Err(format!(
            "unknown xtask subcommand `{other}` (run `cargo xtask --help`)"
        )),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask error: {err}");
            ExitCode::FAILURE
        }
    }
}
