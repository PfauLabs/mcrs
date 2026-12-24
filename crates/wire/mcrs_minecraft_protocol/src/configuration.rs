use crate::client_information::ClientInformation;
use crate::common::{
    ClientboundPayload, CookieResponse, CustomClickAction, KeepAlive, Pong, ResourcePack,
    ResourcePackPop, ResourcePackPush, ServerboundPayload,
};
use derive_more::From;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::{Decode, Encode};
use std::borrow::Cow;

#[derive(Clone, Debug, Encode, Decode)]
pub struct Entry<'a> {
    pub id: ResourceLocation<'a>,
    pub data: Option<Cow<'a, NbtTag>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct KnownPack<'a> {
    pub namespace: &'a str,
    pub id: &'a str,
    pub version: &'a str,
}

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
    pub entries: Vec<Entry<'a>>,
}

#[derive(Clone, PartialEq, Debug, Encode, Decode, From)]
pub struct ClientboundResourcePackPop(pub ResourcePackPop);

#[derive(Clone, PartialEq, Debug, Encode, Decode, From)]
pub struct ClientboundResourcePackPush(pub ResourcePackPush);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundShowDialog {
    pub dialog: NbtCompound,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundUpdateEnabledFeatures<'a> {
    pub features: Vec<ResourceLocation<'a>>,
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
pub struct ServerboundResourcePack(pub ResourcePack);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCustomClickAction<'a>(pub CustomClickAction<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundAcceptCodeOfConduct;
