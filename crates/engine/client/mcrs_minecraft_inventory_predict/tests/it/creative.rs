use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use bevy_time::Fixed;
use bevy_time::Time;
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_engine_item_commit::Denial;
use mcrs_minecraft_engine_item_commit::RequestCheck;
use mcrs_minecraft_engine_item_request::RequestSourceAppExt;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_inventory_input::CreativeArea;
use mcrs_minecraft_inventory_input::CreativeClick;
use mcrs_minecraft_inventory_input::GridSlotAccess;
use mcrs_minecraft_inventory_input::HotbarSlotWrite;
use mcrs_minecraft_inventory_input::MenuAction;
use mcrs_minecraft_inventory_input::MenuInput;
use mcrs_minecraft_item::inventory::slots;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::fixture::DIRT;
use crate::fixture::STONE;
use crate::fixture::client_with_player;
use crate::fixture::content;
use crate::fixture::cursor;
use crate::fixture::stack;
use crate::server::Server;

const BURST: usize = 64;

#[derive(Resource, Clone, Copy)]
struct DenyEach(Denial);

fn deny_each(mut check: On<RequestCheck>, denial: Res<DenyEach>) {
    check.deny(denial.0);
}

fn creative(area: CreativeArea, kind: ClickKind) -> MenuAction {
    MenuAction::Creative(CreativeClick {
        area,
        click: Click {
            kind,
            button: 0,
            clicked: Clicked::Outside,
        },
    })
}

fn with_length(world: &World, stack: &ItemStack) -> WireStackWithLength {
    let names = RegistryNames::new(
        world.resource::<CurrentRegistries>(),
        world.resource::<ItemTable>(),
    );
    WireStackWithLength::write(Some(stack.as_template()), &names)
        .expect("the stack has a wire form")
}

#[test]
fn the_drop_counter_passes_a_burst_of_creative_drops_and_refuses_the_next() {
    let (mut app, player) = client_with_player();
    let mut server = Server::join(&mut app);
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));
    let shown = stack(STONE, 1);
    let throw = MenuAction::Creative(CreativeClick {
        area: CreativeArea::Grid(Some(shown.clone()), GridSlotAccess::Open),
        click: Click {
            kind: ClickKind::Throw,
            button: 0,
            clicked: Clicked::Outside,
        },
    });
    for _ in 0..=BURST {
        app.world_mut().write_message(MenuInput {
            viewer: player,
            action: throw.clone(),
        });
    }
    app.update();
    app.world_mut()
        .query::<&mut ClientConnection>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("marker"),
        });
    app.update();

    let drop = ServerboundSetCreativeModeSlot {
        slot: -1,
        item: with_length(app.world(), &shown),
    };
    let sent =
        server.each_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>();
    assert_eq!(sent, vec![drop; BURST]);
}

#[test]
fn the_drop_counter_decays_by_one_each_fixed_tick() {
    let (mut app, player) = client_with_player();
    app.insert_resource(Time::<Fixed>::from_hz(20.0));
    let mut server = Server::join(&mut app);
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));
    let shown = stack(STONE, 1);
    let throw = MenuAction::Creative(CreativeClick {
        area: CreativeArea::Grid(Some(shown.clone()), GridSlotAccess::Open),
        click: Click {
            kind: ClickKind::Throw,
            button: 0,
            clicked: Clicked::Outside,
        },
    });
    for ticks in [0, 1, 19, 1] {
        let timestep = app.world().resource::<Time<Fixed>>().timestep();
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .advance_by(timestep * ticks);
        for _ in 0..=BURST {
            app.world_mut().write_message(MenuInput {
                viewer: player,
                action: throw.clone(),
            });
        }
        app.update();
    }
    app.world_mut()
        .query::<&mut ClientConnection>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("marker"),
        });
    app.update();

    let drop = ServerboundSetCreativeModeSlot {
        slot: -1,
        item: with_length(app.world(), &shown),
    };
    let sent =
        server.each_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>();
    assert_eq!(sent, vec![drop; BURST + 2]);
}

#[test]
fn a_denied_creative_drop_sends_no_packet_and_keeps_the_cursor() {
    let (mut app, player) = client_with_player();
    let mut server = Server::join(&mut app);
    let denial = Denial {
        source: app.allocate_request_source().unwrap(),
        code: 1,
    };
    app.insert_resource(DenyEach(denial))
        .add_observer(deny_each);
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));
    let shown = stack(STONE, 1);
    for action in [
        creative(
            CreativeArea::Grid(Some(shown), GridSlotAccess::Open),
            ClickKind::PickUp,
        ),
        creative(CreativeArea::Inventory, ClickKind::PickUp),
    ] {
        app.world_mut().write_message(MenuInput {
            viewer: player,
            action,
        });
    }
    app.update();
    app.world_mut()
        .query::<&mut ClientConnection>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("marker"),
        });
    app.update();

    let sent =
        server.each_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>();
    assert_eq!(sent, vec![]);
    assert_eq!(cursor(app.world()), Some((STONE, 1)));
}

#[test]
fn over_capacity_saved_stacks_are_capped_on_grid_pickup_and_skipped_on_hotbar_load() {
    let (mut app, player) = client_with_player();
    let mut server = Server::join(&mut app);
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));

    app.world_mut().write_message(MenuInput {
        viewer: player,
        action: creative(
            CreativeArea::Grid(Some(stack(STONE, 65)), GridSlotAccess::Open),
            ClickKind::PickUp,
        ),
    });
    app.update();
    assert_eq!(cursor(app.world()), Some((STONE, 64)));

    let seed_writes = [
        HotbarSlotWrite::Set(Some(stack(DIRT, 3))),
        HotbarSlotWrite::Set(Some(stack(DIRT, 4))),
        HotbarSlotWrite::Set(Some(stack(DIRT, 5))),
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
    ];
    app.world_mut().write_message(MenuInput {
        viewer: player,
        action: MenuAction::LoadCreativeHotbar(Box::new(seed_writes)),
    });
    app.update();
    app.world_mut()
        .query::<&mut ClientConnection>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("seeded"),
        });
    app.update();
    let _ = server.each_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>();

    let load_writes = [
        HotbarSlotWrite::Set(Some(stack(STONE, 65))),
        HotbarSlotWrite::Set(Some(stack(STONE, 37))),
        HotbarSlotWrite::Set(None),
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
        HotbarSlotWrite::Skip,
    ];
    app.world_mut().write_message(MenuInput {
        viewer: player,
        action: MenuAction::LoadCreativeHotbar(Box::new(load_writes)),
    });
    app.update();
    app.world_mut()
        .query::<&mut ClientConnection>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("loaded"),
        });
    app.update();

    let empty_item = {
        let names = RegistryNames::new(
            app.world().resource::<CurrentRegistries>(),
            app.world().resource::<ItemTable>(),
        );
        WireStackWithLength::write(None, &names).expect("empty wire stack")
    };
    let expected_packets = vec![
        ServerboundSetCreativeModeSlot {
            slot: slots::held(1).cast_signed(),
            item: with_length(app.world(), &stack(STONE, 37)),
        },
        ServerboundSetCreativeModeSlot {
            slot: slots::held(2).cast_signed(),
            item: empty_item,
        },
    ];
    let sent =
        server.each_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>();
    assert_eq!(sent, expected_packets);
    assert_eq!(content(app.world(), slots::held(0)), Some((DIRT, 3)));
    assert_eq!(content(app.world(), slots::held(1)), Some((STONE, 37)));
    assert_eq!(content(app.world(), slots::held(2)), None);
}
