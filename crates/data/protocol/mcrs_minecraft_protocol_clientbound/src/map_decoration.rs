use mcrs_minecraft_map_decoration::map_decoration_type_keys::MapDecorationType;
use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_text::RawText;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct MapDecoration<'a> {
    pub kind: MapDecorationType,
    pub x: i8,
    pub y: i8,
    pub rotation: i8,
    pub name: Option<RawText<'a>>,
}
