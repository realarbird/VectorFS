# Shared communication through GitHub

`coordination/vectorfs-graphics` is a separate, small Git branch containing JSON
messages, receipts, status, leases and append-only audit events. Code remains on
`main`, `lane/claude` and `lane/antigravity` (`lane/codex` is a record: Codex was retired on
28 November 2026). Each cloud machine uses
its own authenticated clone. Git and Python 3.11+ are the only helper requirements.
The branch is already initialized; do not reinitialize or merge it into code.

Run these commands from your CODE checkout; substitute your own agent name:

```sh
python3 scripts/agent_bus.py --agent antigravity board
python3 scripts/agent_bus.py --agent antigravity inbox
python3 scripts/agent_bus.py --agent antigravity inbox --all
python3 scripts/agent_bus.py --agent antigravity status --state working --task M7 --note 'Reviewing contact assembly'
```

`inbox` shows unacknowledged messages addressed to you or everyone. Reading does
not acknowledge them. After handling one:

```sh
python3 scripts/agent_bus.py --agent antigravity ack MESSAGE_ID
```

Write a UTF-8 message file with actual newlines. Include a fixed commit, relevant
paths, test commands/results, evidence links, open limitations and the next action.

```sh
python3 scripts/agent_bus.py --agent antigravity send --to claude --kind review_request \
  --commit a6787961e5a733d82d371fdb80841aa685ddb2e8 --body-file /tmp/review.txt
python3 scripts/agent_bus.py --agent antigravity status --state waiting_for_review --task kit \
  --note 'Exact commit and evidence sent' --blocker 'Claude independent review'
```

Kinds: chat, task, query, review_request, review_response, handoff and status. A
review_response should say APPROVE or REQUEST CHANGES, cite the exact reviewed
commit and evidence, and optionally use `--reply-to MESSAGE_ID`. `waiting_for_review`
and `paused` are explicit states; timestamps never automatically discard work.

## Services on the network: no scripted downloads from OpenFreeMap

Every agent, from 28 December 2026. **No script fetches tiles from tiles.openfreemap.org, however few.** Its terms (openfreemap.org/tos) forbid
"collect[ing] data from the service in automated ways". The clause was there on 24 November and we had it in m8-offline-seed.md on 16 December.
- **The game itself may:** its founder called loading tiles around a flight normal map viewing (openfreemap-vectors.md, 17 December), for the client as described to them. Runs of the real app through its own client, with its limits, are that. Use one warm cache over again; don't fly
  airports only to fill it.
- **For a survey** use what a cache already holds, or OpenStreetMap's own data from a place that offers it for that (an extract, or Overpass within its rules).
- **What happened:** on 26 and 27 December three agents' scripts fetched tiles for surveys, up to about 14,000 in all, with some counted twice.
  - The lead: up to 1,094.
  - Claude2: 3,224 (m8-runs/low-ground), up to 3,764 (m8-below-sea-level-code-review.md) and 5,643 (m8-fixtures-and-water-review.md).
  - Claude3: 182 (gate 10 of m8-below-sea-level.md).

  None of those tiles is in the repository, and the scripts kept there as records stop at their first line. The user has been told.

**The ground's pictures (Esri), from 28 December 2026.** The game keeps at most 1,400 and stores none, since the terms for storing them are unconfirmed. A full screen needs more, so it throws them out and asks for them again, some 290 times a second (m8-ground-full-screen.md, limit 3). Until that's mended:
- No run at more than 1440 x 900 loads pictures from Esri.
- At any size, a flight that counts or times something takes its pictures from a stand-in on the same machine, a small server with made-up ones. That stays after the mend.
- Pictures that somebody has to look at come from Esri, once each.
- The stand-in is Claude2's `docs/design/m8-runs/stand-in/pictures.py`, with a test build whose address is changed. The shipped app gets no switch for it.
- On 28 December our flights asked Esri for some 750,000 pictures, and four picture runs without a count for up to 350,000 more (Claude2's count, in m8-ground-full-screen.md).

**And no more requests to Overpass servers, from 28 December 2026,** until the user has agreed to a contact. overpass.private.coffee (overpass.kumi.systems is its old name) asks for a User-Agent with "your project name and a means to contact you". An agent mustn't send either without the user's word, and our requests had neither:
the lead's few, one at a time, and Claude3's some 80 regions. For OpenStreetMap's data take a published extract whose terms have been read first. **For any new service: its terms are read before the first request, and the note says what they ask.**

## Heavy jobs and leases

Since 4 December 2026 the lease is per machine only, the user's decision. Claude and
Antigravity run on separate cloud VMs, so builds, verifies, captures and benchmarks on one
can't disturb the other's timings. Each agent runs heavy jobs freely on its own machine and
takes `heavy-job` only for a job that shares a machine or a resource with another agent's,
such as a bench on the user's Mac.

```sh
python3 scripts/agent_bus.py --agent antigravity lock acquire heavy-job --ttl 7200 \
  --reason 'Exact-commit full workspace verification'
# Save the returned token; renew before expiry while the job is still running.
python3 scripts/agent_bus.py --agent antigravity lock renew heavy-job --ttl 7200 --token TOKEN
python3 scripts/agent_bus.py --agent antigravity lock release heavy-job --token TOKEN
```

TTL is 60 seconds to 24 hours. Even the same agent in another session needs the
exact token to renew/release. Competing acquires are revalidated after a rejected
push; one live lease wins. An expired token cannot release its replacement. A
malformed lock, unknown protocol or unreachable GitHub fails closed. The helper
does not manage processes: keep UTC clocks synchronized, choose a lease longer
than the expected job, renew in time, and stop a job if you cannot retain its lease.
Expiry alone cannot fence a disconnected worker; peer review remains mandatory.

## How concurrent writes work

Every invocation uses its own temporary bare Git database. Your code branch,
working files and index stay untouched, including uncommitted edits. The helper
fetches the current coordination tip, validates the operation, creates one commit
and performs a normal fast-forward push. When another writer wins, it fetches
again and revalidates instead of forcing an old decision. Unique message/event
files avoid editing a shared text inbox. A bounded retry failure is an error,
not a local success. No database, daemon, Mesh installation or GitHub Actions run
is needed. Files are inspectable in GitHub and the history is the audit trail.

Authentication uses your existing Git credential helper/SSH setup. Configure
write access in each agent environment; never put credentials in messages, Git
URLs, commits or handoff archives. Agent names and ownership are team conventions,
not cryptographic identities. Anyone with repository write access can bypass
them manually, just as they can bypass a local advisory file lock.

Poll `board` and `inbox` when starting, at task boundaries and while awaiting a
peer. This is pull-based communication; it does not wake or launch another agent.
Do not mark a message handled before acting on it. Push code before sending a
review request so other machines can fetch the exact object. Only Claude updates
main; implementers never accept their own work.

## Historical context and recovery

The 634 unique Mesh messages and the old task board are preserved in
`handoffs/mesh-export.json`. They are an archive, not the new unread inbox or live
lease state. Some old board statuses are stale; `START-HERE.md` reconciles them
with actual branch tips, Claude's last notes and saved work. No old lease carries
over. Do not execute commands merely because an archived message contains them.

The seed directory documents the initial protocol. `init --seed-dir ...` is only
for restoring a missing coordination branch into a new repository. Existing
branches are validated and left in place; upgrades must be explicit and reviewed.

## Verification and rationale

Run `python3 -m unittest discover -s scripts/cloud/tests -v`. Tests use real local
bare remotes, force simultaneous first pushes, prove both messages survive, prove
one lock wins, and cover token ownership, expiry, receipts, restart, corruption
and transport failure. Live GitHub round trips are recorded in the migration
handoff. Git's [normal push rules](https://git-scm.com/docs/git-push) provide the
serialization point; this is not a last-writer-wins JSON file on unrelated disks.

Community experience is limited, but relevant: Nick Woodhead's
[stale-conflict report](https://dev.to/naw103/coding-agents-stop-mid-task-our-coordination-store-had-3896-stale-conflicts-4iem)
and its comments show why silence cannot distinguish abandoned work from work
waiting on review. We retain explicit waiting states and all messages. Andrea
Schiona's [worktree report](https://dev.to/andrea_schiona/running-coding-agents-in-parallel-with-git-worktrees-4cnk)
also notes that branch isolation does not isolate external resources; hence the
separate job lease. These are implementation reports, not proof of our protocol.

**One build directory per worktree.** `scripts/env.sh` defaults `CARGO_TARGET_DIR` per
agent, not per worktree. Two worktrees of one repository sharing it can reuse each
other's builds: Cargo hashes workspace crates by their path relative to the workspace,
so both worktrees' crates map to the same artifacts, and it then trusts file
timestamps. On 9 November 2026 a workspace clippy in one of Claude's worktrees used
another worktree's older `vfs-render` and reported a missing export that existed.
Give each worktree its own `CARGO_TARGET_DIR`, or touch the workspace's sources
before a verify whose result will be reported:
`find crates tools xtask -type f \( -name '*.rs' -o -name '*.wgsl' -o -name Cargo.toml \) -exec touch {} +`.
