use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::{boat_passenger_in_water, entity_in_water};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_entity_motion_state::{MotionPass, StepOutcome, ticked};
use mcrs_minecraft_engine_entity_visual::HostOf;
use mcrs_minecraft_entity_kind::FluidTest;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    ClientEntity, DrawnAt, DrawnAtQuery, EntityFormQuery, KindTicks, Motion, entity_box, is_boat,
};
use mcrs_minecraft_entity_visual_frame::InWater;
use mcrs_minecraft_motion_state::{Age, Transform};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;

use crate::plugin::ClientEntityMotion;

pub struct InWaterPlugin;

impl Plugin for InWaterPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<ClientEntity, InWater>() {
            tracing::error!("a client entity does not require its water flag: {error}");
        }
        app.add_systems(
            FixedUpdate,
            probe_in_water
                .run_if(resource_exists::<ColumnStore>.and_then(resource_exists::<Blocks>))
                .after(ClientEntityMotion)
                .after(MotionPass),
        );
    }
}

fn probe_in_water(
    blocks: Res<Blocks>,
    store: Res<ColumnStore>,
    riding: Query<&Riding>,
    vehicles: Query<(&EntityType, &Transform, EntityFormQuery, &KindTicks)>,
    mut entities: Populated<
        (
            Entity,
            Ref<Age>,
            &EntityType,
            DrawnAtQuery,
            Option<&StepOutcome>,
            (EntityFormQuery, &KindTicks),
            Option<&HostOf>,
            &Motion,
            &mut InWater,
        ),
        With<ClientEntity>,
    >,
) {
    let read = |pos: BlockPos| store.block(pos).ok();
    for (entity, age, &kind, drawn_at, outcome, (form, ticks), host, motion, mut in_water) in
        &mut entities
    {
        let Some(test) = FluidTest::of(kind) else {
            continue;
        };
        let first_orb_tick = kind == EntityType::ExperienceOrb && age.get() == 1;
        if !ticked(&age) || first_orb_tick {
            continue;
        }
        let position = match (test, outcome) {
            (FluidTest::AfterMove, _) => DrawnAt::from(drawn_at).0.translation,
            (FluidTest::BeforeMove, Some(outcome)) => outcome.start,
            (FluidTest::BeforeMove, None) => motion.interpolation.stepped_position(),
        };
        let rider = host.map_or(entity, |host| host.0);
        let boat = riding
            .get(rider)
            .and_then(|vehicle| vehicles.get(vehicle.0))
            .ok()
            .filter(|&(&vehicle, ..)| is_boat(vehicle))
            .map(|(&vehicle, at, form, ticks)| {
                entity_box(vehicle, form.into(), ticks, at.translation)
            });
        let bounds = entity_box(kind, form.into(), ticks, position);
        let touches = match boat {
            Some(boat) => boat_passenger_in_water(
                &blocks,
                (bounds.min, bounds.max),
                (boat.min, boat.max),
                read,
            ),
            None => entity_in_water(&blocks, bounds.min, bounds.max, read),
        };
        in_water.set_if_neq(InWater(touches));
    }
}
