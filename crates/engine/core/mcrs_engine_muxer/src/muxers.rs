use std::collections::BTreeMap;
use std::num::NonZeroU32;

use crate::muxer::Muxer;
use crate::view::View;
use mcrs_engine_crowd::Limits;
use mcrs_engine_tile_delta::{ReplicationCodec, TileDeltas, ViewerId, WorldId, WorldOutput};

#[non_exhaustive]
pub enum MuxerInput<C: ReplicationCodec> {
    Open {
        world: WorldId,
        tile_width: NonZeroU32,
        limits: Option<Limits>,
    },
    Close {
        world: WorldId,
    },
    Publish {
        world: WorldId,
        deltas: TileDeltas<C::Data>,
    },
    Subscribe {
        world: WorldId,
        viewer: ViewerId,
        view: View,
    },
    Unsubscribe {
        world: WorldId,
        viewer: ViewerId,
    },
    Codec {
        world: WorldId,
        input: C::Input,
    },
}

pub struct Muxers<C: ReplicationCodec> {
    worlds: BTreeMap<WorldId, Muxer<C>>,
}

impl<C: ReplicationCodec> Default for Muxers<C> {
    fn default() -> Self {
        Self {
            worlds: BTreeMap::new(),
        }
    }
}

impl<C: ReplicationCodec + Default> Muxers<C> {
    pub fn apply(&mut self, input: MuxerInput<C>) {
        let world = match input {
            MuxerInput::Open {
                world,
                tile_width,
                limits,
            } => {
                self.worlds
                    .entry(world)
                    .or_insert_with(|| Muxer::new(C::default(), tile_width, limits));
                return;
            }
            MuxerInput::Close { world } => {
                self.worlds.remove(&world);
                return;
            }
            MuxerInput::Publish { world, .. }
            | MuxerInput::Subscribe { world, .. }
            | MuxerInput::Unsubscribe { world, .. }
            | MuxerInput::Codec { world, .. } => world,
        };
        let Some(muxer) = self.worlds.get_mut(&world) else {
            return;
        };
        match input {
            MuxerInput::Publish { deltas, .. } => muxer.publish(&deltas),
            MuxerInput::Subscribe { viewer, view, .. } => muxer.subscribe(viewer, view),
            MuxerInput::Unsubscribe { viewer, .. } => muxer.unsubscribe(viewer),
            MuxerInput::Codec { input, .. } => muxer.receive(input),
            MuxerInput::Open { .. } | MuxerInput::Close { .. } => {}
        }
    }

    pub fn merge(&mut self, input: MuxerInput<C>) {
        match input {
            MuxerInput::Publish { world, deltas } => {
                if let Some(muxer) = self.worlds.get_mut(&world) {
                    muxer.absorb(&deltas);
                }
            }
            input => self.apply(input),
        }
    }

    pub fn take_output(&mut self) -> impl Iterator<Item = WorldOutput> + '_ {
        let outputs = self.worlds.values_mut().map(Muxer::take_output);
        outputs.filter(|output| !output.viewers.is_empty())
    }
}
