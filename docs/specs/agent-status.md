# Agent status

Status: planned · Priority: P0

`kitx9-sweep agent status` exists in `docs/reference/cli.json` but prints a `not_implemented` error. An agent
that got exit code 75 needs a cheap way to learn whether the human has approved yet, without calling `apply`
again.

## Command

```sh
kitx9-sweep agent status [--plan <plan file> | <plan hash>]
```

* With a plan: report that plan's state.
* Without one: report the most recent plans (at most 10) and the most recent runs (at most 10).

## Output

A new schema, `kitx9-sweep/status@1`, published in `docs/reference/schemas/status.json` by `just reference`.

| Field | Meaning |
|---|---|
| `plan_hash` | The plan's hash |
| `state` | `pending_approval`, `approved`, `expired`, `applied`, `partly_applied`, `undone` |
| `expires_at` | Plan expiry, unix ms |
| `approved_at`, `approved_by` | From the approval record, when approved |
| `run_id` | The run that applied it, when applied |
| `next` | The command the agent or the human should run next, as text in the selected language |

## Exit codes

* 0: the plan is approved, applied or undone.
* 75: the plan is waiting for approval (the same signal as `apply`).
* 1: the plan does not exist or has expired; `code` says which.

## Rules

* Read-only. It never approves, applies or changes state.
* The MCP `status` tool returns the same document.

## Done when

Tests cover each state with the in-memory fakes, `cli.json` and the schema are regenerated, and the README
drops `agent status` from the "Not yet" list.
