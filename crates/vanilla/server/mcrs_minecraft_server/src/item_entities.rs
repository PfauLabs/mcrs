use bevy_app::{App, FixedUpdate, Plugin, SubApp};
use bevy_ecs::prelude::{Commands, Entity, IntoScheduleConfigs, Populated, With};
use bevy_ecs::schedule::common_conditions::any_with_component;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_server::InventoryServerPlugin;
use mcrs_minecraft_inventory_server_decode::InventoryDecodePlugin;
use mcrs_minecraft_inventory_server_sync::InventorySyncPlugin;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_vanilla_inventory::VanillaInventoryPlugin;
use mcrs_minecraft_vanilla_item_entity::{Collect, ItemCollector, ItemEntityPlugin, ItemEntitySet};

use crate::entity_motion::add_entity_motion;

pub struct VanillaItemEntityPlugin;

impl Plugin for VanillaItemEntityPlugin {
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<ItemTable>();
        builders.add(build_dimension_items);
    }
}

fn build_dimension_items(
    seed: &DimensionSeed,
    _: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    let Some(table) = seed.get::<ItemTable>()?.copied() else {
        tracing::warn!("the host has no item table; the dimension world has no item entities");
        return Ok(());
    };
    add_entity_motion(sub_app);
    sub_app.insert_resource(table);
    sub_app.add_plugins((
        ItemPlugin,
        ItemEntityPlugin,
        VanillaInventoryPlugin,
        InventoryServerPlugin,
        InventoryDecodePlugin,
        InventorySyncPlugin,
    ));
    sub_app.add_systems(
        FixedUpdate,
        track_collectors
            .run_if(any_with_component::<ItemEntity>)
            .in_set(TickSet::Simulate)
            .after(MotionPass)
            .before(ItemEntitySet),
    );
    Ok(())
}

type CollectorParts<'a> = (
    Entity,
    &'a Owner,
    &'a Transform,
    PlayerBody,
    Option<&'a PlayerGameMode>,
    Option<&'a GameProfile>,
    Option<&'a Health>,
    Option<&'a mut ItemCollector>,
);

fn track_collectors(
    mut commands: Commands,
    mut players: Populated<CollectorParts<'static>, With<Player>>,
) {
    for (player, owner, transform, body, game_mode, profile, health, collector) in &mut players {
        let alive = health.is_none_or(Health::has_health);
        let mode = match game_mode.map_or(GameMode::Survival, |mode| mode.0) {
            GameMode::Survival | GameMode::Adventure if alive => Collect::Survival,
            GameMode::Creative if alive => Collect::Creative,
            _ => {
                if collector.is_some() {
                    commands.entity(player).remove::<ItemCollector>();
                }
                continue;
            }
        };
        let dimensions = body.dimensions();
        let next = ItemCollector {
            id: EntityId(u64::from(player_network_id(owner.0) as u32)),
            uuid: profile.map_or(0, |profile| profile.id.as_u128()),
            bounds: Aabb::of_body(transform.translation, dimensions.width, dimensions.height),
            vehicle: None,
            mode,
        };
        match collector {
            Some(mut collector) => {
                if *collector != next {
                    *collector = next;
                }
            }
            None => {
                commands.entity(player).insert(next);
            }
        }
    }
}
