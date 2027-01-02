use std::path::Path;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Query};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_cells::DimCells;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, WorldSave};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_flow::InboundPlayerSpawnSet;
use mcrs_minecraft_engine_player_state::ChangeGameMode;
use mcrs_minecraft_engine_shared::{
    InboundPlayerDespawn, PersistedRegistry, PersistedSnapshot, PlayerFlying,
};
use mcrs_minecraft_game_mode::{AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_file_fixtures::temp_world_dir;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerAbilities;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChatCommand, ServerboundClientCommand,
    ServerboundPlayerAbilities,
};
use mcrs_minecraft_save::read_player_dat;
use mcrs_minecraft_server::{
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaLandedFlightPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_minecraft_wire::Bounded;

use crate::command::commands::land_stone_column;
use crate::host_app::{self, Arrival, PlayServer};

const PLAYER: Uuid = Uuid::from_u128(1);

fn flying(world: &mut World) -> PlayerFlying {
    *world.query::<&PlayerFlying>().single(world).unwrap()
}

fn player(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .unwrap()
}

fn change_mode_at(server: &PlayServer, height: f64, mode: GameMode) {
    server.at_tick_start(move |world| {
        let player = player(world);
        world.get_mut::<Transform>(player).unwrap().translation =
            DVec3::new(8.5, 64.0 + height, 8.5);
        world.trigger(ChangeGameMode { player, mode });
    });
}

#[test]
fn a_flight_survives_a_rejoin_and_stops_on_death_or_near_the_ground() {
    a_creative_player_that_leaves_in_flight_joins_in_flight();
    pld_rst_002_a_creative_player_that_dies_in_flight_respawns_on_foot();
    cmd_gm_003_a_change_to_creative_near_the_ground_stops_the_flight();
    cmd_gm_007_each_change_in_one_tick_applies_to_the_flight();
    cmd_gm_003_a_change_from_a_plugin_system_stops_the_flight_near_the_ground();
}

fn a_creative_player_that_leaves_in_flight_joins_in_flight() {
    for in_flight in [true, false] {
        let dir = temp_world_dir().unwrap();
        let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
        let save = WorldSave(dir.clone());
        server.at_tick_start(move |world| world.insert_resource(save));
        let (anchor, _) = server.join(PLAYER, "player");
        server.send(anchor, &ServerboundPlayerAbilities { flying: true });
        server.send(anchor, &ServerboundPlayerAbilities { flying: in_flight });
        let session = server.session_of(anchor).unwrap();
        let dim = server.dim;
        server.submit_to(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
        server.ticks_all(2);
        server
            .app
            .world_mut()
            .resource_mut::<DimCells>()
            .request_save_all();
        server.ticks_all(1);
        let dat = read_player_dat(&dir, PLAYER)
            .unwrap()
            .expect("the leave writes the player file");

        let registry = server.app.world().resource::<PersistedRegistry>();
        let file = PersistedSnapshot::from_dat(dat, registry, Path::new("player.dat")).unwrap();
        let arrival = Arrival {
            uuid: PLAYER,
            name: "player",
            position: DVec3::new(8.5, 64.0, 8.5),
            view_distance: 2,
        };
        let anchor = host_app::admit_with_file(&mut server.app, dim, &arrival, &file);
        let (sent, flying) = server.ticks_to(anchor, 3, flying);
        let told: Vec<ClientboundPlayerAbilities> = sent
            .into_iter()
            .filter_map(|packet| match packet {
                PacketPayload::PlayerAbilities(abilities) => Some(abilities),
                _ => None,
            })
            .collect();

        assert_eq!(
            told,
            [ClientboundPlayerAbilities {
                invulnerable: true,
                flying: in_flight,
                may_fly: true,
                instant_build: true,
                flying_speed: 0.05,
                walking_speed: 0.1,
            }]
        );
        assert_eq!(flying, PlayerFlying(in_flight));
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn pld_rst_002_a_creative_player_that_dies_in_flight_respawns_on_foot() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
    ));
    let mut server = PlayServer::start(app, &[(PLAYER, 2)], 0);
    server.at_tick_start(|world| land_stone_column(world, 0, 0));
    let (anchor, _) = server.join(PLAYER, "player");
    server.queue(anchor, &ServerboundPlayerAbilities { flying: true });
    let (_, before) = server.ticks_to(anchor, 2, flying);
    assert_eq!(before, PlayerFlying(true));

    server.send(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    server.queue(
        anchor,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    let (sent, after) = server.ticks_to(anchor, 2, flying);

    assert!(
        sent.iter()
            .any(|packet| matches!(packet, PacketPayload::Respawn(_))),
        "{sent:?}"
    );
    assert_eq!(after, PlayerFlying(false));
}

fn cmd_gm_003_a_change_to_creative_near_the_ground_stops_the_flight() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaLandedFlightPlugin));
    let mut server = PlayServer::start(app, &[], 0);
    server.at_tick_start(|world| land_stone_column(world, 0, 0));
    let (anchor, _) = server.join(PLAYER, "player");
    for (height, flies) in [(0.0, false), (0.9, false), (1.0, true), (10.0, true)] {
        let mut told = Vec::new();
        let mut flight = None;
        for mode in [GameMode::Spectator, GameMode::Creative] {
            change_mode_at(&server, height, mode);
            let (sent, flying) = server.ticks_to(anchor, 1, flying);
            flight = Some(flying);
            told.extend(sent.into_iter().filter_map(|packet| match packet {
                PacketPayload::PlayerAbilities(abilities) => Some(abilities),
                _ => None,
            }));
        }
        let expected =
            [(GameMode::Spectator, true), (GameMode::Creative, flies)].map(|(mode, flying)| {
                ClientboundPlayerAbilities::new(mode, AbilitySpeeds::default(), flying)
            });
        assert_eq!(told, expected, "{height} blocks above the ground");
        assert_eq!(
            flight,
            Some(PlayerFlying(flies)),
            "{height} blocks above the ground"
        );
    }
}

fn cmd_gm_007_each_change_in_one_tick_applies_to_the_flight() {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    let (anchor, _) = server.join(PLAYER, "player");
    server.queue(anchor, &ServerboundPlayerAbilities { flying: true });
    let (_, before) = server.ticks_to(anchor, 2, flying);
    assert_eq!(before, PlayerFlying(true));

    server.at_tick_start(|world| {
        let player = player(world);
        for mode in [GameMode::Survival, GameMode::Creative] {
            world.trigger(ChangeGameMode { player, mode });
        }
    });
    let (sent, after) = server.ticks_to(anchor, 1, flying);
    let told: Vec<ClientboundPlayerAbilities> = sent
        .into_iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerAbilities(abilities) => Some(abilities),
            _ => None,
        })
        .collect();

    assert_eq!(
        told,
        [ClientboundPlayerAbilities::new(
            GameMode::Creative,
            AbilitySpeeds::default(),
            false
        )]
    );
    assert_eq!(after, PlayerFlying(false));
}

#[derive(Clone)]
struct SpectatorsLeavePlugin;

impl Plugin for SpectatorsLeavePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, spectators_leave.after(InboundPlayerSpawnSet));
    }
}

fn spectators_leave(players: Query<(Entity, &PlayerGameMode)>, mut commands: Commands) {
    for (player, mode) in &players {
        if mode.always_flies() {
            commands.trigger(ChangeGameMode {
                player,
                mode: GameMode::Creative,
            });
        }
    }
}

fn cmd_gm_003_a_change_from_a_plugin_system_stops_the_flight_near_the_ground() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaLandedFlightPlugin));
    app.add_dimension_plugin(SpectatorsLeavePlugin);
    let mut server = PlayServer::start(app, &[], 0);
    server.at_tick_start(|world| land_stone_column(world, 0, 0));
    let (anchor, _) = server.join(PLAYER, "player");
    for (height, flies) in [(0.0, false), (10.0, true)] {
        change_mode_at(&server, height, GameMode::Spectator);
        let (_, (mode, flight)) = server.ticks_to(anchor, 1, |world| {
            let player = player(world);
            let mode = world.get::<PlayerGameMode>(player).copied();
            (mode, flying(world))
        });
        assert_eq!(mode, Some(PlayerGameMode(GameMode::Creative)));
        assert_eq!(
            flight,
            PlayerFlying(flies),
            "{height} blocks above the ground"
        );
    }
}
