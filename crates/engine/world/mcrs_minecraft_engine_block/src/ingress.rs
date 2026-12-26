use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;

#[derive(Resource, Clone, Copy)]
pub(crate) struct BlockIngress(pub(crate) fn(&mut World));

pub fn run_block_ingress(world: &mut World) {
    if let Some(&BlockIngress(run)) = world.get_resource() {
        run(world);
    }
}
