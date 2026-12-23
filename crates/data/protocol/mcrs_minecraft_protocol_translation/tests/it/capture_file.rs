use anyhow::Context;

const CAPTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/778-empty-known-packs.cap"
);
const MAGIC: &[u8] = b"MCRSCAP\x01";
const HEADER: usize = 18;

pub(crate) struct Record {
    pub(crate) clientbound: bool,
    pub(crate) state: usize,
    pub(crate) packet: Vec<u8>,
}

pub(crate) fn read_capture() -> anyhow::Result<Vec<Record>> {
    let bytes = std::fs::read(CAPTURE).context(CAPTURE)?;
    let mut rest = bytes.strip_prefix(MAGIC).context("not a capture")?;
    let mut records = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = rest
            .split_first_chunk::<HEADER>()
            .context("a cut record header")?;
        let [.., clientbound, state, _, _, _, _, a, b, c, d] = *head;
        let (packet, tail) = tail
            .split_at_checked(usize::try_from(u32::from_be_bytes([a, b, c, d]))?)
            .context("a cut record")?;
        rest = tail;
        records.push(Record {
            clientbound: clientbound == 1,
            state: usize::from(state),
            packet: packet.to_vec(),
        });
    }
    Ok(records)
}
