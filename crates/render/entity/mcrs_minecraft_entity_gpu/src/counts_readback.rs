use core::error::Error;
use core::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use wgpu::{Buffer, BufferUsages, CommandEncoder, Device, MapRangeError};

use mcrs_minecraft_entity_library::{Capacities, MAX_ARRAYS};

pub(crate) const COUNTER_BONES: usize = 0;
pub(crate) const COUNTER_FULL_RIGS: usize = 1;
pub(crate) const COUNTER_FACES: usize = 2;
pub(crate) const COUNTER_DROPPED: usize = 10;
pub(crate) const COUNTER_IMPOSTORS: usize = 11;
pub(crate) const COUNTER_REFUSED: usize = 22;
pub(crate) const COUNTER_RESERVED_FACES: usize = 23;
pub(crate) const COUNTER_VISIBLE: usize = 33;
const READ_BYTES: u64 = COUNTER_VISIBLE as u64 * 4;
const RING: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityFrameCounts {
    pub full_rigs: u32,
    pub impostors: u32,
    pub faces: u32,
    pub dropped: u32,
    pub refused: u32,
    pub wanted_bones: u32,
    pub wanted_faces: u32,
}

impl EntityFrameCounts {
    #[must_use]
    pub fn of(counters: &[u32]) -> Self {
        let counter = |at: usize| counters.get(at).copied().unwrap_or(0);
        Self {
            full_rigs: counter(COUNTER_FULL_RIGS),
            impostors: counter(COUNTER_IMPOSTORS),
            faces: counters
                .iter()
                .skip(COUNTER_FACES)
                .take(MAX_ARRAYS)
                .fold(0u32, |total, value| total.saturating_add(*value)),
            dropped: counter(COUNTER_DROPPED),
            refused: counter(COUNTER_REFUSED),
            wanted_bones: counter(COUNTER_BONES),
            wanted_faces: counter(COUNTER_RESERVED_FACES),
        }
    }

    #[must_use]
    pub fn wanted_full_rigs(&self) -> u32 {
        self.full_rigs.saturating_add(self.refused)
    }

    #[must_use]
    pub fn largest_demand(&self, capacities: Capacities) -> f32 {
        [
            (self.wanted_full_rigs(), capacities.full_rigs),
            (self.wanted_bones, capacities.bones),
            (self.wanted_faces, capacities.faces),
        ]
        .map(|(wanted, capacity)| wanted as f32 / capacity.max(1) as f32)
        .into_iter()
        .fold(0.0, f32::max)
    }
}

#[derive(Debug)]
pub struct CountsReadFailed(pub MapRangeError);

impl fmt::Display for CountsReadFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "readback of the entity counts failed: {}",
            self.0
        )
    }
}

impl Error for CountsReadFailed {}

#[derive(Debug, Default)]
pub struct CountsTaken {
    pub counts: Option<EntityFrameCounts>,
    pub failures: Vec<CountsReadFailed>,
}

const MAP_PENDING: u8 = 0;
const MAP_DONE: u8 = 1;
const MAP_FAILED: u8 = 2;

enum Stage {
    Free,
    Copied,
    Mapping(Arc<AtomicU8>),
}

pub(crate) struct CountsReadback {
    slots: Vec<(Buffer, Stage)>,
}

impl CountsReadback {
    pub(crate) fn new(device: &Device) -> Self {
        let slots = (0..RING)
            .map(|_| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("entity counts readback"),
                    size: READ_BYTES,
                    usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (buffer, Stage::Free)
            })
            .collect();
        Self { slots }
    }

    pub(crate) fn encode(&mut self, counters: &Buffer, encoder: &mut CommandEncoder) {
        if let Some((buffer, stage)) = self
            .slots
            .iter_mut()
            .find(|(_, stage)| matches!(stage, Stage::Free))
        {
            encoder.copy_buffer_to_buffer(counters, 0, buffer, 0, READ_BYTES);
            *stage = Stage::Copied;
        }
    }

    pub(crate) fn take(&mut self) -> CountsTaken {
        let mut taken = CountsTaken::default();
        for (buffer, stage) in &mut self.slots {
            match stage {
                Stage::Free => {}
                Stage::Copied => {
                    let state = Arc::new(AtomicU8::new(MAP_PENDING));
                    let reported = Arc::clone(&state);
                    buffer
                        .slice(..)
                        .map_async(wgpu::MapMode::Read, move |result| {
                            let value = if result.is_ok() { MAP_DONE } else { MAP_FAILED };
                            reported.store(value, Ordering::Release);
                        });
                    *stage = Stage::Mapping(state);
                }
                Stage::Mapping(state) => match state.load(Ordering::Acquire) {
                    MAP_PENDING => {}
                    MAP_DONE => {
                        match buffer.slice(..).get_mapped_range() {
                            Ok(view) => {
                                taken.counts =
                                    Some(EntityFrameCounts::of(bytemuck::cast_slice(&view)));
                            }
                            Err(error) => taken.failures.push(CountsReadFailed(error)),
                        }
                        buffer.unmap();
                        *stage = Stage::Free;
                    }
                    _ => *stage = Stage::Free,
                },
            }
        }
        taken
    }
}
