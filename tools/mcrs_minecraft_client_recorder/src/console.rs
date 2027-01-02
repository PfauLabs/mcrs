use std::fs;
use std::path::Path;

use anyhow::Context;
use mcrs_minecraft_dev_machine::JavaServer;

const LEVEL: &str = "world-recorder";

pub(crate) fn start_server(
    directory: &Path,
    port: u16,
    properties: &[String],
) -> anyhow::Result<JavaServer> {
    fs::write(directory.join("eula.txt"), "eula=true\n")?;
    let mut text = format!(
        "online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\nlevel-name={LEVEL}\n\
             level-type=minecraft\\:flat\ngenerate-structures=false\nspawn-protection=0\n\
             view-distance=6\nsimulation-distance=6\nenable-rcon=false\nenable-query=false\nwhite-list=false\n"
    );
    for property in properties {
        text.push_str(property);
        text.push('\n');
    }
    fs::write(directory.join("server.properties"), text)?;
    let level = directory.join(LEVEL);
    if level.exists() {
        fs::remove_dir_all(level)?;
    }
    JavaServer::start(Path::new("server.jar"), directory).context("could not start the server")
}
