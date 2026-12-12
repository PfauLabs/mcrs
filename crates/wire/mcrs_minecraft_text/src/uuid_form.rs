use mcrs_minecraft_codec::IntArray;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use serde::{Serialize, de};
use uuid::Uuid;

pub(crate) fn serialize<S: serde::Serializer>(uuid: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    mcrs_minecraft_profile::uuid_ints(*uuid).serialize(s)
}

const HYPHENATED_LENGTH: usize = 36;

fn from_string(v: &str) -> Result<Uuid, String> {
    Uuid::try_parse(v)
        .ok()
        .filter(|_| v.len() == HYPHENATED_LENGTH && v.matches('-').count() == 4)
        .ok_or_else(|| format!("Invalid UUID string: {v}"))
}

pub(crate) fn read<E: de::Error>(tag: NbtTag) -> Result<Uuid, E> {
    match tag {
        NbtTag::String(v) => {
            from_string(&v).map_err(|e| E::custom(format_args!("Invalid UUID {v}: {e}")))
        }
        other => from_tag::<IntArray<4>>(other)
            .map(mcrs_minecraft_profile::ints_uuid)
            .map_err(E::custom),
    }
}
