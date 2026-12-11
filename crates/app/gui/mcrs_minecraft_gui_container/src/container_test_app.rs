use std::sync::LazyLock;

use bevy::prelude::*;
use mcrs_minecraft_gui_atlas::GuiAtlasParts;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_primitives::gui_test_assets::{self, gui_atlas};

use crate::inventory_clicks::InventoryClicksPlugin;

pub(crate) static ATLAS: LazyLock<GuiAtlasParts> = LazyLock::new(|| gui_atlas(&stitch_requests()));

fn stitch_requests() -> StitchRequests {
    let mut app = App::new();
    app.add_plugins(InventoryClicksPlugin);
    app.world_mut()
        .remove_resource::<StitchRequests>()
        .unwrap_or_default()
}

pub(crate) fn insert_gui_assets(world: &mut World) {
    gui_test_assets::insert_gui_assets(world, &ATLAS);
}
