use mcrs_minecraft_fixtures::workspace_root;
use serde::Deserialize;

pub fn read<T: for<'de> Deserialize<'de>>(protocol: i32, file: &str) -> T {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/{file}",
        workspace_root().display()
    );
    serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
}
