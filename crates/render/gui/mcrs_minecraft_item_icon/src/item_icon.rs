use mcrs_minecraft_item_model::model_id::ModelId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IconLayer {
    pub model: ModelId,
    pub tints: [u32; IconLayer::MAX_TINTS],
}

impl IconLayer {
    pub const MAX_TINTS: usize = 4;
    pub(crate) const UNTINTED: u32 = 0xFFFF_FFFF;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemIcon {
    pub(crate) layers: [Option<IconLayer>; ItemIcon::MAX_LAYERS],
    pub(crate) foil: bool,
}

impl ItemIcon {
    pub const MAX_LAYERS: usize = 4;

    pub fn layers(&self) -> impl Iterator<Item = &IconLayer> {
        self.layers.iter().flatten()
    }

    #[must_use]
    pub const fn foil(&self) -> bool {
        self.foil
    }
}
