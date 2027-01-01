use alloc::vec::Vec;
use core::time::Duration;

use mcrs_minecraft_container_click::{
    ButtonBinding, Click, ClickKind, Clicked, Gesture, StackPresence,
};
use mcrs_minecraft_inventory_drag::{DragKind, DragStage};

use crate::drag_preview::DragPreview;
use crate::gesture_button::GestureButton;
use crate::gesture_click::GestureClick;
use crate::gesture_hit::GestureHit;
use crate::menu_gesture::{LastPress, MenuGesture, ReleaseRule};
use crate::menu_view::MenuView;
use crate::modifiers::Modifiers;
use crate::open_drag::OpenDrag;
use crate::pointer_motion::PointerMotion;
use crate::press_kind::PressKind;
use crate::viewer::Viewer;

pub struct GestureFrame<'a, M: MenuView> {
    pub viewer: Viewer<M>,
    pub gesture: &'a mut MenuGesture<M::Stack>,
    pub sent: &'a mut Vec<GestureClick>,
}

impl<M: MenuView> GestureFrame<'_, M> {
    pub fn click(&mut self, hit: GestureHit, gesture: Gesture, modifiers: Modifiers) -> bool {
        let Some(clicked) = hit.clicked else {
            return false;
        };
        let input = self.viewer.input(gesture, hit, modifiers);
        let Some(click) = Click::from_input(clicked, input) else {
            return false;
        };
        if hit.menu_index().is_some() {
            self.remember_quick_move(click);
        }
        self.sent.push(GestureClick::Hit(click));
        true
    }

    pub fn follow_pointer(
        &mut self,
        hit: GestureHit,
        motion: PointerMotion,
        preview: &mut DragPreview,
    ) {
        preview.clear();
        let menu = &self.viewer.menu;
        if !menu.knows_drag_rules() {
            return;
        }
        let ReleaseRule::Drag(open) = &mut self.gesture.release else {
            return;
        };
        let prunes = open.entries.len() >= 2;
        for index in open.entries.iter() {
            match menu.stays_in_drag(index) {
                Some(entry) => preview.join(index, entry),
                None if prunes => open.entries.remove(index),
                None => {}
            }
        }
        if motion == PointerMotion::Moved
            && open.opened_by() == PressKind::Single
            && let Some(index) = hit.menu_index()
            && !open.entries.contains(index)
            && let Some(split) = menu.drag_split(open.kind(), open.entries.len())
            && (open.kind() == DragKind::Full || u32::from(split.count) > open.entries.len())
            && let Some(entry) = menu.joins_drag(index)
        {
            open.entries.insert(index);
            if open.entries.contains(index) {
                preview.join(index, entry);
            }
        }
    }

    pub fn project_preview(&self, preview: &mut DragPreview) {
        let Some(open) = self.gesture.open_drag() else {
            preview.clear();
            return;
        };
        preview.retain(|index| open.entries.contains(index));
        let split = self
            .viewer
            .menu
            .drag_split(open.kind(), preview.entry_count());
        match split {
            Some(split) => preview.split(split),
            None => preview.clear(),
        }
    }

    pub fn press(
        &mut self,
        button: GestureButton,
        at: Duration,
        hit: GestureHit,
        modifiers: Modifiers,
    ) {
        self.gesture.take_press(LastPress {
            button,
            target: hit.entry,
            at,
        });
        if button == GestureButton::LEFT && hit.takes_left_press {
            if self.gesture.open_drag().is_none() {
                self.gesture.skip_release();
            }
            return;
        }
        let gesture = Gesture::Press {
            button: button.number,
            binding: button.binding,
        };
        let input = self.viewer.input(gesture, hit, modifiers);
        let kind = if input.cursor == StackPresence::Empty
            || hit
                .clicked
                .is_none_or(|clicked| clicked == Clicked::Nowhere)
            || !hit.permits_drag
        {
            None
        } else if button == GestureButton::LEFT {
            Some(DragKind::Split)
        } else if button == GestureButton::RIGHT {
            Some(DragKind::Single)
        } else if button.binding == ButtonBinding::PickItem && input.creative {
            Some(DragKind::Full)
        } else {
            None
        };
        let clicked_now = self.click(hit, gesture, modifiers);
        if self.gesture.is_dragging() {
            return;
        }
        self.gesture.release = match kind {
            _ if clicked_now => ReleaseRule::NoClick,
            Some(kind) => ReleaseRule::Drag(OpenDrag::new(kind, self.gesture.press, button)),
            None => ReleaseRule::Click,
        };
    }

    pub fn release(&mut self, button: GestureButton, hit: GestureHit, modifiers: Modifiers) {
        let rule = self.gesture.release;
        if button == GestureButton::LEFT
            && self.gesture.press == PressKind::Double
            && self.double_release(hit, modifiers)
        {
            self.gesture.release = ReleaseRule::Click;
            return;
        }
        self.gesture.release = ReleaseRule::Click;
        match rule {
            ReleaseRule::Drag(open) if open.button() != button => self.gesture.skip_release(),
            ReleaseRule::Drag(open) if !open.entries.is_empty() => {
                self.end_drag(open);
            }
            ReleaseRule::Drag(_) | ReleaseRule::Click => {
                let gesture = Gesture::Release {
                    button: button.number,
                    binding: button.binding,
                };
                self.click(hit, gesture, modifiers);
            }
            ReleaseRule::NoClick => {}
        }
    }

    fn end_drag(&mut self, open: OpenDrag) {
        let drag = |stage, clicked| Click {
            kind: ClickKind::Drag,
            button: open.kind().button(stage),
            clicked,
        };
        self.sent
            .push(GestureClick::Menu(drag(DragStage::Start, Clicked::Outside)));
        for index in open.entries.iter() {
            let entry = drag(DragStage::Entry, Clicked::Entry(index));
            self.sent.push(GestureClick::Menu(entry));
        }
        self.sent
            .push(GestureClick::Menu(drag(DragStage::End, Clicked::Outside)));
    }

    fn double_release(&mut self, hit: GestureHit, modifiers: Modifiers) -> bool {
        let Some(target) = hit.menu_index() else {
            return false;
        };
        if !self.viewer.menu.permits_pick_up_all(target) {
            return false;
        }
        if !modifiers.shift {
            let pick_up_all = Click {
                kind: ClickKind::PickUpAll,
                button: 0,
                clicked: Clicked::Entry(target),
            };
            self.sent.push(GestureClick::Menu(pick_up_all));
            return true;
        }
        self.quick_move_alike(target);
        true
    }

    fn remember_quick_move(&mut self, click: Click) {
        if click.kind == ClickKind::QuickMove
            && let Clicked::Entry(index) = click.clicked
        {
            self.gesture.remembered = self.viewer.menu.stack(index);
        }
    }

    fn quick_move_alike(&mut self, target: u16) {
        let Some(mut probe) = self.gesture.remembered.clone() else {
            return;
        };
        for index in 0..self.viewer.menu.entry_count() {
            if self
                .viewer
                .menu
                .shift_double_click_moves(target, index, &mut probe)
            {
                let click = Click {
                    kind: ClickKind::QuickMove,
                    button: 0,
                    clicked: Clicked::Entry(index),
                };
                self.gesture.remembered = self.viewer.menu.stack(index);
                self.sent.push(GestureClick::Menu(click));
            }
        }
    }
}
