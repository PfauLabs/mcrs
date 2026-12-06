use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Debug, PartialEq)]
pub struct OpaqueComponent {
    pub type_id: u16,
    pub value: NbtTag,
}
