use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_health::{Health, LifeReset};

pub(crate) fn forget_attackers(
    time: Res<GameTime>,
    index: Res<EntityIndex>,
    records: Query<(Entity, &HurtBy)>,
    attackers: Query<Option<&Health>>,
    mut commands: Commands,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    let next_think = now.saturating_add(1);
    for (entity, &hurt_by) in &records {
        let alive = index
            .get(hurt_by.attacker)
            .and_then(|attacker| attackers.get(attacker).ok())
            .is_some_and(|health| health.is_none_or(Health::has_health));
        if hurt_by.has_expired(alive, next_think) {
            commands.entity(entity).try_remove::<HurtBy>();
        }
    }
}

pub(crate) fn forget_attacker_of_old_life(
    reset: On<LifeReset>,
    records: Query<(), With<HurtBy>>,
    mut commands: Commands,
) {
    if records.contains(reset.player) {
        commands.entity(reset.player).try_remove::<HurtBy>();
    }
}
