use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack_wire::MAX_HASHED_ENTRIES;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol_translation_core::{Editor, Frame};

use crate::{Ctx, Handled};
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{MALFORMED, Malformed, TranslateError};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const HASH_LEN: usize = 4;
const CLICK_SLOT_LEN: usize = 3;
const SLOT_LEN: usize = 2;

pub(crate) fn hashed_extent<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], TranslateError> {
    let start = *input;
    VarInt::decode(input).map_err(|_| MALFORMED)?;
    VarInt::decode(input).map_err(|_| MALFORMED)?;
    for _ in 0..entry_count(input)? {
        VarInt::decode(input).map_err(|_| MALFORMED)?;
        *input = input.get(HASH_LEN..).ok_or(MALFORMED)?;
    }
    for _ in 0..entry_count(input)? {
        VarInt::decode(input).map_err(|_| MALFORMED)?;
    }
    start
        .get(..start.len().saturating_sub(input.len()))
        .ok_or(TranslateError::Internal)
}

pub fn entry_count(input: &mut &[u8]) -> Result<i32, TranslateError> {
    bounded(VarInt::decode(input).map_err(|_| MALFORMED)?.0)
}

fn bounded(count: i32) -> Result<i32, TranslateError> {
    match usize::try_from(count) {
        Ok(listed) if listed <= MAX_HASHED_ENTRIES => Ok(count),
        _ => Err(TranslateError::Malformed(Malformed::Body)),
    }
}

pub(crate) fn map_claim_with(
    e: &mut Editor<'_, '_>,
    remaps: &Remaps,
    component: impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    match *e.read::<u8>()?.value() {
        ABSENT => return Ok(()),
        PRESENT => {}
        _ => return Err(MALFORMED),
    }
    e.map_var_int(&remaps.item)?;
    e.read::<VarInt>()?;
    for _ in 0..bounded(e.read::<VarInt>()?.value().0)? {
        map_component(e, &component)?;
        e.bytes(HASH_LEN)?;
    }
    for _ in 0..bounded(e.read::<VarInt>()?.value().0)? {
        map_component(e, &component)?;
    }
    Ok(())
}

fn map_component(
    e: &mut Editor<'_, '_>,
    component: &impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    let id = e.read::<VarInt>()?;
    let source = u32::try_from(id.value().0).map_err(|_| MALFORMED)?;
    let target = component(source)?;
    e.replace_var_int(&id, target)?;
    Ok(())
}

pub fn container_click<S>(c: &mut Ctx<'_, S>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    container_click_with(
        c,
        frame,
        |_, _| Ok(false),
        |remaps, id| remaps.data_component_type.wire(id),
    )
}

pub fn container_click_with<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    never_matches: impl Fn(&Remaps, &[u8]) -> Result<bool, TranslateError>,
    component: impl Fn(&Remaps, u32) -> Result<i32, TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let remaps = &c.hop.up;
    let session = &mut *c.session;
    let resynced = &mut session.counters.resynced;
    c.out
        .edit(target, frame.body, |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.bytes(CLICK_SLOT_LEN)?;
            e.read::<VarInt>()?;
            let changed = e.read::<VarInt>()?.value().0;
            if changed < 0 {
                return Err(MALFORMED);
            }
            for _ in 0..changed {
                e.bytes(SLOT_LEN)?;
                claim(resynced, remaps, e, &never_matches, &component)?;
            }
            claim(resynced, remaps, e, &never_matches, &component)?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(MALFORMED)
            }
        })
        .map(|()| Handled::Done)
}

pub fn can_hold_unsafe_value(component: DataComponentType) -> bool {
    matches!(
        component,
        DataComponentType::UseRemainder
            | DataComponentType::ChargedProjectiles
            | DataComponentType::BundleContents
            | DataComponentType::PotDecorations
            | DataComponentType::Container
            | DataComponentType::SulfurCubeContent
            | DataComponentType::Lock
            | DataComponentType::CanBreak
            | DataComponentType::CanPlaceOn
            | DataComponentType::EntityData
            | DataComponentType::BlockEntityData
            | DataComponentType::Bees
    )
}

fn claim(
    resynced: &mut u64,
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
    never_matches: &impl Fn(&Remaps, &[u8]) -> Result<bool, TranslateError>,
    component: &impl Fn(&Remaps, u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&PRESENT) {
        rest = rest.get(1..).ok_or(MALFORMED)?;
        let extent = hashed_extent(&mut rest)?;
        if never_matches(remaps, extent)? {
            let mut item = extent;
            let item = u32::try_from(VarInt::decode(&mut item).map_err(|_| MALFORMED)?.0)
                .map_err(|_| MALFORMED)?;
            let item =
                i32::try_from(remaps.item.map(item)?).map_err(|_| TranslateError::Internal)?;
            let field = e.read_to(rest)?;
            let empty = (VarInt(0), VarInt(0), VarInt(0));
            e.replace(&field, &(VarInt(PRESENT.into()), VarInt(item), empty))?;
            *resynced = resynced.saturating_add(1);
            return Ok(());
        }
    }
    map_claim_with(e, remaps, |id| component(remaps, id))
}
