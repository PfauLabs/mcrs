use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, World};
use bevy_ecs::schedule::Schedules;
use mcrs_minecraft_engine_bridge::DimInputsPlugin;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_channel::{RoutedInput, ToDim};
use mcrs_minecraft_engine_shared::InboundPlayerPacket;

pub fn route_inputs(world: &mut World) -> &Messages<RoutedInput> {
    let mut app = App::new();
    app.add_plugins(DimInputsPlugin);
    let mut route = app
        .world_mut()
        .resource_mut::<Schedules>()
        .remove(TickDimensions)
        .unwrap();
    world.init_resource::<Messages<RoutedInput>>();
    route.run(world);
    world.resource::<Messages<RoutedInput>>()
}

fn routed_to(world: &mut World, dim: Entity) -> impl Iterator<Item = &RoutedInput> {
    let messages = route_inputs(world);
    messages
        .iter_current_update_messages()
        .filter(move |input| input.dim == dim)
        .collect::<Vec<_>>()
        .into_iter()
}

pub fn routed_control(world: &mut World, dim: Entity) -> Vec<&ToDim> {
    routed_to(world, dim)
        .flat_map(|input| &input.control)
        .collect()
}

pub fn routed_serverbound(world: &mut World, dim: Entity) -> Vec<&InboundPlayerPacket> {
    routed_to(world, dim)
        .flat_map(|input| &input.serverbound)
        .collect()
}
