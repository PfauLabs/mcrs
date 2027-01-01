#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CollisionRule {
    #[default]
    Always,
    Never,
    PushOtherTeams,
    PushOwnTeam,
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for CollisionRule {
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        mcrs_minecraft_wire::VarInt(*self as i32).encode(out)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Decode<'_> for CollisionRule {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let mcrs_minecraft_wire::VarInt(id) = mcrs_minecraft_wire::VarInt::decode(r)?;
        Ok(match id {
            1 => Self::Never,
            2 => Self::PushOtherTeams,
            3 => Self::PushOwnTeam,
            _ => Self::Always,
        })
    }
}
