use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::If;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use bevy_ecs::system::SystemParamItem;
use mcrs_minecraft_body_grid::PushRules;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity_motion::BlockContacts;
use mcrs_minecraft_engine_entity_motion::BlockPass;
use mcrs_minecraft_engine_entity_motion::BlockSource;
use mcrs_minecraft_engine_entity_motion::Crowding;
use mcrs_minecraft_engine_entity_motion::ServerMotionPlugin;
use mcrs_minecraft_engine_entity_motion::StirredTiles;
use mcrs_minecraft_engine_entity_motion_state::{MotionPass, MotionRelease, MotionSteps};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

use crate::crowd_damage_type::CrowdDamageType;
use crate::crowd_damage_type::find_crowd_damage_type;
use crate::player_contacts::touch_player_blocks;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityMotionPlugin;

impl Plugin for EntityMotionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BirthClock>();
        app.add_message::<BlockPlaced>();
        app.add_systems(
            FixedUpdate,
            stir_tiles
                .run_if(on_message::<BlockPlaced>.or_else(tiles_stirred))
                .in_set(TickSet::DomainInput),
        );
        app.add_plugins(ServerMotionPlugin::<ServerBlocks<'static, 'static>>::default());
        app.add_systems(
            FixedUpdate,
            touch_player_blocks
                .run_if(resource_exists::<BlockContacts>)
                .in_set(MotionPass)
                .after(MotionRelease)
                .before(MotionSteps),
        );
        app.add_systems(
            FixedUpdate,
            write_crowding
                .run_if(
                    resource_exists_and_changed::<CrowdDamageType>
                        .or_else(resource_exists_and_changed::<GameRules>),
                )
                .in_set(TickSet::DomainInput)
                .after(find_crowd_damage_type),
        );
    }
}

fn stir_tiles(mut placed: MessageReader<BlockPlaced>, mut stirred: ResMut<StirredTiles>) {
    let tiles = placed
        .read()
        .map(|block| TileKey::at(block.block_pos.as_dvec3()));
    stirred.replace(tiles);
}

fn tiles_stirred(stirred: Res<StirredTiles>) -> bool {
    !stirred.is_empty()
}

#[derive(SystemParam)]
pub(crate) struct ServerBlocks<'w, 's> {
    dimension: Single<'w, 's, Entity, With<Dimension>>,
    world: WorldView<'w, 's>,
    tables: If<Res<'w, Baked<Tables>>>,
}

impl BlockSource for ServerBlocks<'static, 'static> {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass) {
        let tables = &**source.tables;
        let Some(blocks) = source.world.get(*source.dimension) else {
            return;
        };
        pass.run(
            &BlockWorld {
                blocks: &blocks,
                table: &tables.collision,
            },
            tables,
        );
    }
}

fn write_crowding(
    crowd: Option<Res<CrowdDamageType>>,
    rules: Option<Res<GameRules>>,
    mut crowding: ResMut<Crowding>,
) {
    crowding.set_if_neq(Crowding {
        rules: push_rules(rules.as_deref()),
        damage_type: crowd.and_then(|crowd| crowd.0),
    });
}

fn push_rules(rules: Option<&GameRules>) -> PushRules {
    PushRules {
        max_entity_cramming: rules.map_or(PushRules::default().max_entity_cramming, |rules| {
            rules.get(GameRule::MaxEntityCramming)
        }),
        ..PushRules::default()
    }
}
