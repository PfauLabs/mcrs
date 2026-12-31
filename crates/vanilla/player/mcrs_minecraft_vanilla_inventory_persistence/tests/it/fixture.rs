use mcrs_minecraft_nbt::{CompoundRef, TagRef};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::num::NonZeroU8;
use std::sync::LazyLock;

use bevy_app::App;
use bevy_app::Last;
use bevy_app::Update;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::{Command, RunSystemOnce};
use bevy_ecs::world::Mut;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER;
use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_engine_dimension::{
    Dimension, DimensionPlugins, RunningDimension, RunningDimensions,
};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::{EntityTeleportRequest, TeleportSync};
use mcrs_minecraft_engine_session::{DimPlayerIndex, Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{
    CaptureCause, InboundPlayerDespawn, PersistedRegistry, PersistedSnapshot, PlayerFlying,
    PlayerOpLevel,
};
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_motion_state::{OnGround, Transform};
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_vanilla_inventory::VanillaInventoryPlugin;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;

pub const STONE: Kind = Kind(1);
pub const DIRT: Kind = Kind(2);

pub(crate) static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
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
    let mut app = gameplay_app();
    add_persistence(&mut app);
    app
}

pub fn add_persistence(app: &mut App) {
    app.add_plugins(InventoryPersistencePlugin);
    let plugins = app
        .world_mut()
        .remove_resource::<DimensionPlugins>()
        .unwrap();
    plugins.build(&OVERWORLD.into(), app.main_mut());
    let mut running = RunningDimensions::default();
    running.insert(RunningDimension {
        label: Entity::PLACEHOLDER,
        key: THE_NETHER.to_buf(),
        dimension_type: Id::checked(0, 1).expect("an id"),
        has_weather: false,
        holds_world_spawn: false,
    });
    app.insert_resource(running);
    app.world_mut().spawn((Dimension, OVERWORLD.to_buf()));
}

pub fn gameplay_app() -> App {
    let mut app = App::new();
    app.insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(*TABLE)
        .add_plugins((ItemPlugin, VanillaInventoryPlugin));
    app
}

pub fn saved(name: &str, count: i32) -> NbtCompound {
    let mut saved = NbtCompound::new();
    saved.insert("id", NbtTag::from(format!("minecraft:{name}")));
    saved.insert("count", NbtTag::Int(count));
    saved
}

pub fn stack(kind: Kind, count: u8) -> ItemStack {
    ItemStack::new(kind, Count::new(count).expect("a count above 0"))
}

pub fn slotted(slot: i8, name: &str, count: i32) -> NbtCompound {
    let mut saved = NbtCompound::new();
    saved.insert("Slot", NbtTag::Byte(slot));
    saved.insert("id", NbtTag::from(format!("minecraft:{name}")));
    saved.insert("count", NbtTag::Int(count));
    saved
}

pub fn by_key<'a>(saved: impl Into<CompoundRef<'a>>) -> BTreeMap<Cow<'a, str>, TagRef<'a>> {
    saved
        .into()
        .iter()
        .map(|(key, value)| (key.as_str(), value))
        .collect()
}

pub fn restore(world: &mut World, snapshot: &PersistedSnapshot) -> Entity {
    let player = world.spawn(Player).id();
    apply(world, player, snapshot);
    player
}

pub fn apply(world: &mut World, player: Entity, snapshot: &PersistedSnapshot) {
    world
        .resource_scope(|world, registry: Mut<PersistedRegistry>| {
            registry.apply(world, player, snapshot)
        })
        .expect("the snapshot applies");
}

pub fn capture(world: &World, player: Entity, cause: CaptureCause) -> PersistedSnapshot {
    world
        .resource::<PersistedRegistry>()
        .capture(world, player, cause)
        .expect("the player captures")
}

pub fn depart(world: &mut World, player: Entity, cause: CaptureCause) {
    let session = PlayerSession(1);
    world.init_resource::<DimPlayerIndex>();
    world.entity_mut(player).insert((
        Owner(session),
        EntityUuid(Uuid::nil()),
        Transform::IDENTITY,
        PlayerGameMode::default(),
        PlayerFlying(false),
        PlayerOpLevel(0),
        TeleportSync::default(),
        OnGround(true),
    ));
    match cause {
        CaptureCause::Leave => {
            world.write_message(InboundPlayerDespawn { session });
            world.run_schedule(Update);
        }
        CaptureCause::DimensionChange => {
            EntityTeleportRequest {
                dimension: Some(THE_NETHER.to_buf()),
                ..EntityTeleportRequest::to(player, Transform::IDENTITY)
            }
            .apply(world)
            .expect("the teleport is accepted");
            world.run_schedule(Last);
        }
        _ => {}
    }
}

pub fn capture_file(world: &World, player: Entity, cause: CaptureCause) -> PersistedSnapshot {
    world
        .resource::<PersistedRegistry>()
        .capture_file(world, player, cause)
        .expect("the player captures")
}

pub fn holders(world: &World, player: Entity) -> PlayerHolders {
    *world
        .get::<PlayerHolders>(player)
        .expect("a restored player has holders")
}

pub fn put(world: &mut World, holder: Entity, index: u16, kind: Kind, count: u8) {
    let count = Count::new(count).expect("a count above 0");
    world
        .commands()
        .spawn_stack(ItemStack::new(kind, count))
        .put_at(holder, index);
    world.flush();
}

pub fn stacks(world: &World, holder: Entity) -> Vec<(usize, Kind, u8)> {
    let slots = world.get::<Slots>(holder).expect("a holder has slots");
    slots
        .iter()
        .enumerate()
        .filter_map(|(index, stack)| {
            let stack = world.entity(stack?);
            let kind = *stack.get::<Kind>().expect("a stack has a kind");
            let count = stack.get::<Count>().expect("a stack has a count").get();
            Some((index, kind, count))
        })
        .collect()
}

pub fn named_stone() -> ItemStack {
    let saved = parse_compound(
        r#"{id:"minecraft:stone",count:3,components:{"minecraft:custom_name":"Rock"}}"#,
    )
    .expect("the test input is valid SNBT");
    let names = report_names().expect("the report names load");
    let template = read_saved(&saved, names).expect("the named stone reads");
    ItemStack::normalize(template, &*TABLE)
}

pub fn patched_stone() -> ItemStack {
    let levels = [EnchantmentLevel {
        enchantment: Id::checked(0, 1).expect("an id"),
        level: NonZeroU8::new(2).expect("a level above 0"),
    }];
    enchanted(named_stone(), &levels, &NoNames, &*TABLE).expect("sorted levels in range")
}

pub fn slot_stack(world: &mut World, holder: Entity, index: usize) -> Option<ItemStack> {
    let slots = world.get::<Slots>(holder).expect("a holder has slots");
    let stack = slots.iter().nth(index).flatten()?;
    world
        .run_system_once(move |mut stacks: Stacks| stacks.to_value(stack))
        .expect("the stack reads")
}

pub fn dropped(world: &mut World) -> Vec<(Kind, u8, i16)> {
    let mut dropped: Vec<(Kind, u8, i16)> = world
        .query_filtered::<(&Kind, &Count, &ItemEntity), With<Dropped>>()
        .iter(world)
        .map(|(kind, count, item)| (*kind, count.get(), item.pickup_delay))
        .collect();
    dropped.sort_unstable_by_key(|(kind, count, _)| (*kind, *count));
    dropped
}
