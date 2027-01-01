use crate::bench_error::BenchError;
use mcrs_minecraft_region_file::RegionFile;
use mcrs_voxel::ColumnPos;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, serde::Serialize)]
pub struct Verification {
    pub expected: u32,
    pub full: u32,
    pub other_status: u32,
    pub unreadable: u32,
}

impl Verification {
    pub fn passed(&self) -> bool {
        self.full == self.expected && self.other_status == 0 && self.unreadable == 0
    }
}

const PREFIX: usize = 4096;

fn region_dir(world: &Path) -> Option<PathBuf> {
    ["dimensions/minecraft/overworld/region", "region"]
        .iter()
        .map(|part| world.join(part))
        .find(|dir| dir.is_dir())
}

pub fn verify(world: &Path, radius: i32) -> Result<Verification, BenchError> {
    let dir = region_dir(world).ok_or(BenchError::NoRegionFolder)?;
    let side = 2 * radius as u32;
    let mut result = Verification {
        expected: side * side,
        ..Verification::default()
    };
    let inside =
        |pos: ColumnPos| (-radius..radius).contains(&pos.x) && (-radius..radius).contains(&pos.z);
    let entries = fs::read_dir(&dir).map_err(BenchError::file(&dir))?;
    for entry in entries {
        let entry = entry.map_err(BenchError::file(&dir))?;
        if entry.path().extension().is_none_or(|ext| ext != "mca") {
            continue;
        }
        let file = RegionFile::open(entry.path())?;
        for pos in file.header().present().filter(|&pos| inside(pos)) {
            match file.read_nbt(pos) {
                Ok(Some(nbt)) => match status_of(&nbt) {
                    Some(status) if status == "minecraft:full" || status == "full" => {
                        result.full += 1;
                    }
                    Some(_) => result.other_status += 1,
                    None => result.unreadable += 1,
                },
                _ => result.unreadable += 1,
            }
        }
    }
    Ok(result)
}

fn status_of(nbt: &[u8]) -> Option<String> {
    const NAMES: [&[u8]; 2] = [b"\x00\x06status", b"\x00\x06Status"];
    let nbt = nbt.get(..PREFIX.min(nbt.len()))?;
    let at = NAMES.iter().find_map(|name| {
        nbt.windows(name.len())
            .position(|w| w == *name)
            .map(|p| p + name.len())
    })?;
    let length = u16::from_be_bytes(nbt.get(at..at + 2)?.try_into().ok()?) as usize;
    let text = nbt.get(at + 2..at + 2 + length)?;
    Some(String::from_utf8_lossy(text).into_owned())
}
