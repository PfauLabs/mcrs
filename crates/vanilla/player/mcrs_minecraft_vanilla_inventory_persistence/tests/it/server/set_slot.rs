use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_player_holders::InventoryActionKind;
use mcrs_minecraft_player_holders::PlayerInventoryAction;
use mcrs_minecraft_vanilla_inventory::PlayerInventoryCommandsExt;

use crate::server::click::joined;
use crate::server::click::sent;
use crate::server::fixture::DIRT;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::patched_stone;
use crate::server::fixture::slot_stack;
use crate::server::fixture::stack;
use crate::server::fixture::stacks;

#[derive(Resource)]
struct WriteRequest {
    player: Entity,
    slot: SlotRef,
    stack: Option<ItemStack>,
    use_trigger: bool,
    old_entity: Option<Entity>,
}

#[derive(Resource, Default)]
struct ReadResult {
    ran: bool,
    stack: Option<ItemStack>,
    old_alive: Option<bool>,
}

fn writer(request: Res<WriteRequest>, mut commands: Commands) {
    if request.use_trigger {
        commands.trigger(PlayerInventoryAction {
            player: request.player,
            kind: InventoryActionKind::SetSlot {
                slot: request.slot,
                stack: request.stack.clone(),
            },
        });
    } else {
        commands
            .entity(request.player)
            .set_slot(request.slot, request.stack.clone());
    }
}

fn reader(
    request: Res<WriteRequest>,
    holders: Query<&Slots>,
    all_entities: Query<Entity>,
    mut stacks: Stacks,
    mut result: ResMut<ReadResult>,
) {
    result.ran = true;
    result.stack = holders
        .get(request.slot.holder)
        .ok()
        .and_then(|slots| slots.get(usize::from(request.slot.index)))
        .and_then(|entity| stacks.to_value(entity));
    result.old_alive = request
        .old_entity
        .map(|entity| all_entities.get(entity).is_ok());
}

fn creative_writer(request: Res<WriteRequest>, mut commands: Commands) {
    commands.trigger(PlayerInventoryAction {
        player: request.player,
        kind: InventoryActionKind::CreativeSet {
            slot: request.slot,
            stack: request.stack.clone(),
        },
    });
}

#[test]
fn set_slot_trigger_in_survival_is_readable_and_synced_in_same_tick() {
    let mut app = app();
    let expected = patched_stone();
    let player = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Survival));
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 1,
            },
            stack: Some(expected.clone()),
            use_trigger: true,
            old_entity: None,
        });
        world.init_resource::<ReadResult>();
        player
    };
    app.add_systems(
        FixedUpdate,
        (writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let read = app.world().resource::<ReadResult>();
    assert!(read.ran);
    assert_eq!(read.stack, Some(expected.clone()));
    assert_eq!(slot_stack(app.world_mut(), player, 1), Some(expected));
    let packets = sent(app.world_mut());
    assert_eq!(packets.len(), 1);
    assert!(packets[0].starts_with("slot 37 "), "{}", packets[0]);
}

#[test]
fn set_slot_command_in_creative_is_readable_and_synced_in_same_tick() {
    let mut app = app();
    let expected = stack(DIRT, 12);
    let player = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Creative));
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 2,
            },
            stack: Some(expected.clone()),
            use_trigger: false,
            old_entity: None,
        });
        world.init_resource::<ReadResult>();
        player
    };
    app.add_systems(
        FixedUpdate,
        (writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let read = app.world().resource::<ReadResult>();
    assert!(read.ran);
    assert_eq!(read.stack, Some(expected.clone()));
    assert_eq!(slot_stack(app.world_mut(), player, 2), Some(expected));
    assert_eq!(sent(app.world_mut()), vec!["slot 38 2x12 state 2"]);
}

#[test]
fn set_slot_replaces_existing_stack_in_survival_and_despawns_old_entity() {
    let mut app = app();
    let replacement = stack(DIRT, 9);
    let (player, old_entity) = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Survival));
        let old_entity = world
            .get::<Slots>(player)
            .and_then(|slots| slots.get(0))
            .expect("slot 0 holds initial stack");
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 0,
            },
            stack: Some(replacement.clone()),
            use_trigger: true,
            old_entity: Some(old_entity),
        });
        world.init_resource::<ReadResult>();
        (player, old_entity)
    };
    app.add_systems(
        FixedUpdate,
        (writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let read = app.world().resource::<ReadResult>();
    assert!(read.ran);
    assert_eq!(read.stack, Some(replacement));
    assert_eq!(read.old_alive, Some(false));
    assert!(app.world().get_entity(old_entity).is_err());
    assert_eq!(stacks(app.world(), player), vec![(0, DIRT, 9)]);
    assert_eq!(sent(app.world_mut()), vec!["slot 36 2x9 state 2"]);
}

#[test]
fn set_slot_clears_slot_in_survival_and_despawns_old_entity() {
    let mut app = app();
    let (player, old_entity) = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Survival));
        let old_entity = world
            .get::<Slots>(player)
            .and_then(|slots| slots.get(0))
            .expect("slot 0 holds initial stack");
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 0,
            },
            stack: None,
            use_trigger: true,
            old_entity: Some(old_entity),
        });
        world.init_resource::<ReadResult>();
        (player, old_entity)
    };
    app.add_systems(
        FixedUpdate,
        (writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let read = app.world().resource::<ReadResult>();
    assert!(read.ran);
    assert_eq!(read.stack, None);
    assert_eq!(read.old_alive, Some(false));
    assert!(app.world().get_entity(old_entity).is_err());
    assert_eq!(stacks(app.world(), player), Vec::new());
    assert_eq!(sent(app.world_mut()), vec!["slot 36 empty state 2"]);
}

#[test]
fn set_slot_rejects_over_max_count_without_modifying_slot_or_leaking_entities() {
    let mut app = app();
    let (player, count_before) = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Survival));
        let count_before = world.query::<&Kind>().iter(world).count();
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 0,
            },
            stack: Some(ItemStack::new(
                STONE,
                Count::new(65).expect("count above zero"),
            )),
            use_trigger: true,
            old_entity: None,
        });
        world.init_resource::<ReadResult>();
        (player, count_before)
    };
    app.add_systems(
        FixedUpdate,
        (writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let count_after = app.world_mut().query::<&Kind>().iter(app.world()).count();
    assert_eq!(count_after, count_before);
    assert_eq!(
        app.world().resource::<ReadResult>().stack,
        Some(stack(STONE, 5))
    );
    assert_eq!(stacks(app.world(), player), vec![(0, STONE, 5)]);
    assert_eq!(sent(app.world_mut()), Vec::<String>::new());
}

#[test]
fn creative_set_action_in_survival_still_does_nothing() {
    let mut app = app();
    let player = {
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Survival));
        world.insert_resource(WriteRequest {
            player,
            slot: SlotRef {
                holder: player,
                index: 0,
            },
            stack: Some(stack(DIRT, 10)),
            use_trigger: true,
            old_entity: None,
        });
        world.init_resource::<ReadResult>();
        player
    };
    app.add_systems(
        FixedUpdate,
        (creative_writer, reader).chain().in_set(TickSet::Simulate),
    );

    app.world_mut().run_schedule(FixedUpdate);

    let read = app.world().resource::<ReadResult>();
    assert!(read.ran);
    assert_eq!(read.stack, Some(stack(STONE, 5)));
    assert_eq!(stacks(app.world(), player), vec![(0, STONE, 5)]);
    assert_eq!(sent(app.world_mut()), Vec::<String>::new());
}
