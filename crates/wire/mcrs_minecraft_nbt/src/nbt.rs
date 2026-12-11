use std::io::{Read, Seek};

use crate::encoding::{BigEndian, NbtEncoding};
use crate::nbt_read_helper::{NbtReadHelper, get_nbt_string};
use crate::nbt_tag::NbtCompound;
use crate::write_adaptor::WriteAdaptor;
use crate::{COMPOUND_ID, Error};
use bytes::Bytes;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Nbt {
    pub name: String,
    pub root_tag: NbtCompound,
}

impl Nbt {
    pub fn new(name: String, tag: NbtCompound) -> Self {
        Nbt {
            name,
            root_tag: tag,
        }
    }

    pub fn read<R: Read + Seek>(reader: &mut NbtReadHelper<R, BigEndian>) -> Result<Nbt, Error> {
        Self::read_with::<R, BigEndian>(reader)
    }

    pub fn read_with<R: Read + Seek, E: NbtEncoding>(
        reader: &mut NbtReadHelper<R, E>,
    ) -> Result<Nbt, Error> {
        let tag_type_id = reader.read_root_kind()?;

        if tag_type_id != COMPOUND_ID {
            return Err(Error::NoRootCompound(tag_type_id));
        }

        let name = get_nbt_string(reader)?;
        reader.push_depth()?;
        let root_tag = NbtCompound::deserialize_content(reader)?;
        reader.pop_depth();
        Ok(Nbt { name, root_tag })
    }

    pub fn read_unnamed<R: Read + Seek>(
        reader: &mut NbtReadHelper<R, BigEndian>,
    ) -> Result<Nbt, Error> {
        Self::read_unnamed_with::<R, BigEndian>(reader)
    }

    pub fn read_unnamed_with<R: Read + Seek, E: NbtEncoding>(
        reader: &mut NbtReadHelper<R, E>,
    ) -> Result<Nbt, Error> {
        Ok(Nbt {
            name: String::new(),
            root_tag: NbtCompound::deserialize_root(reader)?,
        })
    }

    pub fn write(&self) -> Result<Bytes, Error> {
        self.write_with::<BigEndian>()
    }

    pub fn write_with<E: NbtEncoding>(&self) -> Result<Bytes, Error> {
        let mut bytes = Vec::new();
        let mut writer = WriteAdaptor::<_, E>::with_encoding(&mut bytes);
        writer.write_u8(COMPOUND_ID)?;
        E::write_string(&mut writer, &self.name)?;
        self.root_tag.serialize_content(&mut writer)?;

        Ok(bytes.into())
    }

    pub fn write_unnamed(&self) -> Result<Bytes, Error> {
        self.write_unnamed_with::<BigEndian>()
    }

    pub fn write_unnamed_with<E: NbtEncoding>(&self) -> Result<Bytes, Error> {
        let mut bytes = Vec::new();
        let mut writer = WriteAdaptor::<_, E>::with_encoding(&mut bytes);

        writer.write_u8(COMPOUND_ID)?;
        self.root_tag.serialize_content(&mut writer)?;

        Ok(bytes.into())
    }
}
