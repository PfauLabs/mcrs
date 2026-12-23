use crate::asset_object::{BEDROCK, BEDROCK_OBJECTS, INDEX_OBJECTS};
use crate::{AssetObject, Files};

pub(crate) const FONTS: &str = "minecraft/font/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedGroup {
    Index,
    Bedrock,
}

impl PinnedGroup {
    pub const ALL: [Self; 2] = [Self::Index, Self::Bedrock];

    pub(crate) fn objects(self) -> &'static [AssetObject<'static>] {
        match self {
            Self::Index => INDEX_OBJECTS,
            Self::Bedrock => BEDROCK_OBJECTS,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PinnedLayer {
    pub files: Files,
    pub failures: Vec<ObjectFailure>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectFailure {
    pub path: &'static str,
    pub reason: String,
}

impl PinnedLayer {
    pub(crate) fn gather(
        results: impl IntoIterator<Item = (&'static AssetObject<'static>, Result<Vec<u8>, String>)>,
    ) -> Self {
        let mut layer = Self::default();
        for (object, result) in results {
            match result {
                Ok(bytes) => layer.files.push((object.path.to_owned(), bytes)),
                Err(reason) => layer.failures.push(ObjectFailure {
                    path: object.path,
                    reason,
                }),
            }
        }
        for group in [FONTS, BEDROCK] {
            if layer
                .failures
                .iter()
                .any(|failure| failure.path.starts_with(group))
            {
                layer.files.retain(|(path, _)| !path.starts_with(group));
            }
        }
        layer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT_JSON: AssetObject<'static> = AssetObject {
        path: "minecraft/font/include/unifont.json",
        sha1: "",
        size: 0,
    };
    const FONT_ZIP: AssetObject<'static> = AssetObject {
        path: "minecraft/font/unifont.zip",
        sha1: "",
        size: 0,
    };
    const FACE: AssetObject<'static> = AssetObject {
        path: "minecraft/textures/gui/title/background/panorama_0.png",
        sha1: "",
        size: 0,
    };
    const ENTITY: AssetObject<'static> = AssetObject {
        path: "bedrock/entity/a.json",
        sha1: "",
        size: 0,
    };
    const TEXTURE: AssetObject<'static> = AssetObject {
        path: "bedrock/textures/a.png",
        sha1: "",
        size: 0,
    };
    const OVERLAY: AssetObject<'static> = AssetObject {
        path: "minecraft/textures/gui/title/background/panorama_overlay.png",
        sha1: "",
        size: 0,
    };

    #[test]
    fn a_failed_object_costs_its_group_or_only_itself() {
        let all = [&FONT_JSON, &FONT_ZIP, &FACE, &OVERLAY, &ENTITY, &TEXTURE];
        for (failed, kept) in [
            (&FACE, &[FONT_JSON, FONT_ZIP, OVERLAY, ENTITY, TEXTURE][..]),
            (&FONT_ZIP, &[FACE, OVERLAY, ENTITY, TEXTURE][..]),
            (&TEXTURE, &[FONT_JSON, FONT_ZIP, FACE, OVERLAY][..]),
        ] {
            let layer = PinnedLayer::gather(all.map(|object| {
                let result = if object.path == failed.path {
                    Err("offline".to_owned())
                } else {
                    Ok(Vec::new())
                };
                (object, result)
            }));
            let paths: Vec<&str> = layer.files.iter().map(|(path, _)| path.as_str()).collect();
            let kept: Vec<&str> = kept.iter().map(|object| object.path).collect();
            assert_eq!(paths, kept);
            assert_eq!(
                layer.failures,
                [ObjectFailure {
                    path: failed.path,
                    reason: "offline".to_owned()
                }]
            );
        }
    }
}
