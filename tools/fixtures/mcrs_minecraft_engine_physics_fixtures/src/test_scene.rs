use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::change_detection::Mut;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::system::SystemState;
use bevy_ecs::world::World;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_chunk::{ChunkBlocks, SectionStates};
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::{GameTime, count_game_tick};
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{
    BodyStart, Gait, Kinematics, moves_as_living, orientation_state,
};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_health::{Dying, InitialHealth, spawn_health, type_max_health};
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_motion_state::{
    BodyRotation, BodyState, MoveInput, OrientationState, Steering, Transform, Velocity,
    WantedRotation,
};
use mcrs_minecraft_random::WorldSeed;

use crate::moving_entity::{mob_start, moving_state, rest_of, spawn_server_entity};
use crate::still_ai::StillAiPlugin;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_section::{
    ColumnIndex, SectionIndex, SectionStage, SectionStageChanged, Ticking, WorldViewMut,
    reconcile_columns,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet, tick_runs_normally};
use mcrs_minecraft_engine_world::DimensionPlugin;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_attribute::InstanceModifier;
use mcrs_minecraft_entity_attribute::ModifierKind;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, TileKey, WriterKey};
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_physics_fixtures::TestRng;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::BlockVolumeMut;
use mcrs_minecraft_volume::Denied;
use mcrs_minecraft_volume::SectionBlocksMut;
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use crate::floor::FLOOR;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_physics::EntityPhysicsPlugin;

const MIN_Y: i32 = -2048;
const HEIGHT: u32 = 4096;

pub fn load_section(world: &mut World, dimension: Entity, at: SectionPos, state: BlockStateId) {
    let stage = SectionStage::Loaded;
    let section = world.spawn((at, InDimension(dimension), stage)).id();
    let Some(mut index) = world.get_mut::<SectionIndex>(dimension) else {
        return;
    };
    index.insert(at, section);
    let blocks = ChunkBlocks::new(SectionStates::Homogeneous(state));
    index.land(at, section, blocks, None, Ticking::Static);
    world.write_message(SectionStageChanged::spawned(section, at, dimension, stage));
    let _ = world.run_system_once(reconcile_columns);
}

pub fn flat_dimension(world: &mut World, floor: BlockStateId) -> Entity {
    let dimension = world
        .spawn((
            Dimension,
            DimensionTypeConfig::new(-64, 384),
            SectionIndex::new(),
            ColumnIndex::default(),
        ))
        .id();
    for x in -1..=1 {
        for z in -1..=1 {
            for y in -4..=3 {
                let state = if y < 0 { floor } else { BlockStateId::AIR };
                load_section(world, dimension, SectionPos::new(x, y, z), state);
            }
        }
    }
    dimension
}

pub struct TestScene {
    pub app: App,
    pub tick: u64,
    dimension: Entity,
    steered: Vec<Entity>,
}

impl TestScene {
    #[must_use]
    pub fn new(half: i32, walkers: u32, items: u32, seed: u64) -> Self {
        let mut scene = Self::flat(half);
        let edge = half * 32;
        let mut rng = TestRng(seed);
        let range = f64::from(edge) - 1.0;
        let mut spawns = Vec::new();
        for index in 0..walkers.saturating_add(items) {
            let key = EntityUuid::from_u128(u128::from(index));
            let x = rng.range(-range, range);
            let z = rng.range(-range, range);
            let (motion, body, yaw, steering) = if index < walkers {
                let motion = EntityType::Zombie;
                let yaw = rng.range(0.0, 360.0) as f32;
                let steering = (index % 2 == 0).then_some(Steering {
                    input: MoveInput {
                        forward: 1.0,
                        ..MoveInput::default()
                    },
                    jump: false,
                    speed: 0.1,
                    ..Steering::default()
                });
                let body = BodyState {
                    position: DVec3::new(x, f64::from(FLOOR), z),
                    ..BodyState::default()
                };
                (motion, body, Some(yaw), steering)
            } else {
                let body = BodyState {
                    position: DVec3::new(x, f64::from(FLOOR) + rng.range(0.0, 8.0), z),
                    velocity: DVec3::new(rng.range(-0.1, 0.1), 0.2, rng.range(-0.1, 0.1)),
                    ..BodyState::default()
                };
                (EntityType::Item, body, None, None)
            };
            let orientation = OrientationState {
                yaw: yaw.unwrap_or_default(),
                ..OrientationState::default()
            };
            let start = BodyStart {
                orientation,
                ..BodyStart::new(body)
            };
            let id = EntityId(index);
            spawns.push((id, key, body.position, start, orientation, motion, steering));
        }
        spawns.sort_by_key(|(_, key, position, ..)| (TileKey::at(*position), *key));
        for (id, key, _, start, orientation, motion, steering) in spawns {
            let entity = scene.spawn(id, key, start, motion);
            if let Some(steering) = steering {
                let steering = Steering {
                    wanted: WantedRotation::from(orientation),
                    ..steering
                };
                scene.app.world_mut().entity_mut(entity).insert(steering);
            }
        }
        scene
    }

    pub(crate) fn flat(half: i32) -> Self {
        let test_blocks = TestBlocks::new();
        let mut scene = Self::empty(Tables::new(test_blocks.table));
        let edge = half * 32;
        let sections = (-edge / 16)..(edge / 16);
        for z in sections.clone() {
            for x in sections.clone() {
                scene.load_section(SectionPos::new(x, -1, z), test_blocks.stone);
                scene.load_section(SectionPos::new(x, 0, z), BlockStateId::AIR);
                scene.load_section(SectionPos::new(x, 1, z), BlockStateId::AIR);
            }
        }
        scene.lay_floor(sections, test_blocks.stone);
        scene
    }

    #[must_use]
    pub fn empty(tables: Tables) -> Self {
        ComputeTaskPool::get_or_init(TaskPool::default);
        let mut app = App::new();
        app.insert_resource(Baked::new(tables))
            .add_plugins((DimensionPlugin, EntityPhysicsPlugin));
        app.edit_schedule(FixedUpdate, |schedule| {
            schedule.set_build_settings(ScheduleBuildSettings {
                ambiguity_detection: LogLevel::Error,
                ..ScheduleBuildSettings::default()
            });
        });
        let dimension = app
            .world_mut()
            .spawn((
                Dimension,
                OVERWORLD.to_buf(),
                DimensionTypeConfig::new(MIN_Y, HEIGHT),
                SectionIndex::new(),
                ColumnIndex::default(),
            ))
            .id();
        Self {
            app,
            tick: 0,
            dimension,
            steered: Vec::new(),
        }
    }

    pub fn load_section(&mut self, at: SectionPos, state: BlockStateId) {
        load_section(self.app.world_mut(), self.dimension, at, state);
    }

    pub fn set_block(&mut self, at: BlockPos, state: BlockStateId) -> Result<BlockStateId, Denied> {
        let world = self.app.world_mut();
        let mut system: SystemState<WorldViewMut> = SystemState::new(world);
        let mut view = system.get_mut(world).map_err(|_| Denied::Unloaded)?;
        let mut blocks = view.get_mut(self.dimension).ok_or(Denied::Unloaded)?;
        blocks.set_block(at, state)
    }

    pub fn place_block(
        &mut self,
        at: BlockPos,
        state: BlockStateId,
    ) -> Result<BlockStateId, Denied> {
        let old_state = self.set_block(at, state)?;
        self.app.world_mut().write_message(BlockPlaced {
            chunk: Entity::PLACEHOLDER,
            chunk_pos: SectionPos::from(at),
            block_pos: at,
            old_state,
            new_state: state,
            flags: BlockUpdateFlags::empty(),
        });
        Ok(old_state)
    }

    pub fn spawn(
        &mut self,
        id: EntityId,
        key: EntityUuid,
        start: BodyStart,
        entity_type: EntityType,
    ) -> Entity {
        self.spawn_with_health(
            id,
            key,
            start,
            entity_type,
            type_max_health(EntityType::Pig),
        )
    }

    pub fn spawn_with_health(
        &mut self,
        id: EntityId,
        key: EntityUuid,
        start: BodyStart,
        entity_type: EntityType,
        health: f32,
    ) -> Entity {
        let world = self.app.world_mut();
        let living = moves_as_living(entity_type);
        let mut commands = world.commands();
        let mut spawned = commands.spawn_empty();
        let kind = if living {
            EntityType::Pig
        } else {
            EntityType::Item
        };
        if let Some(bases) = attribute_bases(kind) {
            spawn_attributes(spawned.reborrow(), AttributeInstances::new(bases));
        }
        spawned.insert(MotionId(id));
        spawn_server_entity(spawned.reborrow(), key, entity_type, start);
        spawned.insert(Mob);
        let entity = spawned.id();
        world.flush();
        if living {
            spawn_health(world.commands().entity(entity), InitialHealth::new(health));
            world.flush();
        }
        entity
    }

    #[must_use]
    pub fn spawn_mob(&mut self, uuid: u128, kind: EntityType, at: DVec3) -> Entity {
        let world = self.app.world_mut();
        let mob = world
            .commands()
            .spawn((
                Mob,
                kind,
                EntityUuid::from_u128(uuid),
                Transform {
                    translation: at,
                    ..Transform::IDENTITY
                },
            ))
            .id();
        world.flush();
        self.step();
        mob
    }

    #[must_use]
    pub fn velocity_mut(&mut self, entity: Entity) -> Option<Mut<'_, Velocity>> {
        self.app.world_mut().get_mut::<Velocity>(entity)
    }

    pub fn spawn_player(&mut self, uuid: u128, at: DVec3) -> Entity {
        self.app
            .world_mut()
            .spawn((
                Player,
                Owner(PlayerSession(1)),
                EntityUuid::from_u128(uuid),
                Transform {
                    translation: at,
                    ..Transform::IDENTITY
                },
                Pose::Standing,
            ))
            .id()
    }

    #[must_use]
    pub fn state(&self, entity: Entity) -> Option<BodyState> {
        moving_state(self.app.world(), entity)
    }

    #[must_use]
    pub fn orientation(&self, entity: Entity) -> Option<OrientationState> {
        let held = self.app.world().get_entity(entity).ok()?;
        held.get::<Transform>()
            .zip(held.get::<BodyRotation>())
            .map(|(transform, rotation)| orientation_state(transform, rotation))
    }

    #[must_use]
    pub fn rest(&self, entity: Entity) -> Option<RestState> {
        rest_of(self.app.world(), entity)
    }

    #[must_use]
    pub fn hit(&mut self, entity: Entity, hit: Hit) -> Option<HitTarget> {
        let world = self.app.world_mut();
        let key = *world.get::<EntityUuid>(entity)?;
        let state = moving_state(world, entity)?;
        let target = HitTarget {
            entity,
            key,
            position: state.position,
        };
        world.resource_mut::<PendingHits>().push(
            target,
            WriterKey::Command { sequence: 0 },
            hit,
            None,
        );
        Some(target)
    }

    pub fn states(&mut self) -> Vec<(Entity, EntityUuid, BodyState)> {
        let world = self.app.world_mut();
        let mut query = world.query::<(Entity, &EntityUuid, Kinematics)>();
        let mut states: Vec<(Entity, EntityUuid, BodyState)> = query
            .iter(world)
            .map(|(entity, key, kinematics)| (entity, *key, kinematics.state()))
            .collect();
        states.sort_by_key(|(_, key, _)| *key);
        states
    }

    pub fn step(&mut self) {
        let world = self.app.world_mut();
        world
            .resource_mut::<BirthClock>()
            .set_if_neq(BirthClock(self.tick));
        world.run_schedule(FixedFirst);
        world.run_schedule(FixedUpdate);
        self.tick = self.tick.wrapping_add(1);
    }

    fn lay_floor(&mut self, sections: core::ops::Range<i32>, stone: BlockStateId) {
        let world = self.app.world_mut();
        let mut system: SystemState<WorldViewMut> = SystemState::new(world);
        let Ok(mut view) = system.get_mut(world) else {
            return;
        };
        let Some(mut blocks) = view.get_mut(self.dimension) else {
            return;
        };
        let top = u8::try_from(FLOOR - 1).unwrap_or_default();
        for z in sections.clone() {
            for x in sections.clone() {
                if let Ok(mut section) = blocks.section_mut(SectionPos::new(x, 0, z)) {
                    section.fill_box(LocalPos::new(0, 0, 0), LocalPos::new(15, top, 15), stone);
                }
            }
        }
    }
}

const PLAYERS: u32 = 100;
const PEN_MOBS: u32 = 30;
const PEN_PERIOD: i32 = 2;
const PEN_INSIDE: f64 = 1.0;
const PIG_HALF_WIDTH: f64 = 0.45;
const WALL_HEIGHT: i32 = 2;
const TURN_DEGREES: u32 = 6;
const DECAYED_SIDEWAYS: f32 = 1.0e-4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpreadInput {
    HalfSteered,
    None,
    Decayed,
}

impl TestScene {
    pub fn spread(half: i32, mobs: u32, seed: u64) -> Self {
        Self::spread_with(half, mobs, seed, SpreadInput::HalfSteered)
    }

    pub fn at_rest(half: i32, mobs: u32, seed: u64) -> Self {
        Self::spread_with(half, mobs, seed, SpreadInput::None)
    }

    pub fn at_rest_with_input(half: i32, mobs: u32, seed: u64) -> Self {
        Self::spread_with(half, mobs, seed, SpreadInput::Decayed)
    }

    fn spread_with(half: i32, mobs: u32, seed: u64, input: SpreadInput) -> Self {
        let mut scene = Self::flat(half);
        if input == SpreadInput::Decayed {
            scene.add_still_ai();
        }
        let range = f64::from(half * 32) - 1.0;
        let mut rng = TestRng(seed);
        let positions: Vec<DVec3> = (0..mobs)
            .map(|_| {
                let x = rng.range(-range, range);
                let z = rng.range(-range, range);
                DVec3::new(x, f64::from(FLOOR), z)
            })
            .collect();
        let pigs = scene.spawn_pigs(&positions);
        match input {
            SpreadInput::HalfSteered => {
                scene.steered = pigs.iter().step_by(2).copied().collect();
                let world = scene.app.world_mut();
                for &pig in &scene.steered {
                    world.entity_mut(pig).insert(Steering::default());
                }
            }
            SpreadInput::None => {}
            SpreadInput::Decayed => scene.decay_input(&pigs),
        }
        let world = scene.app.world_mut();
        for index in 0..PLAYERS {
            let x = rng.range(-range, range);
            let z = rng.range(-range, range);
            world.spawn((
                Player,
                EntityUuid::from_u128(u128::MAX - u128::from(index)),
                Transform {
                    translation: DVec3::new(x, f64::from(FLOOR), z),
                    ..Transform::IDENTITY
                },
                Pose::Standing,
            ));
        }
        scene.modify(&pigs);
        scene
    }

    pub fn pens(mobs: u32, seed: u64) -> Self {
        let pens = mobs / PEN_MOBS + u32::from(!mobs.is_multiple_of(PEN_MOBS));
        let side = (1..).find(|side| side * side >= pens).unwrap_or(1);
        let side = i32::try_from(side).unwrap_or(i32::MAX);
        let width = side * PEN_PERIOD + 1;
        let half = (width / 2 + 31) / 32;
        let mut scene = Self::flat(half);
        scene
            .app
            .insert_resource(CurrentRegistries::new(test_registries().clone()));
        let origin = -width / 2;
        scene.lay_walls(origin, side);
        let mut rng = TestRng(seed);
        let positions: Vec<DVec3> = (0..mobs)
            .map(|index| {
                let pen = i32::try_from(index / PEN_MOBS).unwrap_or(i32::MAX);
                let low = |cell: i32| f64::from(origin + cell * PEN_PERIOD + 1) + PIG_HALF_WIDTH;
                let high = |cell: i32| low(cell) + PEN_INSIDE - 2.0 * PIG_HALF_WIDTH;
                let (column, row) = (pen % side, pen / side);
                let x = rng.range(low(column), high(column));
                let z = rng.range(low(row), high(row));
                DVec3::new(x, f64::from(FLOOR), z)
            })
            .collect();
        let pigs = scene.spawn_pigs(&positions);
        scene.modify(&pigs);
        scene
    }

    pub fn steer(&mut self) {
        let turn = (self.tick % u64::from(360 / TURN_DEGREES)) as u32 * TURN_DEGREES;
        let world = self.app.world_mut();
        for &entity in &self.steered {
            let Some(&key) = world.get::<EntityUuid>(entity) else {
                continue;
            };
            if world.get::<Gait>(entity).is_none() {
                continue;
            }
            let speed = world
                .get::<Attributes>(entity)
                .and_then(|attributes| attributes.instances().value(Attribute::MovementSpeed))
                .unwrap_or(Attribute::MovementSpeed.definition().default);
            if world.get::<Dying>(entity).is_some() {
                continue;
            }
            let yaw = (key.as_u128() % 360) as u32 + turn;
            if let Some(mut steering) = world.get_mut::<Steering>(entity) {
                let mut next = *steering;
                next.decay();
                next.input.forward = 1.0;
                next.jump = false;
                next.speed = speed as f32;
                next.wanted.yaw = (yaw % 360) as f32;
                steering.set_if_neq(next);
            }
        }
    }

    fn spawn_pigs(&mut self, positions: &[DVec3]) -> Vec<Entity> {
        let mut spawns: Vec<(u32, DVec3)> = (0..).zip(positions.iter().copied()).collect();
        spawns.sort_by_key(|&(index, position)| (TileKey::at(position), index));
        let mut pigs: Vec<(u32, Entity)> = spawns
            .into_iter()
            .map(|(index, position)| {
                let key = EntityUuid::from_u128(u128::from(index));
                let id = EntityId(index);
                let pig = self.spawn_with_health(
                    id,
                    key,
                    mob_start(position),
                    EntityType::Pig,
                    type_max_health(EntityType::Pig),
                );
                (index, pig)
            })
            .collect();
        pigs.sort_by_key(|&(index, _)| index);
        pigs.into_iter().map(|(_, entity)| entity).collect()
    }

    fn add_still_ai(&mut self) {
        self.app
            .add_plugins(StillAiPlugin)
            .insert_resource(WorldSeed(0))
            .insert_resource(GameTime(0))
            .add_systems(
                FixedUpdate,
                count_game_tick
                    .after(TickSet::DomainInput)
                    .before(TickSet::ClientInput)
                    .before(MobSet::Think)
                    .run_if(tick_runs_normally),
            );
    }

    fn decay_input(&mut self, pigs: &[Entity]) {
        let world = self.app.world_mut();
        for &pig in pigs {
            world.entity_mut(pig).insert(Steering {
                input: MoveInput {
                    sideways: DECAYED_SIDEWAYS,
                    ..MoveInput::default()
                },
                ..Steering::default()
            });
        }
    }

    fn modify(&mut self, pigs: &[Entity]) {
        let modifiers = [
            (
                Attribute::MovementSpeed,
                "quick",
                0.2,
                ModifierOperation::AddMultipliedTotal,
            ),
            (
                Attribute::MovementSpeed,
                "brisk",
                0.01,
                ModifierOperation::AddValue,
            ),
            (
                Attribute::Gravity,
                "heavy",
                0.05,
                ModifierOperation::AddMultipliedTotal,
            ),
            (
                Attribute::Scale,
                "small",
                -0.05,
                ModifierOperation::AddMultipliedTotal,
            ),
            (
                Attribute::StepHeight,
                "high",
                0.1,
                ModifierOperation::AddValue,
            ),
        ];
        let edits: Vec<(Attribute, InstanceEdit)> = modifiers
            .into_iter()
            .filter_map(|(attribute, path, amount, operation)| {
                let id = ResourceLocationBuf::new("test", path).ok()?;
                let modifier =
                    InstanceModifier::new(id, amount, operation, ModifierKind::Transient);
                Some((attribute, InstanceEdit::Put(modifier)))
            })
            .collect();
        self.step();
        let world = self.app.world_mut();
        for &target in pigs {
            for (attribute, edit) in &edits {
                world.trigger(AttributeEdit::instance(target, *attribute, edit.clone()));
            }
        }
    }

    fn lay_walls(&mut self, origin: i32, side: i32) {
        let stone = TestBlocks::new().stone;
        let dimension = self.dimension;
        let world = self.app.world_mut();
        let mut system: SystemState<WorldViewMut> = SystemState::new(world);
        let Ok(mut view) = system.get_mut(world) else {
            return;
        };
        let Some(mut blocks) = view.get_mut(dimension) else {
            return;
        };
        let end = origin + side * PEN_PERIOD;
        let walls = (0..=side).flat_map(|line| {
            let at = origin + line * PEN_PERIOD;
            (origin..=end).flat_map(move |along| {
                (FLOOR..FLOOR + WALL_HEIGHT)
                    .flat_map(move |y| [BlockPos::new(at, y, along), BlockPos::new(along, y, at)])
            })
        });
        for block in walls {
            if blocks.set_block(block, stone).is_err() {
                return;
            }
        }
    }
}
