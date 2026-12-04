use std::sync::Arc;

use mcrs_minecraft_datapack::{PackSource, ReadError, RootPacks, SelectedStack, read_vanilla};
use mcrs_minecraft_registries::{
    ContentPaths, Diagnostic, Diagnostics, Received, Registries, RegistryAdditions,
};

use crate::packs::DATAPACK_REPORT;
use crate::registries::declarations;
pub use crate::registry_load_error::RegistryLoadError;

pub fn load_registries(
    source: &dyn PackSource,
    additions: RegistryAdditions,
) -> Result<(Registries, Diagnostics), RegistryLoadError> {
    let RegistryAdditions {
        declarations: extra,
        embedded_packs,
        mut files,
        local_packs,
    } = additions;
    let packs = RootPacks::read(source)?;
    let declarations = declarations(&source.read(DATAPACK_REPORT)?, extra)?;

    let SelectedStack {
        stack,
        diagnostics: found,
    } = packs
        .stack(source.standard_packs(), &local_packs, embedded_packs)
        .map_err(RegistryLoadError::Pack)?;
    let mut diagnostics = Diagnostics::default();
    diagnostics.extend(found.into_iter().map(Diagnostic::Pack));
    let content = ContentPaths::new(&declarations);
    packs.read_files(source, &stack, &mut files, ".json", |path| {
        content.needs(path)
    })?;

    match Registries::load(declarations, Arc::new(stack), files) {
        Ok((registries, loaded)) => {
            diagnostics.extend(loaded);
            Ok((registries, diagnostics))
        }
        Err(failed) => {
            diagnostics.extend(failed);
            Err(RegistryLoadError::Load(diagnostics))
        }
    }
}

pub fn load_received(
    report: &[u8],
    received: &Received,
    vanilla: Option<&dyn PackSource>,
) -> Result<(Registries, Diagnostics), RegistryLoadError> {
    let declarations = declarations(report, Vec::new())?;
    let read = vanilla.map(|source| move |path: &str| read_vanilla(source, path));
    let known = read
        .as_ref()
        .map(|read| read as &dyn Fn(&str) -> Result<Vec<u8>, ReadError>);
    Registries::receive(declarations, received, known).map_err(RegistryLoadError::Load)
}

#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub use crate::test_registries::{
    assets, datapack_report, declared_registries, every_registry, from_pack, key_of, loaded_names,
    read_named, registries_declaring, sent_by, tag_members, test_additions, test_network,
    test_packs, test_registries, test_registries_with, workspace_root,
};
