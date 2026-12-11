use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::RawText;

pub fn server_text(raw: &RawText<'_>) -> Option<Text<Named>> {
    raw.to_text().ok()?.map(&ItemHoverMap).ok()
}
