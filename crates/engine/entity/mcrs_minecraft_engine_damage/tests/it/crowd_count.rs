use glam::DVec3;
use mcrs_minecraft_engine_damage::{CrowdCounts, CrowdMember, Seat};
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};

use crate::scene;
use crate::scene::{CrowdHit, Executor};

const CROWDED: u128 = 2;
const LIMIT: i64 = 23;

fn crowd_hit_lands(members: &[(u128, Seat)], killed: &[u128], candidates: u32, free: u32) -> bool {
    let mut app = scene::app(Executor::Single);
    let lower = scene::living(&mut app, 1, 1.0);
    let crowded = scene::living(&mut app, CROWDED, 20.0);
    let higher = scene::living(&mut app, 3, 1.0);
    for entity in [lower, higher] {
        let mut motion = app
            .world_mut()
            .get_mut::<MotionState>(entity)
            .expect("a living entity");
        motion.0.body.position = DVec3::new(1000.5, 64.0, -1000.5);
    }
    let command = WriterKey::Command { sequence: 0 };
    for &key in killed {
        let target = if key == 1 { lower } else { higher };
        scene::push_in_pass(&mut app, scene::request(target, 100.0, 0, command));
    }
    let writer = WriterKey::Entity {
        key: EntityUuid::from_u128(CROWDED),
    };
    let members = members
        .iter()
        .map(|&(key, seat)| CrowdMember {
            key: EntityUuid::from_u128(key),
            seat,
        })
        .collect();
    scene::push_in_pass(
        &mut app,
        scene::Request {
            crowd: Some(CrowdHit {
                members,
                counts: CrowdCounts { candidates, free },
                limit: LIMIT,
            }),
            ..scene::request(crowded, 1.0, 0, writer)
        },
    );
    scene::tick(&mut app);
    scene::damaged(&app)
        .iter()
        .any(|damaged| damaged.target == crowded)
}

#[test]
fn the_crowd_count_leaves_out_only_the_listed_lower_keys_that_died_in_the_apply() {
    use Seat::{Free, Passenger};
    for (case, members, killed, candidates, free, lands) in [
        (
            "a lower key that dies leaves the count",
            &[(1, Free)][..],
            &[1][..],
            24,
            24,
            false,
        ),
        (
            "a lower key that lives stays",
            &[(1, Free)],
            &[],
            24,
            24,
            true,
        ),
        (
            "a higher key that dies later stays",
            &[(3, Free)],
            &[3],
            24,
            24,
            true,
        ),
        (
            "a death outside the list does not count",
            &[],
            &[1],
            24,
            24,
            true,
        ),
        (
            "a dead free rider leaves both counts",
            &[(1, Free)],
            &[1],
            25,
            24,
            false,
        ),
        (
            "a dead passenger leaves only the count",
            &[(1, Passenger)],
            &[1],
            25,
            24,
            true,
        ),
    ] {
        assert_eq!(
            crowd_hit_lands(members, killed, candidates, free),
            lands,
            "{case}"
        );
    }
}

#[test]
fn a_packet_crowd_hit_leaves_out_a_listed_key_that_died_before_a_lower_key() {
    let mut app = scene::app(Executor::Single);
    let lower = scene::living(&mut app, 1, 1.0);
    let crowded = scene::living(&mut app, CROWDED, 20.0);
    let higher = scene::living(&mut app, 3, 1.0);
    let command = WriterKey::Command { sequence: 0 };
    for target in [higher, lower] {
        scene::push(&mut app, scene::request(target, 100.0, 0, command));
    }
    let writer = WriterKey::Entity {
        key: EntityUuid::from_u128(CROWDED),
    };
    scene::push(
        &mut app,
        scene::Request {
            crowd: Some(CrowdHit {
                members: vec![CrowdMember {
                    key: EntityUuid::from_u128(3),
                    seat: Seat::Free,
                }],
                counts: CrowdCounts {
                    candidates: 24,
                    free: 24,
                },
                limit: LIMIT,
            }),
            ..scene::request(crowded, 1.0, 0, writer)
        },
    );
    scene::tick(&mut app);
    assert!(
        !scene::damaged(&app)
            .iter()
            .any(|damaged| damaged.target == crowded),
        "the listed key died earlier in the queue, so the crowd is not over the limit"
    );
}
