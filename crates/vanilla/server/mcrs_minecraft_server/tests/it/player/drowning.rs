use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use bevy_time::TimeUpdateStrategy;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules, InDimension};
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_engine_mob_effect::MobEffectPlugin;
use mcrs_minecraft_engine_player_state::{FallDistancePlugin, player_network_id};
use mcrs_minecraft_engine_section::WorldViewMut;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::{FallDistance, Transform};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundEntityEvent, ClientboundHurtAnimation,
    ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::AIR_SUPPLY;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundMovePlayerPos,
};
use mcrs_minecraft_server::{
    VanillaDeathMessagesPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaEnvironmentDamagePlugin,
};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_minecraft_volume::BlockVolumeMut;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::BlockPos;

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, Kill, PlayServer, decoded, health_updates, kills, own_decoded};
use crate::support::{give_effect, set_game_mode};

const FEET: DVec3 = DVec3::new(4.5, 64.0, 4.5);

fn fall_distance_plugin(app: &mut App) {
    app.add_plugins(FallDistancePlugin);
}

struct Arena {
    server: PlayServer,
    conn: Entity,
    player: Entity,
}

impl Arena {
    fn start() -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins((
            BirthClockPlugin,
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaDeathMessagesPlugin,
            VanillaEnvironmentDamagePlugin,
            VanillaRespawnPlugin::default(),
        ));
        app.add_dimension_plugin(MobEffectPlugin);
        app.add_dimension_plugin(fall_distance_plugin);
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        let mut server = PlayServer::start(app, &[], 2);
        queue_stone_column(&server, 0, 0);
        let (conn, _) = server.join(Uuid::new_v4(), "diver");
        server.load(conn);
        let (_, player) = server.ticks_to_player(conn, 2, |world, player| {
            world.get_mut::<Transform>(player).unwrap().translation = FEET;
            world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Survival;
            player
        });
        Self {
            server,
            conn,
            player,
        }
    }

    fn set_block(&mut self, pos: BlockPos, block: Block) {
        let player = self.player;
        self.server.at_tick_start(move |world| {
            let state = world.resource::<Blocks>().default_state_of(block.id());
            let dimension = world.get::<InDimension>(player).unwrap().0;
            let mut system_state = bevy_ecs::system::SystemState::<WorldViewMut>::new(world);
            let mut world_view = system_state.get_mut(world).unwrap();
            let mut view = world_view.get_mut(dimension).unwrap();
            view.set_block(pos, state).unwrap();
        });
    }

    fn submerge_eyes(&mut self, block: Block) {
        self.set_block(BlockPos::new(4, 65, 4), block);
        self.set_block(BlockPos::new(4, 66, 4), block);
    }

    fn tick_packets(&mut self, ticks: usize) -> Vec<PacketPayload> {
        self.server.ticks(self.conn, ticks)
    }

    fn tick_air(&mut self, ticks: usize) -> (Vec<PacketPayload>, i16) {
        let player = self.player;
        self.server.ticks_to(self.conn, ticks, move |world| {
            world.get::<Air>(player).unwrap().ticks()
        })
    }

    fn entity_id(&self) -> i32 {
        player_network_id(self.server.session_of(self.conn).unwrap())
    }

    fn set_air(&mut self, ticks: i16) {
        let player = self.player;
        self.server.at_tick_start(move |world| {
            world.entity_mut(player).insert(Air::new(ticks));
        });
    }
}

fn air_updates(packets: &[PacketPayload]) -> Vec<i32> {
    own_decoded::<ClientboundSetEntityData>(packets)
        .filter_map(|data| {
            data.metadata.0.iter().find_map(|entry| {
                (entry.index == AIR_SUPPLY).then_some(match entry.value {
                    MetaDataValue::VarInt(value) => value.0,
                    _ => unreachable!("air supply metadata must be VarInt"),
                })
            })
        })
        .collect()
}

fn has_drown_event(packets: &[PacketPayload], entity_id: i32) -> bool {
    decoded::<ClientboundEntityEvent>(packets)
        .iter()
        .any(|event| {
            event.entity_id == entity_id && event.entity_status == ClientboundEntityEvent::DROWN
        })
}

fn has_damage_event(packets: &[PacketPayload], entity_id: i32) -> bool {
    decoded::<ClientboundDamageEvent>(packets)
        .iter()
        .any(|event| event.entity_id.0 == entity_id)
}

#[test]
fn the_fall_distance_of_a_player_follows_the_fluid_around_it() {
    let cases = [
        (Block::Air, 64, false, 4.5),
        (Block::Water, 64, false, 0.0),
        (Block::Water, 63, false, 0.0),
        (Block::Lava, 64, false, 2.25),
        (Block::BubbleColumn, 64, false, 0.0),
        (Block::Air, 64, true, 0.0),
    ];
    for (block, y, flying, expected) in cases {
        let mut arena = Arena::start();
        arena.set_block(BlockPos::new(4, y, 4), block);
        let player = arena.player;
        let (_, pending) = arena.server.ticks_to(arena.conn, 2, move |world| {
            host_app::pending_teleport(world, player).map(|(id, _)| id)
        });
        if let Some(id) = pending {
            arena.server.queue(
                arena.conn,
                &ServerboundAcceptTeleportation {
                    teleport_id: VarInt(id),
                    position: FEET.into(),
                    look: Look::default(),
                },
            );
            let _ = arena.tick_packets(2);
        }
        arena.server.at_tick_start(move |world| {
            world.entity_mut(player).insert(PlayerFlying(flying));
            world.get_mut::<FallDistance>(player).unwrap().0 = 4.0;
        });
        arena.server.queue(
            arena.conn,
            &ServerboundMovePlayerPos {
                position: (FEET - DVec3::Y * 0.5).into(),
                flags: MoveFlags::new(),
            },
        );
        let (_, fallen) = arena.server.ticks_to(arena.conn, 3, move |world| {
            world.get::<FallDistance>(player).unwrap().0
        });
        assert_eq!(fallen, expected, "{block:?} at y {y}, flying: {flying}");
    }
}

#[test]
fn the_air_supply_of_a_player_drains_and_refills() {
    survival_player_drowns_after_320_ticks_and_refills_out_of_water();
    bubble_column_immunity_and_gamerule_control_drowning();
    water_breathing_protects_for_each_tick_of_its_duration();
    air_refills_in_a_column_that_is_not_loaded();
    a_frozen_game_still_drains_player_air();
    oxygen_bonus_reduces_air_drain_probability_and_keeps_refill();
}

fn survival_player_drowns_after_320_ticks_and_refills_out_of_water() {
    let mut arena = Arena::start();
    let entity_id = arena.entity_id();
    arena.submerge_eyes(Block::Water);

    let (first_319, air) = arena.tick_air(319);
    assert_eq!(air, -19);
    assert_eq!(air_updates(&first_319).last().copied(), Some(-19));
    assert!(!has_drown_event(&first_319, entity_id));
    assert!(health_updates(&first_319).is_empty());

    let (tick_320, air) = arena.tick_air(1);
    assert_eq!(air, 0);
    assert_eq!(air_updates(&tick_320), vec![0]);
    assert!(has_drown_event(&tick_320, entity_id));
    assert!(has_damage_event(&tick_320, entity_id));
    assert_eq!(health_updates(&tick_320), vec![18.0]);
    assert!(
        !tick_320.iter().any(|packet| matches!(
            packet,
            PacketPayload::HurtAnimation(ClientboundHurtAnimation { .. })
        )),
        "drowning carries no_knockback so HurtAnimation must not be sent"
    );

    let (next_hit, air) = arena.tick_air(20);
    assert_eq!(air, 0);
    assert!(has_drown_event(&next_hit, entity_id));
    assert_eq!(health_updates(&next_hit), vec![16.0]);

    arena.submerge_eyes(Block::Air);
    let (refill_one, air) = arena.tick_air(1);
    assert_eq!(air, 4);
    assert_eq!(air_updates(&refill_one), vec![4]);
    let (_, air) = arena.tick_air(74);
    assert_eq!(air, 300);

    arena.submerge_eyes(Block::Water);
    arena.set_air(-19);
    let death_packets = arena.tick_packets(201);
    assert_eq!(
        kills(&death_packets),
        vec![Kill {
            id: entity_id,
            message: Text::translate("death.attack.drown", vec![Text::text("diver")]),
        }]
    );
    arena.server.queue(
        arena.conn,
        &mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientCommand {
            action: mcrs_minecraft_protocol_serverbound::serverbound::ClientCommandAction::PerformRespawn,
        },
    );
    arena.submerge_eyes(Block::Air);
    let (_, air) = arena.tick_air(2);
    assert_eq!(air, 300, "respawn resets air supply to 300");
}

fn bubble_column_immunity_and_gamerule_control_drowning() {
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    let (_, air) = arena.tick_air(40);
    assert_eq!(air, 260);

    arena.set_block(BlockPos::new(4, 65, 4), Block::BubbleColumn);
    let (_, air) = arena.tick_air(10);
    assert_eq!(air, 300);

    arena.submerge_eyes(Block::Water);
    for mode in [GameMode::Creative, GameMode::Spectator] {
        set_game_mode(&arena.server, arena.player, mode);
        arena.set_air(200);
        let (_, air) = arena.tick_air(5);
        assert_eq!(air, 220, "{mode:?} must refill air underwater");
    }

    set_game_mode(&arena.server, arena.player, GameMode::Survival);
    arena.set_air(0);
    arena.server.at_tick_start(|world| {
        world
            .resource_mut::<GameRules>()
            .set(GameRule::DrowningDamage, 0);
    });
    let entity_id = arena.entity_id();
    let (packets, air) = arena.tick_air(20);
    assert_eq!(air, 0);
    assert!(health_updates(&packets).is_empty());
    assert!(has_drown_event(&packets, entity_id));
    assert!(air_updates(&packets).contains(&-19));
}

fn water_breathing_protects_for_each_tick_of_its_duration() {
    const DURATION: u32 = 5;
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    give_effect(
        &arena.server,
        arena.player,
        MobEffect::WaterBreathing,
        0,
        DURATION,
    );

    let (_, air) = arena.tick_air(DURATION as usize);
    assert_eq!(air, 300);
    let (_, air) = arena.tick_air(1);
    assert_eq!(air, 299);
}

fn air_refills_in_a_column_that_is_not_loaded() {
    let mut arena = Arena::start();
    let player = arena.player;
    arena.set_air(100);
    arena.server.at_tick_start(move |world| {
        world.get_mut::<Transform>(player).unwrap().translation = FEET + DVec3::X * 4096.0;
    });
    let (_, air) = arena.tick_air(1);
    assert_eq!(air, 104);
}

fn a_frozen_game_still_drains_player_air() {
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    let (_, air) = arena.tick_air(5);
    assert_eq!(air, 295);

    arena.server.freeze();
    let (_, air) = arena.tick_air(10);
    assert_eq!(air, 285);
}

fn oxygen_bonus_reduces_air_drain_probability_and_keeps_refill() {
    let mut arena = Arena::start();
    let entity_id = arena.entity_id();
    let player = arena.player;
    arena.server.at_tick_start(move |world| {
        world.trigger(AttributeEdit::instance(
            player,
            Attribute::OxygenBonus,
            InstanceEdit::Put(InstanceModifier::new(
                "test:respiration".parse().unwrap(),
                3.0,
                ModifierOperation::AddValue,
                ModifierKind::Transient,
            )),
        ));
    });
    let (_, bonus) = arena.server.ticks_to(arena.conn, 1, move |world| {
        world
            .get::<Attributes>(player)
            .and_then(|attributes| attributes.instances().value(Attribute::OxygenBonus))
    });
    assert_eq!(bonus, Some(3.0));

    arena.submerge_eyes(Block::Water);
    let (packets, remaining) = arena.tick_air(320);
    assert!(
        remaining > 150 && remaining < 300,
        "oxygen_bonus=3.0 should slow drain, remaining={remaining}"
    );
    assert!(health_updates(&packets).is_empty());
    assert!(!has_drown_event(&packets, entity_id));

    arena.submerge_eyes(Block::Air);
    let (_, air) = arena.tick_air(1);
    assert_eq!(air, (remaining + 4).min(300));
}
