#![cfg(test)]

use bevy::app::{App, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::schedule::SingleThreadedExecutor;
use bevy::math::DVec3;
use bevy::prelude::DetectChanges;
use mcrs_minecraft_client_session::{CurrentDimension, JoinSettings, LocalPlayer, WorldSpawn};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform};
use mcrs_minecraft_engine_item::{HolderCommandsExt, ItemPlugin};
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as ClockKey;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE};
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_slots::SlotIconPlugin;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind, PatchEntry, UndecodedWireValue};
use mcrs_minecraft_protocol_field::GlobalPos;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_test_alloc::{CountingAllocator, allocations};
use mcrs_voxel::BlockPos;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn stack(path: &str, count: u8) -> ItemStack {
    let name = format!("minecraft:{path}");
    let location = ResourceLocation::read(&name).unwrap();
    let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
    ItemStack::new(kind, Count::new(count).unwrap())
}

fn lodestone_compass(dimension: &str, x: u8, y: u8, z: u8) -> ItemStack {
    let mut bytes = vec![1, u8::try_from(dimension.len()).unwrap()];
    bytes.extend_from_slice(dimension.as_bytes());
    bytes.extend_from_slice(&[x, y, z, 1]);
    let mut template = stack("compass", 1).into_template();
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(DataComponentType::LodestoneTracker.id().number()),
        bytes,
    )));
    ItemStack::normalize(template, &*TABLE)
}

fn occupant(app: &App, holder: Entity, index: usize) -> Entity {
    app.world()
        .get::<Slots>(holder)
        .unwrap()
        .get(index)
        .unwrap()
}

fn setup_world() -> (App, Entity, Id<ClockKey>) {
    let mut app = App::new();
    app.insert_resource(*TABLE)
        .insert_resource({
            let mut models = MODELS.clone();
            models.grass_colormap = None;
            models
        })
        .add_plugins((ItemPlugin, SlotIconPlugin));
    app.edit_schedule(Update, |schedule| {
        schedule.set_executor(SingleThreadedExecutor::new());
    });
    let registries = test_registries();
    let overworld_loc = ResourceLocationBuf::read("minecraft:overworld").unwrap();
    let overworld_key = ResourceKeyBuf::from_location(overworld_loc.clone());
    let dim_type = registries
        .registry::<DimensionTypeFile>()
        .unwrap()
        .by_name(&overworld_loc)
        .unwrap();
    let clock_registry = registries.registry::<WorldClock>().unwrap();
    let overworld_clock = clock_registry.by_name(&overworld_loc).unwrap();
    let mut clocks = WorldClocks::default();
    clocks.reconcile(clock_registry.len());
    clocks.get_mut(overworld_clock).unwrap().total_ticks = 6000;
    app.insert_resource(CurrentRegistries::new(registries.clone()))
        .insert_resource(clocks)
        .insert_resource(GameTime(1));
    let mut spawn_info = PlayerSpawnInfo::new(dim_type, overworld_key.clone(), GameMode::Survival);
    spawn_info.last_depth_location = Some(GlobalPos {
        dimension: overworld_key.clone(),
        pos: BlockPos::new(0, 64, -10),
    });
    app.world_mut().spawn((
        CurrentDimension {
            key: overworld_key.clone(),
            dimension_type: dim_type,
            is_flat: false,
        },
        WorldSpawn(GlobalPos {
            dimension: overworld_key,
            pos: BlockPos::new(0, 64, 10),
        }),
        JoinSettings {
            hardcore: false,
            show_death_screen: true,
            spawn: spawn_info,
        },
    ));
    let player = app
        .world_mut()
        .spawn((
            LocalPlayer,
            PhysicsTransform::from_translation(DVec3::new(0.5, 64.0, 0.5))
                .with_rotation(Rotation::new(0.0, 0.0)),
        ))
        .id();
    let world = app.world_mut();
    world.commands().entity(player).load_inventory(vec![
        Some(stack("clock", 1)),
        Some(stack("compass", 1)),
        Some(lodestone_compass("minecraft:overworld", 10, 64, 0)),
        Some(stack("recovery_compass", 1)),
        Some(stack("stone", 1)),
        Some(stack("diamond", 1)),
    ]);
    world.flush();
    app.update();
    (app, player, overworld_clock)
}

fn step(
    app: &mut App,
    player: Entity,
    clock: Id<ClockKey>,
    game_time: i64,
    ticks: i64,
    pos: DVec3,
    yaw: f32,
) {
    app.world_mut().resource_mut::<GameTime>().0 = game_time;
    app.world_mut()
        .resource_mut::<WorldClocks>()
        .get_mut(clock)
        .unwrap()
        .total_ticks = ticks;
    let mut transform = app.world_mut().get_mut::<PhysicsTransform>(player).unwrap();
    transform.translation = pos;
    transform.rotation = Rotation::new(yaw, 0.0);
    app.world_mut().run_schedule(Update);
}

#[test]
fn steady_dynamic_icon_ticks_refresh_dynamic_slots_without_allocation_or_static_writes() {
    let (mut app, player, overworld_clock) = setup_world();
    let dynamic_slots = [0, 1, 2, 3].map(|slot| occupant(&app, player, slot));
    let static_slots = [4, 5].map(|slot| occupant(&app, player, slot));

    let initial_dynamic = dynamic_slots.map(|e| app.world().get::<SlotIcon>(e).unwrap().icon);
    assert!(
        initial_dynamic
            .iter()
            .all(mcrs_minecraft_item_icon::ItemIcon::is_dynamic)
    );
    assert!(
        static_slots
            .iter()
            .all(|&e| !app.world().get::<SlotIcon>(e).unwrap().icon.is_dynamic())
    );

    for i in 0..3 {
        step(
            &mut app,
            player,
            overworld_clock,
            2 + i,
            18000,
            DVec3::new(0.5 + i as f64, 64.0, 0.5),
            180.0 - i as f32 * 5.0,
        );
    }
    let static_before = static_slots.map(|e| {
        app.world()
            .entity(e)
            .get_ref::<SlotIcon>()
            .unwrap()
            .last_changed()
    });
    let before = allocations();
    for i in 0..8 {
        step(
            &mut app,
            player,
            overworld_clock,
            5 + i,
            18000 + i * 20,
            DVec3::new(3.5 + i as f64 * 0.5, 64.0, 0.5 + i as f64 * 0.25),
            165.0 - i as f32 * 10.0,
        );
    }
    assert_eq!(
        allocations() - before,
        0,
        "steady dynamic icon ticks must not allocate"
    );
    assert_eq!(
        static_slots.map(|e| app
            .world()
            .entity(e)
            .get_ref::<SlotIcon>()
            .unwrap()
            .last_changed()),
        static_before
    );
    for tick in 13..=60 {
        step(
            &mut app,
            player,
            overworld_clock,
            tick,
            18000,
            DVec3::new(0.5, 64.0, 0.5),
            180.0,
        );
    }
    let updated_dynamic = dynamic_slots.map(|e| app.world().get::<SlotIcon>(e).unwrap().icon);
    for (initial, updated) in initial_dynamic.iter().zip(updated_dynamic.iter()) {
        assert_ne!(updated, initial);
    }
    assert_eq!(
        static_slots.map(|e| app
            .world()
            .entity(e)
            .get_ref::<SlotIcon>()
            .unwrap()
            .last_changed()),
        static_before
    );
}
