#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum ModifierOperation {
    AddValue = 0,
    AddMultipliedBase = 1,
    AddMultipliedTotal = 2,
}

impl ModifierOperation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AddValue => "add_value",
            Self::AddMultipliedBase => "add_multiplied_base",
            Self::AddMultipliedTotal => "add_multiplied_total",
        }
    }

    #[must_use]
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::AddValue),
            1 => Some(Self::AddMultipliedBase),
            2 => Some(Self::AddMultipliedTotal),
            _ => None,
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "add_value" => Some(Self::AddValue),
            "add_multiplied_base" => Some(Self::AddMultipliedBase),
            "add_multiplied_total" => Some(Self::AddMultipliedTotal),
            _ => None,
        }
    }
}

impl From<ModifierOperation> for u8 {
    fn from(operation: ModifierOperation) -> Self {
        operation as u8
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for ModifierOperation {
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        mcrs_minecraft_wire::VarInt(i32::from(u8::from(*self))).encode(out)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Decode<'_> for ModifierOperation {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        use mcrs_minecraft_wire::ErrorKind;
        use mcrs_minecraft_wire::VarInt;

        let tag = VarInt::decode(r)
            .map_err(|error| {
                error.at(&mcrs_minecraft_wire::Site {
                    owner: "ModifierOperation",
                    field: "tag",
                })
            })?
            .0;
        u8::try_from(tag)
            .ok()
            .and_then(Self::from_id)
            .ok_or_else(|| {
                ErrorKind::UnknownTag {
                    ty: "ModifierOperation",
                    tag,
                }
                .into()
            })
    }
}
