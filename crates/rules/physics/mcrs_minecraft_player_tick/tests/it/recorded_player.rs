use std::fs;

use glam::DVec3;
use mcrs_minecraft_client_ticks::Event;
use mcrs_minecraft_client_ticks::Recording;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_physics_fixtures::RecordedStats;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_physics_fixtures::TestWorld;
use mcrs_minecraft_physics_fixtures::teleport_of;
use mcrs_minecraft_physics_fixtures::test_state;
use mcrs_minecraft_player_motion_state::apply_teleport;
use mcrs_minecraft_player_motion_state::{PlayerState, SneakingSpeed, SprintSpeed, WalkingSpeed};
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_voxel::BlockPos;

#[test]
fn own_player_follows_the_recorded_client_ticks() {
    let directory = std::path::Path::new("tests/fixtures/player");
    let mut paths: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| {
            panic!(
                "no recorded client ticks in {}: {error}",
                directory.display()
            )
        })
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .collect();
    paths.sort();
    assert!(
        !paths.is_empty(),
        "no recordings in {}",
        directory.display()
    );
    for path in paths {
        let name = path.display().to_string();
        let recording: Recording = fs::read_to_string(&path).unwrap().parse().unwrap();
        assert_eq!(recording.header.version, VERSION.id, "{name}");
        replay(&name, &recording).unwrap();
    }
}

fn held_keys(keys: &mcrs_minecraft_client_ticks::Keys) -> mcrs_minecraft_player_tick::Keys {
    mcrs_minecraft_player_tick::Keys {
        forward: keys.forward,
        back: keys.backward,
        left: keys.left,
        right: keys.right,
        jump: keys.jump,
        shift: keys.shift,
        sprint: keys.sprint,
        ..Default::default()
    }
}

fn replay(name: &str, recording: &Recording) -> Result<(), String> {
    let blocks = TestBlocks::new();
    let tables = Tables::new(blocks.table.clone());
    let mut world = TestWorld::new();
    for fill in &recording.header.fills {
        let [x0, y0, z0] = fill.min;
        let [x1, y1, z1] = fill.max;
        let state = test_state(&blocks, &fill.state)?;
        world.fill(BlockPos::new(x0, y0, z0), BlockPos::new(x1, y1, z1), state);
    }
    let mut state = PlayerState::new(DVec3::ZERO);
    let mut stats = RecordedStats::of_player().ok_or("a player has attributes")?;
    let mut input = PlayerInput::default();
    let mut scratch = Scratch::new();
    let mut actions = Vec::new();
    for (tick, events) in ticks(recording).enumerate() {
        let mut sent = None;
        for event in events {
            match event {
                Event::Teleport(teleport) => apply_teleport(
                    &mut state.body,
                    &mut input.rotation,
                    &teleport_of(teleport)?,
                ),
                Event::Motion(velocity) => state.body.velocity = DVec3::from_array(*velocity),
                Event::Explosion(impulse) => state.body.velocity += DVec3::from_array(*impulse),
                Event::Abilities(abilities) => {
                    state.may_fly = abilities.may_fly;
                    state.flight0 = abilities.flying;
                    state.flight_speed = abilities.flying_speed;
                }
                Event::Attribute(attribute) => {
                    stats.set_attribute(attribute)?;
                    let instances = &stats.attributes;
                    state.attributes = MotionAttributes::of(instances);
                    state.walking_speed = WalkingSpeed::of(instances);
                    state.sneaking_speed = SneakingSpeed::of(instances);
                    state.sprint_speed = SprintSpeed::of(instances);
                }
                Event::Effect(effect) => state.effects = stats.set_effect(effect),
                Event::RemoveEffect(effect) => state.effects = stats.remove_effect(effect),
                Event::Block(change) => {
                    let [x, y, z] = change.position;
                    world.set(BlockPos::new(x, y, z), test_state(&blocks, &change.state)?);
                }
                Event::ChunkForgotten([x, z]) => world.unload_chunk(*x, *z),
                Event::UseItem => state.item_use.using = true,
                Event::ReleaseUseItem => state.item_use.using = false,
                Event::Input(keys) => input.keys = held_keys(keys),
                Event::Move(step) => {
                    if let Some(rotation) = step.rotation {
                        input.rotation = OrientationState::facing(rotation.yaw, rotation.pitch);
                    }
                    sent = Some(*step);
                }
                _ => {}
            }
        }
        let view = View {
            world: &world,
            colliders: &NoEntities,
            tables: &tables,
        };
        let start = state;
        tick_player(
            view,
            Side::OwnClient,
            &start,
            &input,
            &mut state,
            &mut actions,
            &mut scratch,
        );
        let Some(step) = sent else { continue };
        if let Some(position) = step.position {
            assert_eq!(
                state.body.position.to_array(),
                position,
                "{name}, tick {tick}"
            );
        }
        assert_eq!(
            state.body.flags.on_ground, step.on_ground,
            "{name}, tick {tick}"
        );
        assert_eq!(
            state.body.flags.horizontal_collision, step.horizontal_collision,
            "{name}, tick {tick}"
        );
    }
    Ok(())
}

fn ticks(recording: &Recording) -> impl Iterator<Item = &[Event]> {
    recording
        .events
        .split_inclusive(|event| *event == Event::TickEnd)
        .filter(|tick| tick.last() == Some(&Event::TickEnd))
}
