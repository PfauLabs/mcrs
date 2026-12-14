use std::sync::LazyLock;

use bevy::prelude::*;
use mcrs_minecraft_gui_atlas::GuiAtlasParts;
use mcrs_minecraft_gui_primitives::gui_test_assets::{self, atlas_for};

use crate::inventory_clicks::InventoryClicksPlugin;

pub(crate) static ATLAS: LazyLock<GuiAtlasParts> =
    LazyLock::new(|| atlas_for(InventoryClicksPlugin));

pub(crate) fn insert_gui_assets(world: &mut World) {
    gui_test_assets::insert_gui_assets(world, &ATLAS);
}
