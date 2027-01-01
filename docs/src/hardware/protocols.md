# Protocols

A [channel](../concurrency/channels.md) carries a stream of one message type. Many links are conversations instead: the ground sends a telecommand, the spacecraft acknowledges it, and only then may the next one arrive. A **protocol** describes such a conversation, and the compiler checks that each side follows it.

:::planned Not built yet
`protocol`, `link` and reply tokens aren't in the compiler (`E0190`). Today a program sends and receives [packets](packets.md) over a UART and checks the order of messages itself, as the `uplink` task in `examples/obc` does.
:::

## Declaring a protocol

```aether
protocol Telecommand {
    roles ground, obc

    message Ping
    message SetMode { op_mode: Mode }
    message Upload { block: UInt16, data: [UInt8; 200] }
    message Ack { seq: UInt16 }
    message Nack { seq: UInt16, reason: NackReason }

    flow {
        ground -> obc: Ping | SetMode | Upload
        obc -> ground: Ack | Nack
        repeat
    }
}
```

The `flow` block says that the ground speaks first with one of three requests, the onboard computer answers with exactly one acknowledgement, and the exchange repeats.

## Using a protocol endpoint

A protocol endpoint's type records where in the flow you are. Receiving a request moves you to the state where a reply is due:

```aether
async task command_handler priority background
    owns link = tc_link.obc        // the `obc` side of the protocol
{
    loop {
        let (req, reply) = link.recv().await       // reply: a one-shot token for this request
        match req {
            .Ping => reply.send(Ack { seq: req.seq() }).await
            .SetMode { op_mode } => {
                system.enter(op_mode)
                reply.send(Ack { seq: req.seq() }).await
            }
            .Upload { block, data } => match store(block, &data) {
                Ok(()) => reply.send(Ack { seq: req.seq() }).await
                Err(e) => reply.send(Nack { seq: req.seq(), reason: e.into() }).await
            }
        }
    }
}
```

`reply` is a linear token: it must be used exactly once. Forgetting to reply, or replying twice, is a compile error.

```aether fails
.Ping => {}       // no reply sent
```

```diag
error[E1001]: protocol `Telecommand` requires a reply, but `reply` is dropped unused
  --> src/commands.ae:6:13
   |
 5 |         let (req, reply) = link.recv().await
   |                   ----- reply token created here
 6 |             .Ping => {}
   |                      ^^ this arm ends without sending `Ack` or `Nack`
   |
note: after `ground -> obc: Ping`, the flow requires `obc -> ground: Ack | Nack`
```

Sending a message the flow does not allow at that point, for example an `Ack` before any request has arrived, is also rejected.

## Binding protocols to links

A protocol is independent of the transport. You bind it to a physical link and an encoding in the system:

```aether
system Obc {
    link tc_link: Telecommand over board.uart1 as ccsds(apid = 0x042)
    ...
}
```

The same protocol could run over CAN, SpaceWire or UDP by changing that one line. The message encodings come from [packets](packets.md).

:::design Session types, simplified
The `flow` block is a small session type, a research idea for checking communication protocols at compile time. Aether supports the common shapes in embedded links, request–reply, streams and fixed sequences, rather than the full theory, so the error messages stay readable.
:::
