use core::ops::Range;

use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    Free,
    Passenger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrowdMember {
    pub key: EntityUuid,
    pub seat: Seat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrowdCounts {
    pub candidates: u32,
    pub free: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crowd<'a> {
    pub members: &'a [CrowdMember],
    pub counts: CrowdCounts,
    pub limit: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CrowdCount {
    pub(crate) members: Range<usize>,
    pub(crate) counts: CrowdCounts,
    pub(crate) limit: i64,
}

impl CrowdCount {
    pub(crate) fn overcrowded(
        &self,
        target: EntityUuid,
        members: &[CrowdMember],
        dead: &[EntityUuid],
    ) -> bool {
        let mut count = i64::from(self.counts.candidates);
        let mut free = i64::from(self.counts.free);
        let listed = members.get(self.members.clone()).unwrap_or_default();
        for member in listed {
            if member.key < target && dead.binary_search(&member.key).is_ok() {
                count -= 1;
                free -= i64::from(member.seat == Seat::Free);
            }
        }
        count > self.limit && free > self.limit
    }
}
