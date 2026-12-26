use bevy_app::App;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::FireTicks;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_protocol::{Bounded, Decode, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata};
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_ON_FIRE, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_server::VanillaEnvironmentDamagePlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::host_app::{own_decoded, replicated};
use crate::mob::mob_ai::run;
use crate::mob::mob_replication::mob_entities;
use crate::player::drowning::{Arena, has_damage_event};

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
        let [pig] = &mob_entities(&mut arena.server)[..] else {
            panic!("one pig is in the world");
        };
        Self {
            pig: wire_id(pig.id).0,
            arena,
        }
    }

    fn fill(&mut self, block: &str) {
        for cell in ["4 64 4", "8 64 8"] {
            let line = format!("fill {cell} {cell} minecraft:{block}");
            let command = ServerboundChatCommand {
                command: Bounded(line.as_str()),
            };
            self.arena.server.queue(self.arena.conn, &command);
        }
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

#[test]
fn fire_burns_a_player_and_a_resting_mob_until_water_puts_it_out() {
    let mut bonfire = Bonfire::start(|app| {
        app.add_plugins(VanillaEnvironmentDamagePlugin);
        add_commands(app);
    });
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
