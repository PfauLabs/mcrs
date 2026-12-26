use mcrs_minecraft_datapack::{ReadError, entry_path};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::{HashMap, HashSet};

use mcrs_minecraft_registries::{
    Content, Coverage, Declaration, Diagnostics, Entry, EntryTable, Registries, RegistriesBuilder,
    RegistryInput, Source, TagFill,
};

pub type ReceivedTags = Vec<(ResourceLocationBuf, Vec<(ResourceLocationBuf, Vec<i32>)>)>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Received {
    pub registries: Vec<(
        ResourceLocationBuf,
        Vec<(ResourceLocationBuf, Option<NbtTag>)>,
    )>,
    pub tags: ReceivedTags,
}

impl Received {
    pub fn replace_tags(&mut self, update: ReceivedTags) {
        for (registry, tags) in update {
            match self.tags.iter_mut().find(|(held, _)| *held == registry) {
                Some((_, held)) => *held = tags,
                None => self.tags.push((registry, tags)),
            }
        }
    }

    pub fn replace_members(&mut self, mut update: ReceivedTags) {
        for (registry, tags) in &mut update {
            let Some((_, held)) = self.tags.iter().find(|(held, _)| held == registry) else {
                continue;
            };
            let left_out: Vec<_> = {
                let sent: HashSet<_> = tags.iter().map(|(name, _)| name).collect();
                held.iter()
                    .filter(|(name, _)| !sent.contains(name))
                    .map(|(name, _)| (name.clone(), Vec::new()))
                    .collect()
            };
            tags.extend(left_out);
        }
        self.replace_tags(update);
    }
}

type Sent<'a> = &'a [(ResourceLocationBuf, Option<NbtTag>)];

struct Receiver<'a, K> {
    sent: HashMap<&'a ResourceLocationBuf, Sent<'a>>,
    tags: &'a ReceivedTags,
    known: Option<K>,
}

impl<'a, K: Fn(&str) -> Result<Vec<u8>, ReadError>> RegistryInput<'a> for Receiver<'a, K> {
    const COVERAGE: Coverage = Coverage::Synced;

    fn entries(&mut self, declaration: &Declaration) -> Vec<Entry<'a>> {
        let key = declaration.key();
        let listed = match declaration.content() {
            Content::Fixed => None,
            Content::Names => self.sent.get(key),
            Content::Data => self.sent.get(key).filter(|_| declaration.synced()),
        };
        let entries = listed.copied().unwrap_or_default();
        let mut out = Vec::with_capacity(entries.len());
        for (name, data) in entries {
            let name = name.clone();
            out.push(match (data, &self.known) {
                (Some(data), _) => Entry::sourced(name, None, Source::Sent(data)),
                (None, Some(read)) => match read(&entry_path(key.path(), &name)) {
                    Ok(bytes) => Entry::sourced(name, None, Source::Known(bytes)),
                    Err(error) => Entry::absent(name, None, error.to_string()),
                },
                (None, None) => Entry::absent(
                    name,
                    None,
                    "the entry is sent without data and no known pack is negotiated",
                ),
            });
        }
        out
    }

    fn tags(&mut self, declaration: &Declaration, entries: EntryTable<'_>) -> TagFill {
        let sent = (self.tags.iter())
            .rfind(|(key, _)| key == declaration.key())
            .map(|(_, tags)| tags.as_slice())
            .unwrap_or_default();
        let tags = sent
            .iter()
            .map(|(name, members)| {
                let members = members
                    .iter()
                    .filter_map(|&member| u16::try_from(member).ok())
                    .filter(|&member| usize::from(member) < entries.count())
                    .collect();
                (name.clone(), members)
            })
            .collect();
        TagFill {
            tags,
            ..TagFill::default()
        }
    }
}

pub fn receive(
    builder: RegistriesBuilder,
    received: &Received,
    known: Option<impl Fn(&str) -> Result<Vec<u8>, ReadError>>,
) -> Result<(Registries, Diagnostics), Diagnostics> {
    let sent = (received.registries.iter())
        .map(|(key, entries)| (key, entries.as_slice()))
        .collect();
    builder.build(Receiver {
        sent,
        tags: &received.tags,
        known,
    })
}
