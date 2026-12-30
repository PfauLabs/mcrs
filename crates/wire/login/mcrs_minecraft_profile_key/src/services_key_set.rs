use alloc::vec::Vec;

use rsa::{Pkcs1v15Sign, PublicKey};
use sha1::{Digest, Sha1};

use crate::profile_public_key::{ProfilePublicKey, parse};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct ServicesKeys {
    keys: Vec<PublicKey>,
}

impl ServicesKeys {
    #[must_use]
    pub fn from_der(encodings: impl IntoIterator<Item = impl AsRef<[u8]>>) -> Option<Self> {
        let keys: Vec<_> = encodings
            .into_iter()
            .filter_map(|der| parse(der.as_ref()).ok())
            .collect();
        (!keys.is_empty()).then_some(Self { keys })
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.keys.len()
    }

    #[must_use]
    pub fn verify(
        &self,
        player: [u8; 16],
        expires_at: i64,
        key: &ProfilePublicKey<'_>,
        signature: &[u8],
    ) -> bool {
        let signed = Sha1::new()
            .chain_update(player)
            .chain_update(expires_at.to_be_bytes())
            .chain_update(key.der())
            .finalize();
        self.keys.iter().any(|services| {
            services
                .verify(Pkcs1v15Sign::new::<Sha1>(), &signed, signature)
                .is_ok()
        })
    }
}
