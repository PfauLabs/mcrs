use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAY_DEPEND_ON: [(&str, &[&str]); 9] = [
    ("base", &["base"]),
    ("wire", &["base", "wire"]),
    ("network", &["base", "wire", "network"]),
    ("data", &["base", "wire", "network", "data"]),
    ("rules", &["base", "wire", "network", "data", "rules"]),
    (
        "engine",
        &["base", "wire", "network", "data", "rules", "engine"],
    ),
    ("render", &["base", "wire", "data", "rules", "render"]),
    (
        "vanilla",
        &[
            "base", "wire", "network", "data", "rules", "engine", "vanilla",
        ],
    ),
    (
        "app",
        &[
            "base", "wire", "network", "data", "rules", "engine", "render", "vanilla", "app",
        ],
    ),
];

#[derive(Deserialize)]
struct Metadata {
    workspace_root: PathBuf,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<Kind>,
    path: Option<PathBuf>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Dev,
    Build,
}

fn layer<'a>(root: &Path, path: &'a Path) -> Option<&'a str> {
    let inside = path.strip_prefix(root.join("crates")).ok()?;
    inside.components().next()?.as_os_str().to_str()
}

#[test]
fn a_crate_depends_only_on_its_own_layer_and_the_layers_below() {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Metadata = serde_json::from_slice(&output.stdout).unwrap();
    let root = &metadata.workspace_root;

    let mut violations = Vec::new();
    for package in &metadata.packages {
        let Some(from) = layer(root, &package.manifest_path) else {
            continue;
        };
        let Some((_, allowed)) = MAY_DEPEND_ON.iter().find(|(layer, _)| *layer == from) else {
            violations.push(format!("{}: crates/{from} is not a layer", package.name));
            continue;
        };
        for dependency in &package.dependencies {
            let is_dev = dependency.kind == Some(Kind::Dev);
            if dependency.name == "anyhow" && dependency.kind.is_none() {
                violations.push(format!(
                    "{}: anyhow is only a dev-dependency; return an error type that a caller can match on",
                    package.name
                ));
            }
            let Some(path) = &dependency.path else {
                continue;
            };
            let permitted = match layer(root, path) {
                _ if dependency.kind == Some(Kind::Build) => true,
                Some(to) => allowed.contains(&to),
                None => is_dev,
            };
            if !permitted {
                violations.push(format!(
                    "{} ({from}) depends on {} ({})",
                    package.name,
                    dependency.name,
                    path.display()
                ));
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

struct Forbidden {
    package: &'static str,
    forbids: fn(&str) -> bool,
}

#[test]
fn a_headless_or_plugin_free_crate_links_none_of_its_forbidden_crates() {
    let rows = [
        Forbidden {
            package: "mcrs_minecraft_client_world",
            forbids: |name| {
                matches!(
                    name,
                    "bevy_render"
                        | "bevy_winit"
                        | "bevy_window"
                        | "bevy_pbr"
                        | "mcrs_minecraft_light_render"
                        | "mcrs_minecraft_mesh"
                ) || name.starts_with("mcrs_minecraft_render")
            },
        },
        Forbidden {
            package: "mcrs_minecraft_engine_server",
            forbids: |name| {
                let world_generation = name.starts_with("mcrs_minecraft_worldgen")
                    && name != "mcrs_minecraft_worldgen_key";
                let vanilla_plugin = name.starts_with("mcrs_minecraft_vanilla_");
                world_generation || vanilla_plugin || name == "mcrs_minecraft_light_engine"
            },
        },
    ];
    for Forbidden { package, forbids } in rows {
        let output = Command::new(env!("CARGO"))
            .args([
                "tree",
                "--offline",
                "--locked",
                "--config",
                "resolver.feature-unification=\"selected\"",
                "--package",
                package,
                "--edges",
                "normal",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let tree = String::from_utf8(output.stdout).unwrap();
        let found: Vec<&str> = tree
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|name| forbids(name))
            .collect();
        assert!(found.is_empty(), "{package} links {found:?}");
    }
}
