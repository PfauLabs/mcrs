use alloc::borrow::Cow;
use core::hash::Hash;
use core::hash::Hasher;

use crate::entity_form::EntityForm;
use crate::float_key;

#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Tool {
    pub rules: Cow<'static, [ToolRule]>,
    pub default_mining_speed: f32,
    pub damage_per_block: i32,
    pub can_destroy_blocks_in_creative: bool,
}

impl Tool {
    #[must_use]
    pub fn new(rules: impl Into<Cow<'static, [ToolRule]>>) -> Self {
        Self {
            rules: rules.into(),
            default_mining_speed: 1.0,
            damage_per_block: 1,
            can_destroy_blocks_in_creative: true,
        }
    }
}

impl PartialEq for Tool {
    fn eq(&self, other: &Self) -> bool {
        self.rules == other.rules
            && float_key::of_f32(self.default_mining_speed)
                == float_key::of_f32(other.default_mining_speed)
            && self.damage_per_block == other.damage_per_block
            && self.can_destroy_blocks_in_creative == other.can_destroy_blocks_in_creative
    }
}

impl Eq for Tool {}

impl Hash for Tool {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.rules.hash(state);
        float_key::of_f32(self.default_mining_speed).hash(state);
        self.damage_per_block.hash(state);
        self.can_destroy_blocks_in_creative.hash(state);
    }
}

#[derive(Clone, Debug)]
pub struct ToolRule {
    pub blocks: BlockSet,
    speed: Option<f32>,
    pub correct_for_drops: Option<bool>,
}

impl ToolRule {
    #[must_use]
    pub const fn new(blocks: BlockSet) -> Self {
        Self {
            blocks,
            speed: None,
            correct_for_drops: None,
        }
    }

    #[must_use]
    pub fn with_speed(mut self, speed: f32) -> Option<Self> {
        if speed > 0.0 && speed.is_finite() {
            self.speed = Some(speed);
            Some(self)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn speed(&self) -> Option<f32> {
        self.speed
    }
}

impl PartialEq for ToolRule {
    fn eq(&self, other: &Self) -> bool {
        self.blocks == other.blocks
            && self.speed.map(float_key::of_f32) == other.speed.map(float_key::of_f32)
            && self.correct_for_drops == other.correct_for_drops
    }
}

impl Eq for ToolRule {}

impl Hash for ToolRule {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.blocks.hash(state);
        self.speed.map(float_key::of_f32).hash(state);
        self.correct_for_drops.hash(state);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BlockSet {
    Tag(BlockTagId),
    Blocks(Cow<'static, [BlockId]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockTagId(pub u16);

impl EntityForm for Tool {
    fn borrow_static(&'static self) -> Self {
        Self {
            rules: Cow::Borrowed(&self.rules),
            ..*self
        }
    }
}
