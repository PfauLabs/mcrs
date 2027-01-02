use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::VarInt;

#[derive(Clone, Debug)]
pub struct TypedSuggestions {
    pub id: VarInt,
    pub start: VarInt,
    pub length: VarInt,
    pub suggestions: Vec<TypedSuggestion>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypedSuggestion {
    pub text: String,
    pub tooltip: Option<Text>,
}
