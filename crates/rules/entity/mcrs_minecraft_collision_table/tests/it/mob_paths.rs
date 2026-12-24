use std::collections::BTreeMap;
use std::path::Path;

use glam::DVec3;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_pathfind::GroundEvaluator;
use mcrs_minecraft_pathfind::MobInputs;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_pathfind::SearchLimits;
use mcrs_minecraft_pathfind::SearchRegion;
use mcrs_minecraft_pathfind::SearchScratch;
use mcrs_minecraft_pathfind::find_path;
use mcrs_minecraft_pathfind::ground_target;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_physics_fixtures::TestWorld;
use mcrs_voxel::BlockPos;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde::de::IgnoredAny;

use crate::common::definitions;
use crate::common::table;

type Fill = ([i32; 3], [i32; 3], String);

#[derive(Deserialize)]
struct Arenas {
    templates: BTreeMap<String, Vec<Fill>>,
    arenas: Vec<Arena>,
}

#[derive(Deserialize)]
struct Arena {
    name: String,
    template: Option<String>,
    fills: Vec<Fill>,
    start: [i32; 3],
    target: [i32; 3],
    marks: BTreeMap<String, [i32; 2]>,
    #[serde(default)]
    attributes: BTreeMap<String, f32>,
    #[serde(default = "base_y")]
    base_y: i32,
    #[serde(default)]
    events: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct Walk {
    passes: Vec<String>,
}

fn base_y() -> i32 {
    -40
}

fn read<T: DeserializeOwned>(file: &str) -> T {
    let folder = Path::new("../../../../tools/vanilla-server/experiments/mob-paths");
    let text = std::fs::read(folder.join(file)).unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn passes(spec: &Arenas, arena: &Arena, tables: &Tables, types: &PathTypeTable) -> Vec<String> {
    let at = |[x, y, z]: [i32; 3]| BlockPos::new(x, y + arena.base_y, z);
    let mut world = TestWorld::new();
    let template = arena.template.as_ref().map(|name| &spec.templates[name]);
    for (min, max, state) in template.into_iter().flatten().chain(&arena.fills) {
        world.fill(
            at(*min),
            at(*max),
            definitions().default_state(state).unwrap(),
        );
    }
    world.build_masks(&tables.collision);
    let attribute = |name: &str, base: f32| arena.attributes.get(name).copied().unwrap_or(base);
    let scale = attribute("minecraft:scale", 1.0);
    let (width, height) = (0.6 * scale, 1.95 * scale);
    let position: DVec3 = at(arena.start).bottom_centre();
    let mut mob = MobInputs::new(
        TestFixture::query_entity(position),
        Aabb::of_body(position, width, height),
        width,
        height,
    );
    mob.on_ground = true;
    mob.step_height = attribute("minecraft:step_height", 0.6);
    let region = SearchRegion::new(at(arena.start), 16.0, -64..=319);
    let mut scratch = SearchScratch::default();
    let target = ground_target(&world, types, -64..=319, at(arena.target)).unwrap();
    let mut evaluator =
        GroundEvaluator::new(&world, tables, types, &mob, &region, &mut scratch).unwrap();
    let limits = SearchLimits {
        length: 16.0,
        budget: 256,
    };
    let mut path = mcrs_minecraft_path::Path::default();
    find_path(&mut evaluator, &[target], 1, limits, &mut path).unwrap();
    let marks = arena.marks.iter();
    marks
        .filter(|(_, [x, z])| {
            let mut nodes = path.nodes.iter();
            nodes.any(|node| node.position.x == *x && node.position.z == *z)
        })
        .map(|(name, _)| name.clone())
        .collect()
}

#[test]
fn a_path_takes_the_lane_that_the_recorded_mob_of_the_game_takes() {
    let spec: Arenas = read("arenas.json");
    let recording: BTreeMap<String, Walk> = read("recording.json");
    let tables = Tables::new(table().clone());
    let types = PathTypeTable::new(&tables.collision);
    let mut differences = Vec::new();
    for arena in spec.arenas.iter().filter(|arena| arena.events.is_empty()) {
        let found = passes(&spec, arena, &tables, &types);
        let recorded = &recording[&arena.name].passes;
        if found != *recorded {
            differences.push((&arena.name, found, recorded));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}
