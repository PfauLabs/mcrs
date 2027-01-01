use bevy_app::App;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use bevy_time::Fixed;
use bevy_time::Time;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_client_session_fixtures::Joined;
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
use mcrs_minecraft_inventory_input::MenuAction;
use mcrs_minecraft_inventory_input::MenuInput;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::fixture::STONE;
use crate::fixture::cursor;
use crate::fixture::joined_client_with_player;
use crate::fixture::stack;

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

fn drop_body(world: &World, stack: &ItemStack) -> Vec<u8> {
    let names = RegistryNames::new(
        world.resource::<CurrentRegistries>(),
        world.resource::<ItemTable>(),
    );
    let mut bytes = Vec::new();
    let item = WireStackWithLength::write(Some(stack.as_template()), &names, &mut bytes)
        .expect("the stack has a wire form");
    let mut body = Vec::new();
    ServerboundSetCreativeModeSlot { slot: -1, item }
        .encode(&mut body)
        .expect("the packet encodes");
    body
}

fn send_marker(app: &mut App) {
    app.world_mut()
        .query_filtered::<PlayConnection, With<JoinedGame>>()
        .single_mut(app.world_mut())
        .expect("one connection")
        .writer()
        .expect("the connection is in the play phase")
        .write_packet(&ServerboundChatCommand {
            command: Bounded("marker"),
        });
    app.update();
}

#[test]
fn the_drop_counter_passes_a_burst_of_creative_drops_and_refuses_the_next() {
    let (
        Joined {
            mut app,
            mut server,
            ..
        },
        player,
    ) = joined_client_with_player();
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));
    let shown = stack(STONE, 1);
    let throw = MenuAction::Creative(CreativeClick {
        area: CreativeArea::Grid(Some(shown.clone())),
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
    send_marker(&mut app);

    let drop = drop_body(app.world(), &shown);
    let sent = server
        .bodies_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>()
        .expect("the client sends the packets");
    assert_eq!(sent, vec![drop; BURST]);
}

#[test]
fn the_drop_counter_decays_by_one_each_fixed_tick() {
    let (
        Joined {
            mut app,
            mut server,
            ..
        },
        player,
    ) = joined_client_with_player();
    app.insert_resource(Time::<Fixed>::from_hz(20.0));
    app.world_mut()
        .entity_mut(player)
        .insert(Abilities::new(GameMode::Creative));
    let shown = stack(STONE, 1);
    let throw = MenuAction::Creative(CreativeClick {
        area: CreativeArea::Grid(Some(shown.clone())),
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
    send_marker(&mut app);

    let drop = drop_body(app.world(), &shown);
    let sent = server
        .bodies_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>()
        .expect("the client sends the packets");
    assert_eq!(sent, vec![drop; BURST + 2]);
}

#[test]
fn a_denied_creative_drop_sends_no_packet_and_keeps_the_cursor() {
    let (
        Joined {
            mut app,
            mut server,
            ..
        },
        player,
    ) = joined_client_with_player();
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
        creative(CreativeArea::Grid(Some(shown)), ClickKind::PickUp),
        creative(CreativeArea::Inventory, ClickKind::PickUp),
    ] {
        app.world_mut().write_message(MenuInput {
            viewer: player,
            action,
        });
    }
    app.update();
    send_marker(&mut app);

    let sent = server
        .bodies_before::<ServerboundSetCreativeModeSlot, ServerboundChatCommand<'static>>()
        .expect("the client sends the packets");
    assert_eq!(sent, Vec::<Vec<u8>>::new());
    assert_eq!(cursor(app.world()), Some((STONE, 1)));
}
