use alloc::format;
use alloc::string::String;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

const TYPE: &str = "type";
const OBJECT: &str = "object";
const TEXT: &str = "text";
const SPRITE: &str = "sprite";
const PLAYER: &str = "player";
const NAME: &str = "name";
pub(crate) const OBJECT_KEYS: [&str; 3] = [OBJECT, SPRITE, PLAYER];
const OTHER_CONTENTS: [&str; 6] = [TEXT, "translate", "score", "selector", "keybind", "nbt"];
const OBJECT_FIELDS: [&str; 6] = [TYPE, OBJECT, SPRITE, "atlas", PLAYER, "hat"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObjectContent {
    Keep,
    Literal,
}

pub fn literal_object(text: &mut NbtCompound) -> bool {
    let has = |key: &str| text.child_tags.iter().any(|(name, _)| name == key);
    let object = match text.get_string(TYPE) {
        Some(kind) => kind == OBJECT,
        None => {
            OBJECT_KEYS.iter().any(|key| has(key)) && !OTHER_CONTENTS.iter().any(|key| has(key))
        }
    };
    if !object {
        return false;
    }
    let label = match (text.get_string(SPRITE), text.get(PLAYER)) {
        (Some(sprite), _) => String::from(sprite),
        (None, Some(NbtTag::String(name))) => name.clone(),
        (None, Some(NbtTag::Compound(profile))) => {
            String::from(profile.get_string(NAME).unwrap_or_default())
        }
        _ => String::new(),
    };
    text.child_tags
        .retain(|(name, _)| !OBJECT_FIELDS.contains(&name.as_str()));
    text.put_string(TEXT, format!("[{label}]"));
    true
}
