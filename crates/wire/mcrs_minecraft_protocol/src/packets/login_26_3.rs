pub mod clientbound {
    use crate::Bounded;
    use crate::profile::GameProfile;
    use mcrs_minecraft_wire::{Decode, Encode};
    use uuid::Uuid;

    #[derive(Copy, Clone, Debug, Encode, Decode)]
    pub struct ClientboundHello<'a> {
        pub server_id: Bounded<&'a str, 20>,
        pub public_key: &'a [u8],
        pub verify_token: &'a [u8],
        pub authenticate: bool,
    }

    #[derive(Clone, Debug, Encode, Decode)]
    pub struct ClientboundLoginFinished<'a> {
        pub profile: GameProfile<'a>,
        pub session_id: Uuid,
    }
}

pub mod serverbound {
    use mcrs_minecraft_wire::{Decode, Encode};

    #[derive(Copy, Clone, Debug, Encode, Decode)]
    pub struct ServerboundKey<'a> {
        pub shared_secret: &'a [u8],
        pub verify_token: &'a [u8],
    }
}
