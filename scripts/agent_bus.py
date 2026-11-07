#!/usr/bin/env python3
"""Git-backed VectorFS messages and advisory leases; no Mesh or third-party packages."""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import uuid

AGENTS = ("claude", "codex", "antigravity")
BRANCH = "coordination/vectorfs-graphics"
KINDS = ("chat", "task", "query", "review_request", "review_response", "handoff", "status")
STATES = ("working", "waiting_for_review", "waiting_for_peer", "paused", "blocked", "idle", "done")


class BusError(Exception):
    pass


def encoded(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def timestamp(now=None):
    return (now or dt.datetime.now(dt.timezone.utc)).isoformat(timespec="seconds")


def name(value):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,120}", value) or value in (".", ".."):
        raise BusError("Invalid resource or message name")
    return value


def git(args, *, cwd=None, data=None, env=None, check=True):
    result = subprocess.run(["git", *args], cwd=cwd, input=data, capture_output=True, env=env)
    if check and result.returncode:
        raise BusError(result.stderr.decode(errors="replace").strip() or "Git operation failed")
    return result


class Bus:
    """Each invocation gets a private bare Git DB. The code checkout/index is untouched.

    Every write commits on the latest remote tip and uses a NORMAL push. If another
    writer won, re-fetch and re-validate the operation; never force-push or merge a
    stale lock decision. The Git server's fast-forward check serializes writers.
    """

    def __init__(self, repo, agent, remote="origin", clock=None):
        self.agent = agent
        self.url = git(["remote", "get-url", remote], cwd=repo).stdout.decode().strip()
        self.temp = tempfile.TemporaryDirectory(prefix="vectorfs-agent-bus-")
        self.db = Path(self.temp.name)
        self.clock = clock or (lambda: dt.datetime.now(dt.timezone.utc))
        git(["init", "--bare", "--quiet", str(self.db)])
        self.head = None
        self.paths = set()

    def close(self):
        self.temp.cleanup()

    def _git(self, args, **kw):
        return git(args, cwd=self.db, **kw)

    def fetch(self, allow_missing=False):
        ref = f"refs/heads/{BRANCH}"
        lookup = self._git(["ls-remote", "--exit-code", self.url, ref], check=False)
        if lookup.returncode == 2 and allow_missing:
            self.head, self.paths = None, set()
            return
        if lookup.returncode:
            raise BusError("Coordination branch missing or unreachable; initialize it explicitly first")
        self._git(["fetch", "--quiet", "--depth=1", "--no-tags", self.url, ref])
        self.head = self._git(["rev-parse", "FETCH_HEAD"]).stdout.decode().strip()
        self.paths = set(self._git(["ls-tree", "-r", "--name-only", "-z", self.head]).stdout.decode().split("\0")) - {""}

    def read(self, path):
        if path not in self.paths:
            return None
        try:
            value = json.loads(self._git(["show", f"{self.head}:{path}"]).stdout)
        except (ValueError, UnicodeDecodeError) as error:
            raise BusError(f"Malformed coordination record: {path}") from error
        if not isinstance(value, dict):
            raise BusError(f"Expected an object: {path}")
        return value

    def protocol(self):
        p = self.read("protocol.json")
        if not p or p.get("schema_version") != 1 or p.get("task") != "vectorfs-graphics":
            raise BusError("Unknown coordination protocol; do not silently migrate or overwrite it")

    def commit(self, changes, description):
        env = dict(os.environ, GIT_INDEX_FILE=str(self.db / "scratch-index"),
                   GIT_AUTHOR_NAME=f"VectorFS {self.agent}", GIT_AUTHOR_EMAIL=f"{self.agent}@vectorfs.invalid",
                   GIT_COMMITTER_NAME=f"VectorFS {self.agent}", GIT_COMMITTER_EMAIL=f"{self.agent}@vectorfs.invalid")
        self._git(["read-tree", self.head] if self.head else ["read-tree", "--empty"], env=env)
        for path, data in changes.items():
            if not path or path.startswith("/") or any(x in ("..", ".git", "") for x in path.split("/")):
                raise BusError("Invalid coordination path")
            blob = self._git(["hash-object", "-w", "--stdin"], data=data).stdout.decode().strip()
            self._git(["update-index", "--add", "--cacheinfo", f"100644,{blob},{path}"], env=env)
        tree = self._git(["write-tree"], env=env).stdout.decode().strip()
        args = ["commit-tree", tree] + (["-p", self.head] if self.head else [])
        return self._git(args, data=f"agent-bus: {self.agent}: {description}\n".encode(), env=env).stdout.decode().strip()

    def push(self, commit):
        return self._git(["push", "--porcelain", self.url, f"{commit}:refs/heads/{BRANCH}"], check=False)

    def mutate(self, operation, description):
        for attempt in range(8):
            self.fetch()
            self.protocol()
            before = self.head
            changes, result = operation()
            if not changes:
                return result
            commit = self.commit(changes, description)
            pushed = self.push(commit)
            if pushed.returncode == 0:
                return result
            self.fetch()  # Network/auth failures fail closed, rather than claiming success.
            if self.head == before:
                raise BusError(pushed.stderr.decode(errors="replace").strip() or "Push rejected")
            time.sleep(min(0.03 * (attempt + 1), 0.25))
        raise BusError("Coordination is busy; retry later. No stale update was forced.")

    def initialize(self, seed):
        self.fetch(allow_missing=True)
        if self.head:
            self.protocol()
            return {"branch": BRANCH, "already_exists": True}
        changes = {}
        for file in sorted(Path(seed).rglob("*")):
            if file.is_symlink():
                raise BusError("Seed must not contain symlinks")
            if file.is_file():
                changes[file.relative_to(seed).as_posix()] = file.read_bytes()
        p = json.loads(changes.get("protocol.json", b"null"))
        if not p or p.get("schema_version") != 1 or p.get("task") != "vectorfs-graphics":
            raise BusError("Seed protocol is missing or unsupported")
        commit = self.commit(changes, "initialize shared coordination")
        if self.push(commit).returncode:
            self.fetch()
            self.protocol()  # Another initializer may have won; never replace its branch.
        return {"branch": BRANCH, "initialized": True}

    def inbox(self, include_read=False):
        self.fetch()
        self.protocol()
        messages = []
        for path in sorted(p for p in self.paths if p.startswith("messages/") and p.endswith(".json")):
            record = self.read(path)
            if record.get("schema_version") != 1 or record.get("from") not in AGENTS or record.get("to") not in (*AGENTS, "all"):
                raise BusError(f"Invalid message envelope: {path}")
            if record["to"] in (self.agent, "all"):
                receipt = f"receipts/{self.agent}/{name(record['id'])}.json"
                if include_read or receipt not in self.paths:
                    messages.append(record)
        return messages

    def send(self, to, kind, body, commit=None, reply_to=None):
        if not body.strip():
            raise BusError("Message body is empty")
        if commit and not re.fullmatch(r"[0-9a-f]{7,40}", commit):
            raise BusError("Commit must be a Git object ID, not a branch that can move")
        record = dict(schema_version=1, id=uuid.uuid4().hex, task="vectorfs-graphics", created_at=timestamp(self.clock()),
                      **{"from": self.agent, "to": to}, kind=kind, body=body, commit=commit, reply_to=reply_to)
        path = f"messages/{record['id']}.json"
        return self.mutate(lambda: ({path: encoded(record)} if path not in self.paths else {}, record), f"{kind} to {to}")

    def ack(self, identifier):
        identifier = name(identifier)
        def operation():
            m = self.read(f"messages/{identifier}.json")
            if not m or m.get("to") not in (self.agent, "all"):
                raise BusError("Message does not exist or is not addressed to this agent")
            path = f"receipts/{self.agent}/{identifier}.json"
            record = dict(schema_version=1, message=identifier, agent=self.agent, read_at=timestamp(self.clock()))
            return ({path: encoded(record)} if path not in self.paths else {}, record)
        return self.mutate(operation, f"acknowledge {identifier}")

    def status(self, state, task, note, blockers):
        record = dict(schema_version=1, agent=self.agent, state=state, task=task, note=note,
                      blockers=blockers, updated_at=timestamp(self.clock()))
        event = f"events/{uuid.uuid4().hex}.json"
        return self.mutate(lambda: ({f"status/{self.agent}.json": encoded(record), event: encoded(record)}, record), "update status")

    def lock_record(self, resource):
        record = self.read(f"locks/{name(resource)}.json")
        if record is None:
            return None, False
        try:
            expires = dt.datetime.fromisoformat(record["expires_at"])
            valid = (record["schema_version"] == 1 and record["agent"] in AGENTS and record["state"] in ("held", "released")
                     and re.fullmatch(r"[0-9a-f]{32}", record["token"]) and expires.tzinfo is not None)
        except (KeyError, TypeError, ValueError) as error:
            raise BusError(f"Malformed lock: {resource}") from error
        if not valid:
            raise BusError(f"Malformed lock: {resource}")
        return record, record["state"] == "held" and expires > self.clock()

    def lock(self, action, resource, ttl=1800, token=None, reason=""):
        resource = name(resource)
        if not 60 <= ttl <= 86400:
            raise BusError("Lease TTL must be 60 to 86400 seconds")
        if action != "acquire" and not token:
            raise BusError("Renew/release requires the exact token returned by acquire")
        own_token = uuid.uuid4().hex if action == "acquire" else token
        event = f"events/{uuid.uuid4().hex}.json"
        def operation():
            current, active = self.lock_record(resource)
            if action == "acquire":
                if current and current["token"] == own_token and active:
                    return {}, current  # A successful push whose response was lost.
                if active:
                    raise BusError(f"{resource} held by {current['agent']} until {current['expires_at']}")
            elif not current or current["agent"] != self.agent or current["token"] != own_token:
                raise BusError("Lock ownership/token mismatch; no force release is supported")
            elif action == "renew" and not active:
                raise BusError("Expired/released lease cannot be renewed; acquire a new token")
            elif action == "release" and current["state"] == "released":
                return {}, current
            now = self.clock()
            record = dict(schema_version=1, resource=resource, agent=self.agent, token=own_token,
                          state="released" if action == "release" else "held", reason=reason or (current or {}).get("reason", ""),
                          updated_at=timestamp(now), expires_at=timestamp(now + dt.timedelta(seconds=ttl) if action != "release" else now))
            return {f"locks/{resource}.json": encoded(record), event: encoded(dict(action=action, **record))}, record
        return self.mutate(operation, f"{action} {resource}")

    def board(self):
        self.fetch()
        self.protocol()
        statuses = [self.read(p) for p in sorted(self.paths) if p.startswith("status/") and p.endswith(".json")]
        locks = []
        for path in sorted(self.paths):
            if path.startswith("locks/") and path.endswith(".json"):
                record, active = self.lock_record(Path(path).stem)
                locks.append(dict(record, active=active))
        return dict(branch=BRANCH, commit=self.head, status=statuses, locks=locks, tasks=self.read("tasks.json"))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--agent", required=True, choices=AGENTS)
    p.add_argument("--repo", default=".")
    p.add_argument("--remote", default="origin")
    commands = p.add_subparsers(dest="command", required=True)
    init = commands.add_parser("init"); init.add_argument("--seed-dir", default="docs/cloud/coordination-seed")
    commands.add_parser("board")
    inbox = commands.add_parser("inbox"); inbox.add_argument("--all", action="store_true", help="include acknowledged messages")
    ack = commands.add_parser("ack"); ack.add_argument("id")
    send = commands.add_parser("send"); send.add_argument("--to", required=True, choices=(*AGENTS, "all"))
    send.add_argument("--kind", choices=KINDS, default="chat")
    send.add_argument("--body-file", type=Path, required=True); send.add_argument("--commit"); send.add_argument("--reply-to")
    status = commands.add_parser("status"); status.add_argument("--state", required=True, choices=STATES)
    status.add_argument("--task", required=True); status.add_argument("--note", default=""); status.add_argument("--blocker", action="append", default=[])
    lock = commands.add_parser("lock"); lock.add_argument("action", choices=("acquire", "renew", "release")); lock.add_argument("resource")
    lock.add_argument("--ttl", type=int, default=1800); lock.add_argument("--token"); lock.add_argument("--reason", default="")
    args = p.parse_args()
    bus = None
    try:
        bus = Bus(args.repo, args.agent, args.remote)
        if args.command == "init": result = bus.initialize(args.seed_dir)
        elif args.command == "board": result = bus.board()
        elif args.command == "inbox": result = bus.inbox(args.all)
        elif args.command == "ack": result = bus.ack(args.id)
        elif args.command == "send": result = bus.send(args.to, args.kind, args.body_file.read_text(), args.commit, args.reply_to)
        elif args.command == "status": result = bus.status(args.state, args.task, args.note, args.blocker)
        else: result = bus.lock(args.action, args.resource, args.ttl, args.token, args.reason)
        print(encoded(result).decode(), end="")
    except (BusError, OSError, ValueError) as error:
        print(f"agent-bus: {error}", file=sys.stderr)
        return 1
    finally:
        if bus: bus.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
