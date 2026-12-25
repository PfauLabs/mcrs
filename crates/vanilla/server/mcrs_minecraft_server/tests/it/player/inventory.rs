use std::path::Path;
use std::time::{Duration, Instant};

use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Query};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_bridge::Departing;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimDespawnQueue, WorldSave};
use mcrs_minecraft_engine_entity::{ChangeDimensionRequest, DimensionChangeCause, Transform};
use mcrs_minecraft_engine_inventory_menu::{HolderMenus, MenuButtons, MenuCommandsExt, MenuParts};
use mcrs_minecraft_engine_item::{Dropped, ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{
    InboundPlayerDespawn, OutboundPlayerLeft, OutboundPlayerReleased, PersistedRegistry,
    PersistedSnapshot,
};
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_attribute::Instance;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_entity::{ItemEntity, Start};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_player_holders::EnchantmentEffectsPlugin;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundContainerClick, ServerboundContainerClose, ServerboundPlayerAction,
    ServerboundSetCarriedItem, ServerboundSetCreativeModeSlot,
};
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_save::{PlayerDat, player_dat_path, read_player_dat};
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_vanilla_enchantment::EnchantmentPlugin;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_voxel::BlockPos;

use crate::command::commands::load_stone_column;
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

#[derive(Component)]
struct EmptiesHandLate;

#[derive(Clone)]
struct EmptiesHandLatePlugin;

impl Plugin for EmptiesHandLatePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, empty_hand_late.in_set(TickSet::Output));
    }
}

fn empty_hand_late(players: Query<&Slots, With<EmptiesHandLate>>, mut commands: Commands) {
    for stack in players.iter().filter_map(|slots| slots.get(0)) {
        commands.entity(stack).despawn();
    }
}

fn start(dimensions: &[(&str, &str)]) -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
        InventoryPersistencePlugin,
        EnchantmentPlugin,
        EnchantmentEffectsPlugin,
    ));
    app.add_dimension_plugin(EmptiesHandLatePlugin);
    let mut server = PlayServer::start_in(app, dimensions, &[], 0);
    load_stone_column(&mut server);
    server
}

fn file(inventory: &[Placed]) -> PlayerDat {
    let entries = inventory.iter().map(|placed| {
        let mut stack = NbtCompound::new();
        stack.put_string("id", placed.item.as_static_str().to_owned());
        stack.put_int("count", i32::from(placed.count));
        stack.put_byte("Slot", i8::try_from(placed.slot).unwrap());
        NbtTag::Compound(stack)
    });
    let mut dat = PlayerDat::default();
    dat.root.put_list("Inventory", entries.collect());
    dat
}

fn join(server: &mut PlayServer, uuid: Uuid, dat: &PlayerDat) -> Entity {
    let registry = server.app.world().resource::<PersistedRegistry>();
    let file = PersistedSnapshot::from_dat(dat, registry, Path::new("player.dat")).unwrap();
    let arrival = Arrival {
        uuid,
        name: "holder",
        position: FEET,
        view_distance: 2,
    };
    let anchor = host_app::admit_with_file(&mut server.app, server.dim, &arrival, &file);
    server.ticks(anchor, 3);
    server.load(anchor);
    server.ticks(anchor, 1);
    anchor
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
        server.ticks(anchor, 2);

        let player = server.player(anchor);
        let world = server.world();
        assert_eq!(stacks(world, player), case.inventory, "{}", case.name);
        assert_eq!(cursor(world, player), case.cursor, "{}", case.name);
        assert_eq!(dropped(world), case.dropped, "{}", case.name);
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
    let world = server.world();
    world
        .commands()
        .spawn_stack(ItemStack::new(
            Kind(Item::Stone.id().number()),
            Count::new(3).unwrap(),
        ))
        .launch(Launch {
            source: BirthSource::Block(BlockPos::new(8, 64, 8)),
            form: Form::Fixed(Start {
                position: FEET,
                velocity: DVec3::ZERO,
            }),
            values: ItemEntity::default(),
        });
    world.flush();
    server.ticks(anchor, 1);

    let player = server.player(anchor);
    let world = server.world();
    assert_eq!(
        stacks(world, player),
        [at(0, Item::Stone, 10), at(4, Item::Stone, 13)]
    );
    assert_eq!(world.get::<Selected>(player), Some(&Selected(4)));

    let moved = FEET + DVec3::new(3.0, 0.0, 0.0);
    world.get_mut::<Transform>(player).unwrap().translation = moved;
    server.ticks(anchor, 2);
    let world = server.world();
    world
        .commands()
        .spawn_stack(ItemStack::new(
            Kind(Item::Stone.id().number()),
            Count::new(2).unwrap(),
        ))
        .launch(Launch {
            source: BirthSource::Block(BlockPos::new(11, 64, 8)),
            form: Form::Fixed(Start {
                position: moved,
                velocity: DVec3::ZERO,
            }),
            values: ItemEntity::with_pickup_delay(10),
        });
    world.flush();
    server.ticks(anchor, 12);

    let world = server.world();
    assert_eq!(
        stacks(world, player),
        [at(0, Item::Stone, 10), at(4, Item::Stone, 15)]
    );
}

fn leave(server: &mut PlayServer, anchor: Entity, uuid: Uuid) -> PlayerDat {
    let save_dir = std::env::temp_dir().join(format!("mcrs-inventory-rejoin-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save_dir).unwrap();
    server.world().insert_resource(WorldSave(save_dir.clone()));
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
    dat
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

    let dat = leave(&mut server, anchor, uuid);

    let anchor = join(&mut server, uuid, &dat);
    let player = server.player(anchor);
    let world = server.world();
    assert_eq!(
        stacks(world, player),
        [at(0, Item::Stone, 5), at(4, Item::Dirt, 7)]
    );
    assert_eq!(world.get::<Selected>(player), Some(&Selected(4)));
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
    let world = server.world();
    let chest = world.spawn(Slots::new(27)).id();
    world.commands().spawn_stack(stone(9)).put_at(chest, 3);
    world.flush();
    let stays = join(&mut server, Uuid::from_u128(u128::MAX), &file(&[]));
    let stays = server.player(stays);
    open_chest(server.world(), stays, chest);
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
                server.ticks(anchor, 2);
                let player = server.player(anchor);
                let world = server.world();
                assert_eq!(cursor(world, player), inventory[..1]);
                open_chest(world, player, chest);
                if let Some(count) = *crafting {
                    let grid = world.get::<PlayerHolders>(player).unwrap().craft_grid;
                    (world.commands().spawn_stack(stone(count))).put_at(grid, 1);
                    world.flush();
                }
                server.session_of(anchor).unwrap()
            },
        )
        .collect();

    let save_dir = std::env::temp_dir().join(format!("mcrs-mass-leave-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&save_dir).unwrap();
    let world = server.world();
    world.insert_resource(WorldSave(save_dir.clone()));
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
    let left = world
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
    let world = server.world();
    SavedLeave {
        files,
        left,
        released,
        dropped: dropped(world),
        chest: stacks(world, chest),
        chest_viewers: world.resource::<HolderMenus>().menus_of(chest).len(),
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

#[test]
fn inv_cls_003_a_dimension_change_throws_the_cursor_that_finds_no_room() {
    let mut server = start(&[OVERWORLD, THE_END]);
    let full: Vec<Placed> = (0..36).map(|slot| at(slot, Item::Dirt, 64)).collect();
    let mut dat = file(&full);
    dat.root.put_int("playerGameType", 1);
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
    server.ticks(anchor, 2);

    let overworld = server.dim;
    let end = label_of(&server.app, THE_END.0);
    let player = server.player(anchor);
    let world = server.world();
    assert_eq!(cursor(world, player), [at(0, Item::Dirt, 64)]);
    let transform = *world.get::<Transform>(player).unwrap();
    world
        .resource_mut::<Messages<ChangeDimensionRequest>>()
        .write(ChangeDimensionRequest {
            player,
            to: THE_END.0.parse().unwrap(),
            transform,
            cause: DimensionChangeCause::Travel,
        });
    server.ticks_all(3);

    let arrived = server
        .player_in(end, anchor)
        .expect("the player is in the End");
    let world = server.world_in(end);
    assert_eq!(cursor(world, arrived), []);
    let mut crossed = full;
    crossed[0] = at(0, Item::Stone, 10);
    assert_eq!(stacks(world, arrived), crossed);
    assert_eq!(dropped(server.world_in(overworld)), [at(0, Item::Dirt, 64)]);
}

#[test]
fn pld_dth_006_a_dead_player_picks_up_no_item_entity() {
    let mut server = start(&[OVERWORLD]);
    let mut dat = file(&[]);
    dat.root.put_float("Health", 0.0);
    let anchor = join(&mut server, Uuid::new_v4(), &dat);
    let world = server.world();
    world
        .commands()
        .spawn_stack(ItemStack::new(
            Kind(Item::Stone.id().number()),
            Count::new(3).unwrap(),
        ))
        .launch(Launch {
            source: BirthSource::Block(BlockPos::new(8, 64, 8)),
            form: Form::Fixed(Start {
                position: FEET,
                velocity: DVec3::ZERO,
            }),
            values: ItemEntity::default(),
        });
    world.flush();
    server.ticks(anchor, 3);

    let player = server.player(anchor);
    let world = server.world();
    assert_eq!(stacks(world, player), []);
    let lying: Vec<u8> = world
        .query_filtered::<&Count, With<ItemEntity>>()
        .iter(world)
        .map(|count| count.get())
        .collect();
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
        let mut server = start(&[OVERWORLD, THE_END]);
        let uuid = Uuid::new_v4();
        let anchor = join(&mut server, uuid, &file(&[at(0, Item::Stone, 5)]));
        send(&mut server, anchor, pick_up(36, 0));
        server.ticks(anchor, 2);
        server.connect(anchor);
        let player = server.player(anchor);
        let world = server.world();
        assert_eq!(cursor(world, player), [at(0, Item::Stone, 5)]);

        let closing = match at_close {
            AtClose::Inside => server.dim,
            AtClose::Arriving => {
                let transform = *world.get::<Transform>(player).unwrap();
                world
                    .resource_mut::<Messages<ChangeDimensionRequest>>()
                    .write(ChangeDimensionRequest {
                        player,
                        to: THE_END.0.parse().unwrap(),
                        transform,
                        cause: DimensionChangeCause::Travel,
                    });
                label_of(&server.app, THE_END.0)
            }
        };
        let save_dir = std::env::temp_dir().join(format!("mcrs-inventory-close-{uuid}"));
        std::fs::create_dir_all(&save_dir).unwrap();
        server
            .world_in(closing)
            .insert_resource(WorldSave(save_dir.clone()));
        server
            .app
            .world_mut()
            .resource_mut::<DimDespawnQueue>()
            .0
            .push(closing);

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

fn efficiency(world: &World, player: Entity) -> (f64, usize) {
    let instances = world.get::<Attributes>(player).unwrap().instances();
    let modifiers = (instances.set().instances())
        .filter(|instance| instance.attribute() == Attribute::MiningEfficiency)
        .flat_map(Instance::modifiers)
        .count();
    (
        instances.value(Attribute::MiningEfficiency).unwrap(),
        modifiers,
    )
}

#[test]
fn the_held_enchantment_gives_its_modifier_once_and_no_save_holds_it() {
    let mut levels = NbtCompound::new();
    levels.put_int("minecraft:efficiency", 5);
    let mut components = NbtCompound::new();
    components.put("minecraft:enchantments", levels);
    let mut pickaxe = NbtCompound::new();
    pickaxe.put_string("id", Item::DiamondPickaxe.as_static_str().to_owned());
    pickaxe.put_int("count", 1);
    pickaxe.put_byte("Slot", 0);
    pickaxe.put("components", components);
    let mut dat = PlayerDat::default();
    dat.root
        .put_list("Inventory", vec![NbtTag::Compound(pickaxe)]);

    let mut server = start(&[OVERWORLD, THE_END]);
    let uuid = Uuid::new_v4();
    let anchor = join(&mut server, uuid, &dat);
    let player = server.player(anchor);
    assert_eq!(efficiency(server.world(), player), (26.0, 1));

    send(&mut server, anchor, Sent::Select(1));
    server.ticks(anchor, 1);
    assert_eq!(efficiency(server.world(), player), (0.0, 0));
    send(&mut server, anchor, Sent::Select(0));
    server.ticks(anchor, 1);

    let dat = leave(&mut server, anchor, uuid);
    assert!(
        dat.root
            .get_list("attributes")
            .is_none_or(<[NbtTag]>::is_empty)
    );

    let anchor = join(&mut server, uuid, &dat);
    let player = server.player(anchor);
    assert_eq!(efficiency(server.world(), player), (26.0, 1));

    server.world().entity_mut(player).insert(EmptiesHandLate);
    let end = label_of(&server.app, THE_END.0);
    let transform = *server.world().get::<Transform>(player).unwrap();
    server
        .world()
        .resource_mut::<Messages<ChangeDimensionRequest>>()
        .write(ChangeDimensionRequest {
            player,
            to: THE_END.0.parse().unwrap(),
            transform,
            cause: DimensionChangeCause::Travel,
        });
    server.ticks_all(3);
    let arrived = server
        .player_in(end, anchor)
        .expect("the player is in the End");
    assert_eq!(efficiency(server.world_in(end), arrived), (0.0, 0));
}
