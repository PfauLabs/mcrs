use bevy::math::IVec2;
use mcrs_minecraft_gui_atlas::{BLANK, GUI_TEXTURES, GuiAtlasParts};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};

use mcrs_minecraft_font::Weight;
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_hud::{AirHudPlugin, ExperienceHudPlugin, HealthHudPlugin};
use mcrs_minecraft_gui_primitives::gui_test_assets::{corpus_font, gui_atlas, stitch_requests_of};
use std::sync::LazyLock;

static ATLAS: LazyLock<GuiAtlasParts> = LazyLock::new(|| gui_atlas(&stitch_requests()));

fn stitch_requests() -> StitchRequests {
    stitch_requests_of((
        InventoryClicksPlugin,
        CreativeScreenPlugin,
        ExperienceHudPlugin,
        HealthHudPlugin,
        AirHudPlugin,
    ))
}

#[test]
fn the_gui_atlas_holds_every_region_and_the_digit_widths() {
    let GuiAtlasParts {
        layout: atlas,
        atlas: image,
        glint,
    } = &*ATLAS;
    for name in GUI_TEXTURES
        .iter()
        .filter(|n| **n != "misc/enchanted_glint_item")
    {
        assert!(atlas.find_region(name).is_some(), "{name}");
    }
    for request in stitch_requests().iter() {
        let region = request.region();
        assert!(atlas.find_region(region).is_some(), "{region}");
        if let StitchRequest::Background { extent, .. } = request {
            assert_eq!(atlas.region(region).size().as_uvec2(), extent, "{region}");
        }
    }
    assert_eq!(
        atlas.region("container/generic_54").size(),
        IVec2::new(176, 222)
    );
    assert_eq!(
        atlas
            .region("container/creative_inventory/tab_items")
            .size(),
        IVec2::new(195, 136)
    );
    assert_eq!(atlas.region("hud/hotbar").size(), IVec2::new(182, 22));
    assert_eq!(
        atlas.region("container/inventory").size(),
        IVec2::new(176, 166)
    );
    assert_eq!(
        atlas.region("container/gamemode_switcher").size(),
        IVec2::new(125, 75)
    );
    assert_eq!(
        atlas.region("gamemode_switcher/slot").size(),
        IVec2::new(26, 26)
    );
    assert_eq!(corpus_font().advance('7', Weight::Regular), 6.0);
    assert_eq!(glint.width(), 128);
    assert!(image.height() <= 2048);
    let blank = atlas.region(BLANK);
    let start = (blank.min.y as usize * image.width() as usize + blank.min.x as usize) * 4;
    let pixels = image.data.as_deref().unwrap();
    assert_eq!(&pixels[start..start + 4], &[255, 255, 255, 255]);
}
