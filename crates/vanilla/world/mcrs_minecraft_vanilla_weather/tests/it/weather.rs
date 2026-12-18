use bevy_app::{App, FixedPreUpdate, FixedUpdate, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_dimension_key::registry_keys::{Dimension as DimensionKey, DimensionType};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_channel::DimMail;
use mcrs_minecraft_engine_dimension::{
    Dimension, DimensionLabel, DimensionPlugins, GameRules, HasWeather, RunningDimension,
    RunningDimensions,
};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{GameProfile, PlayerOpLevel, Weather, apply_edit};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::{Bounded, Decode, Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundRemoveEntities,
};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{registry_id, test_registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_weather::{
    ActiveLightningBolts, LIGHTNING_LIFETIME_TICKS, LightningSpawned, VanillaWeatherPlugin,
    WeatherCycle, WeatherPhase,
};
use uuid::Uuid;

fn build_dimension_app_for(
    dim_key: ResourceKeyBuf<DimensionKey>,
    type_name: &str,
    has_weather: bool,
) -> Option<App> {
    let mut host = App::new();
    host.add_plugins((
        CommandPlugin::<VanillaCommands>::new(),
        VanillaWeatherPlugin,
    ));
    host.finish();
    host.cleanup();

    let dim_plugins = host.world_mut().remove_resource::<DimensionPlugins>()?;
    let dim_type = registry_id::<DimensionType>("minecraft:dimension_type", type_name);

    let mut dim = App::new();
    dim.add_message::<OutboundPlayerPacket>();
    dim.init_resource::<GameRules>();
    dim.insert_resource(CurrentRegistries::new(test_registries().clone()));
    let dim_entity = if has_weather {
        dim.world_mut().spawn((Dimension, HasWeather)).id()
    } else {
        dim.world_mut().spawn(Dimension).id()
    };
    dim.insert_resource(DimensionLabel(dim_entity));
    let mut running = RunningDimensions::default();
    running.insert(RunningDimension {
        label: dim_entity,
        key: dim_key.clone(),
        dimension_type: dim_type,
    });
    dim.insert_resource(running);
    dim_plugins.build(&dim_key, dim.main_mut());
    dim.finish();
    dim.cleanup();
    Some(dim)
}

fn spawn_operator(dim: &mut App, session: u64) -> bevy_ecs::entity::Entity {
    dim.world_mut()
        .spawn((
            Player,
            Owner(PlayerSession(session)),
            GameProfile {
                id: Uuid::from_u128(u128::from(session)),
                username: "Op".to_owned(),
                properties: Vec::new(),
            },
            PlayerGameMode(GameMode::Creative),
            Pose::Standing,
            PlayerOpLevel(PlayerOpLevel::GAMEMASTERS),
            Transform {
                translation: DVec3::new(10.0, 64.0, -20.0),
                ..Default::default()
            },
        ))
        .id()
}

fn run_command(dim: &mut App, player: bevy_ecs::entity::Entity, line: &str) -> bool {
    let packet = ServerboundChatCommand {
        command: Bounded(line),
    };
    let mut bytes = Vec::new();
    if packet.encode(&mut bytes).is_err() {
        return false;
    }
    dim.world_mut()
        .trigger(Received::<ServerboundChatCommand<'static>>::new(
            player,
            bytes.into(),
        ));
    dim.world_mut().flush();
    dim.world_mut().run_schedule(FixedPreUpdate);
    true
}

fn drain_packets(dim: &mut App) -> Vec<OutboundPlayerPacket> {
    dim.world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .collect()
}

fn game_events_of(packets: &[OutboundPlayerPacket]) -> Vec<GameEventKind> {
    packets
        .iter()
        .filter_map(|p| match &p.data {
            PacketPayload::GameEvent(ev) => Some(ev.game_event),
            _ => None,
        })
        .collect()
}

fn decode_add_entities(packets: &[OutboundPlayerPacket]) -> Vec<ClientboundAddEntity> {
    let mut out = Vec::new();
    for packet in packets {
        if let PacketPayload::Replication(frames) = &packet.data {
            for frame in frames {
                let mut reader = frame.as_ref();
                if let Ok(id) = VarInt::decode(&mut reader)
                    && id.0 == ClientboundAddEntity::ID
                    && let Ok(add) = ClientboundAddEntity::decode(&mut reader)
                {
                    out.push(add);
                }
            }
        }
    }
    out
}

fn decode_removed_entity_ids(packets: &[OutboundPlayerPacket]) -> Vec<i32> {
    let mut out = Vec::new();
    for packet in packets {
        if let PacketPayload::Replication(frames) = &packet.data {
            for frame in frames {
                let mut reader = frame.as_ref();
                if let Ok(id) = VarInt::decode(&mut reader)
                    && id.0 == ClientboundRemoveEntities::ID
                    && let Ok(removed) = ClientboundRemoveEntities::decode(&mut reader)
                {
                    out.extend(removed.entity_ids.into_iter().map(|id| id.0));
                }
            }
        }
    }
    out
}

fn flush_server_edits(source_dim: &mut App, host: &mut World) {
    let edits = source_dim
        .world_mut()
        .get_resource_mut::<DimMail>()
        .map(|mut mail| std::mem::take(&mut mail.server_edits))
        .unwrap_or_default();
    for edit in edits {
        apply_edit(host, edit);
    }
}

fn mirror_host_weather(host: &World, target_dim: &mut App) {
    if let Some(weather) = host.get_resource::<Weather>().copied() {
        target_dim.insert_resource(weather);
    }
}

fn forward_host_weather(source_dim: &mut App, host: &mut World, target_dim: &mut App) {
    flush_server_edits(source_dim, host);
    mirror_host_weather(host, target_dim);
}

#[test]
fn server_weather_command_emits_game_events_and_lightning_bolt() {
    let mut dim = build_dimension_app_for(OVERWORLD.into(), "minecraft:overworld", true)
        .expect("DimensionPlugins installed");
    let mut cycle = dim.world_mut().resource_mut::<WeatherCycle>();
    cycle.lightning_interval_ticks = 2;
    cycle.lightning_cooldown_ticks = 2;

    let player = spawn_operator(&mut dim, 1);
    assert!(run_command(&mut dim, player, "weather thunder 400"));
    assert_eq!(
        dim.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Thunder
    );

    drain_packets(&mut dim);
    for _ in 0..5 {
        dim.world_mut().run_schedule(FixedUpdate);
    }

    let packets = drain_packets(&mut dim);
    let game_events = game_events_of(&packets);
    assert!(
        game_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::BeginRaining))
    );
    assert!(
        game_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::RainLevelChange(v) if *v > 0.0))
    );
    assert!(
        game_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::ThunderLevelChange(v) if *v > 0.0))
    );

    let bolts = decode_add_entities(&packets);
    let bolt_ids: Vec<i32> = bolts
        .iter()
        .filter(|add| add.kind == EntityType::LightningBolt)
        .map(|add| add.id.0)
        .collect();
    assert!(!bolt_ids.is_empty(), "expected LightningBolt AddEntity");
    let spawned: Vec<LightningSpawned> = dim
        .world_mut()
        .resource_mut::<Messages<LightningSpawned>>()
        .drain()
        .collect();
    assert!(!spawned.is_empty(), "expected LightningSpawned message");

    dim.world_mut()
        .spawn((Player, Owner(PlayerSession(2)), Transform::default()));
    dim.world_mut().run_schedule(Update);
    let join_events = game_events_of(&drain_packets(&mut dim));
    assert!(
        join_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::BeginRaining))
    );
    assert!(
        join_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::RainLevelChange(v) if *v > 0.0))
    );
    assert!(
        join_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::ThunderLevelChange(v) if *v > 0.0))
    );

    dim.world_mut()
        .resource_mut::<GameRules>()
        .set(GameRule::AdvanceWeather, 0);
    assert!(run_command(&mut dim, player, "weather clear 200"));
    assert_eq!(
        dim.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Clear
    );

    drain_packets(&mut dim);
    for _ in 0..LIGHTNING_LIFETIME_TICKS {
        dim.world_mut().run_schedule(FixedUpdate);
    }
    let clear_packets = drain_packets(&mut dim);
    let clear_events = game_events_of(&clear_packets);
    assert!(
        clear_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::EndRaining))
    );
    assert_eq!(dim.world().resource::<WeatherCycle>().rain_level, 0.0);

    let removed = decode_removed_entity_ids(&clear_packets);
    for bolt_id in &bolt_ids {
        assert!(
            removed.contains(bolt_id),
            "expected ClientboundRemoveEntities for bolt {bolt_id}, got {removed:?}"
        );
    }
    assert!(dim.world().resource::<ActiveLightningBolts>().0.is_empty());
}

#[test]
fn weather_command_from_nether_targets_weather_bearing_overworld() {
    let mut nether = build_dimension_app_for(THE_NETHER.into(), "minecraft:the_nether", false)
        .expect("nether app");
    let mut overworld = build_dimension_app_for(OVERWORLD.into(), "minecraft:overworld", true)
        .expect("overworld app");

    let mut host = World::new();
    host.init_resource::<Weather>();

    let nether_op = spawn_operator(&mut nether, 1);
    let _overworld_player = spawn_operator(&mut overworld, 2);

    assert!(run_command(&mut nether, nether_op, "weather rain 600"));
    assert_eq!(
        nether.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Clear,
        "non-weather dimension must not mutate its own WeatherCycle"
    );

    forward_host_weather(&mut nether, &mut host, &mut overworld);
    assert!(host.resource::<Weather>().raining);
    assert!(!host.resource::<Weather>().thundering);

    drain_packets(&mut overworld);
    overworld.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Rain
    );
    assert!(overworld.world().resource::<WeatherCycle>().rain_level > 0.0);
    let rain_events = game_events_of(&drain_packets(&mut overworld));
    assert!(
        rain_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::BeginRaining))
    );

    assert!(run_command(&mut nether, nether_op, "weather thunder 400"));
    forward_host_weather(&mut nether, &mut host, &mut overworld);
    overworld.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Thunder
    );
    assert!(overworld.world().resource::<WeatherCycle>().thunder_level > 0.0);

    assert!(run_command(&mut nether, nether_op, "weather clear 200"));
    forward_host_weather(&mut nether, &mut host, &mut overworld);
    drain_packets(&mut overworld);
    overworld.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Clear
    );
    let clear_events = game_events_of(&drain_packets(&mut overworld));
    assert!(
        clear_events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::EndRaining))
    );
}

#[test]
fn overworld_local_weather_command_does_not_block_later_nether_command_with_same_duration() {
    let mut nether = build_dimension_app_for(THE_NETHER.into(), "minecraft:the_nether", false)
        .expect("nether app");
    let mut overworld = build_dimension_app_for(OVERWORLD.into(), "minecraft:overworld", true)
        .expect("overworld app");
    nether.insert_resource(Weather::default());
    overworld.insert_resource(Weather::default());

    let mut host = World::new();
    host.init_resource::<Weather>();

    let nether_op = spawn_operator(&mut nether, 1);
    let overworld_op = spawn_operator(&mut overworld, 2);

    assert!(run_command(
        &mut overworld,
        overworld_op,
        "weather rain 600"
    ));
    flush_server_edits(&mut overworld, &mut host);
    mirror_host_weather(&host, &mut overworld);
    overworld.world_mut().run_schedule(FixedUpdate);
    overworld.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Rain
    );

    {
        let mut cycle = overworld.world_mut().resource_mut::<WeatherCycle>();
        cycle.rain_ticks = 1;
        cycle.thunder_ticks = 100;
    }
    for _ in 0..5 {
        overworld.world_mut().run_schedule(FixedUpdate);
    }
    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Clear
    );
    assert_eq!(overworld.world().resource::<WeatherCycle>().rain_level, 0.0);

    assert!(run_command(&mut nether, nether_op, "weather rain 600"));
    forward_host_weather(&mut nether, &mut host, &mut overworld);
    drain_packets(&mut overworld);
    overworld.world_mut().run_schedule(FixedUpdate);

    assert_eq!(
        overworld.world().resource::<WeatherCycle>().phase,
        WeatherPhase::Rain,
        "Overworld must enter rain again after Nether runs /weather rain 600"
    );
    assert!(overworld.world().resource::<WeatherCycle>().rain_level > 0.0);
    let events = game_events_of(&drain_packets(&mut overworld));
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, GameEventKind::BeginRaining))
    );
}
