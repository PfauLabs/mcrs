use mcrs_minecraft_protocol::uuid::Uuid;
use std::io;
use std::path::PathBuf;

pub fn temp_world_dir() -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "mcrs-player-{}-{}",
        std::process::id(),
        Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
