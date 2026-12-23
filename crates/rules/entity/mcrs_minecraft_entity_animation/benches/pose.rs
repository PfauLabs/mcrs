#![expect(clippy::unwrap_used, reason = "a benchmark with a broken setup stops")]
#![expect(
    clippy::indexing_slicing,
    reason = "a benchmark with a broken setup stops"
)]

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use mcrs_minecraft_entity_animation::{
    ClipLibrary, ControllerLibrary, EntityAnimation, EntityQuery, Pose, PoseBinding,
    PropertyDeclarations, QuerySource, Rig,
};
use mcrs_minecraft_entity_geometry::GeometryFile;
use mcrs_minecraft_pack_file::ClientEntityFile;
use mcrs_molang::Value;
use mcrs_molang_vm::ScalarVm;

const PIGS: usize = 10_000;

#[derive(Clone, Copy)]
struct PigInputs {
    walk_position: f32,
    walk_speed: f32,
    yaw: f32,
    pitch: f32,
}

impl QuerySource for PigInputs {
    fn query(&self, query: EntityQuery) -> Option<Value> {
        let value = match query {
            EntityQuery::ModifiedDistanceMoved => self.walk_position,
            EntityQuery::ModifiedMoveSpeed => self.walk_speed,
            EntityQuery::TargetXRotation => self.pitch,
            EntityQuery::TargetYRotation => self.yaw,
            _ => return None,
        };
        Some(Value::Number(value))
    }
}

const CLIENT_ENTITY: &str = r#"{"minecraft:client_entity": {"description": {
    "identifier": "test:pig",
    "animations": {"walk": "animation.test.walk", "look": "animation.test.look"},
    "scripts": {"animate": ["walk", "look"]}}}}"#;

const ANIMATIONS: &str = r#"{"format_version": "1.8.0", "animations": {
    "animation.test.walk": {"loop": true, "bones": {
        "leg0": {"rotation": ["math.cos(q.modified_distance_moved * 38.17) * 80 * q.modified_move_speed", 0, 0]},
        "leg1": {"rotation": ["math.cos(q.modified_distance_moved * 38.17) * -80 * q.modified_move_speed", 0, 0]},
        "leg2": {"rotation": ["math.cos(q.modified_distance_moved * 38.17) * -80 * q.modified_move_speed", 0, 0]},
        "leg3": {"rotation": ["math.cos(q.modified_distance_moved * 38.17) * 80 * q.modified_move_speed", 0, 0]}}},
    "animation.test.look": {"loop": true, "bones": {
        "head": {"rotation": ["q.target_x_rotation", "q.target_y_rotation", 0]}}}}}"#;

const GEOMETRY: &str = r#"{"format_version": "1.12.0", "minecraft:geometry": [{
    "description": {"identifier": "geometry.test", "texture_width": 64, "texture_height": 64},
    "bones": [
        {"name": "body", "pivot": [0, 13, 2]},
        {"name": "head", "parent": "body", "pivot": [0, 12, -6]},
        {"name": "leg0", "parent": "body", "pivot": [-3, 6, 7]},
        {"name": "leg1", "parent": "body", "pivot": [3, 6, 7]},
        {"name": "leg2", "parent": "body", "pivot": [-3, 6, -5]},
        {"name": "leg3", "parent": "body", "pivot": [3, 6, -5]}]}]}"#;

fn bench_pig(c: &mut Criterion) {
    let definition = ClientEntityFile::parse(CLIENT_ENTITY).unwrap();
    let mut library = ClipLibrary::new();
    library.add_file(ANIMATIONS).unwrap();
    let rig = Rig::compile(
        &definition,
        &library,
        &ControllerLibrary::new(),
        &PropertyDeclarations::default(),
        &mut Vec::new(),
    );
    let file: GeometryFile = GEOMETRY.parse().unwrap();
    let geometry = file.geometries[0].bake(&mut Vec::new()).unwrap();
    let binding = PoseBinding::new(&rig, &geometry);

    let sources: Vec<PigInputs> = (0..PIGS)
        .map(|index| PigInputs {
            walk_position: index as f32 * 0.37,
            walk_speed: (index % 7) as f32 / 7.0,
            yaw: (index % 90) as f32 - 45.0,
            pitch: (index % 60) as f32 - 30.0,
        })
        .collect();
    let mut entities = vec![EntityAnimation::new(&rig, 0); PIGS];
    let mut poses = vec![Pose::new(&rig); PIGS];
    let mut clock = 0.0f32;

    let mut group = c.benchmark_group("pig_pose");
    group.throughput(Throughput::Elements(PIGS as u64));

    let mut vm = ScalarVm::new();
    group.bench_function("scalar_10k", |b| {
        b.iter(|| {
            clock += 1.0;
            for ((entity, source), pose) in entities.iter_mut().zip(&sources).zip(&mut poses) {
                entity.update(&rig, &mut vm, clock, source);
                entity.pose(&rig, &mut vm, &binding, pose);
            }
            black_box(&poses);
        });
    });

    group.finish();
}

criterion_group!(benches, bench_pig);
criterion_main!(benches);
