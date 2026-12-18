use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::{DimPlayerIndex, Owner, PlayerSession};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::dimension_change::{Arrival, DimensionChangeError};
use mcrs_minecraft_engine_bus::{GameTime, PacketPayload};
use mcrs_minecraft_engine_player_state::{PlayerFileState, TeleportState};
use mcrs_minecraft_engine_player_swing::{PlayerSwing, SwingPlayer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExperienceOrder {
    AddPoints(i32),
    AddLevels(i32),
    SetPoints(i32),
    SetLevels(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerOrder {
    Teleport(TeleportOrder),
    SetGameMode(GameMode),
    Swing(SwingOrder),
    Experience(ExperienceOrder),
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
        PlayerOrder::Experience(order) => update_experience(world, player, order),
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
        return Ok(());
    }
    if let Some(mut requests) = world.get_resource_mut::<DepartureRequests>() {
        requests.cancel(player);
    }
    let now = world
        .get_resource::<GameTime>()
        .copied()
        .unwrap_or_default();
    let mut entity = world
        .get_entity_mut(player)
        .map_err(|_| DimensionChangeError::NoPlayer)?;
    let Some(&Owner(session)) = entity.get::<Owner>() else {
        return Err(DimensionChangeError::NoPlayer);
    };
    let Some(mut transform) = entity.get_mut::<Transform>() else {
        return Err(DimensionChangeError::NoPlayer);
    };
    transform.set_if_neq(arrival.transform);
    let teleport_id = entity
        .get_mut::<TeleportState>()
        .map(|mut state| state.sent(arrival.transform, now))
        .ok_or(DimensionChangeError::NoArrivalState)?;
    let position = arrival.position_packet(teleport_id);
    world.write_message(mcrs_minecraft_engine_bus::to(
        session,
        PacketPayload::PlayerPosition(position),
    ));
    if let Some(look_at) = arrival.look_at {
        world.write_message(mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::PlayerLookAt(look_at),
        ));
    }
    Ok(())
}

pub fn set_game_mode(
    world: &mut World,
    player: Entity,
    mode: GameMode,
) -> Result<(), DimensionChangeError> {
    let mut current = world
        .get_mut::<PlayerGameMode>(player)
        .ok_or(DimensionChangeError::NoPlayer)?;
    current.set_if_neq(PlayerGameMode(mode));
    Ok(())
}

pub fn update_experience(
    world: &mut World,
    player: Entity,
    order: ExperienceOrder,
) -> Result<(), DimensionChangeError> {
    let mut state = world
        .get_mut::<PlayerFileState>(player)
        .ok_or(DimensionChangeError::NoPlayer)?;
    match order {
        ExperienceOrder::AddPoints(points) => state.give_experience_points(points),
        ExperienceOrder::AddLevels(levels) => state.give_experience_levels(levels),
        ExperienceOrder::SetPoints(points) => {
            let _ = state.set_experience_points(points);
        }
        ExperienceOrder::SetLevels(level) => state.set_experience_levels(level),
    }
    Ok(())
}

pub fn swing(
    world: &mut World,
    player: Entity,
    order: SwingOrder,
) -> Result<(), DimensionChangeError> {
    if world.get::<PlayerSwing>(player).is_none() {
        return Err(DimensionChangeError::NoPlayer);
    }
    let mut messages = world
        .get_resource_mut::<Messages<SwingPlayer>>()
        .ok_or(DimensionChangeError::NoSwingMessages)?;
    messages.write(SwingPlayer::command(
        player,
        order.hand,
        order.animation,
        order.duration,
    ));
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

    #[test]
    fn a_swing_order_for_a_non_player_is_rejected() {
        let mut app = App::new();
        app.add_message::<SwingPlayer>();
        let world = app.world_mut();
        let non_player = world.spawn_empty().id();
        let order = PlayerOrder::Swing(SwingOrder::new(Hand::Main, SwingAnimationKind::Whack, 6));
        assert_eq!(
            obey(world, non_player, order),
            Err(DimensionChangeError::NoPlayer)
        );
        assert!(
            world.resource::<Messages<SwingPlayer>>().is_empty(),
            "a rejected order publishes no swing"
        );
    }
}
