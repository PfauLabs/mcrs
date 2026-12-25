use std::path::Path;

use rustc_data_structures::fx::FxHashSet;
use rustc_hir::HirId;
use rustc_hir::Path as HirPath;
use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_hir::def_id::LocalDefId;
use rustc_hir::intravisit::Visitor;
use rustc_hir::intravisit::walk_body;
use rustc_hir::intravisit::walk_path;
use rustc_middle::ty::TyCtxt;

use crate::anchors::adt_of;
use crate::anchors::in_cfg_test;
use crate::lints::SERDE_BUFFER;
use crate::lints::emit;

const SERDE_CRATES: [&str; 2] = ["serde", "serde_core"];
const BUFFER_TYPES: [&str; 6] = [
    "Content",
    "ContentDeserializer",
    "ContentRefDeserializer",
    "ContentVisitor",
    "FlatMapDeserializer",
    "TaggedContentVisitor",
];
const TOOLS_DIRECTORY: &str = "tools";

pub fn check(tcx: TyCtxt<'_>) {
    if is_tool() {
        return;
    }
    let mut reported = FxHashSet::default();
    for owner in tcx.hir_body_owners() {
        let mut search = BufferSearch { tcx, found: false };
        walk_body(&mut search, tcx.hir_body_owned_by(owner));
        if !search.found {
            continue;
        }
        let reader = reader_type(tcx, owner);
        let hir_id = tcx.local_def_id_to_hir_id(reader);
        if in_cfg_test(tcx, hir_id) || !reported.insert(reader) {
            continue;
        }
        let def = reader.to_def_id();
        let span = tcx.def_ident_span(def).unwrap_or_else(|| tcx.def_span(def));
        emit(tcx, SERDE_BUFFER, hir_id, span, |diag| {
            diag.primary_message(format!(
                "`{}` reads through the buffer of serde, which loses the format of the value",
                tcx.def_path_str(def)
            ));
            diag.help("put `#[data_value]` above the derive; it reads `tag`, `untagged` and `flatten` from a `DataValue`");
        });
    }
}

fn is_tool() -> bool {
    std::env::var_os("CARGO_MANIFEST_DIR").is_some_and(|manifest| {
        Path::new(&manifest)
            .ancestors()
            .skip(1)
            .take(2)
            .any(|parent| parent.ends_with(TOOLS_DIRECTORY))
    })
}

fn reader_type(tcx: TyCtxt<'_>, owner: LocalDefId) -> LocalDefId {
    tcx.hir_parent_id_iter(tcx.local_def_id_to_hir_id(owner))
        .filter_map(|id| implemented_type(tcx, id))
        .last()
        .unwrap_or(owner)
}

fn implemented_type(tcx: TyCtxt<'_>, id: HirId) -> Option<LocalDefId> {
    let def = id.as_owner()?.to_def_id();
    if !matches!(tcx.def_kind(def), DefKind::Impl { .. }) {
        return None;
    }
    adt_of(tcx.type_of(def).instantiate_identity().skip_normalization())?.as_local()
}

struct BufferSearch<'tcx> {
    tcx: TyCtxt<'tcx>,
    found: bool,
}

impl<'tcx> Visitor<'tcx> for BufferSearch<'tcx> {
    fn visit_path(&mut self, path: &HirPath<'tcx>, _: HirId) {
        let buffer = path.res.opt_def_id();
        self.found |= buffer.is_some_and(|def| is_buffer(self.tcx, def));
        walk_path(self, path);
    }
}

fn is_buffer(tcx: TyCtxt<'_>, def: DefId) -> bool {
    matches!(tcx.def_kind(def), DefKind::Struct | DefKind::Enum)
        && SERDE_CRATES.contains(&tcx.crate_name(def.krate).as_str())
        && BUFFER_TYPES.contains(&tcx.item_name(def).as_str())
}
