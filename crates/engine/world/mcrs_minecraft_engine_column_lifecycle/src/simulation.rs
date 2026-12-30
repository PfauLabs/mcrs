use std::ops::RangeInclusive;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::lifecycle::{Add, Remove};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_voxel::{ColumnPos, SectionPos};

use crate::column_loading::ColumnLoading;
use crate::coverage::Coverage;
use crate::span_coverage::SpanCoverage;
use crate::ticket::SectionEntitySet;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::{ChunkSpawnSet, RandomTickIndex};
use mcrs_minecraft_motion_state::Transform;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimulationDistance {
    pub horizontal: u8,
    pub vertical: u8,
}

impl Default for SimulationDistance {
    fn default() -> Self {
        Self {
            horizontal: 10,
            vertical: u8::MAX,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SimulationArea {
    pub center: SectionPos,
    pub horizontal: u8,
    pub vertical: u8,
}

impl SimulationArea {
    #[must_use]
    pub fn around(center: SectionPos, distance: SimulationDistance) -> Self {
        Self {
            center,
            horizontal: distance.horizontal,
            vertical: distance.vertical,
        }
    }

    fn widened(self) -> Self {
        Self {
            horizontal: self.horizontal.saturating_add(1),
            vertical: self.vertical.saturating_add(1),
            ..self
        }
    }

    fn within(self, section_y: &RangeInclusive<i32>) -> SectionBox {
        let horizontal = i32::from(self.horizontal);
        let vertical = i32::from(self.vertical);
        let center = self.center;
        SectionBox {
            min: SectionPos::new(
                center.x - horizontal,
                center.y.saturating_sub(vertical).max(*section_y.start()),
                center.z - horizontal,
            ),
            max: SectionPos::new(
                center.x + horizontal,
                center.y.saturating_add(vertical).min(*section_y.end()),
                center.z + horizontal,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SectionBox {
    min: SectionPos,
    max: SectionPos,
}

impl SectionBox {
    fn columns(self) -> impl Iterator<Item = ColumnPos> {
        let SectionBox { min, max } = self;
        (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| ColumnPos::new(x, z)))
    }

    fn sections(self) -> Option<RangeInclusive<i32>> {
        (self.min.y <= self.max.y).then_some(self.min.y..=self.max.y)
    }

    fn sections_at(self, column: ColumnPos) -> Option<RangeInclusive<i32>> {
        let holds = (self.min.x..=self.max.x).contains(&column.x)
            && (self.min.z..=self.max.z).contains(&column.z);
        self.sections().filter(|_| holds)
    }
}

#[derive(Component, Debug, Default)]
pub struct SectionSimulation {
    held: Coverage<SimulationArea>,
    block_ticking: SpanCoverage,
    entity_ticking: SpanCoverage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ticking {
    Block,
    Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Started,
    Stopped,
}

#[cfg(any(test, feature = "test-support"))]
impl FromIterator<SectionPos> for SectionSimulation {
    fn from_iter<I: IntoIterator<Item = SectionPos>>(sections: I) -> Self {
        let mut sections: Vec<SectionPos> = sections.into_iter().collect();
        sections.sort_unstable_by_key(|pos| (pos.x, pos.z, pos.y));
        sections.dedup();
        let mut simulation = Self::default();
        for run in sections.chunk_by(|below, above| {
            (below.x, below.z, below.y.saturating_add(1)) == (above.x, above.z, above.y)
        }) {
            let (Some(first), Some(last)) = (run.first(), run.last()) else {
                continue;
            };
            let column = ColumnPos::new(first.x, first.z);
            for coverage in [
                &mut simulation.block_ticking,
                &mut simulation.entity_ticking,
            ] {
                coverage.raise(column, &(first.y..=last.y), None, |_| {});
            }
        }
        simulation
    }
}

impl SectionSimulation {
    pub fn is_block_ticking(&self, pos: SectionPos) -> bool {
        self.block_ticking.contains(pos)
    }

    pub fn is_entity_ticking(&self, pos: SectionPos) -> bool {
        self.entity_ticking.contains(pos)
    }

    fn shift(
        &mut self,
        old: Option<SimulationArea>,
        new: Option<SimulationArea>,
        section_y: &RangeInclusive<i32>,
        mut changed: impl FnMut(ColumnPos, RangeInclusive<i32>, Ticking, Change),
    ) {
        if old == new {
            return;
        }
        let (old, new) = self.held.shift(old, new, |area| {
            tracing::error!(?area, "lowered a simulated area that was never raised");
        });
        shift_coverage(
            &mut self.block_ticking,
            old.map(|area| area.widened().within(section_y)),
            new.map(|area| area.widened().within(section_y)),
            |column, sections, change| changed(column, sections, Ticking::Block, change),
        );
        shift_coverage(
            &mut self.entity_ticking,
            old.map(|area| area.within(section_y)),
            new.map(|area| area.within(section_y)),
            |column, sections, change| changed(column, sections, Ticking::Entity, change),
        );
    }
}

fn shift_coverage(
    coverage: &mut SpanCoverage,
    old: Option<SectionBox>,
    new: Option<SectionBox>,
    mut changed: impl FnMut(ColumnPos, RangeInclusive<i32>, Change),
) {
    if old == new {
        return;
    }
    if let Some(old) = old
        && let Some(sections) = old.sections()
    {
        for column in old.columns() {
            let kept = new.and_then(|new| new.sections_at(column));
            if kept.as_ref() == Some(&sections) {
                continue;
            }
            let held = coverage.lower(column, &sections, kept.as_ref(), |left| {
                changed(column, left, Change::Stopped);
            });
            if !held {
                tracing::error!(
                    ?column,
                    ?sections,
                    "lowered a simulated column that was never raised"
                );
            }
        }
    }
    if let Some(new) = new
        && let Some(sections) = new.sections()
    {
        for column in new.columns() {
            let held = old.and_then(|old| old.sections_at(column));
            if held.as_ref() == Some(&sections) {
                continue;
            }
            coverage.raise(column, &sections, held.as_ref(), |entered| {
                changed(column, entered, Change::Started);
            });
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct SimulationTicket {
    dim: Entity,
    area: SimulationArea,
}

impl SimulationTicket {
    #[must_use]
    pub fn new(dim: Entity, area: SimulationArea) -> Self {
        Self { dim, area }
    }
}

#[derive(SystemParam)]
pub(crate) struct Dimensions<'w, 's> {
    dims: Query<'w, 's, (&'static mut SectionSimulation, &'static ColumnLoading)>,
    random_ticks: Option<ResMut<'w, RandomTickIndex>>,
}

impl Dimensions<'_, '_> {
    fn shift_in(&mut self, dim: Entity, old: Option<SimulationArea>, new: Option<SimulationArea>) {
        let Ok((mut simulation, loading)) = self.dims.get_mut(dim) else {
            return;
        };
        let mut random_ticks = self.random_ticks.as_deref_mut();
        simulation.shift(
            old,
            new,
            loading.section_y(),
            |column, sections, ticking, change| {
                if let (Ticking::Entity, Some(index)) = (ticking, random_ticks.as_deref_mut()) {
                    index.set_random_ticked(column, sections, change == Change::Started);
                }
            },
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerSimulationPlugin;

impl Plugin for PlayerSimulationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            track_simulation_tickets
                .run_if(simulation_tickets_stale)
                .in_set(ChunkSpawnSet)
                .before_ignore_deferred(track_held_simulation_areas)
                .before_ignore_deferred(SectionEntitySet),
        );
    }
}

fn simulation_tickets_stale(
    distance: Res<SimulationDistance>,
    players: Query<
        (),
        (
            With<Player>,
            Or<(
                Changed<Transform>,
                Changed<InDimension>,
                Changed<SimulationTicket>,
                Without<SimulationTicket>,
            )>,
        ),
    >,
) -> bool {
    distance.is_changed() || !players.is_empty()
}

fn track_simulation_tickets(
    distance: Res<SimulationDistance>,
    mut players: Populated<
        (
            Entity,
            &Transform,
            &InDimension,
            Option<&mut SimulationTicket>,
        ),
        With<Player>,
    >,
    mut dims: Dimensions,
    mut commands: Commands,
) {
    for (player, transform, in_dim, held) in &mut players {
        let wanted = SimulationTicket {
            dim: in_dim.0,
            area: SimulationArea::around(SectionPos::from(transform.translation), *distance),
        };
        follow(&mut dims, commands.reborrow(), player, wanted, held);
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldSimulationArea(SimulationTicket);

impl HeldSimulationArea {
    #[must_use]
    pub fn new(dim: Entity, area: SimulationArea) -> Self {
        Self(SimulationTicket::new(dim, area))
    }
}

pub(crate) fn track_held_simulation_areas(
    mut holders: Populated<
        (Entity, &HeldSimulationArea, Option<&mut SimulationTicket>),
        Changed<HeldSimulationArea>,
    >,
    mut dims: Dimensions,
    mut commands: Commands,
) {
    for (holder, &HeldSimulationArea(wanted), held) in &mut holders {
        follow(&mut dims, commands.reborrow(), holder, wanted, held);
    }
}

fn follow(
    dims: &mut Dimensions<'_, '_>,
    mut commands: Commands<'_, '_>,
    holder: Entity,
    wanted: SimulationTicket,
    held: Option<Mut<SimulationTicket>>,
) {
    let Some(mut held) = held else {
        commands.entity(holder).try_insert(wanted);
        return;
    };
    let old = *held;
    if old == wanted {
        return;
    }
    if old.dim == wanted.dim {
        dims.shift_in(wanted.dim, Some(old.area), Some(wanted.area));
    } else {
        dims.shift_in(old.dim, Some(old.area), None);
        dims.shift_in(wanted.dim, None, Some(wanted.area));
    }
    held.set_if_neq(wanted);
}

pub(crate) fn raise_simulation_ticket(
    add: On<Add<SimulationTicket>>,
    held: Query<&SimulationTicket>,
    mut dims: Dimensions,
) {
    let Ok(held) = held.get(add.event().entity) else {
        return;
    };
    dims.shift_in(held.dim, None, Some(held.area));
}

pub(crate) fn release_simulation_ticket(
    remove: On<Remove<SimulationTicket>>,
    held: Query<&SimulationTicket>,
    mut dims: Dimensions,
) {
    let Ok(held) = held.get(remove.event().entity) else {
        return;
    };
    dims.shift_in(held.dim, Some(held.area), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticket::TicketPlugin;
    use bevy_app::{App, FixedUpdate};
    use mcrs_minecraft_engine_section::SectionIndex;

    fn covered(areas: &[Option<SimulationArea>], pos: SectionPos, ring: u32) -> bool {
        (-4..=4).contains(&pos.y)
            && areas.iter().flatten().any(|area| {
                let horizontal = u32::from(area.horizontal) + ring;
                let vertical = u32::from(area.vertical) + ring;
                pos.x.abs_diff(area.center.x) <= horizontal
                    && pos.z.abs_diff(area.center.z) <= horizontal
                    && pos.y.abs_diff(area.center.y) <= vertical
            })
    }

    #[test]
    fn coverage_and_its_changes_match_the_areas_after_every_move() {
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |bound: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % bound) as i32
        };
        let verticals = [0, 1, 3, u8::MAX];
        let mut simulation = SectionSimulation::default();
        let mut areas: [Option<SimulationArea>; 3] = [None; 3];

        let positions: Vec<SectionPos> = (-10..=10)
            .flat_map(|z| (-10..=10).map(move |x| (x, z)))
            .flat_map(|(x, z)| (-8..=8).map(move |y| SectionPos::new(x, y, z)))
            .collect();

        for step in 0..200 {
            let slot = next(3) as usize;
            let area = (next(5) != 0).then(|| SimulationArea {
                center: SectionPos::new(next(13) - 6, next(13) - 6, next(13) - 6),
                horizontal: next(3) as u8,
                vertical: verticals[next(4) as usize],
            });
            let mut events = Vec::new();
            simulation.shift(
                areas[slot],
                area,
                &(-4..=4),
                |column, sections, ticking, change| {
                    events.extend(sections.map(|y| {
                        let pos = SectionPos::new(column.x, y, column.z);
                        (pos, ticking, change)
                    }));
                },
            );
            let before = areas;
            areas[slot] = area;

            let mut expected = Vec::new();
            for (ticking, ring) in [(Ticking::Block, 1), (Ticking::Entity, 0)] {
                for change in [Change::Stopped, Change::Started] {
                    expected.extend(
                        positions
                            .iter()
                            .filter(|&&pos| {
                                let was = covered(&before, pos, ring);
                                let is = covered(&areas, pos, ring);
                                match change {
                                    Change::Stopped => was && !is,
                                    Change::Started => !was && is,
                                }
                            })
                            .map(|&pos| (pos, ticking, change)),
                    );
                }
            }
            assert_eq!(events, expected, "step {step}");

            for x in -10..=10 {
                for y in -8..=8 {
                    for z in -10..=10 {
                        let pos = SectionPos::new(x, y, z);
                        let block = covered(&areas, pos, 1);
                        let entity = covered(&areas, pos, 0);
                        assert_eq!(
                            simulation.is_block_ticking(pos),
                            block,
                            "step {step}: {pos:?}"
                        );
                        assert_eq!(
                            simulation.is_entity_ticking(pos),
                            entity,
                            "step {step}: {pos:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn players_of_one_area_change_the_coverage_once() {
        let area = |x| SimulationArea {
            center: SectionPos::new(x, 0, 0),
            horizontal: 2,
            vertical: 0,
        };
        let (crowd, next) = (area(0), area(1));
        let changed = (7 * 7 + 5 * 5, 7 * 7 * 3 + 5 * 5);
        let moved = (7 + 5, 7 * 3 + 5);
        let cases = [
            (None, Some(crowd), (7 * 7 + 5 * 5, changed.1)),
            (None, Some(crowd), (0, 0)),
            (None, Some(crowd), (0, 0)),
            (Some(crowd), Some(next), moved),
            (Some(crowd), Some(next), (0, 0)),
            (Some(crowd), Some(next), moved),
            (Some(next), None, (0, 0)),
            (Some(next), None, (0, 0)),
            (Some(next), None, changed),
        ];
        let mut simulation = SectionSimulation::default();
        for (step, (old, new, expected)) in cases.into_iter().enumerate() {
            let (mut ranges, mut sections) = (0, 0);
            simulation.shift(old, new, &(-4..=4), |_, changed, _, _| {
                ranges += 1;
                sections += changed.count();
            });
            assert_eq!((ranges, sections), expected, "step {step}");
        }
        assert!(simulation.held.iter().next().is_none());
        assert!(simulation.block_ticking.is_empty());
        assert!(simulation.entity_ticking.is_empty());
    }

    fn markers(app: &App, section: SectionPos, dim: Entity) -> (bool, bool) {
        let simulation = app
            .world()
            .get::<SectionSimulation>(dim)
            .expect("section simulation");
        (
            simulation.is_block_ticking(section),
            simulation.is_entity_ticking(section),
        )
    }

    #[test]
    fn simulation_coverage_follows_the_players_area_up_and_down() {
        let mut app = App::new();
        app.add_plugins((TicketPlugin, PlayerSimulationPlugin));
        app.insert_resource(SimulationDistance {
            horizontal: 2,
            vertical: 1,
        });
        let dim = app
            .world_mut()
            .spawn((
                ColumnLoading::bounded(-8..=8),
                SectionSimulation::default(),
                SectionIndex::new(),
            ))
            .id();
        let inside = SectionPos::new(2, 1, -2);
        let ring = SectionPos::new(3, 0, 0);
        let above = SectionPos::new(0, 2, 0);
        let deep = SectionPos::new(0, -3, 0);
        let player = app
            .world_mut()
            .spawn((Player, Transform::default(), InDimension(dim)))
            .id();

        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(markers(&app, inside, dim), (true, true));
        assert_eq!(markers(&app, ring, dim), (true, false));
        assert_eq!(markers(&app, above, dim), (true, false));
        assert_eq!(
            markers(&app, deep, dim),
            (false, false),
            "three sections down is out of reach"
        );

        app.world_mut()
            .write_message(crate::ColumnTicket::Raise(ColumnPos::new(0, 0)));
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            markers(&app, SectionPos::new(1, 0, 1), dim),
            (true, true),
            "a section spawned inside the area is covered as it spawns"
        );
        assert_eq!(markers(&app, SectionPos::new(1, 5, 1), dim), (false, false));

        let mut lowered = *app.world().get::<Transform>(player).expect("transform");
        lowered.translation.y = -3.0 * 16.0;
        app.world_mut()
            .get_mut::<Transform>(player)
            .expect("transform")
            .set_if_neq(lowered);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            markers(&app, deep, dim),
            (true, true),
            "the player went down to it"
        );
        assert_eq!(markers(&app, inside, dim), (false, false));

        app.world_mut().despawn(player);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(markers(&app, deep, dim), (false, false));
    }
}
