use crate::ButtonBinding;
use crate::ClickInput;
use crate::ClickKind;
use crate::Clicked;
use crate::EntryPress;
use crate::Gesture;
use crate::StackPresence;

const LEFT_BUTTON: u8 = 0;
const RIGHT_BUTTON: u8 = 1;
const OFFHAND_SWAP_BUTTON: u8 = 40;
const HOTBAR_KEYS: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub kind: ClickKind,
    pub button: u8,
    pub clicked: Clicked,
}

impl Click {
    #[must_use]
    pub fn from_input(clicked: Clicked, input: ClickInput) -> Option<Self> {
        let click = |kind, button| {
            Some(Self {
                kind,
                button,
                clicked,
            })
        };
        match input.gesture {
            Gesture::Press { button, binding } => {
                if input.cursor == StackPresence::Stack || clicked == Clicked::Nowhere {
                    return None;
                }
                if binding == ButtonBinding::PickItem && input.creative {
                    return click(ClickKind::Clone, button);
                }
                if button != LEFT_BUTTON && button != RIGHT_BUTTON {
                    return None;
                }
                match clicked {
                    Clicked::Outside => click(ClickKind::Throw, button),
                    _ if input.shift => click(ClickKind::QuickMove, button),
                    _ => click(ClickKind::PickUp, button),
                }
            }
            Gesture::Release { button, binding } => {
                if input.cursor == StackPresence::Empty {
                    return None;
                }
                match clicked {
                    _ if binding == ButtonBinding::PickItem => click(ClickKind::Clone, button),
                    Clicked::Outside => click(ClickKind::PickUp, button),
                    _ if input.shift => click(ClickKind::QuickMove, button),
                    _ => click(ClickKind::PickUp, button),
                }
            }
            Gesture::HotbarKey(key) => match key.checked_sub(1) {
                Some(button) if button < HOTBAR_KEYS => Self::swap(clicked, input, button),
                _ => None,
            },
            Gesture::OffhandKey => Self::swap(clicked, input, OFFHAND_SWAP_BUTTON),
            Gesture::DropKey => {
                let button = if input.control {
                    RIGHT_BUTTON
                } else {
                    LEFT_BUTTON
                };
                Self::on_target_stack(clicked, input, ClickKind::Throw, button)
            }
            Gesture::PickKey if input.creative => {
                Self::on_target_stack(clicked, input, ClickKind::Clone, LEFT_BUTTON)
            }
            Gesture::PickKey => None,
        }
    }

    #[must_use]
    pub fn entry_press(self) -> Option<EntryPress> {
        match (self.kind, self.button) {
            (ClickKind::PickUp, LEFT_BUTTON) => Some(EntryPress::Primary),
            (ClickKind::PickUp, RIGHT_BUTTON) => Some(EntryPress::Secondary),
            (ClickKind::QuickMove, LEFT_BUTTON) => Some(EntryPress::ShiftPrimary),
            (ClickKind::QuickMove, RIGHT_BUTTON) => Some(EntryPress::ShiftSecondary),
            (ClickKind::Swap, OFFHAND_SWAP_BUTTON) => Some(EntryPress::OffHandKey),
            (ClickKind::Swap, slot) if slot < HOTBAR_KEYS => Some(EntryPress::HotbarKey { slot }),
            (ClickKind::Throw, LEFT_BUTTON) => Some(EntryPress::DropOneKey),
            (ClickKind::Throw, _) => Some(EntryPress::DropStackKey),
            (ClickKind::Clone, _) => Some(EntryPress::PickItem),
            (
                ClickKind::PickUp
                | ClickKind::QuickMove
                | ClickKind::Swap
                | ClickKind::Drag
                | ClickKind::PickUpAll,
                _,
            ) => None,
        }
    }

    fn swap(clicked: Clicked, input: ClickInput, button: u8) -> Option<Self> {
        match clicked {
            Clicked::Entry(_) if input.cursor == StackPresence::Empty => Some(Self {
                kind: ClickKind::Swap,
                button,
                clicked,
            }),
            _ => None,
        }
    }

    fn on_target_stack(
        clicked: Clicked,
        input: ClickInput,
        kind: ClickKind,
        button: u8,
    ) -> Option<Self> {
        match clicked {
            Clicked::Entry(_) if input.target == StackPresence::Stack => Some(Self {
                kind,
                button,
                clicked,
            }),
            _ => None,
        }
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for Click {
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        self.clicked
            .index()
            .ok_or_else(|| {
                mcrs_minecraft_wire::Error::invalid(
                    "the clicked entry is past the largest slot index",
                )
            })?
            .encode(out)?;
        self.button.encode(out)?;
        self.kind.encode(out)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Decode<'_> for Click {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let clicked = Clicked::from(i16::decode(r)?);
        let button = u8::decode(r)?;
        let kind = ClickKind::decode(r)?;
        Ok(Self {
            kind,
            button,
            clicked,
        })
    }
}
