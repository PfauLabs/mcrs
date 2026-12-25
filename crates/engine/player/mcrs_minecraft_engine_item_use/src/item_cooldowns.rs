use alloc::vec::Vec;

use bevy_ecs::component::Component;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::{Holds, Leaf, Typed, ValueRef, ValueView};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

const COOLDOWN_GROUP: u8 = 1;

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemCooldowns(Vec<Cooldown>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cooldown {
    group: ResourceLocationBuf,
    end: u64,
}

impl ItemCooldowns {
    #[must_use]
    pub fn is_active(&self, stack: &StackWithTable<'_, ItemTable>, now: u64) -> bool {
        if self.0.is_empty() {
            return false;
        }
        group(stack).is_some_and(|group| {
            self.0
                .iter()
                .any(|cooldown| cooldown.end > now && cooldown.group == group)
        })
    }

    pub fn start(&mut self, stack: &StackWithTable<'_, ItemTable>, now: u64, ticks: u32) {
        let Some(group) = group(stack) else {
            return;
        };
        self.0
            .retain(|cooldown| cooldown.end > now && cooldown.group != group);
        if ticks > 0 {
            self.0.push(Cooldown {
                group: group.into(),
                end: now.saturating_add(u64::from(ticks)),
            });
        }
    }
}

fn group<'a>(stack: &'a StackWithTable<'_, ItemTable>) -> Option<ResourceLocation<'a>> {
    let cooldown: Option<UseCooldown<'a>> = stack.get();
    let named = cooldown.and_then(|cooldown| cooldown.group);
    named.or_else(|| Some(Item::from_protocol_id(stack.kind().0)?.location()))
}

struct UseCooldown<'a> {
    group: Option<ResourceLocation<'a>>,
}

impl<'a> Typed<'a> for UseCooldown<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::UseCooldown.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let group = match ValueView::of(record.field(COOLDOWN_GROUP).ok()?).ok()? {
            ValueView::Optional(None) => None,
            ValueView::Optional(Some(name)) => match ValueView::of(name) {
                Ok(ValueView::Leaf(Leaf::Name(name))) => Some(ResourceLocation::read(name).ok()?),
                _ => return None,
            },
            _ => return None,
        };
        Some(Self { group })
    }
}
