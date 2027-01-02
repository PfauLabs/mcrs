use std::path::Path;
use std::time::{Duration, Instant};

use crate::support::test_item_table;
use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_bridge::Departing;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, WorldSave};
use mcrs_minecraft_engine_inventory_menu::{HolderMenus, MenuButtons, MenuCommandsExt, MenuParts};
use mcrs_minecraft_engine_item::{Dropped, ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{
    InboundPlayerDespawn, OutboundPlayerLeft, OutboundPlayerReleased, PersistedRegistry,
    PersistedSnapshot,
};
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_entity::{ItemEntity, Start};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundContainerClick, ServerboundContainerClose, ServerboundPlayerAction,
    ServerboundSetCarriedItem, ServerboundSetCreativeModeSlot,
};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{PlayerDat, player_dat_path, read_player_dat};
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_minecraft_wire::{Decode, Encode, VarInt};
use mcrs_voxel::BlockPos;

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, Arrival, PlayServer, label_of};

const FEET: DVec3 = DVec3::new(8.5, 64.0, 8.5);
const OVERWORLD: (&str, &str) = ("minecraft:overworld", "minecraft:overworld");
const THE_END: (&str, &str) = ("minecraft:the_end", "minecraft:the_end");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    slot: u16,
    item: Item,
    count: u8,
}

const fn at(slot: u16, item: Item, count: u8) -> Placed {
    Placed { slot, item, count }
}

#[derive(Clone, Copy, Debug)]
enum Sent {
    Click {
        slot: i16,
        button: u8,
        input: ClickKind,
    },
    Close,
    Hand(PlayerAction),
    Select(u16),
    Creative {
        slot: i16,
        item: Item,
        count: u8,
    },
}

const fn pick_up(slot: i16, button: u8) -> Sent {
    Sent::Click {
        slot,
        button,
        input: ClickKind::PickUp,
    }
}

fn start(dimensions: &[(&str, &str)]) -> PlayServer {
    start_with(inventory_app(), dimensions)
}

fn inventory_app() -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
        InventoryPersistencePlugin,
    ));
    app
}

fn start_with(app: App, dimensions: &[(&str, &str)]) -> PlayServer {
    let server = PlayServer::start_in(app, dimensions, &[], 0);
    queue_stone_column(&server, 0, 0);
    server
}

fn file(inventory: &[Placed]) -> PlayerDat {
    let entries = inventory.iter().map(|placed| {
        let mut stack = Compound::new();
        stack.insert("id", placed.item.as_static_str().to_owned());
        stack.insert("count", i32::from(placed.count));
        stack.insert("Slot", i8::try_from(placed.slot).unwrap());
        Tag::Compound(stack)
    });
    let mut dat = PlayerDat::default();
    dat.root.insert("Inventory", Tag::List(entries.collect()));
    dat
}

fn join(server: &mut PlayServer, uuid: Uuid, dat: &PlayerDat) -> Entity {
    join_reading(server, uuid, dat, |_, _| ()).0
}

fn join_reading<R: Send + 'static>(
    server: &mut PlayServer,
    uuid: Uuid,
    dat: &PlayerDat,
    job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
) -> (Entity, R) {
    let registry = server.app.world().resource::<PersistedRegistry>();
    let file = PersistedSnapshot::from_dat(dat.clone(), registry, Path::new("player.dat")).unwrap();
    let arrival = Arrival {
        uuid,
        name: "holder",
        position: FEET,
        view_distance: 2,
    };
    let anchor = host_app::admit_with_file(&mut server.app, server.dim, &arrival, &file);
    server.ticks(anchor, 3);
    server.load(anchor);
    let (_, answer) = server.ticks_to_player(anchor, 1, job);
    (anchor, answer)
}

fn launch_stone(
    server: &PlayServer,
    count: u8,
    source: BlockPos,
    position: DVec3,
    values: ItemEntity,
) {
    server.at_tick_start(move |world| {
        world.commands().spawn_stack(stone(count)).launch(Launch {
            source: BirthSource::Block(source),
            form: Form::Fixed(Start {
                position,
                velocity: DVec3::ZERO,
            }),
            values,
        });
    });
}

fn send(server: &mut PlayServer, anchor: Entity, sent: Sent) {
    match sent {
        Sent::Click {
            slot,
            button,
            input,
        } => server.queue(
            anchor,
            &ServerboundContainerClick {
                container_id: VarInt(0),
                state_seqno: VarInt(0),
                click: Click {
                    kind: input,
                    button,
                    clicked: Clicked::from(slot),
                },
                changed_slots: Vec::new().into(),
                carried_item: None,
            },
        ),
        Sent::Close => server.queue(
            anchor,
            &ServerboundContainerClose {
                container_id: VarInt(0),
            },
        ),
        Sent::Hand(action) => server.queue(
            anchor,
            &ServerboundPlayerAction {
                action,
                pos: BlockPos::new(0, 0, 0),
                direction: Direction::Down,
                sequence: VarInt(0),
            },
        ),
        Sent::Select(slot) => server.queue(anchor, &ServerboundSetCarriedItem { slot }),
        Sent::Creative { slot, item, count } => {
            let mut bytes = Vec::new();
            for part in [i32::from(count), i32::from(item.id().number()), 0, 0] {
                VarInt(part).encode(&mut bytes).unwrap();
            }
            let item = WireStackWithLength::decode(&mut bytes.as_slice()).unwrap();
            server.queue(anchor, &ServerboundSetCreativeModeSlot { slot, item });
        }
    }
}

fn stacks(world: &World, holder: Entity) -> Vec<Placed> {
    let slots = world.get::<Slots>(holder).expect("a holder has slots");
    slots
        .iter()
        .zip(0..)
        .filter_map(|(stack, slot)| {
            let stack = world.entity(stack?);
            let kind = stack.get::<Kind>().expect("a stack has a kind");
            let count = stack.get::<Count>().expect("a stack has a count").get();
            Some(at(slot, Item::from_protocol_id(kind.0).unwrap(), count))
        })
        .collect()
}

fn cursor(world: &World, player: Entity) -> Vec<Placed> {
    let holders = world
        .get::<PlayerHolders>(player)
        .expect("a player has holders");
    stacks(world, holders.cursor)
}

fn dropped(world: &mut World) -> Vec<Placed> {
    let mut dropped: Vec<Placed> = world
        .query_filtered::<(&Kind, &Count), With<Dropped>>()
        .iter(world)
        .map(|(kind, count)| at(0, Item::from_protocol_id(kind.0).unwrap(), count.get()))
        .collect();
    dropped.sort_unstable_by_key(|placed| (placed.item, placed.count));
    dropped
}

struct Case {
    name: &'static str,
    file: &'static [Placed],
    sent: &'static [Sent],
    inventory: &'static [Placed],
    cursor: &'static [Placed],
    dropped: &'static [Placed],
}

#[test]
fn each_inventory_packet_reaches_the_inventory_through_the_server() {
    use Item::Stone;
    const CASES: [Case; 4] = [
        Case {
            name: "split",
            file: &[at(0, Stone, 5)],
            sent: &[pick_up(36, 1)],
            inventory: &[at(0, Stone, 2)],
            cursor: &[at(0, Stone, 3)],
            dropped: &[],
        },
        Case {
            name: "close",
            file: &[at(0, Stone, 5), at(2, Stone, 5)],
            sent: &[pick_up(38, 0), Sent::Close],
            inventory: &[at(0, Stone, 10)],
            cursor: &[],
            dropped: &[],
        },
        Case {
            name: "drop key",
            file: &[at(0, Stone, 5)],
            sent: &[Sent::Hand(PlayerAction::DropItem)],
            inventory: &[at(0, Stone, 4)],
            cursor: &[],
            dropped: &[at(0, Stone, 1)],
        },
        Case {
            name: "hand swap",
            file: &[at(0, Stone, 5)],
            sent: &[Sent::Hand(PlayerAction::SwapItemWithOffhand)],
            inventory: &[at(40, Stone, 5)],
            cursor: &[],
            dropped: &[],
        },
    ];
    for case in CASES {
        let mut server = start(&[OVERWORLD]);
        let anchor = join(&mut server, Uuid::new_v4(), &file(case.file));
        for &sent in case.sent {
            send(&mut server, anchor, sent);
        }
        let (_, (inventory, held, thrown)) = server.ticks_to_player(anchor, 2, |world, player| {
            (stacks(world, player), cursor(world, player), dropped(world))
        });
        assert_eq!(inventory, case.inventory, "{}", case.name);
        assert_eq!(held, case.cursor, "{}", case.name);
        assert_eq!(thrown, case.dropped, "{}", case.name);
    }
}

#[test]
fn inv_sel_002_a_pickup_in_the_tick_of_a_selection_fills_the_new_selected_slot() {
    let mut server = start(&[OVERWORLD]);
    let anchor = join(
        &mut server,
        Uuid::new_v4(),
        &file(&[at(0, Item::Stone, 10), at(4, Item::Stone, 10)]),
    );
    send(&mut server, anchor, Sent::Select(4));
    launch_stone(
        &server,
        3,
        BlockPos::new(8, 64, 8),
        FEET,
        ItemEntity::default(),
    );
    let moved = FEET + DVec3::new(3.0, 0.0, 0.0);
    let (_, (inventory, selected)) = server.ticks_to_player(anchor, 1, move |world, player| {
        let read = (
            stacks(world, player),
            world.get::<Selected>(player).copied(),
        );
        world.get_mut::<Transform>(player).unwrap().translation = moved;
        read
    });
    assert_eq!(inventory, [at(0, Item::Stone, 10), at(4, Item::Stone, 13)]);
    assert_eq!(selected, Some(Selected(4)));

    server.ticks(anchor, 2);
    launch_stone(
        &server,
        2,
        BlockPos::new(11, 64, 8),
        moved,
        ItemEntity::with_pickup_delay(10),
    );
    let (_, inventory) = server.ticks_to_player(anchor, 12, |world, player| stacks(world, player));
    assert_eq!(inventory, [at(0, Item::Stone, 10), at(4, Item::Stone, 15)]);
}

#[test]
fn inv_sav_003_a_rejoin_holds_the_inventory_of_the_leave() {
    let mut server = start(&[OVERWORLD]);
    let uuid = Uuid::new_v4();
    let anchor = join(
        &mut server,
        uuid,
        &file(&[at(0, Item::Stone, 5), at(20, Item::Dirt, 7)]),
    );
    send(&mut server, anchor, Sent::Select(4));
    send(
        &mut server,
        anchor,
        Sent::Click {
            slot: 20,
            button: 4,
            input: ClickKind::Swap,
        },
    );
    server.ticks(anchor, 2);

    let save_dir = std::env::temp_dir().join(format!("mcrs-inventory-rejoin-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save_dir).unwrap();
    let save = WorldSave(save_dir.clone());
    server.at_tick_start(move |world| world.insert_resource(save));
    let session = server.session_of(anchor).unwrap();
    let dim = server.dim;
    server.submit_to(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
    let deadline = Instant::now() + Duration::from_secs(30);
    let dat = loop {
        server.ticks_all(1);
        if let Some(dat) = read_player_dat(&save_dir, uuid).unwrap() {
            break dat;
        }
        assert!(
            Instant::now() < deadline,
            "the leave never wrote the player file"
        );
    };
    let _ = std::fs::remove_dir_all(save_dir);

    let (_, (inventory, selected)) = join_reading(&mut server, uuid, &dat, |world, player| {
        (
            stacks(world, player),
            world.get::<Selected>(player).copied(),
        )
    });
    assert_eq!(inventory, [at(0, Item::Stone, 5), at(4, Item::Dirt, 7)]);
    assert_eq!(selected, Some(Selected(4)));
}

#[derive(Debug, PartialEq)]
struct SavedLeave {
    files: Vec<Vec<u8>>,
    left: Vec<usize>,
    released: Vec<usize>,
    dropped: Vec<Placed>,
    chest: Vec<Placed>,
    chest_viewers: usize,
}

fn stone(count: u8) -> ItemStack {
    ItemStack::new(
        Kind(Item::Stone.id().number()),
        Count::new(count).expect("a count above 0"),
    )
}

fn open_chest(world: &mut World, player: Entity, chest: Entity) {
    let parts = MenuParts::new([chest, player]).expect("two parts");
    world.commands().entity(player).open_menu(
        MenuLayout::of(MenuType::Generic9x3).expect("a generic menu"),
        parts,
        MenuButtons::default(),
    );
    world.flush();
}

struct LeavingPlayer {
    uuid: Uuid,
    inventory: Vec<Placed>,
    crafting: Option<u8>,
}

fn leave_in_batches(leavers: &[LeavingPlayer], batch: usize) -> SavedLeave {
    let mut server = start(&[OVERWORLD]);
    let chest = server.at_tick_start(|world| {
        let chest = world.spawn(Slots::new(27)).id();
        world.commands().spawn_stack(stone(9)).put_at(chest, 3);
        chest
    });
    let stays = join(&mut server, Uuid::from_u128(u128::MAX), &file(&[]));
    let chest = chest.take().expect("the dimension ran its tick");
    server.on_player(stays, move |world, stays| open_chest(world, stays, chest));
    let sessions: Vec<PlayerSession> = leavers
        .iter()
        .map(
            |LeavingPlayer {
                 uuid,
                 inventory,
                 crafting,
             }| {
                let anchor = join(&mut server, *uuid, &file(inventory));
                send(&mut server, anchor, pick_up(36, 0));
                let crafting = *crafting;
                let (_, held) = server.ticks_to_player(anchor, 2, move |world, player| {
                    let held = cursor(world, player);
                    open_chest(world, player, chest);
                    if let Some(count) = crafting {
                        let grid = world.get::<PlayerHolders>(player).unwrap().craft_grid;
                        (world.commands().spawn_stack(stone(count))).put_at(grid, 1);
                        world.flush();
                    }
                    held
                });
                assert_eq!(held, inventory[..1]);
                server.session_of(anchor).unwrap()
            },
        )
        .collect();

    let save_dir = std::env::temp_dir().join(format!("mcrs-mass-leave-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save_dir).unwrap();
    let save = WorldSave(save_dir.clone());
    let answer = server.at_tick_start(move |world| {
        world.insert_resource(save);
        for batch in sessions.chunks(batch) {
            world.write_message_batch(
                batch
                    .iter()
                    .map(|&session| InboundPlayerDespawn { session }),
            );
            world.run_schedule(Update);
        }
        world.insert_resource(SaveRequest::All);
        world.run_schedule(FixedUpdate);

        let place = |session| sessions.iter().position(|&known| known == session).unwrap();
        let left: Vec<usize> = world
            .resource_mut::<Messages<OutboundPlayerLeft>>()
            .drain()
            .map(|left| place(left.session))
            .collect();
        let mut released: Vec<usize> = world
            .resource_mut::<Messages<OutboundPlayerReleased>>()
            .drain()
            .map(|released| place(released.session))
            .collect();
        released.sort_unstable();
        (
            left,
            released,
            dropped(world),
            stacks(world, chest),
            world.resource::<HolderMenus>().menus_of(chest).len(),
        )
    });
    server.ticks_all(1);
    let (left, released, thrown, in_chest, chest_viewers) =
        answer.take().expect("the dimension ran its tick");
    let files = leavers
        .iter()
        .map(|leaver| std::fs::read(player_dat_path(&save_dir, leaver.uuid)).unwrap())
        .collect();
    for leaver in leavers {
        let saved = read_player_dat(&save_dir, leaver.uuid).unwrap().unwrap();
        assert_eq!(
            saved.get("Inventory"),
            file(&leaver.inventory).get("Inventory")
        );
    }
    let _ = std::fs::remove_dir_all(save_dir);
    SavedLeave {
        files,
        left,
        released,
        dropped: thrown,
        chest: in_chest,
        chest_viewers,
    }
}

#[test]
fn inv_cls_003_players_that_leave_in_one_tick_save_the_files_of_single_leaves() {
    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(4).build());
    let leavers: Vec<LeavingPlayer> = (1..=6)
        .map(|count| {
            let is_full = count % 3 == 0;
            LeavingPlayer {
                uuid: Uuid::from_u128(count.into()),
                inventory: if is_full {
                    (0..36).map(|slot| at(slot, Item::Dirt, 64)).collect()
                } else {
                    vec![at(0, Item::Stone, count), at(20, Item::Dirt, 7 + count)]
                },
                crafting: is_full.then_some(count),
            }
        })
        .collect();

    let together = leave_in_batches(&leavers, leavers.len());

    assert_eq!(together.left, [0, 1, 2, 3, 4, 5]);
    assert_eq!(together.released, [0, 1, 2, 3, 4, 5]);
    assert_eq!(
        together.dropped,
        [at(0, Item::Stone, 3), at(0, Item::Stone, 6)]
    );
    assert_eq!(together.chest, [at(3, Item::Stone, 9)]);
    assert_eq!(together.chest_viewers, 1);
    assert_eq!(together, leave_in_batches(&leavers, 1));
}

fn travel_to_the_end(server: &mut PlayServer, anchor: Entity) {
    let session = server.session_of(anchor).expect("the anchor has a session");
    server.at_tick_start(move |world| {
        let player = host_app::player_of(world, session).expect("the player is in the dimension");
        let transform = *world.get::<Transform>(player).unwrap();
        host_app::travel(world, player, THE_END.0, transform);
    });
    server.ticks_all(1);
}

#[test]
fn inv_cls_003_a_dimension_change_throws_the_cursor_that_finds_no_room() {
    let mut server = start(&[OVERWORLD, THE_END]);
    let full: Vec<Placed> = (0..36).map(|slot| at(slot, Item::Dirt, 64)).collect();
    let mut dat = file(&full);
    dat.root.insert("playerGameType", 1);
    let anchor = join(&mut server, Uuid::new_v4(), &dat);
    send(&mut server, anchor, pick_up(36, 0));
    send(
        &mut server,
        anchor,
        Sent::Creative {
            slot: 36,
            item: Item::Stone,
            count: 10,
        },
    );
    let (_, held) = server.ticks_to_player(anchor, 2, |world, player| cursor(world, player));
    assert_eq!(held, [at(0, Item::Dirt, 64)]);
    travel_to_the_end(&mut server, anchor);
    let (_, thrown) = server.ticks_all_to(1, dropped);
    server.ticks_all(1);

    let end = label_of(&server.app, THE_END.0);
    let (_, (held, inventory)) = server.ticks_to_player_in(end, anchor, 1, |world, arrived| {
        (cursor(world, arrived), stacks(world, arrived))
    });
    assert_eq!(held, []);
    let mut crossed = full;
    crossed[0] = at(0, Item::Stone, 10);
    assert_eq!(inventory, crossed);
    assert_eq!(thrown, [at(0, Item::Dirt, 64)]);
}

#[test]
fn pld_dth_006_a_dead_player_picks_up_no_item_entity() {
    let mut server = start(&[OVERWORLD]);
    let mut dat = file(&[]);
    dat.root.insert("Health", 0.0_f32);
    let anchor = join(&mut server, Uuid::new_v4(), &dat);
    launch_stone(
        &server,
        3,
        BlockPos::new(8, 64, 8),
        FEET,
        ItemEntity::default(),
    );
    let (_, (inventory, lying)) = server.ticks_to_player(anchor, 3, |world, player| {
        let lying: Vec<u8> = world
            .query_filtered::<&Count, With<ItemEntity>>()
            .iter(world)
            .map(|count| count.get())
            .collect();
        (stacks(world, player), lying)
    });
    assert_eq!(inventory, []);
    assert_eq!(lying, [3]);
}

#[derive(Clone, Copy, Debug)]
enum AtClose {
    Inside,
    Arriving,
}

#[test]
fn inv_cls_003_a_dimension_that_closes_saves_the_cursor_of_its_players() {
    for at_close in [AtClose::Inside, AtClose::Arriving] {
        let uuid = Uuid::new_v4();
        let save_dir = std::env::temp_dir().join(format!("mcrs-inventory-close-{uuid}"));
        std::fs::create_dir_all(&save_dir).unwrap();
        let closing = match at_close {
            AtClose::Inside => OVERWORLD.0,
            AtClose::Arriving => THE_END.0,
        };
        let mut app = inventory_app();
        let save = WorldSave(save_dir.clone());
        app.add_dimension_plugin_to(
            closing
                .parse::<ResourceKeyBuf<Dimension>>()
                .expect("a valid dimension id"),
            move |app: &mut App| {
                app.insert_resource(save.clone());
            },
        );
        let mut server = start_with(app, &[OVERWORLD, THE_END]);
        let anchor = join(&mut server, uuid, &file(&[at(0, Item::Stone, 5)]));
        send(&mut server, anchor, pick_up(36, 0));
        let (_, held) = server.ticks_to_player(anchor, 2, |world, player| cursor(world, player));
        if let AtClose::Arriving = at_close {
            travel_to_the_end(&mut server, anchor);
        }
        server.connect(anchor);
        assert_eq!(held, [at(0, Item::Stone, 5)]);

        let closing = label_of(&server.app, closing);
        server.app.world_mut().despawn(closing);

        server.ticks_all(1);
        let mut departing = server.app.world_mut().query::<&Departing>();
        assert_eq!(
            departing.iter(server.app.world()).count(),
            1,
            "{at_close:?}: the player is not kept until its file is written"
        );
        server.ticks_all(2);
        assert_eq!(
            departing.iter(server.app.world()).count(),
            0,
            "{at_close:?}"
        );
        let saved = read_player_dat(&save_dir, uuid).unwrap();
        let _ = std::fs::remove_dir_all(save_dir);
        let saved = saved.unwrap_or_else(|| panic!("{at_close:?}: no player file"));
        assert_eq!(
            saved.get("Inventory"),
            file(&[at(0, Item::Stone, 5)]).get("Inventory"),
            "{at_close:?}"
        );
    }
}
