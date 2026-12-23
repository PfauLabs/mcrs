use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_math::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundRemoveEntities, ClientboundSetEntityData,
    ClientboundSetExperience, ClientboundTakeItemEntity,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChatCommand, ServerboundClientCommand, ServerboundPlayerLoaded,
};
use mcrs_minecraft_server::{
    VanillaDeathMessagesPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaExperiencePlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_experience::{ExperienceOrb, ExperienceSpawnRequest};
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};

const FEET: DVec3 = DVec3::new(4.5, 64.0, 4.5);

struct Arena {
    server: PlayServer,
    conn: Entity,
    player: Entity,
    session: mcrs_minecraft_engine_session::PlayerSession,
}

impl Arena {
    fn start() -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins((
            CommandPlugin::<VanillaCommands>::new(),
            VanillaCommandsPlugin,
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaDeathMessagesPlugin,
            VanillaExperiencePlugin,
            VanillaRespawnPlugin::default(),
        ));
        let mut server = PlayServer::start_in(
            app,
            &[("minecraft:overworld", "minecraft:overworld")],
            &[],
            2,
        );
        load_stone_column(&mut server);
        let (conn, _) = server.join(Uuid::new_v4(), "xp_player");
        let session = server.session_of(conn).unwrap();
        server.queue(conn, &ServerboundPlayerLoaded);
        let _ = server.ticks_all(2);
        let player = server.player(conn);
        server
            .world()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = FEET;
        server.world().get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Survival;
        Self {
            server,
            conn,
            player,
            session,
        }
    }

    fn spawn_orb(&mut self, position: DVec3, amount: i32, split: bool) {
        self.server
            .world()
            .resource_mut::<Messages<ExperienceSpawnRequest>>()
            .write(ExperienceSpawnRequest {
                position,
                direction: DVec3::ZERO,
                amount,
                source: BirthSource::Block(BlockPos::new(4, 64, 4)),
                split,
            });
    }

    fn tick_packets(&mut self, ticks: usize) -> Vec<PacketPayload> {
        let packets = self.server.ticks_all(ticks);
        host_app::sent_to(self.session, packets)
    }

    fn state(&mut self) -> PlayerFileState {
        self.server
            .world()
            .get::<PlayerFileState>(self.player)
            .unwrap()
            .clone()
    }
}

fn experience_packets(packets: &[PacketPayload]) -> Vec<ClientboundSetExperience> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::SetExperience(xp) => Some(*xp),
            _ => None,
        })
        .collect()
}

fn spawned_orb_values(packets: &[PacketPayload]) -> Vec<i32> {
    let mut orb_ids = Vec::new();
    let mut values = Vec::new();
    for (id, body) in host_app::replicated(packets) {
        let mut rest: &[u8] = &body;
        if id == ClientboundAddEntity::ID
            && let Ok(spawn) = ClientboundAddEntity::decode(&mut rest)
            && spawn.kind == EntityType::ExperienceOrb
        {
            orb_ids.push(spawn.id.0);
        } else if id == ClientboundSetEntityData::ID
            && let Ok(data) = ClientboundSetEntityData::decode(&mut rest)
            && orb_ids.contains(&data.entity_id.0)
        {
            for entry in data.metadata.0 {
                if entry.index == 8
                    && let MetaDataValue::VarInt(value) = entry.value
                {
                    values.push(value.0);
                }
            }
        }
    }
    values
}

fn take_and_remove_order(packets: &[PacketPayload]) -> Vec<&'static str> {
    let mut order = Vec::new();
    for (id, _) in host_app::replicated(packets) {
        if id == ClientboundTakeItemEntity::ID {
            order.push("take");
        } else if id == ClientboundRemoveEntities::ID {
            order.push("remove");
        }
    }
    order
}

#[test]
fn join_initializes_seed_and_pickup_syncs_experience_and_packets() {
    let mut arena = Arena::start();
    assert_ne!(arena.state().xp_seed, 0);

    arena.spawn_orb(FEET, 7, false);
    let spawn_tick = arena.tick_packets(1);
    assert_eq!(spawned_orb_values(&spawn_tick), vec![7]);

    let pickup_tick = arena.tick_packets(1);
    let packets: Vec<_> = spawn_tick.into_iter().chain(pickup_tick).collect();
    assert_eq!(take_and_remove_order(&packets), vec!["take", "remove"]);
    let xp = experience_packets(&packets);
    assert_eq!(
        xp.last().copied(),
        Some(ClientboundSetExperience {
            experience_progress: 0.0,
            experience_level: VarInt(1),
            total_experience: VarInt(7),
        })
    );
    let state = arena.state();
    assert_eq!((state.xp_level, state.xp_total, state.score), (1, 7, 7));
}

#[test]
fn take_delay_spaces_pickups_two_ticks_apart() {
    let mut arena = Arena::start();
    arena.spawn_orb(FEET, 3, false);
    arena.spawn_orb(FEET, 3, false);
    let _ = arena.tick_packets(1);

    let first_take = arena.tick_packets(1);
    assert_eq!(arena.state().xp_total, 3);
    assert_eq!(experience_packets(&first_take).len(), 1);

    let wait_tick = arena.tick_packets(1);
    assert_eq!(
        arena.state().xp_total,
        3,
        "take delay must block pickup on T+1"
    );
    assert!(experience_packets(&wait_tick).is_empty());

    let second_take = arena.tick_packets(1);
    assert_eq!(
        arena.state().xp_total,
        6,
        "second pickup succeeds on T+2 after take delay expires"
    );
    assert_eq!(experience_packets(&second_take).len(), 1);
}

#[test]
fn orbs_are_attracted_toward_a_player_within_eight_blocks() {
    let mut arena = Arena::start();
    let start = FEET + DVec3::new(4.0, 0.0, 0.0);
    arena.spawn_orb(start, 1, false);
    let _ = arena.tick_packets(1);
    let orb = arena
        .server
        .world()
        .query_filtered::<Entity, bevy_ecs::query::With<ExperienceOrb>>()
        .single(arena.server.world())
        .unwrap();
    let before_x = arena
        .server
        .world()
        .get::<Body>(orb)
        .unwrap()
        .state()
        .position
        .x;
    let _ = arena.tick_packets(5);
    let after_x = arena
        .server
        .world()
        .get::<Body>(orb)
        .unwrap()
        .state()
        .position
        .x;
    assert!(
        after_x < before_x,
        "orb must move toward player: before={before_x} after={after_x}"
    );
}

#[test]
fn block_break_drops_xp_and_respects_block_drops_gamerule() {
    let mut arena = Arena::start();
    let diamond_ore = arena
        .server
        .world()
        .resource::<Blocks>()
        .default_state_of(Block::DiamondOre.id());
    arena
        .server
        .world()
        .resource_mut::<Messages<BlockBroken>>()
        .write(BlockBroken {
            at: BlockPos::new(6, 64, 6),
            state: diamond_ore,
            left: BlockStateId::AIR,
            other: None,
            harvests: true,
            breaker: arena.player,
        });
    let packets = arena.tick_packets(2);
    let values = spawned_orb_values(&packets);
    assert!(
        !values.is_empty(),
        "breaking diamond ore in survival must spawn XP orbs"
    );

    arena
        .server
        .world()
        .resource_mut::<GameRules>()
        .set(GameRule::BlockDrops, 0);
    arena
        .server
        .world()
        .resource_mut::<Messages<BlockBroken>>()
        .write(BlockBroken {
            at: BlockPos::new(7, 64, 6),
            state: diamond_ore,
            left: BlockStateId::AIR,
            other: None,
            harvests: true,
            breaker: arena.player,
        });
    let suppressed = arena.tick_packets(2);
    assert!(
        spawned_orb_values(&suppressed).is_empty(),
        "block_drops = false suppresses block XP drops"
    );
}

#[test]
fn death_drops_xp_and_respects_keep_inventory_and_respawn_reset() {
    let mut arena = Arena::start();
    {
        let mut state = arena
            .server
            .world()
            .get_mut::<PlayerFileState>(arena.player)
            .unwrap();
        state.xp_level = 10;
        state.xp_total = 160;
        state.xp_progress = 0.5;
        state.score = 160;
    }
    let _ = arena.tick_packets(1);
    let seed_before = arena.state().xp_seed;
    assert_ne!(seed_before, 0);

    arena.server.queue(
        arena.conn,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let death_packets = arena.tick_packets(3);
    let dropped_sum: i32 = spawned_orb_values(&death_packets).into_iter().sum();
    assert_eq!(dropped_sum, 70, "level 10 drops min(10*7, 100) = 70 XP");

    arena.server.queue(
        arena.conn,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    let respawn_packets = arena.tick_packets(3);
    let after_respawn = arena.state();
    assert_eq!(
        (
            after_respawn.xp_level,
            after_respawn.xp_total,
            after_respawn.xp_progress,
            after_respawn.score
        ),
        (0, 0, 0.0, 0),
        "respawn without keep_inventory resets XP"
    );
    assert_eq!(
        after_respawn.xp_seed, seed_before,
        "respawn preserves xp_seed"
    );
    assert_eq!(
        experience_packets(&respawn_packets).last().copied(),
        Some(ClientboundSetExperience {
            experience_progress: 0.0,
            experience_level: VarInt(0),
            total_experience: VarInt(0),
        })
    );

    let mut arena_keep = Arena::start();
    arena_keep
        .server
        .world()
        .resource_mut::<GameRules>()
        .set(GameRule::KeepInventory, 1);
    {
        let mut state = arena_keep
            .server
            .world()
            .get_mut::<PlayerFileState>(arena_keep.player)
            .unwrap();
        state.xp_level = 12;
        state.xp_total = 200;
    }
    arena_keep
        .server
        .world()
        .resource_mut::<Messages<Died>>()
        .write(Died {
            target: arena_keep.player,
            position: FEET,
            source: mcrs_minecraft_damage::DamageSource::of(0),
        });
    let keep_packets = arena_keep.tick_packets(2);
    assert!(spawned_orb_values(&keep_packets).is_empty());
}

#[test]
fn selector_reads_player_experience_level() {
    let mut arena = Arena::start();
    arena
        .server
        .world()
        .get_mut::<PlayerFileState>(arena.player)
        .unwrap()
        .xp_level = 5;
    arena.server.queue(
        arena.conn,
        &ServerboundChatCommand {
            command: Bounded("list"),
        },
    );
    let _ = arena.tick_packets(1);
    let levels: Vec<i32> = arena
        .server
        .world()
        .resource::<mcrs_minecraft_command_context::CommandTargets>()
        .players
        .iter()
        .map(|player| player.xp_level)
        .collect();
    assert_eq!(levels, vec![5]);
}
