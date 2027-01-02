use mcrs_minecraft_gui_geometry::GuiPoint;

const MOUSE_TAKEOVER_DISTANCE: i64 = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuiInput {
    device: InputDevice,
    anchor: GuiPoint,
    mouse: GuiPoint,
}

impl GuiInput {
    #[must_use]
    pub const fn new(mouse: GuiPoint) -> Self {
        Self {
            device: InputDevice::None,
            anchor: mouse,
            mouse,
        }
    }

    #[must_use]
    pub const fn device(self) -> InputDevice {
        self.device
    }

    #[must_use]
    pub const fn mouse(self) -> GuiPoint {
        self.mouse
    }

    pub(crate) fn set_device(&mut self, device: InputDevice) {
        if self.device != device {
            self.device = device;
            self.anchor = self.mouse;
        }
    }

    pub(crate) fn move_mouse(&mut self, mouse: GuiPoint) {
        self.mouse = mouse;
        let across = i64::from(mouse.x) - i64::from(self.anchor.x);
        let down = i64::from(mouse.y) - i64::from(self.anchor.y);
        let squared = across * across + down * down;
        if squared > MOUSE_TAKEOVER_DISTANCE * MOUSE_TAKEOVER_DISTANCE {
            self.set_device(InputDevice::Mouse);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputDevice {
    #[default]
    None,
    Mouse,
    Tab,
    Arrow,
    Activation,
}

impl InputDevice {
    #[must_use]
    pub(crate) const fn is_keyboard(self) -> bool {
        matches!(self, Self::Tab | Self::Arrow | Self::Activation)
    }
}
