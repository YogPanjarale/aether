# The `conns` benchmark's server: accepts 100 connections on port 7313 and
# serves each in an asyncio task, sending back whatever it's sent until the
# client closes it; exits when all 100 have closed.
import asyncio


async def main():
    left = 100
    done = asyncio.Event()

    async def echo(reader, writer):
        nonlocal left
        while True:
            data = await reader.read(4096)
            if not data:
                break
            writer.write(data)
            await writer.drain()
        writer.close()
        left -= 1
        if left == 0:
            done.set()

    server = await asyncio.start_server(echo, "0.0.0.0", 7313, backlog=128)
    await done.wait()
    server.close()


asyncio.run(main())
