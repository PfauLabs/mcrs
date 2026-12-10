use mcrs_minecraft_widget_kernel::WidgetEvent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MenuEventKind {
    Widget(WidgetEvent),
    CloseRequested,
    Confirmed,
}
