use alloc::vec::Vec;

use crate::layout::VariableSlot;
use crate::query::QuerySlot;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Accesses {
    pub variables_read: Vec<VariableSlot>,
    pub variables_written: Vec<VariableSlot>,
    pub queries_read: Vec<QuerySlot>,
}

impl Accesses {
    #[must_use]
    pub fn reads_own_write(&self) -> bool {
        self.variables_written
            .iter()
            .any(|slot| self.variables_read.binary_search(slot).is_ok())
    }

    pub fn merge(&mut self, other: &Accesses) {
        self.variables_read.extend_from_slice(&other.variables_read);
        self.variables_written
            .extend_from_slice(&other.variables_written);
        self.queries_read.extend_from_slice(&other.queries_read);
        self.normalize();
    }

    pub(crate) fn normalize(&mut self) {
        for list in [&mut self.variables_read, &mut self.variables_written] {
            list.sort_unstable();
            list.dedup();
        }
        self.queries_read.sort_unstable();
        self.queries_read.dedup();
    }
}
