#![expect(
    clippy::disallowed_methods,
    reason = "a build script reads the variables cargo sets for it"
)]

fn main() {
    println!("cargo:rerun-if-env-changed=MCRS_WORKSPACE_ROOT");
    if std::env::var_os("MCRS_WORKSPACE_ROOT").is_none() {
        println!(
            "cargo:rustc-env=MCRS_WORKSPACE_ROOT={}/../../../..",
            env!("CARGO_MANIFEST_DIR")
        );
    }
}
