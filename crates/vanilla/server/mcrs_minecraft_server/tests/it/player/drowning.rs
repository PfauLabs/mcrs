use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use bevy_time::TimeUpdateStrategy;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules, InDimension};
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_engine_mob_effect::MobEffectPlugin;
use mcrs_minecraft_engine_player_state::{FallDistancePlugin, TeleportSync, player_network_id};
use mcrs_minecraft_engine_section::WorldViewMut;
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::{FallDistance, Transform};
use mcrs_minecraft_protocol::VarInt;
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
use mcrs_voxel::BlockPos;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, Kill, PlayServer, decoded, health_updates, kills, own_decoded};

pub(crate) const FEET: DVec3 = DVec3::new(4.5, 64.0, 4.5);

fn fall_distance_plugin(app: &mut App) {
    app.add_plugins(FallDistancePlugin);
}

pub(crate) struct Arena {
    pub(crate) server: PlayServer,
    pub(crate) conn: Entity,
    pub(crate) player: Entity,
}

impl Arena {
    fn start() -> Self {
        Self::start_with(|app| {
            app.add_plugins(VanillaEnvironmentDamagePlugin);
        })
    }

    pub(crate) fn start_with(environment: fn(&mut App)) -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins((
            BirthClockPlugin,
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaDeathMessagesPlugin,
            VanillaRespawnPlugin::default(),
        ));
        environment(&mut app);
        app.add_dimension_plugin(MobEffectPlugin);
        app.add_dimension_plugin(fall_distance_plugin);
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        let mut server = PlayServer::start(app, &[], 2);
        load_stone_column(&mut server);
        let (conn, _) = server.join(Uuid::new_v4(), "diver");
        server.load(conn);
        let _ = server.ticks_all(2);
        let player = server.player(conn);
        server
            .world()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = FEET;
        server.set_game_mode(player, GameMode::Survival);
        Self {
            server,
            conn,
            player,
        }
    }

    fn set_block(&mut self, pos: BlockPos, block: Block) {
        let state = self
            .server
            .world()
            .resource::<Blocks>()
            .default_state_of(block.id());
        let dimension = self
            .server
            .world()
            .get::<InDimension>(self.player)
            .unwrap()
            .0;
        let mut system_state =
            bevy_ecs::system::SystemState::<WorldViewMut>::new(self.server.world());
        let mut world_view = system_state.get_mut(self.server.world()).unwrap();
        let mut view = world_view.get_mut(dimension).unwrap();
        view.set_block(pos, state).unwrap();
    }

    fn confirm_teleport(&mut self) {
        let Some(id) = self
            .server
            .world()
            .get::<TeleportSync>(self.player)
            .and_then(TeleportSync::pending)
            .map(|pending| pending.id)
        else {
            return;
        };
        self.server.queue(
            self.conn,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: FEET.into(),
                look: Look::default(),
            },
        );
        let _ = self.tick_packets(2);
    }

    fn submerge_eyes(&mut self, block: Block) {
        self.set_block(BlockPos::new(4, 65, 4), block);
        self.set_block(BlockPos::new(4, 66, 4), block);
    }

    fn air(&mut self) -> i16 {
        self.server.world().get::<Air>(self.player).unwrap().ticks()
    }

    pub(crate) fn tick_packets(&mut self, ticks: usize) -> Vec<PacketPayload> {
        self.server.ticks(self.conn, ticks)
    }

    pub(crate) fn entity_id(&self) -> i32 {
        player_network_id(self.server.session_of(self.conn).unwrap())
    }

    fn set_air(&mut self, ticks: i16) {
        let player = self.player;
        self.server
            .world()
            .entity_mut(player)
            .insert(Air::new(ticks));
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

pub(crate) fn has_damage_event(packets: &[PacketPayload], entity_id: i32) -> bool {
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
        let _ = arena.tick_packets(2);
        arena.confirm_teleport();
        let player = arena.player;
        let world = arena.server.world();
        world.entity_mut(player).insert(PlayerFlying(flying));
        world.get_mut::<FallDistance>(player).unwrap().0 = 4.0;
        arena.server.queue(
            arena.conn,
            &ServerboundMovePlayerPos {
                position: (FEET - DVec3::Y * 0.5).into(),
                flags: MoveFlags::new(),
            },
        );
        let _ = arena.tick_packets(3);
        assert_eq!(
            arena.server.world().get::<FallDistance>(player).unwrap().0,
            expected,
            "{block:?} at y {y}, flying: {flying}"
        );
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

    let first_319 = arena.tick_packets(319);
    assert_eq!(arena.air(), -19);
    assert_eq!(air_updates(&first_319).last().copied(), Some(-19));
    assert!(!has_drown_event(&first_319, entity_id));
    assert!(health_updates(&first_319).is_empty());

    let tick_320 = arena.tick_packets(1);
    assert_eq!(arena.air(), 0);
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

    let next_hit = arena.tick_packets(20);
    assert_eq!(arena.air(), 0);
    assert!(has_drown_event(&next_hit, entity_id));
    assert_eq!(health_updates(&next_hit), vec![16.0]);

    arena.submerge_eyes(Block::Air);
    let refill_one = arena.tick_packets(1);
    assert_eq!(arena.air(), 4);
    assert_eq!(air_updates(&refill_one), vec![4]);
    let _ = arena.tick_packets(74);
    assert_eq!(arena.air(), 300);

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
    let _ = arena.tick_packets(2);
    assert_eq!(arena.air(), 300, "respawn resets air supply to 300");
}

fn bubble_column_immunity_and_gamerule_control_drowning() {
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    let _ = arena.tick_packets(40);
    assert_eq!(arena.air(), 260);

    arena.set_block(BlockPos::new(4, 65, 4), Block::BubbleColumn);
    let _ = arena.tick_packets(10);
    assert_eq!(arena.air(), 300);

    arena.submerge_eyes(Block::Water);
    for mode in [GameMode::Creative, GameMode::Spectator] {
        arena.server.set_game_mode(arena.player, mode);
        arena.set_air(200);
        let _ = arena.tick_packets(5);
        assert_eq!(arena.air(), 220, "{mode:?} must refill air underwater");
    }

    arena.server.set_game_mode(arena.player, GameMode::Survival);
    arena.set_air(0);
    arena
        .server
        .world()
        .resource_mut::<GameRules>()
        .set(GameRule::DrowningDamage, 0);
    let entity_id = arena.entity_id();
    let packets = arena.tick_packets(20);
    assert_eq!(arena.air(), 0);
    assert!(health_updates(&packets).is_empty());
    assert!(has_drown_event(&packets, entity_id));
    assert!(air_updates(&packets).contains(&-19));
}

fn water_breathing_protects_for_each_tick_of_its_duration() {
    const DURATION: u32 = 5;
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    arena
        .server
        .push_effect(arena.player, MobEffect::WaterBreathing, 0, DURATION);

    let _ = arena.tick_packets(DURATION as usize);
    assert_eq!(arena.air(), 300);
    let _ = arena.tick_packets(1);
    assert_eq!(arena.air(), 299);
}

fn air_refills_in_a_column_that_is_not_loaded() {
    let mut arena = Arena::start();
    let player = arena.player;
    arena.set_air(100);
    arena
        .server
        .world()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = FEET + DVec3::X * 4096.0;
    let _ = arena.tick_packets(1);
    assert_eq!(arena.air(), 104);
}

fn a_frozen_game_still_drains_player_air() {
    let mut arena = Arena::start();
    arena.submerge_eyes(Block::Water);
    let _ = arena.tick_packets(5);
    assert_eq!(arena.air(), 295);

    arena.server.freeze();
    let _ = arena.tick_packets(10);
    assert_eq!(arena.air(), 285);
}

fn oxygen_bonus_reduces_air_drain_probability_and_keeps_refill() {
    let mut arena = Arena::start();
    let entity_id = arena.entity_id();
    arena.server.world().trigger(AttributeEdit::instance(
        arena.player,
        Attribute::OxygenBonus,
        InstanceEdit::Put(InstanceModifier::new(
            "test:respiration".parse().unwrap(),
            3.0,
            ModifierOperation::AddValue,
            ModifierKind::Transient,
        )),
    ));
    let _ = arena.tick_packets(1);
    assert_eq!(
        arena
            .server
            .world()
            .get::<Attributes>(arena.player)
            .and_then(|attributes| attributes.instances().value(Attribute::OxygenBonus)),
        Some(3.0)
    );

    arena.submerge_eyes(Block::Water);
    let packets = arena.tick_packets(320);
    let remaining = arena.air();
    assert!(
        remaining > 150 && remaining < 300,
        "oxygen_bonus=3.0 should slow drain, remaining={remaining}"
    );
    assert!(health_updates(&packets).is_empty());
    assert!(!has_drown_event(&packets, entity_id));

    arena.submerge_eyes(Block::Air);
    let _ = arena.tick_packets(1);
    assert_eq!(arena.air(), (remaining + 4).min(300));
}
