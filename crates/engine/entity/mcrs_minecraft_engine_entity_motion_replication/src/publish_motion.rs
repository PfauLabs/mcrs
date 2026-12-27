use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::query::{Has, QueryData};
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, TileKey};
use mcrs_minecraft_entity_kind::{
    ClientMotion, LivingKind, TrackingRange, TracksVelocity, UpdateInterval,
};
use mcrs_minecraft_entity_tick::TickOutcome;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{BodyState, OrientationState};
use mcrs_minecraft_replication::MobReport;
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_replication::MobSpawn;
use mcrs_minecraft_replication::MobState;
use mcrs_minecraft_replication::ReportedEntry;
use mcrs_minecraft_replication::SpawnLook;
use uuid::Uuid;

use crate::Appearance;
use crate::PublishedTile;
use crate::assign_ids::Assigned;
use crate::departures::DepartureKind;
use crate::departures::Departures;
use crate::mob_news::MobNews;
use crate::mob_news::Strike;
use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

type Entities<'world, 'state> = Query<
    'world,
    'state,
    (
        (
            &'static EntityUuid,
            Kinematics,
            Option<&'static BodyRotation>,
        ),
        Option<&'static StepOutcome>,
        Option<&'static Appearance>,
        Option<&'static Health>,
        Option<&'static Dying>,
        &'static mut PublishedTile,
    ),
>;

#[derive(QueryData)]
pub(crate) struct KindValues {
    entity_type: &'static EntityType,
    tracking_range: &'static TrackingRange,
    update_interval: &'static UpdateInterval,
    tracks_velocity: &'static TracksVelocity,
    client_motion: &'static ClientMotion,
    living: Has<LivingKind>,
}

impl KindValuesItem<'_, '_> {
    fn spawn(
        &self,
        uuid: Uuid,
        state: MobState,
        look: SpawnLook,
        entries: Vec<ReportedEntry>,
    ) -> MobSpawn {
        MobSpawn {
            entity_type: *self.entity_type,
            tracking_range: *self.tracking_range,
            update_interval: *self.update_interval,
            tracks_velocity: *self.tracks_velocity,
            client_motion: *self.client_motion,
            living: self.living,
            uuid,
            state,
            look,
            entries,
        }
    }
}

pub(crate) fn has_motion_work(
    assigned: Res<Assigned>,
    news: Res<MobNews>,
    movers: Res<Movers>,
    departures: Res<Departures>,
) -> bool {
    !assigned.0.is_empty()
        || !news.spawned.is_empty()
        || !news.strikes.is_empty()
        || !news.swings.is_empty()
        || !movers.entities().is_empty()
        || !departures.0.is_empty()
}

pub(crate) fn publish_motion(
    mut entities: Entities,
    ids: Query<&MotionId>,
    kinds: Query<KindValues>,
    mobs: Query<(&Mob, KindValues, &MotionId)>,
    mut assigned: ResMut<Assigned>,
    mut news: ResMut<MobNews>,
    movers: Res<Movers>,
    mut moved: Local<Vec<Subject>>,
    mut departures: ResMut<Departures>,
    mut events: ResMut<TileEvents>,
) {
    publish_releases(&mut assigned, &kinds, entities.reborrow(), &mut events);
    publish_mob_spawns(&mut news, &mobs, entities.reborrow(), &mut events);
    moved.clear();
    for &entity in movers.entities() {
        if let Ok(id) = ids.get(entity) {
            moved.push(Subject { id: id.0, entity });
        }
    }
    moved.sort_unstable();
    moved.dedup();
    for &subject in &moved {
        let Ok(((_, kinematics, rotation), outcome, _, health, dying, mut published)) =
            entities.get_mut(subject.entity)
        else {
            continue;
        };
        let Some(before) = published.0 else {
            continue;
        };
        let state = kinematics.state();
        let tile = TileKey::at(state.position);
        if before != tile {
            published.0 = Some(tile);
            events.push(before, subject.id, EntityEvent::Leave { to: tile });
            events.push(tile, subject.id, EntityEvent::Enter { from: before });
        }
        push_strikes(news.strikes_of(subject), &mut events);
        push_move(
            &mut events,
            tile,
            subject.id,
            viewed(
                &state,
                rotation
                    .map(|rotation| kinematics.orientation(rotation))
                    .as_ref(),
                health.map(Health::state),
                dying,
                &outcome.map_or_else(TickOutcome::default, |outcome| outcome.kernel),
            ),
        );
    }
    for strikes in news
        .strikes
        .chunk_by(|left, right| left.subject == right.subject)
    {
        let Some(first) = strikes.first() else {
            continue;
        };
        if moved.binary_search(&first.subject).is_ok() {
            continue;
        }
        push_strikes(strikes, &mut events);
        if let Ok(((_, kinematics, rotation), _, _, health, dying, published)) =
            entities.get(first.subject.entity)
            && let Some(tile) = published.tile()
        {
            let view = viewed(
                &kinematics.state(),
                rotation
                    .map(|rotation| kinematics.orientation(rotation))
                    .as_ref(),
                health.map(Health::state),
                dying,
                &TickOutcome::default(),
            );
            push_move(&mut events, tile, first.subject.id, view);
        }
    }
    news.strikes.clear();
    for swing in news.swings.drain(..) {
        if let Ok((_, _, _, _, _, published)) = entities.get(swing.subject.entity)
            && let Some(tile) = published.tile()
        {
            push_signal(&mut events, tile, swing.subject.id, swing.signal);
        }
    }
    let departures = &mut departures.0;
    departures.sort_unstable();
    for departure in departures.drain(..) {
        if departure.kind == DepartureKind::Mob {
            push_signal(
                &mut events,
                departure.tile,
                departure.id,
                MobSignal::Removed,
            );
        }
        events.push(departure.tile, departure.id, EntityEvent::Despawn);
    }
}

fn publish_releases(
    assigned: &mut Assigned,
    kinds: &Query<KindValues>,
    mut entities: Entities<'_, '_>,
    events: &mut TileEvents,
) {
    let assigned = &mut assigned.0;
    assigned.sort_unstable_by_key(|release| release.subject);
    for release in assigned.drain(..) {
        let subject = release.subject;
        let Ok(((key, ..), _, appearance, health, dying, mut published)) =
            entities.get_mut(subject.entity)
        else {
            continue;
        };
        let Some(appearance) = appearance else {
            tracing::warn!(entity = ?subject.entity, "a moving entity has no appearance; it spawns for no viewer");
            continue;
        };
        let Ok(kind) = kinds.get(subject.entity) else {
            tracing::warn!(entity = ?subject.entity, "a moving entity has no kind; it spawns for no viewer");
            continue;
        };
        let tile = TileKey::at(release.state.position);
        published.set_if_neq(PublishedTile(Some(tile)));
        let spawn = kind.spawn(
            key.0,
            viewed(
                &release.state,
                release.orientation.as_ref(),
                health.map(Health::state),
                dying,
                &TickOutcome::default(),
            ),
            release.spawn_data.map_or_else(
                || appearance.look.clone(),
                |data| SpawnLook::Custom { data },
            ),
            release.entries,
        );
        events.push(
            tile,
            subject.id,
            EntityEvent::Spawn(MobReport::Spawn(spawn).into()),
        );
    }
}

fn publish_mob_spawns(
    news: &mut MobNews,
    mobs: &Query<(&Mob, KindValues, &MotionId)>,
    mut entities: Entities<'_, '_>,
    events: &mut TileEvents,
) {
    for entity in news.spawned.drain(..) {
        let Ok((mob, kind, id)) = mobs.get(entity) else {
            continue;
        };
        let Ok(((key, kinematics, rotation), _, _, health, dying, mut published)) =
            entities.get_mut(entity)
        else {
            continue;
        };
        let state = kinematics.state();
        let tile = TileKey::at(state.position);
        published.set_if_neq(PublishedTile(Some(tile)));
        let spawn = kind.spawn(
            key.0,
            viewed(
                &state,
                rotation
                    .map(|rotation| kinematics.orientation(rotation))
                    .as_ref(),
                health.map(Health::state),
                dying,
                &TickOutcome::default(),
            ),
            SpawnLook::Mob(mob.looks.clone()),
            Vec::new(),
        );
        events.push(
            tile,
            id.0,
            EntityEvent::Spawn(MobReport::Spawn(spawn).into()),
        );
    }
}

fn push_strikes(strikes: &[Strike], events: &mut TileEvents) {
    for strike in strikes {
        if let Some(signal) = strike.signal {
            push_signal(events, strike.tile, strike.subject.id, signal);
        }
    }
}

fn push_signal(events: &mut TileEvents, tile: TileKey, id: EntityId, signal: MobSignal) {
    events.push(
        tile,
        id,
        EntityEvent::Data(MobReport::Signal(signal).into()),
    );
}

fn push_move(events: &mut TileEvents, tile: TileKey, id: EntityId, state: MobState) {
    events.push(tile, id, EntityEvent::Move(MobReport::Move(state).into()));
}

fn viewed(
    state: &BodyState,
    orientation: Option<&OrientationState>,
    health: Option<&HealthState>,
    dying: Option<&Dying>,
    outcome: &TickOutcome,
) -> MobState {
    let mut view = MobState {
        position: state.position,
        velocity: state.velocity,
        on_ground: state.flags.on_ground,
        horizontal_collision: state.flags.horizontal_collision,
        vertical_collision: state.flags.vertical_collision,
        bounced: outcome.bounced,
        ..MobState::default()
    };
    if let Some(orientation) = orientation {
        view.yaw = orientation.yaw;
        view.pitch = orientation.pitch;
        view.head_yaw = orientation.head_yaw;
        if let Some(health) = health {
            view.health = health.health;
            view.dying = dying.is_some_and(Dying::died);
        }
    }
    view
}
