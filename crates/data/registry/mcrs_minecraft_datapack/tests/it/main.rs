#![cfg(test)]
mod root;
mod stack;
mod zip_pack;

use mcrs_minecraft_resource::ResourceLocationBuf;

pub const META: &str = r#"{"pack":{"description":"x","min_format":122,"max_format":122}}"#;

pub fn rl(text: &str) -> ResourceLocationBuf {
    ResourceLocationBuf::read(text).unwrap()
}
