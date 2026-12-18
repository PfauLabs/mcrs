use crate::metadata::Workspace;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

fn standalone(root: &Path, package: &str) -> Result<String, String> {
    let output = Command::new("cargo")
        .args([
            "tree",
            "--locked",
            "--config",
            "resolver.feature-unification=\"selected\"",
            "--package",
            package,
            "--edges",
            "normal",
            "--prefix",
            "depth",
            "--format",
            "{p}",
            "--color",
            "never",
            "--target",
            "all",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cargo tree for {package}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree for {package}: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

fn is_forbidden(patterns: &[String], name: &str) -> bool {
    let excluded = patterns
        .iter()
        .filter_map(|pattern| pattern.strip_prefix('!'))
        .any(|pattern| matches(pattern, name));
    !excluded
        && patterns
            .iter()
            .filter(|pattern| !pattern.starts_with('!'))
            .any(|pattern| matches(pattern, name))
}

fn forbidden_path(forbidden: &[String], tree: &str) -> Result<Option<String>, String> {
    let mut path = Vec::new();
    for line in tree.lines().filter(|line| !line.is_empty()) {
        let depth_end = line
            .find(|character: char| !character.is_ascii_digit())
            .ok_or_else(|| format!("invalid dependency tree line: {line}"))?;
        let depth: usize = line[..depth_end]
            .parse()
            .map_err(|error| format!("invalid dependency depth: {error}"))?;
        let name = line[depth_end..]
            .split_whitespace()
            .next()
            .ok_or_else(|| format!("missing dependency name: {line}"))?;
        if depth > path.len() {
            return Err(format!("missing dependency parent: {line}"));
        }
        path.truncate(depth);
        path.push(name);
        if depth > 0 && is_forbidden(forbidden, name) {
            return Ok(Some(path.join(" -> ")));
        }
    }
    if path.is_empty() {
        return Err("cargo returned an empty dependency tree".to_owned());
    }
    Ok(None)
}

pub fn check_examples(root: &Path) -> Result<String, String> {
    let workspace = Workspace::load(root)?;
    let policy_path = root.join("examples/dependencies.json");
    let policy: BTreeMap<String, Vec<String>> = serde_json::from_slice(
        &fs::read(&policy_path).map_err(|error| format!("{}: {error}", policy_path.display()))?,
    )
    .map_err(|error| format!("{}: {error}", policy_path.display()))?;
    let examples: Vec<_> = workspace
        .packages
        .iter()
        .filter(|package| package.dir.replace('\\', "/").starts_with("examples/"))
        .collect();
    for name in policy.keys() {
        if !examples.iter().any(|package| &package.name == name) {
            return Err(format!("dependency policy names missing example {name}"));
        }
    }
    for package in &examples {
        let forbidden = policy.get(&package.name).ok_or_else(|| {
            format!(
                "example {} needs an entry in examples/dependencies.json",
                package.name
            )
        })?;
        let tree = standalone(root, &package.name)?;
        if let Some(path) = forbidden_path(forbidden, &tree)
            .map_err(|error| format!("example {}: {error}", package.name))?
        {
            return Err(format!(
                "example {} has a forbidden dependency: {path}",
                package.name
            ));
        }
    }
    Ok(format!(
        "{} example dependency policies checked",
        examples.len()
    ))
}

const TABLE: &str = "crates/profiles.json";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Profile {
    Proxy,
    TranslatingProxy,
    Bot,
    MinigameServer,
    OnlineWorldMap,
    ModelAndStructureViewer,
    KernelCaller,
    AntiCheat,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    profile: Profile,
    #[serde(rename = "crate")]
    root: String,
    refuses: Vec<String>,
}

pub fn check_profiles(root: &Path) -> Result<String, String> {
    let path = root.join(TABLE);
    let rows: Vec<Row> = serde_json::from_slice(
        &fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?,
    )
    .map_err(|error| {
        format!(
            "{}: {error}; use a profile of the closed table",
            path.display()
        )
    })?;
    check_rows(&rows, |package| standalone(root, package))
}

fn check_rows(
    rows: &[Row],
    tree_of: impl Fn(&str) -> Result<String, String>,
) -> Result<String, String> {
    let mut refused = Vec::new();
    for row in rows {
        let tree = tree_of(&row.root)?;
        let path = forbidden_path(&row.refuses, &tree)
            .map_err(|error| format!("{}: {error}", row.root))?;
        if let Some(path) = path {
            refused.push(format!("{:?} {}: {path}", row.profile, row.root));
        }
    }
    if refused.is_empty() {
        Ok(format!("{} profile rows checked", rows.len()))
    } else {
        Err(format!(
            "the stand-alone tree of a profile crate holds a dependency that its profile refuses ({}); move the code that needs it out of the crate, or remove the dependency",
            refused.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_branch_that_reaches_a_forbidden_dependency() {
        let forbidden = vec!["bevy*".to_owned(), "!bevy_keep".to_owned()];
        for (tree, expected) in [
            (
                "0ping v0.1.0\n1network v0.1.0\n2bevy_ecs v0.1.0\n",
                Some("ping -> network -> bevy_ecs"),
            ),
            (
                "0ping v0.1.0\n1allowed v0.1.0\n2leaf v0.1.0\n1bevy v0.1.0\n",
                Some("ping -> bevy"),
            ),
            ("0ping v0.1.0\n1network v0.1.0\n2tokio v0.1.0\n", None),
            ("0ping v0.1.0\n1bevy_keep v0.1.0\n", None),
            (
                "0ping v0.1.0\n1network v0.1.0\n2tokio v0.1.0\n1tokio v0.1.0 (*)\n1bevy v0.1.0\n",
                Some("ping -> bevy"),
            ),
        ] {
            assert_eq!(
                forbidden_path(&forbidden, tree),
                Ok(expected.map(str::to_owned)),
                "the diagnostic must show the dependency path of {tree:?}"
            );
        }
    }

    #[test]
    fn workspace_examples_obey_dependency_policies() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        check_examples(root).unwrap();
    }

    #[test]
    fn a_refused_dependency_in_the_tree_of_a_row_is_reported_with_its_path() {
        let rows: Vec<Row> = serde_json::from_str(
            r#"[
                {"profile": "proxy", "crate": "edge", "refuses": ["bevy*", "game"]},
                {"profile": "kernel-caller", "crate": "kernel", "refuses": ["tokio"]}
            ]"#,
        )
        .unwrap();
        let trees = |package: &str| {
            Ok(match package {
                "edge" => "0edge v0.1.0\n1codec v0.1.0\n2game v0.1.0\n",
                _ => "0kernel v0.1.0\n1bevy_ecs v0.1.0\n",
            }
            .to_owned())
        };
        let error = check_rows(&rows, trees).unwrap_err();
        assert!(
            error.contains("Proxy edge: edge -> codec -> game"),
            "the row and the path to the refused crate must be named: {error}"
        );
        assert!(
            !error.contains("kernel"),
            "a row that refuses only tokio must accept bevy_ecs: {error}"
        );
    }
}

#[cfg(test)]
#[test]
fn resolves_normal_dependencies_without_test_features() {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    let root = std::env::temp_dir().join(format!(
        "mcrs-example-dependencies-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    {
        let root = &fixture.0;
        fs::create_dir_all(root.join("examples/probe/src")).unwrap();
        fs::create_dir_all(root.join("bridge/src")).unwrap();
        fs::create_dir_all(root.join("forbidden/src")).unwrap();
        fs::create_dir_all(root.join(".cargo")).unwrap();
        fs::write(
            root.join(".cargo/config.toml"),
            "[unstable]\nfeature-unification = true\n",
        )
        .unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = [\"examples/probe\", \"bridge\", \"forbidden\"]\nresolver = \"2\"\n").unwrap();
        fs::write(root.join("bridge/Cargo.toml"), "[package]\nname = \"bridge\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nforbidden = { path = \"../forbidden\", optional = true }\n").unwrap();
        fs::write(
            root.join("forbidden/Cargo.toml"),
            "[package]\nname = \"forbidden\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        for path in [
            "examples/probe/src/main.rs",
            "bridge/src/lib.rs",
            "forbidden/src/lib.rs",
        ] {
            fs::write(root.join(path), "fn main() {}\n").unwrap();
        }
        fs::write(
            root.join("examples/dependencies.json"),
            "{\"probe\":[\"forbidden\"]}",
        )
        .unwrap();
    }
    for (dependencies, expected) in [
        (
            "[dependencies]\nbridge = { path = \"../../bridge\" }\n[dev-dependencies]\nbridge = { path = \"../../bridge\", features = [\"forbidden\"] }\n",
            None,
        ),
        (
            "[dependencies]\nbridge = { path = \"../../bridge\", features = [\"forbidden\"] }\n",
            Some("probe -> bridge -> forbidden"),
        ),
        (
            "[dependencies]\nalias = { package = \"forbidden\", path = \"../../forbidden\" }\n",
            Some("probe -> forbidden"),
        ),
    ] {
        let manifest = format!(
            "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{dependencies}"
        );
        fs::write(fixture.0.join("examples/probe/Cargo.toml"), manifest).unwrap();
        let status = Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(&fixture.0)
            .status()
            .unwrap();
        assert!(
            status.success(),
            "the local fixture must resolve without a registry"
        );
        let result = check_examples(&fixture.0);
        match expected {
            Some(path) => assert!(
                result.unwrap_err().contains(path),
                "the forbidden dependency must include its path"
            ),
            None => assert!(
                result.is_ok(),
                "development features must not leak into the executable: {result:?}"
            ),
        }
    }
    let path = fixture.0.clone();
    drop(fixture);
    assert!(
        !path.exists(),
        "the fixture must remove its temporary workspace"
    );
}
