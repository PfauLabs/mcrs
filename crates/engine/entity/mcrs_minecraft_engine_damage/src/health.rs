use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::query::QueryData;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_damage::{
    DamageSource, DamageTags, DamageTypeRules, DyingState, HealthState, HitRecordState, HurtBy,
    HurtTimersState,
};
use mcrs_minecraft_engine_entity::Player;

#[derive(Component, Debug, PartialEq)]
#[require(
    HurtTimers = HurtTimers::new(HurtTimersState::default()),
    HitRecord = HitRecord::new(HitRecordState::default()),
)]
#[component(on_insert = follow_inserted_health)]
pub struct Health {
    state: HealthState,
}

impl Health {
    pub(crate) const fn new(state: HealthState) -> Self {
        Self { state }
    }

    #[must_use]
    pub const fn state(&self) -> &HealthState {
        &self.state
    }

    #[must_use]
    pub const fn has_health(&self) -> bool {
        self.state.has_health()
    }
}

#[derive(Component, Debug, PartialEq)]
#[component(on_insert = track_inserted_timers)]
pub struct HurtTimers {
    state: HurtTimersState,
}

impl HurtTimers {
    pub(crate) const fn new(state: HurtTimersState) -> Self {
        Self { state }
    }

    #[must_use]
    pub const fn state(&self) -> &HurtTimersState {
        &self.state
    }
}

#[derive(Component, Debug, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct Dying {
    state: DyingState,
    cause: DyingCause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DyingCause {
    Death,
    NoHealth,
}

impl Dying {
    pub(crate) const fn new(state: DyingState, cause: DyingCause) -> Self {
        Self { state, cause }
    }

    #[must_use]
    pub const fn state(&self) -> &DyingState {
        &self.state
    }

    #[must_use]
    pub const fn died(&self) -> bool {
        matches!(self.cause, DyingCause::Death)
    }

    pub(crate) const fn with_state(&self, state: DyingState) -> Self {
        Self {
            state,
            cause: self.cause,
        }
    }
}

#[derive(Component, Debug, PartialEq, Eq)]
pub struct HitRecord {
    state: HitRecordState,
    hurt_by: Option<HurtBy>,
}

impl HitRecord {
    pub(crate) const fn new(state: HitRecordState) -> Self {
        Self {
            state,
            hurt_by: None,
        }
    }

    #[must_use]
    pub const fn state(&self) -> &HitRecordState {
        &self.state
    }

    #[must_use]
    pub const fn hurt_by(&self) -> Option<HurtBy> {
        self.hurt_by
    }
}

pub(crate) fn follow_health(
    mut commands: Commands,
    work: &mut TimerWork,
    target: Entity,
    list: TimerList,
    health: &HealthState,
    timers: &HurtTimersState,
    dying: Option<&Dying>,
) {
    match dying_change(health.has_health(), dying.is_some()) {
        DyingChange::Remove => {
            commands.entity(target).remove::<Dying>();
        }
        DyingChange::Insert => {
            commands
                .entity(target)
                .insert(Dying::new(DyingState::default(), DyingCause::Death));
        }
        DyingChange::Keep => {}
    }
    if needs_timer_work(health, timers) {
        work.add(target, list);
    }
}

fn follow_inserted_health(mut world: DeferredWorld, context: HookContext) {
    let Ok(entity) = world.get_entity(context.entity) else {
        return;
    };
    let Some(health) = entity.get::<Health>() else {
        return;
    };
    match dying_change(health.has_health(), entity.contains::<Dying>()) {
        DyingChange::Remove => {
            world
                .commands()
                .entity(context.entity)
                .try_remove::<Dying>();
        }
        DyingChange::Insert => {
            world
                .commands()
                .entity(context.entity)
                .try_insert(Dying::new(DyingState::default(), DyingCause::NoHealth));
        }
        DyingChange::Keep => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DyingChange {
    Remove,
    Insert,
    Keep,
}

const fn dying_change(has_health: bool, dying: bool) -> DyingChange {
    match (has_health, dying) {
        (true, true) => DyingChange::Remove,
        (false, false) => DyingChange::Insert,
        (true, false) | (false, true) => DyingChange::Keep,
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct HealthParts {
    health: &'static mut Health,
    timers: &'static mut HurtTimers,
    record: &'static mut HitRecord,
    pub(crate) dying: Option<&'static Dying>,
    pub(crate) player: Option<&'static Player>,
}

#[derive(Clone, Copy)]
pub(crate) struct HealthSnapshot {
    pub(crate) health: HealthState,
    pub(crate) timers: HurtTimersState,
    pub(crate) record: HitRecordState,
}

impl HealthPartsItem<'_, '_> {
    pub(crate) fn load(&self) -> HealthSnapshot {
        HealthSnapshot {
            health: *self.health.state(),
            timers: *self.timers.state(),
            record: *self.record.state(),
        }
    }

    pub(crate) fn note_attacker(
        &mut self,
        types: &DamageTypeRules,
        source: &DamageSource,
        tick: u64,
    ) {
        let Some(attacker) = source.cause.causing else {
            return;
        };
        if types
            .tags(source.damage_type)
            .contains(DamageTags::NO_ANGER)
        {
            return;
        }
        self.record
            .reborrow()
            .map_unchanged(|record| &mut record.hurt_by)
            .set_if_neq(Some(HurtBy { attacker, tick }));
    }

    pub(crate) fn store(&mut self, next: &HealthSnapshot) {
        self.health.set_if_neq(Health::new(next.health));
        self.timers.set_if_neq(HurtTimers::new(next.timers));
        self.record
            .reborrow()
            .map_unchanged(|record| &mut record.state)
            .set_if_neq(next.record);
    }
}

const fn needs_timer_work(health: &HealthState, timers: &HurtTimersState) -> bool {
    timers.is_counting() || !health.has_health()
}

fn track_inserted_timers(mut world: DeferredWorld, context: HookContext) {
    let Ok(entity) = world.get_entity(context.entity) else {
        return;
    };
    let (Some(health), Some(timers)) = (entity.get::<Health>(), entity.get::<HurtTimers>()) else {
        return;
    };
    if !needs_timer_work(health.state(), timers.state()) {
        return;
    }
    let list = TimerList::of(entity.get::<Player>());
    if let Some(mut work) = world.get_resource_mut::<TimerWork>() {
        work.add(context.entity, list);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerList {
    Players,
    Others,
}

impl TimerList {
    pub(crate) const fn of(player: Option<&Player>) -> Self {
        match player {
            Some(_) => Self::Players,
            None => Self::Others,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct TimerWork {
    others: WorkList,
    players: WorkList,
    merged: Vec<Entity>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkList {
    entities: Vec<Entity>,
    sorted: usize,
}

impl TimerWork {
    pub(crate) fn add(&mut self, entity: Entity, list: TimerList) {
        match list {
            TimerList::Players => self.players.entities.push(entity),
            TimerList::Others => self.others.entities.push(entity),
        }
    }

    pub(crate) fn has_others(&self) -> bool {
        !self.others.entities.is_empty()
    }

    pub(crate) fn has_players(&self) -> bool {
        !self.players.entities.is_empty()
    }

    pub(crate) fn others(&mut self) -> &mut WorkList {
        self.others.deduplicate(&mut self.merged);
        &mut self.others
    }

    pub(crate) fn players(&mut self) -> &mut WorkList {
        self.players.deduplicate(&mut self.merged);
        &mut self.players
    }
}

impl WorkList {
    pub(crate) fn iter(&self) -> impl Iterator<Item = Entity> {
        self.entities.iter().copied()
    }

    fn deduplicate(&mut self, merged: &mut Vec<Entity>) {
        let Some((carried, added)) = self.entities.split_at_mut_checked(self.sorted) else {
            return;
        };
        if added.is_empty() {
            return;
        }
        added.sort_unstable();
        merged.clear();
        let mut carried = carried.iter().copied().peekable();
        let mut added = added.iter().copied().peekable();
        loop {
            let next = match (carried.peek(), added.peek()) {
                (Some(&left), Some(&right)) if right < left => added.next(),
                (Some(_), _) => carried.next(),
                (None, _) => added.next(),
            };
            let Some(next) = next else {
                break;
            };
            if merged.last() != Some(&next) {
                merged.push(next);
            }
        }
        core::mem::swap(&mut self.entities, merged);
        self.sorted = self.entities.len();
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&Entity) -> bool) {
        self.entities.retain(keep);
        self.sorted = self.entities.len();
    }
}
