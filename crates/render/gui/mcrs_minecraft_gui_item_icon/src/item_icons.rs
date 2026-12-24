use bevy::ecs::system::SystemParam;
use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_item_icon::{IconMeshes, IconSources, ItemIcon, Overlays, StackOverlay};
use mcrs_minecraft_item_model::case_links::CaseLinks;
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::dynamic_icon_context::DynamicIconContext;
use crate::slot_icon::SlotIcon;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::SceneIcon;

#[derive(SystemParam)]
pub struct ItemIcons<'w> {
    models: Option<Res<'w, ItemModels>>,
    table: Option<Res<'w, ItemTable>>,
    registries: Option<Res<'w, CurrentRegistries>>,
    links: Option<Res<'w, CaseLinks>>,
    meshes: Option<Res<'w, IconMeshes>>,
    dynamic: Option<Res<'w, DynamicIconContext>>,
}

impl ItemIcons<'_> {
    pub fn draw_stack(
        &self,
        layer: &mut GuiLayer,
        origin: IVec2,
        stack: &ItemStack,
        overlays: Overlays,
    ) {
        self.draw_stack_seeded(layer, origin, stack, overlays, 0);
    }

    pub fn draw_stack_seeded(
        &self,
        layer: &mut GuiLayer,
        origin: IVec2,
        stack: &ItemStack,
        overlays: Overlays,
        seed: i32,
    ) {
        let (Some(models), Some(table)) = (self.models.as_deref(), self.table.as_deref()) else {
            return;
        };
        let view = StackWithTable::new(stack, table);
        let sources = IconSources {
            models,
            registries: self.registries.as_deref().map(|registries| &**registries),
            links: self.links.as_deref(),
        };
        let SlotIcon { icon, overlay } = match self.dynamic.as_deref() {
            Some(dynamic) => {
                let context = dynamic.context(seed);
                SlotIcon::of_context(view, &sources, &context)
            }
            None => SlotIcon::of(view, &sources),
        };
        Self::draw_icon(layer, origin, icon, overlay, overlays);
    }

    pub fn draw_icon(
        layer: &mut GuiLayer,
        origin: IVec2,
        icon: ItemIcon,
        overlay: StackOverlay,
        overlays: Overlays,
    ) {
        layer.push_icon(
            origin,
            SceneIcon {
                icon,
                overlay,
                overlays,
            },
        );
    }

    pub fn meshes(&self) -> Option<&IconMeshes> {
        self.meshes.as_deref()
    }

    pub fn changed() -> impl SystemCondition<()> {
        resource_exists_and_changed::<ItemTable>
            .or_else(resource_exists_and_changed::<CurrentRegistries>)
            .or_else(resource_exists_and_changed::<ItemModels>)
            .or_else(resource_exists_and_changed::<IconMeshes>)
    }
}
