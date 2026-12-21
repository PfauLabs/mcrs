use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_protocol_translation_core::{Domain, Frame, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};

use crate::dispatch::{Ctx, Handled};
use crate::stack::record_holders;
use crate::tag_join::TagJoin;

pub struct AddedTag {
    pub registry: &'static str,
    pub name: ResourceLocation<'static>,
    pub sources: &'static [&'static str],
}

pub struct RegistryEntry<'a> {
    pub registry: &'a str,
    pub index: usize,
    pub id: &'a ResourceLocation<'a>,
    pub tag: &'a mut NbtTag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Translated,
    SourceOnly,
}

enum TagRemap {
    Keep,
    Drop,
    Join(TagJoin),
}

pub fn decode_registry_data(body: &[u8]) -> Result<ClientboundRegistryData<'_>, TranslateError> {
    let mut input = body;
    let packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut input))
        .map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    Ok(packet)
}

pub fn decode_tags(body: &[u8]) -> Result<ClientboundUpdateTags<'_>, TranslateError> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    Ok(packet)
}

pub fn insert_packet<S>(
    c: &mut Ctx<'_, S>,
    target: i32,
    packet: &impl Encode,
) -> Result<(), TranslateError> {
    c.out.edit(&mut c.session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, packet)
    })
}

pub fn no_before<S>(
    _: &mut Ctx<'_, S>,
    _: &ClientboundRegistryData<'_>,
) -> Result<(), TranslateError> {
    Ok(())
}

pub fn no_claim<'b, S>(
    _: &mut Ctx<'_, S>,
    _: &RegistryTags<'b>,
) -> Result<Option<RegistryTags<'b>>, TranslateError> {
    Ok(None)
}

fn source_only(hop: &HopContext, name: &str) -> bool {
    hop.newer.has_data_registry(name) && !hop.older.has_data_registry(name)
}

pub fn translate_registry<S>(
    c: &mut Ctx<'_, S>,
    packet: &mut ClientboundRegistryData<'_>,
    before: impl FnOnce(&mut Ctx<'_, S>, &ClientboundRegistryData<'_>) -> Result<(), TranslateError>,
    mut entry: impl FnMut(&mut Ctx<'_, S>, RegistryEntry<'_>) -> Result<(), TranslateError>,
) -> Result<Outcome, TranslateError> {
    before(c, packet)?;
    let registry = packet.registry.to_string();
    if source_only(c.hop, &registry) {
        c.session.count_pruned(1);
        return Ok(Outcome::SourceOnly);
    }
    c.session.note_synced_registry(c.hop.older, &registry);
    record_holders(c.session, c.hop, &registry, &packet.entries);
    for (index, item) in packet.entries.iter_mut().enumerate() {
        let data = item.data.as_mut().ok_or(TranslateError::Unsupported)?;
        let current = RegistryEntry {
            registry: &registry,
            index,
            id: &item.id,
            tag: data.to_mut(),
        };
        entry(c, current)?;
    }
    Ok(Outcome::Translated)
}

pub fn registry_data<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    before: impl FnOnce(&mut Ctx<'_, S>, &ClientboundRegistryData<'_>) -> Result<(), TranslateError>,
    entry: impl FnMut(&mut Ctx<'_, S>, RegistryEntry<'_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let mut packet = decode_registry_data(frame.body)?;
    if translate_registry(c, &mut packet, before, entry)? == Outcome::Translated {
        let target = c.target()?;
        insert_packet(c, target, &packet)?;
    }
    Ok(Handled::Done)
}

fn tag_remap(hop: &HopContext, name: &str) -> Result<TagRemap, TranslateError> {
    if source_only(hop, name) {
        return Ok(TagRemap::Drop);
    }
    let Some(registry) = Registry::named(name) else {
        return Ok(TagRemap::Keep);
    };
    let domain = Domain::Registry(registry);
    Ok(match TagJoin::new(hop.newer, hop.older, domain)? {
        Some(join) => TagRemap::Join(join),
        None if hop.newer.domain_len(domain).is_none() => TagRemap::Keep,
        None => TagRemap::Drop,
    })
}

pub fn tags<'b, S>(
    c: &mut Ctx<'_, S>,
    packet: ClientboundUpdateTags<'b>,
    added: &[AddedTag],
    claim: impl FnMut(
        &mut Ctx<'_, S>,
        &RegistryTags<'b>,
    ) -> Result<Option<RegistryTags<'b>>, TranslateError>,
) -> Result<Handled, TranslateError> {
    let packet = map_tags(c, packet, added, claim)?;
    let target = c.target()?;
    insert_packet(c, target, &packet)?;
    Ok(Handled::Done)
}

pub fn update_tags<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    added: &[AddedTag],
) -> Result<Handled, TranslateError> {
    tags(c, decode_tags(frame.body)?, added, no_claim)
}

pub fn map_tags<'b, S>(
    c: &mut Ctx<'_, S>,
    packet: ClientboundUpdateTags<'b>,
    added: &[AddedTag],
    mut claim: impl FnMut(
        &mut Ctx<'_, S>,
        &RegistryTags<'b>,
    ) -> Result<Option<RegistryTags<'b>>, TranslateError>,
) -> Result<ClientboundUpdateTags<'b>, TranslateError> {
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for mut group in packet.registries {
        if let Some(claimed) = claim(c, &group)? {
            registries.push(claimed);
            continue;
        }
        let name = group.registry.to_string();
        match tag_remap(c.hop, &name)? {
            TagRemap::Keep => {}
            TagRemap::Drop => {
                c.session.count_pruned(1);
                continue;
            }
            TagRemap::Join(join) => {
                for tag in &mut group.tags {
                    tag.entries = join.entries(c.session, &tag.entries, &mut seen)?;
                }
            }
        }
        for row in added.iter().filter(|row| row.registry == name) {
            if group.tags.iter().any(|tag| tag.name == row.name) {
                continue;
            }
            let mut sources = row
                .sources
                .iter()
                .map(|source| group.tags.iter().find(|tag| tag.name == *source));
            let Some(Some(first)) = sources.next() else {
                continue;
            };
            let Some(rest) = sources.collect::<Option<Vec<&TagGroup<'_>>>>() else {
                continue;
            };
            let entries = first
                .entries
                .iter()
                .filter(|entry| rest.iter().all(|tag| tag.entries.contains(entry)))
                .copied()
                .collect();
            group.tags.push(TagGroup {
                name: row.name,
                entries,
            });
        }
        registries.push(group);
    }
    Ok(ClientboundUpdateTags { registries })
}
