use crate::packets::common::{
    ClientInformation, ClientboundPayload, CookieResponse, CustomClickAction, KeepAlive, Pong,
    ResourcePack, ServerboundPayload,
};
use crate::resource_pack::KnownPack;
use derive_more::From;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ClientboundCustomPayload<'a>(pub ClientboundPayload<'a>);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundDisconnect {
    pub reason: mcrs_minecraft_text::Text,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundFinishConfiguration;

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundKeepAlive(pub KeepAlive);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundRegistryData<'a> {
    pub registry: ResourceLocation<'a>,
    pub entries: Vec<crate::registry::Entry<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundShowDialog {
    pub dialog: NbtCompound,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct TagGroup<'a> {
    pub name: ResourceLocation<'a>,
    pub entries: Vec<crate::VarInt>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct RegistryTags<'a> {
    pub registry: ResourceLocation<'a>,
    pub tags: Vec<TagGroup<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundUpdateTags<'a> {
    pub registries: Vec<RegistryTags<'a>>,
}

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundClientInformation<'a>(pub ClientInformation<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCookieResponse<'a>(CookieResponse<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCustomPayload<'a>(ServerboundPayload<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundFinishConfiguration;

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundKeepAlive(pub KeepAlive);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundPong(Pong);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundResourcePack(ResourcePack);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCustomClickAction<'a>(pub CustomClickAction<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundAcceptCodeOfConduct;
