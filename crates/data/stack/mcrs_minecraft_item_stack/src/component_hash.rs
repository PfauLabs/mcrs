use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use serde::Serialize;

use crate::HashError;
use crate::HashScratch;
use crate::fault::Fault;
use crate::field_map::FieldMap;
use crate::node_hash::MapEntry;
use crate::node_hash::NodeHash;
use crate::node_serializer::hash_of;
use crate::saved_form::saved_form;
use crate::saved_key::REMOVAL_MARKER;
use crate::saved_sink::Field;
use crate::saved_sink::KeyedEntry;
use crate::saved_sink::Leaf;
use crate::saved_sink::MapKey;
use crate::saved_sink::SavedSink;
use crate::saved_sink::WireOnly;

pub(crate) fn component_hash(
    value: &Builtin,
    scratch: &mut HashScratch,
) -> Result<NodeHash, HashError> {
    saved_form(value, &HashSink { scratch }).map_err(Fault::into_hash)
}

fn identifier(location: ResourceLocation<'_>) -> NodeHash {
    NodeHash::string_of_parts(&[location.namespace(), ":", location.path()])
}

struct HashSink<'scratch> {
    scratch: &'scratch mut HashScratch,
}

impl SavedSink for HashSink<'_> {
    type Node = NodeHash;

    const WIRE_ONLY: WireOnly = WireOnly::Refuse;

    fn leaf(&self, leaf: Leaf) -> NodeHash {
        match leaf {
            Leaf::Int(value) => NodeHash::int(value),
        }
    }

    fn shaped<T: Serialize>(&mut self, value: &T) -> Option<NodeHash> {
        hash_of(value, &mut self.scratch.entries).ok()
    }

    fn tag(&mut self, tag: &NbtTag) -> Option<NodeHash> {
        hash_of(tag, &mut self.scratch.entries).ok()
    }

    fn fields(&self, fields: impl IntoIterator<Item = Field<NodeHash>>) -> NodeHash {
        let mut map = FieldMap::new();
        for field in fields {
            if let Some(value) = field.value {
                map.put(field.key, value);
            }
        }
        map.finish()
    }

    fn keyed_map<'a, T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut entry: impl FnMut(&mut Self, T) -> Result<KeyedEntry<'a, NodeHash>, Fault>,
    ) -> Result<NodeHash, Fault> {
        let start = self.scratch.entries.len();
        for item in items {
            let KeyedEntry { key, value } = match entry(self, item) {
                Ok(entry) => entry,
                Err(fault) => {
                    self.scratch.entries.truncate(start);
                    return Err(fault);
                }
            };
            let key = match key {
                MapKey::Name(name) => identifier(name),
                MapKey::Removal(name) => {
                    NodeHash::string_of_parts(&[REMOVAL_MARKER, name.namespace(), ":", name.path()])
                }
            };
            self.scratch.entries.push(MapEntry { key, value });
        }
        let hash = NodeHash::map(self.scratch.entries.get_mut(start..).unwrap_or_default());
        self.scratch.entries.truncate(start);
        Ok(hash)
    }
}
