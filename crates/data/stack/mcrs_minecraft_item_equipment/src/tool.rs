use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Elements;
use mcrs_minecraft_item_shape::EntrySet;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_registries::Tags;
use mcrs_minecraft_resource_id::Id;

const RULES: u8 = 0;
const DEFAULT_MINING_SPEED: u8 = 1;
const CAN_DESTROY_BLOCKS_IN_CREATIVE: u8 = 3;

const RULE_BLOCKS: u8 = 0;
const RULE_SPEED: u8 = 1;
const RULE_CORRECT_FOR_DROPS: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Tool<'a> {
    rules: Elements<'a>,
    default_mining_speed: f32,
    can_destroy_blocks_in_creative: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningStats {
    pub speed: f32,
    pub correct_for_drops: bool,
}

impl MiningStats {
    pub const EMPTY_HAND: Self = Self {
        speed: 1.0,
        correct_for_drops: false,
    };
}

struct ToolRule<'a> {
    blocks: EntrySet<'a>,
    speed: Option<f32>,
    correct_for_drops: Option<bool>,
}

struct ToolRules<'a> {
    elements: Elements<'a>,
}

impl<'a> Iterator for ToolRules<'a> {
    type Item = ToolRule<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        for element in &mut self.elements {
            if let Ok(element) = element
                && let Some(rule) = ToolRule::read(element)
            {
                return Some(rule);
            }
        }
        None
    }
}

impl<'a> ToolRule<'a> {
    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let blocks = match ValueView::of(record.field(RULE_BLOCKS).ok()?) {
            Ok(ValueView::EntrySet(set)) => set,
            _ => return None,
        };
        let speed = match ValueView::of(record.field(RULE_SPEED).ok()?) {
            Ok(ValueView::Optional(None)) => None,
            Ok(ValueView::Optional(Some(inner))) => match ValueView::of(inner) {
                Ok(ValueView::Leaf(Leaf::Float(speed))) => Some(speed),
                _ => return None,
            },
            _ => return None,
        };
        let correct_for_drops = match ValueView::of(record.field(RULE_CORRECT_FOR_DROPS).ok()?) {
            Ok(ValueView::Optional(None)) => None,
            Ok(ValueView::Optional(Some(inner))) => match ValueView::of(inner) {
                Ok(ValueView::Leaf(Leaf::Bool(correct))) => Some(correct),
                _ => return None,
            },
            _ => return None,
        };
        Some(Self {
            blocks,
            speed,
            correct_for_drops,
        })
    }
}

fn matches_block<R>(set: EntrySet<'_>, block: Id<R>, tags: Option<&Tags<R>>) -> bool {
    match set {
        EntrySet::Tag(number) => usize::try_from(number)
            .ok()
            .zip(tags)
            .is_some_and(|(number, tags)| tags.contains_at(number, block)),
        EntrySet::Ids(ids) => ids
            .into_iter()
            .any(|id| id.ok().and_then(|id| usize::try_from(id).ok()) == Some(block.index())),
    }
}

impl Tool<'_> {
    #[must_use]
    pub fn mining_stats<R>(self, block: Id<R>, tags: Option<&Tags<R>>) -> MiningStats {
        let mut speed = None;
        let mut correct = None;
        for rule in (ToolRules {
            elements: self.rules,
        }) {
            let needs_rule = (speed.is_none() && rule.speed.is_some())
                || (correct.is_none() && rule.correct_for_drops.is_some());
            if needs_rule && matches_block(rule.blocks, block, tags) {
                if speed.is_none() {
                    speed = rule.speed;
                }
                if correct.is_none() {
                    correct = rule.correct_for_drops;
                }
                if speed.is_some() && correct.is_some() {
                    break;
                }
            }
        }
        MiningStats {
            speed: speed.unwrap_or(self.default_mining_speed),
            correct_for_drops: correct.unwrap_or(false),
        }
    }
}

#[must_use]
pub fn refuses_survival_break(item: Kind) -> bool {
    item.0 == Item::DebugStick.id().number()
}

#[must_use]
pub fn refuses_creative_break(item: Kind, tool: Option<Tool<'_>>) -> bool {
    refuses_survival_break(item) || tool.is_some_and(|tool| !tool.can_destroy_blocks_in_creative)
}

impl<'a> Typed<'a> for Tool<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Tool.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let Ok(ValueView::Elements(rules)) = ValueView::of(record.field(RULES).ok()?) else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Float(default_mining_speed))) =
            ValueView::of(record.field(DEFAULT_MINING_SPEED).ok()?)
        else {
            return None;
        };
        let Ok(ValueView::Leaf(Leaf::Bool(can_destroy_blocks_in_creative))) =
            ValueView::of(record.field(CAN_DESTROY_BLOCKS_IN_CREATIVE).ok()?)
        else {
            return None;
        };
        Some(Self {
            rules,
            default_mining_speed,
            can_destroy_blocks_in_creative,
        })
    }
}
