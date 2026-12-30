use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_entity_data_key::damage_type_keys::{IN_FIRE, LAVA};
use mcrs_minecraft_environment_damage::FireTicks;
use mcrs_minecraft_protocol::{Bounded, Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata};
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_ON_FIRE, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundChatCommand,
};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::VanillaEnvironmentDamagePlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_environment_damage::Ignition;

use crate::host_app::{decoded, health_view, own_decoded, pending_teleport, replicated};
use crate::mob::mob_replication::mob_entities;
use crate::player::drowning::{Arena, has_damage_event};

fn add_commands(app: &mut App) {
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
}

fn burning_server(app: &mut App) {
    app.add_plugins(VanillaEnvironmentDamagePlugin);
    add_commands(app);
}

fn fireproofing_server(app: &mut App) {
    burning_server(app);
    app.add_dimension_plugin(|app: &mut App| {
        app.add_observer(|mut ignition: On<Ignition>| ignition.cancelled = true);
    });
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
        arena.server.queue(
            arena.conn,
            &ServerboundChatCommand {
                command: Bounded("summon minecraft:pig 8.5 64 8.5"),
            },
        );
        let _ = arena.tick_packets(40);
        let (id, to) = pending_teleport(arena.server.world(), arena.player).unwrap();
        arena.server.queue(
            arena.conn,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: to.into(),
                look: Look::default(),
            },
        );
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

    fn command(&mut self, line: &str) {
        self.arena.server.queue(
            self.arena.conn,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }

    fn fill(&mut self, cell: &str, block: &str) {
        self.command(&format!("fill {cell} {cell} minecraft:{block}"));
    }

    fn fill_both(&mut self, block: &str) {
        self.fill("4 64 4", block);
        self.fill("8 64 8", block);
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

#[derive(Debug, PartialEq)]
struct FirstHit {
    damage_type: i32,
    lost: f32,
}

#[test]
fn fire_burns_a_player_and_a_resting_mob_until_water_puts_it_out() {
    let mut bonfire = Bonfire::start(burning_server);
    bonfire.fill_both("fire");
    assert_eq!(bonfire.watch(30), [Seen::BURNS, Seen::BURNS]);
    assert!(bonfire.player_fire().is_burning());

    bonfire.fill_both("water");
    let shown = bonfire.watch(5).map(|seen| seen.shown_on_fire);
    assert_eq!(shown, [Some(false); 2]);
    assert_eq!(bonfire.watch(60), [Seen::NOTHING, Seen::NOTHING]);
    assert_eq!(bonfire.player_fire(), FireTicks::new(-20));
}

#[test]
fn a_cancelled_ignition_leaves_the_fire_hits_and_sets_no_one_alight() {
    let mut bonfire = Bonfire::start(fireproofing_server);
    bonfire.fill_both("fire");
    let unlit = || Seen {
        hurt: true,
        shown_on_fire: None,
    };
    assert_eq!(bonfire.watch(30), [unlit(), unlit()]);
    assert!(!bonfire.player_fire().is_burning());
}

#[test]
fn each_hot_block_gives_its_damage_type_and_amount() {
    let rows: [(&[&str], Who, u8, _, f32); 7] = [
        (&["fire"], Who::Pig, 0, IN_FIRE, 1.0),
        (&["fire"], Who::Player, 0, IN_FIRE, 1.0),
        (&["soul_fire"], Who::Pig, 0, IN_FIRE, 2.0),
        (&["fire", "soul_fire"], Who::Player, 10, IN_FIRE, 1.24),
        (&["lava"], Who::Pig, 0, LAVA, 4.0),
        (&["lava"], Who::Player, 0, LAVA, 4.0),
        (&["lava_cauldron"], Who::Pig, 0, LAVA, 4.0),
    ];
    for (blocks, who, armor, damage_type, lost) in rows {
        let mut bonfire = Bonfire::start(burning_server);
        let (entity, id, [x, z]) = match who {
            Who::Pig => (bonfire.pig_entity, bonfire.pig, [8, 8]),
            Who::Player => (bonfire.arena.player, bonfire.arena.entity_id(), [4, 4]),
        };
        if armor > 0 {
            bonfire.command(&format!("attribute @p minecraft:armor base set {armor}"));
            let _ = bonfire.arena.tick_packets(2);
        }
        let health = |bonfire: &mut Bonfire| {
            health_view(bonfire.arena.server.world(), entity)
                .unwrap()
                .health
                .health
        };
        let before = health(&mut bonfire);
        for (y, block) in (64..).zip(blocks) {
            bonfire.fill(&format!("{x} {y} {z}"), block);
        }
        let mut packets = Vec::new();
        let hit = (0..6).find_map(|_| {
            packets = bonfire.arena.tick_packets(1);
            decoded::<ClientboundDamageEvent>(&packets)
                .into_iter()
                .find(|event| event.entity_id.0 == id)
        });
        let seen = hit.map(|hit| FirstHit {
            damage_type: hit.damage_type.0,
            lost: ((before - health(&mut bonfire)) * 100.0).round() / 100.0,
        });
        let registries = bonfire.arena.server.app.world().resource();
        let expected = FirstHit {
            damage_type: i32::from(damage_type_id(registries, damage_type).unwrap().number()),
            lost,
        };
        assert_eq!(seen, Some(expected), "{blocks:?} under {who:?}");
    }
}
