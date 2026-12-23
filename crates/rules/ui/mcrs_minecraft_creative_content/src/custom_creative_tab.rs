use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct CustomCreativeTab {
    pub id: ResourceLocationBuf,
    pub title_key: String,
    pub icon: Option<NbtCompound>,
    pub needs_operator: bool,
    pub tab_list: Vec<NbtCompound>,
    pub search_list: Option<Vec<NbtCompound>>,
}
