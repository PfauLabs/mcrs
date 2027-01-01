use bevy::prelude::*;
use mcrs_minecraft_client_local_server::test_support::ServerAnswers;
use mcrs_minecraft_client_local_server::test_support::item_kind;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_nbt::Compare;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_snbt::parse_compound;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Stone,
    Dirt,
    EnchantedBook,
}

const ITEMS: [Item; 3] = [Item::Stone, Item::Dirt, Item::EnchantedBook];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stack {
    pub(crate) item: Item,
    pub(crate) count: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub(crate) entry: u16,
    pub(crate) stack: Option<Stack>,
}

pub(crate) const fn held(item: Item, count: u8) -> Option<Stack> {
    Some(Stack { item, count })
}

pub(crate) const fn at(entry: u16, item: Item, count: u8) -> Entry {
    Entry {
        entry,
        stack: held(item, count),
    }
}

pub(crate) const fn empty(entry: u16) -> Entry {
    Entry { entry, stack: None }
}

pub(crate) const fn holding(entry: u16, stack: Option<Stack>) -> Entry {
    Entry { entry, stack }
}

pub(crate) const fn click(kind: ClickKind, button: u8, clicked: Clicked) -> Click {
    Click {
        kind,
        button,
        clicked,
    }
}

pub(crate) const fn on(kind: ClickKind, button: u8, entry: u16) -> Click {
    click(kind, button, Clicked::Entry(entry))
}

pub(crate) const AGREED: ServerAnswers = ServerAnswers {
    slots: 0,
    cursors: 0,
    contents: 0,
    player_slots: 0,
};

pub(crate) fn item_name(item: Item) -> &'static str {
    match item {
        Item::Stone => "minecraft:stone",
        Item::Dirt => "minecraft:dirt",
        Item::EnchantedBook => "minecraft:enchanted_book",
    }
}

pub(crate) fn kind(world: &World, item: Item) -> Kind {
    item_kind(world, item_name(item)).unwrap()
}

pub(crate) fn value(world: &World, stack: Option<Stack>) -> Option<ItemStack> {
    let stack = stack?;
    Some(match stack.item {
        Item::EnchantedBook => stored_book(world, stack.count),
        Item::Stone | Item::Dirt => {
            ItemStack::new(kind(world, stack.item), Count::new(stack.count).unwrap())
        }
    })
}

struct Stored<'a>(ValueRef<'a>);

impl<'a> Typed<'a> for Stored<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::StoredEnchantments.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        Some(Self(value))
    }
}

fn stored_book(world: &World, count: u8) -> ItemStack {
    let names = RegistryNames::new(
        world.resource::<CurrentRegistries>(),
        world.resource::<ItemTable>(),
    );
    let saved = parse_compound(&format!(
        r#"{{id: "minecraft:enchanted_book", count: {count}, components: {{"minecraft:stored_enchantments": {{"minecraft:sharpness": 5}}}}}}"#
    ))
    .unwrap();
    ItemStack::normalize(
        read_saved(&saved, &names).unwrap(),
        world.resource::<ItemTable>(),
    )
}

pub(crate) fn item_of(world: &World, found: Kind) -> Item {
    ITEMS
        .into_iter()
        .find(|item| kind(world, *item) == found)
        .expect("the test gives only stone, dirt and an enchanted book")
}

pub(crate) fn stack_at(world: &World, holder: Entity, index: u16) -> Option<Stack> {
    let stack = world.get::<Slots>(holder)?.get(usize::from(index))?;
    let view = Stacks::view_in(world, stack)?;
    let item = item_of(world, view.kind());
    if item == Item::EnchantedBook {
        let expected = stored_book(world, 1);
        let expected = StackWithTable::new(&expected, world.resource::<ItemTable>());
        let held: Option<Stored<'_>> = Holds::get(&view);
        let kept: Option<Stored<'_>> = Holds::get(&expected);
        assert!(
            held.zip(kept).is_some_and(|(held, kept)| ValueView::same(
                held.0,
                kept.0,
                &mut Compare::default()
            )),
            "the book keeps its stored enchantments"
        );
    }
    Some(Stack {
        item,
        count: world.get::<Count>(stack)?.get(),
    })
}

pub(crate) fn cursor(world: &World, viewer: Entity) -> Option<Stack> {
    let holders = world.get::<PlayerHolders>(viewer)?;
    stack_at(world, holders.cursor, 0)
}
