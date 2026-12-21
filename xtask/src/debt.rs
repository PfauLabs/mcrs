use crate::metadata::Workspace;
use crate::scope::Head;
use crate::source;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta, Token};

pub const KORSAI_VERSION: &str = "0.13.0";
const KORSAI_SHA256: &str = "bd7835952e27107e00d446c310126f3b04a7abcf5b4759bf5566f4867332be1e";
const KORSAI_BASELINE_PATH: &str = ".korsai-baseline.json";
const EXPECTATIONS_PATH: &str = ".lint-expectations";
const COMMAND: &str = "cargo run -p xtask -- lint-baseline";
const GROWTH_VARIABLE: &str = "CHECKS_DEBT_GROWTH";
const GROWTH_LABEL: &str = "debt-growth";
const SUPPRESSED_TOOLS: [&str; 2] = ["clippy", "mcrs"];
const LISTED: usize = 20;

#[derive(Default, PartialEq, Eq, Debug)]
struct Debt {
    expectations: BTreeMap<String, usize>,
}

impl Debt {
    fn parse(expectations: &str) -> Result<Debt, String> {
        let expectations = lines(expectations)
            .map(|line| {
                line.split_once(' ')
                    .and_then(|(lint, count)| Some((lint.to_owned(), count.parse().ok()?)))
                    .ok_or_else(|| format!("{EXPECTATIONS_PATH}: {line:?} is not `<lint> <count>`"))
            })
            .collect::<Result<_, String>>()?;
        Ok(Debt { expectations })
    }

    fn render_expectations(&self) -> String {
        self.expectations
            .iter()
            .map(|(lint, count)| format!("{lint} {count}\n"))
            .collect()
    }

    fn summary(&self, findings: &Findings) -> String {
        format!(
            "{} lint expectations, {} korsai findings in {KORSAI_BASELINE_PATH}",
            self.expectations.values().sum::<usize>(),
            findings.findings.len()
        )
    }
}

#[derive(Deserialize, Default, PartialEq, Eq, Debug)]
struct Findings {
    findings: BTreeSet<Finding>,
}

#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Finding {
    rule: String,
    key: String,
}

impl Findings {
    fn parse(path: &str, text: &str) -> Result<Findings, String> {
        serde_json::from_str(text).map_err(|e| format!("{path} is not a korsai baseline: {e}"))
    }
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

pub fn write(root: &Path) -> Result<String, String> {
    let findings = korsai(root, &root.join(KORSAI_BASELINE_PATH))?;
    let debt = measure(root, &Head::Worktree)?;
    fs::write(root.join(EXPECTATIONS_PATH), debt.render_expectations())
        .map_err(|e| format!("{EXPECTATIONS_PATH}: {e}"))?;
    Ok(debt.summary(&findings))
}

pub fn check(root: &Path, head: &Head, base: &str) -> Result<String, String> {
    let output = std::env::temp_dir().join(format!("korsai-{}.json", std::process::id()));
    let found = korsai(root, &output);
    let _ = fs::remove_file(&output);
    let found = found?;
    let listed = match committed(root, head, KORSAI_BASELINE_PATH)? {
        Some(text) => Findings::parse(KORSAI_BASELINE_PATH, &text)?,
        None => {
            return Err(format!(
                "{KORSAI_BASELINE_PATH} is missing; run {COMMAND} and commit it"
            ));
        }
    };
    let changed = changed_findings(&listed, &found);
    if !changed.is_empty() {
        let shown: Vec<&str> = changed.iter().take(LISTED).map(String::as_str).collect();
        return Err(format!(
            "korsai findings differ from {KORSAI_BASELINE_PATH} in {} entries: {}; fix each new finding, and when an entry is gone run {COMMAND} and commit {KORSAI_BASELINE_PATH}; a regenerated file must not add entries",
            changed.len(),
            shown.join("; ")
        ));
    }
    let measured = measure(root, head)?;
    let committed = read(root, head)?.unwrap_or_default();
    let drift = drift(&committed, &measured);
    if !drift.is_empty() {
        return Err(format!(
            "the lint baseline differs from the code: {}; run {COMMAND} and commit {EXPECTATIONS_PATH}",
            drift.join("; ")
        ));
    }
    let allowed = std::env::var(GROWTH_VARIABLE).is_ok_and(|value| value == "allowed");
    let base_head = Head::Commit(base.to_owned());
    if let Some(before) = read(root, &base_head)? {
        let growth = growth(&before, &committed);
        if !growth.is_empty() && !allowed {
            return Err(format!(
                "the lint baseline grows against {base}: {}; remove the new debt, or set the label {GROWTH_LABEL} on the pull request and run the failed jobs again",
                growth.join("; ")
            ));
        }
    }
    if let Some(text) = self::committed(root, &base_head, KORSAI_BASELINE_PATH)? {
        let before = Findings::parse(KORSAI_BASELINE_PATH, &text)?;
        let added = added_findings(&before, &listed);
        if !added.is_empty() && !allowed {
            return Err(format!(
                "{KORSAI_BASELINE_PATH} grows against {base}: {}; remove the new findings, or set the label {GROWTH_LABEL} on the pull request and run the failed jobs again",
                added
                    .iter()
                    .take(LISTED)
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
    }
    Ok(measured.summary(&found))
}

fn read(root: &Path, head: &Head) -> Result<Option<Debt>, String> {
    committed(root, head, EXPECTATIONS_PATH)?
        .map(|text| Debt::parse(&text))
        .transpose()
}

fn committed(root: &Path, head: &Head, path: &str) -> Result<Option<String>, String> {
    let present = source::files(root, head)?
        .into_iter()
        .any(|listed| listed == path);
    if !present {
        return Ok(None);
    }
    let mut files = source::read_files(root, head, &[path.to_owned()])?;
    Ok(Some(files.remove(path).unwrap_or_default()))
}

fn measure(root: &Path, head: &Head) -> Result<Debt, String> {
    Ok(Debt {
        expectations: expectations(root, head)?,
    })
}

fn expectations(root: &Path, head: &Head) -> Result<BTreeMap<String, usize>, String> {
    let workspace = Workspace::load(root)?;
    let mut paths = source::rust_files(root, head)?;
    paths.retain(|path| workspace.owner(path).is_some());
    let mut counter = Expectations::default();
    for (path, text) in source::read_files(root, head, &paths)? {
        counter.visit_file(&source::parse(&path, &text)?);
    }
    Ok(counter.0)
}

#[derive(Default)]
struct Expectations(BTreeMap<String, usize>);

impl Expectations {
    fn count(&mut self, meta: &Meta) {
        let Meta::List(list) = meta else {
            return;
        };
        let Some(name) = list.path.get_ident() else {
            return;
        };
        let Ok(nested) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        else {
            return;
        };
        match name.to_string().as_str() {
            "cfg_attr" => {
                for inner in nested.iter().skip(1) {
                    self.count(inner);
                }
            }
            "expect" | "allow" => {
                for lint in &nested {
                    let Meta::Path(path) = lint else {
                        continue;
                    };
                    let tool = path
                        .segments
                        .first()
                        .map(|segment| segment.ident.to_string());
                    if tool.is_some_and(|tool| SUPPRESSED_TOOLS.contains(&tool.as_str())) {
                        let segments: Vec<String> = path
                            .segments
                            .iter()
                            .map(|segment| segment.ident.to_string())
                            .collect();
                        *self.0.entry(segments.join("::")).or_default() += 1;
                    }
                }
            }
            _ => {}
        }
    }
}

impl<'ast> Visit<'ast> for Expectations {
    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        self.count(&attr.meta);
        visit::visit_attribute(self, attr);
    }
}

fn korsai(root: &Path, baseline: &Path) -> Result<Findings, String> {
    let install = format!(
        "download https://github.com/PfauLabs/korsai/releases/download/v{KORSAI_VERSION}/korsai-{KORSAI_VERSION}-<host target>.tar.gz, check that its sha256 is {KORSAI_SHA256}, unpack it, link its bin/korsai into a directory of its own on PATH (its bin directory also holds cargo and rustc, which must not shadow yours) and run `korsai setup`"
    );
    let version = Command::new("korsai")
        .arg("--version")
        .output()
        .map_err(|e| format!("could not run korsai: {e}; install it with {install}"))?;
    let version = String::from_utf8_lossy(&version.stdout);
    if !version
        .split_whitespace()
        .any(|word| word == KORSAI_VERSION)
    {
        return Err(format!(
            "korsai reports {:?}, the check needs {KORSAI_VERSION}; install it with {install}",
            version.trim()
        ));
    }
    let status = Command::new("korsai")
        .args(["check", ".", "--all-features", "--color", "never"])
        .arg("--write-baseline")
        .arg(baseline)
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run korsai: {e}"))?;
    if !status.success() {
        return Err(format!("korsai failed: {status}"));
    }
    let text =
        fs::read_to_string(baseline).map_err(|e| format!("korsai wrote no baseline: {e}"))?;
    Findings::parse(&baseline.display().to_string(), &text)
}

fn changed_findings(listed: &Findings, found: &Findings) -> Vec<String> {
    let new = found
        .findings
        .difference(&listed.findings)
        .map(|finding| format!("new {} {}", finding.rule, finding.key));
    let gone = listed
        .findings
        .difference(&found.findings)
        .map(|finding| format!("gone {} {}", finding.rule, finding.key));
    new.chain(gone).collect()
}

fn added_findings(before: &Findings, after: &Findings) -> Vec<String> {
    after
        .findings
        .difference(&before.findings)
        .map(|finding| format!("{} {}", finding.rule, finding.key))
        .collect()
}

fn drift(committed: &Debt, measured: &Debt) -> Vec<String> {
    let mut problems = Vec::new();
    let lints: BTreeSet<&String> = committed
        .expectations
        .keys()
        .chain(measured.expectations.keys())
        .collect();
    for lint in lints {
        let count = |debt: &Debt| debt.expectations.get(lint).copied().unwrap_or_default();
        let (listed, found) = (count(committed), count(measured));
        if listed != found {
            problems.push(format!("{lint}: {listed} listed, {found} found"));
        }
    }
    problems
}

fn growth(before: &Debt, after: &Debt) -> Vec<String> {
    let mut problems = Vec::new();
    for (lint, &count) in &after.expectations {
        let was = before.expectations.get(lint).copied().unwrap_or_default();
        if count > was {
            problems.push(format!("{lint} expectations {was} -> {count}"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn debt(expectations: &str) -> Debt {
        Debt::parse(expectations).expect("test baselines are well formed")
    }

    #[test]
    fn expectations_are_counted_per_lint_through_cfg_attr_and_inner_attributes() {
        let file = syn::parse_file(concat!(
            "#![expect(clippy::indexing_slicing, reason = \"r\")]\n",
            "#[cfg_attr(mcrs_lint, expect(mcrs::alloc_in_tick, reason = \"r\"))]\n",
            "fn a() {\n",
            "    #[allow(clippy::indexing_slicing, dead_code)]\n",
            "    let _ = 1;\n",
            "}\n",
            "#[cfg_attr(test, expect(\n    clippy::too_many_lines,\n    reason = \"r\"\n))]\n",
            "fn b() {}\n",
        ))
        .expect("the sample parses");
        let mut counter = Expectations::default();
        counter.visit_file(&file);
        let counted: Vec<(&str, usize)> = counter.0.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(
            counted,
            [
                ("clippy::indexing_slicing", 2),
                ("clippy::too_many_lines", 1),
                ("mcrs::alloc_in_tick", 1),
            ]
        );
    }

    #[test]
    fn growth_is_judged_per_lint() {
        let before = debt("clippy::a 2\nmcrs::b 1\n");
        let shrunk = debt("clippy::a 1\n");
        assert!(growth(&before, &shrunk).is_empty());
        let grown = debt("clippy::a 1\nmcrs::b 2\nclippy::c 1\n");
        assert_eq!(
            growth(&before, &grown),
            [
                "clippy::c expectations 0 -> 1",
                "mcrs::b expectations 1 -> 2"
            ]
        );
    }

    #[test]
    fn a_new_finding_and_a_gone_entry_both_differ_from_the_baseline() {
        let findings = |json: &str| Findings::parse("test", json).expect("test baselines parse");
        let listed = findings(
            r#"{"version": 1, "findings": [
                {"rule": "long-file", "key": "a::b", "fingerprint": "1"},
                {"rule": "field-leak", "key": "a::C::d", "fingerprint": "2"}
            ]}"#,
        );
        assert!(changed_findings(&listed, &listed).is_empty());
        let found = findings(
            r#"{"version": 1, "findings": [
                {"rule": "field-leak", "key": "a::C::d", "fingerprint": "2"},
                {"rule": "long-file", "key": "a::e", "fingerprint": "3"}
            ]}"#,
        );
        assert_eq!(
            changed_findings(&listed, &found),
            ["new long-file a::e", "gone long-file a::b"]
        );
        assert_eq!(added_findings(&listed, &found), ["long-file a::e"]);
        assert!(added_findings(&found, &found).is_empty());
    }
}
