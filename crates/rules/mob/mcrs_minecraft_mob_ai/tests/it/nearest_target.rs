use core::ops::RangeInclusive;
use mcrs_minecraft_motion_state::FluidContact;

use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::AngryAt;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::CandidateState;
use mcrs_minecraft_mob_ai::CellFlags;
use mcrs_minecraft_mob_ai::CombatFacts;
use mcrs_minecraft_mob_ai::Concealment;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::GroundCell;
use mcrs_minecraft_mob_ai::Keep;
use mcrs_minecraft_mob_ai::NearestTarget;
use mcrs_minecraft_mob_ai::Sight;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetCondition;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::visibility_factor;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_random::WorldSeed;
use mcrs_voxel::BlockPos;

struct WallBelowZero(Vec<Candidate>);

impl TargetCandidates for WallBelowZero {
    fn each_of_types(&self, _: Aabb, _: &[EntityType], each: impl FnMut(Candidate)) {
        self.0.iter().copied().for_each(each);
    }
}

impl GoalWorld for WallBelowZero {
    fn build_height(&self) -> RangeInclusive<i32> {
        -64..=319
    }

    fn cell(&self, _: BlockPos) -> GroundCell {
        GroundCell {
            flags: CellFlags::empty(),
            malus: 0.0,
            walk_value: 0.0,
        }
    }

    fn line_of_sight(&self, _: DVec3, to: DVec3) -> bool {
        to.x >= 0.0
    }
}

#[derive(Clone, Copy)]
struct Seen {
    key: u128,
    x: f64,
    state: CandidateState,
    visibility: f32,
}

fn at(key: u128, x: f64) -> Seen {
    Seen {
        key,
        x,
        state: CandidateState::ALIVE,
        visibility: 1.0,
    }
}

fn found(seen: &[Seen]) -> Option<u128> {
    let candidates = seen
        .iter()
        .map(|seen| Candidate {
            key: EntityUuid::from_u128(seen.key),
            kind: EntityType::Sheep,
            position: DVec3::new(seen.x, 0.0, 0.0),
            eye_height: 1.6,
            state: seen.state,
            visibility: seen.visibility,
            attack_target: None,
        })
        .collect();
    let world = WallBelowZero(candidates);
    let view = MobView {
        key: EntityUuid::from_u128(u128::MAX),
        position: DVec3::ZERO,
        eye_height: 0.8,
        flags: MobFlags::ALIVE,
        fluid: FluidContact::default(),
        idle_time: 0,
        damage: None,
        disabled: ControlFlags::empty(),
        path: Progress::Idle,
    };
    let mut goal = NearestTarget::new(
        &[EntityType::Sheep],
        TargetCondition::Any,
        0,
        Keep::Unseen(Sight::Required),
        Part(0),
    );
    let turn = Turn {
        tick: 1,
        tick_count: 1,
        seed: WorldSeed(1),
        view: &view,
        players: [].as_slice(),
        world: &world,
        combat: CombatFacts {
            bounds: Aabb::of_entity(DVec3::ZERO, 0.6, 0.85),
            follow_range: 16.0,
            difficulty: Difficulty::Normal,
            attack_target: None,
            hurt_by: None,
            angry_at: AngryAt::Nobody,
            universal_anger: false,
        },
    };
    goal.can_start(&turn, &mut AiScratch::default());
    let mut intents = Intents::default();
    goal.start(&mut intents);
    intents
        .target
        .and_then(|intent| intent.target)
        .map(|key| key.as_u128())
}

#[test]
fn the_nearest_target_that_the_mob_can_see_and_attack() {
    let hidden = visibility_factor(Concealment {
        sneaking: false,
        invisible_armor: Some(0),
    });
    let sneaking = visibility_factor(Concealment {
        sneaking: true,
        invisible_armor: None,
    });
    let creative = CandidateState::ALIVE.union(CandidateState::INVULNERABLE);
    let cases: [(&str, Vec<Seen>, Option<u128>); 8] = [
        ("the nearer one", vec![at(1, 5.0), at(2, 3.0)], Some(2)),
        ("behind a wall", vec![at(1, 5.0), at(2, -3.0)], Some(1)),
        ("out of range", vec![at(1, 17.0)], None),
        (
            "sneaking far",
            vec![Seen {
                visibility: sneaking,
                ..at(1, 14.0)
            }],
            None,
        ),
        (
            "sneaking near",
            vec![Seen {
                visibility: sneaking,
                ..at(1, 12.0)
            }],
            Some(1),
        ),
        (
            "invisible within two blocks",
            vec![Seen {
                visibility: hidden,
                ..at(1, 1.5)
            }],
            Some(1),
        ),
        (
            "invisible farther",
            vec![Seen {
                visibility: hidden,
                ..at(1, 3.0)
            }],
            None,
        ),
        (
            "creative",
            vec![
                Seen {
                    state: creative,
                    ..at(1, 2.0)
                },
                at(2, 6.0),
            ],
            Some(2),
        ),
    ];
    for (name, seen, expected) in cases {
        assert_eq!(found(&seen), expected, "{name}");
    }
}
