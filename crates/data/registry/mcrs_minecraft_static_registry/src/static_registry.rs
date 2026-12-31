#[macro_export]
macro_rules! static_registry {
    ($(#[$attribute:meta])* $vis:vis enum $name:ident; $($variant:ident = $location:literal,)+) => {
        $crate::static_registry_core! {
            $(#[$attribute])*
            $vis enum $name;
            $($variant = $location,)+
        }

        impl $name {
            pub fn get(location: ::mcrs_minecraft_resource::ResourceLocation<'_>) -> Option<$name> {
                static INDEX: ::std::sync::LazyLock<
                    ::std::collections::HashMap<::mcrs_minecraft_resource::ResourceLocation<'static>, $name>,
                > = ::std::sync::LazyLock::new(|| {
                    $name::ALL.iter().map(|&entry| (entry.location(), entry)).collect()
                });
                let index: &::std::collections::HashMap<::mcrs_minecraft_resource::ResourceLocation<'_>, $name> = &INDEX;
                index.get(&location).copied()
            }

            pub fn read(text: &str) -> Option<$name> {
                Self::get($crate::__ResourceLocation::split_unchecked(text))
            }
        }

        impl $crate::__wire::Encode for $name {
            fn encode(&self, out: &mut impl $crate::__wire::Sink) -> $crate::__wire::Result<()> {
                $crate::__wire::encode_registry_id(*self as u16, out)
            }
        }

        impl $crate::__wire::Decode<'_> for $name {
            fn decode(r: &mut &[u8]) -> $crate::__wire::Result<Self> {
                let id = $crate::__wire::decode_registry_id(r)?;
                Self::from_protocol_id(id).ok_or_else(|| {
                    $crate::__wire::ErrorKind::UnknownTag {
                        ty: <Self as ::mcrs_minecraft_resource::Registered>::REGISTRY
                            .location()
                            .path(),
                        tag: i32::from(id),
                    }
                    .into()
                })
            }
        }

        impl $crate::__serde::Serialize for $name {
            fn serialize<S: $crate::__serde::Serializer>(
                &self,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_static_str())
            }
        }

        impl<'de> $crate::__serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::__serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Self, D::Error> {
                use $crate::__serde::de::Error as _;
                let text = <std::borrow::Cow<'de, str> as $crate::__serde::Deserialize>::deserialize(deserializer)?;
                let location = $crate::__ResourceLocation::read(&text).map_err(D::Error::custom)?;
                Self::get(location).ok_or_else(|| {
                    D::Error::custom(::mcrs_minecraft_resource::unknown_entry(
                        <Self as ::mcrs_minecraft_resource::Registered>::REGISTRY.location(),
                        &location,
                    ))
                })
            }
        }
    };
}
