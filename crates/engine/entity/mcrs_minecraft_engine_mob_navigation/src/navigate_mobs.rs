use core::any::type_name;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::prelude::With;
use bevy_ecs::prelude::Without;
use bevy_ecs::system::Local;
use bevy_ecs::system::ParallelCommands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::ShapeChanges;
use mcrs_minecraft_motion_state::Steering;
use mcrs_voxel::BlockPos;

use crate::MobBlocks;
use crate::path_targets::PathTargets;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::steer::steer;
use crate::walker::MissingPart;
use crate::walker::Walker;
use crate::walker::WalkerBody;
use crate::walker::WalkerItem;

#[derive(SystemParam)]
pub(crate) struct TargetParts<'w, 's> {
    index: Res<'w, EntityIndex>,
    bodies: Query<'w, 's, &'static Body>,
    players: Query<'w, 's, &'static Transform, With<Player>>,
}

struct WalkPass<'a> {
    tick: u64,
    blocks: MobBlocks<'a>,
    targets: PathTargets<'a>,
    changes: &'a ShapeChanges,
    requests: &'a Parallel<Vec<QueuedSearch>>,
}

pub(crate) fn decay_steering(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<Baked<Tables>>,
    mut mobs: Query<(&Body, Has<MotionHold>, &mut Steering), (With<Mob>, Without<Dying>)>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let blocks = MobBlocks {
        blocks: &blocks,
        table: &tables.collision,
    };
    mobs.par_iter_mut().for_each(|(body, held, mut steering)| {
        if blocks.takes_step(body.state().position, held) {
            let mut next = *steering;
            next.decay();
            steering.set_if_neq(next);
        }
    });
}

pub(crate) fn navigate_mobs(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<Baked<Tables>>,
    targets: TargetParts,
    changes: Res<ShapeChanges>,
    mut walkers: Query<Walker>,
    mut requests: Local<Parallel<Vec<QueuedSearch>>>,
    mut queue: ResMut<SearchQueue>,
    commands: ParallelCommands,
) {
    let (Some(blocks), Ok(tick)) = (world.get(*dimension), u64::try_from(time.0)) else {
        return;
    };
    let blocks = MobBlocks {
        blocks: &blocks,
        table: &tables.collision,
    };
    let pass = WalkPass {
        tick,
        blocks,
        targets: PathTargets {
            players: &targets.players,
            index: &targets.index,
            bodies: &targets.bodies,
            blocks,
        },
        changes: &changes,
        requests: &requests,
    };
    walkers
        .par_iter_mut()
        .for_each(|walker| pass.walk(walker, &commands));
    for requests in requests.iter_mut().filter(|list| !list.is_empty()) {
        queue.0.append(requests);
    }
}

impl WalkPass<'_> {
    fn walk(&self, walker: WalkerItem<'_, '_>, commands: &ParallelCommands) {
        let parts = walker.senses.body().and_then(|body| {
            let missing = MissingPart(type_name::<(PathWalk, MobControl, Steering)>());
            Ok((body, walker.drive.ok_or(missing)?))
        });
        let (body, (walk, control, steering)) = match parts {
            Ok(parts) => parts,
            Err(MissingPart(part)) => {
                tracing::error!(
                    entity = %walker.mob,
                    part,
                    "the entity cannot walk and loses its navigation: a part is missing"
                );
                return commands.command_scope(|mut commands| {
                    commands.entity(walker.mob).try_remove::<Navigation>();
                });
            }
        };
        let position = body.body.position;
        let navigation = walker.navigation.into_inner();
        let walk = walk.into_inner();
        walk.begin_tick(navigation, position, self.changes, self.tick);
        if !body.alive || !self.blocks.takes_step(position, body.held) {
            return;
        }
        if let Some(search) = self.search(walker.mob, navigation, walk, &body) {
            self.requests.scope(|requests| requests.push(search));
        } else {
            let control = control.into_inner();
            steer(
                &self.blocks,
                self.tick,
                &body,
                navigation,
                walk,
                control,
                steering,
            );
        }
    }

    fn search(
        &self,
        mob: Entity,
        navigation: &mut Navigation,
        path_walk: &mut PathWalk,
        walker: &WalkerBody<'_>,
    ) -> Option<QueuedSearch> {
        let body = walker.body;
        let feet = BlockPos::from(body.position);
        if !body.flags.on_ground && !self.blocks.holds(feet, BlockFlags::FLUID) {
            return None;
        }
        path_walk.notice_position(navigation, body.position, walker.size.width, self.tick);
        let target = path_walk.target_to_compare(navigation, self.tick)?;
        let request = path_walk.compare(navigation, self.targets.locate(target), self.tick)?;
        let (_, order) = navigation.order()?;
        Some(QueuedSearch::new(mob, walker, request, order))
    }
}
