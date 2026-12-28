use alloc::vec::Vec;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared, PrepareJoin};
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnAwaitsLight, ColumnLightSettled, ColumnTicket, HotTicket, LightGated,
};
use mcrs_minecraft_engine_column_streams::LandedColumns;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{DimensionLabel, RunningDimensions};
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_session::{DimPlayerIndex, PlayerSession};
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, SavedSpawn};
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::spawn_site::SpawnSite;

#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct JoinDistance(pub(crate) u8);

impl JoinDistance {
    fn around(self, at: Transform) -> HotTicket {
        HotTicket::new(ColumnPos::from(at.translation), i32::from(self.0))
    }

    fn column_count(self) -> usize {
        let side = usize::from(self.0) * 2 + 1;
        side * side
    }
}

#[derive(Component, Debug)]
pub(crate) struct JoinPreparation {
    session: PlayerSession,
    stage: Stage,
    unready: Vec<ColumnPos>,
    lighting: Vec<ColumnPos>,
}

impl JoinPreparation {
    fn load(&mut self, at: Transform, distance: JoinDistance) {
        self.stage = Stage::Loading(at);
        let columns = ColumnPos::from(at.translation).square(i32::from(distance.0));
        self.unready.extend(columns);
    }
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Placing(Rotation),
    Loading(Transform),
    Ready,
}

pub(crate) fn begin_preparations(
    mut joins: MessageReader<PrepareJoin>,
    site: SpawnSite,
    distance: Res<JoinDistance>,
    mut commands: Commands,
) {
    for &PrepareJoin { session, pose } in joins.read() {
        let mut preparation = JoinPreparation {
            session,
            stage: Stage::Placing(pose.rotation()),
            unready: Vec::with_capacity(distance.column_count()),
            lighting: Vec::with_capacity(distance.column_count()),
        };
        let hold = match pose {
            JoinPose::At(at) => {
                preparation.load(at, *distance);
                distance.around(at)
            }
            JoinPose::Facing(_) => site.join_hold(),
        };
        commands.spawn((preparation, hold));
    }
}

#[derive(Component, Debug)]
pub(crate) struct ResidentSpawn;

pub(crate) fn spawn_site_changed(
    saved: Option<Res<SavedSpawn>>,
    running: Option<Res<RunningDimensions>>,
) -> bool {
    saved.is_some_and(|saved| saved.is_changed())
        || running.is_some_and(|running| running.is_changed())
}

pub(crate) fn keep_spawn_resident(
    site: SpawnSite,
    distance: Res<JoinDistance>,
    resident: Query<(Entity, &mut HotTicket), With<ResidentSpawn>>,
    tickets: MessageWriter<ColumnTicket>,
    commands: Commands,
) {
    let wanted = site
        .spawn_hold()
        .map(|hold| hold.reaching(i32::from(distance.0)));
    hold_spawn(ResidentSpawn, wanted, resident, tickets, commands);
}

pub(crate) fn hold_spawn<M: Component>(
    holder: M,
    wanted: Option<HotTicket>,
    mut held: Query<(Entity, &mut HotTicket), With<M>>,
    mut tickets: MessageWriter<ColumnTicket>,
    mut commands: Commands,
) {
    let Ok((entity, mut hold)) = held.single_mut() else {
        if let Some(wanted) = wanted {
            commands.spawn((holder, wanted));
        }
        return;
    };
    match wanted {
        Some(wanted) if *hold != wanted => hold.move_to(wanted, &mut tickets),
        Some(_) => {}
        None => commands.entity(entity).despawn(),
    }
}

pub(crate) fn cancel_preparations(
    mut despawns: MessageReader<InboundPlayerDespawn>,
    preparations: Query<(Entity, &JoinPreparation)>,
    mut commands: Commands,
) {
    for despawn in despawns.read() {
        for (entity, preparation) in &preparations {
            if preparation.session == despawn.session {
                commands.entity(entity).despawn();
            }
        }
    }
}

pub(crate) fn place_preparations(
    mut preparations: Query<(&mut JoinPreparation, &mut HotTicket)>,
    site: SpawnSite,
    distance: Res<JoinDistance>,
    mut tickets: MessageWriter<ColumnTicket>,
) {
    for (mut preparation, mut hold) in &mut preparations {
        let Stage::Placing(rotation) = preparation.stage else {
            continue;
        };
        let Some(translation) = site.placement() else {
            continue;
        };
        let at = Transform {
            translation,
            rotation,
        };
        hold.move_to(distance.around(at), &mut tickets);
        preparation.load(at, *distance);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ColumnFact {
    CanLand,
    Landed,
    Lit,
}

#[derive(Clone, Copy, Debug)]
enum Gate {
    Waits,
    Passes,
    AwaitsLight,
}

#[derive(Default)]
pub(crate) struct ColumnChecks {
    landed: FxHashMap<ColumnPos, bool>,
    gates: FxHashMap<ColumnPos, Gate>,
    settled: FxHashSet<ColumnPos>,
}

impl ColumnChecks {
    fn clear(&mut self) {
        self.landed.clear();
        self.gates.clear();
        self.settled.clear();
    }

    fn pass_ready(
        &mut self,
        unready: &mut Vec<ColumnPos>,
        light_gated: bool,
        probe: &mut impl FnMut(ColumnPos, ColumnFact) -> bool,
        mut await_light: impl FnMut(ColumnPos),
    ) {
        while let Some(&column) = unready.last() {
            match self.gate(column, light_gated, probe) {
                Gate::Waits => break,
                Gate::Passes => {}
                Gate::AwaitsLight => await_light(column),
            }
            unready.pop();
        }
    }

    fn gate(
        &mut self,
        column: ColumnPos,
        light_gated: bool,
        probe: &mut impl FnMut(ColumnPos, ColumnFact) -> bool,
    ) -> Gate {
        if let Some(&gate) = self.gates.get(&column) {
            return gate;
        }
        let gate = self.judge(column, light_gated, probe);
        self.gates.insert(column, gate);
        gate
    }

    fn judge(
        &mut self,
        column: ColumnPos,
        light_gated: bool,
        probe: &mut impl FnMut(ColumnPos, ColumnFact) -> bool,
    ) -> Gate {
        if !probe(column, ColumnFact::CanLand) {
            return Gate::Passes;
        }
        let ground_landed = column.square(1).all(|near| {
            !probe(near, ColumnFact::CanLand)
                || *self
                    .landed
                    .entry(near)
                    .or_insert_with(|| probe(near, ColumnFact::Landed))
        });
        if !ground_landed {
            return Gate::Waits;
        }
        let needs_light = light_gated
            && column
                .square(1)
                .all(|near| probe(near, ColumnFact::CanLand));
        match needs_light {
            false => Gate::Passes,
            true if probe(column, ColumnFact::Lit) => Gate::AwaitsLight,
            true => Gate::Waits,
        }
    }
}

pub(crate) fn load_preparations(
    mut preparations: Query<&mut JoinPreparation>,
    store: Option<Res<ColumnStoreLink>>,
    light_gated: Option<Res<LightGated>>,
    label: Res<DimensionLabel>,
    columns: LandedColumns,
    mut settled: MessageReader<ColumnLightSettled>,
    mut awaiting_light: MessageWriter<ColumnAwaitsLight>,
    mut prepared: MessageWriter<JoinPrepared>,
    mut checks: Local<ColumnChecks>,
) {
    let light_gated = light_gated.is_some();
    let mut probe = |column, fact| match fact {
        ColumnFact::CanLand => store.as_deref().is_some_and(|store| store.can_land(column)),
        ColumnFact::Landed => columns.landed(column),
        ColumnFact::Lit => columns.lit(column),
    };
    checks.clear();
    checks
        .settled
        .extend(settled.read().map(|&ColumnLightSettled(lit)| lit));
    if !checks.settled.is_empty() {
        for mut preparation in &mut preparations {
            preparation
                .lighting
                .retain(|column| !checks.settled.contains(column));
        }
    }
    for mut preparation in &mut preparations {
        let Stage::Loading(at) = preparation.stage else {
            continue;
        };
        let JoinPreparation {
            unready, lighting, ..
        } = &mut *preparation;
        checks.pass_ready(unready, light_gated, &mut probe, |column| {
            awaiting_light.write(ColumnAwaitsLight(column));
            lighting.push(column);
        });
        if preparation.unready.is_empty() && preparation.lighting.is_empty() {
            preparation.stage = Stage::Ready;
            prepared.write(JoinPrepared {
                dim: label.0,
                session: preparation.session,
                pose: JoinPose::At(at),
            });
        }
    }
}

pub(crate) fn release_entered(
    preparations: Query<(Entity, &JoinPreparation)>,
    players: Res<DimPlayerIndex>,
    mut commands: Commands,
) {
    for (entity, preparation) in &preparations {
        if players.0.contains_key(&preparation.session) {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use mcrs_voxel::ColumnPos;
    use rustc_hash::FxHashSet;

    use super::{ColumnChecks, ColumnFact};

    #[derive(Debug, PartialEq)]
    struct Passed {
        unready: Vec<ColumnPos>,
        awaited: Vec<ColumnPos>,
    }

    fn ground(column: ColumnPos, fact: ColumnFact) -> bool {
        let not_landed = ColumnPos::new(7, 1);
        let unlit = ColumnPos::new(-3, 0);
        let refused = ColumnPos::new(1, 1);
        match fact {
            ColumnFact::CanLand => column != refused,
            ColumnFact::Landed => column != not_landed,
            ColumnFact::Lit => column != unlit,
        }
    }

    fn pass(
        checks: &mut ColumnChecks,
        centre: ColumnPos,
        probe: &mut impl FnMut(ColumnPos, ColumnFact) -> bool,
    ) -> Passed {
        let mut unready: Vec<_> = centre.square(3).collect();
        let mut awaited = Vec::new();
        checks.pass_ready(&mut unready, true, probe, |column| awaited.push(column));
        Passed { unready, awaited }
    }

    #[test]
    fn joiners_that_share_columns_pass_as_each_alone_and_read_a_column_once() {
        let centres = [(0, 0), (0, 0), (2, 0), (5, 0), (0, 0), (-4, 2), (20, 20)]
            .map(|(x, z)| ColumnPos::new(x, z));
        let mut shared = ColumnChecks::default();
        let mut read = FxHashSet::default();
        let mut probe = |column, fact| {
            if fact != ColumnFact::CanLand {
                assert!(read.insert((column, fact)), "{fact:?} of {column:?} twice");
            }
            ground(column, fact)
        };
        for centre in centres {
            let alone = pass(&mut ColumnChecks::default(), centre, &mut |column, fact| {
                ground(column, fact)
            });
            assert_eq!(pass(&mut shared, centre, &mut probe), alone, "{centre:?}");
        }
    }
}
