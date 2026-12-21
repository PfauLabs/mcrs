use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;

use crate::remap::PlanError;
use crate::remap::Remap;
use crate::schema::Domain;
use crate::schema::Schema;
use crate::translate_error::Malformed;
use crate::translate_error::TranslateError;

pub fn renumber(plan: Option<Plan>, id: i32) -> Result<i32, TranslateError> {
    plan.map_or(Ok(id), |plan| plan.renumber(id))
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    packets: Remap,
}

impl Plan {
    pub fn new(
        from: Schema,
        to: Schema,
        state: ConnectionState,
        side: PacketSide,
    ) -> Result<Self, PlanError> {
        Ok(Self {
            packets: Remap::new(from, to, Domain::Packets(state, side))?,
        })
    }

    #[must_use]
    pub(crate) fn from(&self) -> Schema {
        self.packets.from()
    }

    pub fn renumber(&self, id: i32) -> Result<i32, TranslateError> {
        let domain = self.packets.domain();
        let source = u32::try_from(id)
            .ok()
            .filter(|source| {
                self.from()
                    .domain_len(domain)
                    .is_some_and(|len| *source < len)
            })
            .ok_or(TranslateError::Malformed(Malformed::UnknownPacket(id)))?;
        let target = self
            .packets
            .get(source)
            .ok_or(TranslateError::MissingMapping { domain, id: source })?;
        i32::try_from(target).map_err(|_| TranslateError::Internal)
    }
}
