use std::collections::BTreeMap;
use std::fmt::Write as _;

use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fixtures::FixtureFile;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_physics_fixtures::armor_stand_row;
use mcrs_minecraft_physics_fixtures::experience_orb_row;
use mcrs_minecraft_physics_fixtures::falling_block_row;
use mcrs_minecraft_physics_fixtures::item_row;
use mcrs_minecraft_physics_fixtures::primed_tnt_row;
use mcrs_minecraft_physics_fixtures::zombie_row;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use serde::Deserialize;

pub const TOLERANCE: f64 = 1.0e-6;

#[derive(Deserialize)]
pub struct Fixture {
    pub name: String,
    pub rule: String,
    pub origin: [i32; 3],
    pub blocks: Vec<Blocks>,
    #[serde(default)]
    pub changes: Vec<Change>,
    pub entities: Vec<Recorded>,
    pub border: Option<Border>,
    pub repeat_equal: Option<bool>,
}

#[derive(Deserialize)]
pub struct Blocks {
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub block: String,
}

#[derive(Deserialize)]
pub struct Change {
    pub tick: usize,
    #[serde(flatten)]
    pub blocks: Blocks,
}

#[derive(Deserialize)]
pub struct Border {
    pub center: [f64; 2],
    pub size: f64,
}

#[derive(Deserialize)]
pub struct Recorded {
    pub tag: String,
    pub kind: String,
    pub nbt: String,
    #[serde(default)]
    pub attributes: BTreeMap<String, f64>,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub collider: bool,
    pub ticks: Vec<Option<Sample>>,
}

#[derive(Deserialize, Clone, Copy)]
pub struct Sample {
    pub pos: [f64; 3],
    pub motion: [f64; 3],
    pub on_ground: bool,
    pub fall_distance: f64,
}

pub fn fixtures(files: &[FixtureFile]) -> Vec<Fixture> {
    files
        .iter()
        .map(|file| serde_json::from_slice(&file.bytes()).unwrap())
        .collect()
}

pub fn block_boxes(fixture: &Fixture) -> impl Iterator<Item = (BlockPos, BlockPos, BlockStateId)> {
    boxes(fixture, fixture.blocks.iter())
}

pub fn changes_before(
    fixture: &Fixture,
    tick: usize,
) -> impl Iterator<Item = (BlockPos, BlockPos, BlockStateId)> {
    let changes = fixture
        .changes
        .iter()
        .filter(move |change| change.tick == tick);
    boxes(fixture, changes.map(|change| &change.blocks))
}

fn boxes<'a>(
    fixture: &Fixture,
    blocks: impl Iterator<Item = &'a Blocks>,
) -> impl Iterator<Item = (BlockPos, BlockPos, BlockStateId)> {
    let [ox, oy, oz] = fixture.origin;
    let at = move |offset: [i32; 3]| BlockPos::new(ox + offset[0], oy + offset[1], oz + offset[2]);
    blocks.map(move |blocks| (at(blocks.min), at(blocks.max), state_of(&blocks.block)))
}

pub fn border_of(fixture: &Fixture) -> Option<WorldBorder> {
    fixture.border.as_ref().map(|border| {
        let half = border.size / 2.0;
        WorldBorder {
            min_x: border.center[0] - half,
            max_x: border.center[0] + half,
            min_z: border.center[1] - half,
            max_z: border.center[1] + half,
        }
    })
}

pub fn state_of(text: &str) -> BlockStateId {
    let definitions = crate::common::definitions();
    let (name, properties) = text.split_once('[').unwrap_or((text, ""));
    let block = definitions
        .block(name)
        .unwrap_or_else(|| panic!("no block {name}"));
    let mut state = block.default_state_id;
    for pair in properties
        .trim_end_matches(']')
        .split(',')
        .filter(|pair| !pair.is_empty())
    {
        let (key, value) = pair.split_once('=').unwrap();
        state = block
            .with_text(state, key, value)
            .unwrap_or_else(|| panic!("{name}: {pair}"));
    }
    state
}

fn row_of(kind: &str) -> Option<MotionRow> {
    Some(match kind {
        "armor_stand" => armor_stand_row(),
        "item" => item_row(),
        "falling_block" => falling_block_row(),
        "tnt" => primed_tnt_row(),
        "experience_orb" => experience_orb_row(),
        "zombie" => zombie_row(),
        _ => return None,
    })
}

fn living_type(kind: &str) -> Option<EntityType> {
    match kind {
        "armor_stand" => Some(EntityType::ArmorStand),
        "zombie" => Some(EntityType::Zombie),
        _ => None,
    }
}

pub struct Start {
    pub body: BodyState,
    pub travel: TravelState,
    pub no_gravity: bool,
    pub instances: Option<AttributeInstances>,
    pub effects: MotionEffects,
}

pub fn start_state(recorded: &Recorded, row: &MotionRow, sample: &Sample) -> Start {
    let body = BodyState {
        position: DVec3::from_array(sample.pos),
        velocity: DVec3::from_array(sample.motion),
        flags: MoveFlags {
            on_ground: sample.on_ground,
            ..MoveFlags::default()
        },
        fall_distance: sample.fall_distance,
        ..BodyState::default()
    };
    let no_gravity = recorded.nbt.contains("NoGravity:1b");
    let instances = living_type(&recorded.kind)
        .and_then(attribute_bases)
        .map(|bases| {
            let mut instances = AttributeInstances::new(bases);
            for (name, value) in &recorded.attributes {
                let attribute = match name.as_str() {
                    "step_height" => Attribute::StepHeight,
                    "bounciness" => Attribute::Bounciness,
                    "friction_modifier" => Attribute::FrictionModifier,
                    "air_drag_modifier" => Attribute::AirDragModifier,
                    "movement_efficiency" => Attribute::MovementEfficiency,
                    other => panic!("no attribute {other}"),
                };
                let _ = instances
                    .apply(attribute, &InstanceEdit::SetBase(*value))
                    .expect("a recorded attribute is in range");
            }
            instances
        });
    let effects = MotionEffects {
        slow_falling: recorded
            .effects
            .iter()
            .any(|effect| effect == "slow_falling"),
        ..MotionEffects::default()
    };
    let no_ai = recorded.nbt.contains("NoAI:1b");
    let travel = if row.category.is_living() && (no_gravity || no_ai) {
        TravelState::Closed
    } else {
        TravelState::default()
    };
    Start {
        body,
        travel,
        no_gravity,
        instances,
        effects,
    }
}

pub fn compare(body: &BodyState, expected: &Sample) -> Option<String> {
    let position = (body.position - DVec3::from_array(expected.pos))
        .abs()
        .max_element();
    let velocity = (body.velocity - DVec3::from_array(expected.motion))
        .abs()
        .max_element();
    let fall = (body.fall_distance - expected.fall_distance).abs();
    let same = position <= TOLERANCE
        && velocity <= TOLERANCE
        && fall <= TOLERANCE
        && body.flags.on_ground == expected.on_ground;
    (!same).then(|| {
        format!(
            "position {:?} against {:?}, velocity {:?} against {:?}, on ground {} against {}, fall {} against {}",
            body.position.to_array(),
            expected.pos,
            body.velocity.to_array(),
            expected.motion,
            body.flags.on_ground,
            expected.on_ground,
            body.fall_distance,
            expected.fall_distance
        )
    })
}

pub type Failure = Option<(usize, String)>;

pub fn simulated(fixture: &Fixture) -> impl Iterator<Item = (&Recorded, MotionRow)> {
    fixture
        .entities
        .iter()
        .filter_map(|recorded| Some((recorded, row_of(&recorded.kind)?)))
}

pub fn report(fixture: &Fixture, runs: &[Vec<Failure>], failures: &mut String) -> usize {
    if fixture.repeat_equal == Some(false) {
        let _ = writeln!(failures, "{}: two vanilla runs differ", fixture.name);
    }
    for (index, (recorded, _)) in simulated(fixture).enumerate() {
        let results: Option<Vec<&(usize, String)>> = runs
            .iter()
            .map(|run| run.get(index).and_then(Option::as_ref))
            .collect();
        let latest = results.and_then(|results| results.into_iter().max_by_key(|(tick, _)| *tick));
        if let Some((tick, difference)) = latest {
            let _ = writeln!(
                failures,
                "{} ({}) {} {}: tick {tick}: {difference}",
                fixture.name, fixture.rule, recorded.kind, recorded.tag
            );
        }
    }
    simulated(fixture).count()
}
