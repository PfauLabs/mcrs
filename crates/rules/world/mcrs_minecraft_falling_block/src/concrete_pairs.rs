use std::collections::BTreeMap;
use std::fmt;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;
use serde::Deserialize;
use serde::Serialize;

pub const CONCRETE_PAIRS_PATH: &str = "mcrs/falling_block/concrete_pairs.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConcretePairsFile {
    #[serde(default)]
    pub replace: bool,
    pub values: BTreeMap<ResourceLocationBuf, ResourceLocationBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConcreteTable {
    concrete: Box<[Option<Id<Block>>]>,
}

impl ConcreteTable {
    pub fn load(
        packs: &[PackConcretePairs],
        definitions: &BlockDefinitions,
    ) -> Result<Self, ConcretePairsError> {
        let mut concrete: Box<[Option<Id<Block>>]> =
            vec![None; definitions.blocks().len()].into_boxed_slice();
        for pack in packs {
            if pack.file.replace {
                concrete.fill(None);
            }
            for (powder, block) in &pack.file.values {
                let error = |identifier: &ResourceLocationBuf, kind| ConcretePairsError {
                    pack: pack.pack.clone(),
                    identifier: identifier.clone(),
                    kind,
                };
                let powder_id = definitions
                    .id_of(powder.as_str())
                    .ok_or_else(|| error(powder, ConcretePairsErrorKind::UnknownBlock))?;
                let block_id = definitions
                    .id_of(block.as_str())
                    .ok_or_else(|| error(block, ConcretePairsErrorKind::UnknownBlock))?;
                if powder_id == block_id {
                    return Err(error(powder, ConcretePairsErrorKind::MapsToItself));
                }
                if let Some(slot) = concrete.get_mut(powder_id.index()) {
                    *slot = Some(block_id);
                }
            }
        }
        Ok(Self { concrete })
    }

    #[must_use]
    pub fn concrete(&self, powder: Id<Block>) -> Option<Id<Block>> {
        self.concrete.get(powder.index()).copied().flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackConcretePairs {
    pub pack: String,
    pub file: ConcretePairsFile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConcretePairsError {
    pub pack: String,
    pub identifier: ResourceLocationBuf,
    pub kind: ConcretePairsErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ConcretePairsErrorKind {
    UnknownBlock,
    MapsToItself,
}

impl fmt::Display for ConcretePairsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ConcretePairsErrorKind::UnknownBlock => "is not a block",
            ConcretePairsErrorKind::MapsToItself => "maps to itself",
        };
        write!(
            formatter,
            "data pack {}, {CONCRETE_PAIRS_PATH}: {} {reason}",
            self.pack, self.identifier
        )
    }
}

impl core::error::Error for ConcretePairsError {}
