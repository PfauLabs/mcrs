use mcrs_minecraft_resource::{Registered, RegistryKey, ResourceLocation};

pub const STRUCTURE_PIECE: RegistryKey<crate::structure_piece_keys::StructurePieceType> =
    <crate::structure_piece_keys::StructurePieceType as Registered>::REGISTRY;

pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, &[ResourceLocation<'static>])] = &[(
    STRUCTURE_PIECE.location(),
    crate::structure_piece_keys::StructurePieceType::ENTRIES,
)];
