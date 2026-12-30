use bevy::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, local_dimensions};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_volume::BlockVolume;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EyeInWater(pub bool);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EyeInWaterSystems;

pub(crate) fn probe_eye_in_water(
    blocks: Res<Blocks>,
    store: Res<ColumnStore>,
    player: Single<
        (
            &PhysicsTransform,
            Option<&LocalMotion>,
            Option<&Attributes>,
            &mut EyeInWater,
        ),
        With<LocalPlayer>,
    >,
) {
    let (transform, motion, attributes, mut eye_in_water) = player.into_inner();
    let dimensions = local_dimensions(motion, attributes);
    let eye = dimensions.eye(transform.translation);
    eye_in_water.set_if_neq(EyeInWater(eyes_in_water(
        &blocks,
        eye,
        dimensions.width,
        |pos| store.block(pos).ok(),
    )));
}
