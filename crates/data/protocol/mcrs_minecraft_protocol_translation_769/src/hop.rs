use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Hooks, Hop, HoverItem, Hovers, MissingComponent, ObjectContent,
    RecipeRules, RemovalCut, StackRules, TagForm, any_uuid, apply_block_rules, mapped_component,
    no_prelude, plain_patch, slot_display,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

pub static HOP: Hop<()> = Hop {
    protocol: PROTOCOL_1_21_4,
    session: &[],
    hovers: &HOVERS,
    stacks: &RULES,
    down: Hooks {
        phases: &[],
        packets: &[],
    },
    up: Hooks {
        phases: &[],
        packets: &[],
    },
};

static RULES: StackRules = StackRules {
    patch: plain_patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Fail,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules::NATIVE,
    text: |e, field| HOVERS.text(e, field),
};

static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_4),
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
};

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, components| {
        apply_block_rules(components, &BLOCK_RULES);
        0
    })
}
