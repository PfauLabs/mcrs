use crate::gui_config::GuiConfig;
use bevy::math::UVec2;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use core::num::NonZero;

const SMALLEST_SCALE: NonZero<u32> = NonZero::<u32>::MIN;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuiSize {
    pub width: i32,
    pub height: i32,
    pub scale: u32,
    pub framebuffer: UVec2,
}

impl GuiSize {
    pub fn auto_scale(framebuffer: UVec2) -> NonZero<u32> {
        NonZero::new((framebuffer.x / 320).min(framebuffer.y / 240)).unwrap_or(SMALLEST_SCALE)
    }

    pub fn of(framebuffer: UVec2, scale: u32) -> Self {
        let auto = Self::auto_scale(framebuffer);
        let scale = NonZero::new(scale).map_or(auto, |scale| scale.min(auto));
        let ceil = |extent: u32| extent / scale + u32::from(extent % scale != 0);
        Self {
            width: ceil(framebuffer.x) as i32,
            height: ceil(framebuffer.y) as i32,
            scale: scale.get(),
            framebuffer,
        }
    }
}

pub(crate) fn write_gui_size(
    window: Single<&Window, With<PrimaryWindow>>,
    config: Res<GuiConfig>,
    mut size: ResMut<GuiSize>,
) {
    size.set_if_neq(GuiSize::of(window_framebuffer(&window), config.scale));
}

fn window_framebuffer(window: &Window) -> UVec2 {
    UVec2::new(
        window.physical_width().max(1),
        window.physical_height().max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gui_size_rounds_up_and_auto_scale_keeps_320x240() {
        assert_eq!(
            GuiSize::of(UVec2::new(855, 480), 2),
            GuiSize {
                width: 428,
                height: 240,
                scale: 2,
                framebuffer: UVec2::new(855, 480),
            }
        );
        assert_eq!(GuiSize::auto_scale(UVec2::new(854, 480)).get(), 2);
        assert_eq!(GuiSize::auto_scale(UVec2::new(1920, 1080)).get(), 4);
        assert_eq!(GuiSize::auto_scale(UVec2::new(300, 200)).get(), 1);
        assert_eq!(GuiSize::of(UVec2::new(1920, 1080), 0).scale, 4);
        assert_eq!(
            GuiSize::of(UVec2::new(854, 480), 3),
            GuiSize {
                width: 427,
                height: 240,
                scale: 2,
                framebuffer: UVec2::new(854, 480),
            }
        );
        assert_ne!(
            GuiSize::of(UVec2::new(960, 720), 2),
            GuiSize::of(UVec2::new(959, 720), 2),
            "the same GUI extent and scale over a framebuffer that lowers the auto scale"
        );
    }
}
