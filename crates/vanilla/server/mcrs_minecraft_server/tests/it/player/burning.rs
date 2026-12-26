use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_math::DVec3;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_damage::FireTicks;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_section::SectionStage;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_entity_data_key::damage_type_keys::{
    CACTUS, CAMPFIRE, HOT_FLOOR, IN_FIRE, LAVA, SWEET_BERRY_BUSH,
};
use mcrs_minecraft_protocol::{Bounded, Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata};
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_ON_FIRE, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerInputFlags, ServerboundAcceptTeleportation, ServerboundChatCommand,
    ServerboundMovePlayerPos, ServerboundPlayerInput,
};
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::VanillaEnvironmentDamagePlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_worldgen_key::biome_keys::PLAINS;
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;
use mcrs_voxel::BlockPos;

use crate::block::block_support::block_at;
use crate::command::commands::raining;
use crate::host_app::{
    decoded, health_view, own_decoded, pending_teleport, replicated, set_health,
};
use crate::mob::mob_ai::run;
use crate::mob::mob_replication::mob_entities;
use crate::player::drowning::{Arena, FEET, has_damage_event};

fn add_commands(app: &mut App) {
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
}

fn on_fire(metadata: &Metadata) -> Option<bool> {
    metadata.0.iter().find_map(|entry| match entry.value {
        MetaDataValue::Byte(flags) if entry.index == SHARED_FLAGS => {
            Some(flags.cast_unsigned() & SHARED_FLAG_ON_FIRE != 0)
        }
        _ => None,
    })
}

#[derive(Debug, PartialEq)]
struct Seen {
    hurt: bool,
    shown_on_fire: Option<bool>,
}

impl Seen {
    const NOTHING: Self = Self {
        hurt: false,
        shown_on_fire: None,
    };
    const BURNS: Self = Self {
        hurt: true,
        shown_on_fire: Some(true),
    };
}

struct Bonfire {
    arena: Arena,
    pig: i32,
    pig_entity: Entity,
}

impl Bonfire {
    fn start(environment: fn(&mut App)) -> Self {
        let mut arena = Arena::start_with(environment);
        run(
            &mut arena.server,
            arena.conn,
            "summon minecraft:pig 8.5 64 8.5",
        );
        let _ = arena.tick_packets(40);
        let player = arena.player;
        let (id, to) = pending_teleport(arena.server.world(), player).unwrap();
        let accept = ServerboundAcceptTeleportation {
            teleport_id: VarInt(id),
            position: to.into(),
            look: Look::default(),
        };
        arena.server.queue(arena.conn, &accept);
        let _ = arena.tick_packets(1);
        let [pig] = &mob_entities(&mut arena.server)[..] else {
            panic!("one pig is in the world");
        };
        Self {
            pig: wire_id(pig.id).0,
            pig_entity: pig.entity,
            arena,
        }
    }

    fn fill(&mut self, block: &str) {
        for cell in ["4 64 4", "8 64 8"] {
            self.fill_cell(cell, block);
        }
    }

    fn fill_cell(&mut self, cell: &str, block: &str) {
        let line = format!("fill {cell} {cell} minecraft:{block}");
        let command = ServerboundChatCommand {
            command: Bounded(line.as_str()),
        };
        self.arena.server.queue(self.arena.conn, &command);
    }

    fn walk_to(&mut self, position: DVec3) {
        let packet = ServerboundMovePlayerPos {
            position: position.into(),
            flags: MoveFlags::new().with_on_ground(true),
        };
        self.arena.server.queue(self.arena.conn, &packet);
    }

    fn press_shift(&mut self, shift: bool) {
        let packet = ServerboundPlayerInput {
            input: PlayerInputFlags::new().with_shift(shift),
        };
        self.arena.server.queue(self.arena.conn, &packet);
    }

    fn restore(&mut self) {
        self.fill("air");
        self.fill_cell("4 63 4", "stone");
        self.fill_cell("8 63 8", "stone");
        self.press_shift(false);
        self.walk_to(FEET);
        let _ = self.arena.tick_packets(2);
        let player = self.arena.player;
        let world = self.arena.server.world();
        world.entity_mut(player).insert(FireTicks::default());
        world.entity_mut(self.pig_entity).remove::<FireTicks>();
        set_health(world, player, 20.0);
        set_health(world, self.pig_entity, 10.0);
        let _ = self.arena.tick_packets(25);
    }

    fn first_hit(&mut self, touch: &Touch) -> Option<FirstHit> {
        self.restore();
        let (entity, id, column) = match touch.who {
            Who::Pig => (self.pig_entity, self.pig, 8),
            Who::Player => (self.arena.player, self.arena.entity_id(), 4),
        };
        let health = |bonfire: &mut Self| {
            health_view(bonfire.arena.server.world(), entity)
                .unwrap()
                .health
                .health
        };
        let before = health(self);
        self.press_shift(touch.act == Act::Sneaks);
        let floor = if touch.block == "magma_block" { 63 } else { 64 };
        self.fill_cell(&format!("{column} {floor} {column}"), touch.block);
        let mut packets = self.arena.tick_packets(3);
        if touch.act == Act::Walks {
            self.walk_to(FEET + DVec3::X * 0.1);
        }
        packets.extend(self.arena.tick_packets(3));
        let hit = decoded::<ClientboundDamageEvent>(&packets)
            .into_iter()
            .find(|event| event.entity_id.0 == id)?;
        Some(FirstHit {
            damage_type: hit.damage_type.0.cast_unsigned(),
            lost: before - health(self),
        })
    }

    fn pig_fire(&mut self) -> Option<FireTicks> {
        let pig = self.pig_entity;
        self.arena.server.world().get(pig).copied()
    }

    fn ignite_pig(&mut self) {
        let pig = self.pig_entity;
        let world = self.arena.server.world();
        world.entity_mut(pig).insert(FireTicks::new(150));
    }

    fn watch(&mut self, ticks: usize) -> [Seen; 2] {
        let packets = self.arena.tick_packets(ticks);
        [self.player_seen(&packets), self.pig_seen(&packets)]
    }

    fn player_seen(&self, packets: &[PacketPayload]) -> Seen {
        Seen {
            hurt: has_damage_event(packets, self.arena.entity_id()),
            shown_on_fire: own_decoded::<ClientboundSetEntityData>(packets)
                .filter_map(|data| on_fire(&data.metadata))
                .last(),
        }
    }

    fn pig_seen(&self, packets: &[PacketPayload]) -> Seen {
        Seen {
            hurt: has_damage_event(packets, self.pig),
            shown_on_fire: replicated(packets)
                .iter()
                .filter(|(id, _)| *id == ClientboundSetEntityData::ID)
                .map(|(_, body)| ClientboundSetEntityData::decode(&mut &body[..]).unwrap())
                .filter(|data| data.entity_id.0 == self.pig)
                .filter_map(|data| on_fire(&data.metadata))
                .last(),
        }
    }

    fn player_fire(&mut self) -> FireTicks {
        let player = self.arena.player;
        *self.arena.server.world().get(player).unwrap()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Pig,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Stands,
    Walks,
    Sneaks,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Touch {
    block: &'static str,
    who: Who,
    act: Act,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FirstHit {
    damage_type: u32,
    lost: f32,
}

fn burning_server(app: &mut App) {
    app.add_plugins((VanillaEnvironmentDamagePlugin, HeightmapPredicatesPlugin));
    add_commands(app);
}

#[test]
fn fire_burns_a_player_and_a_resting_mob_until_water_puts_it_out() {
    let mut bonfire = Bonfire::start(burning_server);
    bonfire.fill("fire");
    assert_eq!(bonfire.watch(30), [Seen::BURNS, Seen::BURNS]);
    assert!(bonfire.player_fire().is_burning());

    bonfire.fill("water");
    let shown = bonfire.watch(5).map(|seen| seen.shown_on_fire);
    assert_eq!(shown, [Some(false); 2]);
    assert_eq!(bonfire.watch(60), [Seen::NOTHING, Seen::NOTHING]);
    assert_eq!(bonfire.player_fire(), FireTicks::new(-20));
}

#[test]
fn a_server_without_the_plugin_burns_nothing() {
    let mut bonfire = Bonfire::start(add_commands);
    bonfire.fill("fire");
    assert_eq!(bonfire.watch(30), [Seen::NOTHING, Seen::NOTHING]);
}

#[test]
fn each_block_that_hurts_gives_its_damage_type_and_amount() {
    let mut bonfire = Bonfire::start(burning_server);
    let rows = [
        ("fire", Who::Pig, Act::Stands, Some((IN_FIRE, 1.0))),
        ("fire", Who::Player, Act::Stands, Some((IN_FIRE, 1.0))),
        ("soul_fire", Who::Pig, Act::Stands, Some((IN_FIRE, 2.0))),
        ("lava", Who::Pig, Act::Stands, Some((LAVA, 4.0))),
        ("lava", Who::Player, Act::Stands, Some((LAVA, 4.0))),
        ("lava_cauldron", Who::Pig, Act::Stands, Some((LAVA, 4.0))),
        ("cactus", Who::Pig, Act::Stands, Some((CACTUS, 1.0))),
        (
            "campfire[lit=true]",
            Who::Pig,
            Act::Stands,
            Some((CAMPFIRE, 1.0)),
        ),
        ("campfire[lit=false]", Who::Pig, Act::Stands, None),
        (
            "soul_campfire[lit=true]",
            Who::Pig,
            Act::Stands,
            Some((CAMPFIRE, 2.0)),
        ),
        ("sweet_berry_bush[age=0]", Who::Player, Act::Walks, None),
        (
            "sweet_berry_bush[age=3]",
            Who::Player,
            Act::Walks,
            Some((SWEET_BERRY_BUSH, 1.0)),
        ),
        ("sweet_berry_bush[age=3]", Who::Player, Act::Stands, None),
        ("sweet_berry_bush[age=3]", Who::Pig, Act::Stands, None),
        ("magma_block", Who::Pig, Act::Stands, Some((HOT_FLOOR, 1.0))),
        (
            "magma_block",
            Who::Player,
            Act::Stands,
            Some((HOT_FLOOR, 1.0)),
        ),
        ("magma_block", Who::Player, Act::Sneaks, None),
    ];
    let expected = rows.map(|(block, who, act, hit)| {
        let registries = bonfire.arena.server.app.world().resource();
        let hit = hit.map(|(key, lost)| FirstHit {
            damage_type: damage_type_id(registries, key).unwrap(),
            lost,
        });
        (Touch { block, who, act }, hit)
    });
    let seen = expected.map(|(touch, _)| (touch, bonfire.first_hit(&touch)));
    assert_eq!(seen, expected);
}

#[test]
fn rain_puts_out_a_burning_mob_under_the_open_sky_only() {
    let mut bonfire = Bonfire::start(burning_server);
    let plains = test_registries()
        .id_of(BIOME.location(), PLAINS.location())
        .unwrap();
    let world = bonfire.arena.server.world();
    let sections: Vec<Entity> = world
        .query_filtered::<Entity, With<SectionStage>>()
        .iter(world)
        .collect();
    for section in sections {
        let biomes = BiomePalette::homogeneous(u8::try_from(plains).unwrap());
        world.entity_mut(section).insert(biomes);
    }
    let rows = [
        (Weather::default(), "air", true),
        (raining(), "stone", true),
        (raining(), "air", false),
    ];
    let seen = rows.map(|(weather, roof, _)| {
        bonfire.arena.server.app.insert_resource(weather);
        bonfire.fill_cell("8 90 8", roof);
        let _ = bonfire.arena.tick_packets(3);
        bonfire.ignite_pig();
        let _ = bonfire.arena.tick_packets(3);
        (weather, roof, bonfire.pig_fire().is_some())
    });
    assert_eq!(seen, rows);
}

#[test]
fn a_water_cauldron_puts_out_a_burning_mob_and_loses_one_level() {
    let mut bonfire = Bonfire::start(burning_server);
    bonfire.fill_cell("8 64 8", "water_cauldron[level=3]");
    bonfire.fill_cell("12 64 12", "water_cauldron[level=2]");
    let _ = bonfire.arena.tick_packets(3);
    bonfire.ignite_pig();
    let _ = bonfire.arena.tick_packets(5);
    assert_eq!(bonfire.pig_fire(), None);

    let server = &mut bonfire.arena.server;
    let player = bonfire.arena.player;
    let dimension = server.world().get::<InDimension>(player).unwrap().0;
    let used = block_at(server, dimension, BlockPos::new(8, 64, 8));
    let one_level_less = block_at(server, dimension, BlockPos::new(12, 64, 12));
    assert_eq!(used, one_level_less);
}
