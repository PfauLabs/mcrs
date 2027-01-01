use bitfield_struct::bitfield;

#[bitfield(u8)]
#[derive(PartialEq, Eq)]
pub struct TeamOptions {
    #[bits(1, default = true)]
    pub friendly_fire: bool,
    #[bits(1, default = true)]
    pub see_invisible_members: bool,
    #[bits(6)]
    __: u8,
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for TeamOptions {
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        self.into_bits().encode(out)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Decode<'_> for TeamOptions {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let sent = Self::from_bits(u8::decode(r)?);
        Ok(Self::new()
            .with_friendly_fire(sent.friendly_fire())
            .with_see_invisible_members(sent.see_invisible_members()))
    }
}
