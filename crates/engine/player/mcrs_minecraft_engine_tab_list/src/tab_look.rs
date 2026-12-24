use bevy_ecs::component::Component;
use bevy_ecs::query::QueryData;
use bevy_ecs::world::{EntityRef, EntityWorldMut};

use crate::tab_components::{TabFooter, TabHeader, TabName, TabOrder, TabPing, TabPrefix};

#[derive(QueryData)]
pub struct TabLookParts {
    pub(crate) prefix: Option<&'static TabPrefix>,
    pub(crate) name: Option<&'static TabName>,
    pub(crate) order: Option<&'static TabOrder>,
    pub(crate) ping: Option<&'static TabPing>,
    pub(crate) header: Option<&'static TabHeader>,
    pub(crate) footer: Option<&'static TabFooter>,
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
