use bevy_ecs::prelude::*;
use mcrs_minecraft_client_session::CurrentDimension;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionEnvironment;
use mcrs_minecraft_motion_state::LavaCurrent;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

pub(crate) fn enter_lava_current(
    event: On<Insert<CurrentDimension>>,
    current: Query<&CurrentDimension>,
    registries: Option<Res<CurrentRegistries>>,
    mut lava_current: ResMut<LavaCurrent>,
) {
    let (Ok(current), Some(registries)) = (current.get(event.entity), registries) else {
        return;
    };
    let Some(types) = registries.registry::<DimensionTypeFile>() else {
        return;
    };
    let Some(file) =
        Id::checked(current.dimension_type.number(), types.len()).and_then(|id| types.get(id))
    else {
        return;
    };
    let (dimension_type, environment) = file.split();
    let fast =
        DimensionEnvironment::of(&current.key, &dimension_type, &environment).has_fast_lava();
    lava_current.set_if_neq(if fast {
        LavaCurrent::Fast
    } else {
        LavaCurrent::Normal
    });
}
