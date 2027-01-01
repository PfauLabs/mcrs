use crate::gesture_button::GestureButton;
use crate::open_drag::OpenDrag;
use crate::press_kind::PressKind;
use crate::target_entry::TargetEntry;
use core::time::Duration;

const DOUBLE_CLICK: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub struct MenuGesture<S> {
    pub(crate) release: ReleaseRule,
    pub(crate) press: PressKind,
    last_press: Option<LastPress>,
    pub(crate) remembered: Option<S>,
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
