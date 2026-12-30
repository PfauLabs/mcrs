use crate::AssetObject;
use crate::asset_object::{BEDROCK, BEDROCK_OBJECTS, INDEX_OBJECTS};
use mcrs_zip::Files;

pub(crate) const FONTS: &str = "minecraft/font/";
const BEDROCK_PACK: &str = include!(concat!(env!("OUT_DIR"), "/bedrock_pack.rs"));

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

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Index => "the pinned font and title files",
            Self::Bedrock => "the pinned Bedrock files",
        }
    }

    pub(crate) fn url(self, object: &AssetObject, objects: &str) -> String {
        match self {
            Self::Index => {
                let objects = objects.trim_end_matches('/');
                format!("{objects}/{}/{}", object.directory(), object.sha1)
            }
            Self::Bedrock => {
                let path = object.path.trim_start_matches(BEDROCK);
                format!("{BEDROCK_PACK}/{path}")
            }
        }
    }

    fn fails_together(self, path: &str) -> bool {
        match self {
            Self::Index => path.starts_with(FONTS),
            Self::Bedrock => true,
        }
    }

    #[cfg(target_family = "wasm")]
    pub(crate) fn on_web(self, path: &str) -> bool {
        match self {
            Self::Index => path.starts_with(FONTS),
            Self::Bedrock => true,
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
        group: PinnedGroup,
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
        if layer
            .failures
            .iter()
            .any(|failure| group.fails_together(failure.path))
        {
            layer.files.retain(|(path, _)| !group.fails_together(path));
        }
        layer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OBJECTS;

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
        let index: &[_] = &[&FONT_JSON, &FONT_ZIP, &FACE, &OVERLAY];
        let bedrock: &[_] = &[&ENTITY, &TEXTURE];
        for (group, objects, failed, kept) in [
            (
                PinnedGroup::Index,
                index,
                &FACE,
                &[FONT_JSON, FONT_ZIP, OVERLAY][..],
            ),
            (PinnedGroup::Index, index, &FONT_ZIP, &[FACE, OVERLAY][..]),
            (PinnedGroup::Bedrock, bedrock, &TEXTURE, &[][..]),
        ] {
            let layer = PinnedLayer::gather(
                group,
                objects.iter().map(|&object| {
                    let result = if object.path == failed.path {
                        Err("offline".to_owned())
                    } else {
                        Ok(Vec::new())
                    };
                    (object, result)
                }),
            );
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

    #[test]
    fn an_object_has_the_address_of_its_group() {
        let object = AssetObject {
            path: "minecraft/font/a.zip",
            sha1: "ccd5ac4767ce0a9c71d1dd62f2dc25449789b5dd",
            size: 3,
        };
        assert_eq!(
            PinnedGroup::Index.url(&object, OBJECTS),
            "https://resources.download.minecraft.net/cc/ccd5ac4767ce0a9c71d1dd62f2dc25449789b5dd"
        );
        assert_eq!(
            PinnedGroup::Index.url(&object, "https://studio.example/objects/"),
            "https://studio.example/objects/cc/ccd5ac4767ce0a9c71d1dd62f2dc25449789b5dd"
        );
        assert!(!object.holds(b"not the archive"));
        let bedrock = AssetObject {
            path: "bedrock/entity/a.json",
            ..object
        };
        assert_eq!(
            PinnedGroup::Bedrock.url(&bedrock, "https://studio.example/objects/"),
            format!("{BEDROCK_PACK}/entity/a.json")
        );
    }
}
