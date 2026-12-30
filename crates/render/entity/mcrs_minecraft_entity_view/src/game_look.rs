use mcrs_minecraft_entity_library::{PackEntity, VariantInfo};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entity_assets::EntityAssets;
use crate::player_skin::{PlayerLook, PlayerModel, SkinSlot};

#[derive(Clone, Copy)]
pub(crate) enum GameLook {
    Player(PlayerLook),
    Variant(VariantInfo),
    File,
}

impl GameLook {
    pub fn of(
        kind: EntityType,
        variant: Option<VariantInfo>,
        model: Option<PlayerModel>,
        skin: Option<SkinSlot>,
    ) -> Self {
        match variant {
            Some(variant) => Self::Variant(variant),
            None if kind == EntityType::Player => Self::Player(PlayerLook {
                model: model.unwrap_or(PlayerModel::Wide),
                skin,
            }),
            None => Self::File,
        }
    }

    pub fn texture(self, assets: &EntityAssets, definition: u16, index: usize) -> u16 {
        let short = assets
            .pack
            .entities
            .get(usize::from(definition))
            .and_then(|entity| entity.resources.textures.get(index))
            .map_or("", |(short, _)| short.as_str());
        let replaced = match self {
            Self::Player(look) => look.texture(assets, short),
            Self::Variant(variant) => variant.replacement(short).map(|hash| assets.texture(hash)),
            Self::File => None,
        };
        replaced.unwrap_or_else(|| assets.named_texture(definition, index))
    }

    pub fn geometry(self, entity: &PackEntity, index: usize) -> usize {
        let Some((short, _)) = entity.resources.geometries.get(index) else {
            return index;
        };
        let replaced = match self {
            Self::Player(look) => look.geometry(entity, short),
            Self::Variant(_) | Self::File => None,
        };
        replaced.unwrap_or(index)
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use mcrs_minecraft_entity_library::host_properties;
    use mcrs_minecraft_entity_value::{Baby, VariantId};
    use mcrs_minecraft_registries::{
        Coverage, Declaration, Entry, Registries, RegistriesBuilder, RegistryInput, Source,
    };
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_resource_id::Id;
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_minecraft_variant_file::variant::PigVariantFile;

    use super::*;
    use crate::entity_assets::MISSING_TEXTURE;
    use crate::test_entity::living_entity;
    use crate::{EntityPasses, EntitySlot, EntityViewPlugin, SlotArena};

    const VARIANTS: [(&str, &str); 2] = [
        (
            "minecraft:cold",
            r#"{"asset_id": "minecraft:entity/pig/pig_cold", "baby_asset_id": "minecraft:entity/pig/pig_cold_baby",
                "model": "cold", "spawn_conditions": []}"#,
        ),
        (
            "test:cow",
            r#"{"asset_id": "minecraft:entity/cow/cow_warm", "baby_asset_id": "minecraft:entity/cow/cow_cold",
                "spawn_conditions": []}"#,
        ),
    ];

    struct PigVariants;

    impl<'s> RegistryInput<'s> for PigVariants {
        const COVERAGE: Coverage = Coverage::Full;

        fn entries(&mut self, _declaration: &Declaration) -> Vec<Entry<'s>> {
            VARIANTS
                .map(|(name, text)| {
                    let source = Source::File {
                        path: name,
                        bytes: text.as_bytes().into(),
                    };
                    Entry::sourced(ResourceLocationBuf::read(name).unwrap(), None, source)
                })
                .into()
        }
    }

    fn registries(declarations: Vec<Declaration>) -> Registries {
        let builder = RegistriesBuilder::new(declarations).unwrap();
        builder.build(PigVariants).unwrap().0
    }

    fn app(registries: &Registries) -> App {
        let properties = host_properties().unwrap();
        let resources = ResourceSet::corpus().unwrap();
        let assets = EntityAssets::build(resources, registries, &properties, 2048, 1);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EntityViewPlugin))
            .insert_resource(assets);
        app.finish();
        app.insert_resource(EntityPasses(true));
        app
    }

    fn drawn(app: &App, entity: Entity) -> [String; 2] {
        let slot = app.world().get::<EntitySlot>(entity).unwrap();
        let assets = app.world().resource::<EntityAssets>();
        let state = app.world().resource::<SlotArena>().state(slot.slot);
        let [model, texture] = state.unwrap().layers[0];
        let definition = usize::from(slot.definition);
        let models = &assets.library.definitions[definition].models;
        let at = models.iter().position(|held| *held == Some(model)).unwrap();
        let geometry = assets.pack.entities[definition].geometries[at].as_ref();
        let mut textures = assets.library.textures.iter();
        let texture = textures.find(|(_, held)| **held == texture).unwrap().0;
        [geometry.unwrap().identifier.clone(), texture.clone()]
    }

    #[test]
    fn a_variant_of_a_data_pack_draws_its_own_texture_for_an_adult_and_a_baby() {
        let declaration = Declaration::data::<PigVariantFile>().into();
        let registries = registries(vec![declaration]);
        let mut app = app(&registries);
        for (number, baby, geometry, texture) in [
            (0, false, "geometry.pig.v3", "bedrock:entity/pig/pig_cold"),
            (
                0,
                true,
                "geometry.pig.baby",
                "bedrock:entity/pig/pig_cold_baby",
            ),
            (1, false, "geometry.pig.v3", "minecraft:entity/cow/cow_warm"),
            (
                1,
                true,
                "geometry.pig.baby",
                "minecraft:entity/cow/cow_cold",
            ),
            (2, false, "geometry.pig.v3", MISSING_TEXTURE),
        ] {
            let variant = VariantId::Pig(Id::checked(number, 3).unwrap());
            let mut pig = app.world_mut().spawn(living_entity(EntityType::Pig));
            let pig = pig.insert((variant, Baby(baby))).id();
            app.update();
            assert_eq!(drawn(&app, pig), [geometry, texture], "{number} {baby}");
        }

        let pig = app.world_mut().spawn(living_entity(EntityType::Pig)).id();
        app.update();
        let default = drawn(&app, pig);
        let variant = VariantId::Pig(Id::checked(1, 3).unwrap());
        app.world_mut().entity_mut(pig).insert(variant);
        app.update();
        let warm = ["geometry.pig.v3", "minecraft:entity/cow/cow_warm"];
        assert_eq!(drawn(&app, pig), warm, "a variant that changes alone");
        assert_ne!(default, warm);
    }
}
