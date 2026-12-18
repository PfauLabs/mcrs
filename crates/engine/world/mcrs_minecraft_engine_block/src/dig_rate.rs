use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block_break::{Miner, rate};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{Elements, EntrySet, Holds, Leaf, Typed, ValueRef, ValueView};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_registries::{CurrentRegistries, Tags};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

const BASE_SUBMERGED_MINING_SPEED: f32 = 0.2;

pub(crate) struct ToolComponent<'a> {
    rules: Option<Elements<'a>>,
    default_mining_speed: f32,
}

impl<'a> Typed<'a> for ToolComponent<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Tool.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let rules = match record.field(0).ok().and_then(|v| ValueView::of(v).ok()) {
            Some(ValueView::Elements(elements)) => Some(elements),
            _ => None,
        };
        let default_mining_speed = match record.field(1).ok().and_then(|v| ValueView::of(v).ok()) {
            Some(ValueView::Leaf(Leaf::Float(speed))) => speed,
            _ => 1.0,
        };
        Some(Self {
            rules,
            default_mining_speed,
        })
    }
}

impl ToolComponent<'_> {
    fn evaluate(&self, block: Id<Block>, tags: Option<&Tags<Block>>) -> (f32, bool) {
        let mut speed = None;
        let mut correct_for_drops = None;
        if let Some(rules) = self.rules {
            for rule in rules.map_while(Result::ok) {
                let Ok(ValueView::Record(record)) = ValueView::of(rule) else {
                    continue;
                };
                let Ok(ValueView::EntrySet(set)) = record.field(0).and_then(ValueView::of) else {
                    continue;
                };
                if !block_in_set(block, set, tags) {
                    continue;
                }
                if speed.is_none()
                    && let Ok(ValueView::Optional(Some(raw))) =
                        record.field(1).and_then(ValueView::of)
                    && let Ok(ValueView::Leaf(Leaf::Float(value))) = ValueView::of(raw)
                {
                    speed = Some(value);
                }
                if correct_for_drops.is_none()
                    && let Ok(ValueView::Optional(Some(raw))) =
                        record.field(2).and_then(ValueView::of)
                    && let Ok(ValueView::Leaf(Leaf::Bool(value))) = ValueView::of(raw)
                {
                    correct_for_drops = Some(value);
                }
            }
        }
        (
            speed.unwrap_or(self.default_mining_speed),
            correct_for_drops.unwrap_or(false),
        )
    }
}

fn block_in_set(block: Id<Block>, set: EntrySet<'_>, tags: Option<&Tags<Block>>) -> bool {
    match set {
        EntrySet::Ids(mut ids) => ids.any(|id| id == Ok(i32::from(block.number()))),
        EntrySet::Tag(number) => tags.is_some_and(|tags| {
            tags.iter()
                .find(|(tag, _)| i32::try_from(tag.index()) == Ok(number))
                .is_some_and(|(tag, _)| tags.contains(tag, block))
        }),
    }
}

pub(crate) fn evaluate_held_tool(
    slots: Option<&Slots>,
    selected: Option<&Selected>,
    stacks: Option<&Stacks<'_, '_>>,
    blocks: &BlockDefinitions,
    state: BlockStateId,
    tags: Option<&Tags<Block>>,
) -> (f32, bool) {
    let Some(stack) = slots
        .zip(selected)
        .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))
    else {
        return (1.0, false);
    };
    let Some(view) = stacks.and_then(|stacks| stacks.view(stack)) else {
        return (1.0, false);
    };
    let Some(tool): Option<ToolComponent<'_>> = Holds::get(&view) else {
        return (1.0, false);
    };
    match blocks.block_index(state) {
        Some(block) => tool.evaluate(block, tags),
        None => (1.0, false),
    }
}

pub(crate) fn held_main_hand_stack(
    slots: Option<&Slots>,
    selected: Option<&Selected>,
    stacks: Option<&mut Stacks<'_, '_>>,
) -> Option<ItemStack> {
    let stack = slots
        .zip(selected)
        .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))?;
    stacks?.to_value(stack)
}

fn attribute_f32(instances: Option<&AttributeInstances>, attr: Attribute, default: f32) -> f32 {
    instances
        .and_then(|instances| instances.value(attr))
        .map_or(default, |value| value as f32)
}

pub(crate) fn block_tags(registries: Option<&CurrentRegistries>) -> Option<Tags<Block>> {
    registries.and_then(|registries| registries.tags::<Block>())
}

pub(crate) fn dig_rate(
    blocks: &BlockDefinitions,
    world: &impl BlockVolume,
    state: BlockStateId,
    eye: DVec3,
    on_ground: ClientOnGround,
    tool_stats: (f32, bool),
    attributes: Option<&AttributeInstances>,
) -> f32 {
    let data = blocks.state(state);
    let (tool_speed, tool_harvests) = tool_stats;
    let can_harvest = !data
        .flags
        .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
        || tool_harvests;
    let in_water = eyes_in_water(blocks, world, eye);
    let mut item_speed = tool_speed;
    if item_speed > 1.0 {
        item_speed += attribute_f32(attributes, Attribute::MiningEfficiency, 0.0);
    }
    item_speed *= attribute_f32(attributes, Attribute::BlockBreakSpeed, 1.0);
    if in_water {
        let submerged = attribute_f32(
            attributes,
            Attribute::SubmergedMiningSpeed,
            BASE_SUBMERGED_MINING_SPEED,
        );
        item_speed *= submerged / BASE_SUBMERGED_MINING_SPEED;
    }
    let miner = Miner {
        item_speed,
        harvests: can_harvest,
        on_ground: on_ground.0,
        eyes_in_water: in_water,
    };
    rate(data.hardness, &miner)
}

pub(crate) fn harvests(
    blocks: &BlockDefinitions,
    state: BlockStateId,
    tool_harvests: bool,
) -> bool {
    !blocks
        .state(state)
        .flags
        .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
        || tool_harvests
}

fn eyes_in_water(blocks: &BlockDefinitions, world: &impl BlockVolume, eye: DVec3) -> bool {
    world.block(BlockPos::from(eye)).is_ok_and(|state| {
        blocks
            .state(state)
            .fluid
            .is_some_and(|fluid| fluid.fluid == Fluid::Water.id())
    })
}
