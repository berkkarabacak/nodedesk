import asyncio
import unittest
from websockets.asyncio.client import connect
from websockets.exceptions import ConnectionClosed, InvalidStatus
from relay import Relay, listener, ORIGINS

KEY = "3b" * 16


class RelayTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.relay = Relay(waiting=2, session=3)
        self.server = await listener(self.relay, 0)
        self.url = "ws://127.0.0.1:%d/v1/session" % self.server.sockets[0].getsockname()[1]

    async def asyncTearDown(self):
        self.server.close()
        await self.server.wait_closed()
        self.assertFalse(self.relay.active or self.relay.rooms)

    def socket(self):
        return connect(self.url, origin=ORIGINS[0])

    async def pair(self):
        host = await self.socket()
        await host.send("host:" + KEY)
        self.assertEqual(await host.recv(), "waiting")
        helper = await self.socket()
        await helper.send("join:" + KEY)
        self.assertEqual(await helper.recv(), "paired")
        self.assertEqual(await host.recv(), "paired")
        return host, helper

    async def test_two_way_single_use(self):
        a, b = await self.pair()
        for x, y in [(a, b), (b, a)]:
            await x.send(b"opaque")
            self.assertEqual(await y.recv(), b"opaque")
        async with self.socket() as intruder:
            await intruder.send("join:" + KEY)
            with self.assertRaises(ConnectionClosed):
                await intruder.recv()
        await b.close()
        await asyncio.wait_for(a.wait_closed(), 1)

    async def test_expiry(self):
        self.relay.waiting = 0.07
        async with self.socket() as host:
            await host.send("host:" + KEY)
            self.assertEqual(await host.recv(), "waiting")
            await asyncio.wait_for(host.wait_closed(), 1)
            self.assertEqual(host.close_code, 1008)

    async def test_unexpected_origin(self):
        with self.assertRaises(InvalidStatus):
            async with connect(self.url, origin="https://unrelated.invalid"):
                self.fail()

    async def test_strict_framing(self):
        a, b = await self.pair()
        await b.send("not a packet")
        await asyncio.wait_for(a.wait_closed(), 1)
        await b.wait_closed()
        self.assertEqual(b.close_code, 1008)

    async def test_duplicate(self):
        async with self.socket() as host, self.socket() as dup:
            await host.send("host:" + KEY)
            self.assertEqual(await host.recv(), "waiting")
            await dup.send("host:" + KEY)
            await asyncio.wait_for(dup.wait_closed(), 1)
            self.assertEqual(dup.close_code, 1008)
            self.assertIn(KEY, self.relay.rooms)

    async def test_session_limit(self):
        self.relay.session = 0.1
        a, b = await self.pair()
        await asyncio.wait_for(a.wait_closed(), 1)
        await asyncio.wait_for(b.wait_closed(), 1)

    async def test_disconnect_drops_room(self):
        async with self.socket() as host:
            await host.send("host:" + KEY)
            await host.recv()
        for _ in range(20):
            if not self.relay.rooms:
                break
            await asyncio.sleep(.01)
        self.assertFalse(self.relay.rooms)


if __name__ == "__main__":
    unittest.main()
