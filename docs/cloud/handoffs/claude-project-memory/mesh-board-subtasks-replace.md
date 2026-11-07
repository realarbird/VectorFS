---
name: mesh-board-subtasks-replace
description: "cross-agent-mesh mesh_sync_task replaces the whole subtask list when `subtasks` is passed; always send the full list"
metadata:
  node_type: memory
  type: reference
  originSessionId: 2ef04a0f-0ae7-4425-8a72-14d95aaeb203
  modified: 2026-11-03T03:20:42.437Z
---

`mcp__cross_agent_mesh__mesh_sync_task` with a `subtasks` array overwrites the board's entire subtask list rather than merging by id. Updating one subtask silently deletes the others (happened twice on 2026-11-03 on task `vectorfs-graphics`). The mesh's message store is `~/.agent-mesh/messages.json` (`{"version", "messages": [...]}`), which a Monitor script can poll for new messages addressed to claude.

**How to apply:** when changing any subtask, resend every subtask with its current status and notes. To update only `metadata` or `goal`, omit `subtasks`. See [[vectorfs-build-roles]].
