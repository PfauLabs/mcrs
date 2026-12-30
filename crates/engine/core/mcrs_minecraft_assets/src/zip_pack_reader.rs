use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use bevy_asset::io::{AssetReader, AssetReaderError, PathStream, Reader, VecReader};
use bevy_tasks::futures_lite::stream;
use mcrs_minecraft_datapack::ZipPack;

pub(crate) struct ZipPackReader(pub(crate) ZipPack);

fn entry_name(path: &Path) -> Result<String, AssetReaderError> {
    let parts: Option<Vec<&str>> = path
        .components()
        .map(|part| match part {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    parts
        .map(|parts| parts.join("/"))
        .ok_or_else(|| AssetReaderError::NotFound(path.to_owned()))
}

fn at(path: &Path) -> impl FnOnce(std::io::Error) -> AssetReaderError + '_ {
    |error| match error.kind() {
        ErrorKind::NotFound => AssetReaderError::NotFound(path.to_owned()),
        _ => error.into(),
    }
}

impl AssetReader for ZipPackReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<Box<dyn Reader + 'a>, AssetReaderError> {
        let bytes = self.0.read(&entry_name(path)?).map_err(at(path))?;
        Ok(Box::new(VecReader::new(bytes)))
    }

    async fn read_meta<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<dyn Reader + 'a>, AssetReaderError> {
        let mut meta = path.as_os_str().to_owned();
        meta.push(".meta");
        Err::<Box<dyn Reader>, _>(AssetReaderError::NotFound(PathBuf::from(meta)))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        let listed = self.0.list(&entry_name(path)?).map_err(at(path))?;
        let paths: Vec<PathBuf> = listed
            .into_iter()
            .map(|entry| path.join(entry.name))
            .collect();
        Ok(Box::new(stream::iter(paths)))
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(self.0.is_directory(&entry_name(path)?))
    }
}
