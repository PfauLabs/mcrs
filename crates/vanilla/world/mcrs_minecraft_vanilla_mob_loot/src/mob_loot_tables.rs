use alloc::boxed::Box;
use alloc::format;
use alloc::vec;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_table_bake::LootTableFile;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;

#[derive(Debug)]
pub struct MobLootTables(Box<[Option<Id<LootTable>>]>);

impl MobLootTables {
    #[must_use]
    pub fn bake(registries: &Registries) -> Option<Self> {
        let registry = registries.registry::<LootTableFile>()?;
        let mut tables = vec![None; EntityType::ALL.len()];
        for entity_type in EntityType::ALL {
            let Some(name) = ResourceLocation::parse(entity_type.as_static_str()) else {
                continue;
            };
            let path = format!("entities/{}", name.path());
            let Ok(table) = ResourceLocation::new(name.namespace(), &path) else {
                continue;
            };
            if let Some(slot) = tables.get_mut(entity_type.id().index()) {
                *slot = registry.by_name(table);
            }
        }
        Some(Self(tables.into_boxed_slice()))
    }

    pub(crate) fn table(&self, entity_type: EntityType) -> Option<Id<LootTable>> {
        self.0.get(entity_type.id().index()).copied().flatten()
    }
}
