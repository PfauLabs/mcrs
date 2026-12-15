use glam::DVec3;
use mcrs_minecraft_brain::PlayerFlags;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_brain::WakeMode;
use mcrs_minecraft_brain::run_brains;
use mcrs_minecraft_brain_stage::AiDelay;
use mcrs_minecraft_brain_stage::StageConfig;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_fixtures::HashScope;
use mcrs_minecraft_mob_fixtures::IdleRule;
use mcrs_minecraft_mob_fixtures::PenConfig;
use mcrs_minecraft_mob_fixtures::PenLook;
use mcrs_minecraft_mob_fixtures::PigPen;
use mcrs_minecraft_mob_fixtures::run_tiles;
use mcrs_minecraft_random::WorldSeed;

use crate::pig_goals::is_speed;

struct Scene {
    name: &'static str,
    pen: PenConfig,
    pigs: &'static [(f64, f64)],
    players: fn(u64) -> Vec<PlayerRow>,
}

fn player(id: u64, x: f64, z: f64) -> PlayerRow {
    PlayerRow {
        player: EntityId(id),
        key: EntityUuid::from_u128(u128::from(id) << 64 | 1),
        position: DVec3::new(x, 0.0, z),
        eye_height: 1.62,
        flags: PlayerFlags::ALIVE,
        visibility: 1.0,
        vehicle: None,
    }
}

fn no_players(_: u64) -> Vec<PlayerRow> {
    Vec::new()
}

fn on_tile_borders(tick: u64) -> Vec<PlayerRow> {
    vec![
        player(1, 32.0, 40.0),
        player(2, 64.0, 64.0),
        player(3, 96.0, 31.99),
        player(4, 63.99, 100.0),
        player(5, 20.0 + tick as f64 * 0.25, 32.0),
    ]
}

fn at_equal_distance(_: u64) -> Vec<PlayerRow> {
    vec![
        player(1, 29.0, 20.5),
        player(2, 35.0, 20.5),
        player(3, 48.5, 45.5),
        player(4, 48.5, 51.5),
        player(5, 45.5, 48.5),
        player(6, 51.5, 48.5),
        player(7, 64.0, 61.0),
        player(8, 64.0, 67.0),
    ]
}

const SEED: u64 = 0xD1FF;
const TICKS: u32 = 400;

fn scenes() -> [Scene; 3] {
    let pen = PenConfig {
        side: 128,
        pigs: 600,
        players: 0,
        hurt_chance: 1.0 / 500.0,
        idle: IdleRule::AlwaysNear,
        seed: SEED,
    };
    [
        Scene {
            name: "random players",
            pen: PenConfig {
                players: 16,
                idle: IdleRule::FromPlayers,
                ..pen
            },
            pigs: &[],
            players: no_players,
        },
        Scene {
            name: "players on tile borders",
            pen,
            pigs: &[(31.5, 40.0), (32.5, 40.0), (63.5, 63.5), (64.5, 64.5)],
            players: on_tile_borders,
        },
        Scene {
            name: "players at equal distance",
            pen,
            pigs: &[(32.0, 20.5), (48.5, 48.5), (64.0, 64.0), (31.99, 20.5)],
            players: at_equal_distance,
        },
    ]
}

#[derive(Default)]
struct Seen {
    look: bool,
    placed_look: bool,
    stroll: bool,
    panic: bool,
}

fn set_up(pen: &mut PigPen, scene: &Scene) {
    for (index, &(x, z)) in scene.pigs.iter().enumerate() {
        pen.place_pig(index, DVec3::new(x, 0.0, z));
    }
}

#[test]
fn the_row_runner_gives_the_hash_of_the_tile_stage_in_each_tick() {
    let stage = StageConfig::new(WorldSeed(SEED))
        .with_delay(2, AiDelay::Fixed(1))
        .unwrap();
    for scene in scenes() {
        let mut tiles = PigPen::new(scene.pen, stage);
        let mut rows = PigPen::on_rows(scene.pen, WorldSeed(SEED), 2, WakeMode::Sleep);
        set_up(&mut tiles, &scene);
        set_up(&mut rows, &scene);
        let mut seen = Seen::default();
        for _ in 0..TICKS {
            let players = (scene.players)(rows.tick());
            if !players.is_empty() {
                tiles.set_players(players.clone());
                rows.set_players(players);
            }
            let tick = tiles.step(run_tiles).unwrap();
            assert_eq!(rows.step_rows(run_brains).unwrap(), tick);
            assert_eq!(
                rows.state_hash(HashScope::Everything),
                tiles.state_hash(HashScope::Everything),
                "{}: the first tick where the runner and the stage differ is {tick}",
                scene.name
            );
            for index in 0..scene.pen.pigs as usize {
                let pig = rows.pig(index).unwrap();
                seen.look |= pig.look == PenLook::AtPlayer;
                seen.placed_look |= index < scene.pigs.len() && pig.look == PenLook::AtPlayer;
                seen.stroll |= is_speed(pig.walk_speed, 1.0);
                seen.panic |= is_speed(pig.walk_speed, 1.25);
            }
        }
        assert!(
            seen.look && seen.stroll && seen.panic && (scene.pigs.is_empty() || seen.placed_look),
            "{}: the scene covers looking at a player, by a placed pig too, strolling and panicking",
            scene.name
        );
        assert_eq!(rows.evaluations(), tiles.evaluations(), "{}", scene.name);
    }
}
