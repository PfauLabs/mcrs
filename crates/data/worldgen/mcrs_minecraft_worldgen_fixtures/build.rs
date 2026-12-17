fn main() {
    println!("cargo:rerun-if-env-changed=MCRS_WORKSPACE_ROOT");
    if option_env!("MCRS_WORKSPACE_ROOT").is_none() {
        println!(
            "cargo:rustc-env=MCRS_WORKSPACE_ROOT={}/../../../..",
            env!("CARGO_MANIFEST_DIR")
        );
    }
}
