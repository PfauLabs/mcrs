use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{MotionRow, Pushable, StuckIgnore, TravelGate, motion_row};

#[derive(Debug, PartialEq)]
struct Flags {
    stuck_ignore: StuckIgnore,
    travel_gate: TravelGate,
    pushable: Pushable,
    push_targets: PushTargets,
    water_drag: f32,
}

const DEFAULT: Flags = Flags {
    stuck_ignore: StuckIgnore::None,
    travel_gate: TravelGate::Saved,
    pushable: Pushable::Living,
    push_targets: PushTargets::Each,
    water_drag: 0.8,
};

fn flags(row: MotionRow) -> Flags {
    Flags {
        stuck_ignore: row.stuck_ignore,
        travel_gate: row.travel_gate,
        pushable: row.pushable,
        push_targets: row.push_targets,
        water_drag: row.water_drag,
    }
}

#[test]
fn phy_ord_009_each_exception_of_the_list_changes_the_default_of_its_type() {
    let ignores = |effect| Flags {
        stuck_ignore: StuckIgnore::One(effect),
        ..DEFAULT
    };
    let cases = [
        (EntityType::Pig, DEFAULT),
        (
            EntityType::Wither,
            Flags {
                stuck_ignore: StuckIgnore::Every,
                ..DEFAULT
            },
        ),
        (EntityType::Spider, ignores(InsideEffect::Cobweb)),
        (EntityType::CaveSpider, ignores(InsideEffect::Cobweb)),
        (EntityType::Frostbite, ignores(InsideEffect::PowderSnow)),
        (EntityType::Fox, ignores(InsideEffect::SweetBerryBush)),
        (EntityType::Bee, ignores(InsideEffect::SweetBerryBush)),
        (
            EntityType::ArmorStand,
            Flags {
                travel_gate: TravelGate::MarkerOrNoGravity,
                pushable: Pushable::Never,
                push_targets: PushTargets::None,
                ..DEFAULT
            },
        ),
        (
            EntityType::Bat,
            Flags {
                pushable: Pushable::Never,
                push_targets: PushTargets::None,
                ..DEFAULT
            },
        ),
        (
            EntityType::Parrot,
            Flags {
                pushable: Pushable::Always,
                push_targets: PushTargets::NotPlayers,
                ..DEFAULT
            },
        ),
        (
            EntityType::PolarBear,
            Flags {
                water_drag: 0.98,
                ..DEFAULT
            },
        ),
        (
            EntityType::SkeletonHorse,
            Flags {
                water_drag: 0.96,
                ..DEFAULT
            },
        ),
    ];
    for (entity_type, expected) in cases {
        let row = motion_row(entity_type).expect("the type has a motion row");
        assert_eq!(flags(row), expected, "{entity_type:?}");
    }
}
