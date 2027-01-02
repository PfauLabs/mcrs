use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::density_node::NodeId;
use mcrs_minecraft_worldgen_density::program::{Gather, Program, Workspace};
use mcrs_minecraft_worldgen_density::program_error::ScheduleError;
use mcrs_minecraft_worldgen_density_function::ValueRange;

const QUANTIZATION: f32 = 10_000.0;

#[derive(Clone, Copy)]
pub(crate) struct KeyRange {
    row: usize,
    min: i64,
    max: i64,
}

impl KeyRange {
    pub(crate) fn new(row: usize, range: &ValueRange) -> Self {
        Self {
            row,
            min: quantize(range.min.0 as f32),
            max: quantize(range.max.0 as f32),
        }
    }

    fn distance(self, values: &[f32]) -> i64 {
        let value = quantize(values.get(self.row).copied().unwrap_or_default());
        if value < self.min {
            self.min.saturating_sub(value)
        } else if value >= self.max {
            value.saturating_sub(self.max).saturating_add(1)
        } else {
            0
        }
    }
}

fn quantize(value: f32) -> i64 {
    (value * QUANTIZATION) as i64
}

#[derive(Default)]
pub(crate) struct SpawnTargetRoots {
    pub(crate) keys: Vec<usize>,
    pub(crate) targets: Vec<Box<[KeyRange]>>,
}

pub(crate) struct SpawnTargets {
    keys: Option<Gather>,
    key_count: usize,
    targets: Box<[Box<[KeyRange]>]>,
}

impl SpawnTargets {
    pub(crate) fn new(
        program: &mut Program,
        roots: SpawnTargetRoots,
    ) -> Result<Option<Self>, ScheduleError> {
        if roots.targets.is_empty() {
            return Ok(None);
        }
        let nodes: Vec<NodeId> = roots
            .keys
            .iter()
            .map(|&root| program.root_node(root))
            .collect();
        Ok(Some(Self {
            keys: program.gather(&nodes)?,
            key_count: nodes.len(),
            targets: roots.targets.into(),
        }))
    }

    pub(crate) fn distance(
        &self,
        program: &Program,
        ws: &mut Workspace,
        at: IVec3,
        values: &mut Vec<f32>,
    ) -> i64 {
        values.resize(self.key_count, 0.0);
        if let Some(keys) = &self.keys {
            program.fill_gathered(ws, &SampleGrid::point(at), keys, values);
        }
        self.targets
            .iter()
            .map(|target| {
                target.iter().fold(0i64, |sum, key| {
                    let distance = key.distance(values);
                    sum.saturating_add(distance.saturating_mul(distance))
                })
            })
            .min()
            .unwrap_or_default()
    }
}
