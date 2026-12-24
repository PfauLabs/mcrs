use bevy_ecs::component::Component;
use bevy_ecs::query::QueryData;
use bevy_ecs::world::{EntityRef, EntityWorldMut};

use crate::tab_components::{TabFooter, TabHeader, TabName, TabOrder, TabPing, TabPrefix};

#[derive(QueryData)]
pub struct TabLookParts {
    prefix: Option<&'static TabPrefix>,
    name: Option<&'static TabName>,
    order: Option<&'static TabOrder>,
    ping: Option<&'static TabPing>,
    header: Option<&'static TabHeader>,
    footer: Option<&'static TabFooter>,
}

impl TabLookPartsItem<'_, '_> {
    #[must_use]
    pub fn look(&self) -> TabLook {
        TabLook {
            prefix: self.prefix.cloned(),
            name: self.name.cloned(),
            order: self.order.copied(),
            ping: self.ping.copied(),
            header: self.header.cloned(),
            footer: self.footer.cloned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabLook {
    pub prefix: Option<TabPrefix>,
    pub name: Option<TabName>,
    pub order: Option<TabOrder>,
    pub ping: Option<TabPing>,
    pub header: Option<TabHeader>,
    pub footer: Option<TabFooter>,
}

impl TabLook {
    #[must_use]
    pub fn of(player: EntityRef<'_>) -> Self {
        Self {
            prefix: player.get().cloned(),
            name: player.get().cloned(),
            order: player.get().copied(),
            ping: player.get().copied(),
            header: player.get().cloned(),
            footer: player.get().cloned(),
        }
    }

    pub fn restore(self, player: &mut EntityWorldMut<'_>) {
        set(player, self.prefix);
        set(player, self.name);
        set(player, self.order);
        set(player, self.ping);
        set(player, self.header);
        set(player, self.footer);
    }
}

fn set<C: Component>(player: &mut EntityWorldMut<'_>, carried: Option<C>) {
    match carried {
        Some(carried) => player.insert(carried),
        None => player.remove::<C>(),
    };
}
