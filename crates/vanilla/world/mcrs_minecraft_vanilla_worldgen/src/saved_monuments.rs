use bevy_app::{FixedUpdate, SubApp};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Query, Res, ResMut, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_minecraft_anvil::ChunkStructures;
use mcrs_minecraft_engine_columns::{
    PendingColumnFacts, SectionEdits, StoredColumnLandSet, TakenFromStore,
};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_structure_piece::piece::SavedPiece;
use mcrs_minecraft_worldgen_structure::piece_nbt::rebuild_monument_rooms;
use mcrs_voxel::{ColumnPos, SectionPos};
use tracing::warn;

pub(crate) fn build_monument_world(
    _host: &World,
    _build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) {
    sub_app.add_systems(
        FixedUpdate,
        rebuild_saved_monument_rooms
            .in_set(TickSet::DomainInput)
            .after(StoredColumnLandSet)
            .run_if(|landed: Option<Res<PendingColumnFacts>>| {
                landed.is_some_and(|landed| !landed.0.is_empty())
            }),
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "rebuilds the rooms of a saved ocean monument only for a column that lands from the store with empty rooms"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
pub(crate) fn rebuild_saved_monument_rooms(
    seed: Res<WorldSeed>,
    mut landed: ResMut<PendingColumnFacts>,
    mut sections: Query<(&SectionPos, &mut SectionEdits), With<TakenFromStore>>,
) {
    for (&(_, column), (structures, _)) in &mut landed.0 {
        if !rebuild_rooms(&mut structures.0, column, seed.0 as i64) {
            continue;
        }
        let section = sections
            .iter_mut()
            .find_map(|(&pos, edits)| (ColumnPos::from(pos) == column).then_some(edits));
        if let Some(mut edits) = section {
            edits.set_if_neq(SectionEdits::Unsaved);
        } else {
            warn!(
                ?column,
                "a rebuilt monument column has no stored section to mark"
            );
        }
    }
}

pub(crate) fn rebuild_rooms(
    structures: &mut ChunkStructures,
    column: ColumnPos,
    seed: i64,
) -> bool {
    let mut rebuilt = false;
    for start in structures.starts.values_mut() {
        for piece in &mut start.pieces {
            if let SavedPiece::OceanMonumentBuilding(tag) = piece
                && tag.rooms.is_empty()
            {
                rebuilt |= rebuild_monument_rooms(seed, column, tag);
            }
        }
    }
    rebuilt
}

#[cfg(test)]
mod tests {
    use super::{rebuild_rooms, rebuild_saved_monument_rooms};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use mcrs_minecraft_anvil::{ChunkStructures, StructureStart};
    use mcrs_minecraft_engine_columns::{
        ColumnRecord, ColumnStructures, PendingColumnFacts, SectionEdits, TakenFromStore,
    };
    use mcrs_minecraft_random::WorldSeed;
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_structure_piece::piece::{MonumentBuildingTag, SavedPiece};
    use mcrs_minecraft_worldgen_generator_fixtures::ladder::structure_dimension;
    use mcrs_voxel::{ColumnPos, SectionPos};

    fn generated_monument() -> (ColumnPos, i64, ChunkStructures) {
        let dim = structure_dimension("minecraft:monument", "minecraft:deep_frozen_ocean");
        let index = &*dim.ctx.structures;
        let name = ResourceLocationBuf::minecraft("monument").unwrap();
        let id = index
            .structure_named(&name)
            .expect("the monument is a structure");
        let start = index
            .start_of(dim.centre, id)
            .expect("the monument starts at the centre");
        let context = index.piece_context(id);
        let pieces = start
            .pieces
            .iter()
            .map(|piece| context.saved::<mcrs_minecraft_nbt::Error>(piece).unwrap())
            .collect();
        let mut structures = ChunkStructures::default();
        structures.starts.insert(
            name,
            StructureStart {
                references: 0,
                pieces,
            },
        );
        let seed = dim.ctx.terrain.terrain.router.world_seed as i64;
        (dim.centre, seed, structures)
    }

    fn monument(structures: &ChunkStructures) -> Option<MonumentBuildingTag> {
        structures
            .starts
            .values()
            .flat_map(|start| start.pieces.iter())
            .find_map(|piece| match piece {
                SavedPiece::OceanMonumentBuilding(tag) => Some(tag.clone()),
                _ => None,
            })
    }

    fn without_rooms(structures: &ChunkStructures) -> ChunkStructures {
        let mut cleared = structures.clone();
        for start in cleared.starts.values_mut() {
            for piece in &mut start.pieces {
                if let SavedPiece::OceanMonumentBuilding(tag) = piece {
                    tag.rooms.clear();
                    tag.children.clear();
                }
            }
        }
        cleared
    }

    #[test]
    fn a_saved_monument_without_its_rooms_gets_the_generated_graph_from_the_seed_once() {
        let (column, seed, generated) = generated_monument();
        let expected = monument(&generated).expect("the start column holds the monument");
        assert!(!expected.rooms.is_empty() && !expected.children.is_empty());

        let mut saved = without_rooms(&generated);
        assert!(rebuild_rooms(&mut saved, column, seed));
        assert_eq!(monument(&saved), Some(expected));
        assert!(!rebuild_rooms(&mut saved, column, seed));

        let mut world = World::new();
        world.insert_resource(WorldSeed(seed as _));
        let owner = world.spawn_empty().id();
        let section = world
            .spawn((
                SectionPos::new(column.x, 0, column.z),
                TakenFromStore,
                SectionEdits::Saved,
            ))
            .id();
        let mut pending = PendingColumnFacts::default();
        pending.0.insert(
            (owner, column),
            (
                ColumnStructures(without_rooms(&generated)),
                ColumnRecord::default(),
            ),
        );
        world.insert_resource(pending);

        world.run_system_once(rebuild_saved_monument_rooms).unwrap();
        assert_eq!(
            world.get::<SectionEdits>(section),
            Some(&SectionEdits::Unsaved)
        );

        world.entity_mut(section).insert(SectionEdits::Saved);
        world.run_system_once(rebuild_saved_monument_rooms).unwrap();
        assert_eq!(
            world.get::<SectionEdits>(section),
            Some(&SectionEdits::Saved)
        );
    }
}
