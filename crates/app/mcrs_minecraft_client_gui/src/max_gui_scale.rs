use mcrs_minecraft_gui_scene::GuiSize;

pub(crate) fn max_gui_scale(size: &GuiSize) -> u32 {
    GuiSize::auto_scale(size.framebuffer)
}
