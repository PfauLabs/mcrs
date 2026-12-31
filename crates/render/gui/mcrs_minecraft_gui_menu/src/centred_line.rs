use mcrs_minecraft_client_widget::{Overflow, Widget, WidgetKind};
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_geometry::{GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::text_line_extent;
use mcrs_minecraft_widget_kernel::WidgetId;

#[must_use]
pub fn centred_line(
    id: WidgetId,
    top: i32,
    caption: String,
    screen: GuiExtent,
    font: &Font,
) -> Widget {
    let size = text_line_extent(font.str_width(&caption), None);
    let rect = GuiRect::new(
        screen.width / 2 - size.width / 2,
        top,
        size.width,
        size.height,
    );
    let kind = WidgetKind::Text {
        max_width: None,
        overflow: Overflow::Cut,
    };
    Widget::new(id, rect, caption, kind)
}
