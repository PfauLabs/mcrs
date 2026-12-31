use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::query::{Has, QueryData};
use bevy_ecs::system::Commands;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_damage::{DyingState, HealthState, HitRecordState, HurtTimersState};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_entity_value::ShownHealth;

use crate::timer_work::{TimerList, TimerWork};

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
}

impl HitRecord {
    pub(crate) const fn new(state: HitRecordState) -> Self {
        Self { state }
    }

    #[must_use]
    pub const fn state(&self) -> &HitRecordState {
        &self.state
    }
}

pub(crate) fn stated_amount(amount: f32) -> Option<f32> {
    amount.is_finite().then(|| amount.max(0.0))
}

pub(crate) fn follow_health(
    mut commands: Commands,
    work: &mut TimerWork,
    target: Entity,
    list: TimerList,
    health: &HealthState,
    timers: &HurtTimersState,
    change: DyingChange,
) {
    match change {
        DyingChange::Remove => {
            commands.entity(target).try_remove::<Dying>();
        }
        DyingChange::Insert => {
            commands
                .entity(target)
                .try_insert(Dying::new(DyingState::default(), DyingCause::Death));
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
    match DyingChange::of(entity.contains::<Dying>(), health.has_health()) {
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
pub(crate) enum DyingChange {
    Remove,
    Insert,
    Keep,
}

impl DyingChange {
    pub(crate) const fn between(previous: &HealthState, next: &HealthState) -> Self {
        Self::of(!previous.has_health(), next.has_health())
    }

    const fn of(dying: bool, has_health: bool) -> Self {
        match (dying, has_health) {
            (true, true) => Self::Remove,
            (false, false) => Self::Insert,
            (true, false) | (false, true) => Self::Keep,
        }
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct HealthParts {
    health: &'static mut Health,
    timers: &'static mut HurtTimers,
    record: &'static mut HitRecord,
    pub(crate) player: Option<&'static Player>,
    pub(crate) shows_health: Has<ShownHealth>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthSnapshot {
    pub health: HealthState,
    pub timers: HurtTimersState,
    pub record: HitRecordState,
}

impl HealthSnapshot {
    pub(crate) fn full(max_health: f32) -> Self {
        Self {
            health: HealthState::new(max_health),
            timers: HurtTimersState::default(),
            record: HitRecordState::default(),
        }
    }

    const fn of(health: &Health, timers: &HurtTimers, record: &HitRecord) -> Self {
        Self {
            health: *health.state(),
            timers: *timers.state(),
            record: *record.state(),
        }
    }
}

impl HealthPartsReadOnlyItem<'_, '_> {
    pub(crate) fn load(&self) -> HealthSnapshot {
        HealthSnapshot::of(self.health, self.timers, self.record)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    Changed,
    Same,
}

impl HealthPartsItem<'_, '_> {
    pub(crate) fn load(&self) -> HealthSnapshot {
        HealthSnapshot::of(&self.health, &self.timers, &self.record)
    }

    pub(crate) fn store(&mut self, next: &HealthSnapshot) -> Stored {
        self.record.set_if_neq(HitRecord::new(next.record));
        let health = self.health.set_if_neq(Health::new(next.health));
        let timers = self.timers.set_if_neq(HurtTimers::new(next.timers));
        if health || timers {
            Stored::Changed
        } else {
            Stored::Same
        }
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
