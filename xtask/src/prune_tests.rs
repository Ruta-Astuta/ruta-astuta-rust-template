//! Zero-dependency Rust `prune-tests` audit, consolidation, and fault-injection verifier
//! (adapted from `Urbelis/prune-tests` for Cargo multi-crate workspaces).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::checks::collect_files_with_ext;
use crate::prune_tests_scan::scan_file;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TestLayer {
    Formal,
    Property,
    Unit,
    Integration,
    E2eWire,
}

impl TestLayer {
    const fn label(self) -> &'static str {
        match self {
            Self::Formal => "formal_kani",
            Self::Property => "property_proptest",
            Self::Unit => "unit_src",
            Self::Integration => "integration",
            Self::E2eWire => "e2e_wire",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TestItem {
    pub crate_name: String,
    pub rel_path: String,
    pub fn_name: String,
    pub start_line: usize,
    pub layer: TestLayer,
    pub tokens: BTreeSet<String>,
    pub domain_calls: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct QualityWarning {
    pub severity: &'static str,
    pub rule: &'static str,
    pub rel_path: String,
    pub line: usize,
    pub test_name: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct PruneCandidate {
    pub kind: &'static str,
    pub crate_name: String,
    pub target: String,
    pub peer_or_survivor: String,
    pub score_pct: usize,
    pub suggestion: String,
}

#[derive(Debug, Default)]
pub struct PruneReport {
    pub tests: Vec<TestItem>,
    pub warnings: Vec<QualityWarning>,
    pub candidates: Vec<PruneCandidate>,
    pub binary_test_counts: BTreeMap<String, usize>,
}

pub(crate) fn report_push_test(report: &mut PruneReport, item: TestItem) {
    report.tests.push(item);
}

pub(crate) fn is_suppressed(lines: &[&str], idx: usize, rule: &str) -> bool {
    for check in idx.saturating_sub(1)..=idx {
        if let Some(line) = lines.get(check)
            && line.contains("prune-tests-ignore-next-line")
            && line.contains(rule)
        {
            return true;
        }
    }
    false
}

pub fn cmd_prune_tests(root: &Path, args: &[String]) -> Result<(), String> {
    if let Some("verify-fault") = args.first().map(String::as_str) {
        return run_verify_fault(&args[1..]);
    }

    let mut view = "all";
    let mut json_out = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_out = true,
            "--view" => {
                i += 1;
                view = args.get(i).map(String::as_str).ok_or_else(|| {
                    "--view requires one of summary|inventory|warnings|candidates|all".to_owned()
                })?;
            }
            "--help" | "-h" => {
                println!(
                    "Usage:\n  cargo xtask prune-tests [--view summary|inventory|warnings|candidates|all] [--json]\n  cargo xtask prune-tests verify-fault --before <log> --after <log> --survivor <test_name>"
                );
                return Ok(());
            }
            other => return Err(format!("unknown `xtask prune-tests` flag `{other}`")),
        }
        i += 1;
    }

    if !matches!(
        view,
        "summary" | "inventory" | "warnings" | "candidates" | "all"
    ) {
        return Err(format!(
            "invalid --view `{view}` (expected summary|inventory|warnings|candidates|all)"
        ));
    }

    let report = scan_workspace(root)?;
    if json_out {
        println!("{}", render_json(&report, view));
    } else {
        print_human_report(&report, view);
    }
    Ok(())
}

pub fn scan_workspace(root: &Path) -> Result<PruneReport, String> {
    let mut rs_files = Vec::new();
    collect_files_with_ext(&root.join("crates"), "rs", &mut rs_files)?;
    rs_files.sort();

    let mut report = PruneReport::default();
    for path in rs_files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let crate_name = extract_crate_name(&rel);
        let raw = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        scan_file(&crate_name, &rel, &raw, &mut report);
    }
    find_candidates(&mut report);
    Ok(report)
}

fn extract_crate_name(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.first().copied() == Some("crates") && parts.len() >= 2 {
        parts[1].to_owned()
    } else {
        "workspace".to_owned()
    }
}

fn find_candidates(report: &mut PruneReport) {
    // 1. Fragmented integration test binaries (extra cargo test binary compilation/link units)
    for (rel, &count) in &report.binary_test_counts {
        if count <= 2 {
            let crate_name = extract_crate_name(rel);
            report.candidates.push(PruneCandidate {
                kind: "fragmented-test-binary",
                crate_name,
                target: rel.clone(),
                peer_or_survivor: format!("{count} test(s)"),
                score_pct: if count == 1 { 100 } else { 80 },
                suggestion: "Merge small integration binary with a sibling test suite to cut compile/link overhead.".to_owned(),
            });
        }
    }

    // 2. Near-duplicate bodies & layer-overlap within each crate
    let n = report.tests.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let a = &report.tests[i];
            let b = &report.tests[j];
            if a.crate_name != b.crate_name {
                continue;
            }
            if a.tokens.len() >= 15 && b.tokens.len() >= 15 {
                let pct = jaccard_pct(&a.tokens, &b.tokens);
                if pct >= 72 {
                    report.candidates.push(PruneCandidate {
                        kind: "near-duplicate-body",
                        crate_name: a.crate_name.clone(),
                        target: format!("{}:{} (`{}`)", a.rel_path, a.start_line, a.fn_name),
                        peer_or_survivor: format!("{}:{} (`{}`)", b.rel_path, b.start_line, b.fn_name),
                        score_pct: pct,
                        suggestion: "Consider merging into a table-driven test loop or verifying survivor catches both faults.".to_owned(),
                    });
                }
            }
            let (high, low) = match (a.layer, b.layer) {
                (
                    TestLayer::Integration | TestLayer::E2eWire,
                    TestLayer::Unit | TestLayer::Formal,
                ) => (a, b),
                (
                    TestLayer::Unit | TestLayer::Formal,
                    TestLayer::Integration | TestLayer::E2eWire,
                ) => (b, a),
                _ => continue,
            };
            if high.domain_calls.len() >= 6 && low.domain_calls.len() >= 4 {
                let ov = jaccard_pct(&high.domain_calls, &low.domain_calls);
                if ov >= 60 {
                    report.candidates.push(PruneCandidate {
                        kind: "layer-overlap",
                        crate_name: high.crate_name.clone(),
                        target: format!("{}:{} (`{}` [{}])", high.rel_path, high.start_line, high.fn_name, high.layer.label()),
                        peer_or_survivor: format!("{}:{} (`{}` [{}])", low.rel_path, low.start_line, low.fn_name, low.layer.label()),
                        score_pct: ov,
                        suggestion: "Review whether this higher-layer test duplicates domain assertions already proven at unit/formal layer.".to_owned(),
                    });
                }
            }
        }
    }
    report
        .candidates
        .sort_by_key(|c| std::cmp::Reverse(c.score_pct));
}

fn jaccard_pct(a: &BTreeSet<String>, b: &BTreeSet<String>) -> usize {
    let inter = a.intersection(b).count();
    let uni = a.len() + b.len() - inter;
    (inter * 100).checked_div(uni).unwrap_or(0)
}

pub fn verify_fault_logs(before: &str, after: &str, survivor: &str) -> Result<(), String> {
    let passed_before = log_contains_test_status(before, survivor, true);
    let failed_before = log_contains_test_status(before, survivor, false);
    if !passed_before || failed_before {
        return Err(format!(
            "fault verification failed: survivor `{survivor}` did not cleanly pass in `--before` log"
        ));
    }
    let failed_after = log_contains_test_status(after, survivor, false);
    if !failed_after {
        return Err(format!(
            "fault verification failed: survivor `{survivor}` did NOT fail after fault injection in `--after` log"
        ));
    }
    Ok(())
}

fn run_verify_fault(args: &[String]) -> Result<(), String> {
    let (mut before_p, mut after_p, mut survivor) = (None, None, None);
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--before" => {
                i += 1;
                before_p = args.get(i).cloned();
            }
            "--after" => {
                i += 1;
                after_p = args.get(i).cloned();
            }
            "--survivor" => {
                i += 1;
                survivor = args.get(i).cloned();
            }
            other => return Err(format!("unknown verify-fault flag `{other}`")),
        }
        i += 1;
    }
    let b = fs::read_to_string(
        before_p.ok_or_else(|| "verify-fault requires --before <log>".to_owned())?,
    )
    .map_err(|e| format!("read --before log: {e}"))?;
    let a = fs::read_to_string(
        after_p.ok_or_else(|| "verify-fault requires --after <log>".to_owned())?,
    )
    .map_err(|e| format!("read --after log: {e}"))?;
    let s = survivor.ok_or_else(|| "verify-fault requires --survivor <test_name>".to_owned())?;
    verify_fault_logs(&b, &a, &s)?;
    println!(
        "VERIFIED: survivor `{s}` passed cleanly before fault and failed under injected fault."
    );
    Ok(())
}

fn log_contains_test_status(log: &str, survivor: &str, want_pass: bool) -> bool {
    let suffix = format!("::{survivor}");
    for line in log.lines() {
        let t = line.trim();
        let name_hit = t.contains(survivor)
            && t.split_whitespace()
                .any(|w| w == survivor || w.ends_with(&suffix));
        if !name_hit {
            continue;
        }
        if want_pass && (t.ends_with("... ok") || t.starts_with("PASS ")) {
            return true;
        }
        if !want_pass && (t.ends_with("... FAILED") || t.starts_with("FAIL ")) {
            return true;
        }
    }
    false
}

fn layer_counts(report: &PruneReport) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for l in [
        TestLayer::Unit,
        TestLayer::Property,
        TestLayer::Integration,
        TestLayer::E2eWire,
        TestLayer::Formal,
    ] {
        counts.insert(l.label(), 0);
    }
    for t in &report.tests {
        *counts.entry(t.layer.label()).or_insert(0) += 1;
    }
    counts
}

fn print_human_report(report: &PruneReport, view: &str) {
    let counts = layer_counts(report);
    println!("==> [xtask prune-tests] Test Pyramid & Hygiene Audit");
    println!(
        "  total_tests: {} | unit_src: {} | property: {} | integration: {} | e2e_wire: {} | formal_kani: {} | int_binaries: {}",
        report.tests.len(),
        counts.get("unit_src").copied().unwrap_or(0),
        counts.get("property_proptest").copied().unwrap_or(0),
        counts.get("integration").copied().unwrap_or(0),
        counts.get("e2e_wire").copied().unwrap_or(0),
        counts.get("formal_kani").copied().unwrap_or(0),
        report.binary_test_counts.len(),
    );
    println!(
        "  warnings: {} | candidates: {}",
        report.warnings.len(),
        report.candidates.len()
    );
    if matches!(view, "warnings" | "all") && !report.warnings.is_empty() {
        println!("\n-- Quality Warnings (top 25) --");
        for w in report.warnings.iter().take(25) {
            println!(
                "  [{}] {} @ {}:{} (`{}`) — {}",
                w.severity, w.rule, w.rel_path, w.line, w.test_name, w.detail
            );
        }
    }
    if matches!(view, "candidates" | "all") && !report.candidates.is_empty() {
        println!("\n-- Consolidation & Layer Candidates (top 25) --");
        for c in report.candidates.iter().take(25) {
            println!(
                "  [{}% {}] {} <-> {} ({})",
                c.score_pct, c.kind, c.target, c.peer_or_survivor, c.suggestion
            );
        }
    }
    if matches!(view, "inventory" | "all") {
        println!("\n-- Per-Crate Test Distribution --");
        let mut by_crate: BTreeMap<&str, usize> = BTreeMap::new();
        for t in &report.tests {
            *by_crate.entry(&t.crate_name).or_insert(0) += 1;
        }
        for (c, n) in by_crate {
            println!("  {c:<20}: {n}");
        }
    }
}

fn render_json(report: &PruneReport, view: &str) -> String {
    let counts = layer_counts(report);
    let mut out = format!(
        "{{\"view\":\"{}\",\"total_tests\":{},\"int_binaries\":{},\"layers\":{{\"unit_src\":{},\"property_proptest\":{},\"integration\":{},\"e2e_wire\":{},\"formal_kani\":{}}},\"warning_count\":{},\"candidate_count\":{}",
        escape_json(view),
        report.tests.len(),
        report.binary_test_counts.len(),
        counts.get("unit_src").copied().unwrap_or(0),
        counts.get("property_proptest").copied().unwrap_or(0),
        counts.get("integration").copied().unwrap_or(0),
        counts.get("e2e_wire").copied().unwrap_or(0),
        counts.get("formal_kani").copied().unwrap_or(0),
        report.warnings.len(),
        report.candidates.len(),
    );
    if matches!(view, "warnings" | "all") {
        out.push_str(",\"warnings\":[");
        for (i, w) in report.warnings.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"severity\":\"{}\",\"rule\":\"{}\",\"path\":\"{}\",\"line\":{},\"test\":\"{}\",\"detail\":\"{}\"}}",
                w.severity, w.rule, escape_json(&w.rel_path), w.line, escape_json(&w.test_name), escape_json(&w.detail)
            ));
        }
        out.push(']');
    }
    if matches!(view, "candidates" | "all") {
        out.push_str(",\"candidates\":[");
        for (i, c) in report.candidates.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"kind\":\"{}\",\"crate\":\"{}\",\"score_pct\":{},\"target\":\"{}\",\"peer\":\"{}\"}}",
                c.kind, escape_json(&c.crate_name), c.score_pct, escape_json(&c.target), escape_json(&c.peer_or_survivor)
            ));
        }
        out.push(']');
    }
    out.push('}');
    out
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_warnings_suppressions_and_duplicates() {
        let mut report = PruneReport::default();
        let src = r#"
#[test]
fn empty_check() { let _x = 1 + 1; }

// prune-tests-ignore-next-line assertion-free-test -- intentional compile smoke
#[test]
fn suppressed_check() { let _x = 2; }

#[test]
fn dup_one() {
    let seed = prepare_stage_one_seed(10, 20);
    let alpha_beta = compute_alpha_beta(seed, 30);
    let gamma_delta = combine_gamma_delta(alpha_beta, 40);
    let eps = finalize_epsilon_transform(gamma_delta);
    let audit = record_audit_trail(eps, "alpha");
    let flush = flush_snapshot_buffer(audit);
    let z = normalize_zeta_bounds(flush);
    assert_eq!(z, 42);
}

#[test]
fn dup_two() {
    let seed = prepare_stage_one_seed(11, 22);
    let alpha_beta = compute_alpha_beta(seed, 33);
    let gamma_delta = combine_gamma_delta(alpha_beta, 44);
    let eps = finalize_epsilon_transform(gamma_delta);
    let audit = record_audit_trail(eps, "beta");
    let flush = flush_snapshot_buffer(audit);
    let z = normalize_zeta_bounds(flush);
    assert_eq!(z, 99);
}
proptest! {
    #[test]
    fn regex_brace_in_proptest_header(s in "[a-z]{1,4}") {
        prop_assert!(!s.is_empty());
    }
}
"#;
        scan_file(
            "app-core",
            "crates/app-core/tests/small_bin.rs",
            src,
            &mut report,
        );
        find_candidates(&mut report);
        assert_eq!(report.tests.len(), 5);
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(report.warnings[0].rule, "assertion-free-test");
        assert!(
            report
                .candidates
                .iter()
                .any(|c| c.kind == "near-duplicate-body")
        );
    }

    #[test]
    fn verify_fault_requires_pass_before_and_fail_after() {
        let before = "test alpha ... ok\ntest mod::survivor_fn ... ok\n";
        let after = "test alpha ... ok\ntest mod::survivor_fn ... FAILED\n";
        assert!(verify_fault_logs(before, after, "survivor_fn").is_ok());
        assert!(verify_fault_logs(before, before, "survivor_fn").is_err());
        assert!(verify_fault_logs(after, after, "survivor_fn").is_err());
    }
}
