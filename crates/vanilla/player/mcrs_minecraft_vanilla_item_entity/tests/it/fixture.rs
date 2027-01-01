use mcrs_minecraft_core::Baked;
use std::sync::LazyLock;

use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig, EntityIdCounter};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics_fixtures::load_section;
use mcrs_minecraft_engine_section::{ColumnIndex, SectionIndex};
use mcrs_minecraft_engine_session::Owner as PlayerOwner;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_engine_world::DimensionPlugin;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_entity::HandVelocity;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_entity::Start;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_vanilla_item_entity::ItemEntityPlugin;
use mcrs_minecraft_vanilla_item_entity::PickedUp;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

pub const STONE: Kind = Kind(1);
pub const DIRT: Kind = Kind(2);
pub const FLOOR: f64 = 0.0;
pub const PLAYER: u128 = 7;
pub const PLAYER_ID: EntityId = EntityId(1);

static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let files = ["air", "stone", "dirt"].iter().zip(0..).map(|(name, id)| {
        format!(
            r#"{{"format_version": "1.21.130", "minecraft:item":{{"description":{{"identifier":"minecraft:{name}","protocol_id":{id}}},"components":{{"minecraft:max_stack_size":64}}}}}}"#
        )
    });
    let files: Vec<String> = files.collect();
    bake(
        files.iter().map(|bytes| DefinitionFile {
            name: "test",
            bytes: bytes.as_bytes(),
        }),
        report_names().expect("the report names load"),
    )
    .expect("the test items bake")
    .table
});

pub fn app() -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let blocks = TestBlocks::new();
    let stone = blocks.stone;
    let mut app = App::new();
    app.configure_sets(FixedUpdate, MobPublish.in_set(TickSet::Project))
        .init_resource::<EntityIdCounter>()
        .insert_resource(Baked::new(Tables::new(blocks.table)))
        .init_resource::<BirthClock>()
        .insert_resource(*TABLE)
        .insert_resource(CurrentRegistries::new(test_registries().clone()))
        .add_plugins((
            DimensionPlugin,
            ItemPlugin,
            EntityMotionPlugin,
            EntityMotionReplicationPlugin,
            ItemEntityPlugin,
        ))
        .add_systems(FixedUpdate, advance_clock.in_set(TickSet::DomainInput));
    let world = app.world_mut();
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
                let state = if y < 0 { stone } else { BlockStateId::AIR };
                load_section(world, dimension, SectionPos::new(x, y, z), state);
            }
        }
    }
    app.edit_schedule(FixedUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    app
}

fn advance_clock(mut clock: ResMut<BirthClock>) {
    clock.0 += 1;
}

pub fn run(app: &mut App, ticks: u32) {
    for _ in 0..ticks {
        app.world_mut().run_schedule(FixedFirst);
        app.world_mut().run_schedule(FixedUpdate);
    }
}

pub fn at_rest(position: DVec3, values: ItemEntity) -> Launch {
    Launch {
        source: BirthSource::Block(BlockPos::new(0, 0, 0)),
        form: Form::Fixed(Start {
            position,
            velocity: DVec3::ZERO,
        }),
        values,
    }
}

pub fn thrown_down(feet: DVec3) -> Launch {
    Launch {
        source: BirthSource::Entity(EntityUuid::from_u128(PLAYER)),
        form: Form::Hand {
            feet,
            eye_height: 1.62,
            velocity: HandVelocity::Look {
                yaw: 0.0,
                pitch: 90.0,
            },
        },
        values: ItemEntity::with_pickup_delay(Cause::Throw.pickup_delay()),
    }
}

pub fn launch(world: &mut World, kind: Kind, count: u8, launch: Launch) -> Entity {
    let count = Count::new(count).expect("a count above 0");
    launch_stack(world, ItemStack::new(kind, count), launch)
}

pub fn launch_stack(world: &mut World, stack: ItemStack, launch: Launch) -> Entity {
    let stack = world.commands().spawn_stack(stack).launch(launch).id();
    world.flush();
    stack
}

pub fn collector(world: &mut World, feet: DVec3, mode: GameMode) -> Entity {
    world
        .spawn((
            Player,
            PlayerOwner(PlayerSession(0)),
            EntityUuid::from_u128(PLAYER),
            Transform::from_translation(feet),
            Pose::Standing,
            PlayerGameMode(mode),
            Slots::new(41),
            Selected(0),
        ))
        .id()
}

pub fn move_collector(world: &mut World, collector: Entity, feet: DVec3) {
    world
        .get_mut::<Transform>(collector)
        .expect("a collector")
        .translation = feet;
}

pub fn items(world: &mut World) -> Vec<(Entity, DVec3, u8, ItemEntity)> {
    let mut items: Vec<(Entity, DVec3, u8, ItemEntity)> = world
        .query_filtered::<(Entity, &Transform, &Count, &ItemEntity), With<Dropped>>()
        .iter(world)
        .map(|(stack, placed, count, item)| (stack, placed.translation, count.get(), *item))
        .collect();
    items.sort_by(|left, right| left.1.x.total_cmp(&right.1.x));
    items
}

pub fn picked_up(world: &mut World) -> Vec<PickedUp> {
    world.resource_mut::<Messages<PickedUp>>().drain().collect()
}

pub fn slot_count(world: &World, holder: Entity, index: usize) -> Option<u8> {
    let stack = world.get::<Slots>(holder)?.get(index)?;
    world.get::<Count>(stack).map(|count| count.get())
}

pub fn fill_slot(world: &mut World, holder: Entity, index: u16, kind: Kind, count: u8) {
    let count = Count::new(count).expect("a count above 0");
    world
        .commands()
        .spawn_stack(ItemStack::new(kind, count))
        .put_at(holder, index);
    world.flush();
}
