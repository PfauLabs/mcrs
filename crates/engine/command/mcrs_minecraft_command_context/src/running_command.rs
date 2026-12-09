use crate::registrar::Handler;
use bevy_ecs::resource::Resource;
use mcrs_command::Chain;

#[derive(Resource, Default)]
pub struct RunningCommand {
    pub line: String,
    pub chain: Chain<Handler>,
}
