use std::fmt;
use std::path::PathBuf;

use mcrs_minecraft_region_file::RegionErrorKind;

use crate::arguments::Mode;

#[derive(Debug)]
pub struct Report {
    pub dimension: String,
    pub mode: Mode,
    pub regions: usize,
    pub chunks: u64,
    pub removed: u64,
    pub freed: u64,
    pub untouched: Vec<UntouchedRegion>,
}

#[derive(Debug)]
pub struct UntouchedRegion {
    pub path: PathBuf,
    pub damage: RegionErrorKind,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (removed, freed) = match self.mode {
            Mode::Report => ("to remove", "to free"),
            Mode::Apply => ("removed", "freed"),
        };
        write!(
            f,
            "{}: {} regions, {} chunks, {} chunks {removed}, {} bytes {freed}, \
             {} regions untouched because of damage",
            self.dimension,
            self.regions,
            self.chunks,
            self.removed,
            self.freed,
            self.untouched.len()
        )?;
        for UntouchedRegion { path, damage } in &self.untouched {
            write!(f, "\n  {}: {damage}", path.display())?;
        }
        Ok(())
    }
}
