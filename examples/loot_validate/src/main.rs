use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use mcrs_minecraft_block::definition::{CORPUS_DIRECTORY, build_vanilla_block_definitions};
use mcrs_minecraft_client_jar::{ClientJar, Progress, vanilla_pack};
use mcrs_minecraft_datapack::{DirectoryPacks, Level, PackDiagnostic, PackSource, read_json_files};
use mcrs_minecraft_item::definition::CORPUS_DIRECTORY as ITEM_CORPUS_DIRECTORY;
use mcrs_minecraft_item_registries::loaded_items::items_from_files;
use mcrs_minecraft_loot_table_bake::{LootIssue, add_loot_tables, bake_loot_tables};
use mcrs_minecraft_registries::Diagnostic;
use mcrs_minecraft_registry_load::{Loaded, RegistryAdditions, load_stacked};

const USAGE: &str = "usage: mcrs_minecraft_loot_validate \
                     <data pack directory> <assets directory>";

const NOT_RUN: u8 = 2;

fn main() -> ExitCode {
    match run() {
        Ok(findings) => {
            for diagnostic in &findings.diagnostics {
                println!("{diagnostic}");
            }
            for issue in &findings.issues {
                println!("{issue}");
            }
            if findings.fail() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::from(NOT_RUN)
        }
    }
}

struct Findings {
    diagnostics: Vec<Diagnostic>,
    issues: Vec<LootIssue>,
}

impl Findings {
    fn fail(&self) -> bool {
        !self.issues.is_empty()
            || self
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.level() == Level::Error)
    }
}

fn run() -> anyhow::Result<Findings> {
    let mut args = env::args_os().skip(1);
    let pack = PathBuf::from(args.next().context(USAGE)?);
    let assets = PathBuf::from(args.next().context(USAGE)?);
    anyhow::ensure!(args.next().is_none(), USAGE);
    let vanilla = vanilla_pack(&ClientJar::InstalledOrDownloaded, &Progress::default())?;
    let packs = DirectoryPacks::new(assets, vanilla).with_pack(&pack)?;
    let name = packs
        .standard_packs()
        .first()
        .cloned()
        .context("the data pack has no name")?;
    let pack_id = format!("file/{name}");
    let mut additions = RegistryAdditions::default();
    add_loot_tables(&mut additions);
    let Loaded {
        registries,
        diagnostics,
        ..
    } = load_stacked(&packs, additions)?;
    let mut reported = Vec::new();
    for diagnostic in diagnostics {
        if let Diagnostic::Pack(
            PackDiagnostic::MissingPack { pack }
            | PackDiagnostic::UnavailablePack { pack, .. }
            | PackDiagnostic::UnknownCompatibility { pack, .. },
        ) = &diagnostic
            && *pack == pack_id
        {
            anyhow::bail!("{diagnostic}");
        }
        let other_pack = named_pack(&diagnostic).is_some_and(|pack| pack != pack_id);
        if diagnostic.level() != Level::Info && !other_pack {
            reported.push(diagnostic);
        }
    }
    let (blocks, _) = build_vanilla_block_definitions(read_json_files(&packs, CORPUS_DIRECTORY)?)?;
    let items = items_from_files(
        read_json_files(&packs, ITEM_CORPUS_DIRECTORY)?,
        &registries,
        &blocks,
    )?;
    let (_, issues) = bake_loot_tables(&blocks, &registries, &items.table)?;
    Ok(Findings {
        diagnostics: reported,
        issues,
    })
}

fn named_pack(diagnostic: &Diagnostic) -> Option<&str> {
    match diagnostic {
        Diagnostic::Pack(
            PackDiagnostic::MissingPack { pack }
            | PackDiagnostic::UnavailablePack { pack, .. }
            | PackDiagnostic::UnknownCompatibility { pack, .. }
            | PackDiagnostic::OverlaySkipped { pack, .. }
            | PackDiagnostic::PackFeaturesDisabled { pack, .. }
            | PackDiagnostic::PackFound { pack }
            | PackDiagnostic::PackNotAppended { pack, .. }
            | PackDiagnostic::FilterIgnored { pack, .. }
            | PackDiagnostic::InvalidFileName { pack, .. },
        )
        | Diagnostic::TagFileSkipped { pack, .. }
        | Diagnostic::Entry {
            pack: Some(pack), ..
        } => Some(pack),
        _ => None,
    }
}
