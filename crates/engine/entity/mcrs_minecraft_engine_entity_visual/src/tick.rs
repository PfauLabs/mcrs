use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_entity_visual::{
    Age, ClientEntity, Living, Motion, PlayerPoseTicks, ServerTicking, SyncedData, tick_entity,
};
use mcrs_voxel::ColumnPos;

use crate::ticking_area::TickingArea;

#[must_use]
pub fn in_ticking_area<A: TickingArea>(area: Option<&A>, position: DVec3) -> bool {
    let column = ColumnPos::new(
        (position.x.floor() as i32) >> 4,
        (position.z.floor() as i32) >> 4,
    );
    area.is_none_or(|area| area.holds(column))
}

#[must_use]
pub fn ticked(age: &Ref<Age>) -> bool {
    age.is_changed() && age.0 > 0
}

pub(crate) fn tick_entities<A: TickingArea>(
    area: Option<Res<A>>,
    ticking: Res<ServerTicking>,
    mut entities: Query<(
        &ClientEntity,
        &mut Motion,
        &mut Age,
        Option<&mut Living>,
        &SyncedData,
        Option<&mut PlayerPoseTicks>,
    )>,
) {
    for (entity, mut motion, mut age, living, data, pose_ticks) in &mut entities {
        if !in_ticking_area(area.as_deref(), motion.current.position) {
            continue;
        }
        tick_entity(
            entity,
            &mut motion,
            &mut age,
            living.map(Mut::into_inner),
            data,
            ticking.tick_speed(),
        );
        if let Some(mut pose_ticks) = pose_ticks
            && in_ticking_area(area.as_deref(), motion.current.position)
        {
            pose_ticks.advance(data);
        }
    }
}

pub(crate) fn run_world_ticks(ticking: Res<ServerTicking>) -> bool {
    ticking.runs()
}

pub(crate) fn consume_step(mut ticking: ResMut<ServerTicking>) {
    if ticking.frozen && ticking.steps > 0 {
        ticking.steps -= 1;
    }
}
