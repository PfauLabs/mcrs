use crate::player_entity_type::PlayerEntityType;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::EnchantmentEffects;
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slot_gate::Gate;
use mcrs_minecraft_engine_slot_gate::GateQuery;
use mcrs_minecraft_engine_slot_gate::SlotAccess;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_menu::worn_slot;
use mcrs_minecraft_inventory_player::ArmourLock;
use mcrs_minecraft_inventory_player::Holder;
use mcrs_minecraft_inventory_player::Offer;
use mcrs_minecraft_inventory_player::PlayerMode;
use mcrs_minecraft_inventory_player::SlotFilter;
use mcrs_minecraft_inventory_player::SlotRule;
use mcrs_minecraft_inventory_transaction::Filter;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::Holds;

pub(crate) fn player_policy(holder: Holder, armour: ArmourGates) -> SlotPolicy {
    (0..holder.slot_count())
        .filter_map(|index| holder.slot(index))
        .map(|rule| slot_access(rule, armour))
        .collect()
}

fn slot_access(rule: SlotRule, armour: ArmourGates) -> SlotAccess {
    let (take, place) = match rule.filter {
        SlotFilter::Any => (Gate::Permits, Gate::Permits),
        SlotFilter::Armour(_) => (armour.take, armour.place),
        SlotFilter::CraftResult => (Gate::Permits, Gate::Refuses),
    };
    SlotAccess {
        limit: rule.limit,
        take,
        place,
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmourGates {
    pub(crate) place: Gate,
    pub(crate) take: Gate,
}

impl ArmourGates {
    pub(crate) const REFUSE: Self = Self {
        place: Gate::Refuses,
        take: Gate::Refuses,
    };
}

pub(crate) fn armour_place(world: &World, query: &GateQuery) -> Filter {
    let Some(rule) = Holder::Inventory.slot(query.slot.index) else {
        return Filter::Refuses;
    };
    let Some(player) = world.get_resource::<PlayerEntityType>() else {
        return Filter::Refuses;
    };
    let view = Stacks::view_in(world, query.stack);
    let equippable: Option<Equippable> = view.as_ref().and_then(Holds::get);
    let wear = equippable
        .filter(|equippable| player.admitted_by(equippable.allowed_entities))
        .and_then(|equippable| worn_slot(equippable.slot));
    rule.filter.place(Offer { wear })
}

pub(crate) fn armour_take(world: &World, query: &GateQuery) -> Filter {
    let Some(rule) = Holder::Inventory.slot(query.slot.index) else {
        return Filter::Refuses;
    };
    let effects = world.get_resource::<Baked<EnchantmentEffects>>();
    let view = Stacks::view_in(world, query.stack);
    let held: Option<Enchantments<'_>> = view.as_ref().and_then(Holds::get);
    let lock = match (effects, held) {
        (Some(effects), Some(enchantments))
            if effects.any_has(
                &enchantments,
                EnchantmentEffectComponentType::PreventArmorChange,
            ) =>
        {
            ArmourLock::Locked
        }
        _ => ArmourLock::Free,
    };
    let mode = match world.get::<PlayerGameMode>(query.actor) {
        Some(PlayerGameMode(GameMode::Creative)) => PlayerMode::Creative,
        _ => PlayerMode::NotCreative,
    };
    rule.filter.take(lock, mode)
}
