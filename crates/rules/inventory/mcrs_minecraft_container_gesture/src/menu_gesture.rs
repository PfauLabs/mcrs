use crate::gesture_button::GestureButton;
use crate::menu_view::MenuView;
use crate::open_drag::OpenDrag;
use crate::press_kind::PressKind;
use crate::target_entry::TargetEntry;
use core::mem;
use core::time::Duration;
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_inventory_drag::DragKind;

const DOUBLE_CLICK: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub struct MenuGesture<S> {
    release: ReleaseRule,
    press: PressKind,
    last_press: Option<LastPress>,
    remembered: Option<S>,
}

impl<S> Default for MenuGesture<S> {
    fn default() -> Self {
        Self {
            release: ReleaseRule::default(),
            press: PressKind::default(),
            last_press: None,
            remembered: None,
        }
    }
}

impl<S> MenuGesture<S> {
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.open_drag().is_some()
    }

    pub fn skip_release(&mut self) {
        self.release = ReleaseRule::NoClick;
    }

    pub(crate) fn open_drag(&self) -> Option<OpenDrag> {
        match self.release {
            ReleaseRule::Drag(open) => Some(open),
            ReleaseRule::NoClick | ReleaseRule::Click => None,
        }
    }

    pub(crate) fn open_drag_mut(&mut self) -> Option<&mut OpenDrag> {
        match &mut self.release {
            ReleaseRule::Drag(open) => Some(open),
            ReleaseRule::NoClick | ReleaseRule::Click => None,
        }
    }

    pub(crate) fn take_release(&mut self) -> ReleaseRule {
        mem::replace(&mut self.release, ReleaseRule::Click)
    }

    pub(crate) fn is_double_press(&self) -> bool {
        self.press == PressKind::Double
    }

    pub(crate) fn end_press(
        &mut self,
        clicked_now: bool,
        drag: Option<DragKind>,
        button: GestureButton,
    ) {
        if self.is_dragging() {
            return;
        }
        self.release = match drag {
            _ if clicked_now => ReleaseRule::NoClick,
            Some(kind) => ReleaseRule::Drag(OpenDrag::new(kind, self.press, button)),
            None => ReleaseRule::Click,
        };
    }

    pub(crate) fn remember_quick_move<M: MenuView<Stack = S>>(
        &mut self,
        click: Click,
        menu: &mut M,
    ) {
        if click.kind == ClickKind::QuickMove
            && let Clicked::Entry(index) = click.clicked
        {
            self.remembered = menu.stack(index);
        }
    }

    pub(crate) fn quick_move_probe(&self) -> Option<S>
    where
        S: Clone,
    {
        self.remembered.clone()
    }

    pub(crate) fn take_press(&mut self, press: LastPress) {
        let double = self.last_press.is_some_and(|last| {
            press.at.saturating_sub(last.at) < DOUBLE_CLICK
                && last.button == press.button
                && last.target == press.target
        });
        self.press = if double {
            PressKind::Double
        } else {
            PressKind::Single
        };
        self.last_press = Some(press);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LastPress {
    pub(crate) button: GestureButton,
    pub(crate) target: Option<TargetEntry>,
    pub(crate) at: Duration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ReleaseRule {
    #[default]
    NoClick,
    Click,
    Drag(OpenDrag),
}
