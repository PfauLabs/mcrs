use mcrs_minecraft_menu_geometry::CreativeGeometry;
use mcrs_minecraft_menu_geometry::CreativeTabKind;

use crate::menu_background::background_request;
use mcrs_minecraft_gui_atlas::StitchRequest;

pub(crate) fn creative_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    CreativeGeometry::sprites()
        .map(StitchRequest::Sprite)
        .chain(CreativeTabKind::backgrounds().filter_map(background_request))
}
