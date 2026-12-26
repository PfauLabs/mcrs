use std::sync::LazyLock;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::SystemState;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_resource::ResourceLocation;

pub const PLAIN: Kind = Kind(0);
pub const SWORD: Kind = Kind(1);
pub const FOOD: Kind = Kind(2);
pub const LORED: Kind = Kind(3);

const DEFINITIONS: [(&str, &str); 4] = [
    ("minecraft:plain", r#"{"minecraft:max_stack_size": 64}"#),
    (
        "minecraft:sword",
        r#"{"minecraft:max_stack_size": 1, "minecraft:max_damage": 3, "minecraft:damage": 0, "minecraft:repair_cost": 3, "minecraft:tool": {"rules": []}}"#,
    ),
    (
        "minecraft:food",
        r#"{"minecraft:max_stack_size": 64, "minecraft:food": {"nutrition": 4, "saturation": 0.3}}"#,
    ),
    (
        "minecraft:lored",
        r#"{"minecraft:max_stack_size": 64, "minecraft:repair_cost": 1}"#,
    ),
];

struct ComponentNames;

impl NameLookup for ComponentNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        if table != NameTable::DataComponentType {
            return None;
        }
        let index = DataComponentType::ENTRIES
            .iter()
            .position(|known| *known == name)?;
        u16::try_from(index).ok()
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        if table != NameTable::DataComponentType {
            return None;
        }
        DataComponentType::ENTRIES.get(usize::from(id)).copied()
    }

    fn tag_id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn tag_name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

pub static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let sources: Vec<String> = (0u16..)
        .zip(DEFINITIONS)
        .map(|(id, (name, components))| {
            format!(
                r#"{{"format_version": "1.21.130", "minecraft:item": {{"description": {{"identifier": "{name}", "protocol_id": {id}}}, "components": {components}}}}}"#
            )
        })
        .collect();
    bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        &ComponentNames,
    )
    .expect("the test items bake")
    .table
});

pub fn repair_cost() -> ComponentType {
    ComponentType(DataComponentType::RepairCost.id().number())
}

pub fn with_repair_cost(stack: ItemStack, cost: u8) -> ItemStack {
    let entry = PatchEntry::Value(UndecodedWireValue::new(repair_cost(), vec![cost]));
    ItemStack::normalize(stack.into_template().with_entry(entry), &*TABLE)
}

pub fn without_repair_cost(stack: ItemStack) -> ItemStack {
    let entry = PatchEntry::Removal(repair_cost());
    ItemStack::normalize(stack.into_template().with_entry(entry), &*TABLE)
}

pub fn count(count: u8) -> Count {
    Count::new(count).unwrap()
}

pub fn app() -> App {
    let mut app = App::new();
    app.insert_resource(*TABLE).add_plugins(ItemPlugin);
    app
}

pub fn spawn(world: &mut World, value: ItemStack) -> Entity {
    let stack = world.commands().spawn_stack(value).id();
    world.flush();
    stack
}

pub fn value(world: &mut World, stack: Entity) -> Option<ItemStack> {
    SystemState::<Stacks>::new(world)
        .get_mut(world)
        .unwrap()
        .to_value(stack)
}
