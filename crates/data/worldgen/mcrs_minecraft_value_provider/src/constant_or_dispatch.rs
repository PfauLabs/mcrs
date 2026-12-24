use mcrs_minecraft_dispatch::{Buffered, BufferedDeserializer, MapFormDeserializer};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::marker::PhantomData;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BareForm {
    Constant,
    Map,
}

pub(crate) enum ConstantOrDispatch<V, D> {
    Bare(V),
    Dispatched(D),
}

impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> ConstantOrDispatch<V, D> {
    pub(crate) fn deserialize<De: Deserializer<'de>>(
        deserializer: De,
        bare_form: BareForm,
    ) -> Result<Self, De::Error> {
        struct ConstantOrDispatchVisitor<V, D> {
            bare_form: BareForm,
            human_readable: bool,
            shape: PhantomData<(V, D)>,
        }

        impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> ConstantOrDispatchVisitor<V, D> {
            fn bare<E: de::Error>(self, value: Buffered) -> Result<ConstantOrDispatch<V, D>, E> {
                V::deserialize(BufferedDeserializer::new(value, self.human_readable))
                    .map(ConstantOrDispatch::Bare)
            }
        }

        impl<'de, V: Deserialize<'de>, D: Deserialize<'de>> Visitor<'de>
            for ConstantOrDispatchVisitor<V, D>
        {
            type Value = ConstantOrDispatch<V, D>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a constant or a typed provider")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                self.bare(Buffered::I64(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                self.bare(Buffered::U64(v))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                self.bare(Buffered::F64(v))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                if self.bare_form == BareForm::Constant {
                    return D::deserialize(MapFormDeserializer::new(map, self.human_readable))
                        .map(ConstantOrDispatch::Dispatched);
                }
                let buffered =
                    Buffered::deserialize(MapFormDeserializer::new(map, self.human_readable))?;
                let typed = matches!(&buffered, Buffered::Map(entries)
                    if entries.iter().any(|(key, _)| matches!(key, Buffered::Str(key) if key == "type")));
                let deserializer = BufferedDeserializer::new(buffered, self.human_readable);
                if typed {
                    D::deserialize(deserializer).map(ConstantOrDispatch::Dispatched)
                } else {
                    V::deserialize(deserializer).map(ConstantOrDispatch::Bare)
                }
            }
        }

        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(ConstantOrDispatchVisitor {
            bare_form,
            human_readable,
            shape: PhantomData,
        })
    }
}
