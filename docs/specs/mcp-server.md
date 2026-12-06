# MCP server

Status: planned · Priority: P1

`kitx9-sweep mcp` serves the Model Context Protocol on stdio. The crate `crates/kitx9-sweep-mcp` is a stub
today; `serve_stdio` returns `NotImplemented`.

## Tools

The agent subset only, as listed in `kitx9_sweep_mcp::TOOLS`:

| Tool | Same as | Result schema |
|---|---|---|
| `scan` | `agent scan` | `kitx9-sweep/scan@1` |
| `plan` | `agent plan` | `kitx9-sweep/plan-view@1` |
| `explain` | `explain <item>` | `kitx9-sweep/explain@1` |
| `apply` | `agent apply --plan` | `kitx9-sweep/apply@1` |
| `status` | `agent status` | `kitx9-sweep/status@1` |

There is no approval tool, and none may be added: the existing test `exposes_no_approval_tool` stays. A plan
that is not approved returns a tool result with the `kitx9-sweep/pending@1` document
(`{schema, code: "pending_approval", plan_hash, confirmation_code, how}`, where `how` is the command the human
must run), not a protocol error. It is the same document the CLI prints with exit 75.

## Rules

* Every tool calls the same engine use case as the CLI; no logic in the MCP crate beyond mapping.
* Tool descriptions and input schemas come from the `schemars` types and are written to
  `docs/reference/mcp.json` by `just reference`.
* Keep the tool list short: five tools, one-line descriptions. Each added tool costs every client context.
* Text fields follow `--lang`; field names and codes stay English.
* No network listener. stdio only.

## Implementation notes

Pick a maintained Rust MCP SDK, or implement the JSON-RPC subset by hand if the SDK pulls in a large async
runtime. Record the choice in an ADR.

## Done when

Integration tests drive the server over a pipe through `initialize`, `tools/list` and each tool with the
in-memory fakes, `mcp.json` is regenerated, and a client (Claude Code) lists the five tools.
