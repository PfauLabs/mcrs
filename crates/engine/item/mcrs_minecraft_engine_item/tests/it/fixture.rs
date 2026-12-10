use std::sync::LazyLock;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::SystemState;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::CustomComponent;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::Lore;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_text::Text;

pub const PLAIN: Kind = Kind(0);
pub const SWORD: Kind = Kind(1);
pub const FOOD: Kind = Kind(2);
pub const LORED: Kind = Kind(3);

const DEFINITIONS: [(&str, &str); 4] = [
    ("minecraft:plain", r#"{"minecraft:max_stack_size": 64}"#),
    (
        "minecraft:sword",
        r#"{"minecraft:max_stack_size": 1, "minecraft:max_damage": 3, "minecraft:damage": 0, "minecraft:rarity": "uncommon", "minecraft:repair_cost": 3, "minecraft:tool": {"rules": []}}"#,
    ),
    (
        "minecraft:food",
        r#"{"minecraft:max_stack_size": 64, "minecraft:food": {"nutrition": 4, "saturation": 0.3}}"#,
    ),
    (
        "minecraft:lored",
        r#"{"minecraft:max_stack_size": 64, "minecraft:lore": ["old"]}"#,
    ),
];

pub static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let sources: Vec<String> = (0u16..)
        .zip(DEFINITIONS)
        .map(|(id, (name, components))| {
            format!(
                r#"{{"minecraft:item": {{"description": {{"identifier": "{name}", "protocol_id": {id}}}, "components": {components}}}}}"#
            )
        })
        .collect();
    let names = report_names().expect("the report names load");
    bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        names,
    )
    .expect("the test items bake")
    .table
});

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Soulbound(pub u64);

impl CustomComponent for Soulbound {
    const KEY: &'static str = "example:soulbound";

    fn encode(&self, bytes: &mut Vec<u8>) {
        bytes.extend(self.0.to_le_bytes());
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        Some(Self(u64::from_le_bytes(bytes.try_into().ok()?)))
    }
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Unregistered(pub u8);

impl CustomComponent for Unregistered {
    const KEY: &'static str = "example:unregistered";

    fn encode(&self, bytes: &mut Vec<u8>) {
        bytes.push(self.0);
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [value] => Some(Self(*value)),
            _ => None,
        }
    }
}

pub fn lore(lines: &[&'static str]) -> Lore {
    Lore::new(
        lines
            .iter()
            .map(|line| Text::text(*line))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

pub fn count(count: u8) -> Count {
    Count::new(count).unwrap()
}

pub fn app() -> App {
    let mut app = App::new();
    app.insert_resource(*TABLE)
        .add_plugins(ItemPlugin::default());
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
