use bevy::math::{IRect, IVec2, Rect, Vec2};

use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_menu_geometry::BackgroundPart;

pub fn draw_background(
    region: IRect,
    top_left: IVec2,
    part: BackgroundPart,
    out: &mut impl QuadSink,
) {
    let BackgroundPart {
        source,
        destination,
        sheet,
        ..
    } = part;
    let sheet = IVec2::new(sheet.width, sheet.height).as_vec2();
    let origin = region.min.as_vec2();
    let size = region.size().as_vec2();
    let texel = |at: Vec2| origin + at / sheet * size;
    let from = IVec2::new(source.x, source.y);
    let extent = IVec2::new(source.width, source.height);
    let at = top_left + destination.ivec2();
    out.push(GuiQuad::Texels {
        rect: IRect::from_corners(at, at + extent),
        texels: Rect::from_corners(
            texel(from.as_vec2()),
            texel(from.saturating_add(extent).as_vec2()),
        ),
        color: WHITE,
    });
}
