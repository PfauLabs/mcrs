use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_block_break::{Miner, rate};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_equipment::{
    MiningStats, Tool, refuses_creative_break, refuses_survival_break,
};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_registries::Tags;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockStateId;

pub(crate) struct Digger<'a, 'w, 's> {
    pub(crate) blocks: &'a BlockDefinitions,
    pub(crate) tags: Option<&'a Tags<Block>>,
    pub(crate) stacks: Option<&'a Stacks<'w, 's>>,
    pub(crate) main_hand: Option<Entity>,
    pub(crate) attributes: Option<&'a Attributes>,
    pub(crate) eye: DVec3,
    pub(crate) body_width: f32,
    pub(crate) on_ground: ClientOnGround,
}

pub(crate) fn main_hand_entity(
    slots: Option<&Slots>,
    selected: Option<&Selected>,
) -> Option<Entity> {
    slots?.get(usize::from(selected.map_or(0, |slot| slot.0)))
}

impl Digger<'_, '_, '_> {
    pub(crate) fn rate(&self, world: &impl BlockVolume, state: BlockStateId) -> f32 {
        let stats = self.mining_stats(state);
        let miner = Miner {
            item_speed: stats.speed,
            harvests: self.harvests_with(stats, state),
            on_ground: self.on_ground.0,
            eyes_in_water: eyes_in_water(self.blocks, self.eye, self.body_width, |pos| {
                world.block(pos).ok()
            }),
            ..Miner::with_attributes(self.attributes.map(Attributes::instances))
        };
        rate(self.blocks.state(state).hardness, &miner)
    }

    pub(crate) fn harvests(&self, state: BlockStateId) -> bool {
        self.harvests_with(self.mining_stats(state), state)
    }

    pub(crate) fn refuses_break(&self, mode: GameMode) -> bool {
        let Some(view) = self.held() else {
            return false;
        };
        if mode == GameMode::Creative {
            refuses_creative_break(view.kind(), view.get())
        } else {
            refuses_survival_break(view.kind())
        }
    }

    pub(crate) fn tool(&self) -> Option<ItemStack> {
        self.stacks?.to_value(self.main_hand?)
    }

    fn held(&self) -> Option<StackWithTable<'_, ItemTable>> {
        self.stacks?.view(self.main_hand?)
    }

    fn harvests_with(&self, stats: MiningStats, state: BlockStateId) -> bool {
        stats.correct_for_drops
            || !self
                .blocks
                .state(state)
                .flags
                .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
    }

    fn mining_stats(&self, state: BlockStateId) -> MiningStats {
        let held = self.held().zip(self.blocks.block_index(state));
        let Some((view, block)) = held else {
            return MiningStats::EMPTY_HAND;
        };
        let tool: Option<Tool<'_>> = view.get();
        tool.map_or(MiningStats::EMPTY_HAND, |tool| {
            tool.mining_stats(block, self.tags)
        })
    }
}
