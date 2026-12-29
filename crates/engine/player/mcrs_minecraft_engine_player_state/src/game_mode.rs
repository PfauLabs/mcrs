use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_health::{Health, Revived};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{AnnounceOpLevel, PlayerFlying, PlayerOpLevel};
use mcrs_minecraft_engine_tab_list::TabPlayerChanges;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities,
};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChangeGameMode, ServerboundPlayerAbilities,
};

#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct ListedGameMode(pub GameMode);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SentAbilities {
    pub speeds: AbilitySpeeds,
    pub flying: PlayerFlying,
}

impl From<&ClientboundPlayerAbilities> for SentAbilities {
    fn from(packet: &ClientboundPlayerAbilities) -> Self {
        Self {
            speeds: AbilitySpeeds {
                flying: packet.flying_speed,
                walking: packet.walking_speed,
            },
            flying: PlayerFlying(packet.flying),
        }
    }
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeGameMode {
    #[event_target]
    pub player: Entity,
    pub mode: GameMode,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameModeChanged {
    #[event_target]
    pub player: Entity,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GameModeSendSet;

pub struct GameModePlugin;

impl Plugin for GameModePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TabPlayerChanges>();
        app.add_observer(change_game_mode)
            .add_observer(handle_change_game_mode)
            .add_observer(handle_player_abilities)
            .add_observer(reset_revived_abilities);
        app.configure_sets(Update, GameModeSendSet.after(AnnounceOpLevel));
        app.add_systems(Update, send_abilities.in_set(GameModeSendSet));
    }
}

fn change_game_mode(
    change: On<ChangeGameMode>,
    mut players: Query<(&mut PlayerGameMode, &mut PlayerFlying)>,
    mut commands: Commands,
) {
    let &ChangeGameMode { player, mode } = change.event();
    let Ok((mut current, mut flying)) = players.get_mut(player) else {
        return;
    };
    if !current.set_if_neq(PlayerGameMode(mode)) {
        return;
    }
    let flies = mode.flying_after_change(flying.0);
    flying.set_if_neq(PlayerFlying(flies));
    commands.trigger(GameModeChanged { player });
}

fn handle_change_game_mode(
    event: On<Received<ServerboundChangeGameMode>>,
    players: Query<(&PlayerOpLevel, Option<&Health>), With<Owner>>,
    mut commands: Commands,
) {
    let Some(pkt) = event.packet() else {
        return;
    };
    let Ok((op_level, health)) = players.get(event.entity) else {
        return;
    };
    if health.is_some_and(|health| !health.has_health()) {
        return;
    }
    if op_level.clamped() < PlayerOpLevel::GAMEMASTERS {
        tracing::warn!(
            "player {:?} tried to change game mode to {:?} without permission",
            event.entity,
            pkt.mode
        );
        return;
    }
    commands.trigger(ChangeGameMode {
        player: event.entity,
        mode: pkt.mode,
    });
}

fn handle_player_abilities(
    event: On<Received<ServerboundPlayerAbilities>>,
    mut players: Query<
        (
            &PlayerGameMode,
            &mut PlayerFlying,
            &mut SentAbilities,
            Option<&Health>,
        ),
        With<Owner>,
    >,
) {
    let Some(pkt) = event.packet() else {
        return;
    };
    if let Ok((mode, mut flying, sent, health)) = players.get_mut(event.entity)
        && health.is_none_or(Health::has_health)
    {
        let accepted = PlayerFlying(pkt.flying && Abilities::new(mode.0).may_fly);
        flying.set_if_neq(accepted);
        sent.map_unchanged(|sent| &mut sent.flying)
            .set_if_neq(accepted);
    }
}

fn reset_revived_abilities(
    revived: On<Revived>,
    mut players: Query<(
        &PlayerGameMode,
        &mut AbilitySpeeds,
        &mut SentAbilities,
        &mut PlayerFlying,
    )>,
) {
    let Ok((mode, mut speeds, mut sent, mut flying)) = players.get_mut(revived.player) else {
        return;
    };
    speeds.set_if_neq(AbilitySpeeds::default());
    flying.set_if_neq(PlayerFlying(mode.always_flies()));
    let packet = ClientboundPlayerAbilities::new(mode.0, *speeds, flying.0);
    sent.set_if_neq(SentAbilities::from(&packet));
}

fn send_abilities(
    mut players: Populated<
        (
            Entity,
            &PlayerGameMode,
            &mut ListedGameMode,
            &AbilitySpeeds,
            &mut SentAbilities,
            &mut PlayerFlying,
            &Owner,
        ),
        Or<(
            Changed<PlayerGameMode>,
            Changed<AbilitySpeeds>,
            Changed<PlayerFlying>,
        )>,
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut changes: ResMut<TabPlayerChanges>,
) {
    for (player, mode, listed, &speeds, mut sent, mut flying, &Owner(session)) in &mut players {
        let mode_changed = listed
            .map_unchanged(|listed| &mut listed.0)
            .set_if_neq(mode.0);
        let packet = ClientboundPlayerAbilities::new(mode.0, speeds, flying.0);
        flying.set_if_neq(PlayerFlying(packet.flying));
        let abilities_changed = sent.set_if_neq(SentAbilities::from(&packet));
        if !mode_changed && !abilities_changed {
            continue;
        }
        if mode_changed {
            changes.note(player);
            writer.write(to(
                session,
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::ChangeGameMode(mode.0),
                }),
            ));
        }
        writer.write(to(session, PacketPayload::PlayerAbilities(packet)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use mcrs_minecraft_engine_health::InitialHealth;
    use mcrs_minecraft_engine_health::spawn_health;
    use mcrs_minecraft_engine_session::PlayerSession;

    #[test]
    fn pld_dev_009_the_game_mode_request_of_a_dead_operator_changes_nothing() {
        for (health, mode) in [(20.0, GameMode::Creative), (0.0, GameMode::Survival)] {
            let mut app = App::new();
            app.add_plugins(GameModePlugin);
            let world = app.world_mut();
            let player = world
                .spawn((
                    Owner(PlayerSession(1)),
                    PlayerOpLevel(PlayerOpLevel::MAX),
                    PlayerGameMode(GameMode::Survival),
                    PlayerFlying(false),
                ))
                .id();
            spawn_health(world.commands().entity(player), InitialHealth::new(health));
            world.flush();

            world.trigger(Received::<ServerboundChangeGameMode>::new(
                player,
                vec![1].into(),
            ));
            world.flush();

            assert_eq!(
                world.get::<PlayerGameMode>(player),
                Some(&PlayerGameMode(mode)),
                "health {health}"
            );
        }
    }

    #[test]
    fn pld_dev_008_a_dead_player_does_not_start_to_fly() {
        for (health, flying) in [(20.0, true), (0.0, false)] {
            let mut app = App::new();
            app.add_plugins(GameModePlugin);
            let world = app.world_mut();
            let player = world
                .spawn((
                    Owner(PlayerSession(1)),
                    PlayerGameMode(GameMode::Creative),
                    PlayerFlying(false),
                    SentAbilities::default(),
                ))
                .id();
            spawn_health(world.commands().entity(player), InitialHealth::new(health));
            world.flush();

            world.trigger(Received::<ServerboundPlayerAbilities>::new(
                player,
                vec![2].into(),
            ));
            world.flush();

            assert_eq!(
                world.get::<PlayerFlying>(player),
                Some(&PlayerFlying(flying)),
                "health {health}"
            );
        }
    }
}
