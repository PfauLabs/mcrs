const MULTIPLIER: u64 = 0x5DEECE66D;
const INCREMENT: u64 = 0xB;
const MASK: u64 = (1 << 48) - 1;

pub(crate) struct InitialVectors {
    pub server_to_client: [u8; 16],
    pub client_to_server: [u8; 16],
}

impl InitialVectors {
    pub(crate) fn from_signature(signature: &[u8; 32]) -> Self {
        let hash = signature.iter().fold(1_i32, |hash, byte| {
            hash.wrapping_mul(31).wrapping_add(i32::from(*byte as i8))
        });
        let mut state = (i64::from(hash) as u64 ^ MULTIPLIER) & MASK;
        let mut server_to_client = [0; 16];
        let mut client_to_server = [0; 16];
        fill(&mut state, &mut server_to_client);
        fill(&mut state, &mut client_to_server);
        Self {
            server_to_client,
            client_to_server,
        }
    }
}

fn fill(state: &mut u64, vector: &mut [u8; 16]) {
    for chunk in vector.as_chunks_mut::<4>().0 {
        *state = state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT) & MASK;
        let word = (*state >> 16) as u32;
        for (slot, byte) in chunk.iter_mut().zip(word.to_le_bytes()) {
            *slot = byte;
        }
    }
}
