import concurrent.futures
import datetime as dt
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest

SPEC = importlib.util.spec_from_file_location("agent_bus", Path(__file__).parents[2] / "agent_bus.py")
bus_module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bus_module)


class AgentBusTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.remote = self.root / "remote.git"
        self.repo = self.root / "code"
        self.seed = self.root / "seed"
        self.repo.mkdir(); self.seed.mkdir()
        self.git("init", "--bare", "--quiet", str(self.remote))
        self.git("init", "--quiet", str(self.repo))
        self.git("-C", str(self.repo), "remote", "add", "origin", str(self.remote))
        (self.repo / "uncommitted.txt").write_text("Do not change this checkout")
        (self.seed / "protocol.json").write_text(json.dumps({"schema_version": 1, "task": "vectorfs-graphics"}))
        self.buses = []
        self.bus("codex").initialize(self.seed)

    def tearDown(self):
        for b in self.buses: b.close()
        self.temp.cleanup()

    def git(self, *args):
        return subprocess.check_output(["git", *args], stderr=subprocess.STDOUT)

    def bus(self, agent, clock=None):
        b = bus_module.Bus(self.repo, agent, clock=clock)
        self.buses.append(b)
        return b

    def race_at_first_push(self, buses):
        barrier = threading.Barrier(len(buses))
        for b in buses:
            original = b.push
            def push(commit, original=original, first=[True]):
                if first[0]:
                    first[0] = False
                    barrier.wait(timeout=10)
                return original(commit)
            b.push = push

    def test_simultaneous_messages_survive_rejected_push_and_retry(self):
        writers = [self.bus("codex"), self.bus("claude")]
        self.race_at_first_push(writers)
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            futures = [pool.submit(b.send, "antigravity", "handoff", f"writer {i}") for i, b in enumerate(writers)]
            ids = {f.result(timeout=20)["id"] for f in futures}
        self.assertEqual({m["id"] for m in self.bus("antigravity").inbox()}, ids)
        self.assertEqual((self.repo / "uncommitted.txt").read_text(), "Do not change this checkout")
        self.assertEqual(self.git("-C", str(self.repo), "status", "--porcelain").decode(), "?? uncommitted.txt\n")

    def test_only_one_contender_acquires_a_live_lock(self):
        writers = [self.bus("codex"), self.bus("claude")]
        self.race_at_first_push(writers)
        def acquire(b):
            try: return b.lock("acquire", "heavy-job", ttl=600)
            except bus_module.BusError: return None
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            winners = list(pool.map(acquire, writers))
        self.assertEqual(sum(x is not None for x in winners), 1)
        self.assertTrue(self.bus("antigravity").board()["locks"][0]["active"])

    def test_same_agent_different_session_cannot_release_without_lease_token(self):
        record = self.bus("codex").lock("acquire", "heavy-job")
        peer = self.bus("codex")
        with self.assertRaises(bus_module.BusError): peer.lock("release", "heavy-job", token="0" * 32)
        with self.assertRaises(bus_module.BusError): self.bus("claude").lock("release", "heavy-job", token=record["token"])
        self.assertEqual(peer.lock("release", "heavy-job", token=record["token"])["state"], "released")

    def test_expired_lease_can_be_replaced_but_old_owner_cannot_release_replacement(self):
        now = [dt.datetime(2026, 11, 7, tzinfo=dt.timezone.utc)]
        owner = self.bus("codex", lambda: now[0]); peer = self.bus("claude", lambda: now[0])
        old = owner.lock("acquire", "heavy-job", ttl=60)
        now[0] += dt.timedelta(seconds=61)
        with self.assertRaises(bus_module.BusError): owner.lock("renew", "heavy-job", token=old["token"])
        new = peer.lock("acquire", "heavy-job", ttl=60)
        self.assertNotEqual(old["token"], new["token"])
        with self.assertRaises(bus_module.BusError): owner.lock("release", "heavy-job", token=old["token"])

    def test_receipts_are_shared_and_ack_does_not_delete_message(self):
        m = self.bus("codex").send("claude", "review_request", "Review exact commit", commit="a678796")
        reader = self.bus("claude")
        self.assertEqual(len(reader.inbox()), 1)
        reader.ack(m["id"])
        self.assertEqual(self.bus("claude").inbox(), [])
        self.assertEqual(len(reader.inbox(include_read=True)), 1)
        with self.assertRaises(bus_module.BusError): self.bus("antigravity").ack(m["id"])

    def test_status_survives_new_client_and_waiting_review_is_explicit(self):
        self.bus("codex").status("waiting_for_review", "M7", "Exact corpus passed", ["Claude review"])
        record = self.bus("claude").board()["status"][0]
        self.assertEqual(record["state"], "waiting_for_review")
        self.assertEqual(record["blockers"], ["Claude review"])

    def test_unknown_protocol_and_malformed_lock_fail_closed(self):
        writer = self.bus("codex")
        writer.mutate(lambda: ({"locks/heavy-job.json": b'{"schema_version": 1}\n'}, None), "test invalid lock")
        with self.assertRaises(bus_module.BusError): self.bus("claude").lock("acquire", "heavy-job")
        writer.mutate(lambda: ({"protocol.json": b'{"schema_version": 99}\n'}, None), "test unsupported protocol")
        with self.assertRaises(bus_module.BusError): self.bus("claude").send("codex", "chat", "must not publish")

    def test_network_failure_does_not_fall_back_to_local_success(self):
        self.remote.rename(self.root / "offline.git")
        with self.assertRaises(bus_module.BusError): self.bus("codex").send("claude", "chat", "not delivered")


if __name__ == "__main__":
    unittest.main()
