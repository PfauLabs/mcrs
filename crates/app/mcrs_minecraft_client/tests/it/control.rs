use std::io::Read;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::os::windows::net::UnixStream;
use std::time::Duration;

use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_control::Control;
use mcrs_minecraft_client_control::ControlPlugin;
use mcrs_minecraft_client_control::Reply;
use mcrs_minecraft_client_control::Target;
use mcrs_minecraft_client_entity::EntityDamaged;
use mcrs_minecraft_client_local_player::block_breaking::BlockBreakingPlugin;
use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
use mcrs_minecraft_client_local_server::test_support;
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos};

use crate::local_world::LocalWorld;

struct Controller {
    stream: UnixStream,
    received: Vec<u8>,
}

const MAX_TICKS: usize = 2000;
const MAX_AIMS: usize = 20;
const ARENA_FLOOR: f64 = -1.0;

impl Controller {
    fn connect(address: &str) -> Self {
        let stream = UnixStream::connect(address).unwrap();
        stream.set_nonblocking(true).unwrap();
        Self {
            stream,
            received: Vec::new(),
        }
    }

    fn ask(&mut self, app: &mut App, line: &str) -> Reply {
        writeln!(self.stream, "{line}").unwrap();
        self.reply(app, line)
    }

    fn reply(&mut self, app: &mut App, line: &str) -> Reply {
        for _ in 0..MAX_TICKS {
            if let Some(end) = self.received.iter().position(|byte| *byte == b'\n') {
                let reply: Vec<u8> = self.received.drain(..=end).collect();
                return serde_json::from_slice(&reply).unwrap();
            }
            app.update();
            let mut chunk = [0; 4096];
            if let Ok(read) = self.stream.read(&mut chunk) {
                self.received.extend_from_slice(chunk.get(..read).unwrap());
            }
        }
        panic!("no reply to {line:?} within {MAX_TICKS} ticks");
    }
}

fn pig(world: &mut World) -> Option<(Entity, i32)> {
    world
        .query::<(Entity, &ClientEntity, &EntityType)>()
        .iter(world)
        .find(|(_, _, kind)| **kind == EntityType::Pig)
        .map(|(entity, client, _)| (entity, client.network_id))
}

#[derive(Resource, Default)]
struct Damaged(Vec<Entity>);

fn record_damage(mut damaged: MessageReader<EntityDamaged>, mut record: ResMut<Damaged>) {
    record
        .0
        .extend(damaged.read().map(|damaged| damaged.entity));
}

fn land(control: &mut Controller, app: &mut App) {
    for _ in 0..MAX_TICKS {
        let Reply::Player(player) = control.ask(app, "player") else {
            panic!("player answers with the state of the player");
        };
        if player.on_ground && player.y == ARENA_FLOOR {
            return;
        }
    }
    panic!("the player does not stand on the floor of the arena within {MAX_TICKS} ticks");
}

fn health(app: &App, entity: Entity) -> Option<f32> {
    app.world()
        .get::<ShownHealth>(entity)
        .map(|health| health.0)
}

fn wait_for_hit(app: &mut App, pig: Entity) {
    for _ in 0..MAX_TICKS {
        let damaged = app.world().resource::<Damaged>().0.contains(&pig);
        if damaged && health(app, pig) != Some(10.0) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
}

fn aim(control: &mut Controller, app: &mut App, network_id: i32) -> bool {
    for _ in 0..MAX_AIMS {
        assert_eq!(
            control.ask(app, &format!("look_entity {network_id}")),
            Reply::Done
        );
        let Reply::Target(aimed) = control.ask(app, "target") else {
            panic!("target answers with the pick");
        };
        if matches!(aimed, Target::Entity(entity) if entity.id == network_id) {
            return true;
        }
    }
    false
}

fn send_command(app: &mut App, command: &str) -> Option<()> {
    let mut connection = test_support::connection(app.world_mut())?;
    connection.write_packet(&ServerboundChatCommand {
        command: Bounded(command),
    });
    Some(())
}

fn join_with_control(address: &str) -> LocalWorld {
    let plugin_address = address.to_owned();
    LocalWorld::join("control-attack", test_support::offline_server, move |app| {
        app.add_plugins((
            LocalPlayerPlugin,
            ClientWorldPlugin,
            BlockBreakingPlugin,
            ControlPlugin,
        ))
        .insert_resource(Control::bind(&plugin_address).unwrap())
        .init_resource::<Damaged>()
        .add_systems(Update, record_damage)
        .add_systems(Last, |world: &mut World| world.run_schedule(FixedUpdate));
    })
}

fn build_pig_arena(app: &mut App) -> (Entity, i32) {
    send_command(app, "tp @s 0 0 0").unwrap();
    test_support::update_until(app, |app| {
        app.world()
            .resource::<ColumnStore>()
            .holds(ColumnPos::from(DVec3::ZERO))
    });
    for command in [
        "fill -1 2 -1 1 2 3 minecraft:stone",
        "fill -1 -2 -1 1 -2 3 minecraft:stone",
        "fill -1 -1 -1 1 1 3 minecraft:air",
        "summon minecraft:pig 0.5 -1 2.5 {NoAI:1b}",
    ] {
        send_command(app, command).unwrap();
    }
    let mut target = None;
    test_support::update_until(app, |app| {
        target = pig(app.world_mut());
        target.is_some()
    });
    test_support::round_trip(app).unwrap();
    let stone = app
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:stone")
        .unwrap();
    test_support::update_until(app, |app| {
        client_block(app, BlockPos::new(0, -2, 2)) == Some(stone)
            && client_block(app, BlockPos::new(0, -1, 2)) == Some(BlockStateId::AIR)
    });
    target.unwrap()
}

fn client_block(app: &App, pos: BlockPos) -> Option<BlockStateId> {
    app.world()
        .resource::<ColumnStore>()
        .get(ColumnPos::from(pos))?
        .block_state(pos.y >> 4, LocalPos::from(pos).index())
}

#[test]
fn a_look_and_an_attack_through_the_control_socket_hit_the_pig_on_the_server() {
    let address = std::env::temp_dir().join(format!("mcrs-control-{}.sock", std::process::id()));
    let address = address.display().to_string();
    let mut world = join_with_control(&address);
    let mut closing = Controller::connect(&address);
    closing.stream.write_all(b"ready\n").unwrap();
    closing.stream.shutdown(std::net::Shutdown::Write).unwrap();
    assert!(
        matches!(closing.reply(&mut world.app, "ready"), Reply::Ready(_)),
        "a request and the end of the stream in one read get their reply"
    );
    let mut control = Controller::connect(&address);
    let (pig, network_id) = build_pig_arena(&mut world.app);
    let Reply::Entities(nearby) = control.ask(&mut world.app, "entities 8") else {
        panic!("entities answers with the list");
    };
    assert!(
        nearby
            .iter()
            .any(|entity| entity.id == network_id && entity.kind == "minecraft:pig"),
        "{nearby:?}"
    );
    assert!(
        matches!(
            control.ask(&mut world.app, "look_entity -5"),
            Reply::Error(_)
        ),
        "an unknown network id is an error"
    );
    land(&mut control, &mut world.app);
    let is_pig =
        |target: &Target| matches!(target, Target::Entity(entity) if entity.id == network_id);
    assert!(
        aim(&mut control, &mut world.app, network_id),
        "the settled player picks the pig within {MAX_AIMS} aims"
    );
    assert_eq!(
        health(&world.app, pig),
        Some(10.0),
        "the pig starts at full health"
    );
    let Reply::Attacked(attacked) = control.ask(&mut world.app, "attack") else {
        panic!("attack answers with what it attacked");
    };
    assert!(is_pig(&attacked), "{attacked:?}");
    wait_for_hit(&mut world.app, pig);
    assert_eq!(
        health(&world.app, pig),
        Some(9.0),
        "the first attack at full strength takes the attack damage of 1.0"
    );
    assert!(
        world.app.world().resource::<Damaged>().0.contains(&pig),
        "the server reports the hit on the pig"
    );
    drop(control);
    world.leave();
    assert!(
        std::fs::metadata(&address).is_err(),
        "the plugin removes its socket when the app is dropped"
    );
}
