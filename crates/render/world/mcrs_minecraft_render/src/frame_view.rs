use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::view::ExtractedView;
use bevy::shape::ViewFrustum;

use crate::frame::CameraOrigin;

pub const SIDE_PLANES: usize = 5;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct FrameView {
    pub clip_from_relative: Mat4,
    pub frustum: [Vec4; SIDE_PLANES],
    pub camera_section: IVec3,
    pub camera_offset: Vec3,
    pub viewport: Vec2,
    pub focal_y: f32,
}

impl FrameView {
    #[must_use]
    pub fn new(
        clip_from_view: Mat4,
        view_from_relative: Mat4,
        origin: CameraOrigin,
        viewport: Vec2,
    ) -> Self {
        let clip_from_relative = clip_from_view * view_from_relative;
        let [side_planes @ .., _far] =
            ViewFrustum::from_clip_from_world(&clip_from_relative).half_spaces;
        Self {
            clip_from_relative,
            frustum: side_planes.map(|plane| plane.normal_d()),
            camera_section: origin.section,
            camera_offset: origin.offset,
            viewport,
            focal_y: clip_from_view.y_axis.y,
        }
    }
}

pub(super) fn write_frame_view(
    mut commands: Commands,
    origin: Option<Res<CameraOrigin>>,
    frame_view: Option<ResMut<FrameView>>,
    views: Populated<(&ExtractedView, &ExtractedCamera), With<Camera3d>>,
) {
    let (Some(origin), Some((view, _))) = (origin, views.iter().next()) else {
        return;
    };
    let next = FrameView::new(
        view.clip_from_view,
        Mat4::from_rotation_translation(view.world_from_view.rotation(), origin.offset).inverse(),
        *origin,
        view.viewport.zw().as_vec2(),
    );
    match frame_view {
        Some(mut frame_view) => {
            frame_view.set_if_neq(next);
        }
        None => commands.insert_resource(next),
    }
}
