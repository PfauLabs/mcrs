use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{DimPlayerIndex, PlayerSession};
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::dimension_change::DimensionChangeError;
use mcrs_minecraft_engine_player_state::{
    Arrival, ChangeGameMode, EntityTeleportRequest, TeleportRefusal,
};
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_swing::SwingTracker;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerOrderSet;

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerOrder {
    Teleport {
        dimension: ResourceKeyBuf<DimensionKey>,
        arrival: Arrival,
    },
    SetGameMode(GameMode),
    Swing(SwingOrder),
    Hit(Hit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SwingOrder {
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
}

impl SwingOrder {
    #[must_use]
    pub const fn new(hand: Hand, animation: SwingAnimationKind, duration: i32) -> Self {
        Self {
            hand,
            animation,
            duration,
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct OrderedPlayer {
    pub session: PlayerSession,
    pub order: PlayerOrder,
}

pub fn obey(
    world: &mut World,
    player: Entity,
    order: PlayerOrder,
) -> Result<(), DimensionChangeError> {
    match order {
        PlayerOrder::Teleport { dimension, arrival } => EntityTeleportRequest {
            dimension: Some(dimension),
            arrival,
            ..EntityTeleportRequest::to(player, Transform::default())
        }
        .apply(world)
        .map(drop)
        .map_err(DimensionChangeError::Teleport),
        PlayerOrder::SetGameMode(mode) => set_game_mode(world, player, mode),
        PlayerOrder::Swing(order) => swing(world, player, order),
        PlayerOrder::Hit(order) => hit(world, player, order),
    }
}

pub fn set_game_mode(
    world: &mut World,
    player: Entity,
    mode: GameMode,
) -> Result<(), DimensionChangeError> {
    if world.get::<PlayerGameMode>(player).is_none() {
        return Err(DimensionChangeError::NoPlayer);
    }
    world.trigger(ChangeGameMode { player, mode });
    Ok(())
}

pub fn swing(
    world: &mut World,
    player: Entity,
    order: SwingOrder,
) -> Result<(), DimensionChangeError> {
    let entity = world
        .get_entity(player)
        .map_err(|_| DimensionChangeError::NoPlayer)?;
    if !entity.contains::<Player>() {
        return Err(DimensionChangeError::NoPlayer);
    }
    if !entity.contains::<SwingTracker>() {
        return Err(DimensionChangeError::NoSwings);
    }
    world.trigger(SwingPlayer::new(
        player,
        SwingSource::Command,
        order.hand,
        order.animation,
        order.duration,
    ));
    Ok(())
}

fn hit(world: &mut World, player: Entity, hit: Hit) -> Result<(), DimensionChangeError> {
    let entity = world
        .get_entity(player)
        .map_err(|_| DimensionChangeError::NoPlayer)?;
    let (Some(&key), Some(transform)) = (entity.get::<EntityUuid>(), entity.get::<Transform>())
    else {
        return Err(DimensionChangeError::NoPlayer);
    };
    let target = HitTarget {
        entity: player,
        key,
        position: transform.translation,
    };
    world
        .get_resource_mut::<PendingHits>()
        .ok_or(DimensionChangeError::NoHitQueue)?
        .push(target, WriterKey::Command { sequence: 0 }, hit, None);
    Ok(())
}

pub(crate) fn obey_orders(world: &mut World) {
    let Some(mut written) = world.get_resource_mut::<Messages<OrderedPlayer>>() else {
        return;
    };
    let orders: Vec<OrderedPlayer> = written.drain().collect();
    for OrderedPlayer { session, order } in orders {
        let player = world
            .get_resource::<DimPlayerIndex>()
            .and_then(|index| index.0.get(&session).copied());
        let Some(player) = player else {
            tracing::error!(?session, "an order names a player this world does not hold");
            continue;
        };
        match obey(world, player, order) {
            Ok(()) => {}
            Err(error @ DimensionChangeError::Teleport(TeleportRefusal::Cancelled)) => {
                tracing::debug!(?session, "an order did not apply: {error}");
            }
            Err(error) => tracing::error!(?session, "an order did not apply: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::observer::On;
    use bevy_ecs::resource::Resource;
    use bevy_ecs::system::ResMut;

    #[derive(Resource, Default)]
    struct Swings(u32);

    #[test]
    fn a_swing_order_for_a_non_player_is_rejected() {
        let mut app = App::new();
        app.init_resource::<Swings>();
        app.add_observer(|_: On<SwingPlayer>, mut swings: ResMut<Swings>| swings.0 += 1);
        let world = app.world_mut();
        let non_player = world.spawn_empty().id();
        let order = PlayerOrder::Swing(SwingOrder::new(Hand::Main, SwingAnimationKind::Whack, 6));
        assert_eq!(
            obey(world, non_player, order),
            Err(DimensionChangeError::NoPlayer)
        );
        assert_eq!(
            world.resource::<Swings>().0,
            0,
            "a rejected order publishes no swing"
        );
    }
}
