#[cfg(not(feature = "client-jar"))]
use std::path::PathBuf;

#[cfg(feature = "client-jar")]
use mcrs_minecraft_client_jar::ClientJar;
use mcrs_minecraft_datapack::PackStorage;

#[derive(Clone, Debug)]
pub enum DataPack {
    Pack(PackStorage),
    #[cfg(feature = "client-jar")]
    ClientJar(ClientJar),
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DataPackError {
    #[cfg(feature = "client-jar")]
    #[error("the vanilla data pack: {0}")]
    ClientJar(#[from] mcrs_minecraft_client_jar::VanillaDataError),
}

impl DataPack {
    pub fn resolve(&self) -> Result<PackStorage, DataPackError> {
        match self {
            DataPack::Pack(pack) => Ok(pack.clone()),
            #[cfg(feature = "client-jar")]
            DataPack::ClientJar(jar) => Ok(mcrs_minecraft_client_jar::vanilla_pack(
                jar,
                &mcrs_minecraft_client_jar::Progress::default(),
            )?),
        }
    }
}

impl Default for DataPack {
    #[cfg(feature = "client-jar")]
    fn default() -> Self {
        DataPack::ClientJar(ClientJar::InstalledOrDownloaded)
    }

    #[cfg(not(feature = "client-jar"))]
    fn default() -> Self {
        DataPack::Pack(PackStorage::Directory(PathBuf::from("assets/minecraft")))
    }
}
