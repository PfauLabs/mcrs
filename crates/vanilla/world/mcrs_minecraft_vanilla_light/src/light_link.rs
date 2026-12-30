use std::collections::vec_deque::Drain;

use bevy_ecs::resource::Resource;
use mcrs_engine_link::{Link, StageHost};
use mcrs_minecraft_engine_column_lifecycle::LoadCentres;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_light_engine::world::{Edit, LightWorld};

use crate::light_stage::LightStage;
use crate::light_stage_io::{LightInput, LightOutput};

#[derive(Resource)]
pub struct LightLink {
    link: Link<LightStage>,
    edits: Vec<Edit>,
    awaits: Vec<ColumnPos>,
}

impl LightLink {
    pub fn open<'a>(world: LightWorld, host: impl Into<StageHost<'a>>) -> Self {
        Self::new(Link::new(LightStage::new(world), host))
    }

    pub(crate) fn new(link: Link<LightStage>) -> Self {
        Self {
            link,
            edits: Vec::new(),
            awaits: Vec::new(),
        }
    }

    pub fn push(&mut self, edit: Edit) {
        self.edits.push(edit);
    }

    pub(crate) fn send_centres(&mut self, centres: &LoadCentres) {
        self.link
            .send(LightInput::Centres(centres.columns().to_vec()));
    }

    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.edits.is_empty() && self.awaits.is_empty() && self.link.is_answered()
    }

    pub async fn answered(&mut self) {
        self.link.answered().await;
    }

    pub(crate) fn send(&mut self, input: LightInput) {
        self.link.send(input);
    }

    pub(crate) fn await_columns(&mut self, columns: impl IntoIterator<Item = ColumnPos>) {
        self.awaits.extend(columns);
    }

    pub(crate) fn has_unsent(&self) -> bool {
        !self.edits.is_empty() || !self.awaits.is_empty()
    }

    pub(crate) fn send_edits(&mut self) {
        if !self.edits.is_empty() {
            let edits = std::mem::take(&mut self.edits);
            self.send(LightInput::Edits(edits));
        }
        if !self.awaits.is_empty() {
            let awaits = std::mem::take(&mut self.awaits);
            self.send(LightInput::AwaitColumns(awaits));
        }
    }

    pub(crate) fn has_replies(&self) -> bool {
        self.link.has_replies()
    }

    pub(crate) fn outputs(&mut self) -> Drain<'_, LightOutput> {
        self.link.outputs()
    }
}
