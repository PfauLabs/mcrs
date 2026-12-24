use bevy::prelude::Component;
use mcrs_minecraft_item_icon::{IconSources, ItemIcon, StackOverlay, resolve};
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

const GUI: ItemModelContext<'static> = ItemModelContext::new(DisplayContext::Gui);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotIcon {
    pub icon: ItemIcon,
    pub overlay: StackOverlay,
}

impl SlotIcon {
    #[must_use]
    pub fn of(view: StackWithTable<'_, ItemTable>, sources: &IconSources<'_>) -> Self {
        Self::of_context(view, sources, &GUI)
    }

    #[must_use]
    pub fn of_context(
        view: StackWithTable<'_, ItemTable>,
        sources: &IconSources<'_>,
        context: &ItemModelContext<'_>,
    ) -> Self {
        Self {
            icon: resolve(view, sources, context),
            overlay: StackOverlay::of(view),
        }
    }
}
