use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::TranslateError;

const WORDS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatedIds {
    Keep,
    Drop,
}

#[derive(Default)]
struct Seen([u64; WORDS]);

impl Seen {
    fn first(&mut self, id: i32) -> Result<bool, TranslateError> {
        let id = u32::try_from(id).map_err(|_| TranslateError::Internal)?;
        let word = usize::try_from(id / u64::BITS)
            .ok()
            .and_then(|word| self.0.get_mut(word))
            .ok_or(TranslateError::Internal)?;
        let bit = 1u64 << (id % u64::BITS);
        let first = *word & bit == 0;
        *word |= bit;
        Ok(first)
    }
}

pub fn id_set(
    e: &mut Editor<'_, '_>,
    remap: &Remap,
    repeated: RepeatedIds,
) -> Result<(), TranslateError> {
    if repeated == RepeatedIds::Keep {
        return e.holder_set(remap);
    }
    mapped_id_set(e, |id| remap.wire(id))
}

pub fn mapped_id_set(
    e: &mut Editor<'_, '_>,
    map: impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    let listed = e.read::<VarInt>()?;
    let Some(ids) = listed.value().0.checked_sub(1).filter(|ids| *ids >= 0) else {
        return match listed.value().0 {
            0 => e.read::<&[u8]>().map(drop),
            _ => Err(MALFORMED),
        };
    };
    let kept = distinct(e, map, ids)?;
    e.recount(
        &listed,
        kept.checked_add(1).ok_or(TranslateError::Internal)?,
    )
}

pub(crate) fn id_list(
    e: &mut Editor<'_, '_>,
    remap: &Remap,
    repeated: RepeatedIds,
) -> Result<(), TranslateError> {
    let listed = e.read::<VarInt>()?;
    let ids = listed.value().0;
    if repeated == RepeatedIds::Keep {
        return (0..ids).try_for_each(|_| e.map_var_int(remap).map(drop));
    }
    let kept = distinct(e, |id| remap.wire(id), ids)?;
    e.recount(&listed, kept)
}

fn distinct(
    e: &mut Editor<'_, '_>,
    map: impl Fn(u32) -> Result<i32, TranslateError>,
    ids: i32,
) -> Result<u32, TranslateError> {
    let mut seen = Seen::default();
    let mut kept = 0u32;
    for _ in 0..ids {
        let id = e.read::<VarInt>()?;
        let source = u32::try_from(id.value().0).map_err(|_| MALFORMED)?;
        let target = map(source)?;
        if seen.first(target)? {
            e.replace_var_int(&id, target)?;
            kept = kept.checked_add(1).ok_or(TranslateError::Internal)?;
        } else {
            e.remove(&id)?;
        }
    }
    Ok(kept)
}
