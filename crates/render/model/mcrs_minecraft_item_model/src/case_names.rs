use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registry_catalog::Names;
use mcrs_minecraft_registry_catalog::STATIC_REGISTRIES;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Default)]
pub(crate) struct CaseNames {
    interned: Vec<ResourceLocationBuf>,
}

impl CaseNames {
    pub(crate) fn of<'a>(saved: impl IntoIterator<Item = &'a NbtTag>) -> Self {
        let mut interned = Vec::new();
        for tag in saved {
            collect(tag, &mut interned);
        }
        interned.sort();
        interned.dedup();
        Self { interned }
    }

    fn interned_id(&self, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .interned
            .binary_search_by(|candidate| candidate.as_location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }
}

fn collect(tag: &NbtTag, names: &mut Vec<ResourceLocationBuf>) {
    match tag {
        NbtTag::String(text) => {
            let text = text.strip_prefix('#').unwrap_or(text);
            names.extend(ResourceLocationBuf::read(text));
        }
        NbtTag::List(items) => {
            for item in items {
                collect(item, names);
            }
        }
        NbtTag::Compound(compound) => {
            for (key, value) in &compound.child_tags {
                names.extend(ResourceLocationBuf::read(key));
                collect(value, names);
            }
        }
        _ => {}
    }
}

fn listed(table: NameTable) -> Option<&'static [ResourceLocation<'static>]> {
    STATIC_REGISTRIES
        .iter()
        .find_map(|&(key, names)| match names {
            Names::Listed(listed) if key == table.registry() => Some(listed),
            Names::Listed(_) | Names::Reported => None,
        })
}

impl NameLookup for CaseNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        match listed(table) {
            Some(names) => {
                let index = names.iter().position(|candidate| *candidate == name)?;
                u16::try_from(index).ok()
            }
            None => self.interned_id(name),
        }
    }

    fn name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.interned_id(name)
    }
}
