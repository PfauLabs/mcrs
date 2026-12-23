# mcrs_minecraft_network

## Inbound backpressure

The stream reader bounds both the number of packets waiting for `RawConnection::try_recv` and the sum of their decoded payload lengths. When a bound is full, the reader waits until the application takes a packet. It keeps packet order, so a burst applies stream backpressure and loses no packet. A legal packet larger than the payload budget is admitted when no other payload bytes are queued.

## Keep-alive

`ConnectionPackets` holds the packets that a connection writes on its own: the disconnect bodies and the keep-alive. A server passes `KeepAliveSource::Connection`. A client passes no `ConnectionPackets`. A proxy that forwards the keep-alive of another server passes `KeepAliveSource::Application`; `ListenSettings::keep_alive` of `mcrs_minecraft_network_server` sets it for a listener. A browser has no timer, so a connection there sends no keep-alive.

The writer task owns the timer, because it knows the phase of the wire and the time at which a packet goes out. It sends a `keep_alive` with a new id every 15 seconds in CONFIGURATION and in PLAY. The timer starts again at each change of the phase. PLAY starts at the first packet after `finish_configuration`, which is `login`. Between the two packets the writer sends no `keep_alive`, and it ends the session after 25 seconds.

The reader task compares each answer with the last `keep_alive` and sets `RawConnection::latency`, in which each new round trip has a weight of one quarter. The time in the outbound queue is not a part of it. An answer that does not match ends the session with `EndReason::UnexpectedKeepAlive`. No answer before the next `keep_alive` is due ends it with `EndReason::Timeout`.

The timer counts steps of one second and does not catch up on missed steps. A process that stops for a minute thus counts one step, and the client keeps the rest of its time. The timer also stops while the inbound queue is full and the application takes no packet from it, because the reader cannot see an answer in that time. The limit of 25 seconds before `login` waits for no answer, so a full queue does not stop it. A peer that keeps the queue full does not stop the timer. The timer also stops while a batch waits for the socket, which is at most 30 seconds.

## A peer that stops reading

A connection from a client ends with `EndReason::Stalled` when the socket does not take one batch in 30 seconds. A batch holds the packets of one flush, usually at most 4 MiB before compression, so a slow peer stays when it takes each batch in that time. The source of the keep-alive does not change this rule.

A dropped `RawConnection` hands all its packets to the writer task, also the packets that the application did not flush. The last packet can thus be the text of a disconnect. The tasks have 30 seconds to write the packets and to read the rest. Then they drop the socket. A socket that is lost gets no last packets.

## Shared frames

`SharedFrames` compresses a packet once for all recipients with the same threshold. Its key does not contain the function of `PacketIo::with_compressed_header`. Give it only connections with the same function. The connections of one listener have the same function.
