use crate::MinecraftEntity;
use crate::client_view_distance::clamp_view_distance;
use crate::enter_level_packets::LevelResources;
use crate::minecraft_entity::EntityBundle;
use crate::op_level::AnnouncedOpLevel;
use crate::persistence;
use crate::persistence::PersistedSnapshotExt;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query, Res, SystemSet, With};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PlayerInfoEntry, to};
use mcrs_minecraft_engine_column_lifecycle::SimulationDistance;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeId, GameRules, InDimension};
use mcrs_minecraft_engine_entity::{Player, Rotation, Transform};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_player_state::{
    LevelState, ListedGameMode, PlayerFileState, SentAbilities, TeleportSync, level_info_packets,
    player_network_id,
};
use mcrs_minecraft_engine_session::{Owner, PlayerViewDistance, SentChunkView};
use mcrs_minecraft_engine_shared::{
    DefaultGameMode, DefaultOpLevel, GameProfile, InboundPlayerSpawn, OpLevelAnnounced, OpList,
    PersistedSnapshot, PlayerEnteredWorld, PlayerFlying, PlayerOpLevel, SavedSpawn, SpawnOverride,
};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLogin, ClientboundPlayerAbilities,
};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource::ResourceKeyBuf;
use tracing::{debug, info};

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct AnnounceJoin;

#[derive(Bundle, Default)]
struct PlayerBundle {
    teleport_state: TeleportSync,
    view_distance: PlayerViewDistance,
    game_mode: PlayerGameMode,
    ability_speeds: AbilitySpeeds,
    sent_abilities: SentAbilities,
    flying: PlayerFlying,
    op_level: PlayerOpLevel,
    listed_game_mode: ListedGameMode,
    announced_op_level: AnnouncedOpLevel,
    file_state: PlayerFileState,
    marker: Player,
}

const VIEW_DISTANCE_FALLBACK: u8 = 2;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InboundPlayerSpawnSet;

#[expect(
    clippy::too_many_lines,
    reason = "one join writes the entity, its snapshot and its packets in the order the client reads them"
)]
pub(crate) fn consume_inbound_player_spawn(
    mut reader: MessageReader<InboundPlayerSpawn>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
    dims: Query<(Entity, &ResourceKeyBuf<DimensionKey>, &DimensionTypeId), With<Dimension>>,
    mut commands: Commands,
    simulation_distance: Res<SimulationDistance>,
    default_game_mode: Res<DefaultGameMode>,
    spawn_override: Option<Res<SpawnOverride>>,
    ops: Res<OpList>,
    default_op_level: Res<DefaultOpLevel>,
    mut announced_levels: MessageWriter<OpLevelAnnounced>,
    mut entered: MessageWriter<PlayerEnteredWorld>,
    level: LevelState,
    entry: LevelResources,
    game_rules: Option<Res<GameRules>>,
    saved_spawn: Option<Res<SavedSpawn>>,
) {
    for spawn in reader.read() {
        let Some((dim, dim_key, dimension_type)) = dims.iter().next() else {
            continue;
        };
        let Some(profile) = spawn.snapshot.profile() else {
            tracing::error!(session = ?spawn.session, "the join snapshot has no profile; the player is not spawned");
            continue;
        };
        let transform = join_transform(&spawn.snapshot, saved_spawn.as_deref());
        let client_info = spawn.snapshot.client_info();
        let view_distance = spawn.snapshot.view_distance().map_or_else(
            || PlayerViewDistance {
                distance: clamp_view_distance(
                    client_info
                        .as_ref()
                        .map_or(VIEW_DISTANCE_FALLBACK, |info| info.view_distance),
                ),
                ..Default::default()
            },
            |view| PlayerViewDistance {
                distance: clamp_view_distance(view.distance),
                ..view
            },
        );
        let op_level = ops.level_of(&profile.id, *default_op_level);
        let arrival = Arrival::absolute(transform);
        let mut teleport_state = TeleportSync::default();
        let login_teleport_id = teleport_state.sent(arrival.transform, level.game_time());
        let new_entity = spawn_player_entity(
            commands.reborrow(),
            spawn,
            dim,
            arrival.transform,
            view_distance,
            op_level,
            default_game_mode.0,
            profile.clone(),
        );
        commands.entity(new_entity).insert(teleport_state);
        if let Some(info) = client_info {
            commands.entity(new_entity).insert(info);
        }
        let session = spawn.session;
        let wire_id = player_network_id(session);
        let spawn_pos = arrival.transform.translation;

        info!(
            "{} logged in with entity id {wire_id} in {dim_key} at ({:.2}, {:.2}, {:.2})",
            profile.username, spawn_pos.x, spawn_pos.y, spawn_pos.z
        );
        debug!(
            player = wire_id,
            ?session,
            "emit_play_login: emitting play ClientboundLogin for newly-materialized in-dim entity"
        );

        packet_writer.write(to(
            session,
            login_packet(
                spawn,
                wire_id,
                PlayerSpawnInfo::new(dimension_type.0, dim_key.clone(), default_game_mode.0),
                view_distance.distance,
                simulation_distance.horizontal,
                game_rules
                    .as_deref()
                    .is_none_or(|rules| !rules.is_on(GameRule::ImmediateRespawn)),
            ),
        ));
        packet_writer.write(to(
            session,
            PacketPayload::PlayerInfoUpdate {
                entry: PlayerInfoEntry {
                    player_uuid: profile.id,
                    username: profile.username.clone(),
                    game_mode: default_game_mode.0,
                    listed: true,
                },
            },
        ));
        entry.entry_packets(session, op_level, |packet| {
            packet_writer.write(packet);
        });
        let joined = spawn.snapshot.clone();
        let position = arrival.position_packet(login_teleport_id);
        let level_info = level.level_info();
        let spawns_in_air = spawn_override.is_some();
        let default_mode = default_game_mode.0;
        commands.queue(move |world: &mut World| {
            persistence::apply_join_snapshot(world, new_entity, &joined);
            let abilities =
                join_abilities(world, new_entity, spawns_in_air).unwrap_or_else(|| {
                    tracing::error!(
                        ?session,
                        "the joined player has no abilities; the client gets those of the default game mode"
                    );
                    ClientboundPlayerAbilities::new(
                        default_mode,
                        AbilitySpeeds::default(),
                        default_mode.always_flies(),
                    )
                });
            world.write_message(to(session, PacketPayload::PlayerPosition(position)));
            world.write_message(to(session, PacketPayload::PlayerAbilities(abilities)));
            level_info_packets(session, level_info, |packet| {
                world.write_message(packet);
            });
        });
        announced_levels.write(OpLevelAnnounced {
            player: new_entity,
            session,
            level: op_level,
        });
        entered.write(PlayerEnteredWorld { player: new_entity });
    }
}

fn join_transform(snapshot: &PersistedSnapshot, saved_spawn: Option<&SavedSpawn>) -> Transform {
    if let Some(transform) = snapshot.transform() {
        return transform;
    }
    let [x, y, z] = saved_spawn.map_or([0; 3], |spawn| spawn.0.pos);
    let [yaw, pitch] = snapshot.rotation().ok().flatten().unwrap_or_default();
    Transform {
        translation: DVec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5),
        rotation: Rotation::new(yaw, pitch),
    }
}

fn join_abilities(
    world: &mut World,
    player: Entity,
    spawns_in_air: bool,
) -> Option<ClientboundPlayerAbilities> {
    let mut player = world.get_entity_mut(player).ok()?;
    let mode = player.get::<PlayerGameMode>()?.0;
    let speeds = *player.get::<AbilitySpeeds>()?;
    let mut flying = player.get_mut::<PlayerFlying>()?;
    let packet = ClientboundPlayerAbilities::new(mode, speeds, spawns_in_air || flying.0);
    flying.set_if_neq(PlayerFlying(packet.flying));
    player.insert(SentAbilities::from(&packet));
    Some(packet)
}

fn login_packet(
    spawn: &InboundPlayerSpawn,
    wire_id: i32,
    player_spawn_info: PlayerSpawnInfo,
    view_distance: u8,
    simulation_distance: u8,
    show_death_screen: bool,
) -> PacketPayload {
    PacketPayload::PlayerLogin(ClientboundLogin {
        player_id: wire_id,
        hardcore: false,
        dimensions: spawn.dimensions.to_vec(),
        max_players: VarInt(100),
        chunk_radius: VarInt(i32::from(view_distance)),
        simulation_distance: VarInt(i32::from(simulation_distance)),
        reduced_debug_info: false,
        show_death_screen,
        do_limited_crafting: false,
        player_spawn_info,
        online_mode: false,
        enforces_secure_chat: false,
    })
}

fn spawn_player_entity(
    mut commands: Commands<'_, '_>,
    spawn: &InboundPlayerSpawn,
    dim: Entity,
    transform: Transform,
    view_distance: PlayerViewDistance,
    op_level: PlayerOpLevel,
    game_mode: GameMode,
    profile: GameProfile,
) -> Entity {
    commands
        .spawn((
            EntityBundle {
                minecraft_entity: MinecraftEntity,
                dimension: InDimension(dim),
                transform,
                uuid: EntityUuid(profile.id),
            },
            PlayerBundle {
                game_mode: PlayerGameMode(game_mode),
                op_level,
                listed_game_mode: ListedGameMode(game_mode),
                announced_op_level: AnnouncedOpLevel(op_level),
                view_distance,
                ..Default::default()
            },
            SentChunkView::default(),
            AnnounceJoin,
            Owner(spawn.session),
            profile,
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
    use mcrs_minecraft_engine_bus::GameTime;
    use mcrs_minecraft_engine_player_state::GameModePlugin;
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_engine_shared::PersistedRegistry;
    use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
    use mcrs_minecraft_player_file_fixtures::test_profile;
    use mcrs_minecraft_resource_id::Id;
    use mcrs_minecraft_save::PlayerDat;

    const GROUNDED: ClientboundPlayerAbilities = ClientboundPlayerAbilities {
        invulnerable: false,
        flying: false,
        may_fly: false,
        instant_build: false,
        flying_speed: 0.2,
        walking_speed: 0.3,
    };
    const CREATIVE: ClientboundPlayerAbilities = ClientboundPlayerAbilities {
        invulnerable: true,
        may_fly: true,
        instant_build: true,
        ..GROUNDED
    };
    const SPECTATOR: ClientboundPlayerAbilities = ClientboundPlayerAbilities {
        invulnerable: true,
        flying: true,
        may_fly: true,
        ..GROUNDED
    };

    struct Case {
        name: &'static str,
        default_mode: GameMode,
        saved_mode: GameMode,
        saved_flying: bool,
        saved_fly_speed: f32,
        spawn_override: Option<DVec3>,
        unreadable_uuid: bool,
        expected: ClientboundPlayerAbilities,
    }

    impl Case {
        const fn saved(
            name: &'static str,
            mode: GameMode,
            saved_flying: bool,
            expected: ClientboundPlayerAbilities,
        ) -> Self {
            Self {
                name,
                default_mode: mode,
                saved_mode: mode,
                saved_flying,
                saved_fly_speed: 0.2,
                spawn_override: None,
                unreadable_uuid: false,
                expected,
            }
        }
    }

    fn join_app(case: &Case) -> App {
        let mut app = App::new();
        app.add_plugins((
            persistence::PlayerPersistencePlugin,
            crate::PlayerFlowPlugin,
            GameModePlugin,
        ))
        .add_message::<InboundPlayerSpawn>()
        .add_message::<OutboundPlayerPacket>()
        .insert_resource(SimulationDistance::default())
        .insert_resource(DefaultGameMode(case.default_mode))
        .insert_resource(OpList::default())
        .insert_resource(DefaultOpLevel::default())
        .insert_resource(GameTime::default());
        if let Some(pos) = case.spawn_override {
            app.insert_resource(SpawnOverride(pos));
        }
        app.world_mut().spawn((
            Dimension,
            OVERWORLD.to_buf(),
            DimensionTypeId(Id::checked(0, 1).unwrap()),
        ));
        app
    }

    fn snapshot(case: &Case, registry: &PersistedRegistry) -> PersistedSnapshot {
        let mut abilities = NbtCompound::new();
        abilities.put_byte("flying", i8::from(case.saved_flying));
        abilities.put_float("flySpeed", case.saved_fly_speed);
        abilities.put_float("walkSpeed", 0.3);
        let mut dat = PlayerDat::default();
        dat.root.put("abilities", NbtTag::Compound(abilities));
        dat.root
            .put("playerGameType", NbtTag::Int(case.saved_mode.id()));
        if case.unreadable_uuid {
            dat.root.put_string("UUID", "not four ints".to_owned());
        }
        let mut snapshot =
            PersistedSnapshot::from_dat(&dat, registry, std::path::Path::new("player.dat"))
                .unwrap();
        snapshot.insert_profile(&test_profile());
        snapshot
    }

    #[test]
    fn cmd_gm_007_the_join_tells_the_abilities_that_the_player_has() {
        let cases = [
            Case::saved(
                "creative in flight",
                GameMode::Creative,
                true,
                ClientboundPlayerAbilities {
                    flying: true,
                    ..CREATIVE
                },
            ),
            Case::saved("creative on foot", GameMode::Creative, false, CREATIVE),
            Case::saved("survival in flight", GameMode::Survival, true, GROUNDED),
            Case::saved("adventure in flight", GameMode::Adventure, true, GROUNDED),
            Case::saved("spectator on foot", GameMode::Spectator, false, SPECTATOR),
            Case {
                default_mode: GameMode::Survival,
                ..Case::saved(
                    "creative in flight, survival by default",
                    GameMode::Creative,
                    true,
                    ClientboundPlayerAbilities {
                        flying: true,
                        ..CREATIVE
                    },
                )
            },
            Case {
                spawn_override: Some(DVec3::new(0.0, 80.0, 0.0)),
                ..Case::saved(
                    "creative on foot, spawn override",
                    GameMode::Creative,
                    false,
                    ClientboundPlayerAbilities {
                        flying: true,
                        ..CREATIVE
                    },
                )
            },
            Case {
                saved_fly_speed: f32::NAN,
                ..Case::saved(
                    "a flying speed that is not finite",
                    GameMode::Creative,
                    false,
                    ClientboundPlayerAbilities {
                        flying_speed: 0.05,
                        ..CREATIVE
                    },
                )
            },
            Case {
                default_mode: GameMode::Survival,
                unreadable_uuid: true,
                ..Case::saved(
                    "a file that fails before the game mode",
                    GameMode::Creative,
                    true,
                    ClientboundPlayerAbilities {
                        flying_speed: 0.05,
                        walking_speed: 0.1,
                        ..GROUNDED
                    },
                )
            },
        ];
        for case in &cases {
            let mut app = join_app(case);
            let snapshot = snapshot(case, app.world().resource::<PersistedRegistry>());
            app.world_mut().write_message(InboundPlayerSpawn {
                session: PlayerSession(1),
                snapshot,
                dimensions: std::sync::Arc::from([OVERWORLD.to_buf()]),
            });
            app.update();

            let told: Vec<ClientboundPlayerAbilities> = app
                .world_mut()
                .resource_mut::<Messages<OutboundPlayerPacket>>()
                .drain()
                .filter_map(|packet| match packet.data {
                    PacketPayload::PlayerAbilities(abilities) => Some(abilities),
                    _ => None,
                })
                .collect();
            assert!(!told.is_empty(), "{}", case.name);
            assert!(
                told.iter().all(|told| *told == case.expected),
                "{}: {told:?}",
                case.name
            );
            let flying = app
                .world_mut()
                .query_filtered::<&PlayerFlying, With<Player>>()
                .single(app.world())
                .unwrap();
            assert_eq!(*flying, PlayerFlying(case.expected.flying), "{}", case.name);
        }
    }
}
