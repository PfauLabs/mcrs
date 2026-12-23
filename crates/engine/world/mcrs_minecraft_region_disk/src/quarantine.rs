use std::io;
use std::path::{Path, PathBuf};

use mcrs_voxel::ColumnPos;
use mcrs_voxel::RegionPos;

use crate::column_damage::RegionDamage;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CopyFailure {
    #[error("no quarantine directory is set")]
    NoDirectory,
    #[error("{}", io::Error::from_raw_os_error(*.0))]
    Os(i32),
    #[error("{0}")]
    Io(io::ErrorKind),
}

impl From<io::Error> for CopyFailure {
    fn from(error: io::Error) -> Self {
        error
            .raw_os_error()
            .map_or(Self::Io(error.kind()), Self::Os)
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
    let partial = region_root.join("partial");
    remove_partial(&partial)?;
    std::fs::create_dir_all(&partial)?;
    let copied = fill_attempt(&partial, region_dir, at, externals, damage)
        .and_then(|()| unused_attempt(&region_root))
        .and_then(|attempt| std::fs::rename(&partial, &attempt).map(|()| attempt));
    if copied.is_err()
        && let Err(error) = remove_partial(&partial)
    {
        tracing::warn!(path = %partial.display(), "cannot remove the failed quarantine copy, the next copy of the region replaces it: {error}");
    }
    copied
}

fn remove_partial(partial: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(partial) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn unused_attempt(root: &Path) -> io::Result<PathBuf> {
    let mut number = 1u32;
    loop {
        let attempt = root.join(format!("attempt-{number}"));
        if !attempt.try_exists()? {
            return Ok(attempt);
        }
        number = number.saturating_add(1);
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
