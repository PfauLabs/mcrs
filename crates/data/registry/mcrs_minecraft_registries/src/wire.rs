use std::io::Write;
use std::sync::Arc;

use derive_where::derive_where;
use mcrs_minecraft_resource::{Registered, ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_resource_id::{Id, ResolveError};
use mcrs_minecraft_wire::{
    Context, Decode, Encode, ErrorKind, FromWire, Result, VarInt, WireId, WireNames,
};

use crate::refs::{Checked, Named, Ref, Refs, Resolved};
use crate::static_key::StaticEntry;
use crate::tags::IdSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wire;

impl Refs for Wire {
    type Id<R: Registered> = WireId<R>;
    type Set<R: Registered> = WireSet<R>;
    type Nbt = Named;
    type Value<T: Checked> = T::Wire;

    fn id_of<R: StaticEntry>(entry: R) -> WireId<R> {
        entry.id().into()
    }
}

#[derive_where(Clone, PartialEq, Eq, Debug)]
pub enum WireSet<R> {
    Tag(TagKeyBuf<R>),
    List(Box<[WireId<R>]>),
}

impl<R: Registered> FromWire for IdSet<R> {
    type Wire = WireSet<R>;

    fn from_wire<C: WireNames>(wire: WireSet<R>, ctx: &C) -> Result<Self, ResolveError> {
        match wire {
            WireSet::Tag(tag) => ctx.tag(&tag).map(IdSet::Tag),
            WireSet::List(ids) => {
                Vec::from_wire(ids.into_vec(), ctx).map(|ids| IdSet::List(ids.into()))
            }
        }
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<WireSet<R>, ResolveError> {
        match self {
            IdSet::Tag(tag) => ctx
                .tag_name(*tag)
                .map(|name| WireSet::Tag(TagKeyBuf::from_location(name.clone())))
                .ok_or_else(|| ResolveError::new(format!("no tag is numbered {}", tag.number()))),
            IdSet::List(ids) => Ok(WireSet::List(
                ids.iter().copied().map(WireId::from).collect(),
            )),
        }
    }
}

impl<R: Registered, V: FromWire<Wire: Clone>> FromWire for Ref<Resolved, R, V> {
    type Wire = Ref<Wire, R, V::Wire>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        match wire {
            Ref::Id(id) => Id::from_wire(id, ctx).map(Ref::Id),
            Ref::Inline(value) => V::from_wire(Arc::unwrap_or_clone(value), ctx)
                .map(|value| Ref::Inline(Arc::new(value))),
        }
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        match self {
            Ref::Id(id) => Ok(Ref::Id((*id).into())),
            Ref::Inline(value) => value.to_wire(ctx).map(|value| Ref::Inline(Arc::new(value))),
        }
    }
}

pub fn encode_holder_id(reference: Option<u16>, w: impl Write) -> Result<()> {
    VarInt(reference.map_or(0, |id| i32::from(id).saturating_add(1))).encode(w)
}

pub fn decode_holder_id(r: &mut &[u8]) -> Result<Option<u16>> {
    let VarInt(raw) = VarInt::decode(r)?;
    if raw == 0 {
        return Ok(None);
    }
    raw.checked_sub(1)
        .and_then(|id| u16::try_from(id).ok())
        .map(Some)
        .with_context(|| format!("holder id {raw} is outside 0..=65536"))
}

impl<R: Registered, V: Encode> Encode for Ref<Wire, R, V> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Ref::Id(id) => encode_holder_id(Some(id.number()), w),
            Ref::Inline(value) => {
                encode_holder_id(None, &mut w)?;
                value.encode(w)
            }
        }
    }
}

impl<'a, R: Registered, V: Decode<'a>> Decode<'a> for Ref<Wire, R, V> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(match decode_holder_id(r)? {
            Some(id) => Ref::Id(WireId::new(id)),
            None => Ref::Inline(Arc::new(V::decode(r)?)),
        })
    }
}

impl<R> Encode for WireSet<R> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            WireSet::Tag(tag) => {
                VarInt(0).encode(&mut w)?;
                tag.location().encode(w)
            }
            WireSet::List(ids) => {
                let len = ids.len().saturating_add(1);
                let max = i32::MAX as usize;
                let len = i32::try_from(len).map_err(|_| ErrorKind::TooLong { len, max })?;
                VarInt(len).encode(&mut w)?;
                for id in ids {
                    id.encode(&mut w)?;
                }
                Ok(())
            }
        }
    }
}

impl<R> Decode<'_> for WireSet<R> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let raw = VarInt::decode(r)?.0;
        let Ok(raw) = usize::try_from(raw) else {
            return Err(ErrorKind::NegativeLength(raw).into());
        };
        if raw == 0 {
            return Ok(WireSet::Tag(TagKeyBuf::from_location(
                ResourceLocationBuf::decode(r)?,
            )));
        }
        let len = raw.saturating_sub(1);
        let mut ids = Vec::with_capacity(len.min(r.len()));
        for _ in 0..len {
            ids.push(WireId::decode(r)?);
        }
        Ok(WireSet::List(ids.into()))
    }
}
