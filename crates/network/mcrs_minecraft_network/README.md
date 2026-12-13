# mcrs_minecraft_network

## Inbound backpressure

The stream reader bounds both the number of packets waiting for `RawConnection::try_recv` and the sum of their decoded payload lengths. When a bound is full, the reader waits until the application takes a packet. It keeps packet order, so a burst applies stream backpressure and loses no packet. A legal packet larger than the payload budget is admitted when no other payload bytes are queued.
