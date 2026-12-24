use bevy::math::IVec2;
use mcrs_minecraft_gui_atlas::{BLANK, GuiAtlasParts};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};

use mcrs_minecraft_font::Weight;
use mcrs_minecraft_gui_chat::ChatDrawPlugin;
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_fixtures::gui_test_assets::{corpus_font, gui_atlas, stitch_requests_of};
use mcrs_minecraft_gui_hud::{
    AirHudPlugin, BossBarHudPlugin, CrosshairPlugin, ExperienceHudPlugin, GameModeSwitcherPlugin,
    HealthHudPlugin, HotbarPlugin,
};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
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
    let pack = ResourceSet::corpus().unwrap().files();
    let missing = atlas.region("missing");
    for request in stitch_requests().iter() {
        let region = request.region();
        let path = request.texture_path();
        if let StitchRequest::Background { extent, .. } = request {
            assert_eq!(atlas.region(region).size().as_uvec2(), extent, "{region}");
        }
        assert!(pack.image_within(&path, 2048).is_ok(), "{path}");
        assert_ne!(atlas.region(region), missing, "{region}");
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
