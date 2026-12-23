# mcrs_minecraft_network

## Inbound backpressure

The stream reader bounds both the number of packets waiting for `RawConnection::try_recv` and the sum of their decoded payload lengths. When a bound is full, the reader waits until the application takes a packet. It keeps packet order, so a burst applies stream backpressure and loses no packet. A legal packet larger than the payload budget is admitted when no other payload bytes are queued.

## Keep-alive

`ConnectionPackets` holds the packets that a connection writes on its own: the disconnect bodies and the keep-alive. A server passes `keep_alive: Some(interval)`. A client passes no `ConnectionPackets`. A proxy that forwards the keep-alive of another server passes `keep_alive: None`.

The reader task owns the timer. It starts the timer when the client enters CONFIGURATION, and again when the client enters PLAY. After each interval, the reader asks the writer task for a `keep_alive` with a new id. An answer sets `RawConnection::round_trip`. An answer with another id, or no answer before the next interval ends, ends the session with `EndReason::Timeout`.

The timer has 15 steps for each interval, and it does not catch up on missed steps. A process that stops for a minute thus counts one step, and the client keeps the rest of its time. The timer also stops while the reader waits for room in the inbound queue, because the reader cannot see an answer in that time.
