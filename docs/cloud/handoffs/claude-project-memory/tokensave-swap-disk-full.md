---
name: tokensave-swap-disk-full
description: "The tokensave MCP server ballooned to 14 GB on VectorFS and filled the M4's internal disk with swap"
metadata:
  node_type: memory
  type: project
  originSessionId: 2ef04a0f-0ae7-4425-8a72-14d95aaeb203
  modified: 2026-11-03T20:37:45.520Z
---

On 2026-11-03 the M4's internal disk reached 100%, and every agent's build failed with ENOSPC. The cause was 17 GB of swap, mostly from the tokensave MCP server (`~/.local/bin/tokensave`). Its VectorFS index holds about 4M nodes, and the server process held 14 GB of memory. The user approved stopping it, which brought swap down to 4 GB and freed 12 GB. Its on-disk index is `~/.tokensave` (4.9 GB).

**Why:** the internal SSD has almost no free space to begin with (the Data volume uses 422 of 460 GB). Swap from three agents plus builds can take the rest.

**How to apply:**
- Avoid tokensave tools on VectorFS, because calling one may restart the server.
- If builds fail with "No space left on device", check `sysctl vm.swapusage` and `top -o mem` before suspecting the code.
- Keep heavy jobs sequential across agents.
- See also [[vectorfs-build-roles]].
