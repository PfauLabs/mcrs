use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_protocol_field::entity_data_index as index;

#[derive(Clone, Copy)]
pub(crate) struct WolfEntityDataPlugin;

impl Plugin for WolfEntityDataPlugin {
    fn build(&self, app: &mut App) {
        app.entity_data(&[EntityType::Wolf])
            .entry::<Anger>(index::WOLF_ANGER_END);
    }
}
