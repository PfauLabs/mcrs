use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::StaticSystemParam;
use bevy_ecs::system::SystemParam;
use bevy_utils::Parallel;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_query::PushRules;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::push_entity;
use mcrs_minecraft_collision_query::pushes;
use mcrs_minecraft_collision_query::{PushFlags, PushRow, PushTargets, Scratch, TeamSlot};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::{CrowdCounts, CrowdMember, Seat};
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::attribute_value;
use mcrs_minecraft_engine_player_state::{PlayerShape, player_network_id};
use mcrs_minecraft_engine_section::InSection;
use mcrs_minecraft_engine_section::LargestEntity;
use mcrs_minecraft_engine_section::SectionSearch;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::travel::climbable;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_resource_id::Id;

use crate::BlockPass;
use crate::BlockSource;
use crate::CrowdCandidates;
use crate::Gait;
use crate::living_flags::{liveness, living_flags};
use crate::motion_row::motion_row;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crowding {
    pub rules: PushRules,
    pub damage_type: Option<Id<DamageType>>,
}

#[derive(Component, Default)]
pub(crate) struct Shoved(pub(crate) Option<DVec3>);

type PushMob = (
    &'static EntityUuid,
    &'static StepOutcome,
    &'static EntityType,
    &'static MotionId,
    Option<&'static Attributes>,
    Option<&'static Dying>,
    &'static Gait,
);

type PushPlayer = (
    &'static EntityUuid,
    &'static Owner,
    &'static PlayerGameMode,
    PlayerShape,
    Option<&'static Dying>,
    Option<&'static PlayerFlying>,
);

#[derive(SystemParam)]
pub(crate) struct PushNeighbours<'w, 's> {
    search: SectionSearch<'w, 's>,
    largest: Res<'w, LargestEntity>,
    positions: Query<'w, 's, &'static Transform>,
    mobs: Query<'w, 's, PushMob>,
    players: Query<'w, 's, PushPlayer, With<Player>>,
}

struct PushSides<'a, 'w, 's, 'v, W> {
    neighbours: &'a PushNeighbours<'w, 's>,
    view: View<'v, W, NoEntities>,
}

impl<W: CollisionWorld> PushSides<'_, '_, '_, '_, W> {
    fn row(&self, entity: Entity, position: DVec3) -> Option<PushRow> {
        let neighbours = self.neighbours;
        let host = entity.to_bits();
        if let Ok((&key, outcome, &entity_type, id, attributes, dying, gait)) =
            neighbours.mobs.get(entity)
        {
            let scale = attribute_value(attributes, Attribute::Scale);
            let dimensions = motion_row(entity_type)?.dimensions.scaled(scale as f32);
            let previous = if outcome.path.end == position {
                outcome.path.start
            } else {
                position
            };
            let mut flags = living_flags(liveness(dying));
            if gait.state().climbing {
                flags.remove(PushFlags::PUSHABLE);
            }
            return Some(PushRow {
                position,
                previous,
                half_width: dimensions.width / 2.0,
                height: dimensions.height,
                key,
                host,
                root_vehicle: id.0,
                team: TeamSlot::default(),
                flags,
                push_targets: PushTargets::Each,
            });
        }
        let (&key, &Owner(session), mode, shape, dying, flying) =
            neighbours.players.get(entity).ok()?;
        if dying.is_some_and(|dying| dying.state().corpse_removed()) {
            return None;
        }
        let mode = if mode.0 == GameMode::Spectator {
            PushFlags::SPECTATOR | PushFlags::NO_PHYSICS
        } else {
            PushFlags::empty()
        };
        let mut flags = PushFlags::PLAYER | mode | living_flags(liveness(dying));
        if !flying.is_some_and(|flying| flying.0) && climbable(self.view, position).is_some() {
            flags.remove(PushFlags::PUSHABLE);
        }
        let push_targets = match liveness(dying) {
            Liveness::Alive => PushTargets::Each,
            Liveness::Dying => PushTargets::None,
        };
        let dimensions = shape.dimensions();
        Some(PushRow {
            position,
            previous: position,
            half_width: dimensions.width / 2.0,
            height: dimensions.height,
            key,
            host,
            root_vehicle: EntityId(player_network_id(session).cast_unsigned()),
            team: TeamSlot::default(),
            flags,
            push_targets,
        })
    }
}

impl<W: CollisionWorld> EntityColliders for PushSides<'_, '_, '_, '_, W> {
    fn colliders(&self, _query: Aabb, _mover: EntityUuid, _out: &mut Vec<EntityCollider>) {}

    fn neighbours(&self, of: &PushRow, out: &mut Vec<PushRow>) {
        let neighbours = self.neighbours;
        let wide = f64::from(of.half_width) + f64::from(neighbours.largest.width) / 2.0;
        let low = of.position - DVec3::new(wide, f64::from(neighbours.largest.height), wide);
        let high = of.position + DVec3::new(wide, f64::from(of.height), wide);
        let bounds = of.bounds();
        neighbours
            .search
            .entities_of_sections_in(low, high, |entity| {
                let Ok(&Transform {
                    translation: at, ..
                }) = neighbours.positions.get(entity)
                else {
                    return;
                };
                if at.cmpge(low).all()
                    && at.cmple(high).all()
                    && let Some(row) = self.row(entity, at)
                    && row.bounds().intersects(&bounds)
                {
                    out.push(row);
                }
            });
    }
}

type PushingMobs<'w, 's> = Populated<
    'w,
    's,
    (
        Entity,
        &'static Transform,
        &'static mut Shoved,
        &'static Velocity,
        Option<&'static Dying>,
        Has<MotionHold>,
        Has<InSection>,
    ),
    (With<Gait>, With<MotionId>),
>;

pub(crate) fn push_entities<S: BlockSource>(
    source: StaticSystemParam<S>,
    clock: Res<BirthClock>,
    crowding: Res<Crowding>,
    neighbours: PushNeighbours,
    mut crowds: ResMut<CrowdCandidates>,
    buffers: Local<Parallel<Scratch>>,
    mut mobs: PushingMobs,
) {
    S::lend(
        &*source,
        PushPass {
            clock: clock.0,
            crowding: &crowding,
            neighbours: &neighbours,
            crowds: &mut crowds,
            buffers: &buffers,
            mobs: &mut mobs,
        },
    );
}

struct PushPass<'a, 'w, 's, 'qw, 'qs> {
    clock: u64,
    crowding: &'a Crowding,
    neighbours: &'a PushNeighbours<'w, 's>,
    crowds: &'a mut CrowdCandidates,
    buffers: &'a Parallel<Scratch>,
    mobs: &'a mut PushingMobs<'qw, 'qs>,
}

impl BlockPass for PushPass<'_, '_, '_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let Self {
            clock,
            crowding,
            neighbours,
            crowds,
            buffers,
            mobs,
        } = self;
        let sides = PushSides {
            neighbours,
            view: View::new(blocks, &NoEntities, tables),
        };
        let (sides, queues) = (&sides, crowds.queues());
        mobs.par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |scratch, (entity, transform, mut shoved, velocity, dying, held, linked)| {
                    let gone = dying.is_some_and(|dying| dying.state().corpse_removed());
                    let own = (linked && !held && !gone)
                        .then(|| sides.row(entity, transform.translation))
                        .flatten();
                    shoved.bypass_change_detection().0 = own.and_then(|own| {
                        let rules = &crowding.rules;
                        let stream = KeyedStream::new(&own.key, clock);
                        let mut velocity: DVec3 = velocity.0;
                        let outcome =
                            push_entity(sides, &own, rules, &stream, &mut velocity, scratch);
                        let alive = liveness(dying) == Liveness::Alive;
                        if outcome.crowd_damage && crowding.damage_type.is_some() && alive {
                            let members = scratch
                                .neighbours
                                .iter()
                                .filter(|other| other.key < own.key && pushes(&own, other))
                                .map(|other| CrowdMember {
                                    key: other.key,
                                    seat: if other.flags.contains(PushFlags::IS_PASSENGER) {
                                        Seat::Passenger
                                    } else {
                                        Seat::Free
                                    },
                                });
                            let counts = CrowdCounts {
                                candidates: outcome.candidates,
                                free: outcome.free_candidates,
                            };
                            queues.scope(|list| list.push(entity, own.key, counts, members));
                        }
                        let crowded = rules.max_entity_cramming > 0
                            && i64::from(outcome.candidates)
                                > i64::from(rules.max_entity_cramming) - 1;
                        (outcome.pushed || crowded).then_some(velocity)
                    });
                },
            );
        crowds.recount();
    }
}
