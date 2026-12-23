use serde::{Deserialize, Serialize};

use crate::sha1_hex;

pub const OBJECTS: &str = "https://resources.download.minecraft.net";
pub(crate) const BEDROCK: &str = "bedrock/";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetObject<'a> {
    pub path: &'a str,
    pub sha1: &'a str,
    pub size: u64,
}

pub const INDEX_OBJECTS: &[AssetObject<'static>] =
    &include!(concat!(env!("OUT_DIR"), "/index_objects.rs"));

pub(crate) const BEDROCK_OBJECTS: &[AssetObject<'static>] =
    &include!(concat!(env!("OUT_DIR"), "/bedrock_objects.rs"));

impl AssetObject<'_> {
    pub fn directory(&self) -> &str {
        self.sha1.get(..2).unwrap_or_default()
    }

    pub fn holds(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && sha1_hex(bytes) == self.sha1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_objects_are_fonts_and_the_title_background() {
        assert!(
            INDEX_OBJECTS
                .iter()
                .any(|object| object.path.starts_with("minecraft/font/"))
        );
        let background = "minecraft/textures/gui/title/background/";
        for name in [
            "panorama_0.png",
            "panorama_1.png",
            "panorama_2.png",
            "panorama_3.png",
            "panorama_4.png",
            "panorama_5.png",
            "panorama_overlay.png",
        ] {
            let path = format!("{background}{name}");
            assert!(
                INDEX_OBJECTS.iter().any(|object| object.path == path),
                "{path}"
            );
        }
        for object in INDEX_OBJECTS {
            assert!(
                object.path.starts_with("minecraft/font/") || object.path.starts_with(background),
                "{object:?}"
            );
            assert_eq!(object.sha1.len(), 40, "{object:?}");
        }
    }
}
