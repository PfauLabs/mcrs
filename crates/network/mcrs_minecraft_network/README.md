# mcrs_minecraft_network

## Inbound backpressure

The stream reader bounds both the number of packets waiting for `RawConnection::try_recv` and the sum of their decoded payload lengths. When a bound is full, the reader waits until the application takes a packet. It keeps packet order, so a burst applies stream backpressure and loses no packet. A legal packet larger than the payload budget is admitted when no other payload bytes are queued.

## Keep-alive

`ConnectionPackets` holds the packets that a connection writes on its own: the disconnect bodies and the keep-alive. A server passes `KeepAliveSource::Connection`. A client passes no `ConnectionPackets`. A proxy that forwards the keep-alive of another server passes `KeepAliveSource::Application`; `ListenSettings::keep_alive` of `mcrs_minecraft_network_server` sets it for a listener. A browser has no timer, so a connection there sends no keep-alive.

The writer task owns the timer, because it knows the phase of the wire and the time at which a packet goes out. It sends a `keep_alive` with a new id every 15 seconds in CONFIGURATION and in PLAY. The timer starts again at each change of the phase. PLAY starts at the first packet after `finish_configuration`, which is `login`. Between the two packets the writer sends no `keep_alive`, and it ends the session after 30 seconds.

The reader task compares each answer with the last `keep_alive` and sets `RawConnection::round_trip`. The time in the outbound queue is not a part of the round trip. An answer that does not match ends the session with `EndReason::UnexpectedKeepAlive`. No answer before the next `keep_alive` is due ends it with `EndReason::Timeout`.

The timer counts steps of one second and does not catch up on missed steps. A process that stops for a minute thus counts one step, and the client keeps the rest of its time. The timer also stops while the inbound queue is full, because the reader cannot see an answer in that time, and while a packet waits for the socket.

## A peer that stops reading

A connection that sends its own keep-alive ends with `EndReason::Stalled` when the socket makes no progress for 30 seconds. The write buffer holds 64 KiB and counts as one step of progress, so a slow peer stays when it takes 64 KiB in that time. After the application drops a `RawConnection`, the tasks have 5 seconds to write the last packets and to read the rest. Then they drop the socket.
