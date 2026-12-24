use bevy_ecs::component::Component;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{Holds, Leaf, Typed, ValueRef, ValueView};
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

const COOLDOWN_GROUP: u8 = 1;

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemCooldowns(Vec<Cooldown>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cooldown {
    group: Group,
    end: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Group {
    Item(Kind),
    Named(ResourceLocationBuf),
}

impl Group {
    fn holds(&self, kind: Kind, named: Option<ResourceLocation<'_>>) -> bool {
        match (self, named) {
            (Self::Item(item), None) => *item == kind,
            (Self::Named(group), Some(named)) => *group == named,
            (Self::Item(_), Some(_)) | (Self::Named(_), None) => false,
        }
    }
}

impl ItemCooldowns {
    #[must_use]
    pub(crate) fn is_active(&self, stack: &StackWithTable<'_, ItemTable>, now: u64) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let (kind, named) = (stack.kind(), named_group(stack));
        self.0
            .iter()
            .any(|cooldown| cooldown.end > now && cooldown.group.holds(kind, named))
    }

    pub fn start(&mut self, stack: &StackWithTable<'_, ItemTable>, now: u64, ticks: u32) {
        let (kind, named) = (stack.kind(), named_group(stack));
        self.0
            .retain(|cooldown| cooldown.end > now && !cooldown.group.holds(kind, named));
        self.0.push(Cooldown {
            group: named.map_or(Group::Item(kind), |named| Group::Named(named.into())),
            end: now.saturating_add(u64::from(ticks)),
        });
    }
}

fn named_group<'a>(stack: &'a StackWithTable<'_, ItemTable>) -> Option<ResourceLocation<'a>> {
    let cooldown: UseCooldown<'a> = stack.get()?;
    cooldown.group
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
