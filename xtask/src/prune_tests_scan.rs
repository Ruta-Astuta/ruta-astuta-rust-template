use std::collections::BTreeSet;

use crate::prune_tests::{
    PruneReport, QualityWarning, TestItem, TestLayer, is_suppressed, report_push_test,
};

fn classify_integration_binary(rel: &str) -> Option<(TestLayer, String)> {
    let (prefix, suffix) = rel.split_once("/tests/")?;
    if !rel.ends_with(".rs") || suffix.starts_with("common/") || suffix == "common.rs" {
        return None;
    }
    let (stem, binary_rel) = match suffix.split_once('/') {
        Some((suite, _)) => (suite, format!("{prefix}/tests/{suite}/main.rs")),
        None => (suffix.trim_end_matches(".rs"), rel.to_owned()),
    };
    let layer = if stem.starts_with("wire_")
        || stem.starts_with("e2e_")
        || stem.starts_with("tui_")
        || stem.starts_with("pty_")
        || stem.starts_with("daemon_")
        || stem.starts_with("mcp_")
    {
        TestLayer::E2eWire
    } else {
        TestLayer::Integration
    };
    Some((layer, binary_rel))
}

pub(crate) fn scan_file(crate_name: &str, rel: &str, src: &str, report: &mut PruneReport) {
    let lines: Vec<&str> = src.lines().collect();
    let line_offsets = compute_line_offsets(src);
    let integration_bin = classify_integration_binary(rel);
    let integration_layer = integration_bin.as_ref().map(|(l, _)| *l);

    if let Some((_, bin_key)) = &integration_bin {
        report
            .binary_test_counts
            .entry(bin_key.clone())
            .or_insert(0);
    }

    let mut idx = 0usize;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        let in_proptest = trimmed.starts_with("proptest!");
        let is_attr = trimmed == "#[test]"
            || trimmed.starts_with("#[tokio::test")
            || trimmed == "#[kani::proof]";

        if !is_attr && !in_proptest {
            idx += 1;
            continue;
        }

        if in_proptest {
            if let Some(open_b) = find_brace_from_line(src, &line_offsets, idx) {
                let end_b = find_matching_brace(src.as_bytes(), open_b);
                let end_line =
                    offset_to_line(&line_offsets, end_b).min(lines.len().saturating_sub(1));
                let mut sub_line = idx + 1;
                while sub_line <= end_line {
                    if let Some(fn_name) = parse_fn_name(lines[sub_line])
                        && let Some(fn_open) = find_brace_from_line(src, &line_offsets, sub_line)
                    {
                        let fn_end_b = find_matching_brace(src.as_bytes(), fn_open).min(end_b);
                        let fn_end_line = offset_to_line(&line_offsets, fn_end_b);
                        let fn_body = &src[fn_open..=fn_end_b.min(src.len().saturating_sub(1))];
                        if let Some((_, bin_key)) = &integration_bin {
                            *report
                                .binary_test_counts
                                .entry(bin_key.clone())
                                .or_insert(0) += 1;
                        }
                        register_test(
                            crate_name,
                            rel,
                            &fn_name,
                            sub_line + 1,
                            fn_end_line + 1,
                            TestLayer::Property,
                            &lines,
                            sub_line,
                            fn_body,
                            false,
                            report,
                        );
                        sub_line = fn_end_line + 1;
                        continue;
                    }
                    sub_line += 1;
                }
                idx = end_line + 1;
                continue;
            }
            idx += 1;
            continue;
        }

        let mut layer = if trimmed == "#[kani::proof]" {
            TestLayer::Formal
        } else {
            integration_layer.unwrap_or(TestLayer::Unit)
        };
        let mut should_panic = false;
        let mut bare_ignore_line: Option<usize> = None;

        // Inspect adjacent attributes around #[test]
        let mut scan_fn = idx + 1;
        for back in (idx.saturating_sub(3)..=idx).rev() {
            let t = lines[back].trim();
            if t.starts_with("#[should_panic") {
                should_panic = true;
            }
            if t == "#[ignore]" {
                bare_ignore_line = Some(back + 1);
            }
        }
        while scan_fn < lines.len() {
            let t = lines[scan_fn].trim();
            if t.is_empty() || t.starts_with("//") {
                scan_fn += 1;
                continue;
            }
            if t.starts_with("#[") {
                if t.starts_with("#[should_panic") {
                    should_panic = true;
                }
                if t == "#[ignore]" {
                    bare_ignore_line = Some(scan_fn + 1);
                }
                if t == "#[kani::proof]" {
                    layer = TestLayer::Formal;
                }
                scan_fn += 1;
                continue;
            }
            break;
        }

        if let Some(ign_line) = bare_ignore_line
            && !is_suppressed(&lines, ign_line - 1, "ignored-without-reason")
        {
            report.warnings.push(QualityWarning {
                severity: "High",
                rule: "ignored-without-reason",
                rel_path: rel.to_owned(),
                line: ign_line,
                test_name: lines
                    .get(scan_fn)
                    .and_then(|l| parse_fn_name(l))
                    .unwrap_or_else(|| "test".to_owned()),
                detail: "Bare `#[ignore]` without `= \"reason\"` explanation.".to_owned(),
            });
        }

        if scan_fn < lines.len()
            && let Some(fn_name) = parse_fn_name(lines[scan_fn])
            && let Some(open_b) = find_brace_from_line(src, &line_offsets, scan_fn)
        {
            let end_b = find_matching_brace(src.as_bytes(), open_b);
            let end_line = offset_to_line(&line_offsets, end_b);
            let body = &src[open_b..=end_b.min(src.len().saturating_sub(1))];
            if let Some((_, bin_key)) = &integration_bin {
                *report
                    .binary_test_counts
                    .entry(bin_key.clone())
                    .or_insert(0) += 1;
            }
            register_test(
                crate_name,
                rel,
                &fn_name,
                idx + 1,
                end_line + 1,
                layer,
                &lines,
                scan_fn,
                body,
                should_panic,
                report,
            );
            idx = end_line + 1;
            continue;
        }
        idx += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn register_test(
    crate_name: &str,
    rel: &str,
    fn_name: &str,
    start_line: usize,
    end_line: usize,
    layer: TestLayer,
    lines: &[&str],
    fn_line_idx: usize,
    body: &str,
    should_panic: bool,
    report: &mut PruneReport,
) {
    let fn_len = end_line.saturating_sub(start_line) + 1;
    if fn_len > 120 && !is_suppressed(lines, start_line.saturating_sub(1), "oversized-test-fn") {
        report.warnings.push(QualityWarning {
            severity: "Low",
            rule: "oversized-test-fn",
            rel_path: rel.to_owned(),
            line: start_line,
            test_name: fn_name.to_owned(),
            detail: format!(
                "Test spans {fn_len} lines (> 120); consider splitting or table-driving."
            ),
        });
    }

    let mut assertion_hits = 0usize;
    let body_start = fn_line_idx;
    let body_end = (end_line.saturating_sub(1)).min(lines.len().saturating_sub(1));
    for line_idx in body_start..=body_end {
        let raw_line = lines[line_idx];
        let code = raw_line.split("//").next().unwrap_or("");
        for needle in [
            "assert!",
            "assert_eq!",
            "assert_ne!",
            "assert_matches!",
            "debug_assert",
            "panic!",
            "prop_assert",
            "kani::assert",
            "kani::cover",
            ".expect(",
            "verify_",
            "check_",
            "assert_",
        ] {
            if code.contains(needle) {
                assertion_hits += 1;
            }
        }
        if (code.contains("assert!(true)") || has_identical_assert_eq(code))
            && !is_suppressed(lines, line_idx, "tautological-assert")
        {
            report.warnings.push(QualityWarning {
                severity: "High",
                rule: "tautological-assert",
                rel_path: rel.to_owned(),
                line: line_idx + 1,
                test_name: fn_name.to_owned(),
                detail: "Assertion compares identical operands or literal `true`.".to_owned(),
            });
        }
        if (code.contains("thread::sleep(") || code.contains("::sleep("))
            && !is_suppressed(lines, line_idx, "fixed-sleep-in-test")
        {
            report.warnings.push(QualityWarning {
                severity: "Medium",
                rule: "fixed-sleep-in-test",
                rel_path: rel.to_owned(),
                line: line_idx + 1,
                test_name: fn_name.to_owned(),
                detail: "Wall-clock sleep in test causes flakiness and slow suites.".to_owned(),
            });
        }
        if (code.contains("SystemTime::now()") || code.contains("Instant::now()"))
            && !is_suppressed(lines, line_idx, "wall-clock-in-test")
        {
            report.warnings.push(QualityWarning {
                severity: "Medium",
                rule: "wall-clock-in-test",
                rel_path: rel.to_owned(),
                line: line_idx + 1,
                test_name: fn_name.to_owned(),
                detail: "Non-deterministic wall clock inside test; prefer injected timestamps."
                    .to_owned(),
            });
        }
    }

    if !should_panic
        && assertion_hits == 0
        && !is_suppressed(lines, start_line.saturating_sub(1), "assertion-free-test")
    {
        report.warnings.push(QualityWarning {
            severity: "High",
            rule: "assertion-free-test",
            rel_path: rel.to_owned(),
            line: start_line,
            test_name: fn_name.to_owned(),
            detail: "Test has zero observable assertion/check calls.".to_owned(),
        });
    }

    let (tokens, domain_calls) = tokenize_body(body);
    report_push_test(
        report,
        TestItem {
            crate_name: crate_name.to_owned(),
            rel_path: rel.to_owned(),
            fn_name: fn_name.to_owned(),
            start_line,
            layer,
            tokens,
            domain_calls,
        },
    );
}

fn has_identical_assert_eq(code: &str) -> bool {
    let Some(pos) = code.find("assert_eq!(") else {
        return false;
    };
    let rest = &code[(pos + "assert_eq!(".len())..];
    let Some(end) = rest.find(')') else {
        return false;
    };
    let inside = &rest[..end];
    let mut parts = inside.split(',');
    let (Some(lhs), Some(rhs), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let l = lhs.trim();
    !l.is_empty() && l == rhs.trim()
}

fn tokenize_body(body: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut tokens = BTreeSet::new();
    let mut domain_calls = BTreeSet::new();
    let mut cleaned = String::with_capacity(body.len());
    let mut in_str = false;
    let mut escape = false;
    for ch in body.chars() {
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
                cleaned.push(' ');
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
            cleaned.push_str(" LIT ");
        } else {
            cleaned.push(ch);
        }
    }
    for tok in cleaned.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if tok.len() < 3 || tok.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        tokens.insert(tok.to_owned());
        if !matches!(
            tok,
            "let"
                | "mut"
                | "assert"
                | "assert_eq"
                | "assert_ne"
                | "expect"
                | "unwrap"
                | "clone"
                | "to_owned"
                | "to_string"
                | "vec"
                | "format"
                | "from"
                | "into"
                | "Some"
                | "None"
                | "true"
                | "false"
                | "for"
                | "match"
                | "return"
        ) && (tok.contains('_') || tok.chars().next().is_some_and(char::is_uppercase))
        {
            domain_calls.insert(tok.to_owned());
        }
    }
    (tokens, domain_calls)
}

fn compute_line_offsets(src: &str) -> Vec<usize> {
    let mut offs = vec![0usize];
    for (idx, b) in src.bytes().enumerate() {
        if b == b'\n' {
            offs.push(idx + 1);
        }
    }
    offs
}

fn offset_to_line(offs: &[usize], offset: usize) -> usize {
    offs.partition_point(|&start| start <= offset)
        .saturating_sub(1)
}

fn find_brace_from_line(src: &str, offs: &[usize], line_idx: usize) -> Option<usize> {
    let mut i = *offs.get(line_idx)?;
    let bytes = src.as_bytes();
    let mut in_str = false;
    let mut raw_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if !raw_str && b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
                raw_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'r' && bytes.get(i + 1) == Some(&b'"') {
            in_str = true;
            raw_str = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'{' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_matching_brace(bytes: &[u8], open_idx: usize) -> usize {
    let mut depth = 0usize;
    let mut i = open_idx;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len().saturating_sub(1)
}

fn parse_fn_name(line: &str) -> Option<String> {
    let idx = line.find("fn ")?;
    let rest = &line[(idx + 3)..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}
