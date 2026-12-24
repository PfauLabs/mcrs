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
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
use mcrs_minecraft_engine_slots::{InSlot, Slots};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as ClockKey;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE};
use mcrs_minecraft_gui_item_icon::{DynamicIconContext, SlotIcon};
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_slots::SlotIconPlugin;
use mcrs_minecraft_inventory_file::PlayerItems;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_icon::{IconSources, ItemIcon, resolve};
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_player_holders::{PlayerHoldersPlugin, restore_holders};
use mcrs_minecraft_protocol_field::GlobalPos;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_server_ticking::ServerTicking;
use mcrs_voxel::BlockPos;

fn stack(path: &str, count: u8) -> ItemStack {
    let name = format!("minecraft:{path}");
    let location = ResourceLocation::read(&name).unwrap();
    let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
    ItemStack::new(kind, Count::new(count).unwrap())
}

fn occupant(app: &App, holder: Entity, index: usize) -> Entity {
    app.world()
        .get::<Slots>(holder)
        .unwrap()
        .get(index)
        .unwrap()
}

fn icon_of(app: &App, stack: Entity) -> ItemIcon {
    app.world().get::<SlotIcon>(stack).unwrap().icon
}

fn expected_icon(app: &App, item: &ItemStack, seed: i32) -> ItemIcon {
    let view = StackWithTable::new(item, &*TABLE);
    let models = app.world().resource();
    let registries = app.world().get_resource::<CurrentRegistries>();
    let sources = IconSources {
        models,
        registries: registries.map(|registries| &**registries),
        links: None,
    };
    let dynamic = app.world().resource::<DynamicIconContext>();
    resolve(view, &sources, &dynamic.context(seed))
}

fn current_dimension(name: &str) -> CurrentDimension {
    let loc = ResourceLocationBuf::read(name).unwrap();
    let dimension_type = test_registries()
        .registry::<DimensionTypeFile>()
        .unwrap()
        .by_name(&loc)
        .unwrap();
    CurrentDimension {
        key: ResourceKeyBuf::from_location(loc),
        dimension_type,
        is_flat: false,
    }
}

fn spawn_session_entity(app: &mut App, dim_name: &str, spawn_pos: BlockPos) -> Entity {
    let registries = test_registries();
    let overworld_key =
        ResourceKeyBuf::from_location(ResourceLocationBuf::read("minecraft:overworld").unwrap());
    let dim_loc = ResourceLocationBuf::read(dim_name).unwrap();
    let dim_key = ResourceKeyBuf::from_location(dim_loc.clone());
    let dim = registries
        .registry::<DimensionTypeFile>()
        .unwrap()
        .by_name(&dim_loc)
        .unwrap();
    let mut spawn_info = PlayerSpawnInfo::new(dim, dim_key.clone(), GameMode::Survival);
    spawn_info.last_depth_location = Some(GlobalPos {
        dimension: overworld_key.clone(),
        pos: BlockPos::new(0, 64, -10),
    });
    app.world_mut()
        .spawn((
            CurrentDimension {
                key: dim_key,
                dimension_type: dim,
                is_flat: false,
            },
            WorldSpawn(GlobalPos {
                dimension: overworld_key,
                pos: spawn_pos,
            }),
            JoinSettings {
                hardcore: false,
                show_death_screen: true,
                spawn: spawn_info,
            },
        ))
        .id()
}

fn setup_app(dim_name: &str) -> (App, Entity, Entity, Id<ClockKey>) {
    let mut app = App::new();
    app.insert_resource(*TABLE)
        .insert_resource({
            let mut models = MODELS.clone();
            models.grass_colormap = None;
            models
        })
        .add_plugins((ItemPlugin, PlayerHoldersPlugin, SlotIconPlugin));
    app.edit_schedule(Update, |schedule| {
        schedule.set_executor(SingleThreadedExecutor::new());
    });
    let registries = test_registries();
    let clock_registry = registries.registry::<WorldClock>().unwrap();
    let overworld_loc = ResourceLocationBuf::read("minecraft:overworld").unwrap();
    let overworld_clock = clock_registry.by_name(&overworld_loc).unwrap();
    let mut clocks = WorldClocks::default();
    clocks.reconcile(clock_registry.len());
    clocks.get_mut(overworld_clock).unwrap().total_ticks = 6000;
    app.insert_resource(CurrentRegistries::new(registries.clone()))
        .insert_resource(clocks)
        .insert_resource(GameTime(1))
        .insert_resource(ServerTicking::default());
    let session = spawn_session_entity(&mut app, dim_name, BlockPos::new(0, 64, 10));
    let player = app.world_mut().spawn_empty().id();
    app.world_mut()
        .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
        .unwrap();
    app.world_mut().flush();
    app.world_mut().entity_mut(player).insert((
        LocalPlayer,
        PhysicsTransform::from_translation(DVec3::new(0.5, 64.0, 0.5))
            .with_rotation(Rotation::new(0.0, 0.0)),
    ));
    (app, session, player, overworld_clock)
}

fn put_stack(app: &mut App, holder: Entity, slot: u16, item: ItemStack) {
    let world = app.world_mut();
    world.commands().spawn_stack(item).put_at(holder, slot);
    world.flush();
}

fn step_game_time(app: &mut App, game_time: i64, clock: Id<ClockKey>, ticks: i64) {
    app.world_mut().resource_mut::<GameTime>().0 = game_time;
    app.world_mut()
        .resource_mut::<WorldClocks>()
        .get_mut(clock)
        .unwrap()
        .total_ticks = ticks;
    app.world_mut().run_schedule(Update);
}

#[test]
fn closed_and_open_inventory_menu_switch_seeds_even_when_ticks_are_frozen() {
    let (mut app, _session, player, overworld_clock) = setup_app("minecraft:the_nether");
    let compass = stack("compass", 1);
    put_stack(&mut app, player, 0, compass.clone());
    put_stack(&mut app, player, 1, stack("stone", 1));
    put_stack(&mut app, player, 8, compass.clone());
    put_stack(&mut app, player, 40, compass.clone());
    let mut frozen = ServerTicking::default();
    frozen.frozen = true;
    frozen.decide();
    *app.world_mut().resource_mut::<ServerTicking>() = frozen;
    app.world_mut().run_schedule(Update);
    step_game_time(&mut app, 25, overworld_clock, 6000);

    let slot_0 = occupant(&app, player, 0);
    let static_slot = occupant(&app, player, 1);
    let slot_8 = occupant(&app, player, 8);
    let slot_40 = occupant(&app, player, 40);

    assert_eq!(icon_of(&app, slot_0), expected_icon(&app, &compass, 1));
    assert_eq!(icon_of(&app, slot_8), expected_icon(&app, &compass, 9));
    assert_eq!(icon_of(&app, slot_40), expected_icon(&app, &compass, 10));
    let closed_icons = [slot_0, slot_8, slot_40].map(|e| icon_of(&app, e));
    let static_tick = app
        .world()
        .entity(static_slot)
        .get_ref::<SlotIcon>()
        .unwrap()
        .last_changed();

    let inv_menu = app.world().get::<Menus>(player).unwrap().open().unwrap();
    let layout = app.world().get::<MenuLayout>(inv_menu).unwrap().clone();
    let parts = *app.world().get::<MenuParts>(inv_menu).unwrap();
    let geometry = MenuGeometry::of_layout(&layout).unwrap();
    let menu_seed = |index: u16| {
        let target = InSlot::new_raw(player, index).slot_ref();
        let entry = (0..layout.len())
            .find(|&i| layout.entry(i).and_then(|e| parts.slot(e)) == Some(target))
            .unwrap();
        let corner = geometry.entry(entry).unwrap();
        corner
            .x
            .wrapping_add(corner.y.wrapping_mul(geometry.width()))
    };
    let dynamic_before = app
        .world()
        .resource_ref::<DynamicIconContext>()
        .last_changed();

    app.world_mut()
        .entity_mut(inv_menu)
        .insert(ScreenEntry::default());
    app.world_mut().run_schedule(Update);

    assert_eq!(
        app.world()
            .resource_ref::<DynamicIconContext>()
            .last_changed(),
        dynamic_before
    );
    assert_eq!(
        app.world()
            .entity(static_slot)
            .get_ref::<SlotIcon>()
            .unwrap()
            .last_changed(),
        static_tick
    );
    let open_icons = [slot_0, slot_8, slot_40].map(|e| icon_of(&app, e));
    assert_eq!(open_icons[0], expected_icon(&app, &compass, menu_seed(0)));
    assert_eq!(open_icons[1], expected_icon(&app, &compass, menu_seed(8)));
    assert_eq!(open_icons[2], expected_icon(&app, &compass, menu_seed(40)));
    assert_ne!(open_icons, closed_icons);

    app.world_mut().entity_mut(inv_menu).remove::<ScreenEntry>();
    app.world_mut().run_schedule(Update);

    assert_eq!(
        [slot_0, slot_8, slot_40].map(|e| icon_of(&app, e)),
        closed_icons
    );
    assert_eq!(
        app.world()
            .entity(static_slot)
            .get_ref::<SlotIcon>()
            .unwrap()
            .last_changed(),
        static_tick
    );
}

#[test]
fn overworld_to_nether_dimension_switch_updates_clock_and_spawn_compass() {
    let (mut app, session, player, overworld_clock) = setup_app("minecraft:overworld");
    put_stack(&mut app, player, 0, stack("clock", 1));
    put_stack(&mut app, player, 1, stack("compass", 1));
    let clock_slot = occupant(&app, player, 0);
    let compass_slot = occupant(&app, player, 1);
    app.world_mut().run_schedule(Update);
    for tick in 2..=60 {
        step_game_time(&mut app, tick, overworld_clock, 6000);
    }
    let overworld_clock_icon = icon_of(&app, clock_slot);
    let overworld_compass_icon = icon_of(&app, compass_slot);

    *app.world_mut()
        .get_mut::<CurrentDimension>(session)
        .unwrap() = current_dimension("minecraft:the_nether");
    app.world_mut().run_schedule(Update);
    let mut clock_samples = Vec::new();
    let mut compass_samples = Vec::new();
    for tick in 61..=140 {
        step_game_time(&mut app, tick, overworld_clock, 6000);
        clock_samples.push(icon_of(&app, clock_slot));
        compass_samples.push(icon_of(&app, compass_slot));
    }
    assert!(
        clock_samples
            .iter()
            .any(|&icon| icon != overworld_clock_icon),
        "nether clock must diverge from overworld noon"
    );
    assert!(
        clock_samples.windows(2).any(|pair| pair[0] != pair[1]),
        "nether clock must keep spinning"
    );
    assert!(
        compass_samples
            .iter()
            .any(|&icon| icon != overworld_compass_icon),
        "nether spawn compass must diverge from valid overworld spawn"
    );
    assert!(
        compass_samples.windows(2).any(|pair| pair[0] != pair[1]),
        "nether spawn compass must keep spinning"
    );
}

#[test]
fn world_spawn_update_rotates_spawn_compass_without_slot_change() {
    let (mut app, session, player, overworld_clock) = setup_app("minecraft:overworld");
    put_stack(&mut app, player, 0, stack("compass", 1));
    let compass_slot = occupant(&app, player, 0);
    app.world_mut().run_schedule(Update);
    for tick in 2..=60 {
        step_game_time(&mut app, tick, overworld_clock, 6000);
    }
    let ahead = icon_of(&app, compass_slot);
    let overworld_key =
        ResourceKeyBuf::from_location(ResourceLocationBuf::read("minecraft:overworld").unwrap());
    *app.world_mut().get_mut::<WorldSpawn>(session).unwrap() = WorldSpawn(GlobalPos {
        dimension: overworld_key,
        pos: BlockPos::new(0, 64, -10),
    });
    app.world_mut().run_schedule(Update);
    let behind = icon_of(&app, compass_slot);
    assert_ne!(behind, ahead);
}

#[test]
fn frozen_ticks_snap_valid_compass_on_turn_and_hold_clock_steady() {
    let (mut app, _session, player, overworld_clock) = setup_app("minecraft:overworld");
    let clock = stack("clock", 1);
    let compass = stack("compass", 1);
    put_stack(&mut app, player, 0, clock);
    put_stack(&mut app, player, 1, compass.clone());
    let clock_slot = occupant(&app, player, 0);
    let compass_slot = occupant(&app, player, 1);
    app.world_mut().run_schedule(Update);
    for tick in 2..=40 {
        step_game_time(&mut app, tick, overworld_clock, 6000);
    }
    let clock_before = icon_of(&app, clock_slot);
    let compass_before = icon_of(&app, compass_slot);

    let mut frozen = ServerTicking::default();
    frozen.frozen = true;
    frozen.decide();
    *app.world_mut().resource_mut::<ServerTicking>() = frozen;
    app.world_mut()
        .resource_mut::<WorldClocks>()
        .get_mut(overworld_clock)
        .unwrap()
        .total_ticks = 18000;
    app.world_mut()
        .get_mut::<PhysicsTransform>(player)
        .unwrap()
        .rotation = Rotation::new(180.0, 0.0);
    app.world_mut().run_schedule(Update);

    assert_eq!(icon_of(&app, clock_slot), clock_before);
    let compass_after = icon_of(&app, compass_slot);
    assert_ne!(compass_after, compass_before);
    assert_eq!(compass_after, expected_icon(&app, &compass, 2));
}

#[test]
fn session_teardown_and_rejoin_reset_and_reactivate_dynamic_icon_context() {
    let (mut app, session, player, _overworld_clock) = setup_app("minecraft:overworld");
    app.world_mut().run_schedule(Update);
    let dynamic = app.world().resource::<DynamicIconContext>();
    assert!(dynamic.is_active());
    assert_eq!(
        dynamic.dimension(),
        Some(ResourceLocation::read("minecraft:overworld").unwrap())
    );
    assert!(dynamic.spawn().is_some());
    assert!(dynamic.recovery().is_some());

    app.world_mut().entity_mut(player).remove::<LocalPlayer>();
    app.world_mut().entity_mut(session).despawn();
    app.world_mut().run_schedule(Update);
    let dynamic = app.world().resource::<DynamicIconContext>();
    assert!(!dynamic.is_active());
    assert_eq!(dynamic.dimension(), None);
    assert_eq!(dynamic.spawn(), None);
    assert_eq!(dynamic.recovery(), None);

    let _session = spawn_session_entity(&mut app, "minecraft:overworld", BlockPos::new(0, 64, 10));
    app.world_mut().entity_mut(player).insert(LocalPlayer);
    app.world_mut().run_schedule(Update);
    let dynamic = app.world().resource::<DynamicIconContext>();
    assert!(dynamic.is_active());
    assert_eq!(
        dynamic.dimension(),
        Some(ResourceLocation::read("minecraft:overworld").unwrap())
    );
    assert!(dynamic.spawn().is_some());
    assert!(dynamic.recovery().is_some());
}
