use bevy_app::App;
use bevy_app::Plugin;

use crate::RequestDrop;
use crate::RequestResult;
use crate::commit::RequestScratch;

#[derive(Clone, Copy, Default)]
pub struct CommitPlugin;

impl Plugin for CommitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RequestScratch>()
            .add_message::<RequestDrop>()
            .add_message::<RequestResult>();
    }
}
