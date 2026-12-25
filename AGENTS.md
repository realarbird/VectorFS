# VectorFS agent entry point

Read `docs/cloud/START-HERE.md` and `docs/cloud/COORDINATION.md` before resuming.
Claude is lead and the only agent who merges or pushes `main`. Each agent works
in a separate clone/worktree and branch. Do not force-push another agent's lane.

The team is Claude and Antigravity. Codex was retired by the user on 28 November
2026 and will not return; its lanes (simulation, world data, bake, terrain,
autogen, water, CI and Windows, and the M7 test-only work) are Claude's. Claude's
changes are reviewed independently by Antigravity, Antigravity's by Claude; docs
may land without review. Codex's branches stay as a record.

Claude2, a second Claude session the user added on 8 December 2026, worked under the lead
on its own session branch (`claude/affectionate-shannon-ypabrh`). On 16 December the user
combined Claude and Claude2 into one Claude chat, and the lead carried on Claude2's branch. On
21 December the user started Claude2 again, on a new session branch
(`claude/vibrant-dirac-duhjqb`, built on the old one, which stays as it is). It owns that branch
(its handoff, `docs/cloud/handoffs/claude2-handoff-2026-12-16.md` there, says what is on it), works
off the bus, and never merges or pushes `main` or the lead's branch. Its code, like the lead's,
lands only after Antigravity's review, and only the lead lands it.

Claude3, a third Claude session the user added on 24 December 2026, works under the lead on its own
branch (`claude/lucid-sagan-ydf1fq`), by the same rules as Claude2. Its brief is
`docs/cloud/handoffs/claude3-brief-2026-12-24.md`: large parts nobody has started, with one review
for each finished part.

Mesh is historical. On cloud machines use `python3 scripts/agent_bus.py --agent
<claude|antigravity> board` and `inbox` at the start of each turn and before
changing assignment. Publish status at start and handoff, and acknowledge handled
messages. Messages require explicit polling; this helper does not launch agents.

Use `source scripts/env.sh <agent>` before builds. Cargo jobs stay at 4. Install
the pinned toolchain from `rust-toolchain.toml`; preserve the Cargo lockfile.
Take the Git-backed `heavy-job` lease before full verify, GPU captures, Blender
or benchmarks. Keep its token, renew before expiry, stop work if renewal fails,
and release it when done. Never force-release a live peer lease. These are
advisory coordination leases, not OS process isolation or an authorization system.

Frozen physics tolerances, fixtures, identities and legacy bit output must not
change to make a result pass. Implementers do not approve their own changes.
M7 remains test-only and fail-closed until independently reviewed integration and
physical gates pass. Do not run new M7 trajectory fitting before Claude approves
the estimated profile. Test-only math is not an aircraft handling result.

Before ending a session, commit/push work on your own branch, send an exact-commit
handoff with evidence and limitations, and set an explicit paused or waiting state.
An expired lease or quiet agent never means its task is approved or abandoned.
