use mcrs_minecraft_client_widget::{GuiInput, Widget, Widgets};
use mcrs_minecraft_gui_geometry::GuiExtent;

pub(crate) fn widgets_of(
    extent: GuiExtent,
    input: GuiInput,
    list: impl IntoIterator<Item = Widget>,
) -> Option<Widgets> {
    let mut widgets = Widgets::new(extent, input);
    for widget in list {
        widgets.push(widget).ok()?;
    }
    Some(widgets)
}
