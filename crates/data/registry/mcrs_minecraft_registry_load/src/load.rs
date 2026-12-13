use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::mem;

use mcrs_minecraft_datapack::{
    PackContent, PackDiagnostic, PackFile, PackFiles, PackSource, PackStack, RootPacks,
    SelectedStack, StackedPack,
};
use mcrs_minecraft_game_registries::registries::{
    DATAPACK_REPORT, REGISTRY_REPORT, Reports, declarations,
};
use mcrs_minecraft_registries::{
    Coverage, Declaration, Diagnostic, Diagnostics, Entry, EntryTable, Origin, Registries,
    RegistriesBuilder, RegistryInput, Source, Stage, TagFill,
};
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::content_paths::ContentPaths;
use crate::load_error::RegistryLoadError;
use crate::registry_additions::RegistryAdditions;
use crate::tag_file::{pack_id, resolve_tags};

pub struct Loaded {
    pub registries: Registries,
    pub diagnostics: Diagnostics,
    pub stack: PackStack,
}

pub fn load_stacked(
    source: &dyn PackSource,
    mut additions: RegistryAdditions,
) -> Result<Loaded, RegistryLoadError> {
    let reports = Reports {
        datapack: &source.read(DATAPACK_REPORT)?,
        registries: &source.read(REGISTRY_REPORT)?,
    };
    let extra = mem::take(&mut additions.declarations);
    let declarations = declarations(reports, extra).map_err(RegistryLoadError::Declarations)?;
    let builder = RegistriesBuilder::new(declarations).map_err(RegistryLoadError::Load)?;
    load_packs(source, builder, additions)
}

pub fn load_packs(
    source: &dyn PackSource,
    builder: RegistriesBuilder,
    additions: RegistryAdditions,
) -> Result<Loaded, RegistryLoadError> {
    let RegistryAdditions {
        embedded_packs,
        mut files,
        local_packs,
        ..
    } = additions;
    let packs = RootPacks::read(source)?;
    let SelectedStack {
        stack,
        diagnostics: found,
    } = packs
        .stack(source.standard_packs(), &local_packs, embedded_packs)
        .map_err(RegistryLoadError::Pack)?;
    let mut diagnostics = Diagnostics::default();
    diagnostics.extend(found.into_iter().map(Diagnostic::Pack));
    let content = ContentPaths::new(builder.declarations());
    packs.read_files(source, &stack, &mut files, ".json", |path| {
        content.needs(path)
    })?;

    match load(builder, &stack, files) {
        Ok((registries, loaded)) => {
            diagnostics.extend(loaded);
            Ok(Loaded {
                registries,
                diagnostics,
                stack,
            })
        }
        Err(failed) => {
            diagnostics.extend(failed);
            Err(RegistryLoadError::Load(diagnostics))
        }
    }
}

pub fn load(
    builder: RegistriesBuilder,
    stack: &PackStack,
    mut files: PackFiles,
) -> Result<(Registries, Diagnostics), Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    let (visible, ignored) = stack.files(&mut files);
    diagnostics.extend(ignored.into_iter().map(Diagnostic::Pack));
    let routed = route(builder.declarations(), stack, visible, &mut diagnostics);
    let loader = Loader {
        stack,
        routed,
        fresh: builder.previous().is_none(),
    };
    match builder.build(loader) {
        Ok((registries, loaded)) => {
            diagnostics.extend(loaded);
            Ok((registries, diagnostics))
        }
        Err(failed) => {
            diagnostics.extend(failed);
            Err(diagnostics)
        }
    }
}

#[derive(Default)]
struct Files<'f> {
    entries: BTreeMap<ResourceLocationBuf, PackFile<'f>>,
    tags: BTreeMap<ResourceLocationBuf, Vec<PackFile<'f>>>,
}

struct Loader<'a, 'f> {
    stack: &'a PackStack,
    routed: HashMap<ResourceLocationBuf, Files<'f>>,
    fresh: bool,
}

impl<'f> RegistryInput<'f> for Loader<'_, 'f> {
    const COVERAGE: Coverage = Coverage::Full;

    fn entries(&mut self, declaration: &Declaration) -> Vec<Entry<'f>> {
        let Some(files) = self.routed.get_mut(declaration.key()) else {
            return Vec::new();
        };
        let mut entries: Vec<_> = mem::take(&mut files.entries).into_iter().collect();
        entries.sort_by(|a, b| entry_file_order(&a.0, &b.0));
        (entries.into_iter())
            .map(|(name, file)| {
                let origin = file.pack.index();
                Entry::sourced(name, Some(origin), source(file))
            })
            .collect()
    }

    fn tags(&mut self, declaration: &Declaration, entries: EntryTable<'_>) -> TagFill {
        let files = (self.routed.get_mut(declaration.key()))
            .map(|files| mem::take(&mut files.tags))
            .unwrap_or_default();
        resolve_tags(
            declaration.key(),
            entries,
            files,
            self.stack,
            self.fresh && declaration.stage() != Stage::Static,
        )
    }

    fn origins(&self, _stage: Stage) -> Vec<Origin> {
        (self.stack.packs().iter())
            .map(|pack| Origin::new(pack.id(), pack.known_pack().is_some()))
            .collect()
    }
}

fn entry_file_order(a: &ResourceLocationBuf, b: &ResourceLocationBuf) -> Ordering {
    const SUFFIX: &[u8] = b".json";
    a.path()
        .bytes()
        .chain(SUFFIX.iter().copied())
        .cmp(b.path().bytes().chain(SUFFIX.iter().copied()))
        .then_with(|| a.namespace().cmp(b.namespace()))
}

fn source(file: PackFile<'_>) -> Source<'_> {
    match file.content {
        PackContent::Bytes(bytes) => Source::File {
            path: file.path,
            bytes,
        },
        PackContent::Value(value) => Source::Typed(value),
    }
}

fn route<'f>(
    declarations: &[Declaration],
    stack: &PackStack,
    files: Vec<PackFile<'f>>,
    diagnostics: &mut Diagnostics,
) -> HashMap<ResourceLocationBuf, Files<'f>> {
    let content = ContentPaths::new(declarations);
    let mut routed: HashMap<ResourceLocationBuf, Files<'f>> = HashMap::new();
    for file in files {
        let Some(owner) = content.owner(file.relative) else {
            continue;
        };
        let tag = owner.tag;
        let key = owner.declaration.key();
        let name = match owner.below.strip_suffix(".json") {
            Some(stem) => ResourceLocationBuf::new(file.namespace, stem).ok(),
            None if ResourceLocationBuf::new(file.namespace, file.relative).is_ok() => continue,
            None => None,
        };
        let Some(name) = name else {
            diagnostics.extend([Diagnostic::Pack(PackDiagnostic::InvalidFileName {
                pack: pack_id(stack, file.pack),
                zip: stack.get(file.pack).is_some_and(StackedPack::is_zip),
                namespace: file.namespace.to_owned(),
                path: file.relative.to_owned(),
            })]);
            continue;
        };
        let files = routed.entry(key.clone()).or_default();
        if tag {
            files.tags.entry(name).or_default().push(file);
        } else {
            files.entries.insert(name, file);
        }
    }
    routed
}
