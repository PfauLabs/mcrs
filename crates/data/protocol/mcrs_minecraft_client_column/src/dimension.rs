use mcrs_minecraft_volume::ColumnLayout;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Dimension {
    pub name: String,
    pub extent: ColumnLayout,
    pub sky_light: bool,
}

impl From<ColumnLayout> for Dimension {
    fn from(extent: ColumnLayout) -> Self {
        Dimension {
            name: String::new(),
            extent,
            sky_light: true,
        }
    }
}
