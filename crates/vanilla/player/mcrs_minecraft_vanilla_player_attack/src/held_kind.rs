use bevy_ecs::{
    change_detection::DetectChangesMut,
    component::Component,
    entity::Entity,
    query::{Changed, Or, QueryData},
    system::{Populated, Res},
};
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_item_equipment::PiercingWeapon;
use mcrs_minecraft_item_key::{item_keys::Item, item_tag_keys::SWORDS};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

#[derive(QueryData)]
pub(crate) struct HeldStack {
    slots: Option<&'static Slots>,
    selected: Option<&'static Selected>,
}

impl HeldStackItem<'_, '_> {
    pub(crate) fn stack(&self) -> Option<Entity> {
        let slot = self.selected.map_or(0, |selected| selected.0);
        self.slots?.get(usize::from(slot))
    }

    pub(crate) fn kind(&self, stacks: Option<&Stacks>) -> Option<Kind> {
        stacks?.kind(self.stack()?)
    }

    pub(crate) fn is_piercing(&self, stacks: Option<&Stacks>) -> bool {
        let piercing: Option<PiercingWeapon> = stacks
            .zip(self.stack())
            .and_then(|(stacks, stack)| stacks.view(stack)?.get());
        piercing.is_some()
    }
}

pub(crate) fn is_sword(registries: Option<&CurrentRegistries>, kind: Option<Kind>) -> bool {
    let (Some(registries), Some(kind)) = (registries, kind) else {
        return false;
    };
    registries
        .entries::<Item>()
        .and_then(|items| Id::<Item>::checked(kind.0, items.len()))
        .is_some_and(|item| registries.is_tagged(item, SWORDS))
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LastHeldKind(Option<Kind>);

pub(crate) fn reset_on_held_change(
    mut players: Populated<
        (HeldStack, &mut LastHeldKind, &mut AttackCounter),
        Or<(Changed<Slots>, Changed<Selected>)>,
    >,
    stacks: Option<Stacks>,
    clock: Res<BirthClock>,
) {
    let next_tick = clock.0.saturating_add(1);
    for (held, mut last, mut counter) in &mut players {
        if last.set_if_neq(LastHeldKind(held.kind(stacks.as_ref()))) {
            counter.set_if_neq(AttackCounter {
                reset_at: next_tick,
            });
        }
    }
}
