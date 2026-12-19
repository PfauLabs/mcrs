use crate::apply_attribute_edits::apply_attribute_edits;
use crate::attribute_changed::AttributeChanged;
use crate::attribute_edit::AttributeEdit;
use crate::attributes::Attributes;
use crate::mob_defence::fill_defence;
use crate::mob_defence::project_defence;
use crate::project_motion::project_motion;
use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobAttributesPlugin;

impl Plugin for MobAttributesPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) =
            app.try_register_required_components_with::<Player, Attributes>(player_attributes)
        {
            tracing::error!("a player does not require its attributes: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Mob, Defence>() {
            tracing::warn!(%error, "a mob spawned before its defence was required");
        }
        app.add_observer(fill_defence);
        app.add_message::<AttributeEdit>();
        app.add_message::<AttributeChanged>();
        app.configure_sets(FixedUpdate, AttributeEdits.in_set(TickSet::Project));
        app.add_systems(
            FixedUpdate,
            (
                apply_attribute_edits.run_if(on_message::<AttributeEdit>),
                (project_motion, project_defence).run_if(on_message::<AttributeChanged>),
            )
                .chain()
                .in_set(AttributeEdits),
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AttributeEditPlugin;

impl Plugin for AttributeEditPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AttributeEdit>();
        app.add_message::<AttributeChanged>();
        app.add_systems(
            FixedUpdate,
            apply_attribute_edits
                .run_if(on_message::<AttributeEdit>)
                .in_set(AttributeEdits),
        );
        app.add_systems(
            Update,
            apply_attribute_edits
                .run_if(on_message::<AttributeEdit>)
                .in_set(AttributeEdits),
        );
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttributeEdits;

fn player_attributes() -> Attributes {
    Attributes::new(AttributeInstances::new(PLAYER_BASES))
}

const PLAYER_BASES: AttributeBases =
    match mcrs_minecraft_entity::attribute_bases(EntityType::Player) {
        Some(bases) => bases,
        None => AttributeBases::new(&[], &[]),
    };

const _: () = assert!(
    mcrs_minecraft_entity::attribute_bases(EntityType::Player).is_some(),
    "a player is a living entity and has bases"
);
