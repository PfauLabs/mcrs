use serde::ser::{self, Impossible, SerializeMap, SerializeStruct, SerializeStructVariant};
use serde::{Serialize, Serializer};

fn refusal<E: ser::Error>() -> E {
    E::custom("the body of a dispatched value must write as a map")
}

#[derive(Clone, Copy)]
enum Place {
    First,
    Last,
}

#[derive(Clone, Copy)]
struct Tag<'a> {
    key: &'static str,
    location: &'a str,
    place: Place,
}

impl<'a> Tag<'a> {
    fn begin<S: Serializer>(
        self,
        serializer: S,
        length: Option<usize>,
    ) -> Result<TaggedFields<'a, S::SerializeMap>, S::Error> {
        let length = length
            .map(|length| {
                length
                    .checked_add(1)
                    .ok_or_else(|| <S::Error as ser::Error>::custom("the body has too many fields"))
            })
            .transpose()?;
        let mut map = serializer.serialize_map(length)?;
        if let Place::First = self.place {
            map.serialize_entry(self.key, self.location)?;
        }
        Ok(TaggedFields { map, tag: self })
    }
}

struct Tagging<'a, S> {
    serializer: S,
    tag: Tag<'a>,
}

#[doc(hidden)]
pub fn write<S, B>(
    serializer: S,
    key: &'static str,
    location: &str,
    body: &B,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    B: Serialize,
{
    let place = Place::First;
    let tag = Tag {
        key,
        location,
        place,
    };
    body.serialize(Tagging { serializer, tag })
}

#[doc(hidden)]
pub fn write_tag_last<S, B>(
    serializer: S,
    key: &'static str,
    location: &str,
    body: &B,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    B: Serialize,
{
    let place = Place::Last;
    let tag = Tag {
        key,
        location,
        place,
    };
    body.serialize(Tagging { serializer, tag })
}

struct Payload<'a, S> {
    serializer: S,
    tag: Tag<'a>,
}

struct TaggedFields<'a, M> {
    map: M,
    tag: Tag<'a>,
}

impl<M: SerializeMap> TaggedFields<'_, M> {
    fn finish(mut self) -> Result<M::Ok, M::Error> {
        if let Place::Last = self.tag.place {
            self.map.serialize_entry(self.tag.key, self.tag.location)?;
        }
        self.map.end()
    }
}

impl<M: SerializeMap> SerializeMap for TaggedFields<'_, M> {
    type Ok = M::Ok;
    type Error = M::Error;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), M::Error> {
        self.map.serialize_key(key)
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), M::Error> {
        self.map.serialize_value(value)
    }

    fn end(self) -> Result<M::Ok, M::Error> {
        self.finish()
    }
}

impl<M: SerializeMap> SerializeStruct for TaggedFields<'_, M> {
    type Ok = M::Ok;
    type Error = M::Error;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), M::Error> {
        self.map.serialize_entry(key, value)
    }

    fn end(self) -> Result<M::Ok, M::Error> {
        self.finish()
    }
}

impl<M: SerializeMap> SerializeStructVariant for TaggedFields<'_, M> {
    type Ok = M::Ok;
    type Error = M::Error;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), M::Error> {
        self.map.serialize_entry(key, value)
    }

    fn end(self) -> Result<M::Ok, M::Error> {
        self.finish()
    }
}

macro_rules! refuse_scalars {
    () => {
        type SerializeSeq = Impossible<S::Ok, S::Error>;
        type SerializeTuple = Impossible<S::Ok, S::Error>;
        type SerializeTupleStruct = Impossible<S::Ok, S::Error>;
        type SerializeTupleVariant = Impossible<S::Ok, S::Error>;

        fn serialize_bool(self, _: bool) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_i8(self, _: i8) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_i16(self, _: i16) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_i32(self, _: i32) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_i64(self, _: i64) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_u8(self, _: u8) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_u16(self, _: u16) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_u32(self, _: u32) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_u64(self, _: u64) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_f32(self, _: f32) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_f64(self, _: f64) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_char(self, _: char) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_str(self, _: &str) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_bytes(self, _: &[u8]) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_none(self) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<S::Ok, S::Error> {
            Err(refusal())
        }

        fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, S::Error> {
            Err(refusal())
        }

        fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, S::Error> {
            Err(refusal())
        }

        fn serialize_tuple_struct(
            self,
            _: &'static str,
            _: usize,
        ) -> Result<Self::SerializeTupleStruct, S::Error> {
            Err(refusal())
        }

        fn serialize_tuple_variant(
            self,
            _: &'static str,
            _: u32,
            _: &'static str,
            _: usize,
        ) -> Result<Self::SerializeTupleVariant, S::Error> {
            Err(refusal())
        }

        fn is_human_readable(&self) -> bool {
            self.serializer.is_human_readable()
        }
    };
}

impl<'a, S: Serializer> Serializer for Tagging<'a, S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeMap = Impossible<S::Ok, S::Error>;
    type SerializeStruct = Impossible<S::Ok, S::Error>;
    type SerializeStructVariant = TaggedFields<'a, S::SerializeMap>;

    refuse_scalars!();

    fn serialize_unit(self) -> Result<S::Ok, S::Error> {
        Err(refusal())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<S::Ok, S::Error> {
        Err(refusal())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<S::Ok, S::Error> {
        self.tag.begin(self.serializer, Some(0))?.finish()
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<S::Ok, S::Error> {
        Err(refusal())
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(Payload {
            serializer: self.serializer,
            tag: self.tag,
        })
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, S::Error> {
        Err(refusal())
    }

    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, S::Error> {
        Err(refusal())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        length: usize,
    ) -> Result<Self::SerializeStructVariant, S::Error> {
        self.tag.begin(self.serializer, Some(length))
    }
}

impl<'a, S: Serializer> Serializer for Payload<'a, S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeMap = TaggedFields<'a, S::SerializeMap>;
    type SerializeStruct = TaggedFields<'a, S::SerializeMap>;
    type SerializeStructVariant = Impossible<S::Ok, S::Error>;

    refuse_scalars!();

    fn serialize_unit(self) -> Result<S::Ok, S::Error> {
        self.tag.begin(self.serializer, Some(0))?.finish()
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<S::Ok, S::Error> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<S::Ok, S::Error> {
        Err(refusal())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<S::Ok, S::Error> {
        Err(refusal())
    }

    fn serialize_map(self, length: Option<usize>) -> Result<Self::SerializeMap, S::Error> {
        self.tag.begin(self.serializer, length)
    }

    fn serialize_struct(
        self,
        _: &'static str,
        length: usize,
    ) -> Result<Self::SerializeStruct, S::Error> {
        self.tag.begin(self.serializer, Some(length))
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, S::Error> {
        Err(refusal())
    }
}
