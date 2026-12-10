use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use crate::button_sprite::ButtonSprite;
use crate::gui_input::GuiInput;
use crate::gui_key::GuiKey;
use crate::input_device::InputDevice;
use crate::pointer_button::PointerButton;
use crate::widget::Widget;
use crate::widget_kind::WidgetKind;
use crate::widget_placement::WidgetPlacement;
use crate::widget_sprite::WidgetSprite;
use crate::widget_value::WidgetValue;
use mcrs_minecraft_edit_box::Anchor;
use mcrs_minecraft_edit_box::Edit;
use mcrs_minecraft_edit_box::EditBox;
use mcrs_minecraft_edit_box::Edited;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_widget_kernel::ArrowDirection;
use mcrs_minecraft_widget_kernel::KeyModifiers;
use mcrs_minecraft_widget_kernel::ScrollArea;
use mcrs_minecraft_widget_kernel::ScrollMotion;
use mcrs_minecraft_widget_kernel::SliderInput;
use mcrs_minecraft_widget_kernel::SliderStep;
use mcrs_minecraft_widget_kernel::TabDirection;
use mcrs_minecraft_widget_kernel::TabInput;
use mcrs_minecraft_widget_kernel::TabKey;
use mcrs_minecraft_widget_kernel::TabOutcome;
use mcrs_minecraft_widget_kernel::TooltipAnchor;
use mcrs_minecraft_widget_kernel::TooltipRequest;
use mcrs_minecraft_widget_kernel::WidgetEvent;
use mcrs_minecraft_widget_kernel::WidgetId;
use mcrs_minecraft_widget_kernel::arrow_target;
use mcrs_minecraft_widget_kernel::tab_target;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drag {
    None,
    Widget,
    Scrollbar { area: usize, last_y: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) button: PointerButton,
    pub(crate) at_ms: u64,
}

pub(crate) struct Member<'a> {
    pub(crate) index: usize,
    pub(crate) widget: &'a Widget,
    pub(crate) area: ScrollArea,
    pub(crate) row: usize,
}

#[derive(Clone, Debug)]
pub struct Widgets {
    pub(crate) widgets: Vec<Widget>,
    pub(crate) screen: GuiExtent,
    pub(crate) input: GuiInput,
    pub(crate) focused: Option<usize>,
    pub(crate) drag: Drag,
    pub(crate) change_mode: bool,
    pub(crate) last_press: Option<Press>,
}

impl Widgets {
    #[must_use]
    pub const fn new(screen: GuiExtent, input: GuiInput) -> Self {
        Self {
            widgets: Vec::new(),
            screen,
            input,
            focused: None,
            drag: Drag::None,
            change_mode: false,
            last_press: None,
        }
    }

    pub fn push(&mut self, widget: Widget) -> Result<(), WidgetPushError> {
        if widget.area.is_some() && widget.kind.is_scroll_container() {
            return Err(WidgetPushError::ContainerInArea(widget.id()));
        }
        if self.index(widget.id()).is_some() {
            return Err(WidgetPushError::IdTaken(widget.id()));
        }
        self.widgets.push(widget);
        Ok(())
    }

    pub fn clear(&mut self) {
        self.widgets.clear();
        self.focused = None;
        self.drag = Drag::None;
        self.change_mode = false;
    }

    #[must_use]
    pub fn get(&self, id: WidgetId) -> Option<&Widget> {
        self.widgets.iter().find(|widget| widget.id() == id)
    }

    #[must_use]
    pub fn value(&self, id: WidgetId) -> Option<WidgetValue<'_>> {
        self.get(id)?.value()
    }

    pub fn get_mut(&mut self, id: WidgetId) -> Option<&mut Widget> {
        self.widgets.iter_mut().find(|widget| widget.id() == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Widget> {
        self.widgets.iter()
    }

    #[must_use]
    pub const fn screen(&self) -> GuiExtent {
        self.screen
    }

    pub fn set_screen(&mut self, screen: GuiExtent) {
        self.screen = screen;
    }

    pub fn set_rect(&mut self, id: WidgetId, rect: GuiRect) {
        let keyboard = self.input.device().is_keyboard();
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        widget.rect = rect;
        if let WidgetKind::SelectionList(list) = &mut widget.kind {
            list.reveal_selected(rect, keyboard);
        }
        refit(widget);
    }

    pub fn set_rows(&mut self, id: WidgetId, rows: usize) {
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        let rect = widget.rect;
        if let WidgetKind::SelectionList(list) = &mut widget.kind {
            list.set_rows(rect, rows);
        } else {
            refit(widget);
        }
    }

    pub fn select_row(&mut self, id: WidgetId, row: Option<usize>) {
        let Some(index) = self.index(id) else {
            return;
        };
        let rows = match self.widgets.get(index).map(|widget| &widget.kind) {
            Some(WidgetKind::SelectionList(list)) => list.rows(),
            _ => return,
        };
        if row.is_none_or(|row| row < rows) {
            self.select(index, row, &mut Vec::new());
        }
    }

    pub fn insert_row(&mut self, id: WidgetId, index: usize) {
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        let rect = widget.rect;
        if let WidgetKind::SelectionList(list) = &mut widget.kind {
            list.insert_row(rect, index);
        }
        refit(widget);
    }

    pub fn remove_row(&mut self, id: WidgetId, index: usize) {
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        let rect = widget.rect;
        if let WidgetKind::SelectionList(list) = &mut widget.kind {
            list.remove_row(rect, index);
        }
        refit(widget);
    }

    pub fn set_scroll_offset(&mut self, id: WidgetId, offset: f64) {
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        widget.kind.scroll(widget.rect, ScrollMotion::To(offset));
    }

    #[must_use]
    pub const fn input(&self) -> GuiInput {
        self.input
    }

    pub fn apply_deferred(&mut self, now_ms: u64, events: &mut Vec<WidgetEvent>) {
        for widget in &mut self.widgets {
            let (id, rect) = (widget.id(), widget.rect);
            if let WidgetKind::Slider(slider) = &mut widget.kind {
                events.extend(slider.apply(id, rect, SliderInput::Tick { now_ms }));
            }
        }
    }

    pub(crate) fn index(&self, id: WidgetId) -> Option<usize> {
        self.widgets.iter().position(|widget| widget.id() == id)
    }

    #[must_use]
    pub fn focused(&self) -> Option<WidgetId> {
        self.focused
            .and_then(|index| self.widgets.get(index))
            .map(Widget::id)
    }

    pub(crate) fn select(
        &mut self,
        index: usize,
        row: Option<usize>,
        events: &mut Vec<WidgetEvent>,
    ) {
        let keyboard = self.input.device().is_keyboard();
        let Some(widget) = self.widgets.get_mut(index) else {
            return;
        };
        let (id, rect) = (widget.id(), widget.rect);
        let WidgetKind::SelectionList(list) = &mut widget.kind else {
            return;
        };
        if list.select(rect, row, keyboard) {
            events.push(WidgetEvent::SelectionChanged { widget: id, row });
        }
    }

    pub(crate) fn is_focused(&self, widget: &Widget) -> bool {
        self.focused() == Some(widget.id())
    }

    pub(crate) fn member(&self, widget: &Widget) -> Option<Member<'_>> {
        let slot = widget.area?;
        let index = self.index(slot.area)?;
        let area_widget = self.widgets.get(index)?;
        let row = match area_widget.kind {
            WidgetKind::WidgetList(_) => slot.row,
            WidgetKind::ScrollPanel(_) => 0,
            _ => return None,
        };
        Some(Member {
            index,
            widget: area_widget,
            area: area_widget.kind.scroll_area(area_widget.rect)?,
            row,
        })
    }

    pub(crate) fn members(&self, area: usize) -> impl Iterator<Item = usize> + Clone + '_ {
        let id = self.widgets.get(area).map(Widget::id);
        self.widgets
            .iter()
            .enumerate()
            .filter(move |(_, widget)| widget.area.is_some_and(|slot| Some(slot.area) == id))
            .map(|(index, _)| index)
    }

    pub(crate) fn row_members(
        &self,
        list: usize,
        row: usize,
    ) -> impl Iterator<Item = usize> + Clone + '_ {
        self.members(list).filter(move |index| {
            self.widgets
                .get(*index)
                .and_then(|widget| widget.area)
                .is_some_and(|slot| slot.row == row)
        })
    }

    pub(crate) fn list_rows(&self, list: usize) -> usize {
        match self.widgets.get(list).map(|widget| &widget.kind) {
            Some(WidgetKind::WidgetList(list)) => list.rows(),
            _ => 0,
        }
    }

    pub(crate) fn accepts(&self, index: usize) -> bool {
        let Some(widget) = self.widgets.get(index) else {
            return false;
        };
        widget.takes_input()
            && self.member(widget).is_none_or(|member| {
                member.widget.takes_input()
                    && match &member.widget.kind {
                        WidgetKind::WidgetList(list) => member.row < list.rows(),
                        _ => true,
                    }
            })
    }
}

fn refit(widget: &mut Widget) {
    widget.kind.scroll(widget.rect, ScrollMotion::Refit);
}

pub(crate) fn activate(
    widget: &mut Widget,
    modifiers: KeyModifiers,
    events: &mut Vec<WidgetEvent>,
) -> bool {
    let id = widget.id();
    match &mut widget.kind {
        WidgetKind::Button | WidgetKind::IconButton { .. } | WidgetKind::ImageButton => {
            events.push(WidgetEvent::Activated {
                widget: id,
                modifiers,
            });
        }
        WidgetKind::Checkbox { selected } => {
            *selected = !*selected;
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
        WidgetKind::CycleButton(cycle) => {
            if modifiers.shift {
                cycle.select_previous();
            } else {
                cycle.select_next();
            }
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
        WidgetKind::Slider(_)
        | WidgetKind::Text { .. }
        | WidgetKind::MultiLineText { .. }
        | WidgetKind::SelectionList(_)
        | WidgetKind::WidgetList(_)
        | WidgetKind::ScrollPanel(_)
        | WidgetKind::SectionLabel
        | WidgetKind::TabBar(_)
        | WidgetKind::EditBox(_) => {
            return false;
        }
    }
    true
}

impl Widgets {
    pub fn adopt_values(&mut self, built: &Self) {
        let dragged = if self.drag == Drag::Widget {
            self.focused
        } else {
            None
        };
        for (index, widget) in self.widgets.iter_mut().enumerate() {
            let Some(source) = built.get(widget.id()) else {
                continue;
            };
            match (&mut widget.kind, &source.kind) {
                (WidgetKind::Checkbox { selected }, WidgetKind::Checkbox { selected: built }) => {
                    *selected = *built;
                }
                (WidgetKind::CycleButton(cycle), WidgetKind::CycleButton(built)) => {
                    *cycle = *built;
                }
                (WidgetKind::Slider(slider), WidgetKind::Slider(built))
                    if dragged != Some(index) =>
                {
                    slider.adopt(built);
                }
                _ => {}
            }
        }
    }
}

const FOCUSED_ROW_OUTLINE: u32 = 0xFFFF_FFFF;
const ROW_OUTLINE: u32 = 0xFF80_8080;

impl Widgets {
    #[must_use]
    pub fn placement(&self, widget: &Widget) -> WidgetPlacement {
        let Some(member) = self.member(widget) else {
            return WidgetPlacement::Screen;
        };
        let clip = member.area.rect;
        let shift = member.area.shift();
        let bounds = match &member.widget.kind {
            WidgetKind::WidgetList(list) => list.row_rect(clip, member.row),
            _ => Some(widget.rect),
        };
        let shown = bounds.is_some_and(|bounds| {
            let bounds = bounds.shifted_up(shift);
            bounds.bottom() >= clip.y && bounds.y <= clip.bottom()
        });
        if member.widget.visible && shown {
            WidgetPlacement::Area { clip, shift }
        } else {
            WidgetPlacement::Hidden
        }
    }

    #[must_use]
    pub fn is_hovered(&self, widget: &Widget) -> bool {
        let mouse = self.input.mouse();
        widget.visible
            && self.input.device() == InputDevice::Mouse
            && match self.placement(widget) {
                WidgetPlacement::Screen => widget.rect.contains_point(mouse),
                WidgetPlacement::Area { clip, shift } => {
                    clip.contains_point(mouse)
                        && widget.rect.shifted_up(shift).contains_point(mouse)
                }
                WidgetPlacement::Hidden => false,
            }
    }

    #[must_use]
    pub fn is_highlighted(&self, widget: &Widget) -> bool {
        match self.input.device() {
            InputDevice::Mouse => self.is_hovered(widget),
            InputDevice::Tab | InputDevice::Arrow | InputDevice::Activation => {
                self.is_focused(widget)
            }
            InputDevice::None => false,
        }
    }

    #[must_use]
    pub(crate) fn hovered_row(&self, widget: &Widget) -> Option<usize> {
        let mouse = self.input.mouse();
        let (x, y) = (f64::from(mouse.x), f64::from(mouse.y));
        match &widget.kind {
            WidgetKind::SelectionList(list) if widget.visible => list.row_under(widget.rect, x, y),
            WidgetKind::WidgetList(list) if widget.visible => list.row_under(widget.rect, x, y),
            _ => None,
        }
    }

    #[must_use]
    pub fn row_outline(&self, widget: &Widget, row: usize) -> Option<u32> {
        let WidgetKind::SelectionList(list) = &widget.kind else {
            return None;
        };
        if list.selected() == Some(row) {
            Some(if self.is_focused(widget) {
                FOCUSED_ROW_OUTLINE
            } else {
                ROW_OUTLINE
            })
        } else if self.input.device() == InputDevice::Mouse && self.hovered_row(widget) == Some(row)
        {
            Some(ROW_OUTLINE)
        } else {
            None
        }
    }

    #[must_use]
    pub(crate) fn hovered_tab(&self, widget: &Widget) -> Option<usize> {
        let WidgetKind::TabBar(bar) = &widget.kind else {
            return None;
        };
        if !self.is_hovered(widget) {
            return None;
        }
        bar.tab_at(widget.rect, f64::from(self.input.mouse().x))
    }

    #[must_use]
    pub fn tab_sprite(&self, widget: &Widget, tab: usize) -> Option<TabSprite> {
        let WidgetKind::TabBar(bar) = &widget.kind else {
            return None;
        };
        bar.tabs().get(tab)?;
        let current = bar.current() == tab;
        let highlighted = match self.input.device() {
            InputDevice::Mouse => self.hovered_tab(widget) == Some(tab),
            InputDevice::Tab | InputDevice::Arrow | InputDevice::Activation => {
                current && self.is_focused(widget)
            }
            InputDevice::None => false,
        };
        Some(TabSprite {
            current,
            highlighted,
        })
    }

    #[must_use]
    pub fn sprite(&self, widget: &Widget) -> Option<WidgetSprite> {
        let active = widget.active;
        let highlighted = self.is_highlighted(widget);
        match widget.kind {
            WidgetKind::Button | WidgetKind::IconButton { .. } => {
                Some(WidgetSprite::Button(ButtonSprite::of(active, highlighted)))
            }
            WidgetKind::ImageButton => Some(WidgetSprite::Image {
                active,
                highlighted,
            }),
            WidgetKind::CycleButton(_) => {
                Some(WidgetSprite::Button(ButtonSprite::of(active, highlighted)))
            }
            WidgetKind::Slider(slider) => {
                let keyboard = self.input.device().is_keyboard();
                let focused = self.is_focused(widget);
                let change_mode = focused && self.change_mode;
                Some(WidgetSprite::Slider {
                    bar_highlighted: active && focused && !change_mode && keyboard,
                    handle_highlighted: active
                        && (self.is_hovered(widget) || (change_mode && keyboard)),
                    handle_rect: slider.handle(widget.rect),
                })
            }
            WidgetKind::Checkbox { selected } => Some(WidgetSprite::Checkbox {
                selected,
                highlighted,
            }),
            WidgetKind::Text { .. }
            | WidgetKind::MultiLineText { .. }
            | WidgetKind::SelectionList(_)
            | WidgetKind::WidgetList(_)
            | WidgetKind::ScrollPanel(_)
            | WidgetKind::SectionLabel
            | WidgetKind::TabBar(_)
            | WidgetKind::EditBox(_) => None,
        }
    }

    #[must_use]
    pub fn pointer_shape(&self) -> PointerShape {
        if matches!(self.drag, Drag::Scrollbar { .. }) {
            return PointerShape::ResizeVertical;
        }
        let mouse = self.input.mouse();
        let mut shape = PointerShape::Normal;
        for widget in &self.widgets {
            if let Some(area) = widget.kind.scroll_area(widget.rect) {
                if widget.visible && area.on_scrollbar(f64::from(mouse.x), f64::from(mouse.y)) {
                    shape = PointerShape::Hand;
                }
                continue;
            }
            if widget.kind.is_text() || !self.is_hovered(widget) {
                continue;
            }
            let dragged_slider = self.drag == Drag::Widget
                && self.is_focused(widget)
                && matches!(widget.kind, WidgetKind::Slider(_));
            shape = if let WidgetKind::EditBox(edit) = &widget.kind {
                if edit.is_editable() {
                    PointerShape::Text
                } else {
                    PointerShape::NotAllowed
                }
            } else if !widget.active {
                PointerShape::NotAllowed
            } else if dragged_slider {
                PointerShape::ResizeHorizontal
            } else {
                PointerShape::Hand
            };
        }
        shape
    }

    #[must_use]
    pub fn next_tooltip_ms(&self, now_ms: u64) -> Option<u64> {
        self.widgets
            .iter()
            .filter_map(|widget| {
                let start = widget.tooltip_start_ms?;
                let tooltip = widget.tooltip?;
                Some(
                    start
                        .saturating_add(u64::from(tooltip.delay_ms))
                        .saturating_add(1),
                )
            })
            .filter(|&at| at > now_ms)
            .min()
    }

    #[must_use]
    pub fn next_redraw_ms(&self, now_ms: u64) -> Option<u64> {
        let blink = self
            .focused
            .and_then(|index| self.edit_box(index))
            .and_then(|edit| edit.next_blink_ms(now_ms));
        [self.next_tooltip_ms(now_ms), blink]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn tooltip(&mut self, now_ms: u64) -> Option<TooltipRequest> {
        let keyboard = self.input.device().is_keyboard();
        let mouse = self.input.mouse();
        let screen = self.screen;
        let mut request: Option<TooltipRequest> = None;
        for index in 0..self.widgets.len() {
            let Some(widget) = self.widgets.get(index) else {
                continue;
            };
            let placement = self.placement(widget);
            let hovered = self.is_hovered(widget);
            let bounds = match placement {
                WidgetPlacement::Area { shift, .. } => widget.rect.shifted_up(shift),
                WidgetPlacement::Screen | WidgetPlacement::Hidden => widget.rect,
            };
            let is_focused = self.focused == Some(index);
            let wants =
                placement != WidgetPlacement::Hidden && (hovered || (is_focused && keyboard));
            let Some(widget) = self.widgets.get_mut(index) else {
                continue;
            };
            let Some(tooltip) = widget.tooltip.filter(|_| widget.visible && wants) else {
                widget.tooltip_start_ms = None;
                continue;
            };
            let start = *widget.tooltip_start_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(start) <= u64::from(tooltip.delay_ms) {
                continue;
            }
            if is_focused || request.is_none() {
                request = Some(TooltipRequest {
                    widget: widget.id(),
                    bounds,
                    screen,
                    anchor: if hovered {
                        TooltipAnchor::Mouse(mouse)
                    } else {
                        TooltipAnchor::Focus
                    },
                });
            }
        }
        request
    }
}

struct EditTarget<'a> {
    id: WidgetId,
    rect: GuiRect,
    edit: &'a mut EditBox,
}

impl Widgets {
    #[must_use]
    pub fn captures_keyboard(&self) -> bool {
        self.editing_box().is_some_and(EditBox::is_editable)
    }

    pub fn type_text(
        &mut self,
        text: &str,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) -> bool {
        if !self.captures_keyboard() {
            return false;
        }
        let Some(EditTarget { id, rect, edit }) = self.editing_box_mut() else {
            return false;
        };
        let mut changed = false;
        let mut buffer = [0_u8; 4];
        for c in text.chars() {
            changed |= edit.paste(c.encode_utf8(&mut buffer), width);
            edit.scroll(rect, width);
        }
        if changed {
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
        true
    }

    pub fn paste(
        &mut self,
        text: &str,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        let Some(EditTarget { id, rect, edit }) = self.editing_box_mut() else {
            return;
        };
        if edit.paste(text, width) {
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
        edit.scroll(rect, width);
    }

    #[must_use]
    pub fn copy(&self) -> Option<&str> {
        self.editing_box()
            .map(EditBox::selected)
            .filter(|selected| !selected.is_empty())
    }

    pub fn cut(
        &mut self,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) -> Option<String> {
        let EditTarget { id, rect, edit } = self.editing_box_mut()?;
        let selected = edit.selected();
        if selected.is_empty() {
            return None;
        }
        let selected = selected.to_owned();
        if edit.apply(Edit::Cut) == Edited::Text {
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
        edit.scroll(rect, width);
        Some(selected)
    }

    pub fn select_all(&mut self) {
        if let Some(target) = self.editing_box_mut() {
            target.edit.apply(Edit::SelectAll);
        }
    }

    pub fn change_edit_box(
        &mut self,
        id: WidgetId,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
        change: impl FnOnce(&mut EditBox) -> bool,
    ) {
        let Some(widget) = self.get_mut(id) else {
            return;
        };
        let rect = widget.rect;
        let WidgetKind::EditBox(edit) = &mut widget.kind else {
            return;
        };
        let changed = change(edit);
        edit.scroll(rect, width);
        if changed {
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
    }

    pub(crate) fn edit_box(&self, index: usize) -> Option<&EditBox> {
        match &self.widgets.get(index)?.kind {
            WidgetKind::EditBox(edit) => Some(edit),
            _ => None,
        }
    }

    fn editing_box(&self) -> Option<&EditBox> {
        let index = self.focused?;
        let edit = self.edit_box(index)?;
        let widget = self.widgets.get(index)?;
        (widget.takes_input() && edit.is_editing()).then_some(edit)
    }

    fn editing_box_mut(&mut self) -> Option<EditTarget<'_>> {
        let widget = self.widgets.get_mut(self.focused?)?;
        if !widget.takes_input() {
            return None;
        }
        let (id, rect) = (widget.id(), widget.rect);
        match &mut widget.kind {
            WidgetKind::EditBox(edit) if edit.is_editing() => Some(EditTarget { id, rect, edit }),
            _ => None,
        }
    }

    pub(crate) fn edit_box_mut(&mut self, index: usize) -> Option<&mut EditBox> {
        match &mut self.widgets.get_mut(index)?.kind {
            WidgetKind::EditBox(edit) => Some(edit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusEntry {
    Edit,
    Browse,
}

impl Widgets {
    pub fn focus_initial(
        &mut self,
        initial: Option<WidgetId>,
        now_ms: u64,
        events: &mut Vec<WidgetEvent>,
    ) {
        let before = self.focused;
        let named = initial
            .and_then(|id| self.index(id))
            .filter(|index| self.widgets.get(*index).is_some_and(Widget::takes_input));
        let target = named.or_else(|| {
            if self.input.device().is_keyboard() {
                self.tab_target(None, TabDirection::Forward)
            } else {
                None
            }
        });
        self.focus(target, events);
        self.settle_focus(before, now_ms, FocusEntry::Edit);
    }

    pub fn hide(&mut self, id: WidgetId, events: &mut Vec<WidgetEvent>) {
        let Some(index) = self.index(id) else {
            return;
        };
        if let Some(widget) = self.widgets.get_mut(index) {
            widget.visible = false;
        }
        if let Some(focused) = self.focused.filter(|focused| !self.accepts(*focused)) {
            if let Some(edit) = self.edit_box_mut(focused) {
                edit.release();
            }
            self.focused = None;
            events.push(WidgetEvent::FocusChanged { focused: None });
        }
    }

    pub fn key_press(
        &mut self,
        key: GuiKey,
        modifiers: KeyModifiers,
        now_ms: u64,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        let (device, arrow) = match key {
            GuiKey::Tab => (Some(InputDevice::Tab), None),
            GuiKey::Up => (Some(InputDevice::Arrow), Some(ArrowDirection::Up)),
            GuiKey::Down => (Some(InputDevice::Arrow), Some(ArrowDirection::Down)),
            GuiKey::Left => (Some(InputDevice::Arrow), Some(ArrowDirection::Left)),
            GuiKey::Right => (Some(InputDevice::Arrow), Some(ArrowDirection::Right)),
            GuiKey::Enter | GuiKey::Space | GuiKey::NumpadEnter => {
                (Some(InputDevice::Activation), None)
            }
            GuiKey::Backspace | GuiKey::Delete | GuiKey::Home | GuiKey::End | GuiKey::Digit(_) => {
                (None, None)
            }
        };
        let text_input = self.captures_keyboard() && device != Some(InputDevice::Tab);
        if let Some(device) = device.filter(|_| !text_input) {
            self.input.set_device(device);
        }
        let before = self.focused;
        let entry = if key.is_arrow() {
            FocusEntry::Browse
        } else {
            FocusEntry::Edit
        };
        if !self.tab_bar_uses(key, modifiers, events)
            && !self.focused_widget_uses(key, modifiers, now_ms, width, events)
        {
            self.navigate(key, modifiers, arrow, events);
        }
        self.settle_focus(before, now_ms, entry);
    }

    fn navigate(
        &mut self,
        key: GuiKey,
        modifiers: KeyModifiers,
        arrow: Option<ArrowDirection>,
        events: &mut Vec<WidgetEvent>,
    ) {
        if key == GuiKey::Tab {
            let direction = if modifiers.shift {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            };
            self.tab(direction, events);
        } else if let Some(direction) = arrow {
            self.arrow(direction, events);
        }
    }

    fn tab_key(&self, index: usize, widget: &Widget) -> TabKey {
        match self.member(widget) {
            Some(member) => TabKey {
                group: member.widget.tab_group,
                owner: member.index,
                row: member.row.saturating_add(1),
                index,
            },
            None => TabKey {
                group: widget.tab_group,
                owner: index,
                row: 0,
                index: 0,
            },
        }
    }

    fn is_tab_stop(&self, index: usize, widget: &Widget) -> bool {
        self.accepts(index)
            && (self.member(widget).is_some()
                || match &widget.kind {
                    WidgetKind::WidgetList(_) | WidgetKind::ScrollPanel(_) => false,
                    WidgetKind::SelectionList(list) => list.rows() > 0,
                    _ => true,
                })
    }

    fn tab_target(&self, current: Option<TabKey>, direction: TabDirection) -> Option<usize> {
        let stops = self
            .widgets
            .iter()
            .enumerate()
            .filter(|(index, widget)| self.is_tab_stop(*index, widget))
            .map(|(index, widget)| (self.tab_key(index, widget), index));
        tab_target(stops, current, direction)
    }

    fn tab(&mut self, direction: TabDirection, events: &mut Vec<WidgetEvent>) {
        let current = self
            .focused
            .and_then(|index| Some(self.tab_key(index, self.widgets.get(index)?)));
        match self.tab_target(current, direction) {
            Some(target) => {
                let entry = match direction {
                    TabDirection::Forward => ArrowDirection::Down,
                    TabDirection::Backward => ArrowDirection::Up,
                };
                self.enter(target, entry, events);
            }
            None => self.focus(None, events),
        }
    }

    fn arrow(&mut self, direction: ArrowDirection, events: &mut Vec<WidgetEvent>) {
        let Some(from) = self.focused else {
            self.screen_arrow(None, None, direction, events);
            return;
        };
        let Some(widget) = self.widgets.get(from) else {
            return;
        };
        if let Some(member) = self.member(widget)
            && matches!(member.widget.kind, WidgetKind::WidgetList(_))
        {
            let (list, row) = (member.index, member.row);
            self.member_arrow(from, list, row, direction, events);
            return;
        }
        let rect = match self.placement(widget) {
            WidgetPlacement::Area { shift, .. } => widget.rect.shifted_up(shift),
            WidgetPlacement::Screen | WidgetPlacement::Hidden => widget.rect,
        };
        match &widget.kind {
            WidgetKind::SelectionList(list) => {
                let rows = list.rows();
                let next = match (direction, list.selected()) {
                    (ArrowDirection::Down, Some(row)) => {
                        row.checked_add(1).filter(|next| *next < rows)
                    }
                    (ArrowDirection::Down, None) => (rows > 0).then_some(0),
                    (ArrowDirection::Up, Some(row)) => row.checked_sub(1),
                    (ArrowDirection::Up, None) => rows.checked_sub(1),
                    (ArrowDirection::Left | ArrowDirection::Right, _) => None,
                };
                self.select(from, next, events);
                if next.is_none() {
                    self.screen_arrow(Some(rect), Some(from), direction, events);
                }
            }
            WidgetKind::WidgetList(_) => match self.list_entry(from, direction) {
                Some(member) => self.focus(Some(member), events),
                None => self.screen_arrow(Some(rect), Some(from), direction, events),
            },
            WidgetKind::TabBar(_) => {
                let side = match direction {
                    ArrowDirection::Left => Some(TabDirection::Backward),
                    ArrowDirection::Right => Some(TabDirection::Forward),
                    ArrowDirection::Up | ArrowDirection::Down => None,
                };
                let outcome = side.map(|side| self.set_tab(from, TabInput::Beside(side), events));
                if outcome.is_none_or(|outcome| outcome == TabOutcome::Missed) {
                    self.screen_arrow(Some(rect), Some(from), direction, events);
                }
            }
            _ => self.screen_arrow(Some(rect), Some(from), direction, events),
        }
    }

    fn member_arrow(
        &mut self,
        from: usize,
        list: usize,
        row: usize,
        direction: ArrowDirection,
        events: &mut Vec<WidgetEvent>,
    ) {
        let column = self
            .row_members(list, row)
            .position(|index| index == from)
            .unwrap_or(0);
        let accepts = |index: &usize| self.accepts(*index);
        let target = match direction {
            ArrowDirection::Right => self
                .row_members(list, row)
                .skip(column.saturating_add(1))
                .find(accepts),
            ArrowDirection::Left => self
                .row_members(list, row)
                .take(column)
                .filter(accepts)
                .last(),
            ArrowDirection::Up | ArrowDirection::Down => {
                self.row_after(list, row, column, direction)
            }
        };
        let target = target.or_else(|| {
            if matches!(direction, ArrowDirection::Up | ArrowDirection::Down) {
                return None;
            }
            let from_rect = self.widgets.get(from)?.rect;
            let candidates = self
                .row_members(list, row)
                .filter(move |index| *index != from)
                .filter(accepts)
                .filter_map(|index| Some((index, self.widgets.get(index)?.rect)));
            arrow_target(candidates, Some(from_rect), self.screen, direction)
        });
        if let Some(target) = target {
            self.focus(Some(target), events);
        } else {
            let bounds = self.widgets.get(list).map(|widget| widget.rect);
            self.screen_arrow(bounds, Some(list), direction, events);
        }
    }

    fn list_entry(&self, list: usize, direction: ArrowDirection) -> Option<usize> {
        let rows = self.list_rows(list);
        let filled = |row: &usize| self.row_members(list, *row).next().is_some();
        let row = if direction == ArrowDirection::Up {
            (0..rows).rev().find(filled)?
        } else {
            (0..rows).find(filled)?
        };
        let (column, target) = if direction == ArrowDirection::Left {
            self.row_members(list, row).enumerate().last()?
        } else {
            (0, self.row_members(list, row).next()?)
        };
        if self.accepts(target) {
            return Some(target);
        }
        let onward = if direction == ArrowDirection::Up {
            ArrowDirection::Up
        } else {
            ArrowDirection::Down
        };
        self.row_after(list, row, column, onward)
    }

    fn row_after(
        &self,
        list: usize,
        mut row: usize,
        column: usize,
        direction: ArrowDirection,
    ) -> Option<usize> {
        let rows = self.list_rows(list);
        loop {
            row = if direction == ArrowDirection::Up {
                row.checked_sub(1)?
            } else {
                row.checked_add(1).filter(|next| *next < rows)?
            };
            let Some(last) = self.row_members(list, row).count().checked_sub(1) else {
                continue;
            };
            let target = self.row_members(list, row).nth(column.min(last))?;
            if self.accepts(target) {
                return Some(target);
            }
        }
    }

    fn screen_arrow(
        &mut self,
        from: Option<GuiRect>,
        exclude: Option<usize>,
        direction: ArrowDirection,
        events: &mut Vec<WidgetEvent>,
    ) {
        let candidates = self
            .widgets
            .iter()
            .enumerate()
            .filter(move |(index, _)| Some(*index) != exclude)
            .filter_map(|(index, widget)| self.screen_candidate(index, widget, direction));
        if let Some(target) = arrow_target(candidates, from, self.screen, direction) {
            self.enter(target, direction, events);
        }
    }

    fn screen_candidate(
        &self,
        index: usize,
        widget: &Widget,
        direction: ArrowDirection,
    ) -> Option<(usize, GuiRect)> {
        if !self.accepts(index) {
            return None;
        }
        if let Some(member) = self.member(widget) {
            return matches!(member.widget.kind, WidgetKind::ScrollPanel(_))
                .then(|| (index, widget.rect.shifted_up(member.area.shift())));
        }
        let candidate = match &widget.kind {
            WidgetKind::WidgetList(_) => self.list_entry(index, direction).is_some(),
            WidgetKind::ScrollPanel(_) => false,
            WidgetKind::SelectionList(list) => list.rows() > 0,
            _ => true,
        };
        candidate.then_some((index, widget.rect))
    }

    fn enter(&mut self, target: usize, direction: ArrowDirection, events: &mut Vec<WidgetEvent>) {
        match self.widgets.get(target).map(|widget| &widget.kind) {
            Some(WidgetKind::SelectionList(list)) => {
                let last = list.rows().checked_sub(1);
                let row = list.selected().or(if direction == ArrowDirection::Up {
                    last
                } else {
                    last.map(|_| 0)
                });
                self.focus(Some(target), events);
                self.select(target, row, events);
            }
            Some(WidgetKind::WidgetList(_)) => {
                let member = self.list_entry(target, direction);
                self.focus(Some(member.unwrap_or(target)), events);
            }
            _ => self.focus(Some(target), events),
        }
    }

    fn reveal(&mut self, index: usize) {
        let keyboard = self.input.device().is_keyboard();
        let Some(widget) = self.widgets.get(index) else {
            return;
        };
        let Some(member) = self.member(widget) else {
            return;
        };
        let target = match &member.widget.kind {
            WidgetKind::WidgetList(list) => {
                list.row_rect(member.area.rect, member.row)
                    .map(|row| ScrollMotion::RevealRow {
                        top: row.y,
                        bottom: row.bottom(),
                        keyboard,
                    })
            }
            _ => Some(ScrollMotion::RevealWidget {
                top: widget.rect.y,
                bottom: widget.rect.bottom(),
                keyboard,
            }),
        };
        let area = member.index;
        if let Some(target) = target
            && let Some(area) = self.widgets.get_mut(area)
        {
            area.kind.scroll(area.rect, target);
        }
    }

    pub(crate) fn focus(&mut self, index: Option<usize>, events: &mut Vec<WidgetEvent>) {
        if let Some(index) = index {
            self.reveal(index);
        }
        let keeps_focus = self
            .focused
            .and_then(|focused| self.edit_box(focused))
            .is_some_and(EditBox::keeps_focus);
        if index == self.focused || (index.is_none() && keeps_focus) {
            return;
        }
        self.focused = index;
        let slider = index
            .and_then(|index| self.widgets.get(index))
            .is_some_and(|widget| matches!(widget.kind, WidgetKind::Slider(_)));
        self.change_mode =
            slider && matches!(self.input.device(), InputDevice::Mouse | InputDevice::Tab);
        events.push(WidgetEvent::FocusChanged {
            focused: self.focused(),
        });
    }

    fn tab_bar_uses(
        &mut self,
        key: GuiKey,
        modifiers: KeyModifiers,
        events: &mut Vec<WidgetEvent>,
    ) -> bool {
        if !modifiers.control {
            return false;
        }
        let Some(index) = self
            .widgets
            .iter()
            .position(|widget| matches!(widget.kind, WidgetKind::TabBar(_)) && widget.visible)
        else {
            return false;
        };
        let input = match key {
            GuiKey::Digit(digit) if digit <= 9 => TabInput::Digit(digit),
            GuiKey::Tab if modifiers.shift => TabInput::Cycle(TabDirection::Backward),
            GuiKey::Tab => TabInput::Cycle(TabDirection::Forward),
            _ => return false,
        };
        self.set_tab(index, input, events);
        true
    }

    pub(crate) fn set_tab(
        &mut self,
        index: usize,
        input: TabInput,
        events: &mut Vec<WidgetEvent>,
    ) -> TabOutcome {
        let Some(widget) = self.widgets.get_mut(index) else {
            return TabOutcome::Missed;
        };
        let (id, rect) = (widget.id(), widget.rect);
        let WidgetKind::TabBar(bar) = &mut widget.kind else {
            return TabOutcome::Missed;
        };
        let outcome = bar.apply(rect, input);
        if let TabOutcome::Changed(tab) = outcome {
            events.push(WidgetEvent::TabChanged { widget: id, tab });
        }
        outcome
    }

    fn focused_widget_uses(
        &mut self,
        key: GuiKey,
        modifiers: KeyModifiers,
        now_ms: u64,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) -> bool {
        let Some(widget) = self.focused.and_then(|index| self.widgets.get_mut(index)) else {
            return false;
        };
        if !widget.takes_input() {
            return false;
        }
        let (id, rect) = (widget.id(), widget.rect);
        if let WidgetKind::SelectionList(list) = &widget.kind {
            let row = list
                .selected()
                .filter(|_| matches!(key, GuiKey::Enter | GuiKey::NumpadEnter));
            if let Some(row) = row {
                events.push(WidgetEvent::RowActivated { widget: id, row });
            }
            return row.is_some();
        }
        if let WidgetKind::Slider(slider) = &mut widget.kind {
            if key.is_activation() {
                self.change_mode = !self.change_mode;
                return true;
            }
            let step = match key {
                GuiKey::Left => SliderStep::Down,
                GuiKey::Right => SliderStep::Up,
                _ => return false,
            };
            if self.change_mode {
                events.extend(slider.apply(id, rect, SliderInput::Step { step, now_ms }));
            }
            return self.change_mode;
        }
        if let WidgetKind::EditBox(edit) = &mut widget.kind {
            let changed = if edit.is_editing() {
                let Some(command) = key.edit(modifiers) else {
                    return false;
                };
                edit.apply(command) == Edited::Text
            } else if key.is_activation() {
                edit.begin_editing();
                false
            } else {
                return false;
            };
            edit.scroll(rect, width);
            if changed {
                events.push(WidgetEvent::ValueChanged { widget: id });
            }
            return true;
        }
        key.is_activation() && activate(widget, modifiers, events)
    }

    pub(crate) fn settle_focus(&mut self, before: Option<usize>, now_ms: u64, entry: FocusEntry) {
        if before == self.focused {
            return;
        }
        if let Some(edit) = before.and_then(|index| self.edit_box_mut(index)) {
            edit.blur();
        }
        if let Some(edit) = self.focused.and_then(|index| self.edit_box_mut(index)) {
            match entry {
                FocusEntry::Edit => edit.focus(now_ms),
                FocusEntry::Browse => edit.focus_without_editing(now_ms),
            }
        }
    }
}

pub const DOUBLE_CLICK_MS: u64 = 250;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Click {
    x: f64,
    modifiers: KeyModifiers,
    now_ms: u64,
    double: bool,
}

impl Widgets {
    pub fn mouse_move(&mut self, mouse: GuiPoint) {
        self.input.move_mouse(mouse);
    }

    pub fn mouse_press(
        &mut self,
        press: PointerPress,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        let PointerPress {
            x,
            y,
            button,
            modifiers,
            now_ms,
        } = press;
        self.input.set_device(InputDevice::Mouse);
        let double = self.last_press.is_some_and(|press| {
            press.button == button && now_ms.saturating_sub(press.at_ms) <= DOUBLE_CLICK_MS
        });
        self.last_press = Some(Press {
            button,
            at_ms: now_ms,
        });
        if button != PointerButton::Left {
            return;
        }
        let before = self.focused;
        let click = Click {
            x,
            modifiers,
            now_ms,
            double,
        };
        self.press(y, click, width, events);
        self.settle_focus(before, now_ms, FocusEntry::Edit);
    }

    fn press(
        &mut self,
        y: f64,
        click: Click,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        let x = click.x;
        let Some(index) = self.top_level_under(x, y) else {
            return;
        };
        let Some(widget) = self.widgets.get(index) else {
            return;
        };
        if matches!(widget.kind, WidgetKind::TabBar(_)) {
            if self.set_tab(index, TabInput::Press { x }, events) != TabOutcome::Missed {
                self.focus(Some(index), events);
            }
            return;
        }
        let Some(area) = widget.kind.scroll_area(widget.rect) else {
            self.press_widget(index, click, width, events);
            return;
        };
        if area.on_scrollbar(x, y) {
            self.focus(Some(index), events);
            self.drag = Drag::Scrollbar {
                area: index,
                last_y: y,
            };
            return;
        }
        if let WidgetKind::SelectionList(list) = &widget.kind {
            let id = widget.id();
            let Some(row) = list.row_under(widget.rect, x, y) else {
                return;
            };
            self.select(index, Some(row), events);
            self.focus(Some(index), events);
            if click.double {
                events.push(WidgetEvent::RowActivated { widget: id, row });
            }
            self.drag = Drag::Widget;
        } else if let Some(member) = self.member_under(index, x, y) {
            self.press_widget(member, click, width, events);
        }
    }

    pub fn mouse_drag(
        &mut self,
        x: f64,
        now_ms: u64,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        match self.drag {
            Drag::None => {}
            Drag::Widget => {
                let Some(widget) = self.focused.and_then(|index| self.widgets.get_mut(index))
                else {
                    return;
                };
                let (id, rect) = (widget.id(), widget.rect);
                match &mut widget.kind {
                    WidgetKind::Slider(slider) => {
                        events.extend(slider.apply(id, rect, SliderInput::Pointer { x, now_ms }));
                    }
                    WidgetKind::EditBox(edit) => edit.drag(rect, x, width),
                    _ => {}
                }
            }
            Drag::Scrollbar { area, last_y } => {
                let y = f64::from(self.input.mouse().y);
                self.drag = Drag::Scrollbar { area, last_y: y };
                if let Some(widget) = self.widgets.get_mut(area) {
                    widget
                        .kind
                        .scroll(widget.rect, ScrollMotion::Drag { y, dy: y - last_y });
                }
            }
        }
    }

    pub fn mouse_release(&mut self, button: PointerButton) {
        if button != PointerButton::Left {
            return;
        }
        if self.drag == Drag::Widget
            && let Some(widget) = self.focused.and_then(|index| self.widgets.get_mut(index))
        {
            let (id, rect) = (widget.id(), widget.rect);
            if let WidgetKind::Slider(slider) = &mut widget.kind {
                slider.apply(id, rect, SliderInput::Release);
            }
        }
        self.drag = Drag::None;
    }

    pub fn mouse_wheel(&mut self, x: f64, y: f64, down: f64, events: &mut Vec<WidgetEvent>) {
        self.input.set_device(InputDevice::Mouse);
        let Some(widget) = self
            .top_level_under(x, y)
            .and_then(|index| self.widgets.get_mut(index))
        else {
            return;
        };
        if widget.kind.scroll_area(widget.rect).is_some() {
            widget.kind.scroll(widget.rect, ScrollMotion::Wheel(down));
            return;
        }
        let id = widget.id();
        if let WidgetKind::CycleButton(cycle) = &mut widget.kind {
            if down > 0.0 {
                cycle.select_previous();
            } else if down < 0.0 {
                cycle.select_next();
            } else {
                return;
            }
            events.push(WidgetEvent::ValueChanged { widget: id });
        }
    }

    fn top_level_under(&self, x: f64, y: f64) -> Option<usize> {
        self.widgets
            .iter()
            .position(|widget| self.member(widget).is_none() && widget.is_under(x, y, 0))
    }

    fn member_under(&self, area: usize, x: f64, y: f64) -> Option<usize> {
        let area_widget = self.widgets.get(area)?;
        let row = match &area_widget.kind {
            WidgetKind::WidgetList(list) => Some(list.row_under(area_widget.rect, x, y)?),
            _ => None,
        };
        let shift = area_widget.kind.scroll_area(area_widget.rect)?.shift();
        self.members(area).find(|index| {
            self.widgets.get(*index).is_some_and(|widget| {
                row.is_none_or(|row| widget.area.is_some_and(|slot| slot.row == row))
                    && self.placement(widget) != WidgetPlacement::Hidden
                    && self.accepts(*index)
                    && widget.is_under(x, y, shift)
            })
        })
    }

    fn press_widget(
        &mut self,
        index: usize,
        click: Click,
        width: &impl Fn(&str) -> i32,
        events: &mut Vec<WidgetEvent>,
    ) {
        if let Some(widget) = self.widgets.get_mut(index) {
            let (id, rect) = (widget.id(), widget.rect);
            if let WidgetKind::Slider(slider) = &mut widget.kind {
                let input = SliderInput::Pointer {
                    x: click.x,
                    now_ms: click.now_ms,
                };
                events.extend(slider.apply(id, rect, input));
            } else if let WidgetKind::EditBox(edit) = &mut widget.kind {
                if click.double {
                    edit.select_word(rect, click.x, width);
                } else {
                    let anchor = if click.modifiers.shift {
                        Anchor::Keep
                    } else {
                        Anchor::Move
                    };
                    edit.click(rect, click.x, anchor, width);
                }
            } else {
                activate(widget, click.modifiers, events);
            }
        }
        self.focus(Some(index), events);
        self.drag = Drag::Widget;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WidgetPushError {
    IdTaken(WidgetId),
    ContainerInArea(WidgetId),
}

impl fmt::Display for WidgetPushError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IdTaken(id) => write!(
                formatter,
                "the screen already has a widget with the id {}",
                id.0
            ),
            Self::ContainerInArea(id) => write!(
                formatter,
                "the widget {} is a scroll container and cannot be a member of a scroll area",
                id.0
            ),
        }
    }
}

impl Error for WidgetPushError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerPress {
    pub x: f64,
    pub y: f64,
    pub button: PointerButton,
    pub modifiers: KeyModifiers,
    pub now_ms: u64,
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabSprite {
    pub current: bool,
    pub highlighted: bool,
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerShape {
    #[default]
    Normal,
    Hand,
    ResizeHorizontal,
    ResizeVertical,
    NotAllowed,
    Text,
}
