use crate::metadata::Workspace;
use crate::scope::Head;
use crate::source;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta, Token};

pub const DESLOP_PLEASE_VERSION: &str = "0.2.0";
const DESLOP_PLEASE_TARGET: &str = "x86_64-unknown-linux-gnu";
const WASM_TARGET: &str = "wasm32-unknown-unknown";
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

    fn summary(&self) -> String {
        format!(
            "{} lint expectations, 0 deslop-please findings",
            self.expectations.values().sum::<usize>()
        )
    }
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

pub fn write(root: &Path) -> Result<String, String> {
    require_no_findings(root, &[])?;
    let debt = measure(root, &Head::Worktree)?;
    fs::write(root.join(EXPECTATIONS_PATH), debt.render_expectations())
        .map_err(|e| format!("{EXPECTATIONS_PATH}: {e}"))?;
    Ok(debt.summary())
}

pub fn check(
    root: &Path,
    head: &Head,
    base: &str,
    wasm_packages: &[&str],
) -> Result<String, String> {
    require_no_findings(root, wasm_packages)?;
    let measured = measure(root, head)?;
    let committed = read(root, head)?.unwrap_or_default();
    let drift = drift(&committed, &measured);
    if !drift.is_empty() {
        return Err(format!(
            "the lint baseline differs from the code: {}; run {COMMAND} and commit {EXPECTATIONS_PATH}",
            drift.join("; ")
        ));
    }
    if let Some(before) = read(root, &Head::Commit(base.to_owned()))? {
        let growth = growth(&before, &committed);
        let allowed = std::env::var(GROWTH_VARIABLE).is_ok_and(|value| value == "allowed");
        if !growth.is_empty() && !allowed {
            return Err(format!(
                "the lint baseline grows against {base}: {}; remove the new debt, or set the label {GROWTH_LABEL} on the pull request and run the failed jobs again",
                growth.join("; ")
            ));
        }
    }
    Ok(measured.summary())
}

fn read(root: &Path, head: &Head) -> Result<Option<Debt>, String> {
    let present = source::files(root, head)?
        .into_iter()
        .any(|path| path == EXPECTATIONS_PATH);
    if !present {
        return Ok(None);
    }
    let files = source::read_files(root, head, &[EXPECTATIONS_PATH.to_owned()])?;
    let text = files
        .get(EXPECTATIONS_PATH)
        .map(String::as_str)
        .unwrap_or_default();
    Debt::parse(text).map(Some)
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

fn require_no_findings(root: &Path, wasm_packages: &[&str]) -> Result<(), String> {
    let version = Command::new("deslop-please")
        .arg("--version")
        .output()
        .map_err(|e| {
            format!(
                "could not run deslop-please: {e}; run cargo install deslop-please --locked --version {DESLOP_PLEASE_VERSION}"
            )
        })?;
    let version = String::from_utf8_lossy(&version.stdout);
    if !version
        .split_whitespace()
        .any(|word| word == DESLOP_PLEASE_VERSION)
    {
        return Err(format!(
            "deslop-please reports {:?}, the check needs {DESLOP_PLEASE_VERSION}; run cargo install deslop-please --locked --version {DESLOP_PLEASE_VERSION}",
            version.trim()
        ));
    }
    let text = findings(
        root,
        &["--target", DESLOP_PLEASE_TARGET, "--all-features"],
        None,
    )?;
    reject_findings(&text)?;
    report_wasm(root, wasm_packages)
}

fn report_wasm(root: &Path, packages: &[&str]) -> Result<(), String> {
    for &package in packages {
        let text = findings(root, &["--target", WASM_TARGET], Some(package))?;
        let found: Vec<&str> = lines(&text).collect();
        if !found.is_empty() {
            eprintln!(
                "deslop-please ({WASM_TARGET}) reports {} findings in {package}, not a failure: {}",
                found.len(),
                found.join("; ")
            );
        }
    }
    Ok(())
}

fn findings(root: &Path, flags: &[&str], package: Option<&str>) -> Result<String, String> {
    let output = std::env::temp_dir().join(format!("deslop-please-{}.allow", std::process::id()));
    let mut command = Command::new("deslop-please");
    command.args(["--lang", "rust"]).args(flags);
    if let Some(package) = package {
        command.arg(package);
    }
    let status = command
        .arg("--update-allow")
        .arg(&output)
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run deslop-please: {e}"))?;
    let text = fs::read_to_string(&output);
    let _ = fs::remove_file(&output);
    if !status.success() {
        return Err(format!("deslop-please failed: {status}"));
    }
    text.map_err(|e| format!("deslop-please wrote no findings: {e}"))
}

fn reject_findings(text: &str) -> Result<(), String> {
    let found: Vec<&str> = lines(text).collect();
    if found.is_empty() {
        return Ok(());
    }
    let listed: Vec<&str> = found.iter().take(LISTED).copied().collect();
    Err(format!(
        "deslop-please reports {} findings and none is allowed: {}",
        found.len(),
        listed.join("; ")
    ))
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
    fn any_finding_is_rejected_and_the_list_is_capped() {
        assert_eq!(reject_findings("# header\n\n"), Ok(()));
        let one = reject_findings("field-leak x::A::f\n").expect_err("one finding fails");
        assert!(one.contains("1 findings") && one.contains("field-leak x::A::f"));
        let many: String = (0..LISTED + 5)
            .map(|n| format!("long-file f{n}\n"))
            .collect();
        let capped = reject_findings(&many).expect_err("many findings fail");
        assert!(capped.contains(&format!("{} findings", LISTED + 5)));
        assert!(
            capped.contains(&format!("f{}", LISTED - 1))
                && !capped.contains(&format!("f{LISTED};"))
        );
    }
}
