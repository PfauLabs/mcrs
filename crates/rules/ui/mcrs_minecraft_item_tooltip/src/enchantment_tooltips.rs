use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_enchantment_key::enchantment_tag_keys::{CURSE, TOOLTIP_ORDER};
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_registries::{Registries, Registry};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::{Id, Resolve, ResolveError};
use mcrs_minecraft_text::{Color, Text};

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct EnchantmentTooltips {
    entries: Vec<EnchantmentEntry>,
    tooltip_order: Vec<Id<Enchantment>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EnchantmentEntry {
    pub(crate) description: Text,
    pub(crate) max_level: u8,
}

impl EnchantmentTooltips {
    pub fn new(
        registries: &Registries,
        mut unresolved: impl FnMut(&ResourceLocationBuf, ResolveError),
    ) -> Self {
        let tags = registries.tags::<Enchantment>();
        let curse = tags.as_ref().and_then(|tags| Some((tags, tags.id(CURSE)?)));
        let is_curse = |id| curse.is_some_and(|(tags, curse)| tags.contains(curse, id));
        let tooltip_order: Vec<Id<Enchantment>> = tags
            .as_ref()
            .and_then(|tags| Some(tags.members(tags.id(TOOLTIP_ORDER)?).collect()))
            .unwrap_or_default();
        let entries = registries
            .registry::<EnchantmentFile>()
            .into_iter()
            .flat_map(Registry::iter)
            .map(|(id, name, file)| {
                let mut description = file
                    .description
                    .name(registries)
                    .and_then(|text| text.map(&ItemHoverMap))
                    .unwrap_or_else(|error| {
                        unresolved(name, error);
                        Text::plain(name.to_string())
                    });
                description.style.color.get_or_insert(if is_curse(id) {
                    Color::RED
                } else {
                    Color::GRAY
                });
                EnchantmentEntry {
                    description,
                    max_level: u8::try_from(file.max_level.0).unwrap_or(u8::MAX),
                }
            })
            .collect();
        Self {
            entries,
            tooltip_order,
        }
    }

    pub(crate) fn entry(&self, enchantment: Id<Enchantment>) -> Option<&EnchantmentEntry> {
        self.entries.get(enchantment.index())
    }

    pub(crate) fn tooltip_order(&self) -> &[Id<Enchantment>] {
        &self.tooltip_order
    }
}
