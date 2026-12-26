use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_fixtures::FlatGround;
use mcrs_minecraft_mob_fixtures::Pond;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_mob_view::DamageRecord;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimal;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimalGoals;
use mcrs_voxel::BlockPos;

const HIT_TICK: u64 = 19;

fn pig(key: u128, position: DVec3, ground: &FlatGround) -> MobView {
    let in_water = ground
        .pond
        .is_some_and(|pond| pond.holds(BlockPos::from(position)));
    let flags = MobFlags::ALIVE.union(MobFlags::ON_GROUND);
    MobView {
        key: EntityUuid::from_u128(key << 64 | key),
        position,
        eye_height: 1.0,
        water_height: if in_water { 1.0 } else { 0.0 },
        jump_threshold: 0.4,
        flags: if in_water {
            flags.union(MobFlags::IN_WATER)
        } else {
            flags
        },
        idle_time: 0,
        damage: None,
        disabled: ControlFlags::NONE,
        path: Progress::Idle,
    }
}

fn decide(
    animal: FarmAnimal,
    view: &MobView,
    tick: u64,
    players: &[PlayerRow],
    ground: &FlatGround,
) -> Intents {
    let turn = Turn {
        tick,
        tick_count: 1,
        seed: WorldSeed(41),
        view,
        players,
        world: ground,
    };
    let mut intents = Intents::default();
    let mut mind = FarmAnimalGoals::new(animal);
    let mut goals = MobGoals::default();
    goals.set_mind_goals(mind.goals(), None, |refusal| {
        assert_eq!(
            None,
            Some(refusal),
            "the goals of a farm animal fit in the list of a mob"
        );
    });
    mind.evaluate(&turn, &mut goals, &mut intents);
    intents
}

fn walk(intents: &Intents) -> Option<(BlockPos, f32)> {
    match intents.path {
        Some(PathIntent::Go(
            order @ PathOrder {
                target: PathTarget::Block(target),
                reach: 1,
                length: None,
                ..
            },
        )) => Some((target, order.speed_modifier)),
        _ => None,
    }
}

fn hurt(view: MobView) -> MobView {
    MobView {
        damage: Some(DamageRecord {
            tick: HIT_TICK,
            cause: DamageCause::Panic,
        }),
        ..view
    }
}

#[test]
fn an_idle_pig_starts_a_stroll_in_one_examination_of_sixty() {
    let ground = FlatGround {
        side: 64,
        pond: None,
    };
    let view = pig(1, DVec3::new(32.5, 0.0, 32.5), &ground);
    let turns = 30_000u64;
    let strolls = (0..turns)
        .filter(|&tick| {
            walk(&decide(FarmAnimal::Pig, &view, tick, &[], &ground))
                .is_some_and(|(_, speed)| speed == 1.0)
        })
        .count() as f64;
    let chance = 1.0 / 60.0;
    let error = 4.0 * (chance * (1.0 - chance) / turns as f64).sqrt();
    let share = strolls / turns as f64;
    assert!(
        (share - chance).abs() <= error,
        "the stroll starts with the chance 1/60 within {error}; got {share}"
    );
}

fn player(key: u128, position: DVec3) -> PlayerRow {
    PlayerRow {
        player: EntityId(u32::try_from(key).unwrap_or(u32::MAX)),
        key: EntityUuid::from_u128(key << 64 | key),
        position,
        eye_height: 1.62,
        flags: PlayerFlags::ALIVE,
        visibility: 1.0,
        vehicle: None,
    }
}

fn look_point(view: &MobView, players: &[PlayerRow], ground: &FlatGround) -> Option<DVec3> {
    (0..1_000).find_map(
        |tick| match decide(FarmAnimal::Pig, view, tick, players, ground).look {
            Some(LookIntent::At { point, .. }) => Some(point),
            _ => None,
        },
    )
}

#[test]
fn a_pig_looks_at_a_player_within_six_blocks_and_never_at_one_farther() {
    let ground = FlatGround {
        side: 128,
        pond: None,
    };
    let centre = DVec3::new(64.0, 0.0, 64.0);
    let players = [player(1, centre)];
    for (distance, sees) in [(5.9, true), (6.1, false)] {
        for key in 0..24u128 {
            let angle = key as f64 * 0.7;
            let position = centre + DVec3::new(angle.cos(), 0.0, angle.sin()) * distance;
            let view = pig(key + 2, position, &ground);
            assert_eq!(
                look_point(&view, &players, &ground).is_some(),
                sees,
                "pig {key} and a player at {distance} blocks"
            );
        }
    }
}

#[test]
fn a_pig_between_two_players_at_one_distance_looks_at_the_lower_uuid() {
    let ground = FlatGround {
        side: 64,
        pond: None,
    };
    let view = pig(9, DVec3::new(32.5, 0.0, 32.5), &ground);
    let east = player(1, DVec3::new(35.5, 0.0, 32.5));
    let west = player(2, DVec3::new(29.5, 0.0, 32.5));
    for players in [[east, west], [west, east]] {
        let point = look_point(&view, &players, &ground);
        assert_eq!(
            point.map(|point| point.x),
            Some(35.5),
            "the tie goes to the lower UUID in the east"
        );
    }
}

#[test]
fn a_pig_in_the_middle_of_a_pond_strolls_to_land_beyond_ten_blocks() {
    let pond = Pond {
        min_x: 20,
        min_z: 20,
        max_x: 43,
        max_z: 43,
    };
    let ground = FlatGround {
        side: 64,
        pond: Some(pond),
    };
    let start = DVec3::new(32.5, 0.0, 32.5);
    let view = pig(1, start, &ground);
    let target = (0..3_000)
        .find_map(|tick| walk(&decide(FarmAnimal::Pig, &view, tick, &[], &ground)))
        .map(|(target, speed)| {
            assert_eq!(speed, 1.0, "only the stroll walks without a hit");
            target
        });
    let target = target.expect("the pig strolls out of the pond");
    assert!(!pond.holds(target), "the stroll ends on land: {target:?}");
    let target = target.bottom_centre();
    let reach = (target.x - start.x).abs().max((target.z - start.z).abs());
    assert!(
        (10.5..=15.5).contains(&reach),
        "the land lies beyond the 10 blocks of L(10, 7) and within the 15 of L(15, 7): {target}"
    );
}

#[test]
fn a_burning_pig_panics_into_the_nearest_water() {
    let ground = FlatGround {
        side: 64,
        pond: Some(Pond {
            min_x: 13,
            min_z: 20,
            max_x: 36,
            max_z: 43,
        }),
    };
    let view = hurt(pig(1, DVec3::new(10.5, 0.0, 32.5), &ground));
    let view = MobView {
        flags: view.flags.union(MobFlags::ON_FIRE),
        ..view
    };
    assert_eq!(
        walk(&decide(FarmAnimal::Pig, &view, HIT_TICK + 1, &[], &ground)),
        Some((BlockPos::new(13, 0, 32), 1.25)),
        "the panic walks into the water 3 blocks east at once"
    );
}

fn panic_modifier(animal: FarmAnimal) -> Option<f32> {
    let ground = FlatGround {
        side: 64,
        pond: None,
    };
    (0..32u128).find_map(|key| {
        let view = hurt(pig(key, DVec3::new(32.5, 0.0, 32.5), &ground));
        walk(&decide(animal, &view, HIT_TICK + 1, &[], &ground)).map(|(_, speed)| speed)
    })
}

#[test]
fn each_farm_animal_panics_at_the_speed_of_its_goal_list() {
    let cases = [
        ("pig", panic_modifier(FarmAnimal::Pig), 1.25),
        ("cow", panic_modifier(FarmAnimal::Cow), 2.0),
        ("sheep", panic_modifier(FarmAnimal::Sheep), 1.25),
        ("chicken", panic_modifier(FarmAnimal::Chicken), 1.4),
    ];
    for (animal, modifier, expected) in cases {
        assert_eq!(modifier, Some(expected), "{animal}");
    }
}

#[test]
fn a_pig_holds_the_jump_in_four_of_five_ticks_in_deep_water_and_in_lava() {
    let ground = FlatGround {
        side: 16,
        pond: None,
    };
    let on_land = pig(1, DVec3::new(8.5, 0.0, 8.5), &ground);
    let in_water = |water_height| MobView {
        water_height,
        ..on_land
    };
    let in_lava = MobView {
        flags: on_land.flags.union(MobFlags::IN_LAVA),
        ..on_land
    };
    let cases = [
        ("land", on_land, 0.0),
        ("shallow water", in_water(0.4), 0.0),
        ("deep water", in_water(0.5), 0.8),
        ("lava", in_lava, 0.8),
    ];
    for (place, view, chance) in cases {
        let turns = 10_000;
        let players: &[PlayerRow] = &[];
        let jumps = (0..turns)
            .filter(|&tick| {
                FarmAnimalGoals::new(FarmAnimal::Pig).holds_jump(&Turn {
                    tick,
                    tick_count: 1,
                    seed: WorldSeed(41),
                    view: &view,
                    players,
                    world: &ground,
                })
            })
            .count() as f64;
        let share = jumps / turns as f64;
        assert!((share - chance).abs() < 0.02, "{place}: {share}");
    }
}
