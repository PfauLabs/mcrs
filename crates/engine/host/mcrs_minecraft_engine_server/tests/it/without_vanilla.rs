use std::process::Command;

#[test]
fn the_engine_server_links_no_world_generation_or_light_crate() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--locked",
            "--config",
            "resolver.feature-unification=\"selected\"",
            "--package",
            env!("CARGO_PKG_NAME"),
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(std::path::Path::new("."))
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8(output.stdout).unwrap();
    let forbidden: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|&name| {
            let world_generation = name.starts_with("mcrs_minecraft_worldgen")
                && name != "mcrs_minecraft_worldgen_key";
            let vanilla_plugin = name.starts_with("mcrs_minecraft_vanilla_");
            world_generation || vanilla_plugin || name == "mcrs_minecraft_light_engine"
        })
        .collect();
    assert!(
        forbidden.is_empty(),
        "the engine server links {forbidden:?}"
    );
}
