use crate::icon_form::IconForm;
use crate::overflow::Overflow;
use mcrs_minecraft_edit_box::EditBox;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_widget_kernel::CycleButton;
use mcrs_minecraft_widget_kernel::ScrollArea;
use mcrs_minecraft_widget_kernel::ScrollMotion;
use mcrs_minecraft_widget_kernel::ScrollPanel;
use mcrs_minecraft_widget_kernel::SelectionList;
use mcrs_minecraft_widget_kernel::Slider;
use mcrs_minecraft_widget_kernel::TabBar;
use mcrs_minecraft_widget_kernel::WidgetList;

#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum WidgetKind {
    Button,
    IconButton {
        icon: GuiExtent,
        form: IconForm,
    },
    ImageButton,
    Checkbox {
        selected: bool,
    },
    CycleButton(CycleButton),
    Slider(Slider),
    Text {
        max_width: Option<i32>,
        overflow: Overflow,
    },
    MultiLineText {
        max_width: Option<i32>,
        centred: bool,
    },
    SelectionList(SelectionList),
    WidgetList(WidgetList),
    ScrollPanel(ScrollPanel),
    SectionLabel,
    TabBar(TabBar),
    EditBox(EditBox),
}

impl WidgetKind {
    pub(crate) const fn is_text(&self) -> bool {
        matches!(self, Self::Text { .. } | Self::MultiLineText { .. })
    }

    #[must_use]
    pub const fn is_scroll_container(&self) -> bool {
        matches!(
            self,
            Self::SelectionList(_) | Self::WidgetList(_) | Self::ScrollPanel(_)
        )
    }

    pub(crate) fn scroll_area(&self, rect: GuiRect) -> Option<ScrollArea> {
        match self {
            Self::SelectionList(list) => Some(list.scroll_area(rect)),
            Self::WidgetList(list) => Some(list.scroll_area(rect)),
            Self::ScrollPanel(panel) => Some(panel.scroll_area(rect)),
            _ => None,
        }
    }

    pub(crate) fn scroll(&mut self, rect: GuiRect, motion: ScrollMotion) {
        match self {
            Self::SelectionList(list) => list.scroll(rect, motion),
            Self::WidgetList(list) => list.scroll(rect, motion),
            Self::ScrollPanel(panel) => panel.scroll(rect, motion),
            _ => {}
        }
    }
}
