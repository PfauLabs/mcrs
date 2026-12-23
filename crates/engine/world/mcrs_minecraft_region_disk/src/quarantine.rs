use std::io;
use std::path::{Path, PathBuf};

use mcrs_voxel::ColumnPos;
use mcrs_voxel::RegionPos;

use crate::column_damage::RegionDamage;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CopyFailure {
    #[error("no quarantine directory is set")]
    NoDirectory,
    #[error("{message}")]
    Io {
        kind: io::ErrorKind,
        message: String,
    },
}

impl From<io::Error> for CopyFailure {
    fn from(error: io::Error) -> Self {
        Self::Io {
            kind: error.kind(),
            message: error.to_string(),
        }
    }
}

pub(crate) fn quarantine_region(
    root: &Path,
    region_dir: &Path,
    at: RegionPos,
    externals: &[ColumnPos],
    damage: &RegionDamage,
) -> io::Result<PathBuf> {
    let region_root = root.join(format!("r.{}.{}", at.x, at.z));
    std::fs::create_dir_all(&region_root)?;
    let attempt = next_attempt(&region_root)?;
    let result = fill_attempt(&attempt, region_dir, at, externals, damage);
    if result.is_err()
        && let Err(error) = std::fs::remove_dir_all(&attempt)
    {
        tracing::warn!(path = %attempt.display(), "cannot remove the failed quarantine attempt: {error}");
    }
    result.map(|()| attempt)
}

fn next_attempt(root: &Path) -> io::Result<PathBuf> {
    let mut number = 1u32;
    loop {
        let attempt = root.join(format!("attempt-{number}"));
        match std::fs::create_dir(&attempt) {
            Ok(()) => return Ok(attempt),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                number = number.saturating_add(1);
            }
            Err(error) => return Err(error),
        }
    }
}

fn fill_attempt(
    attempt: &Path,
    region_dir: &Path,
    at: RegionPos,
    externals: &[ColumnPos],
    damage: &RegionDamage,
) -> io::Result<()> {
    let region_name = format!("r.{}.{}.mca", at.x, at.z);
    copy_durably(&region_dir.join(&region_name), &attempt.join(&region_name))?;
    for pos in externals {
        let name = format!("c.{}.{}.mcc", pos.x, pos.z);
        match copy_durably(&region_dir.join(&name), &attempt.join(&name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            copied => copied?,
        }
    }
    let report: String = damage
        .0
        .iter()
        .map(|damaged| format!("{damaged}\n"))
        .collect();
    std::fs::write(attempt.join("report.txt"), report)
}

fn copy_durably(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::copy(from, to)?;
    std::fs::File::open(to)?.sync_all()
}
