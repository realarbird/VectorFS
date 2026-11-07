# VectorFS shared agent coordination

This branch contains messages, acknowledgments, explicit status, expiring advisory
leases and their audit events. Code lives on main and the agent lanes. Use
`python3 scripts/agent_bus.py --agent <agent> ...` from your CODE clone; never
check this branch out over your code, merge it into main, or force-push it.
Read docs/cloud/START-HERE.md on codex/cloud-handoff (or main after Claude lands it).
Historical Mesh export: docs/cloud/handoffs/mesh-export.json on that code branch.
Only Claude merges and pushes main. Waiting for review is a separate status from
stopped work; age or a lease expiry never approves, deletes or transfers a task.
