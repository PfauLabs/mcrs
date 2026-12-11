use crate::QuickCraftKind;
use crate::QuickCraftStage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickCraftButton {
    pub kind: QuickCraftKind,
    pub stage: QuickCraftStage,
}

impl TryFrom<u8> for QuickCraftButton {
    type Error = u8;

    fn try_from(button: u8) -> Result<Self, u8> {
        let kind = match button >> 2 & 3 {
            0 => QuickCraftKind::Split,
            1 => QuickCraftKind::Single,
            2 => QuickCraftKind::Full,
            _ => return Err(button),
        };
        let stage = match button & 3 {
            0 => QuickCraftStage::Header,
            1 => QuickCraftStage::Slot,
            2 => QuickCraftStage::End,
            _ => return Err(button),
        };
        Ok(QuickCraftButton { kind, stage })
    }
}

impl From<QuickCraftButton> for u8 {
    fn from(button: QuickCraftButton) -> u8 {
        button.stage as u8 & 3 | (button.kind as u8 & 3) << 2
    }
}
