use std::borrow::Cow;
use std::marker::PhantomData;

use serde::de::{
    DeserializeSeed, EnumAccess, Error as _, IntoDeserializer, Unexpected, VariantAccess, Visitor,
};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::buffered::Buffered;
use crate::buffered_deserializer::BufferedDeserializer;
use crate::dispatch_error::Error;

pub(crate) struct Chosen<'de> {
    pub(crate) variant: Cow<'static, str>,
    pub(crate) body: Vec<(Buffered, Buffered)>,
    pub(crate) human_readable: bool,
    pub(crate) lifetime: PhantomData<&'de ()>,
}

impl<'de> Deserializer<'de> for Chosen<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Error> {
        Err(Error::custom("a dispatched value is read as an enum"))
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_enum(self)
    }

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct identifier ignored_any
    }
}

impl<'de> EnumAccess<'de> for Chosen<'de> {
    type Error = Error;
    type Variant = Body;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Body), Error> {
        let name = <&str as IntoDeserializer<'de, Error>>::into_deserializer(&self.variant);
        let mut fields = Buffered::Map(self.body);
        fields.drop_null_fields(self.human_readable);
        let body = Body {
            fields,
            human_readable: self.human_readable,
        };
        Ok((seed.deserialize(name)?, body))
    }
}

pub(crate) struct Body {
    fields: Buffered,
    human_readable: bool,
}

impl<'de> VariantAccess<'de> for Body {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(BufferedDeserializer::new(self.fields, self.human_readable))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value, Error> {
        Err(Error::invalid_type(Unexpected::TupleVariant, &"a map"))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        BufferedDeserializer::new(self.fields, self.human_readable)
            .deserialize_struct("", fields, visitor)
    }
}
