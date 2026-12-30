use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_block::chest::Chest;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry, BlockStateFlags, Blocks};
use mcrs_minecraft_client_column_cache::{ClientSectionsPlugin, ColumnStore};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_section::{LargestEntity, SectionSearch};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::Sitting;
use mcrs_minecraft_entity_visual::{EntityFormQuery, KindTicks, entity_box};
use mcrs_minecraft_motion_state::Transform;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::frame_target::FrameTargetSystems;

const PORTALS: [&str; 3] = [
    "minecraft:nether_portal",
    "minecraft:end_portal",
    "minecraft:end_gateway",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SpectatorBlock {
    #[default]
    Other,
    Target,
    Chest(Option<OtherHalf>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OtherHalf {
    dx: i32,
    dz: i32,
    states: [BlockStateId; 2],
}

#[derive(Resource, Debug, Default)]
pub(crate) struct SpectatorBlocks(Vec<SpectatorBlock>);

pub struct SpectatorBlocksPlugin;

impl Plugin for SpectatorBlocksPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ClientSectionsPlugin>() {
            app.add_plugins(ClientSectionsPlugin);
        }
        app.init_resource::<SpectatorBlocks>().add_systems(
            PostUpdate,
            index_spectator_blocks
                .run_if(resource_exists_and_changed::<Blocks>)
                .before(FrameTargetSystems),
        );
    }
}

fn index_spectator_blocks(blocks: Res<Blocks>, mut table: ResMut<SpectatorBlocks>) {
    *table = SpectatorBlocks::of(&blocks.0);
}

type Cats = (
    &'static EntityType,
    (EntityFormQuery, &'static KindTicks),
    &'static Transform,
    &'static Sitting,
);

#[derive(SystemParam)]
pub struct SpectatorTargets<'w, 's> {
    table: Res<'w, SpectatorBlocks>,
    blocks: Option<Res<'w, Blocks>>,
    store: Option<Res<'w, ColumnStore>>,
    cats: Query<'w, 's, Cats>,
    search: SectionSearch<'w, 's>,
    largest: Res<'w, LargestEntity>,
}

impl SpectatorTargets<'_, '_> {
    #[must_use]
    pub fn is_target(&self, pos: BlockPos) -> bool {
        self.blocks
            .as_deref()
            .zip(self.store.as_deref())
            .is_some_and(|(blocks, store)| {
                self.table.is_target(
                    &blocks.0,
                    pos,
                    |at| store.block_or_air(at),
                    |at| sitting_cat_in_box_above(&self.cats, &self.search, *self.largest, at),
                )
            })
    }
}

impl SpectatorBlocks {
    fn of(definitions: &BlockDefinitions) -> Self {
        let mut states = vec![SpectatorBlock::Other; definitions.state_count()];
        for entry in definitions.blocks() {
            let portal = PORTALS.contains(&entry.identifier.as_str());
            for offset in 0..entry.state_count {
                let Some(state) = entry.state_at(offset) else {
                    continue;
                };
                if let Some(slot) = states.get_mut(state.index()) {
                    *slot = state_role(definitions, entry, state, portal);
                }
            }
        }
        SpectatorBlocks(states)
    }

    fn is_target(
        &self,
        definitions: &BlockDefinitions,
        pos: BlockPos,
        block_at: impl Fn(BlockPos) -> BlockStateId,
        sitting_cat_above: impl Fn(BlockPos) -> bool,
    ) -> bool {
        match self
            .0
            .get(block_at(pos).index())
            .copied()
            .unwrap_or_default()
        {
            SpectatorBlock::Other => false,
            SpectatorBlock::Target => true,
            SpectatorBlock::Chest(other) => {
                let blocked =
                    |at: BlockPos| lid_blocked(definitions, at, &block_at, &sitting_cat_above);
                !blocked(pos)
                    && !other.is_some_and(|half| {
                        let at = pos.offset(half.dx, 0, half.dz);
                        half.states.contains(&block_at(at)) && blocked(at)
                    })
            }
        }
    }
}

fn sitting_cat_in_box_above(
    cats: &Query<Cats>,
    search: &SectionSearch,
    largest: LargestEntity,
    pos: BlockPos,
) -> bool {
    let above = DVec3::new(f64::from(pos.x), f64::from(pos.y + 1), f64::from(pos.z));
    let lid_box = Aabb::new(above, above + DVec3::ONE);
    let (low, high) = largest.positions_touching(lid_box.min, lid_box.max);
    let mut found = false;
    search.entities_of_sections_in(low, high, |entity| {
        found |= cats
            .get(entity)
            .is_ok_and(|(&kind, (form, ticks), transform, sitting)| {
                kind == EntityType::Cat
                    && sitting.0
                    && entity_box(kind, form.into(), ticks, transform.translation)
                        .intersects(&lid_box)
            });
    });
    found
}

fn lid_blocked(
    definitions: &BlockDefinitions,
    pos: BlockPos,
    block_at: &impl Fn(BlockPos) -> BlockStateId,
    sitting_cat_above: &impl Fn(BlockPos) -> bool,
) -> bool {
    definitions
        .state(block_at(pos.offset(0, 1, 0)))
        .flags
        .contains(BlockStateFlags::REDSTONE_CONDUCTOR)
        || sitting_cat_above(pos)
}

fn other_half(entry: &BlockEntry, state: BlockStateId, chest: Chest) -> Option<OtherHalf> {
    let step = chest.partner_direction()?.normal();
    let other = entry.with_text(state, "type", chest.kind.other().name())?;
    Some(OtherHalf {
        dx: step.x,
        dz: step.z,
        states: ["false", "true"].map(|water| {
            entry
                .with_text(other, "waterlogged", water)
                .unwrap_or(other)
        }),
    })
}

fn state_role(
    definitions: &BlockDefinitions,
    entry: &BlockEntry,
    state: BlockStateId,
    portal: bool,
) -> SpectatorBlock {
    if definitions
        .state(state)
        .flags
        .contains(BlockStateFlags::OPENS_MENU)
    {
        match Chest::of(entry, state) {
            Some(chest) => SpectatorBlock::Chest(other_half(entry, state, chest)),
            None => SpectatorBlock::Target,
        }
    } else if portal {
        SpectatorBlock::Target
    } else {
        SpectatorBlock::Other
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use mcrs_minecraft_registry_fixtures::{block_state, test_corpus};

    use super::*;
    use mcrs_minecraft_client_column::Column;
    use mcrs_minecraft_client_column_cache::ColumnChange;
    use mcrs_minecraft_client_session_fixtures::air_section;
    use mcrs_minecraft_entity_visual::ClientEntity;
    use mcrs_voxel::ColumnPos;
    use std::sync::Arc;

    #[test]
    fn chr_show_002_the_other_half_of_a_double_chest() {
        let definitions = &test_corpus().0;
        let table = SpectatorBlocks::of(definitions);
        let stone = definitions.default_state("minecraft:stone").unwrap();
        let air = definitions.default_state("minecraft:air").unwrap();
        let half = |facing: &str, kind: &str| {
            block_state("minecraft:chest", &[("facing", facing), ("type", kind)])
        };
        let at = BlockPos::new(0, 0, 0);
        #[rustfmt::skip]
        let cases = [
            ("north left, partner east", "north", "left", 1, 0, "right"),
            ("north right, partner west", "north", "right", -1, 0, "left"),
            ("south left, partner west", "south", "left", -1, 0, "right"),
            ("west left, partner north", "west", "left", 0, -1, "right"),
            ("east right, partner north", "east", "right", 0, -1, "left"),
            ("east left, partner south", "east", "left", 0, 1, "right"),
        ];
        for (name, facing, kind, dx, dz, other_kind) in cases {
            for (partner_blocked, expected) in [(true, false), (false, true)] {
                let own = half(facing, kind);
                let partner = half(facing, other_kind);
                let partner_at = at.offset(dx, 0, dz);
                let block_at = |pos: BlockPos| {
                    if pos == at {
                        own
                    } else if pos == partner_at {
                        partner
                    } else if pos == partner_at.offset(0, 1, 0) && partner_blocked {
                        stone
                    } else {
                        air
                    }
                };
                assert_eq!(
                    table.is_target(definitions, at, block_at, |_| false),
                    expected,
                    "{name}"
                );
            }
        }
        let wet = block_state(
            "minecraft:chest",
            &[
                ("facing", "north"),
                ("type", "right"),
                ("waterlogged", "true"),
            ],
        );
        let lone = half("north", "left");
        let block_at = |pos: BlockPos| match (pos.x, pos.y) {
            (0, 0) => lone,
            (1, 0) => wet,
            (1, 1) => stone,
            _ => air,
        };
        assert!(
            !table.is_target(definitions, at, block_at, |_| false),
            "water has no effect on the other half"
        );
        let wrong_facing = half("south", "right");
        let block_at = |pos: BlockPos| match (pos.x, pos.y) {
            (0, 0) => lone,
            (1, 0) => wrong_facing,
            (1, 1) => stone,
            _ => air,
        };
        assert!(
            table.is_target(definitions, at, block_at, |_| false),
            "a mismatched neighbour is no half"
        );
    }

    #[test]
    fn chr_show_002_a_sitting_cat_blocks_either_half() {
        let definitions = &test_corpus().0;
        let table = SpectatorBlocks::of(definitions);
        let air = definitions.default_state("minecraft:air").unwrap();
        let half =
            |kind: &str| block_state("minecraft:chest", &[("facing", "north"), ("type", kind)]);
        let own = half("left");
        let partner = half("right");
        let at = BlockPos::new(0, 0, 0);
        let partner_at = BlockPos::new(1, 0, 0);
        let block_at = |pos: BlockPos| {
            if pos == at {
                own
            } else if pos == partner_at {
                partner
            } else {
                air
            }
        };
        let cases = [
            ("no cat", None, true),
            ("a cat above the chest", Some(at), false),
            ("a cat above the other half", Some(partner_at), false),
            ("a cat elsewhere", Some(BlockPos::new(5, 0, 0)), true),
        ];
        for (name, cat, expected) in cases {
            assert_eq!(
                table.is_target(definitions, at, block_at, |pos| Some(pos) == cat),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn chr_show_002_the_spectator_target_blocks() {
        let definitions = &test_corpus().0;
        let table = SpectatorBlocks::of(definitions);
        let default = |name: &str| {
            definitions
                .default_state(&format!("minecraft:{name}"))
                .unwrap()
        };
        let with_book = block_state("minecraft:lectern", &[("has_book", "true")]);
        let without_book = block_state("minecraft:lectern", &[("has_book", "false")]);
        let at = BlockPos::new(0, 0, 0);
        let cases = [
            ("crafting table", default("crafting_table"), "air", true),
            (
                "a coloured shulker box",
                default("red_shulker_box"),
                "stone",
                true,
            ),
            ("a lectern with a book", with_book, "air", true),
            ("a lectern without a book", without_book, "air", false),
            ("nether portal", default("nether_portal"), "air", true),
            ("a free chest", default("chest"), "air", true),
            ("a chest under glass", default("chest"), "glass", true),
            ("a chest under stone", default("chest"), "stone", false),
            ("a free copper chest", default("copper_chest"), "air", true),
            (
                "a copper chest under stone",
                default("copper_chest"),
                "stone",
                false,
            ),
            ("ender chest", default("ender_chest"), "air", false),
            ("fletching table", default("fletching_table"), "air", false),
            ("stone", default("stone"), "air", false),
        ];
        for (name, state, above, expected) in cases {
            let above = default(above);
            let block_at = |pos: BlockPos| if pos == at { state } else { above };
            assert_eq!(
                table.is_target(definitions, at, block_at, |_| false),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn chr_show_002_a_sitting_cat_in_the_box_above_blocks_the_lid() {
        let lid = BlockPos::new(0, 0, 0);
        let cases = [
            ("sitting cat above", true, DVec3::new(0.5, 1.0, 0.5), true),
            (
                "standing cat above",
                false,
                DVec3::new(0.5, 1.0, 0.5),
                false,
            ),
            (
                "sitting cat touching the top",
                true,
                DVec3::new(0.5, 2.0, 0.5),
                false,
            ),
            (
                "sitting cat touching the side",
                true,
                DVec3::new(1.0 + f64::from(0.6_f32 / 2.0), 1.0, 0.5),
                false,
            ),
            (
                "sitting cat beside the chest",
                true,
                DVec3::new(0.5, 0.0, 0.5),
                false,
            ),
        ];
        for (name, sitting, position, expected) in cases {
            let mut app = App::new();
            app.add_plugins(ClientSectionsPlugin);
            app.world_mut().write_message(ColumnChange::Arrived(
                ColumnPos::new(0, 0),
                Arc::new(Column::unlit(0, vec![air_section(0)])),
            ));
            app.world_mut().run_schedule(FixedUpdate);
            let world = app.world_mut();
            world.spawn((
                ClientEntity {
                    network_id: 1,
                    uuid: mcrs_minecraft_protocol::uuid::Uuid::from_u128(1),
                },
                EntityType::Cat,
                Sitting(sitting),
                Transform::from_translation(position),
            ));
            let found = world
                .run_system_once(
                    move |cats: Query<Cats>, search: SectionSearch, largest: Res<LargestEntity>| {
                        sitting_cat_in_box_above(&cats, &search, *largest, lid)
                    },
                )
                .unwrap();
            assert_eq!(found, expected, "{name}");
        }
    }
}
