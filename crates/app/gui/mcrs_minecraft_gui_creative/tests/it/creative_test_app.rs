use std::sync::LazyLock;

use bevy::prelude::*;
use mcrs_minecraft_gui_atlas::GuiAtlasParts;
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_primitives::gui_test_assets::{self, atlas_for};

pub(crate) static ATLAS: LazyLock<GuiAtlasParts> =
    LazyLock::new(|| atlas_for((InventoryClicksPlugin, CreativeScreenPlugin)));

pub(crate) fn insert_gui_assets(world: &mut World) {
    gui_test_assets::insert_gui_assets(world, &ATLAS);
}
