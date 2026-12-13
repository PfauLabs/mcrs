use crate::light_budget::LightBudget;
use mcrs_minecraft_light_engine::{
    epoch::{PublishedLight, SectionLight},
    world::Edit,
};
use mcrs_voxel::ColumnPos;

pub(crate) enum LightInput {
    Edits(Vec<Edit>),
    Players(Vec<ColumnPos>),
    AwaitColumns(Vec<ColumnPos>),
    LightBudget(LightBudget),
}

pub(crate) enum LightOutput {
    Relit(Vec<PublishedLight>),
    Settled(Vec<ColumnPos>),
    Lit(Vec<LitColumn>),
}

pub(crate) struct LitColumn {
    pub(crate) column: ColumnPos,
    pub(crate) sections: Vec<SectionLight>,
}
