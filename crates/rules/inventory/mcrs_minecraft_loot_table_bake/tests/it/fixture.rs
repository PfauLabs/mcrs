use std::num::NonZeroU8;
use std::sync::LazyLock;

use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_datapack::PackFiles;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::{
    ClockView, EnvironmentView, LootContext, LootInputs, LootWorld, NbtNumber, ScoreHolder,
    ScoreView, StorageView, Tool, WeatherView,
};
use mcrs_minecraft_loot_table::{
    BakedLoot, BlockLootCause, KeyedSeed, LootScratch, LootSource, LootTables,
};
use mcrs_minecraft_loot_table_bake::{LootIssue, add_loot_tables, bake_loot_tables};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::EntityView;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::{
    load_registries, test_additions, test_corpus, test_item_table, test_packs, test_registries_with,
};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

static LOOT_REGISTRIES: LazyLock<Registries> =
    LazyLock::new(|| test_registries_with(add_loot_tables));

pub fn loot_registries() -> &'static Registries {
    &LOOT_REGISTRIES
}

pub static LOOT: LazyLock<(BakedLoot, Vec<LootIssue>)> = LazyLock::new(|| {
    bake_loot_tables(blocks(), loot_registries(), &test_item_table())
        .expect("the loot registries are declared")
});

const ORIGIN: DVec3 = DVec3::new(0.5, 64.5, 0.5);

pub fn blocks() -> &'static BlockDefinitions {
    &test_corpus().0.0
}

pub fn state(block: &str, values: &[(&str, &str)]) -> BlockStateId {
    let entry = blocks().block(block).expect("a vanilla block");
    values
        .iter()
        .fold(entry.default_state_id, |state, (name, value)| {
            entry
                .with_text(state, name, value)
                .expect("a property value")
        })
}

pub fn item(name: &str) -> Kind {
    let id = loot_registries()
        .entries::<Item>()
        .and_then(|items| items.by_name(ResourceLocation::read(name).ok()?))
        .expect("a vanilla item");
    Kind(id.number())
}

fn enchantment(name: &str) -> Id<Enchantment> {
    loot_registries()
        .entries::<Enchantment>()
        .and_then(|enchantments| enchantments.by_name(ResourceLocation::read(name).ok()?))
        .expect("a vanilla enchantment")
}

pub fn tool(name: &str, enchantments: &[(&str, u8)]) -> ItemStack {
    let stack = ItemStack::new(item(name), Count::new(1).expect("a count of 1"));
    if enchantments.is_empty() {
        return stack;
    }
    let mut levels: Vec<EnchantmentLevel> = enchantments
        .iter()
        .map(|&(name, level)| EnchantmentLevel {
            enchantment: enchantment(name),
            level: NonZeroU8::new(level).expect("a level above 0"),
        })
        .collect();
    levels.sort_by_key(|level| level.enchantment);
    enchanted(stack, &levels, &NoNames, &test_item_table()).expect("sorted levels in range")
}

pub fn context(state: BlockStateId, tool: Option<&ItemStack>) -> LootContext<'_, ()> {
    let mut context = LootContext::try_new(ContextKeySet::Block).expect("a source key set");
    context.origin = Some(ORIGIN);
    context.block_state = Some(state);
    context.tool = Some(tool.map_or(Tool::Empty, Tool::Stack));
    context.this_entity = Some(());
    context
}

pub fn block_table(loot: &LootTables, state: BlockStateId) -> Id<LootTable> {
    let loot_id = blocks().state(state).loot.expect("a block with a table");
    loot.block_table(loot_id).expect("a loaded table")
}

pub fn keyed(table: Id<LootTable>, tick: u64) -> KeyedSeed {
    KeyedSeed {
        world: 7,
        table,
        tick,
        source: LootSource::Block {
            at: BlockPos::new(0, 64, 0),
            turn: 0,
            cause: BlockLootCause::Break,
        },
    }
}

pub fn stream(loot: &LootTables, table: Id<LootTable>, tick: u64) -> XoroshiroRandom {
    loot.keyed_stream(keyed(table, tick))
        .expect("a baked table")
}

pub fn names(stacks: impl IntoIterator<Item = Option<ItemStack>>) -> Vec<(String, u8)> {
    let items = loot_registries().entries::<Item>().expect("items");
    stacks
        .into_iter()
        .map(|stack| {
            let Some(stack) = stack else {
                return (String::new(), 0);
            };
            let id = Id::<Item>::checked(stack.kind().0, items.names().len()).expect("an item id");
            let name = items.name(id).expect("a named item");
            (name.as_str().to_owned(), stack.count().get())
        })
        .collect()
}

pub struct Around<'a> {
    pub blocks: &'a [(BlockPos, BlockStateId)],
    pub main_hand: Option<&'a ItemStack>,
}

impl LocationView for Around<'_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        self.blocks
            .iter()
            .find(|(at, _)| *at == pos)
            .map(|&(_, state)| state)
    }
}

impl EntityView for Around<'_> {
    type Entity = ();

    fn is_living(&self, (): ()) -> Option<bool> {
        self.main_hand.map(|_| true)
    }

    fn equipment(&self, (): (), slot: EquipmentSlot) -> Option<ItemSubject<'_>> {
        let stack = self.main_hand?;
        Some(match slot {
            EquipmentSlot::MainHand => ItemSubject::from(stack),
            _ => ItemSubject::Empty,
        })
    }
}

impl<E> ScoreView<E> for Around<'_> {
    fn score(&self, _: ScoreHolder<'_, E>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for Around<'_> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for Around<'_> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for Around<'_> {
    fn weather(&self) -> Option<WeatherLevel> {
        None
    }
}

impl ClockView for Around<'_> {
    fn total_ticks(&self, _: Id<WorldClock>) -> Option<i64> {
        None
    }
}

pub fn roll<W: LootWorld<Entity = ()>>(
    loot: &BakedLoot,
    table: Id<LootTable>,
    context: &LootContext<'_, ()>,
    world: &W,
    tick: u64,
) -> (Vec<Option<ItemStack>>, XoroshiroRandom) {
    let mut random = stream(&loot.tables, table, tick);
    let mut stacks = Vec::new();
    loot.tables
        .roll(
            table,
            LootInputs {
                named: &loot.named,
                context,
                world,
            },
            &mut random,
            &mut LootScratch::new(),
            &mut stacks,
        )
        .expect("a valid context");
    (stacks, random)
}

pub fn bake_pack(
    pack: &str,
    fill: impl FnOnce(&mut PackFiles),
) -> (Registries, BakedLoot, Vec<LootIssue>) {
    let mut additions = test_additions();
    add_loot_tables(&mut additions);
    fill(&mut additions.files);
    additions.embedded_packs.push(pack.to_owned());
    let (registries, _) = load_registries(&test_packs(), additions).expect("the pack loads");
    let (loot, issues) = bake_loot_tables(blocks(), &registries, &test_item_table())
        .expect("the loot registries are declared");
    (registries, loot, issues)
}
