use mcrs_minecraft_menu_geometry::CreativeGeometry;
use mcrs_minecraft_menu_geometry::CreativeTabKind;

use mcrs_minecraft_gui_atlas::StitchRequest;
use mcrs_minecraft_gui_container::menu_background::background_request;

pub(crate) fn creative_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    CreativeGeometry::sprites()
        .map(StitchRequest::Sprite)
        .chain(CreativeTabKind::backgrounds().filter_map(background_request))
}
