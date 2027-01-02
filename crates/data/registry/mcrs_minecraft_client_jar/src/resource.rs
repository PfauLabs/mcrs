use crate::asset_object::BEDROCK;

const FOLDERS: [&str; 8] = [
    "equipment",
    "blockstates",
    "models",
    "textures",
    "items",
    "atlases",
    "font",
    "lang",
];

const NOT_ON_THE_WEB: [&str; 5] = [
    "textures/gui/",
    "textures/misc/",
    "textures/particle/",
    "textures/mob_effect/",
    "textures/map/",
];

#[must_use]
pub fn is_resource(path: &str) -> bool {
    let mut segments = path.split('/');
    let (Some(namespace), Some(folder), Some(_)) =
        (segments.next(), segments.next(), segments.next())
    else {
        return false;
    };
    !namespace.is_empty()
        && (path.starts_with(BEDROCK) || FOLDERS.contains(&folder))
        && !path.ends_with('/')
}

pub(crate) fn web_rule() -> String {
    format!("{}|{}", FOLDERS.join(","), NOT_ON_THE_WEB.join(","))
}

#[must_use]
pub(crate) fn is_web_resource(path: &str) -> bool {
    is_resource(path)
        && path
            .split_once('/')
            .is_some_and(|(_, rest)| !NOT_ON_THE_WEB.iter().any(|folder| rest.starts_with(folder)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_build_skips_only_the_folders_it_never_reads() {
        assert!(is_web_resource("minecraft/textures/block/stone.png"));
        assert!(is_web_resource("minecraft/textures/font/ascii.png"));
        assert!(is_web_resource("minecraft/lang/en_us.json"));
        assert!(is_web_resource("minecraft/items/stone.json"));
        assert!(is_web_resource("bedrock/entity/frog.entity.json"));
        assert!(!is_web_resource(
            "minecraft/textures/gui/title/minecraft.png"
        ));
        assert!(!is_web_resource("minecraft/textures/misc/vignette.png"));
        assert!(!is_web_resource("minecraft/shaders/core/gui.json"));
        assert!(is_resource("minecraft/textures/gui/title/minecraft.png"));
    }
}
