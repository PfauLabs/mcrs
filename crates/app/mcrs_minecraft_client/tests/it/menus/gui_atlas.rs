use bevy::math::IVec2;
use mcrs_minecraft_gui_atlas::{BLANK, GuiAtlasParts, StitchRequests};

use mcrs_minecraft_font::Weight;
use mcrs_minecraft_gui_chat::ChatDrawPlugin;
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_fixtures::gui_test_assets::{corpus_font, gui_atlas, stitch_requests_of};
use mcrs_minecraft_gui_hud::{
    AirHudPlugin, BossBarHudPlugin, CrosshairPlugin, ExperienceHudPlugin, GameModeSwitcherPlugin,
    HealthHudPlugin, HotbarPlugin,
};
use std::sync::LazyLock;

static ATLAS: LazyLock<GuiAtlasParts> = LazyLock::new(|| gui_atlas(&stitch_requests()));

fn stitch_requests() -> StitchRequests {
    stitch_requests_of((
        InventoryClicksPlugin,
        CreativeScreenPlugin,
        ExperienceHudPlugin,
        HealthHudPlugin,
        AirHudPlugin,
        BossBarHudPlugin,
        HotbarPlugin,
        CrosshairPlugin,
        GameModeSwitcherPlugin,
        ChatDrawPlugin,
    ))
}

#[test]
fn the_gui_atlas_holds_every_region_and_the_digit_widths() {
    let GuiAtlasParts {
        layout: atlas,
        atlas: image,
        glint,
    } = &*ATLAS;
    let missing = atlas.region("missing");
    for request in stitch_requests().iter() {
        let region = request.region();
        assert_ne!(atlas.region(region), missing, "{region}");
    }
    assert_eq!(
        atlas.region("textures/gui/container/generic_54.png").size(),
        IVec2::new(256, 256)
    );
    assert_eq!(
        atlas
            .region("textures/gui/container/creative_inventory/tab_items.png")
            .size(),
        IVec2::new(256, 256)
    );
    assert_eq!(atlas.region("hud/hotbar").size(), IVec2::new(182, 22));
    assert_eq!(
        atlas.region("textures/gui/container/inventory.png").size(),
        IVec2::new(256, 256)
    );
    assert_eq!(
        atlas
            .region("textures/gui/container/gamemode_switcher.png")
            .size(),
        IVec2::new(128, 128)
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
