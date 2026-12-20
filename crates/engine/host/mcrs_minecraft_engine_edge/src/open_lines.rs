use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_channel::{CommandCompleted, LineEnded, LineId};
use rustc_hash::FxHashMap;

#[derive(Resource, Default)]
struct OpenLines(FxHashMap<LineId, usize>);

pub(crate) fn settle(world: &mut World, ended: LineEnded) {
    let mut open_lines = world.get_resource_or_init::<OpenLines>();
    let open = open_lines.0.entry(ended.line).or_insert(1);
    *open = open.saturating_sub(1).saturating_add(ended.handoffs);
    if *open > 0 {
        return;
    }
    open_lines.0.remove(&ended.line);
    if let Some(mut completed) = world.get_resource_mut::<Messages<CommandCompleted>>() {
        completed.write(CommandCompleted {
            output: ended.output,
        });
    }
}
