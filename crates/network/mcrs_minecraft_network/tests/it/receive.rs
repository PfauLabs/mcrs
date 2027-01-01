use std::io::ErrorKind;

use mcrs_minecraft_network::PacketIoError;
use mcrs_minecraft_network::packet_io::PacketIo;
use tokio::io::AsyncWriteExt;

#[test]
fn frames_come_out_whole_and_the_end_of_the_stream_is_an_error() {
    let cases: [(&[&[u8]], &[(i32, &[u8])]); 4] = [
        (&[], &[]),
        (
            &[&[3, 0x2a, 1, 2, 1, 0x07]],
            &[(0x2a, &[1, 2]), (0x07, &[])],
        ),
        (&[&[3], &[0x2a, 1], &[2]], &[(0x2a, &[1, 2])]),
        (&[&[1, 0x07, 3, 0x2a]], &[(0x07, &[])]),
    ];
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    for (writes, frames) in cases {
        runtime.block_on(async {
            let (near, mut far) = tokio::io::duplex(64);
            let writer = tokio::spawn(async move {
                for part in writes {
                    far.write_all(part).await.unwrap();
                    tokio::task::yield_now().await;
                }
            });
            let mut io = PacketIo::new(near);
            for &(id, body) in frames {
                let (read_id, read_body) = io.recv_frame().await.unwrap();
                assert_eq!((read_id, &read_body[..]), (id, body), "{writes:?}");
            }
            let end = io.recv_frame().await;
            assert!(
                matches!(&end, Err(PacketIoError::Io(error)) if error.kind() == ErrorKind::UnexpectedEof),
                "{writes:?}: {end:?}"
            );
            writer.await.unwrap();
        });
    }
}
