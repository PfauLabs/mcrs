use crate::probe::*;
use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block_behaviour::{PlacedCell, Placement, WriteKind, WriteRefusal};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_simulation::{BlockWrite, MessageBody, Phase, PlaceWrite, StepOutput};
use mcrs_minecraft_volume::{Access, Denied};
use mcrs_voxel::{BlockPos, BlockStateId};

fn run_set(host: Host, rules: Vec<Rule>, pos: BlockPos, state: BlockStateId, flags: u32) -> Runner {
    run_set_out(host, rules, pos, state, flags).0
}

fn run_set_out(
    host: Host,
    rules: Vec<Rule>,
    pos: BlockPos,
    state: BlockStateId,
    flags: u32,
) -> (Runner, StepOutput<ProbeKinds>) {
    let mut runner = Runner::new(host, rules);
    let out = runner
        .step(100, Phase::Ingress, &[set_message(0, pos, state, flags)])
        .expect("owned message");
    (runner, out)
}

type Row = (u32, usize, usize, bool);
type Observed = (usize, usize, bool);

const ROWS: [Row; 9] = [
    (3, 6, 6, true),
    (2, 0, 6, true),
    (18, 0, 0, true),
    (1, 6, 6, true),
    (515, 6, 6, false),
    (816, 0, 0, false),
    (11, 6, 6, true),
    (35, 6, 6, true),
    (260, 0, 6, true),
];

fn check_sim_set_001(row: Row, observed: Observed) -> Result<(), String> {
    let (flags, neighbours, shapes, placed) = row;
    let (seen_neighbours, seen_shapes, seen_placed) = observed;
    let mut wrong = Vec::new();
    if seen_neighbours != neighbours {
        wrong.push(format!(
            "{seen_neighbours} neighbour updates, expected {neighbours}"
        ));
    }
    if seen_shapes != shapes {
        wrong.push(format!("{seen_shapes} shape updates, expected {shapes}"));
    }
    if seen_placed != placed {
        wrong.push(format!("placed {seen_placed}, expected {placed}"));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!("flags {flags}: {}", wrong.join("; ")))
    }
}

fn observe_set(flags: u32) -> Observed {
    let p = at(8, 8, 8);
    let message = inbound(
        stamp(1, 0),
        MessageBody::Set {
            kind: WriteKind::Set,
            pos: p,
            state: B,
            flags: BlockUpdateFlags::from_bits_retain(flags),
            limit: 512,
        },
    );
    let mut runner = Runner::new(filled(&[(0, 0, 0)]), Vec::new());
    runner
        .step(100, Phase::Ingress, &[message])
        .expect("owned message");
    let log = runner.behaviour.log();
    let placed = log
        .iter()
        .any(|entry| matches!(entry, Entry::Placed { pos, new, .. } if *pos == p && *new == B));
    (
        neighbour_entries(&log).len(),
        shape_entries(&log).len(),
        placed,
    )
}

#[test]
fn sim_set_001_each_flag_word_has_its_effects() {
    for row in ROWS {
        assert_eq!(check_sim_set_001(row, observe_set(row.0)), Ok(()));
    }

    let ignores_bit_0 = ROWS.iter().find(|row| row.0 == 2).copied();
    assert!(ignores_bit_0.is_some_and(|row| check_sim_set_001(row, (6, 6, true)).is_err()));
}

fn describe(entry: &Entry) -> String {
    match entry {
        Entry::Removed { pos, old, .. } => format!("removal at {pos:?} of {old:?}"),
        Entry::Placed { pos, new, .. } => format!("placement at {pos:?} of {new:?}"),
        Entry::Neighbour { pos, source, .. } => {
            format!("direct neighbour update at {pos:?} with source {source:?}")
        }
        Entry::Shape {
            pos,
            neighbour_state,
            ..
        } => format!("direct shape update at {pos:?} carrying {neighbour_state:?}"),
        other => format!("{other:?}"),
    }
}

fn step_three_entries(log: &[Entry]) -> Vec<Entry> {
    log.iter()
        .filter(|entry| {
            matches!(
                entry,
                Entry::Removed { .. }
                    | Entry::Placed { .. }
                    | Entry::Neighbour { .. }
                    | Entry::Shape { .. }
            )
        })
        .copied()
        .collect()
}

fn direct_neighbour(pos: BlockPos, source: ProbeBlock) -> Entry {
    Entry::Neighbour {
        pos,
        state: A,
        source,
        moved_by_piston: false,
    }
}

fn direct_shape(p: BlockPos, direction: Direction, carried: BlockStateId) -> Entry {
    Entry::Shape {
        pos: offset(p, direction),
        state: A,
        from: direction.opposite(),
        neighbour: p,
        neighbour_state: carried,
    }
}

fn first_difference(seen: &[Entry], expected: &[Entry]) -> Result<(), String> {
    for index in 0..seen.len().max(expected.len()) {
        match (seen.get(index), expected.get(index)) {
            (Some(found), Some(wanted)) if found == wanted => {}
            (found, wanted) => {
                return Err(format!(
                    "found {}, expected {}",
                    found.map_or("nothing".to_owned(), describe),
                    wanted.map_or("nothing".to_owned(), describe)
                ));
            }
        }
    }
    Ok(())
}

fn check_sim_set_002_direct_updates_after_a_replacement(
    log: &[Entry],
    p: BlockPos,
) -> Result<(), String> {
    let mut expected = vec![
        Entry::Removed {
            now: 100,
            pos: p,
            old: A,
            moved_by_piston: false,
        },
        Entry::Placed {
            now: 100,
            pos: p,
            new: B,
            old: A,
            moved_by_piston: false,
        },
    ];
    expected.extend(
        NEIGHBOUR_ORDER
            .iter()
            .map(|d| direct_neighbour(offset(p, *d), BLOCK_A)),
    );
    expected.extend(SHAPE_ORDER.iter().map(|d| direct_shape(p, *d, B)));
    first_difference(&step_three_entries(log), &expected)
}

#[test]
fn sim_set_002_direct_updates_follow_removal_and_placement_and_carry_the_old_block() {
    let p = at(8, 8, 8);
    let runner = run_set(filled(&[(0, 0, 0)]), Vec::new(), p, B, 3);
    let log = runner.behaviour.log();
    assert_eq!(
        check_sim_set_002_direct_updates_after_a_replacement(&log, p),
        Ok(())
    );

    let new_block_as_source: Vec<Entry> = log
        .iter()
        .map(|entry| match entry {
            Entry::Neighbour {
                pos,
                state,
                moved_by_piston,
                ..
            } => Entry::Neighbour {
                pos: *pos,
                state: *state,
                source: BLOCK_B,
                moved_by_piston: *moved_by_piston,
            },
            other => *other,
        })
        .collect();
    assert!(check_sim_set_002_direct_updates_after_a_replacement(&new_block_as_source, p).is_err());
}

fn check_sim_set_002_same_state(log: &[Entry], writes: usize) -> Result<(), String> {
    let sets: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry, Entry::Set { .. }))
        .map(|(index, _)| index)
        .collect();
    let [first, second] = sets.as_slice() else {
        return Err(format!("{} sets were logged, expected two", sets.len()));
    };
    if *second != first + 1 {
        return Err(format!(
            "the second set logged {} entries before it returned",
            second - first - 1
        ));
    }
    let results: Vec<bool> = [first, second]
        .iter()
        .filter_map(|index| match log.get(**index) {
            Some(Entry::Set { result, .. }) => Some(*result),
            _ => None,
        })
        .collect();
    if results != [true, false] {
        return Err(format!("the sets answered {results:?}"));
    }
    if writes == 1 {
        Ok(())
    } else {
        Err(format!("{writes} writes, expected one"))
    }
}

#[test]
fn sim_set_002_setting_the_same_state_again_does_nothing() {
    let (p, tick) = (at(8, 8, 8), at(12, 8, 12));
    let set = Action::Set {
        pos: p,
        state: B,
        flags: 3,
        limit: 512,
    };
    let rules = vec![Rule::on(Hook::BlockTick, tick, vec![set, set]).once()];
    let mut runner = Runner::new(filled(&[(0, 0, 0)]), rules);
    let trigger = [block_tick_message(0, tick, BLOCK_A, 100)];
    let out = runner
        .step(100, Phase::BlockTicks, &trigger)
        .expect("owned message");
    let log = runner.behaviour.log();
    assert_eq!(check_sim_set_002_same_state(&log, out.writes.len()), Ok(()));

    let mut noisy = log.clone();
    if let Some(second) = noisy
        .iter()
        .rposition(|entry| matches!(entry, Entry::Set { .. }))
    {
        noisy.splice(
            second..second,
            [direct_neighbour(offset(p, Direction::West), BLOCK_A)],
        );
    }
    assert!(check_sim_set_002_same_state(&noisy, out.writes.len()).is_err());
}

fn check_sim_set_002_direct_updates_after_a_second_set(
    log: &[Entry],
    p: BlockPos,
) -> Result<(), String> {
    let neighbours = neighbour_entries(log);
    if let Some((pos, _, _)) = neighbours.iter().find(|(_, _, source)| *source == BLOCK_A) {
        return Err(format!(
            "found the first set's direct neighbour update at {pos:?} with source {BLOCK_A:?}"
        ));
    }
    let second_set: Vec<Entry> = NEIGHBOUR_ORDER
        .iter()
        .map(|d| direct_neighbour(offset(p, *d), BLOCK_B))
        .collect();
    let found: Vec<Entry> = log
        .iter()
        .filter(|entry| matches!(entry, Entry::Neighbour { .. }))
        .copied()
        .collect();
    first_difference(&found, &second_set)?;
    let shapes = shape_entries(log);
    match shapes.iter().find(|(_, _, _, carried)| *carried != C) {
        Some((pos, ..)) => Err(format!(
            "found a direct shape update at {pos:?} that does not carry the second set's state"
        )),
        None if shapes.len() == 6 => Ok(()),
        None => Err(format!(
            "found {} direct shape updates, expected the second set's six",
            shapes.len()
        )),
    }
}

#[test]
fn sim_set_002_a_placement_that_sets_again_skips_the_first_sets_direct_updates() {
    let p = at(8, 8, 8);
    let rules = vec![
        Rule::on(
            Hook::Placed,
            p,
            vec![Action::Set {
                pos: p,
                state: C,
                flags: 3,
                limit: 512,
            }],
        )
        .once(),
    ];
    let runner = run_set(filled(&[(0, 0, 0)]), rules, p, B, 3);
    assert_eq!(runner.host.state(p), C);
    let log = runner.behaviour.log();
    assert_eq!(
        check_sim_set_002_direct_updates_after_a_second_set(&log, p),
        Ok(())
    );

    let mut with_first_set = log.clone();
    with_first_set.extend(
        NEIGHBOUR_ORDER
            .iter()
            .map(|d| direct_neighbour(offset(p, *d), BLOCK_A)),
    );
    assert!(check_sim_set_002_direct_updates_after_a_second_set(&with_first_set, p).is_err());
}

fn check_sim_set_002_removal(
    log: &[Entry],
    p: BlockPos,
    old: BlockStateId,
    runs: bool,
) -> Result<(), String> {
    let removals = log
        .iter()
        .filter(|entry| matches!(entry, Entry::Removed { pos, old: was, .. } if *pos == p && *was == old))
        .count();
    match (runs, removals) {
        (true, 1) | (false, 0) => Ok(()),
        _ => Err(format!(
            "{removals} removals of {old:?} at {p:?}, runs expected: {runs}"
        )),
    }
}

#[test]
fn sim_set_002_a_rail_replaced_by_another_rail_shape_runs_its_removal() {
    let p = at(8, 8, 8);
    let mut host = filled(&[(0, 0, 0)]);
    host.put(p, RAIL_FLAT);
    let runner = run_set(host, Vec::new(), p, RAIL_SLOPED, 1);
    let rail_log = runner.behaviour.log();
    assert_eq!(
        check_sim_set_002_removal(&rail_log, p, RAIL_FLAT, true),
        Ok(())
    );

    let runner = run_set(filled(&[(0, 0, 0)]), Vec::new(), p, A_OTHER, 1);
    assert_eq!(
        check_sim_set_002_removal(&runner.behaviour.log(), p, A, false),
        Ok(())
    );

    let without_removal: Vec<Entry> = rail_log
        .iter()
        .filter(|entry| !matches!(entry, Entry::Removed { .. }))
        .copied()
        .collect();
    assert!(check_sim_set_002_removal(&without_removal, p, RAIL_FLAT, true).is_err());
}

fn check_sim_set_002_piston_move(log: &[Entry], p: BlockPos) -> Result<(), String> {
    let removed = log.iter().any(
        |entry| matches!(entry, Entry::Removed { pos, moved_by_piston: true, .. } if *pos == p),
    );
    let placed = log.iter().any(
        |entry| matches!(entry, Entry::Placed { pos, moved_by_piston: true, .. } if *pos == p),
    );
    if !removed {
        return Err("the removal did not run as moved by a piston".to_owned());
    }
    if !placed {
        return Err("the placement did not run as moved by a piston".to_owned());
    }
    match neighbour_entries(log).first() {
        Some((pos, ..)) => Err(format!(
            "found a neighbour update at {pos:?} without notify-neighbours"
        )),
        None => Ok(()),
    }
}

#[test]
fn sim_set_002_piston_move_runs_the_removal_without_notify_neighbours() {
    let p = at(8, 8, 8);
    let runner = run_set(filled(&[(0, 0, 0)]), Vec::new(), p, B, 64);
    let log = runner.behaviour.log();
    assert_eq!(check_sim_set_002_piston_move(&log, p), Ok(()));

    let without_removal: Vec<Entry> = log
        .iter()
        .filter(|entry| !matches!(entry, Entry::Removed { .. }))
        .copied()
        .collect();
    assert!(check_sim_set_002_piston_move(&without_removal, p).is_err());
}

fn check_sim_set_004(
    log: &[Entry],
    above: BlockPos,
    final_state: BlockStateId,
    expected: BlockStateId,
) -> Result<(), String> {
    let updated: Vec<BlockPos> = neighbour_entries(log)
        .into_iter()
        .filter(|(_, _, source)| *source == BLOCK_NEEDS_SUPPORT)
        .map(|(pos, _, _)| pos)
        .collect();
    let around_destroyed = around(above, &NEIGHBOUR_ORDER);
    if updated != around_destroyed {
        return Err(format!(
            "the destroyed block's neighbours were updated at {updated:?}, expected {around_destroyed:?}"
        ));
    }
    if final_state == expected {
        Ok(())
    } else {
        Err(format!(
            "the destroyed block left {final_state:?}, expected {expected:?}"
        ))
    }
}

#[test]
fn sim_set_004_a_block_a_shape_update_turns_to_air_updates_its_neighbours() {
    let p = at(8, 8, 8);
    let above = offset(p, Direction::Up);
    for (held, left) in [(NEEDS_SUPPORT, AIR), (NEEDS_SUPPORT_WET, SOURCE)] {
        let mut host = filled(&[(0, 0, 0)]);
        host.put(above, held);
        let runner = run_set(host, Vec::new(), p, AIR, 3);
        let log = runner.behaviour.log();
        let state = runner.host.state(above);
        assert_eq!(check_sim_set_004(&log, above, state, left), Ok(()));

        let silent: Vec<Entry> = log
            .iter()
            .filter(|entry| !matches!(entry, Entry::Neighbour { source, .. } if *source == BLOCK_NEEDS_SUPPORT))
            .copied()
            .collect();
        assert!(check_sim_set_004(&silent, above, state, left).is_err());
    }
}

fn run_removal_then_place(
    beside: BlockStateId,
    placed: BlockStateId,
    remove_first: bool,
) -> (BlockStateId, Vec<mcrs_minecraft_simulation::Destroyed>) {
    let p = at(8, 8, 8);
    let neighbour = offset(p, Direction::East);
    let below = offset(p, Direction::Down);
    let mut host = filled(&[(0, 0, 0)]);
    host.put(p, AIR);
    host.put(neighbour, beside);
    host.put(below, beside);
    let mut runner = Runner::new(host, Vec::new());
    if remove_first {
        let removals = [
            set_message(0, neighbour, AIR, 3),
            set_message(1, below, AIR, 3),
        ];
        runner
            .step(100, Phase::Ingress, &removals)
            .expect("owned messages");
    }
    let out = runner.place(100, &place_write(p, placed));
    (runner.host.state(p), out.destroyed)
}

#[test]
fn sim_plc_001_a_place_reads_the_world_after_the_earlier_writes_of_its_batch() {
    let rows = [(false, C), (true, B)];
    for (remove_first, expected) in rows {
        let (state, _) = run_removal_then_place(A, B, remove_first);
        assert_eq!(state, expected, "remove first: {remove_first}");
    }
}

#[test]
fn sim_plc_002_a_place_whose_support_an_earlier_write_removed_is_refused_without_a_drop() {
    let (kept, none) = run_removal_then_place(A, NEEDS_SUPPORT, false);
    assert_eq!((kept, none.len()), (NEEDS_SUPPORT, 0));
    let (state, destroyed) = run_removal_then_place(A, NEEDS_SUPPORT, true);
    assert_eq!(state, AIR);
    assert!(destroyed.is_empty());
}

#[test]
fn sim_plc_out_a_place_reports_the_state_that_it_wrote_or_the_reason_of_its_refusal() {
    let p = at(8, 8, 8);
    let east = offset(p, Direction::East);
    let below = offset(p, Direction::Down);
    let inside = Aabb::new(p.as_dvec3() + 0.25, p.as_dvec3() + 0.75);
    let far = place_write(p, A).bounds;
    let rows = [
        (B, A, Vec::new(), far, None, C),
        (
            NEEDS_SUPPORT,
            AIR,
            Vec::new(),
            far,
            Some(WriteRefusal::Unsupported),
            AIR,
        ),
        (A, A, vec![inside], far, Some(WriteRefusal::Obstructed), AIR),
        (
            A,
            A,
            Vec::new(),
            inside,
            Some(WriteRefusal::Obstructed),
            AIR,
        ),
    ];
    for (placed, under, entities, placer, refusal, after) in rows {
        let mut host = filled(&[(0, 0, 0)]);
        host.put(p, AIR);
        host.put(east, A);
        host.put(below, under);
        let mut runner = Runner::new(host, Vec::new());
        runner.entities = ProbeOccupants(entities);
        let out = runner.place(
            100,
            &PlaceWrite {
                bounds: placer,
                ..place_write(p, placed)
            },
        );
        assert_eq!(out.report.first_refusal, refusal, "{placed:?}");
        assert_eq!(
            out.report.changed_writes,
            u32::from(refusal.is_none()),
            "{placed:?}"
        );
        assert_eq!(runner.host.state(p), after, "{placed:?}");
        assert!(out.destroyed.is_empty(), "{placed:?}");
    }
}

#[test]
fn paired_placement_publishes_only_changed_cells_and_restores_on_refusal() {
    let target = at(8, 8, 8);
    let other = offset(target, Direction::Up);
    let write = |pos| BlockWrite {
        pos,
        old: A,
        new: B,
        flags: BlockUpdateFlags::ALL,
    };
    let denied = Err(Denied::ReadOnly);
    let refused = Some(WriteRefusal::NotWritable);
    let first = write(target);
    let last = write(other);

    let one_write = vec![Ok(()), denied];
    let restored = vec![Ok(()), denied, Ok(())];
    for (before, access, expected, result, after) in [
        ([B, B], vec![denied], vec![], None, [B, B]),
        ([A, B], one_write.clone(), vec![first], None, [B, B]),
        ([B, A], one_write, vec![last], None, [B, B]),
        ([A, A], vec![], vec![first, last], None, [B, B]),
        ([A, A], restored, vec![], refused, [A, A]),
    ] {
        let mut host = filled(&[(0, 0, 0)]);
        let [lower, upper] = before;
        host.put(target, lower);
        host.put(other, upper);
        host.write_access = access.into();
        let mut runner = Runner::new(host, Vec::new());
        runner.behaviour.placement = Some(Placement {
            target,
            state: B,
            additional: Some(PlacedCell {
                pos: other,
                state: B,
            }),
        });
        let out = runner.place(100, &place_write(target, B));
        assert_eq!(out.report.first_refusal, result);
        assert_eq!(out.report.changed_writes as usize, expected.len());
        assert_eq!(out.writes, expected);
        assert_eq!([target, other].map(|pos| runner.host.state(pos)), after);
        let placed = runner
            .behaviour
            .log()
            .into_iter()
            .filter(|entry| matches!(entry, Entry::Placed { .. }))
            .collect::<Vec<_>>();
        let callbacks = expected
            .iter()
            .map(|write| Entry::Placed {
                now: 100,
                pos: write.pos,
                new: B,
                old: A,
                moved_by_piston: false,
            })
            .collect::<Vec<_>>();
        assert_eq!(placed, callbacks);
    }
}

#[test]
fn sim_plc_tck_a_place_that_clicks_the_block_of_an_earlier_place_targets_the_next_position() {
    let p = at(8, 8, 8);
    let above = offset(p, Direction::Up);
    let mut host = filled(&[(0, 0, 0)]);
    host.put(p, AIR);
    host.put(above, AIR);
    let mut runner = Runner::new(host, Vec::new());
    for (placed, target) in [(A, p), (NEEDS_SUPPORT, above)] {
        let out = runner.place(100, &place_write(p, placed));
        let written: Vec<BlockPos> = out.writes.iter().map(|write| write.pos).collect();
        assert_eq!(written, [target]);
    }
    assert_eq!(
        (runner.host.state(p), runner.host.state(above)),
        (A, NEEDS_SUPPORT)
    );
}

#[test]
fn sim_plc_003_a_place_beside_a_section_it_cannot_read_is_refused() {
    let p = at(15, 8, 8);
    let west = offset(p, Direction::West);
    for access in [Access::Foreign, Access::Unloaded] {
        let mut host = filled(&[(0, 0, 0)]);
        host.put(west, A);
        host.set_access(section(1, 0, 0), access);
        host.put(p, AIR);
        let before = host.state(p);
        let mut runner = Runner::new(host, Vec::new());
        let out = runner.place(100, &place_write(p, A_OTHER));
        assert_eq!(runner.host.state(p), before, "{access:?}");
        assert_ne!(before, A_OTHER, "{access:?}");
        assert!(out.writes.is_empty(), "{access:?}");
    }
}

#[test]
fn sim_plc_lod_a_place_whose_support_is_unreadable_is_refused_without_effect() {
    let p = at(8, 16, 8);
    for access in [Access::Foreign, Access::Unloaded] {
        let mut host = filled(&[(0, 1, 0)]);
        host.set_access(section(0, 0, 0), access);
        host.put(p, AIR);
        let before = host.state(p);
        let mut runner = Runner::new(host, Vec::new());
        let out = runner.place(100, &place_write(p, NEEDS_SUPPORT));
        assert_eq!(runner.host.state(p), before, "{access:?}");
        assert!(out.writes.is_empty(), "{access:?}");
        assert!(out.destroyed.is_empty(), "{access:?}");
        assert_eq!(
            out.report.first_refusal,
            Some(WriteRefusal::Unloaded),
            "{access:?}"
        );
    }
}

#[test]
fn sim_plc_tck_a_placed_callback_that_replaces_the_block_keeps_the_replacement() {
    let p = at(8, 8, 8);
    let rules = vec![
        Rule::on(
            Hook::Placed,
            p,
            vec![Action::Set {
                pos: p,
                state: B,
                flags: 3,
                limit: 512,
            }],
        )
        .once(),
    ];
    let mut host = filled(&[(0, 0, 0)]);
    host.put(p, AIR);
    let mut runner = Runner::new(host, rules);
    let out = runner.place(100, &place_write(p, NEEDS_SUPPORT));
    assert_eq!(runner.host.state(p), B);
    assert!(out.destroyed.is_empty());
}

#[test]
fn con_run_001_a_non_strict_set_adapts_each_side_that_it_does_not_give() {
    let p = at(8, 8, 8);
    let east = offset(p, Direction::East);
    let east_listed = PropertySet::EMPTY.with(0).expect("index in range");
    let rows = [(PropertySet::EMPTY, C), (east_listed, B)];
    for (listed, expected) in rows {
        let mut host = filled(&[(0, 0, 0)]);
        host.put(east, A);
        let mut runner = Runner::new(host, Vec::new());
        runner
            .step(100, Phase::Ingress, &[adapt_message(0, p, B, listed)])
            .expect("owned messages");
        assert_eq!(runner.host.state(p), expected, "{listed:?}");
    }
}

#[test]
fn cmd_fill_008_an_adapt_reads_a_section_it_cannot_load_as_air() {
    let p = at(15, 8, 8);
    let mut host = filled(&[(0, 0, 0)]);
    host.set_access(section(1, 0, 0), Access::Unloaded);
    let before = host.state(p);
    let mut runner = Runner::new(host, Vec::new());
    let out = runner
        .step(
            100,
            Phase::Ingress,
            &[adapt_message(0, p, B, PropertySet::EMPTY)],
        )
        .expect("owned messages");
    assert_ne!(runner.host.state(p), before);
    assert_eq!(out.report.refused_sets, 0);
    assert_eq!(out.report.first_refusal, None);
}

#[test]
fn paired_placement_skips_a_state_replaced_by_the_first_hook() {
    let target = at(8, 8, 8);
    let other = offset(target, Direction::Up);
    let replace = Action::Set {
        pos: other,
        state: A_OTHER,
        flags: 3,
        limit: 512,
    };
    let rules = vec![Rule::on(Hook::Placed, target, vec![replace]).once()];
    let mut host = filled(&[(0, 0, 0)]);
    host.put(target, AIR);
    host.put(other, C);
    let mut runner = Runner::new(host, rules);
    runner.behaviour.placement = Some(Placement {
        target,
        state: B,
        additional: Some(PlacedCell {
            pos: other,
            state: A,
        }),
    });
    let out = runner.place(100, &place_write(target, B));
    assert_eq!(out.report.changed_writes, 2);
    assert_eq!(runner.host.state(other), A_OTHER);
    let removed = runner
        .behaviour
        .log()
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Removed { pos, old, .. } if pos == other => Some(old),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(removed, [C]);
    let callbacks = runner
        .behaviour
        .log()
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Placed { pos, new, .. } => Some((pos, new)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(callbacks, [(target, B), (other, A_OTHER)]);
}

#[test]
fn paired_placement_continues_after_its_own_removal_hook_changes_the_state() {
    let target = at(8, 8, 8);
    let other = offset(target, Direction::Up);
    let replace = Action::Set {
        pos: target,
        state: A_OTHER,
        flags: 3,
        limit: 512,
    };
    let rules = vec![Rule::on(Hook::Removed, target, vec![replace]).once()];
    let mut host = filled(&[(0, 0, 0)]);
    host.put(target, C);
    let mut runner = Runner::new(host, rules);
    runner.behaviour.placement = Some(Placement {
        target,
        state: A,
        additional: Some(PlacedCell {
            pos: other,
            state: B,
        }),
    });
    let out = runner.place(100, &place_write(target, A));
    assert_eq!(out.report.changed_writes, 2);
    assert_eq!(runner.host.state(target), A_OTHER);
    let callbacks = runner
        .behaviour
        .log()
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Placed { pos, new, .. } => Some((pos, new)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(callbacks, [(target, A_OTHER), (target, A), (other, B)]);
}
