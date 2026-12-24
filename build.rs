use std::path::Path;
use std::process::Command;

const SHORT_HASH_LENGTH: usize = 7;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}

fn untagged_commit(version: &str) -> Option<String> {
    let is_repository_root = git(&["rev-parse", "--show-prefix"])?.is_empty();
    if !is_repository_root {
        return None;
    }
    for name in ["logs/HEAD", "refs/tags"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name])
            && Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let release = format!("v{version}");
    let tags = git(&["tag", "--points-at", "HEAD"])?;
    if tags.lines().any(|tag| tag == release) {
        return None;
    }
    git(&["rev-parse", "HEAD"])
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let version = env!("CARGO_PKG_VERSION");
    let commit = match option_env!("MCRS_COMMIT_HASH") {
        Some(hash) => Some(hash.to_owned()),
        None => untagged_commit(version),
    };
    let build = commit
        .filter(|hash| !hash.is_empty())
        .map(|hash| format!("+{}", hash.get(..SHORT_HASH_LENGTH).unwrap_or(&hash)))
        .unwrap_or_default();
    println!("cargo:rustc-env=MCRS_SERVER_BRAND=PfauLabs/mcrs@{version}{build}");
}
