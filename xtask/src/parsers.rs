//! Pure-`std` parsers for `Cargo.lock`, `.xtask-baseline.toml`, `Cargo.toml`, `CHANGELOG.md`,
//! `cargo metadata --no-deps` JSON, and PMD 7 CPD XML reports.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockPackage {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HygieneBaseline {
    pub default_max_file_lines: usize,
    pub max_pmd_pass1_clones: usize,
    pub max_pmd_pass1_tokens: usize,
    pub secret_scan_allowlist: BTreeSet<String>,
    pub file_line_ceilings: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePkgDeps {
    pub name: String,
    pub deps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PmdXmlSummary {
    pub clone_count: usize,
    pub max_tokens: usize,
}

/// Parses `Cargo.lock` `[[package]]` entries using pure `std`.
pub fn parse_cargo_lock(text: &str) -> Vec<LockPackage> {
    let mut out = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_version: Option<String> = None;
    let mut cur_source: Option<String> = None;
    let mut cur_deps: Vec<String> = Vec::new();
    let mut in_pkg = false;
    let mut in_deps = false;

    let flush = |name: &mut Option<String>,
                 version: &mut Option<String>,
                 source: &mut Option<String>,
                 deps: &mut Vec<String>,
                 out: &mut Vec<LockPackage>| {
        if let (Some(n), Some(v)) = (name.take(), version.take()) {
            out.push(LockPackage {
                name: n,
                version: v,
                source: source.take(),
                dependencies: std::mem::take(deps),
            });
        } else {
            *name = None;
            *version = None;
            *source = None;
            deps.clear();
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line == "[[package]]" {
            flush(
                &mut cur_name,
                &mut cur_version,
                &mut cur_source,
                &mut cur_deps,
                &mut out,
            );
            in_pkg = true;
            in_deps = false;
            continue;
        }
        if line.starts_with('[') {
            flush(
                &mut cur_name,
                &mut cur_version,
                &mut cur_source,
                &mut cur_deps,
                &mut out,
            );
            in_pkg = false;
            in_deps = false;
            continue;
        }
        if !in_pkg || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if in_deps {
            if line.starts_with(']') {
                in_deps = false;
                continue;
            }
            if let Some(q) = unquote_toml_str(line.trim_end_matches(',')) {
                let dep_name = q.split_whitespace().next().unwrap_or(&q).to_owned();
                cur_deps.push(dep_name);
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            match key {
                "name" => cur_name = unquote_toml_str(val),
                "version" => cur_version = unquote_toml_str(val),
                "source" => cur_source = unquote_toml_str(val),
                "dependencies" => {
                    if val.starts_with('[') && !val.ends_with(']') {
                        in_deps = true;
                    } else if val.starts_with('[') && val.ends_with(']') {
                        let inner = &val[1..val.len() - 1];
                        for item in inner.split(',') {
                            if let Some(q) = unquote_toml_str(item.trim()) {
                                let dep_name = q.split_whitespace().next().unwrap_or(&q).to_owned();
                                cur_deps.push(dep_name);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    flush(
        &mut cur_name,
        &mut cur_version,
        &mut cur_source,
        &mut cur_deps,
        &mut out,
    );
    out
}

/// Parses `.xtask-baseline.toml`.
pub fn parse_hygiene_baseline(text: &str) -> Result<HygieneBaseline, String> {
    let mut base = HygieneBaseline {
        default_max_file_lines: 600,
        max_pmd_pass1_clones: 0,
        max_pmd_pass1_tokens: 0,
        secret_scan_allowlist: BTreeSet::new(),
        file_line_ceilings: BTreeMap::new(),
    };
    let mut section = "";
    for (lineno, raw_line) in text.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!(
                ".xtask-baseline.toml:{}: expected `key = value`",
                lineno + 1
            ));
        };
        let key = k.trim();
        let val = v.trim();
        if section == "file_line_ceilings" {
            let path_key = unquote_toml_str(key).unwrap_or_else(|| key.to_owned());
            let lim: usize = val.parse().map_err(|_| {
                format!(
                    ".xtask-baseline.toml:{}: invalid integer `{val}`",
                    lineno + 1
                )
            })?;
            base.file_line_ceilings.insert(path_key, lim);
        } else {
            match key {
                "default_max_file_lines" => {
                    base.default_max_file_lines = val
                        .parse()
                        .map_err(|_| format!("invalid default_max_file_lines `{val}`"))?;
                }
                "max_pmd_pass1_clones" => {
                    base.max_pmd_pass1_clones = val
                        .parse()
                        .map_err(|_| format!("invalid max_pmd_pass1_clones `{val}`"))?;
                }
                "max_pmd_pass1_tokens" => {
                    base.max_pmd_pass1_tokens = val
                        .parse()
                        .map_err(|_| format!("invalid max_pmd_pass1_tokens `{val}`"))?;
                }
                "secret_scan_allowlist" => {
                    let trimmed = val.trim_start_matches('[').trim_end_matches(']');
                    for part in trimmed.split(',') {
                        if let Some(s) = unquote_toml_str(part.trim())
                            && !s.is_empty()
                        {
                            base.secret_scan_allowlist.insert(s);
                        }
                    }
                }
                other => {
                    return Err(format!(
                        ".xtask-baseline.toml:{}: unknown key `{other}`",
                        lineno + 1
                    ));
                }
            }
        }
    }
    Ok(base)
}

/// Extracts `version = "..."` under `[workspace.package]` or `[package]` from root `Cargo.toml`.
pub fn extract_workspace_version(cargo_toml: &str) -> Option<String> {
    let mut section = "";
    for raw in cargo_toml.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }
        if matches!(section, "workspace.package" | "package")
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "version"
        {
            return unquote_toml_str(v.trim());
        }
    }
    None
}

/// Extracts the first `## [<version>]` release header (ignoring `## [Unreleased]`) from `CHANGELOG.md`.
pub fn extract_latest_changelog_version(changelog: &str) -> Option<String> {
    for line in changelog.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## [")
            && let Some((ver, _)) = rest.split_once(']')
        {
            let v = ver.trim();
            if !v.eq_ignore_ascii_case("unreleased") && !v.is_empty() {
                return Some(v.to_owned());
            }
        }
    }
    None
}

/// Extracts `(package_name, normal_or_dev_dep_names)` from `cargo metadata --format-version 1 --no-deps`.
pub fn parse_metadata_no_deps(json: &str) -> Result<Vec<WorkspacePkgDeps>, String> {
    let Some(pkgs_pos) = json.find("\"packages\":[") else {
        return Err("missing `\"packages\":[` in cargo metadata output".into());
    };
    let after_pkgs = &json[pkgs_pos + "\"packages\":[".len()..];
    let pkg_array = slice_balanced(after_pkgs, b'[', b']')
        .ok_or_else(|| "unbalanced `packages` array in cargo metadata".to_owned())?;

    let mut out = Vec::new();
    let bytes = pkg_array.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let sub = &pkg_array[i + 1..];
            let obj = slice_balanced(sub, b'{', b'}')
                .ok_or_else(|| "unbalanced package object in cargo metadata".to_owned())?;
            let name = extract_first_json_string_field(obj, "name")
                .ok_or_else(|| "package missing `name` in cargo metadata".to_owned())?;
            let mut deps = Vec::new();
            if let Some(dep_pos) = obj.find("\"dependencies\":[") {
                let dep_sub = &obj[dep_pos + "\"dependencies\":[".len()..];
                if let Some(dep_arr) = slice_balanced(dep_sub, b'[', b']') {
                    let mut j = 0usize;
                    let dbytes = dep_arr.as_bytes();
                    while j < dbytes.len() {
                        if dbytes[j] == b'{' {
                            let dobj = slice_balanced(&dep_arr[j + 1..], b'{', b'}')
                                .ok_or_else(|| "unbalanced dep object".to_owned())?;
                            if let Some(dname) = extract_first_json_string_field(dobj, "name") {
                                deps.push(dname);
                            }
                            j += dobj.len() + 2;
                            continue;
                        }
                        j += 1;
                    }
                }
            }
            out.push(WorkspacePkgDeps { name, deps });
            i += obj.len() + 2;
            continue;
        }
        i += 1;
    }
    Ok(out)
}

/// Counts `<duplication lines="..." tokens="...">` elements in PMD 7 CPD XML output.
pub fn parse_pmd_cpd_xml(xml: &str) -> PmdXmlSummary {
    let mut clone_count = 0usize;
    let mut max_tokens = 0usize;
    let mut cursor = 0usize;
    while let Some(rel) = xml[cursor..].find("<duplication ") {
        let start = cursor + rel;
        let rest = &xml[start..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag = &rest[..gt];
        clone_count += 1;
        if let Some(t_pos) = tag.find("tokens=\"") {
            let after_t = &tag[t_pos + "tokens=\"".len()..];
            if let Some(end_q) = after_t.find('"')
                && let Ok(toks) = after_t[..end_q].parse::<usize>()
            {
                max_tokens = max_tokens.max(toks);
            }
        }
        cursor = start + gt + 1;
    }
    PmdXmlSummary {
        clone_count,
        max_tokens,
    }
}

/// Extract major semver bucket (`0.x` -> `"0.x"`, `>=1.y.z` -> `"1"`).
pub fn semver_major_bucket(version: &str) -> String {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.');
    let major = parts.next().unwrap_or("0");
    let minor = parts.next().unwrap_or("0");
    if major == "0" {
        format!("0.{minor}")
    } else {
        major.to_owned()
    }
}

fn unquote_toml_str(s: &str) -> Option<String> {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Some(t[1..t.len() - 1].to_owned())
    } else {
        None
    }
}

fn slice_balanced(s: &str, open: u8, close: u8) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut in_str = false;
    let mut esc = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(&s[..idx]);
            }
        }
    }
    None
}

fn extract_first_json_string_field(obj: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let pos = obj.find(&pat)?;
    let rest = &obj[pos + pat.len()..];
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cargo_lock_and_semver_buckets() {
        let sample = r#"
version = 4

[[package]]
name = "app-core"
version = "0.1.0"
dependencies = [
 "serde 1.0.219",
 "zeroize",
]

[[package]]
name = "zeroize"
version = "1.9.2"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
        let pkgs = parse_cargo_lock(sample);
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].name, "app-core");
        assert_eq!(pkgs[0].dependencies, vec!["serde", "zeroize"]);
        assert_eq!(semver_major_bucket("0.6.2"), "0.6");
        assert_eq!(semver_major_bucket("1.9.2"), "1");
    }

    #[test]
    fn parses_metadata_pmd_xml_and_changelog_versions() {
        let meta = r#"{"packages":[{"name":"a","dependencies":[{"name":"b","kind":null}]},{"name":"b","dependencies":[]}]}"#;
        let parsed = parse_metadata_no_deps(meta).unwrap_or_default();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "a");
        assert_eq!(parsed[0].deps, vec!["b"]);

        let xml = r#"<?xml version="1.0"?><pmd-cpd xmlns="https://pmd-code.org/schema/cpd-report"><duplication lines="39" tokens="215"><file path="a.rs" line="1"/></duplication></pmd-cpd>"#;
        let pmd = parse_pmd_cpd_xml(xml);
        assert_eq!(pmd.clone_count, 1);
        assert_eq!(pmd.max_tokens, 215);

        let cl = "# Changelog\n\n## [Unreleased]\n\n## [0.2.0-rc.1] - 2026-12-05\n";
        assert_eq!(
            extract_latest_changelog_version(cl).as_deref(),
            Some("0.2.0-rc.1")
        );
    }
}
