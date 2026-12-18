use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{DetectChangesMut, Local, Query, Res, Single, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use mcrs_minecraft_collision_query::{NoBodies, Scratch, View};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::{QueryEntity, block_at};
use mcrs_minecraft_engine_block::eye_position;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_player_state::{
    PlayerSprinting, PlayerSwimming, ShiftKey, player_dimensions, player_scale,
};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::fluid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_player_tick::{PoseInputs, select_pose};
use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlayerPosePlugin;

impl Plugin for PlayerPosePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::drowning::DrowningPlugin>() {
            app.add_plugins(crate::drowning::DrowningPlugin);
        }
        app.add_systems(
            FixedUpdate,
            select_player_poses
                .run_if(resource_exists::<PhysicsTables>)
                .in_set(PoseSystems::Select),
        );
    }
}

fn select_player_poses(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<PhysicsTables>,
    mut players: Query<
        (
            &Transform,
            &ShiftKey,
            &PlayerFlying,
            &PlayerSprinting,
            &PlayerGameMode,
            Option<&AttributeInstances>,
            Option<&mut PlayerSwimming>,
            &mut Pose,
        ),
        With<Player>,
    >,
    mut scratch: Local<Scratch>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: tables.collision(),
    };
    let view = View::new(&block_world, &NoBodies, tables.tables());
    for (
        transform,
        &ShiftKey(shift),
        &PlayerFlying(flight),
        &PlayerSprinting(sprinting),
        mode,
        attributes,
        swimming_flag,
        mut pose,
    ) in &mut players
    {
        let dimensions = player_dimensions(*pose, attributes);
        let bounds = Aabb::of_body(transform.translation, dimensions.width, dimensions.height);
        let eye = eye_position(transform.translation, dimensions);
        let contact = fluid::fluid_contact_at(&block_world, tables.collision(), &bounds, eye);
        let feet_in_water = fluid::is_water_at(
            &block_world,
            tables.collision(),
            block_at(transform.translation),
        );
        let was_swimming = swimming_flag.as_deref().is_some_and(|flag| flag.0);
        let swimming = if flight || mode.0 == GameMode::Spectator {
            false
        } else if was_swimming {
            sprinting && contact.in_water
        } else {
            sprinting && contact.eyes_in_water && feet_in_water
        };
        if let Some(mut flag) = swimming_flag {
            flag.set_if_neq(PlayerSwimming(swimming));
        }
        let inputs = PoseInputs {
            current: *pose,
            entity: QueryEntity {
                key: EntityUuid::default(),
                position: transform.translation,
                fall_distance: 0.0,
                shift,
                powder_snow_solid: false,
                walks_on_powder_snow: false,
            },
            scale: player_scale(attributes),
            sleeping: false,
            swimming,
            fall_flying: false,
            spin_attack: false,
            shift,
            flight,
            spectator: mode.0 == GameMode::Spectator,
            passenger: false,
        };
        pose.set_if_neq(select_pose(view, &inputs, &mut scratch));
    }
}
