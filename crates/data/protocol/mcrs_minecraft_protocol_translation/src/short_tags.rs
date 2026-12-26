use std::collections::HashSet;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{TagReference, tag_reference};
use mcrs_minecraft_protocol::frame::TransformFault;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol_translation_core::{
    Frame, KEPT_TAG_PROTOCOLS, KEPT_TAGS, TranslateError, decode_registry_data, put_raw, split_id,
};
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::known_packs::{PacketIds, put_packet};
use crate::transform::fault_of;

const WHOLE_REGISTRIES: [&str; 3] = [
    "minecraft:banner_pattern",
    "minecraft:damage_type",
    "minecraft:dialog",
];
const VANILLA: &str = "minecraft:";

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateTags {
    #[default]
    Full,
    Short {
        keep: Vec<ResourceLocationBuf>,
    },
}

pub(crate) struct ShortTags<'a> {
    ids: PacketIds,
    keep: &'a [ResourceLocationBuf],
    listed: HashSet<(&'static str, &'static str)>,
    referenced: HashSet<TagReference>,
}

impl<'a> ShortTags<'a> {
    pub(crate) fn new(update_tags: &'a UpdateTags, protocol: i32, ids: PacketIds) -> Option<Self> {
        let UpdateTags::Short { keep } = update_tags else {
            return None;
        };
        if !KEPT_TAG_PROTOCOLS.contains(&protocol) {
            return None;
        }
        Some(Self {
            ids,
            keep,
            listed: KEPT_TAGS
                .iter()
                .filter(|row| (row.first..=row.last).contains(&protocol))
                .map(|row| (row.registry, row.tag))
                .collect(),
            referenced: HashSet::new(),
        })
    }

    pub(crate) fn read(&mut self, records: &[u8]) -> Result<(), TransformFault> {
        for packet in record_packets(records) {
            let packet = packet?;
            self.read_packet(packet)
                .map_err(|error| fault_of(packet, error))?;
        }
        Ok(())
    }

    pub(crate) fn shorten(&mut self, records: Bytes) -> Result<Bytes, TransformFault> {
        self.read(&records)?;
        let mut out = Vec::with_capacity(records.len());
        let mut changed = false;
        for packet in record_packets(&records) {
            let packet = packet?;
            changed |= self
                .shorten_packet(packet, &mut out)
                .map_err(|error| fault_of(packet, error))?;
        }
        Ok(if changed { out.into() } else { records })
    }

    fn read_packet(&mut self, packet: &[u8]) -> Result<(), TranslateError> {
        let Frame { id, body } = split_id(packet)?;
        if id != self.ids.registry_data {
            return Ok(());
        }
        let ClientboundRegistryData { entries, .. } = decode_registry_data(body)?;
        for data in entries.iter().filter_map(|entry| entry.data.as_deref()) {
            self.walk("", data, None);
        }
        Ok(())
    }

    fn walk(&mut self, field: &str, tag: &NbtTag, kind: Option<&str>) {
        match tag {
            NbtTag::Compound(compound) => {
                let kind = match compound.get("type") {
                    Some(NbtTag::String(kind)) => Some(kind.as_str()),
                    _ => None,
                };
                for (field, tag) in &compound.child_tags {
                    self.walk(field, tag, kind);
                }
            }
            NbtTag::List(list) => {
                for tag in list {
                    self.walk(field, tag, kind);
                }
            }
            NbtTag::String(text) => {
                self.referenced.extend(tag_reference(field, text, kind));
            }
            _ => {}
        }
    }

    fn shorten_packet(&self, packet: &[u8], out: &mut Vec<u8>) -> Result<bool, TranslateError> {
        let Frame { id, body } = split_id(packet)?;
        if id != self.ids.update_tags {
            put_raw(out, packet)?;
            return Ok(false);
        }
        let mut tags: ClientboundUpdateTags = decode_whole(body)?;
        for registry in &mut tags.registries {
            let name = registry.registry.to_string();
            registry
                .tags
                .retain(|tag| self.keeps(&name, tag.name.to_string()));
        }
        tags.registries.retain(|registry| !registry.tags.is_empty());
        put_packet(out, id, &tags)?;
        Ok(true)
    }

    fn keeps(&self, registry: &str, tag: String) -> bool {
        if WHOLE_REGISTRIES.contains(&registry)
            || !tag.starts_with(VANILLA)
            || self.listed.contains(&(registry, tag.as_str()))
            || self.keep.iter().any(|kept| kept.as_str() == tag)
        {
            return true;
        }
        let Ok(tag) = ResourceLocationBuf::read(&tag) else {
            return true;
        };
        self.referenced.iter().any(|reference| {
            reference.tag == tag && reference.registry.is_none_or(|own| own == registry)
        })
    }
}
