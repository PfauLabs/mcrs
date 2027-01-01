use core::fmt;
use core::str::FromStr;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownOperation;

impl fmt::Display for UnknownOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown attribute modifier operation")
    }
}

impl core::error::Error for UnknownOperation {}

impl ModifierOperation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AddValue => "add_value",
            Self::AddMultipliedBase => "add_multiplied_base",
            Self::AddMultipliedTotal => "add_multiplied_total",
        }
    }
}

impl From<ModifierOperation> for u8 {
    fn from(operation: ModifierOperation) -> Self {
        operation as u8
    }
}

impl TryFrom<u8> for ModifierOperation {
    type Error = UnknownOperation;

    fn try_from(id: u8) -> Result<Self, Self::Error> {
        match id {
            0 => Ok(Self::AddValue),
            1 => Ok(Self::AddMultipliedBase),
            2 => Ok(Self::AddMultipliedTotal),
            _ => Err(UnknownOperation),
        }
    }
}

impl FromStr for ModifierOperation {
    type Err = UnknownOperation;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "add_value" => Ok(Self::AddValue),
            "add_multiplied_base" => Ok(Self::AddMultipliedBase),
            "add_multiplied_total" => Ok(Self::AddMultipliedTotal),
            _ => Err(UnknownOperation),
        }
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
            .and_then(|id| Self::try_from(id).ok())
            .ok_or_else(|| {
                ErrorKind::UnknownTag {
                    ty: "ModifierOperation",
                    tag,
                }
                .into()
            })
    }
}
