use bevy_ecs::component::Component;
use bevy_ecs::query::QueryData;
use bevy_ecs::world::{EntityRef, EntityWorldMut};
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::listed_value;
use mcrs_minecraft_text::Text;

use crate::tab_components::{
    TabFooter, TabGameMode, TabHeader, TabName, TabOrder, TabPing, TabPrefix, TabSkin,
};

#[derive(QueryData)]
pub struct TabLookParts {
    prefix: Option<&'static TabPrefix>,
    name: Option<&'static TabName>,
    order: Option<&'static TabOrder>,
    ping: Option<&'static TabPing>,
    skin: Option<&'static TabSkin>,
    game_mode: Option<&'static TabGameMode>,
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
            skin: self.skin.cloned(),
            game_mode: self.game_mode.copied(),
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
    pub skin: Option<TabSkin>,
    pub game_mode: Option<TabGameMode>,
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
            skin: player.get().cloned(),
            game_mode: player.get().copied(),
            header: player.get().cloned(),
            footer: player.get().cloned(),
        }
    }

    pub fn list_tags(&mut self, names: &impl NameLookup) {
        let texts = [
            self.prefix.as_mut().map(|prefix| &mut prefix.0),
            self.name.as_mut().map(|name| &mut name.0),
            self.header.as_mut().map(|header| &mut header.0),
            self.footer.as_mut().map(|footer| &mut footer.0),
        ];
        for text in texts.into_iter().flatten() {
            list_text(text, names);
        }
    }

    pub fn restore(self, player: &mut EntityWorldMut<'_>) {
        set(player, self.prefix);
        set(player, self.name);
        set(player, self.order);
        set(player, self.ping);
        set(player, self.skin);
        set(player, self.game_mode);
        set(player, self.header);
        set(player, self.footer);
    }
}

pub(crate) fn list_text(text: &mut Text, names: &impl NameLookup) {
    if let Some(listed) = listed_value(text, names) {
        *text = listed;
    }
}

fn set<C: Component>(player: &mut EntityWorldMut<'_>, carried: Option<C>) {
    match carried {
        Some(carried) => player.insert(carried),
        None => player.remove::<C>(),
    };
}
