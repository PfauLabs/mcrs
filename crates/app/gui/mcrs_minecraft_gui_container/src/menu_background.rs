use bevy::math::IVec2;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_menu_geometry::{BackgroundPart, MenuGeometry};
use mcrs_minecraft_menu_key::menu_keys::MenuType;

use mcrs_minecraft_gui_atlas::StitchRequest;

pub(crate) fn container_backgrounds() -> impl Iterator<Item = StitchRequest> {
    MenuType::ALL
        .iter()
        .filter_map(|kind| MenuLayout::of(*kind))
        .chain([MenuLayout::INVENTORY])
        .filter_map(|layout| MenuGeometry::of_layout(&layout))
        .flat_map(|geometry| geometry.background())
        .filter_map(background_request)
}

pub fn background_request(part: BackgroundPart) -> Option<StitchRequest> {
    let extent = IVec2::new(
        part.source.x.saturating_add(part.source.width),
        part.source.y.saturating_add(part.source.height),
    )
    .max(IVec2::ZERO)
    .as_uvec2();
    StitchRequest::background(part.texture, extent)
}
