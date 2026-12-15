use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobBrainPlugin;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::ChickenBrain;
use crate::CowBrain;
use crate::PigBrain;
use crate::SheepBrain;
use crate::VanillaBrain;

pub struct VanillaMobBrainPlugin;

impl Plugin for VanillaMobBrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(MobBrainPlugin::new(vanilla_brain, PANIC_CAUSES));
    }
}

fn vanilla_brain(kind: &'static EntityTypeData) -> Option<VanillaBrain> {
    match kind.entity_type {
        EntityType::Pig => Some(VanillaBrain::Pig(PigBrain::default())),
        EntityType::Cow => Some(VanillaBrain::Cow(CowBrain::default())),
        EntityType::Sheep => Some(VanillaBrain::Sheep(SheepBrain::default())),
        EntityType::Chicken => Some(VanillaBrain::Chicken(ChickenBrain::default())),
        _ => None,
    }
}
