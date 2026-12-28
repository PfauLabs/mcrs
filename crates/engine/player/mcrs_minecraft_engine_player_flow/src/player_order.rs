use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::{DimPlayerIndex, Owner, PlayerSession};
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::dimension_change::DimensionChangeError;
use mcrs_minecraft_engine_player_state::{Arrival, ChangeGameMode, PlayerRequest, TeleportSync};
use mcrs_minecraft_engine_player_swing::{PlayerSwing, SwingPlayer, SwingSource};

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerOrder {
    Teleport(TeleportOrder),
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

#[derive(Clone, Debug, PartialEq)]
pub struct TeleportOrder {
    pub to: ResourceKeyBuf<DimensionKey>,
    pub arrival: Arrival,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeleportOrdered {
    #[event_target]
    pub player: Entity,
}

#[derive(Message, Clone, Debug)]
pub struct OrderedPlayer {
    pub session: PlayerSession,
    pub order: PlayerOrder,
}

#[derive(Resource, Default)]
pub struct DepartureRequests(Vec<DepartureRequest>);

pub(crate) struct DepartureRequest {
    pub(crate) player: Entity,
    pub(crate) to: ResourceKeyBuf<DimensionKey>,
    pub(crate) arrival: Arrival,
}

impl DepartureRequests {
    pub fn destination(&self, player: Entity) -> Option<&ResourceKeyBuf<DimensionKey>> {
        self.0
            .iter()
            .find(|request| request.player == player)
            .map(|request| &request.to)
    }

    pub fn players(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().map(|request| request.player)
    }

    fn set(&mut self, request: DepartureRequest) {
        self.cancel(request.player);
        self.0.push(request);
    }

    fn cancel(&mut self, player: Entity) {
        self.0.retain(|request| request.player != player);
    }

    pub(crate) fn take(&mut self) -> Vec<DepartureRequest> {
        std::mem::take(&mut self.0)
    }
}

pub fn obey(
    world: &mut World,
    player: Entity,
    order: PlayerOrder,
) -> Result<(), DimensionChangeError> {
    match order {
        PlayerOrder::Teleport(order) => teleport(world, player, order),
        PlayerOrder::SetGameMode(mode) => set_game_mode(world, player, mode),
        PlayerOrder::Swing(order) => swing(world, player, order),
        PlayerOrder::Hit(order) => hit(world, player, order),
    }
}

pub fn teleport(
    world: &mut World,
    player: Entity,
    TeleportOrder { to, arrival }: TeleportOrder,
) -> Result<(), DimensionChangeError> {
    let here = world
        .query_filtered::<&ResourceKeyBuf<DimensionKey>, With<Dimension>>()
        .single(world)
        .map_err(|_| DimensionChangeError::NoDimension)?
        == &to;
    if !here {
        world
            .get_resource_or_init::<DepartureRequests>()
            .set(DepartureRequest {
                player,
                to,
                arrival,
            });
        world.trigger(TeleportOrdered { player });
        return Ok(());
    }
    if let Some(mut requests) = world.get_resource_mut::<DepartureRequests>() {
        requests.cancel(player);
    }
    let entity = world
        .get_entity(player)
        .map_err(|_| DimensionChangeError::NoPlayer)?;
    if !(entity.contains::<Owner>() && entity.contains::<Transform>()) {
        return Err(DimensionChangeError::NoPlayer);
    }
    if !entity.contains::<TeleportSync>() {
        return Err(DimensionChangeError::NoArrivalState);
    }
    world.write_message(PlayerRequest::place(player, arrival));
    world.trigger(TeleportOrdered { player });
    Ok(())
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
    if !entity.contains::<PlayerSwing>() {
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

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "an order goes through the world-level player API, which a command and a plugin also call"
    )
)]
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
        if let Err(error) = obey(world, player, order) {
            tracing::error!(?session, "an order did not apply: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::observer::On;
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
