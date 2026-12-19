use std::sync::LazyLock;

use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_support::{BlockConnections, GivenProps};
use mcrs_minecraft_core::{Direction, direction::DirectionSet};
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_voxel::{BlockPos, BlockStateId};

const P: BlockPos = BlockPos::new(0, 64, 0);
const FIXTURE: &str = include_str!("../fixtures/vanilla/connections.txt");

static WORLD: LazyLock<(&'static BlockDefinitions, BlockConnections)> = LazyLock::new(|| {
    let defs: &'static BlockDefinitions = &test_corpus().0;
    (defs, BlockConnections::bake(defs, test_registries()))
});

fn state(text: &str) -> BlockStateId {
    let (name, props) = text.trim().split_once('[').unwrap_or((text.trim(), ""));
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let entry = WORLD
        .0
        .block(&format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("unknown block {name} in {text:?}"));
    props
        .trim_end_matches(']')
        .split(',')
        .filter(|pair| !pair.is_empty())
        .fold(entry.default_state_id, |cur, pair| {
            let (k, v) = pair.split_once('=').expect("k=v");
            entry
                .with_text(cur, k.trim(), v.trim())
                .unwrap_or_else(|| panic!("bad {pair:?} in {text:?}"))
        })
}

fn describe(id: BlockStateId) -> String {
    let Some(entry) = WORLD.0.owner(id) else {
        return format!("state({})", id.number());
    };
    let mut props: Vec<String> = entry
        .properties
        .0
        .iter()
        .filter_map(|prop| {
            let text = match entry.value_of(id, &prop.name)? {
                PropertyValue::Str(s) => s.to_string(),
                PropertyValue::Int(n) => n.to_string(),
                PropertyValue::Bool(b) => b.to_string(),
            };
            Some(format!("{}={text}", prop.name))
        })
        .collect();
    props.sort();
    let short = entry.identifier.to_string();
    let short = short.strip_prefix("minecraft:").unwrap_or(&short);
    if props.is_empty() {
        short.to_owned()
    } else {
        format!("{short}[{}]", props.join(","))
    }
}

fn world(blocks: &[(Direction, BlockStateId)]) -> impl FnMut(BlockPos) -> BlockStateId + use<> {
    let placed: Vec<(BlockPos, BlockStateId)> =
        blocks.iter().map(|(d, id)| (P + d.normal(), *id)).collect();
    move |pos| {
        placed
            .iter()
            .find(|(at, _)| *at == pos)
            .map_or(BlockStateId::AIR, |(_, id)| *id)
    }
}

fn first_token(text: &str) -> &str {
    text.split([' ', '(']).next().unwrap_or(text).trim()
}

fn side_list(list: &str) -> Vec<Direction> {
    if list.trim() == "none" {
        Vec::new()
    } else {
        list.split(',')
            .filter_map(|name| Direction::from_name(name.trim()))
            .collect()
    }
}

fn update(
    subject: BlockStateId,
    from: Direction,
    neighbour: BlockStateId,
    around: &[(Direction, BlockStateId)],
) -> BlockStateId {
    WORLD
        .1
        .update_after_neighbour(subject, P, from, neighbour, world(around))
}

fn init(subject: BlockStateId, around: &[(Direction, BlockStateId)]) -> BlockStateId {
    WORLD.1.initial_state(subject, P, world(around))
}

fn part<'a>(parts: &[&'a str], index: usize, line_id: usize) -> &'a str {
    parts
        .get(index)
        .copied()
        .unwrap_or_else(|| panic!("L{line_id}: missing part {index}"))
}

struct Seq {
    fence: BlockStateId,
    wall: BlockStateId,
    gate_fence: BlockStateId,
    trap_fence: BlockStateId,
    replace_fence: BlockStateId,
}

fn check_subject_line(
    line_id: usize,
    subject_name: &str,
    head: &str,
    parts: &[&str],
    seq: &mut Seq,
) {
    use Direction::{East, Up, West};
    let (air, wall) = (BlockStateId::AIR, state("cobblestone_wall"));
    let middle = part(parts, 1, line_id);
    let expected = part(parts, 2, line_id);
    let base = state(subject_name);
    if let Some(candidate) = middle.strip_prefix("east: ") {
        if subject_name == "cobblestone_wall" && expected.contains(" ; gate ") {
            let (wall_exp, gate_exp) = expected.split_once(" ; ").expect("pair");
            let gate = init(state(first_token(candidate)), &[(West, wall)]);
            assert_eq!(
                describe(init(base, &[(East, gate)])),
                wall_exp.trim_start_matches("wall "),
                "L{line_id}"
            );
            assert_eq!(
                describe(gate),
                gate_exp.trim_start_matches("gate "),
                "L{line_id}"
            );
        } else {
            let cand = state(first_token(candidate));
            let placed = update(base, East, cand, &[(East, cand)]);
            let actual = if candidate.contains("-> removed") {
                update(placed, East, air, &[])
            } else {
                placed
            };
            assert_eq!(describe(actual), expected, "L{line_id}");
        }
    } else if let Some(rest) = middle.strip_prefix("sides(walls): ") {
        if let Some((sides, above_rest)) = rest.split_once(", above: ") {
            let above = state(first_token(above_rest));
            let mut around: Vec<_> = side_list(sides).into_iter().map(|d| (d, wall)).collect();
            let before = init(base, &around);
            let raw_after = if let Some(before_exp) = expected.strip_prefix("before ") {
                assert_eq!(describe(before), before_exp, "L{line_id} before");
                part(parts, 3, line_id)
            } else {
                expected
            };
            let after_exp = raw_after
                .trim_start_matches("after ")
                .trim_start_matches("below ")
                .split(" (above is ")
                .next()
                .expect("after");
            around.push((Up, above));
            assert_eq!(
                describe(update(before, Up, above, &around)),
                after_exp,
                "L{line_id} after"
            );
        } else {
            let around: Vec<_> = side_list(rest).into_iter().map(|d| (d, wall)).collect();
            assert_eq!(describe(init(base, &around)), expected, "L{line_id}");
        }
    } else {
        check_special_subject_line(line_id, head, middle, expected, base, seq);
    }
}

fn check_special_subject_line(
    line_id: usize,
    head: &str,
    middle: &str,
    expected: &str,
    base: BlockStateId,
    seq: &mut Seq,
) {
    use Direction::{Down, East, North, Up, West};
    let (air, stone, wall, fence) = (
        BlockStateId::AIR,
        state("stone"),
        state("cobblestone_wall"),
        state("oak_fence"),
    );
    if head == "fence oak_fence" {
        let mut east_given = GivenProps::default();
        east_given.sides.insert(East);
        let actual = match middle {
            "above: stone" => update(base, Up, stone, &[(Up, stone)]),
            "below: stone" => update(base, Down, stone, &[(Down, stone)]),
            "below: stone, east: stone" => init(base, &[(Down, stone), (East, stone)]),
            "below: stone, east: stone, above: stone" => {
                init(base, &[(Down, stone), (East, stone), (Up, stone)])
            }
            "east stone, fence replaced by oak_fence[waterlogged=true]" => {
                init(state("oak_fence[waterlogged=true]"), &[(East, stone)])
            }
            "stone east, then /setblock P oak_fence[east=false]" => WORLD.1.place_state(
                state("oak_fence[east=false]"),
                P,
                east_given,
                world(&[(East, stone)]),
            ),
            "then stone north" => {
                let start = WORLD.1.place_state(
                    state("oak_fence[east=false]"),
                    P,
                    east_given,
                    world(&[(East, stone)]),
                );
                update(start, North, stone, &[(East, stone), (North, stone)])
            }
            "stone east, then /setblock P oak_fence (no props)" => init(fence, &[(East, stone)]),
            other => panic!("L{line_id}: {other}"),
        };
        assert_eq!(describe(actual), expected, "L{line_id}");
    } else if head == "wall cobblestone_wall" {
        seq.wall = match middle {
            "sides east,west walls, above stone" => {
                init(wall, &[(East, wall), (West, wall), (Up, stone)])
            }
            "then wall added north" => update(
                seq.wall,
                North,
                wall,
                &[(East, wall), (West, wall), (North, wall), (Up, stone)],
            ),
            "then stone above removed" => update(
                seq.wall,
                Up,
                air,
                &[(East, wall), (West, wall), (North, wall)],
            ),
            "then oak_slab bottom above" => {
                let slab = state("oak_slab[type=bottom]");
                update(
                    seq.wall,
                    Up,
                    slab,
                    &[(East, wall), (West, wall), (North, wall), (Up, slab)],
                )
            }
            "east wall, stone below" => init(wall, &[(East, wall), (Down, stone)]),
            other => panic!("L{line_id}: {other}"),
        };
        assert_eq!(describe(seq.wall), expected, "L{line_id}");
    } else {
        panic!("L{line_id}: {head} | {middle}");
    }
}

fn check_gate_line(line_id: usize, head: &str, parts: &[&str]) {
    use Direction::{East, North, South, West};
    let (air, wall) = (BlockStateId::AIR, state("cobblestone_wall"));
    if let Some(spec) = head.strip_prefix("gate oak_fence_gate") {
        let (side_name, rest) = part(parts, 1, line_id).split_once(": ").expect("side");
        let side = Direction::from_name(side_name).expect("dir");
        let n = state(first_token(rest));
        let after_set = update(
            state(&format!("oak_fence_gate{spec}")),
            side,
            n,
            &[(side, n)],
        );
        assert_eq!(describe(after_set), part(parts, 2, line_id), "L{line_id}");
        let after_rm = update(after_set, side, air, &[]);
        assert_eq!(
            describe(after_rm),
            part(parts, 3, line_id).trim_start_matches("removed -> "),
            "L{line_id} rm"
        );
    } else if head.starts_with("gate placed between walls ") {
        let we = head.ends_with("west+east");
        let (around, side) = if we {
            ([(West, wall), (East, wall)], East)
        } else {
            ([(North, wall), (South, wall)], South)
        };
        let (gate_exp, wall_exp) = part(parts, 2, line_id).split_once(" ; ").expect("pair");
        let gate = init(
            state(&format!("oak_fence_gate[{}]", part(parts, 1, line_id))),
            &around,
        );
        assert_eq!(describe(gate), gate_exp, "L{line_id} gate");
        assert_eq!(
            describe(init(wall, &[(side, gate)])),
            wall_exp
                .trim_start_matches("west wall ")
                .trim_start_matches("north wall "),
            "L{line_id} wall"
        );
    } else {
        let mut cur = state(&format!(
            "oak_fence_gate[{}]",
            head.trim_start_matches("gate ")
        ));
        for (idx, from, n, around, prefix) in [
            (1, West, wall, &[(West, wall)][..], "wall west -> "),
            (
                2,
                East,
                wall,
                &[(West, wall), (East, wall)][..],
                "+wall east -> ",
            ),
            (3, West, air, &[(East, wall)][..], "west removed -> "),
            (4, East, air, &[][..], "east removed -> "),
        ] {
            cur = update(cur, from, n, around);
            assert_eq!(
                describe(cur),
                part(parts, idx, line_id).trim_start_matches(prefix),
                "L{line_id} step {idx}"
            );
        }
    }
}

fn check_seq_line(line_id: usize, head: &str, parts: &[&str], seq: &mut Seq) {
    use Direction::{Down, East, North, South, Up, West};
    let (air, stone, wall) = (BlockStateId::AIR, state("stone"), state("cobblestone_wall"));
    let step = part(parts, 1, line_id);
    if head == "wall column" {
        let y0: &[(Direction, BlockStateId)] = match step {
            "before" | "wall east of top" => &[(Up, wall)],
            "wall east of bottom" => &[(Up, wall), (East, wall)],
            "walls east+west of bottom" => &[(Up, wall), (East, wall), (West, wall)],
            other => panic!("L{line_id}: {other}"),
        };
        let y2: &[(Direction, BlockStateId)] = if step == "wall east of top" {
            &[(Down, wall), (East, wall)]
        } else {
            &[(Down, wall)]
        };
        let actual = format!(
            "y0 {} y1 {} y2 {}",
            describe(init(wall, y0)),
            describe(init(wall, &[(Down, wall), (Up, wall)])),
            describe(init(wall, y2))
        );
        assert_eq!(actual, part(parts, 2, line_id), "L{line_id}");
    } else if head == "2.1 fence" {
        let mut north_given = GivenProps::default();
        north_given.sides.insert(North);
        let all_given = GivenProps {
            sides: DirectionSet::all(),
            ..GivenProps::default()
        };
        seq.fence = match step {
            "/setblock P oak_fence[north=true], north empty" => {
                WORLD
                    .1
                    .place_state(state("oak_fence[north=true]"), P, north_given, world(&[]))
            }
            "then stone south" | "(strict variant) then stone south" => {
                update(seq.fence, South, stone, &[(South, stone)])
            }
            "then stone south removed" => update(seq.fence, South, air, &[]),
            "/setblock P oak_fence[all true], no neighbours" => WORLD.1.place_state(
                state("oak_fence[north=true,east=true,south=true,west=true]"),
                P,
                all_given,
                world(&[]),
            ),
            "then stone above" => update(seq.fence, Up, stone, &[(South, stone), (Up, stone)]),
            other => panic!("L{line_id}: {other}"),
        };
        assert_eq!(describe(seq.fence), part(parts, 2, line_id), "L{line_id}");
    } else {
        check_fence_change_line(line_id, head, step, parts, seq);
    }
}

fn check_fence_change_line(line_id: usize, head: &str, step: &str, parts: &[&str], seq: &mut Seq) {
    use Direction::{East, West};
    let (air, stone, leaves) = (BlockStateId::AIR, state("stone"), state("oak_leaves"));
    if head == "2.2 fence" {
        let gate = state(if step == "gate opened" {
            "oak_fence_gate[facing=north,open=true]"
        } else {
            "oak_fence_gate[facing=north,open=false]"
        });
        seq.gate_fence = update(seq.gate_fence, East, gate, &[(East, gate)]);
        assert_eq!(
            describe(seq.gate_fence),
            part(parts, 2, line_id).split(" ; ").next().expect("fence"),
            "L{line_id}"
        );
    } else if head == "2.3 fence" {
        let facing = if step.contains("facing=east") {
            "east"
        } else {
            "west"
        };
        let open = if step.contains("opened") {
            "true"
        } else {
            "false"
        };
        let td = state(&format!("oak_trapdoor[facing={facing},open={open}]"));
        seq.trap_fence = update(seq.trap_fence, East, td, &[(East, td)]);
        assert_eq!(
            describe(seq.trap_fence),
            part(parts, 2, line_id),
            "L{line_id}"
        );
    } else if head == "2.5 fence" {
        let n = if step.contains("replaced by /setblock oak_leaves") {
            leaves
        } else {
            stone
        };
        seq.replace_fence = update(seq.replace_fence, East, n, &[(East, n)]);
        assert_eq!(
            describe(seq.replace_fence),
            part(parts, 2, line_id),
            "L{line_id}"
        );
    } else if head == "2.7 two fences" {
        let (label, expected) = step
            .strip_prefix("before: ")
            .map_or_else(|| (step, part(parts, 2, line_id)), |e| ("before", e));
        let (n, around): (BlockStateId, &[(Direction, BlockStateId)]) =
            if label == "stone placed between" {
                (stone, &[(East, stone), (West, stone)])
            } else {
                (air, &[])
            };
        let fence = state("oak_fence");
        let actual = format!(
            "west {} east {}",
            describe(update(fence, East, n, around)),
            describe(update(fence, West, n, around))
        );
        assert_eq!(actual, expected, "L{line_id}");
    } else {
        panic!("unhandled L{line_id}: {head}");
    }
}

#[test]
fn vanilla_connections_fixture_matches_specification() {
    let fence = state("oak_fence");
    let mut seq = Seq {
        fence,
        wall: state("cobblestone_wall"),
        gate_fence: fence,
        trap_fence: fence,
        replace_fence: fence,
    };
    let mut checked = 0usize;
    for (line_no, raw) in FIXTURE.lines().enumerate() {
        let line = raw.trim();
        let line_id = line_no + 1;
        if line.is_empty()
            || line.starts_with('#')
            || line.contains("NOT EXECUTED")
            || line.starts_with("2.6 observer")
            || line.contains("strict, north empty")
            || line.contains("oak_fence strict")
        {
            if line.contains("strict, north empty") {
                seq.fence = state("oak_fence[north=true]");
            }
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        let head = part(&parts, 0, line_id);
        if let Some(subject_name) = (head != "wall column")
            .then(|| {
                head.strip_prefix("fence ")
                    .or_else(|| head.strip_prefix("pane "))
                    .or_else(|| head.strip_prefix("bars "))
                    .or_else(|| head.strip_prefix("wall "))
            })
            .flatten()
        {
            check_subject_line(line_id, subject_name, head, &parts, &mut seq);
        } else if head.starts_with("gate ") {
            check_gate_line(line_id, head, &parts);
        } else {
            check_seq_line(line_id, head, &parts, &mut seq);
        }
        checked += 1;
    }
    assert!(checked > 1500, "only checked {checked} fixture lines");
}

#[test]
fn honey_override_and_e8_stacked_wall_order() {
    use Direction::{East, North, South, Up, West};
    let wall = state("cobblestone_wall");
    let honey = state("honey_block");
    let ew = init(wall, &[(East, wall), (West, wall)]);
    assert_eq!(
        describe(update(
            ew,
            Up,
            honey,
            &[(East, wall), (West, wall), (Up, honey)]
        )),
        "cobblestone_wall[east=tall,north=none,south=none,up=false,waterlogged=false,west=tall]"
    );
    let upper_up = state("cobblestone_wall[east=low,west=low,up=true]");
    let upper_flat = state("cobblestone_wall[east=low,west=low,up=false]");
    assert_eq!(
        describe(update(
            ew,
            Up,
            upper_up,
            &[(East, wall), (West, wall), (Up, upper_up)]
        )),
        "cobblestone_wall[east=tall,north=none,south=none,up=true,waterlogged=false,west=tall]"
    );
    assert_eq!(
        describe(update(
            ew,
            Up,
            upper_flat,
            &[(East, wall), (West, wall), (Up, upper_flat)]
        )),
        "cobblestone_wall[east=tall,north=none,south=none,up=false,waterlogged=false,west=tall]"
    );
    let four = init(
        wall,
        &[(East, wall), (West, wall), (North, wall), (South, wall)],
    );
    assert_eq!(
        describe(update(
            four,
            Up,
            upper_up,
            &[
                (East, wall),
                (West, wall),
                (North, wall),
                (South, wall),
                (Up, upper_up)
            ]
        )),
        "cobblestone_wall[east=tall,north=low,south=low,up=true,waterlogged=false,west=tall]"
    );
}
