use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_changed;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::If;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use bevy_ecs::system::SystemParamItem;
use mcrs_minecraft_collision_query::PushRules;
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
use mcrs_minecraft_engine_entity_motion::wake_near_changed_blocks;
use mcrs_minecraft_engine_entity_motion_state::{MotionPass, MotionRelease, MotionSteps};
use mcrs_minecraft_engine_section::{
    ChunkSpawnSet, SectionMembershipSet, SectionStageChanged, WorldView,
};
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

use crate::crowd_damage_type::CrowdDamageType;
use crate::crowd_damage_type::find_crowd_damage_type;
use crate::player_contacts::touch_player_blocks;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityMotionPlugin;

impl Plugin for EntityMotionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        app.init_resource::<BirthClock>();
        app.add_message::<BlockPlaced>();
        app.add_message::<SectionStageChanged>();
        app.add_systems(
            FixedUpdate,
            wake_near_changed_blocks::<BlockPlaced>
                .run_if(on_message::<BlockPlaced>)
                .in_set(TickSet::DomainInput),
        );
        app.add_systems(
            FixedUpdate,
            wake_near_changed_blocks::<SectionStageChanged>
                .run_if(on_message::<SectionStageChanged>)
                .after(SectionMembershipSet::AfterStages)
                .before(ChunkSpawnSet)
                .in_set(TickSet::Project),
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
                        .or_else(resource_changed::<GameRules>),
                )
                .in_set(TickSet::DomainInput)
                .after(find_crowd_damage_type),
        );
    }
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
    rules: Res<GameRules>,
    mut crowding: ResMut<Crowding>,
) {
    crowding.set_if_neq(Crowding {
        rules: push_rules(&rules),
        damage_type: crowd.and_then(|crowd| crowd.0),
    });
}

fn push_rules(rules: &GameRules) -> PushRules {
    PushRules {
        max_entity_cramming: rules.get(GameRule::MaxEntityCramming),
        ..PushRules::default()
    }
}
