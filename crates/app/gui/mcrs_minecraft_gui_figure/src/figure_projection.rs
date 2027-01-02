use bevy::math::proj;
use bevy::prelude::*;
use mcrs_minecraft_gui_screen::FigurePlacement;
use mcrs_minecraft_pose::Dimensions;

const FEET_DROP_BLOCKS: f32 = 0.0625;
const TURN_DISTANCE: f32 = 40.0;
const TURN_DEGREES_PER_RADIAN: f32 = 20.0;
const DEPTH_HALF_RANGE_BLOCKS: f32 = 4.0;
const LIGHT_0: Vec3 = Vec3::new(0.2, 1.0, 1.0);
const LIGHT_1: Vec3 = Vec3::new(-0.2, 1.0, 0.0);

#[cfg(test)]
pub(crate) const SURVIVAL_FIGURE_AT_ORIGIN: FigurePlacement = FigurePlacement {
    rect: IRect {
        min: IVec2::new(151, 45),
        max: IVec2::new(200, 115),
    },
    units_per_block: 30.0,
};

#[cfg(test)]
pub(crate) const CREATIVE_FIGURE_AT_ORIGIN: FigurePlacement = FigurePlacement {
    rect: IRect {
        min: IVec2::new(198, 43),
        max: IVec2::new(230, 86),
    },
    units_per_block: 20.0,
};

#[must_use]
pub(crate) fn figure_points(placement: FigurePlacement, dimensions: Dimensions) -> FigurePoints {
    let centre = placement.rect.as_rect().center();
    let feet =
        centre + Vec2::Y * (dimensions.height / 2.0 + FEET_DROP_BLOCKS) * placement.units_per_block;
    let eye = feet - Vec2::Y * dimensions.eye_height * placement.units_per_block;
    FigurePoints { feet, eye }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FigurePoints {
    pub(crate) feet: Vec2,
    pub(crate) eye: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FigureAngles {
    pub(crate) turn: f32,
    pub(crate) tilt: f32,
}

#[must_use]
pub(crate) fn figure_angles(eye: Vec2, mouse: Vec2) -> FigureAngles {
    let angle = |offset: f32| TURN_DEGREES_PER_RADIAN * (offset / TURN_DISTANCE).atan();
    FigureAngles {
        turn: angle(mouse.x - eye.x),
        tilt: angle(eye.y - mouse.y),
    }
}

#[must_use]
pub(crate) fn clip_from_figure(
    feet: Vec2,
    tilt_degrees: f32,
    window: UVec2,
    scale: u32,
    units_per_block: f32,
) -> Mat4 {
    let gui_size = window.as_vec2() / scale.max(1) as f32;
    let clip_from_gui = proj::orthographic(
        0.0,
        gui_size.x,
        gui_size.y,
        0.0,
        DEPTH_HALF_RANGE_BLOCKS,
        -DEPTH_HALF_RANGE_BLOCKS,
    );
    let gui_from_figure = Mat4::from_translation(feet.extend(0.0))
        * Mat4::from_scale(Vec3::new(units_per_block, -units_per_block, 1.0))
        * Mat4::from_rotation_x(-tilt_degrees.to_radians());
    clip_from_gui * gui_from_figure
}

#[must_use]
pub(crate) fn figure_lights(tilt_degrees: f32) -> [Vec3; 2] {
    let untilt = Mat4::from_rotation_x(tilt_degrees.to_radians());
    [
        untilt.transform_vector3(LIGHT_0.normalize()),
        untilt.transform_vector3(LIGHT_1.normalize()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_resource_set::light_factor::light_factor;

    fn near(actual: f32, expected: f32, tolerance: f32) -> bool {
        (actual - expected).abs() <= tolerance
    }

    #[test]
    fn angles_follow_the_mouse_around_the_eye() {
        let eye = figure_points(
            SURVIVAL_FIGURE_AT_ORIGIN,
            Pose::Standing.player_dimensions(),
        )
        .eye;
        let mice = [
            (Vec2::new(175.0, 60.0), -0.25, 0.14),
            (Vec2::new(215.0, 60.0), 15.58, 0.14),
            (Vec2::new(135.0, 60.0), -15.83, 0.14),
            (Vec2::new(175.0, 20.0), -0.25, 15.78),
            (Vec2::new(175.0, 100.0), -0.25, -15.64),
            (Vec2::new(426.0, 0.0), 28.25, 19.70),
        ];
        for (mouse, turn, tilt) in mice {
            let angles = figure_angles(eye, mouse);
            assert!(
                near(angles.turn, turn, 0.006) && near(angles.tilt, tilt, 0.006),
                "mouse {mouse}: {angles:?} is not turn {turn}, tilt {tilt}"
            );
        }
    }

    #[test]
    fn projection_puts_feet_on_their_pixel_and_light_on_screen() {
        let window = UVec2::new(854, 480);
        let standing = Pose::Standing.player_dimensions();
        let feet = figure_points(SURVIVAL_FIGURE_AT_ORIGIN, standing).feet;
        let upright = clip_from_figure(feet, 0.0, window, 2, 30.0);
        let window_from_clip =
            |clip: Vec3| Vec2::new((clip.x + 1.0) / 2.0, (1.0 - clip.y) / 2.0) * window.as_vec2();
        let feet_pixel = window_from_clip(upright.project_point3(Vec3::ZERO));
        assert!(
            feet_pixel.abs_diff_eq(Vec2::new(351.0, 217.75), 1e-3),
            "the feet are at {feet_pixel} window pixels"
        );
        let eye_pixel = window_from_clip(upright.project_point3(Vec3::Y * standing.eye_height));
        assert!(
            eye_pixel.abs_diff_eq(Vec2::new(351.0, 120.55), 1e-3),
            "the eye is at {eye_pixel} window pixels"
        );

        let tilted = clip_from_figure(feet, 15.0, window, 2, 30.0);
        let feet_depth = tilted.project_point3(Vec3::ZERO).z;
        let top_depth = tilted.project_point3(Vec3::Y * standing.height).z;
        assert!(
            top_depth < feet_depth,
            "a positive tilt moves the top away from the viewer: {top_depth} >= {feet_depth}"
        );

        let faces = [
            (Vec3::Z, 0.8201),
            (Vec3::Y, 1.0),
            (Vec3::X, 0.4840),
            (Vec3::NEG_X, 0.5177),
            (Vec3::NEG_Y, 0.4),
        ];
        for (normal, factor) in faces {
            let actual = light_factor(normal, figure_lights(0.0));
            assert!(
                near(actual, factor, 1e-4),
                "face {normal}: factor {actual} is not {factor}"
            );
        }
        for (screen, tilted_light) in figure_lights(0.0).into_iter().zip(figure_lights(15.0)) {
            let on_screen_upright = upright.transform_vector3(screen);
            let on_screen_tilted = tilted.transform_vector3(tilted_light);
            assert!(
                on_screen_tilted.abs_diff_eq(on_screen_upright, 1e-5),
                "a light turns with the tilt: {on_screen_tilted} is not {on_screen_upright}"
            );
        }
    }

    const ORIGIN: IVec2 = IVec2::new(125, 37);

    #[test]
    fn placement_matches_the_inventory_of_an_854_by_480_window() {
        let survival = SURVIVAL_FIGURE_AT_ORIGIN;
        let creative = CREATIVE_FIGURE_AT_ORIGIN;
        let poses = [
            (survival, Pose::Standing, 50.5, 71.875, 23.275),
            (survival, Pose::Crouching, 50.5, 67.375, 29.275),
            (creative, Pose::Standing, 89.0, 46.75, 14.35),
            (creative, Pose::Crouching, 89.0, 43.75, 18.35),
        ];
        for (placement, pose, centre_x, feet_y, eye_y) in poses {
            let points = figure_points(placement, pose.player_dimensions());
            let expected = FigurePoints {
                feet: ORIGIN.as_vec2() + Vec2::new(centre_x, feet_y),
                eye: ORIGIN.as_vec2() + Vec2::new(centre_x, eye_y),
            };
            assert!(
                points.feet.abs_diff_eq(expected.feet, 1e-4)
                    && points.eye.abs_diff_eq(expected.eye, 1e-4),
                "{placement:?} {pose:?}: {points:?} is not {expected:?}"
            );
        }
    }
}
