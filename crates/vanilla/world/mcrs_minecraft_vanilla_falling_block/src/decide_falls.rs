use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use bevy_ecs::world::Ref;
use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::replaceable_beside;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::block_or_void;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig, GameRules};
use mcrs_minecraft_engine_entity::{Transform, Velocity};
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_falling_block::AfterMove;
use mcrs_minecraft_falling_block::EntityDrops;
use mcrs_minecraft_falling_block::Fall;
use mcrs_minecraft_falling_block::Ground;
use mcrs_minecraft_falling_block::Landing;
use mcrs_minecraft_falling_block::LandingOutcome;
use mcrs_minecraft_falling_block::LandingSite;
use mcrs_minecraft_falling_block::Remains;
use mcrs_minecraft_falling_block::Replaceable;
use mcrs_minecraft_falling_block::Silence;
use mcrs_minecraft_falling_block::TargetCell;
use mcrs_minecraft_falling_block::WorldHeight;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::{Age, OnGround};
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use crate::Falling;
use crate::Landed;
use crate::drop_item::drop_item;
use crate::falling_block_rules::FallingBlockRules;

pub(crate) fn decide_falls(
    mut commands: Commands,
    falls: Query<
        (
            Entity,
            &Falling,
            &EntityUuid,
            &Transform,
            &Velocity,
            &OnGround,
            Ref<Age>,
            &StepOutcome,
        ),
        With<Contacts>,
    >,
    dimension: Single<(Entity, &DimensionTypeConfig), With<Dimension>>,
    world: WorldView,
    rules: Res<Baked<FallingBlockRules>>,
    definitions: Res<Blocks>,
    game_rules: Option<Res<GameRules>>,
) {
    let (dimension, config) = *dimension;
    let Some(view) = world.get(dimension) else {
        return;
    };
    let state_at = |pos: BlockPos| block_or_void(&view, &definitions, pos).ok();
    let tick = Tick {
        rules: &rules,
        definitions: &definitions,
        state_at,
        height: WorldHeight {
            min_y: config.min_y,
            height: config.height,
        },
        entity_drops: entity_drops(game_rules.as_deref()),
    };
    for (entity, Falling(fall), key, transform, velocity, on_ground, age, outcome) in &falls {
        if ticked(&age)
            && let Some(cell) = tick.after_move(
                commands.reborrow(),
                entity,
                fall,
                Fallen {
                    key: *key,
                    position: transform.translation,
                    velocity: velocity.0,
                    on_ground: on_ground.0,
                    age: age.get(),
                },
                outcome,
            )
            && let Some(landing) = land_in(
                tick.state_at,
                &rules,
                &definitions,
                tick.entity_drops,
                fall,
                cell,
            )
            && landing.outcome != LandingOutcome::Wait
        {
            commands.entity(entity).insert(Landed { landing, cell });
        }
    }
}

pub(crate) fn entity_drops(game_rules: Option<&GameRules>) -> EntityDrops {
    if game_rules.is_none_or(|rules| rules.is_on(GameRule::EntityDrops)) {
        EntityDrops::On
    } else {
        EntityDrops::Off
    }
}

struct Fallen {
    key: EntityUuid,
    position: DVec3,
    velocity: DVec3,
    on_ground: bool,
    age: u32,
}

struct Tick<'a, S> {
    rules: &'a FallingBlockRules,
    definitions: &'a BlockDefinitions,
    state_at: S,
    height: WorldHeight,
    entity_drops: EntityDrops,
}

impl<S: Fn(BlockPos) -> Option<BlockStateId> + Copy> Tick<'_, S> {
    fn after_move(
        &self,
        mut commands: Commands<'_, '_>,
        entity: Entity,
        fall: &Fall,
        motion: Fallen,
        outcome: &StepOutcome,
    ) -> Option<TargetCell> {
        let cell = fall.target_cell(
            &self.rules.table,
            self.definitions,
            self.state_at,
            outcome.start,
            motion.position,
            motion.velocity,
        );
        let ground = if motion.on_ground {
            Ground::OnGround
        } else {
            Ground::Airborne
        };
        let after = fall.after_move(
            motion.age,
            self.rules.settings,
            ground,
            cell.water,
            block_at(motion.position).y,
            self.height,
            self.entity_drops,
        );
        match after {
            AfterMove::Fall => None,
            AfterMove::Expire(remains) => {
                if remains == Remains::Item {
                    drop_item(
                        commands.reborrow(),
                        self.rules,
                        self.definitions,
                        fall.carried,
                        motion.position,
                        motion.key,
                    );
                }
                commands.entity(entity).despawn();
                None
            }
            AfterMove::Land => Some(cell),
        }
    }
}

pub(crate) fn land_in(
    state_at: impl Fn(BlockPos) -> Option<BlockStateId>,
    rules: &FallingBlockRules,
    definitions: &BlockDefinitions,
    entity_drops: EntityDrops,
    fall: &Fall,
    cell: TargetCell,
) -> Option<Landing> {
    let replaceable = |state| {
        if replaceable_beside(definitions, state) {
            Replaceable::Replaceable
        } else {
            Replaceable::Occupied
        }
    };
    let site = LandingSite::read(&rules.table, definitions, state_at, cell, replaceable)?;
    Some(fall.land(&rules.table, &site, entity_drops, Silence::Audible))
}
