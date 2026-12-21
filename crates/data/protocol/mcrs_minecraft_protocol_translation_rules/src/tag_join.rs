use alloc::vec::Vec;

use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::{Domain, Schema};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};

#[derive(Clone, Copy, Debug)]
pub(crate) struct TagJoin {
    down: Remap,
    up: Remap,
    len: usize,
    flows: Option<Schema>,
}

const FLUID: &str = "minecraft:fluid";

fn is_fluid(domain: Domain) -> bool {
    matches!(domain, Domain::Registry(registry) if registry.name() == FLUID)
}

impl TagJoin {
    pub fn new(
        newer: Schema,
        older: Schema,
        domain: Domain,
    ) -> Result<Option<Self>, TranslateError> {
        let Some(len) = older.domain_len(domain) else {
            return Ok(None);
        };
        let down = Remap::new(newer, older, domain).map_err(|_| TranslateError::Internal)?;
        let up = Remap::new(older, newer, domain).map_err(|_| TranslateError::Internal)?;
        Ok(Some(Self {
            down,
            up,
            len: usize::try_from(len).map_err(|_| TranslateError::Internal)?,
            flows: (is_fluid(domain) && older.has_flowing_fluids() && !newer.has_flowing_fluids())
                .then_some(older),
        }))
    }

    pub fn entries(
        &self,
        session: &mut SessionState,
        entries: &[VarInt],
        seen: &mut Vec<bool>,
    ) -> Result<Vec<VarInt>, TranslateError> {
        seen.resize(self.len, false);
        let mut joined = Vec::with_capacity(entries.len());
        for entry in entries {
            let source = u32::try_from(entry.0).map_err(|_| MALFORMED)?;
            let target = self
                .down
                .get(source)
                .filter(|target| self.up.get(*target) == Some(source));
            let Some(target) = target else {
                session.count_pruned(1);
                continue;
            };
            let flowing = self.flows.and_then(|schema| schema.flowing_fluid(target));
            for target in core::iter::once(target).chain(flowing) {
                let at = usize::try_from(target).map_err(|_| TranslateError::Internal)?;
                let Some(slot) = seen.get_mut(at) else {
                    return Err(TranslateError::Internal);
                };
                if !*slot {
                    *slot = true;
                    joined.push(VarInt(
                        i32::try_from(target).map_err(|_| TranslateError::Internal)?,
                    ));
                }
            }
        }
        for entry in &joined {
            if let Some(slot) = usize::try_from(entry.0)
                .ok()
                .and_then(|at| seen.get_mut(at))
            {
                *slot = false;
            }
        }
        Ok(joined)
    }
}
