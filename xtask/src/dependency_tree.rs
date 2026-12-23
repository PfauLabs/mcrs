use crate::metadata::Workspace;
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
}
