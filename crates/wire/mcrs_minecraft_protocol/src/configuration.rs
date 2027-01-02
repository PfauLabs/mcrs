use crate::client_information::ClientInformation;
use crate::common::{
    ClientboundPayload, CookieRequest, CookieResponse, CustomClickAction, KeepAlive,
    MAX_COOKIE_PAYLOAD, Ping, Pong, ResourcePack, ServerboundPayload,
};
use derive_more::From;
use mcrs_minecraft_nbt::{Compound, Tag};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::{Bounded, Decode, Encode};
use std::borrow::Cow;
use uuid::Uuid;

#[derive(Clone, Debug, Encode, Decode)]
pub struct Entry<'a> {
    pub id: ResourceLocation<'a>,
    pub data: Option<Cow<'a, Tag>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct KnownPack<'a> {
    pub namespace: &'a str,
    pub id: &'a str,
    pub version: &'a str,
}

impl<'a> KnownPack<'a> {
    #[must_use]
    pub const fn core(version: &'a str) -> Self {
        Self {
            namespace: "minecraft",
            id: "core",
            version,
        }
    }
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundCodeOfConduct<'a> {
    pub text: &'a str,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundCookieRequest<'a>(pub CookieRequest<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ClientboundCustomPayload<'a>(pub ClientboundPayload<'a>);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundDisconnect<'a> {
    pub reason: RawText<'a>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundFinishConfiguration;

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundKeepAlive(pub KeepAlive);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundPing(pub Ping);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundRegistryData<'a> {
    pub registry: ResourceLocation<'a>,
    pub entries: Vec<Entry<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundResourcePackPush<'a> {
    pub id: Uuid,
    pub url: &'a str,
    pub hash: Bounded<&'a str, 40>,
    pub required: bool,
    pub prompt: Option<RawText<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundShowDialog {
    pub dialog: Compound,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundStoreCookie<'a> {
    pub key: ResourceLocation<'a>,
    pub payload: Bounded<&'a [u8], MAX_COOKIE_PAYLOAD>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundUpdateEnabledFeatures<'a> {
    pub features: Vec<ResourceLocation<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct TagGroup<'a> {
    pub name: ResourceLocation<'a>,
    pub entries: Vec<mcrs_minecraft_wire::VarInt>,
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
pub struct ServerboundCookieResponse<'a>(pub CookieResponse<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCustomPayload<'a>(ServerboundPayload<'a>);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundFinishConfiguration;

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundKeepAlive(pub KeepAlive);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundPong(pub Pong);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundResourcePack(pub ResourcePack);

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundSelectKnownPacks<'a> {
    pub known_packs: Vec<KnownPack<'a>>,
}

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundCustomClickAction<'a>(pub CustomClickAction<'a>);

impl ServerboundCustomClickAction<'_> {
    pub(crate) fn charge_held_nbt(
        &self,
        budget: &mut crate::nbt::Budget,
    ) -> mcrs_minecraft_wire::Result<()> {
        if let Some(payload) = self.0.payload {
            payload.tag().charge(budget)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Encode, Decode, From)]
pub struct ServerboundAcceptCodeOfConduct;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TagReference {
    pub registry: Option<&'static str>,
    pub tag: ResourceLocationBuf,
}

#[must_use]
pub fn tag_reference(field: &str, text: &str, block_kind: Option<&str>) -> Option<TagReference> {
    let (registry, tag) = match text.strip_prefix('#') {
        Some(tag) => (registry_of_field(field), tag),
        None if field == "tag" => {
            let matches = matches!(
                block_kind,
                Some("minecraft:matching_block_tag" | "matching_block_tag")
            );
            (matches.then_some("minecraft:block"), text)
        }
        None => return None,
    };
    Some(TagReference {
        registry,
        tag: ResourceLocationBuf::read(tag).ok()?,
    })
}

fn registry_of_field(field: &str) -> Option<&'static str> {
    Some(match field {
        "blocks" | "immune_blocks" | "infiniburn" => "minecraft:block",
        "items" | "primary_items" | "supported_items" => "minecraft:item",
        "allowed_entities" | "minecraft:entity_type" | "type" => "minecraft:entity_type",
        "biomes" => "minecraft:worldgen/biome",
        "exclusive_set" => "minecraft:enchantment",
        "dialogs" => "minecraft:dialog",
        "timelines" => "minecraft:timeline",
        _ => return None,
    })
}
