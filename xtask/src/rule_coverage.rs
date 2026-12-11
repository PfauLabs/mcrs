use crate::scope::Head;
use crate::source::{self, Files};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const SPECIFICATIONS: &str = "docs/spec/";
const IDS_PER_LINE: usize = 8;
const MAXIMUM_SEGMENTS: usize = 4;
const MINIMUM_SEGMENTS: usize = 3;

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_segment(part: &[u8]) -> bool {
    (2..=6).contains(&part.len())
        && part.first().is_some_and(u8::is_ascii_uppercase)
        && part
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

fn is_number(part: &[u8]) -> bool {
    part.len() == 3 && part.iter().all(u8::is_ascii_digit)
}

fn rule_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut segments = 0;
    loop {
        let rest = bytes.get(end..)?;
        let length = rest
            .iter()
            .take_while(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            .count();
        let part = rest.get(..length)?;
        segments += 1;
        end += length;
        if segments >= MINIMUM_SEGMENTS && is_number(part) {
            return bytes
                .get(end)
                .is_none_or(|byte| !is_word(*byte))
                .then_some(end);
        }
        if segments >= MAXIMUM_SEGMENTS || !is_segment(part) {
            return None;
        }
        if bytes.get(end) != Some(&b'-') {
            return None;
        }
        end += 1;
    }
}

fn rule_ids(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let starts = bytes.get(at).is_some_and(u8::is_ascii_uppercase)
            && (at == 0 || bytes.get(at - 1).is_none_or(|byte| !is_word(*byte)));
        let end = if starts { rule_end(bytes, at) } else { None };
        match end.and_then(|end| text.get(at..end).map(|id| (id, end))) {
            Some((id, end)) => {
                found.push(id);
                at = end;
            }
            None => at += 1,
        }
    }
    found
}

fn leading_rule(text: &str) -> Option<(&str, &str)> {
    let end = rule_end(text.as_bytes(), 0)?;
    Some((text.get(..end)?, text.get(end..)?))
}

fn heading_rule(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if !(2..=6).contains(&hashes) {
        return None;
    }
    let rest = line.get(hashes..)?;
    let body = rest.trim_start();
    if body.len() == rest.len() {
        return None;
    }
    leading_rule(body).map(|(id, _)| id)
}

fn bold_rule(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let marked = line
        .strip_prefix('-')
        .or_else(|| line.strip_prefix('*'))
        .filter(|rest| rest.starts_with(char::is_whitespace));
    let body = marked.map_or(line, str::trim_start);
    let (id, rest) = leading_rule(body.strip_prefix("**")?)?;
    rest.starts_with("**").then_some(id)
}

fn table_rule(line: &str) -> Option<&str> {
    let cell = line.strip_prefix('|')?.trim_start();
    let cell = cell.strip_prefix('`').unwrap_or(cell);
    let (id, rest) = leading_rule(cell)?;
    let rest = rest.strip_prefix('`').unwrap_or(rest);
    rest.trim_start().starts_with('|').then_some(id)
}

fn defined_rules(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| {
            heading_rule(line)
                .or_else(|| bold_rule(line))
                .or_else(|| table_rule(line))
        })
        .map(str::to_owned)
        .collect()
}

fn is_specification(path: &str) -> bool {
    path.starts_with(SPECIFICATIONS) && path.ends_with(".md")
}

fn is_test_source(path: &str, text: &str) -> bool {
    if !path.ends_with(".rs") || path.starts_with("xtask/") {
        return false;
    }
    let file = source::file_name(path);
    path.contains("/tests/")
        || file == "tests.rs"
        || file.ends_with("_tests.rs")
        || file.ends_with("_test.rs")
        || text.contains("#[test]")
        || text.contains("#[cfg(test)]")
}

struct Specification {
    path: String,
    rules: BTreeSet<String>,
}

struct Report {
    specifications: Vec<Specification>,
    named: BTreeSet<String>,
    strays: BTreeMap<String, BTreeSet<String>>,
}

impl Report {
    fn build(files: &Files) -> Report {
        let mut specifications = Vec::new();
        let mut defined = BTreeSet::new();
        for (path, text) in files.iter().filter(|(path, _)| is_specification(path)) {
            let rules = defined_rules(text);
            defined.extend(rules.iter().cloned());
            specifications.push(Specification {
                path: path.clone(),
                rules,
            });
        }
        let mut named = BTreeSet::new();
        let mut strays: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (path, text) in files
            .iter()
            .filter(|(path, text)| is_test_source(path, text))
        {
            for id in rule_ids(text) {
                if defined.contains(id) {
                    named.insert(id.to_owned());
                } else {
                    strays
                        .entry(path.clone())
                        .or_default()
                        .insert(id.to_owned());
                }
            }
        }
        Report {
            specifications,
            named,
            strays,
        }
    }

    fn unnamed<'a>(&'a self, specification: &'a Specification) -> impl Iterator<Item = &'a str> {
        specification
            .rules
            .iter()
            .filter(|id| !self.named.contains(*id))
            .map(String::as_str)
    }

    fn rule_count(&self) -> usize {
        let every: BTreeSet<&String> = self
            .specifications
            .iter()
            .flat_map(|specification| specification.rules.iter())
            .collect();
        every.len()
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for specification in &self.specifications {
            let unnamed: Vec<&str> = self.unnamed(specification).collect();
            if unnamed.is_empty() {
                continue;
            }
            lines.push(format!(
                "rule-coverage: {}: {} of {} rules are named by no test",
                specification.path,
                unnamed.len(),
                specification.rules.len()
            ));
            for row in unnamed.chunks(IDS_PER_LINE) {
                lines.push(format!("  {}", row.join(" ")));
            }
        }
        for (path, ids) in &self.strays {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            lines.push(format!(
                "rule-coverage: {path}: names rules that no specification defines: {}",
                ids.join(" ")
            ));
        }
        lines
    }

    fn summary(&self) -> String {
        let stray: BTreeSet<&String> = self.strays.values().flatten().collect();
        format!(
            "{} specifications, {} rules, {} named by a test, {} named by a test and defined by no specification",
            self.specifications.len(),
            self.rule_count(),
            self.named.len(),
            stray.len()
        )
    }
}

pub fn check(repo: &Path, head: &Head) -> Result<String, String> {
    let paths: Vec<String> = source::files(repo, head)?
        .into_iter()
        .filter(|path| is_specification(path) || path.ends_with(".rs"))
        .collect();
    let files = source::read_files(repo, head, &paths)?;
    let report = Report::build(&files);
    for line in report.lines() {
        println!("{line}");
    }
    Ok(report.summary())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(rows: &[(&str, &str)]) -> Files {
        rows.iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    }

    #[test]
    fn a_rule_is_defined_by_a_heading_a_bold_line_or_a_table_row() {
        let rows = [
            ("### REG-FLD-001: item", Some("REG-FLD-001")),
            ("## PATH-NOD-010", Some("PATH-NOD-010")),
            ("# REG-FLD-001: one hash is the title", None),
            ("###REG-FLD-001 without a space", None),
            ("**AIT-CDN-001** (`design`)", Some("AIT-CDN-001")),
            ("  - **SWG-STA-004** at most one", Some("SWG-STA-004")),
            ("* **CMD-SWG-006**: spectators", Some("CMD-SWG-006")),
            ("| CTRL-SCR-002 | rows |", Some("CTRL-SCR-002")),
            ("| `CTRL-SCR-003` | subset |", Some("CTRL-SCR-003")),
            ("A line that cites REG-FLD-001 in the text", None),
            ("- **Rule:** AIT-CDN-001 and PHY-CMP-016", None),
            ("| the cell | REG-FLD-001 |", None),
            ("### ABC-1234-001: a segment of digits only", None),
        ];
        for (line, expected) in rows {
            let found = heading_rule(line)
                .or_else(|| bold_rule(line))
                .or_else(|| table_rule(line));
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn a_rule_id_has_two_or_three_segments_and_three_digits() {
        let rows = [
            ("REG-FLD-553", vec!["REG-FLD-553"]),
            (
                "see REG-FLD-553, PATH-NOD-001.",
                vec!["REG-FLD-553", "PATH-NOD-001"],
            ),
            ("CMD-SWG-006: swing", vec!["CMD-SWG-006"]),
            ("\"SWG-STA-002/005: both\"", vec!["SWG-STA-002"]),
            ("FOUR-PART-ID-001", vec!["FOUR-PART-ID-001"]),
            ("TOOLONGSEGMENT-FLD-001", Vec::new()),
            ("REG-FLD-5534", Vec::new()),
            ("REG-FLD-55", Vec::new()),
            ("xREG-FLD-553", Vec::new()),
            ("reg-fld-553", Vec::new()),
            ("REG-FLD-553_x", Vec::new()),
            ("A-FLD-553", Vec::new()),
        ];
        for (text, expected) in rows {
            assert_eq!(rule_ids(text), expected, "{text}");
        }
    }

    #[test]
    fn only_test_sources_count_as_naming_a_rule() {
        let rows = [
            ("crates/a/tests/it/main.rs", "", true),
            ("crates/a/src/swing_tests.rs", "", true),
            ("crates/a/src/tests.rs", "", true),
            ("crates/a/src/lib.rs", "#[cfg(test)] mod tests {}", true),
            ("crates/a/src/lib.rs", "#[test] fn a() {}", true),
            ("crates/a/src/lib.rs", "fn a() {}", false),
            ("crates/a/tests/data.json", "", false),
            ("xtask/src/rule_coverage.rs", "#[test] fn a() {}", false),
        ];
        for (path, text, expected) in rows {
            assert_eq!(is_test_source(path, text), expected, "{path} {text}");
        }
    }

    #[test]
    fn the_report_lists_the_rules_no_test_names_and_the_names_no_specification_defines() {
        let files = files(&[
            (
                "docs/spec/a.md",
                "### AAA-BBB-001: one\n### AAA-BBB-002: two\n**AAA-BBB-003** three\n",
            ),
            ("docs/spec/b.md", "| CCC-DDD-001 | row |\n"),
            (
                "docs/notes.md",
                "### NOT-SPE-001: outside the specifications\n",
            ),
            (
                "crates/a/tests/it/main.rs",
                "fn t() { check(\"AAA-BBB-002 case\"); check(\"AAA-BBB-009 gone\"); }",
            ),
            ("crates/a/src/lib.rs", "fn f() { \"AAA-BBB-001\"; }"),
        ]);
        let report = Report::build(&files);
        assert_eq!(
            report.lines(),
            [
                "rule-coverage: docs/spec/a.md: 2 of 3 rules are named by no test",
                "  AAA-BBB-001 AAA-BBB-003",
                "rule-coverage: docs/spec/b.md: 1 of 1 rules are named by no test",
                "  CCC-DDD-001",
                "rule-coverage: crates/a/tests/it/main.rs: names rules that no specification defines: AAA-BBB-009",
            ]
        );
        assert_eq!(
            report.summary(),
            "2 specifications, 4 rules, 1 named by a test, 1 named by a test and defined by no specification"
        );
    }

    #[test]
    fn a_covered_specification_is_not_listed() {
        let files = files(&[
            ("docs/spec/a.md", "### AAA-BBB-001: one\n"),
            (
                "crates/a/tests/it/main.rs",
                "const ROW: &str = \"AAA-BBB-001\";",
            ),
        ]);
        let report = Report::build(&files);
        assert_eq!(report.lines(), Vec::<String>::new());
    }

    #[test]
    fn long_lists_wrap_after_eight_ids() {
        let headings: String = (1..=10)
            .map(|number| format!("### AAA-BBB-{number:03}\n"))
            .collect();
        let report = Report::build(&files(&[("docs/spec/a.md", headings.as_str())]));
        let lines = report.lines();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines.get(2).map(String::as_str),
            Some("  AAA-BBB-009 AAA-BBB-010")
        );
    }
}
