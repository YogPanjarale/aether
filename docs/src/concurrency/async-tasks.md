# Async tasks

Real-time tasks are right for control loops, but not for code that spends most of its time waiting: on a UART, a socket or a ground-station reply. That code is written as **async tasks**, which suspend while waiting and let other work run.

:::planned Partly available
Async tasks work in native programs and web pages, where they can await an `async fn`, `sleep`, a channel's `recv`, and sockets. They aren't in `realtime` systems yet, and `priority background`, `select`, `with_timeout`, waiting on a full channel and UDP aren't built. A future can't be kept as a value: each call is awaited where it's written.
:::

```aether
async task downlink priority background
    owns uart = board.uart1
{
    loop {
        let frame = frames.rx.recv().await
        match uart.write_all(frame.bytes()).with_timeout(50 ms).await {
            Ok(()) => {}
            Err(e) => log.warn("downlink: {e:?}")
        }
    }
}
```

## `async fn` and `.await`

An `async fn` returns a future, which does nothing until it is awaited. `.await` is written after the expression, so chains read left to right:

```aether
async fn fetch_ack(link: &var Link, seq: UInt16) -> Result<Ack, LinkError> uses io, await {
    link.send(Request.Ack { seq }).await?
    link.recv_ack(seq).with_timeout(2 s).await
}
```

Futures in Aether have a size known at compile time, because they contain no heap-allocated state. The compiler includes each async task's largest future in the memory report.

## How async and real-time tasks coexist

The async executor runs as a single scheduling entity at a priority you choose. With `priority background` it runs only when no real-time task is ready. Real-time tasks therefore preempt async work at any point, and the schedule analysis can ignore async tasks entirely (beyond any shared resources they lock).

```text
priority 5  ▏ uart_rx (interrupt)
priority 3  ▏ sample
priority 2  ▏ build_telemetry
background  ▏ async executor → downlink, ground_link, housekeeping_log
```

Async tasks talk to real-time tasks through the same [channels](channels.md). The rules are what you would expect:

- A real-time task sends with `send` or `try_send`, never `.await`.
- An async task receives with `.recv().await`.
- An async task may use `overflow = block` channels; a real-time task may not.

## Timeouts and selection

Every await on the outside world should have a timeout:

```aether
let reply = link.recv().with_timeout(500 ms).await      // Err(Timeout) after 500 ms

select {
    cmd = commands.rx.recv() => handle(cmd)
    _ = sleep(10 s) => send_beacon().await
}
```

`select` waits on several futures and runs the first that completes. The others are cancelled, which is safe because futures own no resources outside their fixed-size state.

## Networking

In the `realtime` and `native` profiles, `net` provides async TCP and UDP with bounded buffers. Here the system has declared a network `lan` over its Ethernet port (see [Networking overview](../networking/overview.md#declaring-a-network)):

```aether
async task ground_link priority background
    state sock: UdpSocket<rx = 4, tx = 4, mtu = 1500> = UdpSocket.new()
{
    sock.bind(lan, port: 5000).await.or_raise(LinkFault.Bind)
    loop {
        let (pkt, from) = sock.recv_from().await
        if let Ok(tc) = Telecommand.decode(pkt.bytes()) {
            commands.tx.send(tc).await
        }
    }
}
```

The socket's buffer counts and MTU are part of its type, so its memory is in the report like everything else. HTTP, WebSockets and MQTT build on the same foundations; see [Networking and the Web](../networking/overview.md).

:::design Why not async everywhere?
Async code is excellent for I/O but hard to bound in time: how long a future takes depends on the outside world. Real-time code needs bounds. Aether keeps the two models separate in the type system and connects them with channels, so each side can be analysed on its own terms. Go's goroutines and channels inspired the style; the separation is Aether's own.
:::
