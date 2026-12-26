#![expect(
    clippy::indexing_slicing,
    reason = "a dense test world indexes its sections"
)]

use std::hint::black_box;

use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use glam::DVec3;
use mcrs_minecraft_body_grid::PushRules;
use mcrs_minecraft_body_grid::push_entity;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::NoBodies;
use mcrs_minecraft_collision_query::Probe;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::resolve;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_tick::LAVA_CURRENT;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::LivingMoving;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Moving;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_motion_state::motion_row;
use mcrs_minecraft_physics_fixtures::ListedBodies;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

struct DenseWorld {
    sections: Vec<DenseSection>,
}

struct DenseSection {
    states: Box<[BlockStateId; 4096]>,
    masks: SectionMasks,
}

const SIDE: i32 = 4;

impl DenseWorld {
    fn new(table: &CollisionTable, fill: impl Fn(i32, i32, i32) -> BlockStateId) -> Self {
        let mut sections = Vec::new();
        for sy in 0..SIDE {
            for sz in 0..SIDE {
                for sx in 0..SIDE {
                    let mut states = Box::new([BlockStateId::AIR; 4096]);
                    for local in LocalPos::all() {
                        states[local.index()] = fill(
                            sx * 16 + i32::from(local.x()),
                            sy * 16 + i32::from(local.y()),
                            sz * 16 + i32::from(local.z()),
                        );
                    }
                    let masks = SectionMasks::from_states(table, |local| states[local.index()]);
                    sections.push(DenseSection { states, masks });
                }
            }
        }
        Self { sections }
    }
}

impl CollisionSection for &DenseSection {
    fn masks(&self) -> Option<&SectionMasks> {
        Some(&self.masks)
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        self.states[at.index()]
    }
}

impl CollisionWorld for DenseWorld {
    type Section<'a> = &'a DenseSection;

    fn section(&self, at: SectionPos) -> SectionLookup<&DenseSection> {
        if !(0..SIDE).contains(&at.x) || !(0..SIDE).contains(&at.y) || !(0..SIDE).contains(&at.z) {
            return SectionLookup::Outside;
        }
        let index = ((at.y * SIDE + at.z) * SIDE + at.x) as usize;
        SectionLookup::Loaded(&self.sections[index])
    }

    fn border(&self) -> Option<&WorldBorder> {
        None
    }
}

fn probe(position: DVec3, displacement: DVec3, on_ground: bool) -> Probe {
    Probe {
        entity: TestFixture::query_entity(position),
        bounds: Aabb::of_body(position, 0.6, 1.95),
        displacement,
        step_height: 0.6,
        on_ground,
    }
}

fn bench_resolve(c: &mut Criterion) {
    let blocks = TestBlocks::new();
    let tables = Tables::new(blocks.table.clone());
    let floor = 20;
    let world = DenseWorld::new(&tables.collision, |x, y, _| {
        if y == floor {
            blocks.stone
        } else if y == floor + 1 && x == 33 {
            blocks.bottom_slab
        } else {
            BlockStateId::AIR
        }
    });
    let view = View::new(&world, &NoBodies, &tables);
    let mut scratch = Scratch::new();
    let top = f64::from(floor + 1);
    let cases = [
        (
            "resolve/inert_air",
            probe(
                DVec3::new(32.5, 40.0, 32.5),
                DVec3::new(0.0, -0.0784, 0.0),
                false,
            ),
        ),
        (
            "resolve/flat_ground",
            probe(
                DVec3::new(20.5, top, 20.5),
                DVec3::new(0.1, -0.0784, 0.05),
                true,
            ),
        ),
        (
            "resolve/step_up_slab",
            probe(
                DVec3::new(32.5, top, 32.5),
                DVec3::new(0.3, -0.0784, 0.0),
                true,
            ),
        ),
    ];
    let stepped = resolve(view, &cases[2].1, &mut scratch);
    assert!(stepped.step.is_some(), "the slab case steps up");
    for (name, probe) in cases {
        c.bench_function(name, |b| {
            b.iter(|| resolve(view, black_box(&probe), &mut scratch));
        });
    }
}

fn flat_world(blocks: &TestBlocks, tables: &Tables, floor: i32) -> DenseWorld {
    DenseWorld::new(&tables.collision, |_, y, _| {
        if y == floor {
            blocks.stone
        } else {
            BlockStateId::AIR
        }
    })
}

fn bench_entities(c: &mut Criterion) {
    let blocks = TestBlocks::new();
    let tables = Tables::new(blocks.table.clone());
    let floor = 20;
    let world = flat_world(&blocks, &tables, floor);
    let view = View::new(&world, &NoBodies, &tables);
    let mut scratch = Scratch::new();
    let mut actions = Vec::new();
    let key = EntityUuid::from_u128(0);
    let rows = [EntityType::Zombie, EntityType::Item].map(motion_row);
    assert!(
        rows.iter().all(Option::is_some),
        "a zombie and an item move"
    );
    let [Some(walker_row), Some(item_row)] = rows else {
        return;
    };
    let walker = BodyState {
        position: DVec3::new(20.5, f64::from(floor + 1), 20.5),
        velocity: DVec3::new(0.1, -0.0784, 0.05),
        flags: MoveFlags {
            on_ground: true,
            ..MoveFlags::default()
        },
        ..BodyState::default()
    };
    let orientation = OrientationState::default();
    c.bench_function("tick_entity/walker_on_ground", |b| {
        b.iter(|| {
            let mut body = walker;
            body.velocity.x = 0.1;
            let mut path = MovePath::at(body.position);
            let mut rest = RestState::Awake;
            let mut gait = GaitState::default();
            actions.clear();
            tick_entity(
                view,
                SERVER,
                black_box(Moving {
                    key,
                    kind: &walker_row,
                    body: &mut body,
                    age: 0,
                    phase: 0,
                    last_path: &mut path,
                    rest: &mut rest,
                    no_gravity: false,
                    living: Some(LivingMoving {
                        steering: None,
                        gait: &mut gait,
                        orientation: &orientation,
                        attributes: MotionAttributes::default(),
                        effects: MotionEffects::default(),
                        travel: TravelState::default(),
                        walks_on_powder_snow: false,
                        liveness: Liveness::Alive,
                        lava_current: LAVA_CURRENT,
                    }),
                }),
                true,
                &mut actions,
                &mut scratch,
            )
        });
    });
    let item = BodyState {
        position: DVec3::new(32.5, 50.0, 32.5),
        velocity: DVec3::new(0.01, 0.2, -0.01),
        ..BodyState::default()
    };
    c.bench_function("tick_entity/item_in_air", |b| {
        b.iter(|| {
            let mut body = item;
            let mut path = MovePath::at(body.position);
            let mut rest = RestState::Awake;
            actions.clear();
            tick_entity(
                view,
                SERVER,
                black_box(Moving {
                    key,
                    kind: &item_row,
                    body: &mut body,
                    age: 0,
                    phase: 0,
                    last_path: &mut path,
                    rest: &mut rest,
                    no_gravity: false,
                    living: None,
                }),
                false,
                &mut actions,
                &mut scratch,
            )
        });
    });
}

fn bench_player(c: &mut Criterion) {
    let blocks = TestBlocks::new();
    let tables = Tables::new(blocks.table.clone());
    let floor = 20;
    let world = flat_world(&blocks, &tables, floor);
    let view = View::new(&world, &NoBodies, &tables);
    let mut scratch = Scratch::new();
    let mut actions = Vec::new();
    let mut state = PlayerState::new(DVec3::new(30.5, f64::from(floor + 1), 30.5));
    let mut out = state;
    let input = PlayerInput {
        keys: Keys {
            forward: true,
            ..Keys::default()
        },
        rotation: OrientationState::facing(30.0, 0.0),
        ..PlayerInput::default()
    };
    for _ in 0..3 {
        tick_player(
            view,
            Side::OwnClient,
            &state,
            &PlayerInput::default(),
            &mut out,
            &mut actions,
            &mut scratch,
        );
        state = out;
    }
    c.bench_function("tick_player/walk_on_ground", |b| {
        b.iter(|| {
            actions.clear();
            tick_player(
                view,
                Side::OwnClient,
                black_box(&state),
                &input,
                &mut out,
                &mut actions,
                &mut scratch,
            );
            out.body.velocity
        });
    });
}

fn bench_push(c: &mut Criterion) {
    let mut scratch = Scratch::new();
    for count in [3_u32, 24] {
        let rows: Vec<GridRow> = (0..=count)
            .map(|index| {
                TestFixture::mob(
                    index,
                    0.5 + f64::from(index % 5) * 0.1,
                    0.5 + f64::from(index / 5) * 0.1,
                )
            })
            .collect();
        let bodies = ListedBodies {
            colliders: Vec::new(),
            rows: rows.clone(),
        };
        let of = rows[0];
        let stream = KeyedStream::new(&of.key, 1);
        let rules = PushRules {
            max_entity_cramming: 64,
            cap: 24,
        };
        c.bench_function(&format!("push_gather/{count}_neighbours"), |b| {
            b.iter(|| {
                let mut velocity = DVec3::ZERO;
                push_entity(
                    &bodies,
                    black_box(&of),
                    &rules,
                    &stream,
                    &mut velocity,
                    &mut scratch,
                );
                velocity
            });
        });
    }
}

const SERVER: Side = Side::Server { authority: true };

criterion_group!(
    kernel,
    bench_resolve,
    bench_entities,
    bench_push,
    bench_player
);
criterion_main!(kernel);
