//! Deterministic workspace architecture, source hygiene, PMD CPD, feature-matrix, rustdoc,
//! third-party notice drift, and release-alignment checks.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::parsers::{
    HygieneBaseline, extract_latest_changelog_version, extract_workspace_version, parse_cargo_lock,
    parse_hygiene_baseline, parse_metadata_no_deps, parse_pmd_cpd_xml, semver_major_bucket,
};
use crate::repo_spec;

const LIVE_SECRET_PREFIXES: &[&str] = &[
    "AIzaSy",
    "AQ.Ab8",
    "sk-ant-api",
    "sk-proj-",
    "tvly-dev-",
    "tvly-prod-",
    "pplx-",
    "AGE-SECRET-KEY-1",
];

/// Resolves the active toolchain `cargo` binary via `$CARGO` so `xtask` always inherits
/// the exact `rust-toolchain.toml` toolchain active in the parent invocation.
pub fn cargo_bin() -> String {
    env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned())
}

pub fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "failed to locate workspace root above xtask/".to_owned())?;
    if let (Ok(canon_root), Ok(canon_cwd)) = (
        root.canonicalize(),
        env::current_dir().and_then(|p| p.canonicalize()),
    ) && !canon_cwd.starts_with(&canon_root)
    {
        return Err(format!(
            "xtask binary workspace root ({}) does not match current directory ({})",
            canon_root.display(),
            canon_cwd.display()
        ));
    }
    Ok(root)
}

pub fn load_baseline(root: &Path) -> Result<HygieneBaseline, String> {
    let path = root.join(".xtask-baseline.toml");
    if !path.exists() {
        return Ok(HygieneBaseline {
            default_max_file_lines: 600,
            ..HygieneBaseline::default()
        });
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_hygiene_baseline(&raw)
}

/// `cargo xtask env`: Reports cross-platform macOS / Arch Linux host & toolchain profile.
pub fn cmd_env(root: &Path) -> Result<(), String> {
    let cargo = cargo_bin();
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    let is_arch_linux = Path::new("/etc/arch-release").exists();
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let cargo_ver = Command::new(&cargo)
        .arg("--version")
        .current_dir(root)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "unavailable".to_owned());

    println!("==> xtask environment ({})", repo_spec::REPO_NAME);
    println!("  host_os        : {os} (arch_linux={is_arch_linux})");
    println!("  host_arch      : {arch}");
    println!("  logical_cpus   : {cpus}");
    println!("  CARGO          : {cargo} ({cargo_ver})");
    println!(
        "  CARGO_TARGET   : {}",
        env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target (default)".to_owned())
    );
    for tool in [
        "cargo-nextest",
        "pmd",
        "mold",
        "sccache",
        "cargo-kani",
        "cargo-deny",
        "cargo-audit",
        "lean",
        "sem",
    ] {
        let found = find_executable(tool).is_some();
        println!(
            "  tool:{tool:<14}: {}",
            if found { "present" } else { "not found" }
        );
    }
    Ok(())
}

/// `cargo xtask arch`: Enforces DAG layer ranks, L0 pure-core I/O isolation, banned & duplicate
/// major-version crates in `Cargo.lock`, default MIT copyleft isolation, and immutable `[workspace.lints]`.
pub fn cmd_arch(root: &Path) -> Result<(), String> {
    println!("==> [xtask arch] Checking workspace DAG, Cargo.lock & immutable lint tripwires...");
    let cargo = cargo_bin();

    // 1. Offline cargo metadata DAG & L0 pure-core check
    let out = Command::new(&cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run `{cargo} metadata`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`cargo metadata` failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let pkgs = parse_metadata_no_deps(&String::from_utf8_lossy(&out.stdout))?;
    let rank_map: BTreeMap<&str, usize> = repo_spec::LAYER_RANKS.iter().copied().collect();
    for &q in repo_spec::QUARANTINE_CRATES {
        if !q.starts_with("bridge-") {
            return Err(format!(
                "invalid quarantine crate `{q}`: quarantine crates must use `bridge-*` prefix"
            ));
        }
        if q == repo_spec::PURE_CORE_CRATE {
            return Err(format!("quarantine crate `{q}` cannot be PURE_CORE_CRATE"));
        }
        let Some(&rank) = rank_map.get(q) else {
            return Err(format!(
                "quarantine crate `{q}` is missing from repo_spec::LAYER_RANKS"
            ));
        };
        if rank < 1 {
            return Err(format!(
                "quarantine crate `{q}` must have layer rank >= 1 (got L{rank})"
            ));
        }
    }
    if pkgs.len() != rank_map.len() {
        return Err(format!(
            "workspace crate count mismatch: metadata has {}, expected {}",
            pkgs.len(),
            rank_map.len()
        ));
    }
    for pkg in &pkgs {
        let Some(&my_rank) = rank_map.get(pkg.name.as_str()) else {
            return Err(format!(
                "unregistered workspace crate `{}` in metadata (update repo_spec::LAYER_RANKS)",
                pkg.name
            ));
        };
        for dep in &pkg.deps {
            if let Some(&dep_rank) = rank_map.get(dep.as_str())
                && dep_rank >= my_rank
            {
                return Err(format!(
                    "DAG layer violation: `{}` (L{my_rank}) depends on `{dep}` (L{dep_rank})",
                    pkg.name
                ));
            }
            if pkg.name == repo_spec::PURE_CORE_CRATE
                && repo_spec::FORBIDDEN_IN_PURE_CORE.contains(&dep.as_str())
            {
                return Err(format!(
                    "L0 pure-core isolation violation: `{}` depends on I/O/runtime crate `{dep}`",
                    pkg.name
                ));
            }
        }
    }

    // 2. Transitive L0 pure-core isolation (`cargo tree -p <PURE_CORE_CRATE> --edges normal`)
    let core_tree = Command::new(&cargo)
        .args([
            "tree",
            "-p",
            repo_spec::PURE_CORE_CRATE,
            "--edges",
            "normal",
            "--offline",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| {
            format!(
                "failed to run `{cargo} tree -p {}`: {e}",
                repo_spec::PURE_CORE_CRATE
            )
        })?;
    if !core_tree.status.success() {
        return Err(format!(
            "`cargo tree -p {}` failed: {}",
            repo_spec::PURE_CORE_CRATE,
            String::from_utf8_lossy(&core_tree.stderr)
        ));
    }
    for line in String::from_utf8_lossy(&core_tree.stdout).lines() {
        if let Some(name) = line.split_whitespace().next()
            && name != repo_spec::PURE_CORE_CRATE
            && repo_spec::FORBIDDEN_IN_PURE_CORE.contains(&name)
        {
            return Err(format!(
                "transitive L0 pure-core violation: `{}` transitively pulls in I/O/runtime crate `{name}`",
                repo_spec::PURE_CORE_CRATE
            ));
        }
    }

    // 3. Compiled workspace dependency graph: banned runtime crates, default MIT copyleft fence,
    //    and duplicate semver-major version detection on critical dependencies.
    let tree_out = Command::new(&cargo)
        .args([
            "tree",
            "--workspace",
            "--edges",
            "normal",
            "--offline",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run `{cargo} tree`: {e}"))?;
    if !tree_out.status.success() {
        return Err(format!(
            "`cargo tree` failed: {}",
            String::from_utf8_lossy(&tree_out.stderr)
        ));
    }
    let tree_txt = String::from_utf8_lossy(&tree_out.stdout);
    let mut majors_by_crate: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in tree_txt.lines() {
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        if repo_spec::BANNED_LOCK_CRATES.contains(&name) {
            return Err(format!(
                "banned crate `{name}` found in compiled default dependency tree"
            ));
        }
        if repo_spec::FORBIDDEN_DEFAULT_TREE_CRATES.contains(&name) {
            return Err(format!(
                "copyleft/opt-in crate `{name}` leaked into default MIT dependency tree"
            ));
        }
        if let Some(ver_raw) = parts.next() {
            let ver = ver_raw.trim_start_matches('v');
            majors_by_crate
                .entry(name.to_owned())
                .or_default()
                .insert(semver_major_bucket(ver));
        }
    }
    for &crit in repo_spec::CRITICAL_SINGLE_MAJOR_CRATES {
        if let Some(buckets) = majors_by_crate.get(crit)
            && buckets.len() > 1
        {
            return Err(format!(
                "duplicate semver-major versions of critical crate `{crit}` in active dependency graph: {buckets:?}"
            ));
        }
    }

    // 4. Immutable workspace lint tripwires
    let root_toml = fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|e| format!("read root Cargo.toml: {e}"))?;
    for required_lint in [
        "unsafe_code = \"forbid\"",
        "unwrap_used = \"deny\"",
        "todo = \"deny\"",
        "unimplemented = \"deny\"",
    ] {
        if !normalize_toml_ws(&root_toml).contains(required_lint) {
            return Err(format!(
                "immutable lint tripwire tripped: root Cargo.toml missing `{required_lint}`"
            ));
        }
    }
    for &(crate_name, _) in repo_spec::LAYER_RANKS {
        let member_toml_path = root.join("crates").join(crate_name).join("Cargo.toml");
        let member_toml = fs::read_to_string(&member_toml_path)
            .map_err(|e| format!("read {}: {e}", member_toml_path.display()))?;
        let norm = normalize_toml_ws(&member_toml);
        let is_quarantined = repo_spec::QUARANTINE_CRATES.contains(&crate_name);
        if norm.contains("unsafe_code = \"allow\"") {
            return Err(format!(
                "member crate `{crate_name}` weakens `unsafe_code` lint to \"allow\""
            ));
        }
        if is_quarantined {
            if norm.contains("unsafe_code = \"warn\"")
                && !norm.contains("unsafe_op_in_unsafe_fn = \"deny\"")
            {
                return Err(format!(
                    "quarantine crate `{crate_name}` with `unsafe_code = \"warn\"` must also set `unsafe_op_in_unsafe_fn = \"deny\"`"
                ));
            }
        } else {
            if !norm.contains("[lints]") || !norm.contains("workspace = true") {
                return Err(format!(
                    "member crate `{crate_name}` missing `[lints] workspace = true`"
                ));
            }
            if norm.contains("unsafe_code = \"warn\"") {
                return Err(format!(
                    "member crate `{crate_name}` weakens `unsafe_code` lint"
                ));
            }
        }
    }
    Ok(())
}

/// `cargo xtask hygiene`: Scans production Rust sources & helper scripts for `unsafe`, `dbg!`,
/// live secret prefixes, ratcheted file-line caps, and shell syntax errors.
pub fn cmd_hygiene(root: &Path) -> Result<(), String> {
    println!("==> [xtask hygiene] Scanning source tripwires, secret prefixes & file-line caps...");
    let baseline = load_baseline(root)?;
    let mut rs_files = Vec::new();
    collect_files_with_ext(&root.join("crates"), "rs", &mut rs_files)?;
    rs_files.sort();

    for path in &rs_files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let is_src = rel.contains("/src/");
        let content =
            fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;

        if content.contains("allow(unsafe_code)")
            && !is_quarantined_rs_path(&rel, repo_spec::QUARANTINE_CRATES)
        {
            return Err(format!("{rel}: forbidden `allow(unsafe_code)` attribute"));
        }
        if is_src {
            for (idx, line) in content.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("dbg!(") {
                    return Err(format!(
                        "{rel}:{}: stray `dbg!(` macro in production source",
                        idx + 1
                    ));
                }
            }
            let line_count = content.lines().count();
            let ceiling = baseline
                .file_line_ceilings
                .get(&rel)
                .copied()
                .unwrap_or(baseline.default_max_file_lines);
            if line_count > ceiling {
                return Err(format!(
                    "{rel}: {line_count} lines exceeds ratcheted ceiling of {ceiling} lines"
                ));
            }
        }
        if !baseline.secret_scan_allowlist.contains(&rel) {
            for prefix in LIVE_SECRET_PREFIXES {
                if content.contains(prefix) {
                    return Err(format!(
                        "{rel}: potential hardcoded credential matching prefix `{prefix}`"
                    ));
                }
            }
        }
    }

    let scripts_dir = root.join("scripts");
    if scripts_dir.exists() {
        let mut sh_files = Vec::new();
        collect_files_with_ext(&scripts_dir, "sh", &mut sh_files)?;
        for sh in sh_files {
            let st = Command::new("bash")
                .arg("-n")
                .arg(&sh)
                .status()
                .map_err(|e| format!("run bash -n on {}: {e}", sh.display()))?;
            if !st.success() {
                return Err(format!("shell syntax check failed: {}", sh.display()));
            }
        }
    }
    Ok(())
}

/// `cargo xtask pmd`: Runs PMD 7 CPD Pass-1 & Pass-2 clone-drift audit and enforces `.xtask-baseline.toml`.
pub fn cmd_pmd(root: &Path, min_tokens: usize, require_pmd: bool) -> Result<(), String> {
    let Some(pmd_bin) = find_executable("pmd") else {
        if require_pmd {
            return Err(
                "`pmd` binary not found (install via `brew install pmd` on macOS or `pacman -S pmd` / AUR on Arch Linux)"
                    .to_owned(),
            );
        }
        println!("==> [xtask pmd] Note: `pmd` not installed on PATH; skipping local CPD gate.");
        return Ok(());
    };
    let baseline = load_baseline(root)?;
    let mut dir_args: Vec<String> = Vec::new();
    for &(crate_name, _) in repo_spec::LAYER_RANKS {
        let src_dir = root.join("crates").join(crate_name).join("src");
        if src_dir.exists() {
            dir_args.push("-d".to_owned());
            dir_args.push(src_dir.to_string_lossy().into_owned());
        }
    }
    if dir_args.is_empty() {
        return Ok(());
    }

    println!(
        "==> [xtask pmd] Running PMD 7 CPD Pass 1 (>= {min_tokens} tokens, --ignore-literals)..."
    );
    let pass1 = Command::new(&pmd_bin)
        .args([
            "cpd",
            "--language",
            "rust",
            "--minimum-tokens",
            &min_tokens.to_string(),
            "--ignore-literals",
            "--no-fail-on-violation",
            "--no-fail-on-error",
            "--format",
            "xml",
        ])
        .args(&dir_args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to execute `{}`: {e}", pmd_bin.display()))?;
    if !pass1.status.success() {
        return Err(format!(
            "PMD CPD Pass 1 exited with {}: {}",
            pass1.status,
            String::from_utf8_lossy(&pass1.stderr)
        ));
    }
    let summary1 = parse_pmd_cpd_xml(&String::from_utf8_lossy(&pass1.stdout));

    let pass2 = Command::new(&pmd_bin)
        .args([
            "cpd",
            "--language",
            "rust",
            "--minimum-tokens",
            "100",
            "--ignore-literals",
            "--ignore-identifiers",
            "--no-fail-on-violation",
            "--no-fail-on-error",
            "--format",
            "xml",
        ])
        .args(&dir_args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to execute PMD Pass 2: {e}"))?;
    let summary2 = parse_pmd_cpd_xml(&String::from_utf8_lossy(&pass2.stdout));

    println!(
        "    Pass-1 clones: {} (ceiling {}), max_tokens: {} (ceiling {}) | Pass-2 structural (>=100 tok): {}",
        summary1.clone_count,
        baseline.max_pmd_pass1_clones,
        summary1.max_tokens,
        baseline.max_pmd_pass1_tokens,
        summary2.clone_count
    );

    if min_tokens == 65 {
        if summary1.clone_count > baseline.max_pmd_pass1_clones {
            return Err(format!(
                "PMD CPD clone count regression: {} > baseline ceiling {}",
                summary1.clone_count, baseline.max_pmd_pass1_clones
            ));
        }
        if summary1.max_tokens > baseline.max_pmd_pass1_tokens {
            return Err(format!(
                "PMD CPD largest clone token regression: {} > baseline ceiling {}",
                summary1.max_tokens, baseline.max_pmd_pass1_tokens
            ));
        }
    }
    Ok(())
}

/// `cargo xtask features`: Runs bounded feature-flag powerset checks.
pub fn cmd_features(root: &Path) -> Result<(), String> {
    println!("==> [xtask features] Checking bounded feature-flag build matrix...");
    let cargo = cargo_bin();
    for spec in repo_spec::FEATURE_MATRIX {
        println!("    -> {}", spec.label);
        run_checked(Command::new(&cargo).args(spec.args).current_dir(root))?;
    }
    Ok(())
}

/// `cargo xtask docs`: Builds workspace rustdoc with `-D warnings` to catch broken intra-doc links.
pub fn cmd_docs(root: &Path) -> Result<(), String> {
    println!("==> [xtask docs] Verifying rustdoc intra-doc links (-D warnings)...");
    let cargo = cargo_bin();
    run_checked(
        Command::new(&cargo)
            .args(["doc", "--workspace", "--no-deps", "--offline", "-q"])
            .env("RUSTDOCFLAGS", "-D warnings")
            .current_dir(root),
    )
}

/// `cargo xtask notices [--check]`: Dual `--fix` / `--check` third-party dependency inventory.
pub fn cmd_notices(root: &Path, check_only: bool) -> Result<(), String> {
    println!(
        "==> [xtask notices] {} THIRD_PARTY_NOTICES.md...",
        if check_only {
            "Checking drift of"
        } else {
            "Generating"
        }
    );
    let lock_raw =
        fs::read_to_string(root.join("Cargo.lock")).map_err(|e| format!("read Cargo.lock: {e}"))?;
    let mut pkgs = parse_cargo_lock(&lock_raw);
    let internal: BTreeSet<&str> = repo_spec::LAYER_RANKS.iter().map(|&(n, _)| n).collect();
    pkgs.retain(|p| !internal.contains(p.name.as_str()));
    pkgs.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));

    let mut rendered = String::from(
        "# Third-Party Dependency Inventory\n\n\
         Generated deterministically from `Cargo.lock` via `cargo xtask notices`.\n\
         License and advisory policy is enforced via `deny.toml` (`cargo deny check`).\n\n\
         | Crate | Version | Source |\n\
         | :--- | :--- | :--- |\n",
    );
    if pkgs.is_empty() {
        rendered.push_str("| *(none — pure stdlib workspace)* | `-` | `-` |\n");
    } else {
        for p in &pkgs {
            let src = shorten_source(p.source.as_deref().unwrap_or("workspace"));
            rendered.push_str(&format!("| `{}` | `{}` | `{src}` |\n", p.name, p.version));
        }
    }

    let notices_path = root.join("THIRD_PARTY_NOTICES.md");
    if check_only {
        let existing = fs::read_to_string(&notices_path).map_err(|_| {
            "THIRD_PARTY_NOTICES.md is missing; run `cargo xtask notices` to generate it".to_owned()
        })?;
        if existing != rendered {
            return Err(
                "THIRD_PARTY_NOTICES.md is out of date with Cargo.lock; run `cargo xtask notices`"
                    .to_owned(),
            );
        }
    } else {
        fs::write(&notices_path, rendered)
            .map_err(|e| format!("write {}: {e}", notices_path.display()))?;
    }
    Ok(())
}

/// `cargo xtask release-check`: Confirms `Cargo.toml` workspace version matches `CHANGELOG.md`.
pub fn cmd_release_check(root: &Path) -> Result<(), String> {
    println!(
        "==> [xtask release-check] Verifying Cargo.toml <-> CHANGELOG.md version alignment..."
    );
    let root_toml =
        fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("read Cargo.toml: {e}"))?;
    let pkg_ver = extract_workspace_version(&root_toml)
        .ok_or_else(|| "missing `[workspace.package] version` in Cargo.toml".to_owned())?;
    let changelog = fs::read_to_string(root.join("CHANGELOG.md"))
        .map_err(|e| format!("read CHANGELOG.md: {e}"))?;
    let cl_ver = extract_latest_changelog_version(&changelog)
        .ok_or_else(|| "missing `## [<version>]` section in CHANGELOG.md".to_owned())?;
    if pkg_ver != cl_ver {
        return Err(format!(
            "version drift: Cargo.toml is `{pkg_ver}` but latest CHANGELOG.md entry is `{cl_ver}`"
        ));
    }
    Ok(())
}

/// `cargo xtask lint`: Runs `rustfmt --check` and `clippy --workspace --all-targets -- -D warnings`.
pub fn cmd_lint(root: &Path) -> Result<(), String> {
    println!("==> [xtask lint] Running rustfmt & strict Clippy (-D warnings)...");
    let cargo = cargo_bin();
    run_checked(
        Command::new(&cargo)
            .args(["fmt", "--all", "--", "--check"])
            .current_dir(root),
    )?;
    run_checked(
        Command::new(&cargo)
            .args([
                "clippy",
                "--workspace",
                "--all-targets",
                "--offline",
                "--message-format=short",
                "--",
                "-D",
                "warnings",
            ])
            .current_dir(root),
    )
}

/// `cargo xtask test`: Runs workspace tests (preferring `cargo-nextest` when installed unless `--cargo-test`).
pub fn cmd_test(root: &Path, force_cargo_test: bool) -> Result<(), String> {
    println!("==> [xtask test] Running workspace test suite...");
    let cargo = cargo_bin();
    if !force_cargo_test && find_executable("cargo-nextest").is_some() {
        run_checked(
            Command::new(&cargo)
                .args(["nextest", "run", "--workspace", "--offline"])
                .current_dir(root),
        )
    } else {
        run_checked(
            Command::new(&cargo)
                .args(["test", "--workspace", "--offline", "-q"])
                .current_dir(root),
        )
    }
}

/// `cargo xtask lean`: Runs Lean 4 kernel verification when `HAS_LEAN_SPEC` is enabled.
pub fn cmd_lean(root: &Path, require_lean: bool) -> Result<(), String> {
    if !repo_spec::HAS_LEAN_SPEC {
        return Ok(());
    }
    let spec_path = root.join("lean_experiments/Claim05Spec.lean");
    if !spec_path.exists() {
        return Err(format!("missing Lean spec at {}", spec_path.display()));
    }
    let Some(lean_bin) = find_executable("lean") else {
        if require_lean {
            return Err("`lean` binary not found on PATH".to_owned());
        }
        println!("==> [xtask lean] Note: `lean` not found on PATH; skipping local kernel check.");
        return Ok(());
    };
    println!("==> [xtask lean] Kernel-verifying Lean 4 formal proofs (-DwarningAsError=true)...");
    run_checked(
        Command::new(lean_bin)
            .args(["-DwarningAsError=true", "lean_experiments/Claim05Spec.lean"])
            .current_dir(root),
    )
}

/// `cargo xtask validate`: Full deterministic pre-commit / CI verification gauntlet.
pub fn cmd_validate(root: &Path, isolated_target: bool, skip_tests: bool) -> Result<(), String> {
    if isolated_target && env::var_os("CARGO_TARGET_DIR").is_none() {
        // Note: setting via child Command env avoids unsafe env::set_var in Edition 2024!
        let verify_dir = root.join("target/verify");
        println!(
            "==> [xtask validate] Re-invoking under isolated CARGO_TARGET_DIR={}",
            verify_dir.display()
        );
        let exe = env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let mut cmd = Command::new(exe);
        cmd.arg("validate");
        if skip_tests {
            cmd.arg("--skip-tests");
        }
        cmd.env("CARGO", cargo_bin())
            .env("CARGO_TARGET_DIR", &verify_dir)
            .env("CARGO_BUILD_BUILD_DIR", &verify_dir)
            .current_dir(root);
        return run_checked(&mut cmd);
    }

    cmd_arch(root)?;
    cmd_hygiene(root)?;
    cmd_release_check(root)?;
    cmd_notices(root, true)?;
    cmd_lint(root)?;
    cmd_features(root)?;
    cmd_docs(root)?;
    cmd_pmd(root, 65, false)?;
    cmd_lean(root, false)?;
    if !skip_tests {
        cmd_test(root, false)?;
    }
    println!(
        "==> [xtask validate] ALL GATES PASSED ({})",
        repo_spec::REPO_NAME
    );
    Ok(())
}

fn run_checked(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("failed to spawn {:?}: {e}", cmd.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "command {:?} exited with {status}",
            cmd.get_program()
        ))
    }
}

fn normalize_toml_ws(s: &str) -> String {
    s.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .collect::<Vec<_>>()
        .join("\n")
}

fn shorten_source(raw: &str) -> String {
    if raw.starts_with("registry+") {
        "crates.io".to_owned()
    } else if let Some(rest) = raw.strip_prefix("git+") {
        rest.split('?').next().unwrap_or(rest).to_owned()
    } else {
        raw.to_owned()
    }
}

pub fn collect_files_with_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name != "target" && !name.starts_with('.') {
                collect_files_with_ext(&path, ext, out)?;
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(path);
        }
    }
    Ok(())
}

pub fn find_executable(name: &str) -> Option<PathBuf> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_os) = env::var_os("PATH") {
        search_dirs.extend(env::split_paths(&path_os));
    }
    for extra in [
        "/opt/homebrew/opt/rustup/bin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
    ] {
        search_dirs.push(PathBuf::from(extra));
    }
    if let Some(home) = env::var_os("HOME") {
        let h = PathBuf::from(home);
        search_dirs.push(h.join(".cargo/bin"));
        search_dirs.push(h.join(".elan/bin"));
    }
    for dir in search_dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn is_quarantined_rs_path(rel: &str, quarantine_crates: &[&str]) -> bool {
    quarantine_crates
        .iter()
        .any(|c| rel.starts_with(&format!("crates/{c}/src/")))
}

#[cfg(test)]
mod tests {
    use super::is_quarantined_rs_path;

    #[test]
    fn quarantined_path_check_scopes_only_approved_bridge_src() {
        assert!(!is_quarantined_rs_path(
            "crates/app-core/src/lib.rs",
            &["bridge-foo"]
        ));
        assert!(!is_quarantined_rs_path(
            "crates/bridge-foo/tests/x.rs",
            &["bridge-foo"]
        ));
        assert!(!is_quarantined_rs_path("crates/bridge-foo/src/lib.rs", &[]));
        assert!(is_quarantined_rs_path(
            "crates/bridge-foo/src/lib.rs",
            &["bridge-foo"]
        ));
    }
}
